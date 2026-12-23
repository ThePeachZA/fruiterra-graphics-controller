//! GitHub release update checks.
//!
//! On startup (when enabled in Settings) and on demand, the app asks the GitHub
//! Releases API for the latest published release and compares it with the
//! installed version. Phase 1 is notification-only: a newer release raises a
//! dismissible banner with a link to the release page, and nothing is
//! downloaded or installed automatically.
//!
//! QA/test seam: `FGC_UPDATE_CHECK_URL` replaces the releases endpoint (for
//! example with a local fixture server). It is not used in normal operation.
//!
//! Phase 2 staging helpers live in the sibling modules; this module keeps the
//! phase-1 public API unchanged.

use std::time::Duration;

use reqwest::header::{ACCEPT, HeaderMap, HeaderValue};

/// GitHub Releases API endpoint for the latest published release.
pub const RELEASES_URL: &str =
    "https://api.github.com/repos/ThePeachZA/fruiterra-graphics-controller/releases/latest";

/// Canonical latest-release page used when the exact release URL is not
/// persisted (for example after a failed next-launch install result).
pub const LATEST_RELEASE_URL: &str =
    "https://github.com/ThePeachZA/fruiterra-graphics-controller/releases/latest";

/// QA/test seam: environment variable that overrides the release endpoint.
const UPDATE_CHECK_URL_ENV: &str = "FGC_UPDATE_CHECK_URL";

/// User agent sent with the release request.
///
/// The GitHub API rejects requests that do not identify a user agent.
pub(crate) const USER_AGENT: &str = "fruiterra-graphics-controller";

/// Timeout applied to a single release check.
const CHECK_TIMEOUT: Duration = Duration::from_secs(10);

/// Maximum number of release-note characters kept for display.
const MAX_NOTES_CHARS: usize = 500;

/// One downloadable file attached to a release.
///
/// The asset list is parsed now so the later install phase does not need to
/// change the API shape; phase 1 only links to the release page.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub struct ReleaseAsset {
    /// File name as published on the release.
    pub name: String,
    /// Size in bytes.
    pub size: u64,
    /// Download URL.
    pub url: String,
    /// GitHub's SHA-256 digest in `sha256:<hex>` form, when the API provides it.
    // phase 2 cross-checks this against `SHA256SUMS.txt`.
    pub digest: Option<String>,
}

/// The latest published release as reported by GitHub.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    /// Release tag, such as `v1.2.0`.
    pub tag: String,
    /// Parsed version, when the tag is valid semantic versioning.
    pub version: Option<semver::Version>,
    /// Release title.
    pub name: String,
    /// Release page URL.
    pub url: String,
    /// Release notes, trimmed and truncated.
    pub notes: String,
    /// Publication timestamp as reported by GitHub.
    pub published_at: String,
    /// Attached files.
    pub assets: Vec<ReleaseAsset>,
}

/// Result of the most recent update check.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateStatus {
    /// No check has run yet.
    #[default]
    Idle,
    /// A check is in flight.
    Checking,
    /// The installed version is current.
    UpToDate {
        /// Installed version.
        current: String,
        /// Latest published version.
        latest: String,
    },
    /// A newer release is available.
    Available {
        /// Installed version.
        current: String,
        /// Newer version.
        latest: String,
        /// Release page URL.
        url: String,
        /// Release notes.
        notes: String,
    },
    /// The check failed.
    Failed {
        /// Human-readable reason.
        message: String,
    },
}

impl UpdateStatus {
    /// True when a newer release is available.
    #[must_use]
    pub const fn is_available(&self) -> bool {
        matches!(self, Self::Available { .. })
    }

    /// Short human-readable summary for the Settings panel.
    #[must_use]
    pub fn summary(&self) -> String {
        match self {
            Self::Idle => "Not checked yet.".to_owned(),
            Self::Checking => "Checking for updates…".to_owned(),
            Self::UpToDate { current, .. } => format!("Up to date (v{current})."),
            Self::Available { latest, .. } => format!("v{latest} is available."),
            Self::Failed { message } => format!("Could not check for updates: {message}"),
        }
    }
}

