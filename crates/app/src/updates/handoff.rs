//! Detached installer handoff, staging directory and result file.
//!
//! The running app cannot replace its own executable, so it stages a verified
//! installer and generates a PowerShell script that waits for the app process
//! to exit, runs the installer silently, writes `updates\last-result.json`, and
//! relaunches the app in both success and failure. Every value the script needs
//! is passed explicitly; the script never recomputes the data root.

#![allow(dead_code)] // Wired into the update flow in the next pass.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::download::{PART_SUFFIX, setup_asset_name};

/// Name of the staging folder under the application data root.
pub const UPDATES_DIR_NAME: &str = "updates";

/// Name of the PowerShell handoff script.
pub const SCRIPT_FILE_NAME: &str = "handoff.ps1";

/// Name of the result file written by the handoff script.
pub const RESULT_FILE_NAME: &str = "last-result.json";

/// Name of the marker written before the handoff script is launched.
pub const ATTEMPT_FILE_NAME: &str = "attempt.json";

/// Installer timeout enforced by the handoff script (10 minutes).
pub const INSTALLER_TIMEOUT_MS: u32 = 600_000;

/// UTF-8 BOM written at the start of `handoff.ps1` so Windows PowerShell 5.1
/// decodes the script as UTF-8 instead of the system ANSI code page.
const SCRIPT_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// QA/test seam: when set, the flow stages everything but does not spawn the
/// script; the exact command line is logged and returned instead.
pub const DRY_RUN_ENV: &str = "FGC_UPDATE_DRY_RUN";

/// PowerShell executable used for the detached handoff.
pub const POWERSHELL_EXE: &str = "powershell.exe";

/// The exact PowerShell handoff script.
///
/// Requirements encoded here:
/// - `$AppPid` rather than `$pid` (PowerShell's own automatic variable).
/// - the process wait is wrapped because `Wait-Process` throws when the
///   process has already exited.
/// - `/S` installer arguments are built as one raw string, with `/D=` last and
///   its folder unquoted, as NSIS requires.
/// - the result file is written in both success and failure, then the app is
///   relaunched in both outcomes.
pub const HANDOFF_SCRIPT: &str = r#"param(
    [Parameter(Mandatory = $true)][int]$AppPid,
    [Parameter(Mandatory = $true)][string]$InstallerPath,
    [Parameter(Mandatory = $true)][string]$InstallDir,
    [Parameter(Mandatory = $true)][string]$AppExePath,
    [Parameter(Mandatory = $true)][string]$ResultPath,
    [Parameter(Mandatory = $true)][string]$AttemptedVersion
)

$ErrorActionPreference = 'Stop'

function Write-UpdateResult {
    param(
        [bool]$Ok,
        [int]$ExitCode
    )
    $result = [ordered]@{
        attempted_version = $AttemptedVersion
        exit_code = $ExitCode
        ok = $Ok
        timestamp = [DateTime]::UtcNow.ToString('o')
    }
    $json = $result | ConvertTo-Json -Compress
    $directory = Split-Path -Parent $ResultPath
    if ($directory -and -not (Test-Path -LiteralPath $directory)) {
        New-Item -ItemType Directory -Path $directory -Force | Out-Null
    }
    [System.IO.File]::WriteAllText($ResultPath, $json, [System.Text.UTF8Encoding]::new($false))
}

$exitCode = 1
$ok = $false

try {
    try {
        Wait-Process -Id $AppPid -Timeout 30 -ErrorAction Stop
    } catch {
        # Process not found, already exited, or wait timed out: proceed.
    }

    $installerArgs = "/S /D=$InstallDir"
    $installer = Start-Process -FilePath $InstallerPath -ArgumentList $installerArgs -PassThru
    if (-not $installer.WaitForExit(600000)) {
        try {
            $installer.Kill()
        } catch {
        }
        $exitCode = 1
        $ok = $false
    } else {
        $ok = ($null -ne $installer.ExitCode) -and ($installer.ExitCode -eq 0)
        if ($null -ne $installer.ExitCode) {
            $exitCode = [int]$installer.ExitCode
        } else {
            $exitCode = 1
        }
    }
} catch {
    $exitCode = 1
    $ok = $false
} finally {
    try {
        Write-UpdateResult -Ok $ok -ExitCode $exitCode
    } catch {
    }
    try {
        if (Test-Path -LiteralPath $AppExePath) {
            Start-Process -FilePath $AppExePath | Out-Null
        }
    } catch {
    }
}

exit $exitCode
"#;

/// Explicit values passed to the handoff script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandoffParams {
    /// Process id of the app that must exit before installing.
    pub app_pid: u32,
    /// Verified staged installer path.
    pub installer_path: PathBuf,
    /// Per-user install folder for `/D=`.
    pub install_dir: PathBuf,
    /// Executable to relaunch after the attempt.
    pub app_exe_path: PathBuf,
    /// Where the script writes `last-result.json`.
    pub result_path: PathBuf,
    /// Version the attempt is installing, recorded in the result.
    pub attempted_version: String,
}

/// Exact PowerShell command line for the handoff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandoffCommand {
    /// Executable to run (`powershell.exe`).
    pub program: String,
    /// Arguments passed verbatim to the executable.
    pub args: Vec<String>,
    /// Human-readable command line, for logs and `FGC_UPDATE_DRY_RUN`.
    pub command_line: String,
}

/// How the handoff was handled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandoffOutcome {
    /// `FGC_UPDATE_DRY_RUN` was set: nothing was spawned.
    DryRun {
        /// Exact command line that would have been spawned.
        command_line: String,
    },
    /// The detached PowerShell script was started.
    Launched {
        /// Exact command line that was started.
        command_line: String,
        /// Process id of the spawned PowerShell process.
        pid: u32,
    },
}

/// Result file content written by the handoff script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateResult {
    /// Version the attempted install targeted.
    pub attempted_version: String,
    /// Installer exit code (`1` when the script could not run the installer or
    /// the installer timed out).
    pub exit_code: i32,
    /// True only when the installer produced an exit code and it was zero.
    pub ok: bool,
    /// UTC ISO-8601 timestamp written by the script.
    pub timestamp: String,
}

/// Marker written to `updates\attempt.json` before the handoff is launched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttemptMarker {
    /// Version the attempt is installing.
    pub attempted_version: String,
    /// App process id that launched the attempt.
    pub pid: u32,
    /// Unix timestamp in seconds (no extra time crate is in the app graph).
    pub timestamp: String,
}

impl AttemptMarker {
    /// Creates a marker stamped with the current Unix time in seconds.
    #[must_use]
    pub fn new(attempted_version: impl Into<String>, pid: u32) -> Self {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs().to_string())
            .unwrap_or_else(|_| "0".to_owned());
        Self {
            attempted_version: attempted_version.into(),
            pid,
            timestamp,
        }
    }
}

