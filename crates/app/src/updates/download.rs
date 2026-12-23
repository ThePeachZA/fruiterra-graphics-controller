//! Asset selection and streaming, hash-verified installer downloads.
//!
//! The trust chain is: choose the exact release asset name, read its expected
//! SHA-256 from the release's `SHA256SUMS.txt`, cross-check against GitHub's
//! API asset `digest` when present, then stream the bytes into a `.part` file
//! while hashing. Only [`VerifiedDownload::finish`] renames the file to its
//! final name, and only after both the exact length and the hash match.

#![allow(dead_code)] // Wired into the update flow in the next pass.

use std::fmt;
use std::fs::{self, File};
use std::future::Future;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::release::{ReleaseAsset, USER_AGENT};
use super::sums::{self, SumEntry};

/// Hard cap for any single downloaded file.
pub const MAX_DOWNLOAD_BYTES: u64 = 64 * 1024 * 1024;

/// Hard cap for the `SHA256SUMS.txt` manifest download.
pub const MAX_SUMS_BYTES: u64 = 1024 * 1024;

/// TCP/TLS connection timeout.
pub const DOWNLOAD_CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// Per-read timeout applied inside reqwest (including response headers).
pub const DOWNLOAD_READ_TIMEOUT: Duration = Duration::from_secs(30);

/// Timeout around each `send()` call so waiting for response headers is
/// bounded even if the server never sends them.
pub const DOWNLOAD_HEADER_TIMEOUT: Duration = Duration::from_secs(30);

/// Maximum time between two received chunks.
pub const DOWNLOAD_STALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Maximum total time for one download.
pub const DOWNLOAD_TOTAL_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// Download timeout configuration. Kept as a value so tests can assert the
/// exact bounds that are applied to the reqwest client and header waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DownloadTimeouts {
    /// Connect timeout passed to the client builder.
    pub connect: Duration,
    /// Per-read timeout passed to the client builder.
    pub read: Duration,
    /// Timeout wrapping each `send()` until headers arrive.
    pub header: Duration,
    /// Maximum wait between two streamed body chunks.
    pub stall: Duration,
    /// Maximum total download time.
    pub total: Duration,
}

/// The production timeout configuration.
pub const DOWNLOAD_TIMEOUTS: DownloadTimeouts = DownloadTimeouts {
    connect: DOWNLOAD_CONNECT_TIMEOUT,
    read: DOWNLOAD_READ_TIMEOUT,
    header: DOWNLOAD_HEADER_TIMEOUT,
    stall: DOWNLOAD_STALL_TIMEOUT,
    total: DOWNLOAD_TOTAL_TIMEOUT,
};

/// Suffix of the in-progress download file.
pub const PART_SUFFIX: &str = ".part";

/// Cooperative cancellation flag checked between download chunks.
#[derive(Clone, Debug, Default)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    /// Creates an uncancelled flag.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Requests cancellation.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// True once cancellation was requested.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Stage-tagged failure for one download attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadError {
    /// The user cancelled before the handoff launched.
    Cancelled,
    /// Network acquisition, timeout/stall, incomplete transfer, or local write.
    Download(String),
    /// Expected-size, digest, or final hash/size mismatch.
    Verify(String),
}

impl DownloadError {
    /// Human-readable diagnostic message for logs.
    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            Self::Cancelled => "Download cancelled.",
            Self::Download(message) | Self::Verify(message) => message,
        }
    }
}

impl fmt::Display for DownloadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message())
    }
}

/// Exact asset name of the Windows x64 NSIS installer for `version`.
#[must_use]
pub fn setup_asset_name(version: &str) -> String {
    format!("fruiterra-gc-{version}-windows-x64-setup.exe")
}

/// Selects the installer asset whose name is exactly
/// `fruiterra-gc-<version>-windows-x64-setup.exe`.
///
/// No globbing or fuzzy matching: a near-miss name is not the installer this
/// release published.
pub fn select_setup_asset<'a>(
    assets: &'a [ReleaseAsset],
    version: &str,
) -> Result<&'a ReleaseAsset, String> {
    let expected = setup_asset_name(version);
    assets
        .iter()
        .find(|asset| asset.name == expected)
        .ok_or_else(|| format!("The release has no installer asset named {expected}."))
}

/// Selects the `SHA256SUMS.txt` asset by exact name.
pub fn select_sums_asset(assets: &[ReleaseAsset]) -> Result<&ReleaseAsset, String> {
    assets
        .iter()
        .find(|asset| asset.name == sums::SUMS_FILE_NAME)
        .ok_or_else(|| {
            format!(
                "The release has no checksum manifest named {}.",
                sums::SUMS_FILE_NAME
            )
        })
}