/// Parses a release tag such as `v1.2.0` into a semantic version.
///
/// One leading `v` or `V` is stripped before parsing. Returns `None` for tags
/// that are not valid semantic versions.
#[must_use]
pub fn parse_tag(tag: &str) -> Option<semver::Version> {
    let trimmed = tag.trim();
    let without_prefix = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    semver::Version::parse(without_prefix).ok()
}

/// Compares a release with the installed version.
///
/// Returns [`UpdateStatus::Available`] when the release is newer,
/// [`UpdateStatus::UpToDate`] when it is the same or older, and
/// [`UpdateStatus::Failed`] when either version cannot be read.
#[must_use]
pub fn compare_to_current(info: ReleaseInfo) -> UpdateStatus {
    let Some(current) = parse_tag(fgc_core::VERSION) else {
        return UpdateStatus::Failed {
            message: format!(
                "Could not read the installed version ({}).",
                fgc_core::VERSION
            ),
        };
    };
    let Some(latest) = info.version else {
        return UpdateStatus::Failed {
            message: format!("Could not read the release version ({}).", info.tag),
        };
    };

    let current_text = current.to_string();
    let latest_text = latest.to_string();
    if latest > current {
        UpdateStatus::Available {
            current: current_text,
            latest: latest_text,
            url: info.url,
            notes: info.notes,
        }
    } else {
        UpdateStatus::UpToDate {
            current: current_text,
            latest: latest_text,
        }
    }
}

/// Fetches the latest published release from GitHub.
///
/// `FGC_UPDATE_CHECK_URL` replaces [`RELEASES_URL`] when that QA/test variable
/// is set.
pub async fn check_latest_release() -> Result<ReleaseInfo, String> {
    let url = std::env::var(UPDATE_CHECK_URL_ENV)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| RELEASES_URL.to_owned());

    let mut headers = HeaderMap::new();
    headers.insert(
        ACCEPT,
        HeaderValue::from_static("application/vnd.github+json"),
    );
    let client = reqwest::Client::builder()
        .timeout(CHECK_TIMEOUT)
        .user_agent(USER_AGENT)
        .default_headers(headers)
        .build()
        .map_err(|error| format!("Could not create the HTTP client: {error}"))?;

    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|error| format!("Could not check for updates: {error}"))?;

    if !response.status().is_success() {
        return Err(format!("GitHub returned {}.", response.status()));
    }

    let value = response
        .json::<serde_json::Value>()
        .await
        .map_err(|error| format!("Could not read the release response: {error}"))?;

    let info = parse_release(&value)?;

    tracing::info!(
        tag = %info.tag,
        name = %info.name,
        published_at = %info.published_at,
        assets = info.assets.len(),
        "fetched the latest release"
    );

    Ok(info)
}