/// Startup classification of `attempt.json` and `last-result.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reconciliation {
    /// A matching result was consumed and reported success.
    ResultOk {
        /// Consumed result.
        result: UpdateResult,
    },
    /// A matching result was consumed and reported failure.
    ResultFailed {
        /// Consumed result.
        result: UpdateResult,
    },
    /// An attempt marker exists without a matching result; the old version is
    /// still installed. The marker is kept so new attempts stay blocked.
    AttemptWithoutResult {
        /// Marker that is still on disk.
        marker: AttemptMarker,
    },
    /// Neither an attempt marker nor a result exists.
    None,
}

/// Outcome of a staging-folder cleanup sweep.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanupReport {
    /// Files that were removed.
    pub removed: Vec<PathBuf>,
    /// Files that could not be removed and were skipped (for example because
    /// the installer is running or antivirus holds a lock).
    pub skipped: Vec<PathBuf>,
}

/// Staging folder under the application data root, never `%TEMP%`.
pub fn updates_dir() -> Result<PathBuf, String> {
    fgc_core::app_data_dir()
        .map(|root| root.join(UPDATES_DIR_NAME))
        .map_err(|error| format!("Could not resolve the update staging folder: {error}"))
}

/// Path of the result file under the staging folder.
pub fn last_result_path() -> Result<PathBuf, String> {
    Ok(updates_dir()?.join(RESULT_FILE_NAME))
}

/// Path of the generated handoff script under the staging folder.
pub fn handoff_script_path() -> Result<PathBuf, String> {
    Ok(updates_dir()?.join(SCRIPT_FILE_NAME))
}

/// Path of `attempt.json` inside a staging folder.
#[must_use]
pub fn attempt_marker_path(directory: &Path) -> PathBuf {
    directory.join(ATTEMPT_FILE_NAME)
}

/// Writes `attempt.json` atomically enough to record an attempt before launch.
pub fn write_attempt_marker(path: &Path, marker: &AttemptMarker) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "Could not create the update staging folder {}: {error}",
                parent.display()
            )
        })?;
    }
    let value = serde_json::json!({
        "attempted_version": marker.attempted_version,
        "pid": marker.pid,
        "timestamp": marker.timestamp,
    });
    let text = serde_json::to_string(&value)
        .map_err(|error| format!("Could not encode the update attempt marker: {error}"))?;
    fs::write(path, text).map_err(|error| {
        format!(
            "Could not write the update attempt marker {}: {error}",
            path.display()
        )
    })
}

/// Reads `attempt.json`, returning `Ok(None)` when it does not exist.
pub fn read_attempt_marker(path: &Path) -> Result<Option<AttemptMarker>, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(format!(
                "Could not read the update attempt marker {}: {error}",
                path.display()
            ));
        }
    };
    let text = String::from_utf8(bytes).map_err(|error| {
        format!(
            "The update attempt marker {} is not valid UTF-8: {error}",
            path.display()
        )
    })?;
    let value: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}').trim())
        .map_err(|error| {
            format!(
                "The update attempt marker {} is not valid JSON: {error}",
                path.display()
            )
        })?;
    let attempted_version = value
        .get("attempted_version")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "The update attempt marker has no attempted_version.".to_owned())?
        .to_owned();
    let pid = value
        .get("pid")
        .and_then(serde_json::Value::as_u64)
        .and_then(|pid| u32::try_from(pid).ok())
        .ok_or_else(|| "The update attempt marker has no integer pid.".to_owned())?;
    let timestamp = value
        .get("timestamp")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "The update attempt marker has no timestamp.".to_owned())?
        .to_owned();
    Ok(Some(AttemptMarker {
        attempted_version,
        pid,
        timestamp,
    }))
}

/// True when `attempt.json` exists in the staging folder.
pub fn attempt_marker_exists(directory: &Path) -> Result<bool, String> {
    read_attempt_marker(&attempt_marker_path(directory)).map(|marker| marker.is_some())
}

/// Refuses a new attempt while `attempt.json` is present.
pub fn ensure_no_attempt_marker(directory: &Path) -> Result<(), String> {
    if attempt_marker_exists(directory)? {
        return Err(
            "An update attempt is already pending; reconcile the previous attempt before starting another."
                .to_owned(),
        );
    }
    Ok(())
}

/// Writes the attempt marker first, then runs `launch` (the spawn step).
///
/// Refuses, without calling `launch`, when a marker already exists.
pub fn launch_with_attempt_marker<T>(
    directory: &Path,
    marker: &AttemptMarker,
    launch: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    ensure_no_attempt_marker(directory)?;
    write_attempt_marker(&attempt_marker_path(directory), marker)?;
    launch()
}

/// Writes the marker, runs the handoff launch, and removes the marker again
/// when no real handoff is left in flight.
///
/// A dry run never spawns anything, so its marker is deleted as soon as the
/// `DryRun` outcome is known. A launch error also leaves no marker behind; a
/// real `Launched` outcome keeps the marker until reconciliation consumes the
/// matching result. Refuses when a marker already exists.
pub fn launch_handoff_with_attempt_marker(
    directory: &Path,
    marker: &AttemptMarker,
    launch: impl FnOnce() -> Result<HandoffOutcome, String>,
) -> Result<HandoffOutcome, String> {
    let marker_path = attempt_marker_path(directory);
    ensure_no_attempt_marker(directory)?;
    write_attempt_marker(&marker_path, marker)?;
    match launch() {
        Ok(outcome @ HandoffOutcome::DryRun { .. }) => {
            if let Err(error) = remove_file_if_exists(&marker_path, "update attempt marker") {
                tracing::warn!(
                    error = %error,
                    "could not remove the attempt marker after a dry run"
                );
            }
            Ok(outcome)
        }
        Ok(outcome @ HandoffOutcome::Launched { .. }) => Ok(outcome),
        Err(error) => {
            if let Err(cleanup_error) = remove_file_if_exists(&marker_path, "update attempt marker")
            {
                tracing::warn!(
                    error = %cleanup_error,
                    "could not remove the attempt marker after a launch failure"
                );
            }
            Err(error)
        }
    }
}

/// Default age after which an unresolved attempt marker is considered stale.
///
/// Longer than the script's 30 s process wait plus its 10 minute installer
/// timeout, so a real handoff is never treated as stale while still running.
pub const STALE_ATTEMPT_MIN_AGE: Duration = Duration::from_secs(30 * 60);

/// Clears `attempt.json` only when it is demonstrably stale.
///
/// Returns `Ok(false)` (refuses) when:
/// - there is no marker;
/// - `last-result.json` is present (reconcile the result first);
/// - the marker is younger than `min_age`, measured from its Unix-second
///   `timestamp`.
///
/// Otherwise removes the marker and returns `Ok(true)`.
pub fn clear_stale_attempt_marker(directory: &Path, min_age: Duration) -> Result<bool, String> {
    let marker_path = attempt_marker_path(directory);
    let Some(marker) = read_attempt_marker(&marker_path)? else {
        return Ok(false);
    };

    let result_path = directory.join(RESULT_FILE_NAME);
    match fs::metadata(&result_path) {
        Ok(_) => return Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "Could not check for an unreconciled update result {}: {error}",
                result_path.display()
            ));
        }
    }

    let marker_seconds: u64 = marker.timestamp.parse().map_err(|_| {
        format!(
            "The update attempt marker {} has an invalid timestamp: {}",
            marker_path.display(),
            marker.timestamp
        )
    })?;
    let now_seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let age = Duration::from_secs(now_seconds.saturating_sub(marker_seconds));
    if age < min_age {
        return Ok(false);
    }

    match fs::remove_file(&marker_path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!(
            "Could not remove the stale update attempt marker {}: {error}",
            marker_path.display()
        )),
    }
}