/// Resolves the expected SHA-256 for `asset` from the manifest and, when
/// GitHub supplied a `digest`, requires the two to agree.
pub fn resolve_expected_hash(
    asset: &ReleaseAsset,
    entries: &[SumEntry],
) -> Result<[u8; 32], String> {
    let expected = *sums::lookup_sum(entries, &asset.name)
        .ok_or_else(|| format!("{} is not listed in {}.", asset.name, sums::SUMS_FILE_NAME))?;
    if let Some(digest) = asset.digest.as_deref() {
        let api_hash = sums::parse_api_digest(digest)?;
        if api_hash != expected {
            return Err(format!(
                "The GitHub digest for {} does not match {}.",
                asset.name,
                sums::SUMS_FILE_NAME
            ));
        }
    } else {
        tracing::warn!(
            asset = %asset.name,
            "GitHub asset has no digest; relying on SHA256SUMS.txt only"
        );
    }
    Ok(expected)
}

/// Builds the production HTTP client used for downloads.
///
/// It sets connect and per-read timeouts (so response headers and body reads
/// are bounded), but deliberately sets no client-level total `.timeout(...)`,
/// which would also bound the streaming body. Each `send()` is additionally
/// wrapped in [`DOWNLOAD_TIMEOUTS`]'s header timeout below.
pub fn download_client() -> Result<reqwest::Client, String> {
    download_client_with_timeouts(DOWNLOAD_TIMEOUTS)
}

/// Builds the download client with an explicit timeout configuration.
fn download_client_with_timeouts(timeouts: DownloadTimeouts) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .connect_timeout(timeouts.connect)
        .read_timeout(timeouts.read)
        .user_agent(USER_AGENT)
        .build()
        .map_err(|error| format!("Could not create the download client: {error}"))
}

/// Sends a GET and bounds the wait for response headers.
async fn send_with_header_timeout(
    asset_name: &str,
    request: impl Future<Output = Result<reqwest::Response, reqwest::Error>>,
    header_timeout: Duration,
) -> Result<reqwest::Response, String> {
    let response = tokio::time::timeout(header_timeout, request)
        .await
        .map_err(|_| {
            format!(
                "Downloading {asset_name} timed out after {} seconds waiting for response headers.",
                header_timeout.as_secs()
            )
        })?
        .map_err(|error| format!("Could not download {asset_name}: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "Downloading {asset_name} failed with {}.",
            response.status()
        ));
    }
    Ok(response)
}

/// Sends a GET for an asset with the configured header bound.
async fn send_request(
    client: &reqwest::Client,
    asset: &ReleaseAsset,
    header_timeout: Duration,
) -> Result<reqwest::Response, String> {
    send_with_header_timeout(&asset.name, client.get(&asset.url).send(), header_timeout).await
}

/// Streams a manifest response into memory with a hard size cap.
pub async fn fetch_sums_text(
    client: &reqwest::Client,
    asset: &ReleaseAsset,
) -> Result<String, String> {
    fetch_sums_text_with_header_timeout(client, asset, DOWNLOAD_TIMEOUTS.header).await
}

/// Manifest fetch used by the UI flow, with cooperative cancellation.
pub async fn fetch_sums_text_cancellable(
    client: &reqwest::Client,
    asset: &ReleaseAsset,
    cancel: &CancelFlag,
) -> Result<String, DownloadError> {
    fetch_sums_text_typed(client, asset, DOWNLOAD_TIMEOUTS.header, cancel).await
}

/// Manifest fetch with an explicit header timeout, so tests can exercise the
/// same bound without waiting 30 seconds.
async fn fetch_sums_text_with_header_timeout(
    client: &reqwest::Client,
    asset: &ReleaseAsset,
    header_timeout: Duration,
) -> Result<String, String> {
    let cancel = CancelFlag::new();
    fetch_sums_text_typed(client, asset, header_timeout, &cancel)
        .await
        .map_err(|error| error.message().to_owned())
}

/// Typed manifest fetch shared by the UI flow and the string wrappers.
async fn fetch_sums_text_typed(
    client: &reqwest::Client,
    asset: &ReleaseAsset,
    header_timeout: Duration,
    cancel: &CancelFlag,
) -> Result<String, DownloadError> {
    if asset.size == 0 || asset.size > MAX_SUMS_BYTES {
        return Err(DownloadError::Verify(format!(
            "{} has an unexpected size of {} bytes.",
            sums::SUMS_FILE_NAME,
            asset.size
        )));
    }
    if cancel.is_cancelled() {
        return Err(DownloadError::Cancelled);
    }

    let mut response = send_request(client, asset, header_timeout)
        .await
        .map_err(DownloadError::Download)?;

    let expected = asset.size as usize;
    let mut bytes = Vec::with_capacity(expected);
    let started = std::time::Instant::now();
    loop {
        if cancel.is_cancelled() {
            return Err(DownloadError::Cancelled);
        }
        let remaining = DOWNLOAD_TOTAL_TIMEOUT.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return Err(DownloadError::Download(format!(
                "Downloading {} timed out.",
                asset.name
            )));
        }
        let wait = remaining.min(DOWNLOAD_STALL_TIMEOUT);
        let chunk = match tokio::time::timeout(wait, response.chunk()).await {
            Err(_) => {
                return Err(DownloadError::Download(format!(
                    "Downloading {} stalled for more than {} seconds.",
                    asset.name,
                    wait.as_secs()
                )));
            }
            Ok(Err(error)) => {
                return Err(DownloadError::Download(format!(
                    "Downloading {} failed: {error}",
                    asset.name
                )));
            }
            Ok(Ok(chunk)) => chunk,
        };
        let Some(chunk) = chunk else {
            break;
        };
        if bytes.len() + chunk.len() > expected {
            return Err(DownloadError::Verify(format!(
                "{} is larger than the expected {} bytes.",
                asset.name, asset.size
            )));
        }
        bytes.extend_from_slice(&chunk);
    }

    if bytes.len() != expected {
        return Err(DownloadError::Download(format!(
            "Downloading {} ended after {} of {} bytes.",
            asset.name,
            bytes.len(),
            asset.size
        )));
    }
    String::from_utf8(bytes).map_err(|error| {
        DownloadError::Verify(format!(
            "{} is not valid UTF-8: {error}",
            sums::SUMS_FILE_NAME
        ))
    })
}