/// Maps a GitHub Releases API JSON payload into a [`ReleaseInfo`].
///
/// Extracted so the JSON mapping can be unit tested without network access.
fn parse_release(value: &serde_json::Value) -> Result<ReleaseInfo, String> {
    let tag = value
        .get("tag_name")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .ok_or_else(|| "The release response has no tag name.".to_owned())?;

    let name = value
        .get("name")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(tag)
        .to_owned();

    let url = value
        .get("html_url")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .ok_or_else(|| "The release response has no release page URL.".to_owned())?
        .to_owned();

    let notes = value
        .get("body")
        .and_then(serde_json::Value::as_str)
        .map(truncate_notes)
        .unwrap_or_default();

    let published_at = value
        .get("published_at")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned();

    let assets = value
        .get("assets")
        .and_then(serde_json::Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| {
                    let name = entry.get("name").and_then(serde_json::Value::as_str)?;
                    let url = entry
                        .get("browser_download_url")
                        .and_then(serde_json::Value::as_str)?;
                    let size = entry
                        .get("size")
                        .and_then(serde_json::Value::as_u64)
                        .unwrap_or(0);
                    let digest = entry
                        .get("digest")
                        .and_then(serde_json::Value::as_str)
                        .map(str::trim)
                        .filter(|digest| !digest.is_empty())
                        .map(str::to_owned);
                    Some(ReleaseAsset {
                        name: name.to_owned(),
                        size,
                        url: url.to_owned(),
                        digest,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(ReleaseInfo {
        tag: tag.to_owned(),
        version: parse_tag(tag),
        name,
        url,
        notes,
        published_at,
        assets,
    })
}

/// Maximum characters kept from the release-note line shown in the banner.
const MAX_NOTE_LINE_CHARS: usize = 140;

/// Trims release notes and keeps at most [`MAX_NOTES_CHARS`] characters.
fn truncate_notes(notes: &str) -> String {
    let trimmed = notes.trim();
    if trimmed.chars().count() <= MAX_NOTES_CHARS {
        return trimmed.to_owned();
    }
    let mut kept: String = trimmed.chars().take(MAX_NOTES_CHARS).collect();
    kept.push('…');
    kept
}

/// Picks a plain, single-line summary from GitHub release notes.
///
/// Empty lines, ATX headings and list items are skipped in favour of the first
/// ordinary line. When the notes contain no ordinary line, the first list item
/// is used instead. Inline Markdown emphasis markers and backticks are removed,
/// and the result is capped at 140 characters.
#[must_use]
pub fn release_note_line(notes: &str) -> Option<String> {
    let mut fallback: Option<String> = None;
    for raw in notes.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(content) = list_item_content(line) {
            let cleaned = strip_inline_markdown(content);
            if fallback.is_none() && !cleaned.is_empty() {
                fallback = Some(cleaned);
            }
            continue;
        }
        let cleaned = strip_inline_markdown(line);
        if cleaned.is_empty() {
            continue;
        }
        return Some(cap_note_line(cleaned));
    }
    fallback.map(cap_note_line)
}

/// Returns the text after a Markdown list marker, or `None` for a plain line.
fn list_item_content(line: &str) -> Option<&str> {
    if matches!(line.chars().next(), Some('-' | '*' | '+')) {
        return Some(line[1..].trim_start());
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let rest = &line[digits..];
    rest.strip_prefix(". ")
        .or_else(|| rest.strip_prefix(") "))
        .map(str::trim_start)
}

/// Removes inline Markdown emphasis markers and backticks from a line.
fn strip_inline_markdown(line: &str) -> String {
    let mut cleaned = line.replace("**", "").replace("__", "");
    cleaned.retain(|character| !matches!(character, '*' | '_' | '`'));
    cleaned.trim().to_owned()
}

/// Caps a cleaned line at [`MAX_NOTE_LINE_CHARS`] characters with an ellipsis.
fn cap_note_line(line: String) -> String {
    if line.chars().count() <= MAX_NOTE_LINE_CHARS {
        return line;
    }
    let mut capped: String = line.chars().take(MAX_NOTE_LINE_CHARS).collect();
    capped.push('…');
    capped
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
    fn parse_tag_accepts_prefixed_and_bare_versions() {
        assert_eq!(parse_tag("v1.2.0"), Some(semver::Version::new(1, 2, 0)));
        assert_eq!(parse_tag("1.2.0"), Some(semver::Version::new(1, 2, 0)));
        assert_eq!(
            parse_tag("v1.2.0-beta.1"),
            semver::Version::parse("1.2.0-beta.1").ok()
        );
        assert_eq!(parse_tag("not-a-version"), None);
        assert_eq!(parse_tag(""), None);
    }

    #[test]
    fn compare_to_current_flags_a_newer_release() {
        let status = compare_to_current(release("v99.0.0"));
        assert!(status.is_available());
        assert!(matches!(status, UpdateStatus::Available { .. }));
    }

    #[test]
    fn compare_to_current_accepts_the_same_version() {
        let tag = format!("v{}", fgc_core::VERSION);
        let status = compare_to_current(release(&tag));
        assert_eq!(
            status,
            UpdateStatus::UpToDate {
                current: fgc_core::VERSION.to_owned(),
                latest: fgc_core::VERSION.to_owned(),
            }
        );
        assert!(!status.is_available());
    }

    #[test]
    fn compare_to_current_accepts_an_older_version() {
        let status = compare_to_current(release("v0.1.0"));
        assert!(matches!(status, UpdateStatus::UpToDate { .. }));
    }

    #[test]
    fn compare_to_current_rejects_an_unreadable_tag() {
        let status = compare_to_current(release("not-a-version"));
        assert!(matches!(&status, UpdateStatus::Failed { .. }));
        assert!(
            status
                .summary()
                .contains("Could not read the release version")
        );
    }

    #[test]
    fn parses_a_github_release_payload() {
        let payload = json!({
            "tag_name": "v1.2.0",
            "name": "Fruiterra Graphics Controller 1.2.0",
            "html_url": "https://github.com/ThePeachZA/fruiterra-graphics-controller/releases/tag/v1.2.0",
            "body": "  Adds update checks.  ",
            "published_at": "2026-12-01T10:00:00Z",
            "assets": [
                {
                    "name": "fruiterra-gc-1.2.0-setup.exe",
                    "size": 123456,
                    "browser_download_url": "https://example.test/setup.exe",
                    "digest": "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
                },
                {
                    "name": "SHA256SUMS.txt",
                    "size": 200,
                    "browser_download_url": "https://example.test/SHA256SUMS.txt"
                }
            ]
        });

        let info = parse_release(&payload).expect("parse release");
        assert_eq!(info.tag, "v1.2.0");
        assert_eq!(info.version, Some(semver::Version::new(1, 2, 0)));
        assert_eq!(info.name, "Fruiterra Graphics Controller 1.2.0");
        assert_eq!(
            info.url,
            "https://github.com/ThePeachZA/fruiterra-graphics-controller/releases/tag/v1.2.0"
        );
        assert_eq!(info.notes, "Adds update checks.");
        assert_eq!(info.published_at, "2026-12-01T10:00:00Z");
        assert_eq!(info.assets.len(), 2);
        assert_eq!(info.assets[0].name, "fruiterra-gc-1.2.0-setup.exe");
        assert_eq!(info.assets[0].size, 123456);
        assert_eq!(info.assets[0].url, "https://example.test/setup.exe");
        assert_eq!(
            info.assets[0].digest.as_deref(),
            Some("sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(info.assets[1].name, "SHA256SUMS.txt");
        assert_eq!(info.assets[1].digest, None);
    }

    #[test]
    fn release_name_falls_back_to_the_tag() {
        let payload = json!({
            "tag_name": "v1.2.0",
            "name": "",
            "html_url": "https://example.test/release",
        });
        let info = parse_release(&payload).expect("parse release");
        assert_eq!(info.name, "v1.2.0");
        assert!(info.assets.is_empty());
    }

    #[test]
    fn release_note_line_skips_headings() {
        let notes = "# Fruiterra Graphics Controller 1.1.0\nWindows 10/11 x64.\n## What's new";
        assert_eq!(
            release_note_line(notes).as_deref(),
            Some("Windows 10/11 x64.")
        );
    }

    #[test]
    fn release_note_line_prefers_a_plain_line_over_list_items() {
        let notes = "## What's new\n- First item\n* Second item\n+ Third item\n1. Numbered\n2) Also numbered\nPlain summary line.";
        assert_eq!(
            release_note_line(notes).as_deref(),
            Some("Plain summary line.")
        );
    }

    #[test]
    fn release_note_line_strips_inline_markdown() {
        let notes = "**Remote browser control.** Turn on **Local** or _Tailscale_ and `open` it.";
        assert_eq!(
            release_note_line(notes).as_deref(),
            Some("Remote browser control. Turn on Local or Tailscale and open it.")
        );
    }

    #[test]
    fn release_note_line_falls_back_to_a_list_item() {
        let notes = "# Fruiterra Graphics Controller 1.1.0\n- **First** item\n- Second item";
        assert_eq!(release_note_line(notes).as_deref(), Some("First item"));
    }

    #[test]
    fn release_note_line_is_none_for_empty_input() {
        assert_eq!(release_note_line(""), None);
        assert_eq!(release_note_line("   \n  \n"), None);
        assert_eq!(release_note_line("# Only a heading"), None);
    }

    #[test]
    fn release_note_line_caps_long_lines() {
        let long = "a".repeat(150);
        let line = release_note_line(&long).expect("capped note line");
        assert!(line.ends_with('…'));
        assert_eq!(line.chars().count(), 141);

        let exact = "b".repeat(140);
        assert_eq!(release_note_line(&exact), Some(exact));
    }
}