/// Reconciles `attempt.json` and `last-result.json` at startup.
///
/// A matching result is consumed (deleted) before the marker is deleted; the
/// marker is never removed on its own. A marker without a matching result is
/// reported as [`Reconciliation::AttemptWithoutResult`] and stays on disk so
/// new attempts remain blocked until the state is reconciled.
pub fn reconcile_update_state(directory: &Path) -> Result<Reconciliation, String> {
    let marker_path = attempt_marker_path(directory);
    let result_path = directory.join(RESULT_FILE_NAME);
    let marker = read_attempt_marker(&marker_path)?;
    let result = read_update_result(&result_path)?;

    let Some(result) = result else {
        return Ok(match marker {
            Some(marker) => Reconciliation::AttemptWithoutResult { marker },
            None => Reconciliation::None,
        });
    };

    if let Some(marker) = marker {
        if marker.attempted_version != result.attempted_version {
            return Ok(Reconciliation::AttemptWithoutResult { marker });
        }
        // Consume the result first, then delete the marker that matched it.
        remove_file_if_exists(&result_path, "update result")?;
        remove_file_if_exists(&marker_path, "update attempt marker")?;
    } else {
        remove_file_if_exists(&result_path, "update result")?;
    }

    if result.ok {
        Ok(Reconciliation::ResultOk { result })
    } else {
        Ok(Reconciliation::ResultFailed { result })
    }
}

/// Deletes stale staged files from the staging folder.
///
/// The installer for the current attempt is never removed: the file named in
/// `keep_installer` (for a failed attempt) and the installer named by an
/// existing `attempt.json` are both protected. Per-file removal errors (such
/// as a sharing violation while the installer or antivirus has a handle) are
/// logged and skipped; this function never fails as a whole. Call it only
/// after a consumed result, and pass the staged installer on failure so the
/// manual-recovery path can still use it.
#[must_use]
pub fn clean_stale_staged_files(directory: &Path, keep_installer: Option<&Path>) -> CleanupReport {
    let mut protected: Vec<OsString> = Vec::new();
    if let Some(name) = keep_installer.and_then(Path::file_name) {
        protected.push(name.to_os_string());
    }
    if let Ok(Some(marker)) = read_attempt_marker(&attempt_marker_path(directory)) {
        protected.push(OsString::from(setup_asset_name(&marker.attempted_version)));
    }

    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return CleanupReport::default();
        }
        Err(error) => {
            tracing::warn!(
                path = %directory.display(),
                error = %error,
                "could not read the update staging folder"
            );
            return CleanupReport::default();
        }
    };

    let mut report = CleanupReport::default();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                tracing::warn!(
                    path = %directory.display(),
                    error = %error,
                    "could not enumerate an entry in the update staging folder"
                );
                continue;
            }
        };
        let path = entry.path();
        let is_file = entry
            .file_type()
            .map(|file_type| file_type.is_file())
            .unwrap_or(false);
        if !is_file {
            continue;
        }
        let entry_name = entry.file_name();
        let Some(name) = entry_name.to_str() else {
            continue;
        };
        if !is_stale_staged_file(name) {
            continue;
        }
        if protected
            .iter()
            .any(|keep| keep.as_os_str() == entry_name.as_os_str())
        {
            continue;
        }
        match fs::remove_file(&path) {
            Ok(()) => report.removed.push(path),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                tracing::warn!(
                    path = %path.display(),
                    error = %error,
                    "could not remove a stale staged file; skipping it"
                );
                report.skipped.push(path);
            }
        }
    }
    report
}

/// True for files this module owns and regenerates.
fn is_stale_staged_file(name: &str) -> bool {
    name == RESULT_FILE_NAME
        || name.ends_with(".exe")
        || name.ends_with(PART_SUFFIX)
        || name.ends_with(".ps1")
}

/// Writes the exact handoff script text to `script_path` as UTF-8 with a BOM.
pub fn write_handoff_script(script_path: &Path) -> Result<(), String> {
    if let Some(parent) = script_path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "Could not create the update staging folder {}: {error}",
                parent.display()
            )
        })?;
    }
    let mut bytes = Vec::with_capacity(SCRIPT_BOM.len() + HANDOFF_SCRIPT.len());
    bytes.extend_from_slice(&SCRIPT_BOM);
    bytes.extend_from_slice(HANDOFF_SCRIPT.as_bytes());
    fs::write(script_path, bytes)
        .map_err(|error| format!("Could not write {}: {error}", script_path.display()))
}

/// Builds the exact NSIS installer argument string.
///
/// The result is `/S /D=<install dir>` with `/D=` last and its value unquoted,
/// even when the folder contains spaces. NSIS treats everything after `/D=`
/// as the install folder, so any embedded quote or control character is
/// rejected instead of escaped.
pub fn installer_arguments(install_dir: &Path) -> Result<String, String> {
    let raw = install_dir
        .to_str()
        .ok_or_else(|| "The install folder is not valid UTF-8.".to_owned())?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("The install folder is empty.".to_owned());
    }
    if trimmed.contains('"') || trimmed.contains(['\r', '\n', '\0']) {
        return Err("The install folder cannot contain quotes or control characters.".to_owned());
    }
    let bytes = trimmed.as_bytes();
    let mut end = bytes.len();
    while end > 1 && matches!(bytes[end - 1], b'\\' | b'/') {
        // Keep a drive root such as `C:\` intact; other trailing separators
        // are not part of the folder argument.
        if end == 3 && bytes.get(1) == Some(&b':') {
            break;
        }
        end -= 1;
    }
    Ok(format!("/S /D={}", &trimmed[..end]))
}

/// Quotes one Windows command-line argument when it needs quoting.
#[must_use]
pub fn quote_windows_argument(argument: &str) -> String {
    if !argument.is_empty()
        && !argument
            .chars()
            .any(|character| matches!(character, ' ' | '\t' | '"'))
    {
        return argument.to_owned();
    }
    let mut quoted = String::with_capacity(argument.len() + 2);
    quoted.push('"');
    let mut backslashes = 0usize;
    for character in argument.chars() {
        if character == '\\' {
            backslashes += 1;
            continue;
        }
        if character == '"' {
            quoted.push_str(&"\\".repeat(backslashes * 2 + 1));
            quoted.push('"');
            backslashes = 0;
            continue;
        }
        if backslashes > 0 {
            quoted.push_str(&"\\".repeat(backslashes));
            backslashes = 0;
        }
        quoted.push(character);
    }
    if backslashes > 0 {
        quoted.push_str(&"\\".repeat(backslashes * 2));
    }
    quoted.push('"');
    quoted
}