/// Downloads `asset` into `staging_dir`, verifies its size and SHA-256, and
/// only then renames `<name>.part` to `<name>`.
pub async fn download_and_verify(
    client: &reqwest::Client,
    asset: &ReleaseAsset,
    entries: &[SumEntry],
    staging_dir: &Path,
) -> Result<PathBuf, String> {
    let cancel = CancelFlag::new();
    let mut progress = |_, _| {};
    download_and_verify_with_progress(client, asset, entries, staging_dir, &cancel, &mut progress)
        .await
        .map_err(|error| error.message().to_owned())
}

/// Downloads the installer with progress reporting and cooperative
/// cancellation, keeping every size, stall, total, hash and `.part` rule.
///
/// `progress(received, total)` is called once with `(0, total)` and then after
/// each written chunk. Cancellation is checked between chunks; on cancellation
/// the [`VerifiedDownload`] is dropped, which removes the `.part` file.
pub async fn download_and_verify_with_progress<F>(
    client: &reqwest::Client,
    asset: &ReleaseAsset,
    entries: &[SumEntry],
    staging_dir: &Path,
    cancel: &CancelFlag,
    progress: &mut F,
) -> Result<PathBuf, DownloadError>
where
    F: FnMut(u64, u64),
{
    if cancel.is_cancelled() {
        return Err(DownloadError::Cancelled);
    }
    let expected_hash = resolve_expected_hash(asset, entries).map_err(DownloadError::Verify)?;
    if asset.size == 0 {
        return Err(DownloadError::Verify(format!(
            "GitHub reported no size for {}.",
            asset.name
        )));
    }
    if asset.size > MAX_DOWNLOAD_BYTES {
        return Err(DownloadError::Verify(format!(
            "{} is larger than the {} byte download limit.",
            asset.name, MAX_DOWNLOAD_BYTES
        )));
    }
    // The writer owns the `.part` file and its cleanup on every error path.
    let mut writer =
        VerifiedDownload::new_typed(staging_dir, &asset.name, expected_hash, asset.size)?;
    progress(0, asset.size);
    if cancel.is_cancelled() {
        return Err(DownloadError::Cancelled);
    }

    let mut response = send_request(client, asset, DOWNLOAD_TIMEOUTS.header)
        .await
        .map_err(DownloadError::Download)?;

    let started = std::time::Instant::now();
    loop {
        if cancel.is_cancelled() {
            return Err(DownloadError::Cancelled);
        }
        let remaining = DOWNLOAD_TOTAL_TIMEOUT.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return Err(DownloadError::Download(format!(
                "Downloading {} timed out.",
                asset.name
            )));
        }
        let wait = remaining.min(DOWNLOAD_STALL_TIMEOUT);
        let chunk = match tokio::time::timeout(wait, response.chunk()).await {
            Err(_) => {
                return Err(DownloadError::Download(format!(
                    "Downloading {} stalled for more than {} seconds.",
                    asset.name,
                    wait.as_secs()
                )));
            }
            Ok(Err(error)) => {
                return Err(DownloadError::Download(format!(
                    "Downloading {} failed: {error}",
                    asset.name
                )));
            }
            Ok(Ok(chunk)) => chunk,
        };
        let Some(chunk) = chunk else {
            break;
        };
        writer.feed_typed(&chunk)?;
        progress(writer.written(), asset.size);
    }
    if cancel.is_cancelled() {
        return Err(DownloadError::Cancelled);
    }
    writer.finish_typed()
}

