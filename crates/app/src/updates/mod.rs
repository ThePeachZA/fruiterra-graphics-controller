//! Release update checks and the auto-install staging helpers.
//!
//! Phase 1 (shipped) checks GitHub Releases and notifies the user; its public
//! API is re-exported here unchanged. Phase 2 (staged here, not wired to the
//! UI yet) adds install-type detection, `SHA256SUMS.txt` verification, a
//! streaming verified download into `<data root>\updates\`, and a detached
//! PowerShell handoff with an attempt marker and result file.
//!
//! QA/test seams:
//! - `FGC_UPDATE_CHECK_URL` replaces the release JSON endpoint.
//! - `FGC_UPDATE_DRY_RUN` stages everything but does not spawn the handoff
//!   script; the exact command line is logged and returned.

pub mod detect;
pub mod download;
pub mod handoff;
mod release;
pub mod sums;

use std::fmt;
use std::path::{Path, PathBuf};

pub use download::{CancelFlag, DownloadError};
#[allow(unused_imports)] // Public API kept intact for the phase-1 callers and tests.
pub use release::{
    LATEST_RELEASE_URL, RELEASES_URL, ReleaseAsset, ReleaseInfo, UpdateStatus,
    check_latest_release, compare_to_current, parse_tag, release_note_line,
};

/// Outcome of an automatic update attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateAttempt {
    /// This install cannot auto-update; keep the phase-1 notification notice.
    NotificationOnly {
        /// Human-readable reason shown alongside the manual release link.
        reason: String,
    },
    /// `FGC_UPDATE_DRY_RUN` was set: the flow did everything except spawn the
    /// script and exit.
    DryRun {
        /// Exact handoff command line that would have been spawned.
        command_line: String,
    },
    /// The detached handoff script was started. The app layer must flush state
    /// and shut down cleanly; this function never hard-exits the process.
    Launched {
        /// Exact handoff command line that was started.
        command_line: String,
        /// Process id of the spawned PowerShell process.
        pid: u32,
    },
}

/// Stage-tagged error from the split update flow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateError {
    /// The user cancelled during the prepare/download phase.
    Cancelled,
    /// A precondition refused the attempt (not newer, marker present, or
    /// unsupported install type).
    Refused(String),
    /// Network acquisition, timeout/stall, incomplete transfer, or local write.
    Download(String),
    /// Asset selection, manifest/digest, expected-size, or hash mismatch.
    Verify(String),
    /// Handoff script/marker creation or install launch failure.
    Install(String),
}

impl UpdateError {
    fn from_download(error: DownloadError) -> Self {
        match error {
            DownloadError::Cancelled => Self::Cancelled,
            DownloadError::Download(message) => Self::Download(message),
            DownloadError::Verify(message) => Self::Verify(message),
        }
    }
}

impl fmt::Display for UpdateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => formatter.write_str("Update cancelled."),
            Self::Refused(message)
            | Self::Download(message)
            | Self::Verify(message)
            | Self::Install(message) => formatter.write_str(message),
        }
    }
}

/// Verified installer ready for the launch phase.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedUpdate {
    /// Version the installer updates to.
    pub attempted_version: String,
    /// Detected install kind at prepare time.
    pub install_kind: detect::InstallKind,
    /// Per-user install folder for `/D=`.
    pub install_dir: PathBuf,
    /// Verified installer path in the staging folder.
    pub installer_path: PathBuf,
    /// Release page URL from the release check.
    pub release_url: String,
}

/// Prepare phase: detect the install, check preconditions, resolve the exact
/// installer asset, fetch `SHA256SUMS.txt`, and download+verify with progress
/// and cooperative cancellation.
#[allow(dead_code)]
pub async fn prepare_update<F>(
    release: &ReleaseInfo,
    cancel: &CancelFlag,
    progress: &mut F,
) -> Result<PreparedUpdate, UpdateError>
where
    F: FnMut(u64, u64),
{
    let install_kind = detect::detect_install();
    prepare_update_with_kind(release, install_kind, cancel, progress).await
}