/// Converts a path to a script argument, rejecting non-UTF-8 instead of
/// silently replacing components with U+FFFD.
fn path_argument<'a>(path: &'a Path, label: &str) -> Result<&'a str, String> {
    path.to_str()
        .ok_or_else(|| format!("The {label} path is not valid UTF-8."))
}

/// Builds the exact `powershell.exe` command line for the handoff script.
pub fn handoff_command(
    script_path: &Path,
    params: &HandoffParams,
) -> Result<HandoffCommand, String> {
    // Validate the folder now so a bad `/D=` value never reaches the script.
    let _ = installer_arguments(&params.install_dir)?;
    let script = path_argument(script_path, "handoff script")?;
    let installer = path_argument(&params.installer_path, "installer")?;
    let install_dir = path_argument(&params.install_dir, "install folder")?;
    let app_exe = path_argument(&params.app_exe_path, "application executable")?;
    let result = path_argument(&params.result_path, "result file")?;
    let args = vec![
        "-NoProfile".to_owned(),
        "-ExecutionPolicy".to_owned(),
        "Bypass".to_owned(),
        "-WindowStyle".to_owned(),
        "Hidden".to_owned(),
        "-File".to_owned(),
        script.to_owned(),
        "-AppPid".to_owned(),
        params.app_pid.to_string(),
        "-InstallerPath".to_owned(),
        installer.to_owned(),
        "-InstallDir".to_owned(),
        install_dir.to_owned(),
        "-AppExePath".to_owned(),
        app_exe.to_owned(),
        "-ResultPath".to_owned(),
        result.to_owned(),
        "-AttemptedVersion".to_owned(),
        params.attempted_version.clone(),
    ];
    let command_line = format_command_line(POWERSHELL_EXE, &args);
    Ok(HandoffCommand {
        program: POWERSHELL_EXE.to_owned(),
        args,
        command_line,
    })
}

/// Formats an executable and its arguments as a display/log command line.
#[must_use]
pub fn format_command_line(program: &str, args: &[String]) -> String {
    let mut parts = Vec::with_capacity(args.len() + 1);
    parts.push(quote_windows_argument(program));
    for arg in args {
        parts.push(quote_windows_argument(arg));
    }
    parts.join(" ")
}

/// True when `FGC_UPDATE_DRY_RUN` is set to a non-empty value.
#[must_use]
pub fn dry_run_enabled() -> bool {
    dry_run_enabled_from(std::env::var_os(DRY_RUN_ENV).as_deref())
}

/// Pure helper behind [`dry_run_enabled`].
fn dry_run_enabled_from(value: Option<&OsStr>) -> bool {
    value.is_some_and(|value| !value.is_empty())
}

/// Launches the handoff script unless the dry-run seam is set.
pub fn launch_handoff(
    script_path: &Path,
    params: &HandoffParams,
) -> Result<HandoffOutcome, String> {
    launch_handoff_with(script_path, params, dry_run_enabled())
}

/// Testable launch path: when `dry_run` is true, nothing is spawned and the
/// exact command line is returned instead.
pub fn launch_handoff_with(
    script_path: &Path,
    params: &HandoffParams,
    dry_run: bool,
) -> Result<HandoffOutcome, String> {
    if !script_path.is_file() {
        return Err(format!(
            "The update handoff script is missing: {}",
            script_path.display()
        ));
    }
    let command = handoff_command(script_path, params)?;
    if dry_run {
        tracing::info!(
            command_line = %command.command_line,
            "update handoff dry run: not spawning the helper script"
        );
        return Ok(HandoffOutcome::DryRun {
            command_line: command.command_line,
        });
    }

    let mut process = std::process::Command::new(&command.program);
    process.args(&command.args);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        process.creation_flags(CREATE_NO_WINDOW);
    }
    let child = process.spawn().map_err(|error| {
        format!(
            "Could not start the update helper script {}: {error}",
            script_path.display()
        )
    })?;
    let pid = child.id();
    tracing::info!(
        command_line = %command.command_line,
        pid,
        "started the update handoff script"
    );
    Ok(HandoffOutcome::Launched {
        command_line: command.command_line,
        pid,
    })
}

/// Reads and deletes `last-result.json`.
///
/// Returns `Ok(None)` when the file does not exist. A malformed file is still
/// deleted and reported as an error so a bad result cannot stick around.
pub fn take_update_result(result_path: &Path) -> Result<Option<UpdateResult>, String> {
    let bytes = match fs::read(result_path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(format!(
                "Could not read the update result {}: {error}",
                result_path.display()
            ));
        }
    };
    remove_file_if_exists(result_path, "update result")?;
    parse_result_bytes(&bytes, result_path).map(Some)
}

/// Reads `last-result.json` without deleting it.
fn read_update_result(result_path: &Path) -> Result<Option<UpdateResult>, String> {
    let bytes = match fs::read(result_path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(format!(
                "Could not read the update result {}: {error}",
                result_path.display()
            ));
        }
    };
    parse_result_bytes(&bytes, result_path).map(Some)
}

/// Removes a file, treating an already-missing file as success.
fn remove_file_if_exists(path: &Path, label: &str) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "Could not remove the {label} {}: {error}",
            path.display()
        )),
    }
}

/// Parses result JSON bytes written by the handoff script.
fn parse_result_bytes(bytes: &[u8], result_path: &Path) -> Result<UpdateResult, String> {
    let text = String::from_utf8(bytes.to_vec()).map_err(|error| {
        format!(
            "The update result {} is not valid UTF-8: {error}",
            result_path.display()
        )
    })?;
    parse_update_result(text.trim_start_matches('\u{feff}').trim())
}