/// A single-owner `.part` file that becomes the final file only after its
/// byte count and SHA-256 match.
///
/// Every error path drops the writer without committing, and [`Drop`] removes
/// the `.part` file. [`finish`](Self::finish) is the only place that renames
/// it into place.
pub struct VerifiedDownload {
    name: String,
    part_path: PathBuf,
    final_path: PathBuf,
    file: Option<File>,
    hasher: Sha256,
    expected_hash: [u8; 32],
    expected_size: u64,
    written: u64,
    committed: bool,
}

impl VerifiedDownload {
    /// Creates `<staging_dir>/<file_name>.part` and prepares to hash it.
    pub fn new(
        staging_dir: &Path,
        file_name: &str,
        expected_hash: [u8; 32],
        expected_size: u64,
    ) -> Result<Self, String> {
        Self::new_typed(staging_dir, file_name, expected_hash, expected_size)
            .map_err(|error| error.message().to_owned())
    }

    /// Typed constructor used by the stage-mapped update flow.
    fn new_typed(
        staging_dir: &Path,
        file_name: &str,
        expected_hash: [u8; 32],
        expected_size: u64,
    ) -> Result<Self, DownloadError> {
        if file_name.is_empty()
            || file_name == "."
            || file_name == ".."
            || file_name.contains(['/', '\\', '\0'])
        {
            return Err(DownloadError::Verify(format!(
                "Invalid download file name: {file_name}"
            )));
        }
        if expected_size == 0 {
            return Err(DownloadError::Verify(format!(
                "{file_name} has no expected byte count."
            )));
        }
        if expected_size > MAX_DOWNLOAD_BYTES {
            return Err(DownloadError::Verify(format!(
                "{file_name} is larger than the {MAX_DOWNLOAD_BYTES} byte download limit."
            )));
        }

        fs::create_dir_all(staging_dir).map_err(|error| {
            DownloadError::Download(format!(
                "Could not create the update staging folder {}: {error}",
                staging_dir.display()
            ))
        })?;
        let final_path = staging_dir.join(file_name);
        let part_path = staging_dir.join(format!("{file_name}{PART_SUFFIX}"));
        let file = File::create(&part_path).map_err(|error| {
            let _ = fs::remove_file(&part_path);
            DownloadError::Download(format!(
                "Could not create the partial download {}: {error}",
                part_path.display()
            ))
        })?;

        Ok(Self {
            name: file_name.to_owned(),
            part_path,
            final_path,
            file: Some(file),
            hasher: Sha256::new(),
            expected_hash,
            expected_size,
            written: 0,
            committed: false,
        })
    }

    /// Number of bytes written so far.
    #[must_use]
    pub fn written(&self) -> u64 {
        self.written
    }

    /// Hashes and writes one response chunk.
    ///
    /// Fails as soon as the bytes exceed the expected size, which also enforces
    /// [`MAX_DOWNLOAD_BYTES`] because the expected size is capped at creation.
    pub fn feed(&mut self, chunk: &[u8]) -> Result<(), String> {
        self.feed_typed(chunk)
            .map_err(|error| error.message().to_owned())
    }

    /// Typed chunk sink used by the stage-mapped update flow.
    fn feed_typed(&mut self, chunk: &[u8]) -> Result<(), DownloadError> {
        if chunk.is_empty() {
            return Ok(());
        }
        let chunk_len = chunk.len() as u64;
        let next = self
            .written
            .checked_add(chunk_len)
            .ok_or_else(|| DownloadError::Verify(format!("{} is too large.", self.name)))?;
        if next > self.expected_size {
            return Err(DownloadError::Verify(format!(
                "{} is larger than the expected {} bytes.",
                self.name, self.expected_size
            )));
        }
        if next > MAX_DOWNLOAD_BYTES {
            return Err(DownloadError::Verify(format!(
                "{} is larger than the {MAX_DOWNLOAD_BYTES} byte download limit.",
                self.name
            )));
        }
        let Some(file) = self.file.as_mut() else {
            return Err(DownloadError::Download(format!(
                "{} has already finished downloading.",
                self.name
            )));
        };
        file.write_all(chunk).map_err(|error| {
            DownloadError::Download(format!(
                "Could not write {}: {error}",
                self.part_path.display()
            ))
        })?;
        self.hasher.update(chunk);
        self.written = next;
        Ok(())
    }

    /// Verifies the exact length and SHA-256, then renames `.part` to final.
    ///
    /// This is the only function that performs the rename. On any mismatch it
    /// returns an error and the `.part` file is removed by [`Drop`].
    pub fn finish(mut self) -> Result<PathBuf, String> {
        self.finish_inner()
            .map_err(|error| error.message().to_owned())
    }

    /// Typed finish used by the stage-mapped update flow.
    fn finish_typed(mut self) -> Result<PathBuf, DownloadError> {
        self.finish_inner()
    }