/// Prepare phase with a previously detected install kind (so the UI computes
/// detection once at startup).
pub async fn prepare_update_with_kind<F>(
    release: &ReleaseInfo,
    install_kind: detect::InstallKind,
    cancel: &CancelFlag,
    progress: &mut F,
) -> Result<PreparedUpdate, UpdateError>
where
    F: FnMut(u64, u64),
{
    let staging_dir = handoff::updates_dir().map_err(UpdateError::Download)?;
    check_update_preconditions(release, &staging_dir).map_err(UpdateError::Refused)?;
    let install_dir = match &install_kind {
        detect::InstallKind::PerUserInstalled { install_dir } => install_dir.clone(),
        detect::InstallKind::PerMachineInstalled
        | detect::InstallKind::Portable
        | detect::InstallKind::Unknown { .. }
        | detect::InstallKind::DevelopmentBuild => {
            return Err(UpdateError::Refused(
                "This install type cannot auto-update.".to_owned(),
            ));
        }
    };
    let version = release
        .version
        .as_ref()
        .ok_or_else(|| format!("Could not read the release version ({}).", release.tag))
        .map_err(UpdateError::Verify)?;
    let version_text = version.to_string();
    if cancel.is_cancelled() {
        return Err(UpdateError::Cancelled);
    }

    let installer_asset = download::select_setup_asset(&release.assets, &version_text)
        .map_err(UpdateError::Verify)?;
    if installer_asset.size == 0 {
        return Err(UpdateError::Verify(format!(
            "GitHub reported no size for {}.",
            installer_asset.name
        )));
    }
    if installer_asset.size > download::MAX_DOWNLOAD_BYTES {
        return Err(UpdateError::Verify(format!(
            "{} is larger than the {} byte download limit.",
            installer_asset.name,
            download::MAX_DOWNLOAD_BYTES
        )));
    }
    progress(0, installer_asset.size);

    let sums_asset = download::select_sums_asset(&release.assets).map_err(UpdateError::Verify)?;
    let client = download::download_client().map_err(UpdateError::Download)?;
    let sums_text = download::fetch_sums_text_cancellable(&client, sums_asset, cancel)
        .await
        .map_err(UpdateError::from_download)?;
    let entries = sums::parse_sums(&sums_text).map_err(UpdateError::Verify)?;
    let installer_path = download::download_and_verify_with_progress(
        &client,
        installer_asset,
        &entries,
        &staging_dir,
        cancel,
        progress,
    )
    .await
    .map_err(UpdateError::from_download)?;
    if cancel.is_cancelled() {
        let _ = std::fs::remove_file(&installer_path);
        return Err(UpdateError::Cancelled);
    }

    Ok(PreparedUpdate {
        attempted_version: version_text,
        install_kind,
        install_dir,
        installer_path,
        release_url: release.url.clone(),
    })
}

/// Launch phase: write the handoff script, write `attempt.json`, spawn the
/// detached script (or return the dry-run command line), and return the
/// existing [`UpdateAttempt`] outcome for the app layer to handle.
pub fn launch_prepared_update(prepared: &PreparedUpdate) -> Result<UpdateAttempt, UpdateError> {
    let staging_dir = handoff::updates_dir().map_err(UpdateError::Install)?;
    let app_exe = std::env::current_exe().map_err(|error| {
        UpdateError::Install(format!("Could not locate the running executable: {error}"))
    })?;
    let script_path = staging_dir.join(handoff::SCRIPT_FILE_NAME);
    handoff::write_handoff_script(&script_path).map_err(UpdateError::Install)?;
    let params = handoff::HandoffParams {
        app_pid: std::process::id(),
        installer_path: prepared.installer_path.clone(),
        install_dir: prepared.install_dir.clone(),
        app_exe_path: app_exe,
        result_path: staging_dir.join(handoff::RESULT_FILE_NAME),
        attempted_version: prepared.attempted_version.clone(),
    };
    let marker =
        handoff::AttemptMarker::new(prepared.attempted_version.clone(), std::process::id());
    let outcome = handoff::launch_handoff_with_attempt_marker(&staging_dir, &marker, || {
        handoff::launch_handoff(&script_path, &params)
    })
    .map_err(UpdateError::Install)?;
    Ok(attempt_from_outcome(outcome))
}