/// Parses the result JSON written by the PowerShell script.
fn parse_update_result(text: &str) -> Result<UpdateResult, String> {
    let value: serde_json::Value = serde_json::from_str(text)
        .map_err(|error| format!("The update result is not valid JSON: {error}"))?;
    let attempted_version = value
        .get("attempted_version")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "The update result has no attempted_version.".to_owned())?
        .to_owned();
    let exit_code = value
        .get("exit_code")
        .and_then(serde_json::Value::as_i64)
        .and_then(|code| i32::try_from(code).ok())
        .ok_or_else(|| "The update result has no integer exit_code.".to_owned())?;
    let ok = value
        .get("ok")
        .and_then(serde_json::Value::as_bool)
        .ok_or_else(|| "The update result has no boolean ok.".to_owned())?;
    let timestamp = value
        .get("timestamp")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "The update result has no timestamp.".to_owned())?
        .to_owned();
    Ok(UpdateResult {
        attempted_version,
        exit_code,
        ok,
        timestamp,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_params() -> HandoffParams {
        HandoffParams {
            app_pid: 4242,
            installer_path: PathBuf::from(
                r"C:\Users\Cameron\AppData\Roaming\Fruiterra\Fruiterra Graphics Controller\updates\fruiterra-gc-1.2.0-windows-x64-setup.exe",
            ),
            install_dir: PathBuf::from(
                r"C:\Users\Cameron\AppData\Local\Programs\Fruiterra Graphics Controller",
            ),
            app_exe_path: PathBuf::from(
                r"C:\Users\Cameron\AppData\Local\Programs\Fruiterra Graphics Controller\fruiterra-gc.exe",
            ),
            result_path: PathBuf::from(
                r"C:\Users\Cameron\AppData\Roaming\Fruiterra\Fruiterra Graphics Controller\updates\last-result.json",
            ),
            attempted_version: "1.2.0".to_owned(),
        }
    }

    fn sample_script_path() -> PathBuf {
        PathBuf::from(
            r"C:\Users\Cameron\AppData\Roaming\Fruiterra\Fruiterra Graphics Controller\updates\handoff.ps1",
        )
    }

    #[test]
    fn installer_arguments_put_the_unquoted_install_dir_last() {
        let install_dir =
            Path::new(r"C:\Users\Cameron\AppData\Local\Programs\Fruiterra Graphics Controller");
        let args = installer_arguments(install_dir).expect("installer args");
        assert_eq!(
            args,
            r"/S /D=C:\Users\Cameron\AppData\Local\Programs\Fruiterra Graphics Controller"
        );
        assert!(!args.contains('"'), "NSIS /D= must stay unquoted: {args}");
        assert!(args.starts_with("/S /D="), "{args}");
    }

    #[test]
    fn installer_arguments_trim_trailing_separators_and_keep_drive_roots() {
        assert_eq!(
            installer_arguments(Path::new(r"C:\Program Files\Fruiterra GC\")).unwrap(),
            r"/S /D=C:\Program Files\Fruiterra GC"
        );
        assert_eq!(
            installer_arguments(Path::new(r"C:\")).unwrap(),
            r"/S /D=C:\"
        );
    }

    #[test]
    fn installer_arguments_reject_quotes_control_characters_and_empty_paths() {
        assert!(installer_arguments(Path::new("")).is_err());
        assert!(installer_arguments(Path::new("   ")).is_err());
        assert!(installer_arguments(Path::new("C:\\bad\"dir")).is_err());
        assert!(installer_arguments(Path::new("C:\\bad\ndir")).is_err());
    }

    #[test]
    fn golden_script_contains_the_exact_raw_installer_arguments() {
        let script = HANDOFF_SCRIPT;
        assert!(
            script.contains(r#"$installerArgs = "/S /D=$InstallDir""#),
            "the script must build /S /D=<dir> as one raw string"
        );
        assert!(
            script.contains(
                "Start-Process -FilePath $InstallerPath -ArgumentList $installerArgs -PassThru"
            ),
            "the raw arguments must not be rebuilt by Start-Process"
        );
        assert!(
            !script.contains("-Wait"),
            "the hang-prone -Wait must not be used"
        );
        assert!(
            script.contains("if (-not $installer.WaitForExit(600000))"),
            "the installer must be bounded to 10 minutes"
        );
        assert!(script.contains("$installer.Kill()"));
        assert!(
            script
                .contains("$ok = ($null -ne $installer.ExitCode) -and ($installer.ExitCode -eq 0)")
        );
        assert!(
            !script.contains("$ok = ($exitCode -eq 0)"),
            "a null exit code must not read as success"
        );
        assert!(
            !script.contains("$pid"),
            "the script must not shadow PowerShell's $pid automatic variable"
        );
        assert!(script.contains("$AppPid"));
        assert!(script.contains("Wait-Process -Id $AppPid -Timeout 30"));
        assert!(script.contains("} catch {\n        # Process not found"));
        assert!(script.contains("attempted_version = $AttemptedVersion"));
        assert!(script.contains("exit_code = $ExitCode"));
        assert!(script.contains("ok = $Ok"));
        assert!(script.contains("timestamp = [DateTime]::UtcNow.ToString('o')"));
        assert!(script.contains("Start-Process -FilePath $AppExePath"));
        assert_eq!(
            script
                .matches("Start-Process -FilePath $AppExePath")
                .count(),
            1
        );
    }

    #[test]
    fn script_relaunches_the_app_in_both_outcomes() {
        let script = HANDOFF_SCRIPT;
        let finally_at = script.find("finally").expect("finally block");
        let write_at = script.find("Write-UpdateResult -Ok").expect("result write");
        let relaunch_at = script
            .find("Start-Process -FilePath $AppExePath")
            .expect("relaunch");
        assert!(finally_at < write_at);
        assert!(
            write_at < relaunch_at,
            "relaunch happens after writing the result"
        );
    }

    #[test]
    fn handoff_command_line_quotes_paths_and_passes_every_value_explicitly() {
        let command = handoff_command(&sample_script_path(), &sample_params()).expect("command");
        let expected = concat!(
            r#"powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden "#,
            r#"-File "C:\Users\Cameron\AppData\Roaming\Fruiterra\Fruiterra Graphics Controller\updates\handoff.ps1" "#,
            r#"-AppPid 4242 "#,
            r#"-InstallerPath "C:\Users\Cameron\AppData\Roaming\Fruiterra\Fruiterra Graphics Controller\updates\fruiterra-gc-1.2.0-windows-x64-setup.exe" "#,
            r#"-InstallDir "C:\Users\Cameron\AppData\Local\Programs\Fruiterra Graphics Controller" "#,
            r#"-AppExePath "C:\Users\Cameron\AppData\Local\Programs\Fruiterra Graphics Controller\fruiterra-gc.exe" "#,
            r#"-ResultPath "C:\Users\Cameron\AppData\Roaming\Fruiterra\Fruiterra Graphics Controller\updates\last-result.json" "#,
            r#"-AttemptedVersion 1.2.0"#
        );
        assert_eq!(command.command_line, expected);
        assert_eq!(command.program, "powershell.exe");
        assert_eq!(command.args.len(), 19);
    }

    #[test]
    fn handoff_command_rejects_an_unusable_install_dir() {
        let mut params = sample_params();
        params.install_dir = PathBuf::from("C:\\bad\"dir");
        assert!(handoff_command(&sample_script_path(), &params).is_err());
    }

    #[cfg(unix)]
    fn non_utf8_path() -> PathBuf {
        use std::os::unix::ffi::OsStringExt;
        PathBuf::from(OsString::from_vec(vec![b'x', 0xFF]))
    }

    #[cfg(windows)]
    fn non_utf8_path() -> PathBuf {
        use std::os::windows::ffi::OsStringExt;
        // An unpaired surrogate is not valid UTF-8 and cannot be formatted.
        PathBuf::from(OsString::from_wide(&[0x0078, 0xD800]))
    }

    #[test]
    fn handoff_command_rejects_non_utf8_paths_instead_of_mangling_them() {
        let bad = non_utf8_path();
        let mutations: [&dyn Fn(&mut HandoffParams); 4] = [
            &|params| params.installer_path = bad.clone(),
            &|params| params.install_dir = bad.clone(),
            &|params| params.app_exe_path = bad.clone(),
            &|params| params.result_path = bad.clone(),
        ];
        for mutate in mutations {
            let mut params = sample_params();
            mutate(&mut params);
            let error = handoff_command(&sample_script_path(), &params)
                .expect_err("non-UTF-8 path must be rejected");
            assert!(error.contains("not valid UTF-8"), "{error}");
        }
        let error = handoff_command(&bad, &sample_params())
            .expect_err("non-UTF-8 script path must be rejected");
        assert!(error.contains("not valid UTF-8"), "{error}");
    }

    #[test]
    fn handoff_script_text_is_currently_ascii_only_so_the_bom_stays_required() {
        assert!(
            HANDOFF_SCRIPT.is_ascii(),
            "non-ASCII script text requires the UTF-8 BOM for PowerShell 5.1"
        );
    }

    #[test]
    fn writes_the_exact_handoff_script_text_with_a_utf8_bom() {
        let dir = tempfile::tempdir().expect("temp dir");
        let script_path = dir.path().join("updates").join("handoff.ps1");
        write_handoff_script(&script_path).expect("write script");
        let written = fs::read(&script_path).expect("read script");
        assert_eq!(&written[..3], &SCRIPT_BOM);
        assert_eq!(&written[3..], HANDOFF_SCRIPT.as_bytes());
    }

    #[test]
    fn dry_run_returns_the_command_line_without_spawning() {
        let dir = tempfile::tempdir().expect("temp dir");
        let script_path = dir.path().join("handoff.ps1");
        write_handoff_script(&script_path).expect("write script");
        let params = sample_params();
        let outcome = launch_handoff_with(&script_path, &params, true).expect("dry run");
        let command_line = match outcome {
            HandoffOutcome::DryRun { command_line } => command_line,
            other => panic!("dry run must not launch: {other:?}"),
        };
        let expected = handoff_command(&script_path, &params).unwrap().command_line;
        assert_eq!(command_line, expected);
    }

    #[test]
    fn launch_reports_a_missing_script_even_in_dry_run() {
        let dir = tempfile::tempdir().expect("temp dir");
        let missing = dir.path().join("handoff.ps1");
        let result = launch_handoff_with(&missing, &sample_params(), true);
        assert!(result.is_err());
    }

    #[test]
    fn dry_run_seam_is_enabled_by_any_non_empty_value() {
        assert!(!dry_run_enabled_from(None));
        assert!(!dry_run_enabled_from(Some(OsStr::new(""))));
        assert!(dry_run_enabled_from(Some(OsStr::new("1"))));
        assert!(dry_run_enabled_from(Some(OsStr::new("true"))));
    }

    #[test]
    fn staging_paths_live_under_the_app_data_root() {
        let root = fgc_core::app_data_dir().expect("data root");
        assert_eq!(updates_dir().unwrap(), root.join("updates"));
        assert_eq!(
            last_result_path().unwrap(),
            root.join("updates").join("last-result.json")
        );
        assert_eq!(
            handoff_script_path().unwrap(),
            root.join("updates").join("handoff.ps1")
        );
    }

    fn names(paths: &[PathBuf]) -> Vec<String> {
        let mut names: Vec<String> = paths
            .iter()
            .filter_map(|path| path.file_name())
            .filter_map(OsStr::to_str)
            .map(str::to_owned)
            .collect();
        names.sort();
        names
    }

    #[test]
    fn cleans_only_stale_staged_files() {
        let dir = tempfile::tempdir().expect("temp dir");
        for name in [
            "fruiterra-gc-1.2.0-windows-x64-setup.exe",
            "fruiterra-gc-1.2.0-windows-x64-setup.exe.part",
            "handoff.ps1",
            "last-result.json",
            "keep.txt",
        ] {
            fs::write(dir.path().join(name), b"x").unwrap();
        }
        fs::create_dir(dir.path().join("subdir.exe")).unwrap();

        let report = clean_stale_staged_files(dir.path(), None);
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        assert_eq!(
            names(&report.removed),
            [
                "fruiterra-gc-1.2.0-windows-x64-setup.exe",
                "fruiterra-gc-1.2.0-windows-x64-setup.exe.part",
                "handoff.ps1",
                "last-result.json",
            ]
        );
        assert!(dir.path().join("keep.txt").exists());
        assert!(dir.path().join("subdir.exe").is_dir());
    }

    #[test]
    fn current_attempt_installer_survives_cleanup() {
        let dir = tempfile::tempdir().expect("temp dir");
        let current = dir.path().join("fruiterra-gc-1.2.0-windows-x64-setup.exe");
        let old = dir.path().join("fruiterra-gc-1.1.0-windows-x64-setup.exe");
        let part = dir
            .path()
            .join("fruiterra-gc-1.3.0-windows-x64-setup.exe.part");
        for path in [&current, &old, &part] {
            fs::write(path, b"x").unwrap();
        }
        fs::write(dir.path().join("last-result.json"), b"{}").unwrap();

        // Explicit protection for the failed attempt's installer.
        let report = clean_stale_staged_files(dir.path(), Some(&current));
        assert!(current.exists(), "the current installer must be kept");
        assert!(!old.exists(), "older staged installers are still cleaned");
        assert!(!part.exists());
        assert_eq!(names(&report.removed).len(), 3);

        // Protection also comes from an unresolved attempt marker if the
        // caller does not pass the path.
        fs::remove_file(&current).unwrap();
        fs::write(&current, b"x").unwrap();
        let marker = AttemptMarker {
            attempted_version: "1.2.0".to_owned(),
            pid: 4242,
            timestamp: "0".to_owned(),
        };
        write_attempt_marker(&attempt_marker_path(dir.path()), &marker).unwrap();
        let report = clean_stale_staged_files(dir.path(), None);
        assert!(current.exists(), "the marker's installer must be kept");
        assert!(!report.removed.contains(&current));
        assert!(attempt_marker_path(dir.path()).exists());
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_file_is_skipped_and_other_files_are_still_removed() {
        use std::fs::OpenOptions;
        use std::os::windows::fs::OpenOptionsExt;

        let dir = tempfile::tempdir().expect("temp dir");
        let locked = dir.path().join("fruiterra-gc-1.2.0-windows-x64-setup.exe");
        let other = dir.path().join("fruiterra-gc-1.1.0-windows-x64-setup.exe");
        let script = dir.path().join("handoff.ps1");
        for path in [&locked, &other, &script] {
            fs::write(path, b"x").unwrap();
        }
        // share_mode(0) denies delete/rename while the handle is open.
        let handle = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&locked)
            .expect("open locked file");

        let report = clean_stale_staged_files(dir.path(), None);
        assert_eq!(report.skipped, vec![locked.clone()]);
        assert!(locked.exists());
        assert!(!other.exists());
        assert!(!script.exists());
        assert_eq!(names(&report.removed).len(), 2);
        drop(handle);
        let report = clean_stale_staged_files(dir.path(), None);
        assert!(report.skipped.is_empty());
        assert!(!locked.exists());
    }

    #[test]
    fn cleaning_a_missing_staging_folder_is_a_no_op() {
        let dir = tempfile::tempdir().expect("temp dir");
        let missing = dir.path().join("updates");
        let report = clean_stale_staged_files(&missing, None);
        assert!(report.removed.is_empty());
        assert!(report.skipped.is_empty());
    }

    fn sample_marker() -> AttemptMarker {
        AttemptMarker {
            attempted_version: "1.2.0".to_owned(),
            pid: 4242,
            timestamp: "1797900000".to_owned(),
        }
    }

    fn write_result(dir: &Path, attempted_version: &str, ok: bool, exit_code: i32) {
        let result = serde_json::json!({
            "attempted_version": attempted_version,
            "exit_code": exit_code,
            "ok": ok,
            "timestamp": "2026-12-22T10:00:00Z",
        });
        fs::write(dir.join(RESULT_FILE_NAME), result.to_string()).unwrap();
    }

    #[test]
    fn attempt_marker_is_written_before_the_launch_step_runs() {
        let dir = tempfile::tempdir().expect("temp dir");
        let marker = sample_marker();
        let seen = std::cell::RefCell::new(None);
        let value = launch_with_attempt_marker(dir.path(), &marker, || {
            *seen.borrow_mut() = read_attempt_marker(&attempt_marker_path(dir.path()))?;
            Ok(7)
        })
        .expect("marker written then launch");
        assert_eq!(value, 7);
        assert_eq!(*seen.borrow(), Some(marker.clone()));
        let raw = fs::read_to_string(attempt_marker_path(dir.path())).unwrap();
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(value["attempted_version"], "1.2.0");
        assert_eq!(value["pid"], 4242);
        assert_eq!(value["timestamp"], "1797900000");
    }

    #[test]
    fn launch_refuses_while_an_attempt_marker_exists() {
        let dir = tempfile::tempdir().expect("temp dir");
        let marker = sample_marker();
        write_attempt_marker(&attempt_marker_path(dir.path()), &marker).unwrap();
        let launched = std::cell::Cell::new(false);
        let error = launch_with_attempt_marker(dir.path(), &marker, || {
            launched.set(true);
            Ok(())
        })
        .expect_err("existing marker must refuse");
        assert!(error.contains("already pending"), "{error}");
        assert!(!launched.get(), "the launch closure must not run");
        assert!(attempt_marker_exists(dir.path()).unwrap());
    }

    #[test]
    fn a_dry_run_leaves_no_attempt_marker_behind() {
        let dir = tempfile::tempdir().expect("temp dir");
        let script_path = dir.path().join("handoff.ps1");
        write_handoff_script(&script_path).expect("write script");
        let params = sample_params();
        let marker = sample_marker();
        let saw_marker = std::cell::Cell::new(false);
        let outcome = launch_handoff_with_attempt_marker(dir.path(), &marker, || {
            saw_marker.set(attempt_marker_exists(dir.path())?);
            launch_handoff_with(&script_path, &params, true)
        })
        .expect("dry run");
        assert!(matches!(outcome, HandoffOutcome::DryRun { .. }));
        assert!(
            saw_marker.get(),
            "the marker must exist while the launch closure runs"
        );
        assert!(!attempt_marker_path(dir.path()).exists());
        assert!(!attempt_marker_exists(dir.path()).unwrap());
    }

    #[test]
    fn new_marker_uses_the_current_unix_time() {
        let marker = AttemptMarker::new("1.2.0", 99);
        assert_eq!(marker.attempted_version, "1.2.0");
        assert_eq!(marker.pid, 99);
        assert!(
            marker.timestamp.parse::<u64>().is_ok(),
            "{}",
            marker.timestamp
        );
    }

    fn unix_now_seconds() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0)
    }

    fn write_marker_at(directory: &Path, timestamp: u64) {
        let marker = AttemptMarker {
            attempted_version: "1.2.0".to_owned(),
            pid: 4242,
            timestamp: timestamp.to_string(),
        };
        write_attempt_marker(&attempt_marker_path(directory), &marker).unwrap();
    }

    #[test]
    fn clear_stale_attempt_marker_refuses_when_there_is_no_marker() {
        let dir = tempfile::tempdir().expect("temp dir");
        let cleared = clear_stale_attempt_marker(dir.path(), STALE_ATTEMPT_MIN_AGE).unwrap();
        assert!(!cleared);
        assert!(!attempt_marker_exists(dir.path()).unwrap());
    }

    #[test]
    fn clear_stale_attempt_marker_refuses_while_a_result_file_is_present() {
        let dir = tempfile::tempdir().expect("temp dir");
        write_marker_at(dir.path(), unix_now_seconds().saturating_sub(3600));
        write_result(dir.path(), "1.2.0", false, 1);
        let cleared = clear_stale_attempt_marker(dir.path(), STALE_ATTEMPT_MIN_AGE).unwrap();
        assert!(!cleared, "an unreconciled result must block clearing");
        assert!(attempt_marker_exists(dir.path()).unwrap());
    }

    #[test]
    fn clear_stale_attempt_marker_refuses_a_young_marker() {
        let dir = tempfile::tempdir().expect("temp dir");
        write_marker_at(dir.path(), unix_now_seconds().saturating_sub(60));
        let cleared = clear_stale_attempt_marker(dir.path(), STALE_ATTEMPT_MIN_AGE).unwrap();
        assert!(!cleared, "a marker younger than 30 minutes is not stale");
        assert!(attempt_marker_exists(dir.path()).unwrap());
    }

    #[test]
    fn clear_stale_attempt_marker_clears_an_old_marker() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert_eq!(STALE_ATTEMPT_MIN_AGE, Duration::from_secs(30 * 60));
        write_marker_at(dir.path(), unix_now_seconds().saturating_sub(1805));
        let cleared = clear_stale_attempt_marker(dir.path(), STALE_ATTEMPT_MIN_AGE).unwrap();
        assert!(cleared);
        assert!(!attempt_marker_path(dir.path()).exists());
        assert!(!attempt_marker_exists(dir.path()).unwrap());
        assert!(!clear_stale_attempt_marker(dir.path(), STALE_ATTEMPT_MIN_AGE).unwrap());
    }

    #[test]
    fn reconciles_when_nothing_exists() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert_eq!(
            reconcile_update_state(dir.path()).unwrap(),
            Reconciliation::None
        );
    }

    #[test]
    fn reconciles_a_successful_result_and_removes_both_files() {
        let dir = tempfile::tempdir().expect("temp dir");
        let marker = sample_marker();
        write_attempt_marker(&attempt_marker_path(dir.path()), &marker).unwrap();
        write_result(dir.path(), "1.2.0", true, 0);
        let state = reconcile_update_state(dir.path()).unwrap();
        let Reconciliation::ResultOk { result } = state else {
            panic!("expected ResultOk, got {state:?}");
        };
        assert_eq!(result.attempted_version, "1.2.0");
        assert_eq!(result.exit_code, 0);
        assert!(result.ok);
        assert!(!attempt_marker_path(dir.path()).exists());
        assert!(!dir.path().join(RESULT_FILE_NAME).exists());
        assert_eq!(
            reconcile_update_state(dir.path()).unwrap(),
            Reconciliation::None
        );
    }

    #[test]
    fn reconciles_a_failed_result_and_removes_both_files() {
        let dir = tempfile::tempdir().expect("temp dir");
        let marker = sample_marker();
        write_attempt_marker(&attempt_marker_path(dir.path()), &marker).unwrap();
        write_result(dir.path(), "1.2.0", false, 1);
        let state = reconcile_update_state(dir.path()).unwrap();
        let Reconciliation::ResultFailed { result } = state else {
            panic!("expected ResultFailed, got {state:?}");
        };
        assert_eq!(result.exit_code, 1);
        assert!(!result.ok);
        assert!(!attempt_marker_path(dir.path()).exists());
        assert!(!dir.path().join(RESULT_FILE_NAME).exists());
    }

    #[test]
    fn reconciles_a_marker_without_a_result_without_deleting_the_marker() {
        let dir = tempfile::tempdir().expect("temp dir");
        let marker = sample_marker();
        write_attempt_marker(&attempt_marker_path(dir.path()), &marker).unwrap();
        let state = reconcile_update_state(dir.path()).unwrap();
        assert_eq!(
            state,
            Reconciliation::AttemptWithoutResult {
                marker: marker.clone()
            }
        );
        assert!(attempt_marker_path(dir.path()).exists());
        assert!(attempt_marker_exists(dir.path()).unwrap());
    }

    #[test]
    fn reconciles_a_mismatched_result_as_attempt_without_result() {
        let dir = tempfile::tempdir().expect("temp dir");
        let marker = sample_marker();
        write_attempt_marker(&attempt_marker_path(dir.path()), &marker).unwrap();
        write_result(dir.path(), "9.9.9", true, 0);
        let state = reconcile_update_state(dir.path()).unwrap();
        assert_eq!(
            state,
            Reconciliation::AttemptWithoutResult {
                marker: marker.clone()
            }
        );
        assert!(attempt_marker_path(dir.path()).exists());
        assert!(dir.path().join(RESULT_FILE_NAME).exists());
    }

    #[test]
    fn reconciles_an_orphan_result_and_consumes_it() {
        let dir = tempfile::tempdir().expect("temp dir");
        write_result(dir.path(), "1.2.0", false, 7);
        let state = reconcile_update_state(dir.path()).unwrap();
        let Reconciliation::ResultFailed { result } = state else {
            panic!("expected ResultFailed, got {state:?}");
        };
        assert_eq!(result.exit_code, 7);
        assert!(!dir.path().join(RESULT_FILE_NAME).exists());
    }

    #[test]
    fn reads_and_deletes_the_result_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        let result_path = dir.path().join("last-result.json");
        fs::write(
            &result_path,
            r#"{"attempted_version":"1.2.0","exit_code":0,"ok":true,"timestamp":"2026-12-22T10:00:00.0000000Z"}"#,
        )
        .unwrap();
        let result = take_update_result(&result_path)
            .expect("read result")
            .expect("some result");
        assert_eq!(
            result,
            UpdateResult {
                attempted_version: "1.2.0".to_owned(),
                exit_code: 0,
                ok: true,
                timestamp: "2026-12-22T10:00:00.0000000Z".to_owned(),
            }
        );
        assert!(!result_path.exists());
        assert_eq!(take_update_result(&result_path).unwrap(), None);
    }

    #[test]
    fn strips_a_utf8_bom_from_the_result_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        let result_path = dir.path().join("last-result.json");
        fs::write(
            &result_path,
            "\u{feff}{\"attempted_version\":\"1.2.0\",\"exit_code\":1,\"ok\":false,\"timestamp\":\"2026-12-22T10:00:00Z\"}",
        )
        .unwrap();
        let result = take_update_result(&result_path).unwrap().unwrap();
        assert_eq!(result.exit_code, 1);
        assert!(!result.ok);
        assert!(!result_path.exists());
    }

    #[test]
    fn deletes_and_rejects_a_malformed_result_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        let result_path = dir.path().join("last-result.json");
        fs::write(&result_path, "not json").unwrap();
        assert!(take_update_result(&result_path).is_err());
        assert!(!result_path.exists());

        fs::write(
            &result_path,
            r#"{"attempted_version":"1.2.0","exit_code":"zero","ok":true,"timestamp":"x"}"#,
        )
        .unwrap();
        let error = take_update_result(&result_path).expect_err("bad exit_code");
        assert!(error.contains("exit_code"), "{error}");
        assert!(!result_path.exists());
    }

    #[test]
    fn quotes_windows_arguments_with_spaces_and_quotes() {
        assert_eq!(quote_windows_argument("plain"), "plain");
        assert_eq!(
            quote_windows_argument("C:\\Program Files\\App"),
            "\"C:\\Program Files\\App\""
        );
        assert_eq!(quote_windows_argument("trailing\\"), "trailing\\");
        assert_eq!(quote_windows_argument("spaced dir\\"), "\"spaced dir\\\\\"");
        assert_eq!(quote_windows_argument("say\"hi"), "\"say\\\"hi\"");
        assert_eq!(quote_windows_argument(""), "\"\"");
    }

    #[cfg(windows)]
    #[test]
    fn a_dry_run_still_returns_dry_run_when_marker_cleanup_fails() {
        use std::cell::RefCell;
        use std::fs::OpenOptions;
        use std::os::windows::fs::OpenOptionsExt;
        use std::rc::Rc;

        let dir = tempfile::tempdir().expect("temp dir");
        let marker = sample_marker();
        let marker_path = attempt_marker_path(dir.path());
        let held: Rc<RefCell<Option<std::fs::File>>> = Rc::new(RefCell::new(None));
        let hold_for_closure = held.clone();
        let path_for_closure = marker_path.clone();
        let outcome = launch_handoff_with_attempt_marker(dir.path(), &marker, move || {
            let file = OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&path_for_closure)
                .expect("lock marker");
            *hold_for_closure.borrow_mut() = Some(file);
            Ok(HandoffOutcome::DryRun {
                command_line: "powershell.exe -File handoff.ps1".to_owned(),
            })
        })
        .expect("dry run must still report dry-run when cleanup fails");
        assert!(matches!(outcome, HandoffOutcome::DryRun { .. }));
        assert!(marker_path.exists());
        *held.borrow_mut() = None;
        std::fs::remove_file(&marker_path).unwrap();
    }
}