    fn finish_inner(&mut self) -> Result<PathBuf, DownloadError> {
        let Some(mut file) = self.file.take() else {
            return Err(DownloadError::Download(format!(
                "{} has already finished downloading.",
                self.name
            )));
        };
        if let Err(error) = file.flush() {
            drop(file);
            return Err(DownloadError::Download(format!(
                "Could not flush {}: {error}",
                self.part_path.display()
            )));
        }
        drop(file);

        if self.written != self.expected_size {
            return Err(DownloadError::Download(format!(
                "Downloading {} ended after {} of {} bytes.",
                self.name, self.written, self.expected_size
            )));
        }

        let digest = self.hasher.finalize_reset();
        let mut actual = [0u8; 32];
        actual.copy_from_slice(&digest);
        if actual != self.expected_hash {
            return Err(DownloadError::Verify(format!(
                "{} failed SHA-256 verification; the download was discarded.",
                self.name
            )));
        }

        // On Windows `fs::rename` replaces an existing destination. If the
        // rename fails, the previous verified file stays untouched and `Drop`
        // removes the `.part` file.
        if let Err(error) = fs::rename(&self.part_path, &self.final_path) {
            return Err(DownloadError::Download(format!(
                "Could not move the verified installer into {}: {error}",
                self.final_path.display()
            )));
        }

        self.committed = true;
        Ok(self.final_path.clone())
    }
}