/// Runs the complete automatic update flow as a thin wrapper over the two
/// phases. The UI drives [`prepare_update_with_kind`] and
/// [`launch_prepared_update`] separately so it can show progress and cancel.
#[allow(dead_code)] // Keep the phase-1 entry point available for tests/tools.
pub async fn auto_install(release: &ReleaseInfo) -> Result<UpdateAttempt, String> {
    let cancel = CancelFlag::new();
    let install_kind = detect::detect_install();
    if !install_kind.is_installable() {
        return Ok(UpdateAttempt::NotificationOnly {
            reason: "This copy is not a per-user installed build.".to_owned(),
        });
    }
    let mut progress = |_, _| {};
    let prepared = prepare_update_with_kind(release, install_kind, &cancel, &mut progress)
        .await
        .map_err(|error| error.to_string())?;
    launch_prepared_update(&prepared).map_err(|error| error.to_string())
}

/// Refuses a release that is not newer than the running version and refuses
/// while an unresolved attempt marker exists.
fn check_update_preconditions(release: &ReleaseInfo, staging_dir: &Path) -> Result<(), String> {
    if !compare_to_current(release.clone()).is_available() {
        return Err(format!(
            "The release {} is not newer than the installed version {}.",
            release.tag,
            fgc_core::VERSION
        ));
    }
    handoff::ensure_no_attempt_marker(staging_dir)
}

/// Maps a handoff outcome into the caller-facing attempt result.
fn attempt_from_outcome(outcome: handoff::HandoffOutcome) -> UpdateAttempt {
    match outcome {
        handoff::HandoffOutcome::DryRun { command_line } => UpdateAttempt::DryRun { command_line },
        handoff::HandoffOutcome::Launched { command_line, pid } => {
            UpdateAttempt::Launched { command_line, pid }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str) -> ReleaseInfo {
        ReleaseInfo {
            tag: tag.to_owned(),
            version: parse_tag(tag),
            name: String::new(),
            url: "https://example.test/release".to_owned(),
            notes: String::new(),
            published_at: String::new(),
            assets: Vec::new(),
        }
    }

    #[test]
    fn refuses_a_release_that_is_not_newer_than_the_running_version() {
        let dir = tempfile::tempdir().expect("temp dir");
        let older = check_update_preconditions(&release("v0.1.0"), dir.path());
        assert!(older.unwrap_err().contains("not newer"));

        let same_tag = format!("v{}", fgc_core::VERSION);
        let same = check_update_preconditions(&release(&same_tag), dir.path());
        assert!(same.unwrap_err().contains("not newer"));

        let invalid = check_update_preconditions(&release("not-a-version"), dir.path());
        assert!(invalid.unwrap_err().contains("not newer"));

        assert!(check_update_preconditions(&release("v99.0.0"), dir.path()).is_ok());
    }

    #[test]
    fn refuses_a_new_attempt_while_an_attempt_marker_exists() {
        let dir = tempfile::tempdir().expect("temp dir");
        let newer = release("v99.0.0");
        assert!(check_update_preconditions(&newer, dir.path()).is_ok());

        let marker = handoff::AttemptMarker::new("99.0.0", 4242);
        handoff::write_attempt_marker(&handoff::attempt_marker_path(dir.path()), &marker).unwrap();
        let error = check_update_preconditions(&newer, dir.path())
            .expect_err("existing marker must refuse a new attempt");
        assert!(error.contains("already pending"), "{error}");
    }

    #[test]
    fn maps_handoff_outcomes_to_update_attempts() {
        let launched = attempt_from_outcome(handoff::HandoffOutcome::Launched {
            command_line: "powershell.exe -File handoff.ps1".to_owned(),
            pid: 77,
        });
        assert_eq!(
            launched,
            UpdateAttempt::Launched {
                command_line: "powershell.exe -File handoff.ps1".to_owned(),
                pid: 77,
            }
        );
        let dry_run = attempt_from_outcome(handoff::HandoffOutcome::DryRun {
            command_line: "powershell.exe -File handoff.ps1".to_owned(),
        });
        assert_eq!(
            dry_run,
            UpdateAttempt::DryRun {
                command_line: "powershell.exe -File handoff.ps1".to_owned(),
            }
        );
    }

    #[test]
    fn the_module_never_hard_exits_the_process() {
        let source = include_str!("mod.rs");
        let forbidden = ["std", "::", "process", "::", "exit"].concat();
        assert!(
            !source.contains(&forbidden),
            "auto_install must return Launched instead of exiting the process"
        );
    }
}