impl Drop for VerifiedDownload {
    fn drop(&mut self) {
        // Close the handle before deleting: Windows will not remove an open file.
        let _ = self.file.take();
        if !self.committed {
            let _ = fs::remove_file(&self.part_path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    const HELLO_SHA256: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

    fn hash(hex: &str) -> [u8; 32] {
        sums::parse_api_digest(&format!("sha256:{hex}")).expect("valid test digest")
    }

    fn asset(name: &str, size: u64, digest: Option<&str>) -> ReleaseAsset {
        ReleaseAsset {
            name: name.to_owned(),
            size,
            url: format!("https://example.test/{name}"),
            digest: digest.map(str::to_owned),
        }
    }

    fn asset_with_url(name: &str, size: u64, url: String) -> ReleaseAsset {
        ReleaseAsset {
            name: name.to_owned(),
            size,
            url,
            digest: None,
        }
    }

    #[test]
    fn setup_asset_name_uses_the_release_version() {
        assert_eq!(
            setup_asset_name("1.2.0"),
            "fruiterra-gc-1.2.0-windows-x64-setup.exe"
        );
        assert_eq!(
            setup_asset_name("1.2.0-beta.1"),
            "fruiterra-gc-1.2.0-beta.1-windows-x64-setup.exe"
        );
    }

    #[test]
    fn selects_the_exact_setup_asset() {
        let assets = vec![
            asset("fruiterra-gc-1.2.0-windows-x64-portable.zip", 10, None),
            asset("fruiterra-gc-1.2.0-windows-x64-setup.exe.bak", 11, None),
            asset("fruiterra-gc-1.1.0-windows-x64-setup.exe", 12, None),
            asset("fruiterra-gc-1.2.0-windows-x64-setup.exe", 13, None),
            asset("SHA256SUMS.txt", 14, None),
        ];
        let selected = select_setup_asset(&assets, "1.2.0").expect("exact asset");
        assert_eq!(selected.name, "fruiterra-gc-1.2.0-windows-x64-setup.exe");
        assert_eq!(selected.size, 13);
    }

    #[test]
    fn rejects_similar_but_wrong_setup_asset_names() {
        let assets = vec![
            asset("fruiterra-gc-1.2.0-windows-x64-setup (1).exe", 10, None),
            asset("fruiterra-gc-1.2.0-windows-x64-setup.exe.part", 11, None),
            asset("fruiterra-gc-1.2.0-windows-x64-portable.zip", 12, None),
            asset("Fruiterra-gc-1.2.0-windows-x64-setup.exe", 13, None),
        ];
        let error = select_setup_asset(&assets, "1.2.0").expect_err("no exact match");
        assert!(
            error.contains("fruiterra-gc-1.2.0-windows-x64-setup.exe"),
            "{error}"
        );
    }

    #[test]
    fn reports_a_missing_setup_asset() {
        let error = select_setup_asset(&[], "1.2.0").expect_err("no assets");
        assert!(error.contains("no installer asset"), "{error}");
    }

    #[test]
    fn selects_only_the_exact_sums_asset() {
        let assets = vec![
            asset("SHA256SUMS.txt.sig", 1, None),
            asset("SHA256SUMS.txt", 2, None),
            asset("SHA256SUMS.txt.asc", 3, None),
        ];
        let selected = select_sums_asset(&assets).expect("exact manifest");
        assert_eq!(selected.name, "SHA256SUMS.txt");
        assert_eq!(selected.size, 2);
        assert!(select_sums_asset(&assets[..1]).is_err());
    }

    #[test]
    fn resolves_the_hash_from_the_sums_manifest() {
        let entries = vec![SumEntry {
            hash: hash(ABC_SHA256),
            name: "fruiterra-gc-1.2.0-windows-x64-setup.exe".to_owned(),
        }];
        let installer = asset("fruiterra-gc-1.2.0-windows-x64-setup.exe", 3, None);
        assert_eq!(
            resolve_expected_hash(&installer, &entries).expect("sums hash"),
            hash(ABC_SHA256)
        );
    }

    #[test]
    fn rejects_an_asset_missing_from_the_sums_manifest() {
        let entries = vec![SumEntry {
            hash: hash(ABC_SHA256),
            name: "fruiterra-gc-1.2.0-windows-x64-portable.zip".to_owned(),
        }];
        let installer = asset("fruiterra-gc-1.2.0-windows-x64-setup.exe", 3, None);
        let error = resolve_expected_hash(&installer, &entries).expect_err("not listed");
        assert!(error.contains("is not listed in SHA256SUMS.txt"), "{error}");
    }

    #[test]
    fn cross_checks_a_matching_github_digest() {
        let entries = vec![SumEntry {
            hash: hash(ABC_SHA256),
            name: "fruiterra-gc-1.2.0-windows-x64-setup.exe".to_owned(),
        }];
        let installer = asset(
            "fruiterra-gc-1.2.0-windows-x64-setup.exe",
            3,
            Some(&format!("sha256:{ABC_SHA256}")),
        );
        assert_eq!(
            resolve_expected_hash(&installer, &entries).expect("matching digest"),
            hash(ABC_SHA256)
        );
    }

    #[test]
    fn rejects_a_mismatched_github_digest() {
        let entries = vec![SumEntry {
            hash: hash(ABC_SHA256),
            name: "fruiterra-gc-1.2.0-windows-x64-setup.exe".to_owned(),
        }];
        let installer = asset(
            "fruiterra-gc-1.2.0-windows-x64-setup.exe",
            3,
            Some(&format!("sha256:{HELLO_SHA256}")),
        );
        let error = resolve_expected_hash(&installer, &entries).expect_err("digest mismatch");
        assert!(error.contains("does not match"), "{error}");
    }

    #[test]
    fn rejects_a_malformed_github_digest() {
        let entries = vec![SumEntry {
            hash: hash(ABC_SHA256),
            name: "fruiterra-gc-1.2.0-windows-x64-setup.exe".to_owned(),
        }];
        let installer = asset(
            "fruiterra-gc-1.2.0-windows-x64-setup.exe",
            3,
            Some("sha256:not-hex"),
        );
        assert!(resolve_expected_hash(&installer, &entries).is_err());
    }

    #[test]
    fn renames_the_part_file_only_after_the_hash_matches() {
        let dir = tempfile::tempdir().expect("temp dir");
        let final_path = dir.path().join("setup.exe");
        let part_path = dir.path().join("setup.exe.part");

        let mut writer =
            VerifiedDownload::new(dir.path(), "setup.exe", hash(ABC_SHA256), 3).unwrap();
        assert!(part_path.exists());
        assert!(!final_path.exists());

        writer.feed(b"a").unwrap();
        writer.feed(b"bc").unwrap();
        assert!(!final_path.exists(), "not renamed before finish");

        let verified = writer.finish().expect("verified upload");
        assert_eq!(verified, final_path);
        assert_eq!(fs::read(&final_path).unwrap(), b"abc");
        assert!(!part_path.exists());
    }

    #[test]
    fn dropping_without_finishing_removes_the_part_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        let part_path = dir.path().join("setup.exe.part");
        {
            let mut writer =
                VerifiedDownload::new(dir.path(), "setup.exe", hash(ABC_SHA256), 3).unwrap();
            writer.feed(b"ab").unwrap();
            assert!(part_path.exists());
        }
        assert!(!part_path.exists());
        assert!(!dir.path().join("setup.exe").exists());
    }

    #[test]
    fn rejects_a_hash_mismatch_and_removes_the_part_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        let part_path = dir.path().join("setup.exe.part");
        let final_path = dir.path().join("setup.exe");
        let mut writer =
            VerifiedDownload::new(dir.path(), "setup.exe", hash(ABC_SHA256), 3).unwrap();
        writer.feed(b"abd").unwrap();
        let error = writer.finish().expect_err("hash mismatch");
        assert!(error.contains("SHA-256"), "{error}");
        assert!(!part_path.exists());
        assert!(!final_path.exists());
    }

    #[test]
    fn keeps_an_earlier_final_file_until_verification_succeeds() {
        let dir = tempfile::tempdir().expect("temp dir");
        let final_path = dir.path().join("setup.exe");
        fs::write(&final_path, b"old").unwrap();

        let mut bad = VerifiedDownload::new(dir.path(), "setup.exe", hash(ABC_SHA256), 3).unwrap();
        bad.feed(b"abd").unwrap();
        assert!(bad.finish().is_err());
        assert_eq!(fs::read(&final_path).unwrap(), b"old");

        let mut good = VerifiedDownload::new(dir.path(), "setup.exe", hash(ABC_SHA256), 3).unwrap();
        good.feed(b"abc").unwrap();
        good.finish().expect("verified replacement");
        assert_eq!(fs::read(&final_path).unwrap(), b"abc");
    }

    #[test]
    fn aborts_and_cleans_up_when_more_bytes_arrive_than_expected() {
        let dir = tempfile::tempdir().expect("temp dir");
        let part_path = dir.path().join("setup.exe.part");
        let mut writer =
            VerifiedDownload::new(dir.path(), "setup.exe", hash(ABC_SHA256), 3).unwrap();
        let error = writer.feed(b"abcd").expect_err("too many bytes");
        assert!(
            error.contains("larger than the expected 3 bytes"),
            "{error}"
        );
        drop(writer);
        assert!(!part_path.exists());

        let mut split =
            VerifiedDownload::new(dir.path(), "setup.exe", hash(ABC_SHA256), 3).unwrap();
        split.feed(b"ab").unwrap();
        assert!(split.feed(b"cd").is_err());
        drop(split);
        assert!(!part_path.exists());
    }

    #[test]
    fn rejects_a_short_stream_at_finish() {
        let dir = tempfile::tempdir().expect("temp dir");
        let part_path = dir.path().join("setup.exe.part");
        let mut writer =
            VerifiedDownload::new(dir.path(), "setup.exe", hash(ABC_SHA256), 3).unwrap();
        writer.feed(b"ab").unwrap();
        let error = writer.finish().expect_err("short stream");
        assert!(error.contains("2 of 3 bytes"), "{error}");
        assert!(!part_path.exists());
    }

    #[test]
    fn rejects_an_invalid_expected_size_or_file_name() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert!(
            VerifiedDownload::new(dir.path(), "setup.exe", hash(ABC_SHA256), 0).is_err(),
            "zero size"
        );
        assert!(
            VerifiedDownload::new(
                dir.path(),
                "setup.exe",
                hash(ABC_SHA256),
                MAX_DOWNLOAD_BYTES + 1,
            )
            .is_err(),
            "oversized"
        );
        for bad_name in [
            "",
            ".",
            "..",
            "../escape.exe",
            "sub/setup.exe",
            "sub\\setup.exe",
        ] {
            assert!(
                VerifiedDownload::new(dir.path(), bad_name, hash(ABC_SHA256), 3).is_err(),
                "{bad_name:?}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_failed_rename_leaves_the_previous_verified_file_in_place() {
        use std::fs::OpenOptions;
        use std::os::windows::fs::OpenOptionsExt;

        let dir = tempfile::tempdir().expect("temp dir");
        let final_path = dir.path().join("setup.exe");
        let part_path = dir.path().join("setup.exe.part");
        fs::write(&final_path, b"old-verified").unwrap();
        // Deny sharing/deletion on the destination so rename-replace fails.
        let hold = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&final_path)
            .expect("hold destination");

        let mut writer =
            VerifiedDownload::new(dir.path(), "setup.exe", hash(ABC_SHA256), 3).unwrap();
        writer.feed(b"abc").unwrap();
        let error = writer
            .finish()
            .expect_err("rename must fail while the destination is locked");
        assert!(error.contains("move the verified installer"), "{error}");
        drop(hold);
        assert_eq!(
            fs::read(&final_path).unwrap(),
            b"old-verified",
            "the previous verified installer must survive a failed rename"
        );
        assert!(!part_path.exists(), "Drop removes the .part after failure");
    }

    #[test]
    fn download_timeouts_apply_connect_read_and_header_bounds() {
        assert_eq!(DOWNLOAD_TIMEOUTS.connect, Duration::from_secs(30));
        assert_eq!(DOWNLOAD_TIMEOUTS.read, Duration::from_secs(30));
        assert_eq!(DOWNLOAD_TIMEOUTS.header, Duration::from_secs(30));
        assert_eq!(DOWNLOAD_TIMEOUTS.stall, Duration::from_secs(30));
        assert_eq!(DOWNLOAD_TIMEOUTS.total, Duration::from_secs(5 * 60));
        let _client = download_client_with_timeouts(DOWNLOAD_TIMEOUTS).expect("client");
        let _production = download_client().expect("production client");
    }

    #[tokio::test]
    async fn header_timeout_bounds_a_stalled_send() {
        let pending = std::future::pending::<Result<reqwest::Response, reqwest::Error>>();
        let started = std::time::Instant::now();
        let error = send_with_header_timeout("setup.exe", pending, Duration::from_millis(20))
            .await
            .expect_err("a pending send must time out");
        assert!(error.contains("timed out"), "{error}");
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "elapsed {:?}",
            started.elapsed()
        );
    }

    #[tokio::test]
    async fn sums_path_times_out_waiting_for_response_headers() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback");
        let address = listener.local_addr().expect("address");
        let server = tokio::spawn(async move {
            if let Ok((stream, _)) = listener.accept().await {
                // Accept the connection and never send response headers.
                tokio::time::sleep(Duration::from_secs(5)).await;
                drop(stream);
            }
        });
        let timeouts = DownloadTimeouts {
            connect: Duration::from_secs(1),
            // Keep the reqwest per-read timeout above the header timeout so
            // this test exercises our explicit header bound.
            read: Duration::from_millis(500),
            header: Duration::from_millis(100),
            stall: Duration::from_millis(100),
            total: Duration::from_secs(1),
        };
        let client = download_client_with_timeouts(timeouts).expect("client");
        let asset = asset_with_url(
            "SHA256SUMS.txt",
            3,
            format!("http://{address}/SHA256SUMS.txt"),
        );
        let started = std::time::Instant::now();
        let error = fetch_sums_text_with_header_timeout(&client, &asset, timeouts.header)
            .await
            .expect_err("slow response headers must time out");
        assert!(error.contains("timed out"), "{error}");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "elapsed {:?}",
            started.elapsed()
        );
        server.abort();
    }

    #[tokio::test]
    async fn client_read_timeout_bounds_slow_response_headers_by_itself() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback");
        let address = listener.local_addr().expect("address");
        let server = tokio::spawn(async move {
            if let Ok((stream, _)) = listener.accept().await {
                tokio::time::sleep(Duration::from_secs(5)).await;
                drop(stream);
            }
        });
        let timeouts = DownloadTimeouts {
            connect: Duration::from_secs(1),
            read: Duration::from_millis(100),
            header: Duration::from_secs(5),
            stall: Duration::from_millis(500),
            total: Duration::from_secs(5),
        };
        let client = download_client_with_timeouts(timeouts).expect("client");
        let started = std::time::Instant::now();
        // Bypass the explicit header wrapper: the reqwest read timeout alone
        // must bound the wait for response headers.
        let result = client.get(format!("http://{address}/slow")).send().await;
        assert!(result.is_err(), "read_timeout should fail the slow request");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "elapsed {:?}",
            started.elapsed()
        );
        server.abort();
    }

    #[tokio::test]
    async fn download_progress_reports_bytes_and_cancel_removes_part() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let address = listener.local_addr().expect("address");
        let server = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buffer = [0u8; 1024];
                let _ = std::io::Read::read(&mut stream, &mut buffer);
                let _ = std::io::Write::write_all(
                    &mut stream,
                    b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nabc",
                );
                let _ = std::io::Write::flush(&mut stream);
            }
        });
        let dir = tempfile::tempdir().expect("temp dir");
        let client = reqwest::Client::builder().build().expect("client");
        let name = "fruiterra-gc-9.9.9-windows-x64-setup.exe";
        let installer = ReleaseAsset {
            name: name.to_owned(),
            size: 3,
            url: format!("http://{address}/setup.exe"),
            digest: None,
        };
        let entries = vec![SumEntry {
            hash: hash(ABC_SHA256),
            name: name.to_owned(),
        }];
        let cancel = CancelFlag::new();
        let mut events = Vec::new();
        let mut progress = |received: u64, total: u64| {
            events.push((received, total));
            if received > 0 {
                cancel.cancel();
            }
        };
        let result = download_and_verify_with_progress(
            &client,
            &installer,
            &entries,
            dir.path(),
            &cancel,
            &mut progress,
        )
        .await;
        assert_eq!(result, Err(DownloadError::Cancelled));
        assert!(events.contains(&(0, 3)), "{events:?}");
        assert!(
            events.iter().any(|(received, _)| *received > 0),
            "{events:?}"
        );
        assert!(!dir.path().join(format!("{name}.part")).exists());
        assert!(!dir.path().join(name).exists());
        let _ = server.join();
    }

    #[derive(Clone, Default)]
    struct CaptureWriter(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for CaptureWriter {
        fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .expect("capture buffer")
                .extend_from_slice(buffer);
            Ok(buffer.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CaptureWriter {
        type Writer = CaptureWriter;

        fn make_writer(&'a self) -> Self::Writer {
            self.clone()
        }
    }

    #[test]
    fn missing_github_digest_logs_a_warning() {
        let writer = CaptureWriter::default();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::WARN)
            .with_ansi(false)
            .with_writer(writer.clone())
            .finish();
        let entries = vec![SumEntry {
            hash: hash(ABC_SHA256),
            name: "fruiterra-gc-1.2.0-windows-x64-setup.exe".to_owned(),
        }];
        let installer = asset("fruiterra-gc-1.2.0-windows-x64-setup.exe", 3, None);
        let resolved = tracing::subscriber::with_default(subscriber, || {
            resolve_expected_hash(&installer, &entries)
        });
        assert!(resolved.is_ok());
        let output = String::from_utf8(writer.0.lock().unwrap().clone()).expect("utf-8 logs");
        assert!(output.contains("no digest"), "warning missing: {output}");
        assert!(
            output.contains("fruiterra-gc-1.2.0-windows-x64-setup.exe"),
            "{output}"
        );
    }
}
