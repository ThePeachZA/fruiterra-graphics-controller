//! Install-type detection for the automatic update path.
//!
//! Only a per-user NSIS install can update itself: the HKCU uninstall entry
//! for the app must exist, expose an `InstallLocation`, and the running
//! executable must live inside that folder. A per-machine entry (HKLM) is
//! notification-only (elevation is out of scope); a portable copy needs
//! positive evidence (the three marker files shipped in the portable ZIP next
//! to the executable); everything else is `Unknown` and never gets called
//! "portable". Development builds are always reported as `DevelopmentBuild`.

#![allow(dead_code)] // Wired into the update flow in the next pass.

use std::path::{Component, Path, PathBuf};

/// Uninstall subkey shared by both hives.
pub const UNINSTALL_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\com.fruiterra.fgc";

/// Registry value holding the installation directory.
pub const INSTALL_LOCATION_VALUE: &str = "InstallLocation";

/// Files that the portable ZIP ships next to the executable.
pub const PORTABLE_MARKER_FILES: [&str; 3] = ["README.md", "LICENSE", "THIRD_PARTY_NOTICES.md"];

/// Outcome of install-type detection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallKind {
    /// Per-user install: HKCU entry present and the executable lives inside
    /// its `InstallLocation`. The only kind that supports auto-update.
    PerUserInstalled {
        /// Folder the installer should be pointed at with `/D=`.
        install_dir: PathBuf,
    },
    /// Per-machine install (HKLM uninstall entry present). Notification-only.
    PerMachineInstalled,
    /// Portable copy: no uninstall entry in either hive and all portable
    /// marker files (`README.md`, `LICENSE`, `THIRD_PARTY_NOTICES.md`) are next
    /// to the executable. Notification-only.
    Portable,
    /// Ambiguous or unreadable state. Notification-only; the UI must show
    /// "install type unknown" rather than calling it portable.
    Unknown {
        /// Human-readable reason for the notification-only fallback.
        reason: String,
    },
    /// Debug/development build. Automatic updates are disabled.
    DevelopmentBuild,
}

impl InstallKind {
    /// True when the automatic install flow may proceed.
    #[must_use]
    pub const fn is_installable(&self) -> bool {
        matches!(self, Self::PerUserInstalled { .. })
    }

    /// Registered per-user install folder, when supported.
    #[must_use]
    pub fn install_dir(&self) -> Option<&Path> {
        match self {
            Self::PerUserInstalled { install_dir } => Some(install_dir),
            Self::PerMachineInstalled
            | Self::Portable
            | Self::Unknown { .. }
            | Self::DevelopmentBuild => None,
        }
    }
}

/// Registry access behind a small trait so detection logic is unit-testable
/// without touching the real registry. Covers both HKCU and HKLM.
pub trait UninstallRegistry {
    /// Per-user HKCU entry. `Ok(None)` means the key or value is absent.
    fn per_user_install_location(&self) -> Result<Option<PathBuf>, String>;

    /// Per-machine HKLM entry (read-only). `Ok(None)` means absent.
    fn per_machine_install_location(&self) -> Result<Option<PathBuf>, String>;
}

/// Classifies a running executable and filesystem evidence against the
/// uninstall entries.
#[must_use]
pub fn classify_install<R: UninstallRegistry + ?Sized>(
    registry: &R,
    current_exe: &Path,
    portable_markers: bool,
) -> InstallKind {
    match registry.per_user_install_location() {
        Ok(Some(install_dir)) => {
            if path_is_inside(current_exe, &install_dir) {
                InstallKind::PerUserInstalled { install_dir }
            } else {
                InstallKind::Unknown {
                    reason: format!(
                        "The running executable ({}) is not inside the registered per-user install folder ({}).",
                        current_exe.display(),
                        install_dir.display()
                    ),
                }
            }
        }
        Ok(None) => match registry.per_machine_install_location() {
            Ok(Some(_)) => InstallKind::PerMachineInstalled,
            Ok(None) => {
                if portable_markers {
                    InstallKind::Portable
                } else {
                    InstallKind::Unknown {
                        reason: "No per-user or per-machine uninstall entry was found and the portable marker files are not next to the executable."
                            .to_owned(),
                    }
                }
            }
            Err(reason) => InstallKind::Unknown { reason },
        },
        Err(reason) => InstallKind::Unknown { reason },
    }
}

/// Pure classification with the development-build override included.
fn classify_environment<R: UninstallRegistry + ?Sized>(
    debug_build: bool,
    registry: &R,
    current_exe: &Path,
    portable_markers: bool,
) -> InstallKind {
    if debug_build {
        return InstallKind::DevelopmentBuild;
    }
    classify_install(registry, current_exe, portable_markers)
}

/// Detects whether the running app is a per-user installed build.
///
/// Development builds always report [`InstallKind::DevelopmentBuild`] so a
/// debug run never replaces an installed copy.
#[must_use]
pub fn detect_install() -> InstallKind {
    #[cfg(target_os = "windows")]
    {
        let Ok(current_exe) = std::env::current_exe() else {
            if cfg!(debug_assertions) {
                return InstallKind::DevelopmentBuild;
            }
            return InstallKind::Unknown {
                reason: "Could not locate the running executable.".to_owned(),
            };
        };
        let portable_markers = current_exe.parent().is_some_and(has_portable_markers);
        classify_environment(
            cfg!(debug_assertions),
            &WindowsUninstallRegistry,
            &current_exe,
            portable_markers,
        )
    }

    #[cfg(not(target_os = "windows"))]
    {
        if cfg!(debug_assertions) {
            InstallKind::DevelopmentBuild
        } else {
            InstallKind::Unknown {
                reason: "Automatic installer updates are only supported on Windows.".to_owned(),
            }
        }
    }
}

/// True when all files that the portable ZIP ships next to the executable are
/// present in `directory`.
#[must_use]
pub fn has_portable_markers(directory: &Path) -> bool {
    PORTABLE_MARKER_FILES
        .iter()
        .all(|name| directory.join(name).is_file())
}

/// True when `exe` is strictly inside `install_dir`.
///
/// Comparison is case-insensitive and path-segment aware: a sibling folder
/// that shares a text prefix (such as `App` and `App 2`) does not match.
#[must_use]
pub fn path_is_inside(exe: &Path, install_dir: &Path) -> bool {
    if !exe.is_absolute() || !install_dir.is_absolute() {
        return false;
    }
    let Some(exe_parts) = normalized_parts(exe) else {
        return false;
    };
    let Some(dir_parts) = normalized_parts(install_dir) else {
        return false;
    };
    exe_parts.len() > dir_parts.len() && exe_parts[..dir_parts.len()] == dir_parts[..]
}

/// Splits a path into lowercased, normalized string components.
///
/// `..` components are folded when possible so a path cannot escape the
/// install directory textually.
fn normalized_parts(path: &Path) -> Option<Vec<String>> {
    let mut parts: Vec<String> = Vec::new();
    let mut saw_root = false;
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => {
                parts.push(prefix.as_os_str().to_string_lossy().to_lowercase());
            }
            Component::RootDir => {
                parts.push("\\".to_owned());
                saw_root = true;
            }
            Component::CurDir => {}
            Component::ParentDir => {
                // Never fold past the root or the drive prefix.
                let floor = if saw_root { 2 } else { 1 };
                if parts.len() > floor {
                    parts.pop();
                } else {
                    return None;
                }
            }
            Component::Normal(name) => {
                parts.push(name.to_string_lossy().to_lowercase());
            }
        }
    }
    if parts.is_empty() { None } else { Some(parts) }
}

/// Real HKCU/HKLM registry reader used by [`detect_install`].
#[cfg(target_os = "windows")]
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsUninstallRegistry;

#[cfg(target_os = "windows")]
impl UninstallRegistry for WindowsUninstallRegistry {
    fn per_user_install_location(&self) -> Result<Option<PathBuf>, String> {
        use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;
        read_install_location(HKEY_CURRENT_USER, "HKCU")
    }

    fn per_machine_install_location(&self) -> Result<Option<PathBuf>, String> {
        use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
        read_install_location(HKEY_LOCAL_MACHINE, "HKLM")
    }
}

/// Reads and validates `InstallLocation` under one hive's uninstall key.
#[cfg(target_os = "windows")]
fn read_install_location(
    hive: windows_sys::Win32::System::Registry::HKEY,
    hive_name: &str,
) -> Result<Option<PathBuf>, String> {
    let Some(raw) =
        read_registry_string(hive, hive_name, UNINSTALL_SUBKEY, INSTALL_LOCATION_VALUE)?
    else {
        return Ok(None);
    };
    let cleaned = raw.trim().trim_matches('"').trim();
    if cleaned.is_empty() {
        return Err(format!(
            "The {hive_name} uninstall entry has an empty InstallLocation."
        ));
    }
    let path = PathBuf::from(cleaned);
    if !path.is_absolute() {
        return Err(format!(
            "The {hive_name} uninstall entry has a relative InstallLocation: {cleaned}"
        ));
    }
    Ok(Some(path))
}

/// Reads a `REG_SZ` value from `hive` with `RegGetValueW`.
///
/// Returns `Ok(None)` when the key or value is absent.
#[cfg(target_os = "windows")]
fn read_registry_string(
    hive: windows_sys::Win32::System::Registry::HKEY,
    hive_name: &str,
    subkey: &str,
    value: &str,
) -> Result<Option<String>, String> {
    use windows_sys::Win32::Foundation::{
        ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS,
    };
    use windows_sys::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let subkey_wide = wide(subkey);
    let value_wide = wide(value);

    // First call asks only for the required byte size.
    let mut size: u32 = 0;
    // SAFETY: both wide strings are NUL-terminated and outlive the call; a
    // null data pointer with a size pointer is a documented size query.
    let status = unsafe {
        RegGetValueW(
            hive,
            subkey_wide.as_ptr(),
            value_wide.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if status == ERROR_FILE_NOT_FOUND || status == ERROR_PATH_NOT_FOUND {
        return Ok(None);
    }
    if status != ERROR_SUCCESS {
        return Err(format!(
            "Could not read {hive_name}\\{subkey}\\{value} (Windows error {status})."
        ));
    }
    if size == 0 {
        return Ok(Some(String::new()));
    }

    // The size includes the trailing UTF-16 NUL; allow one extra unit in case
    // the value grows between the size query and the read.
    let mut buffer = vec![0u16; (size as usize).div_ceil(2) + 1];
    let mut bytes_written = (buffer.len() * 2) as u32;
    // SAFETY: `buffer` is valid for `bytes_written` bytes and the API writes
    // at most that many bytes into it.
    let status = unsafe {
        RegGetValueW(
            hive,
            subkey_wide.as_ptr(),
            value_wide.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes_written,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(format!(
            "Could not read {hive_name}\\{subkey}\\{value} (Windows error {status})."
        ));
    }

    let units = ((bytes_written as usize) / 2).min(buffer.len());
    let text = String::from_utf16(&buffer[..units]).map_err(|error| {
        format!("{hive_name}\\{subkey}\\{value} is not valid UTF-16 text: {error}")
    })?;
    Ok(Some(text.trim_end_matches('\0').to_owned()))
}

#[cfg(not(target_os = "windows"))]
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsUninstallRegistry;

#[cfg(not(target_os = "windows"))]
impl UninstallRegistry for WindowsUninstallRegistry {
    fn per_user_install_location(&self) -> Result<Option<PathBuf>, String> {
        Ok(None)
    }

    fn per_machine_install_location(&self) -> Result<Option<PathBuf>, String> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    struct FakeRegistry {
        per_user: Result<Option<PathBuf>, String>,
        per_machine: Result<Option<PathBuf>, String>,
    }

    impl FakeRegistry {
        fn new(
            per_user: Result<Option<PathBuf>, String>,
            per_machine: Result<Option<PathBuf>, String>,
        ) -> Self {
            Self {
                per_user,
                per_machine,
            }
        }

        fn per_user(directory: &Path) -> Self {
            Self::new(Ok(Some(directory.to_path_buf())), Ok(None))
        }

        fn absent() -> Self {
            Self::new(Ok(None), Ok(None))
        }

        fn per_machine() -> Self {
            Self::new(
                Ok(None),
                Ok(Some(PathBuf::from(
                    r"C:\Program Files\Fruiterra Graphics Controller",
                ))),
            )
        }
    }

    impl UninstallRegistry for FakeRegistry {
        fn per_user_install_location(&self) -> Result<Option<PathBuf>, String> {
            self.per_user.clone()
        }

        fn per_machine_install_location(&self) -> Result<Option<PathBuf>, String> {
            self.per_machine.clone()
        }
    }

    fn base_dir() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(r"C:\Users\Cameron\AppData\Local\Programs\Fruiterra Graphics Controller")
        } else {
            PathBuf::from("/Users/Cameron/AppData/Local/Programs/Fruiterra Graphics Controller")
        }
    }

    fn exe_in(directory: &Path) -> PathBuf {
        directory.join("fruiterra-gc.exe")
    }

    #[test]
    fn classifies_a_per_user_install() {
        let dir = base_dir();
        let kind = classify_install(&FakeRegistry::per_user(&dir), &exe_in(&dir), false);
        assert_eq!(
            kind,
            InstallKind::PerUserInstalled {
                install_dir: dir.clone()
            }
        );
        assert!(kind.is_installable());
        assert_eq!(kind.install_dir(), Some(dir.as_path()));
    }

    #[test]
    fn classifies_a_per_machine_install() {
        let registry = FakeRegistry::per_machine();
        let exe = PathBuf::from(r"C:\Program Files\Fruiterra Graphics Controller\fruiterra-gc.exe");
        let kind = classify_install(&registry, &exe, true);
        assert_eq!(kind, InstallKind::PerMachineInstalled);
        assert!(!kind.is_installable());
        assert_eq!(kind.install_dir(), None);
    }

    #[test]
    fn classifies_a_portable_copy_only_with_positive_evidence() {
        let dir = base_dir();
        let kind = classify_install(&FakeRegistry::absent(), &exe_in(&dir), true);
        assert_eq!(kind, InstallKind::Portable);
        assert!(!kind.is_installable());
        assert_eq!(kind.install_dir(), None);
    }

    #[test]
    fn classifies_missing_keys_without_portable_evidence_as_unknown() {
        let dir = base_dir();
        let kind = classify_install(&FakeRegistry::absent(), &exe_in(&dir), false);
        assert!(matches!(kind, InstallKind::Unknown { .. }), "{kind:?}");
        assert!(!kind.is_installable());
        assert_eq!(kind.install_dir(), None);
    }

    #[test]
    fn classifies_a_development_build_before_any_registry_evidence() {
        let dir = base_dir();
        let kind = classify_environment(true, &FakeRegistry::per_user(&dir), &exe_in(&dir), true);
        assert_eq!(kind, InstallKind::DevelopmentBuild);
        assert!(!kind.is_installable());
        assert_eq!(kind.install_dir(), None);
    }

    #[cfg(debug_assertions)]
    #[test]
    fn detect_install_reports_development_build_in_debug_builds() {
        assert_eq!(detect_install(), InstallKind::DevelopmentBuild);
    }

    #[test]
    fn portable_evidence_requires_all_three_marker_files() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert!(!has_portable_markers(dir.path()));
        for name in PORTABLE_MARKER_FILES {
            fs::write(dir.path().join(name), b"x").unwrap();
        }
        assert!(has_portable_markers(dir.path()));

        let dir2 = tempfile::tempdir().expect("temp dir");
        fs::write(dir2.path().join("README.md"), b"x").unwrap();
        fs::write(dir2.path().join("LICENSE"), b"x").unwrap();
        assert!(!has_portable_markers(dir2.path()));

        let dir3 = tempfile::tempdir().expect("temp dir");
        fs::write(dir3.path().join("README.md"), b"x").unwrap();
        fs::write(dir3.path().join("LICENSE"), b"x").unwrap();
        fs::create_dir(dir3.path().join("THIRD_PARTY_NOTICES.md")).unwrap();
        assert!(
            !has_portable_markers(dir3.path()),
            "a directory with a marker name is not positive evidence"
        );
    }

    #[test]
    fn matches_the_install_dir_case_insensitively() {
        let dir = base_dir();
        let exe = PathBuf::from(exe_in(&dir).to_string_lossy().to_lowercase());
        let kind = classify_install(&FakeRegistry::per_user(&dir), &exe, false);
        assert!(kind.is_installable(), "{kind:?}");
    }

    #[test]
    fn accepts_a_trailing_separator_in_the_install_location() {
        let dir = base_dir();
        let with_trailing =
            PathBuf::from(format!("{}{}", dir.display(), std::path::MAIN_SEPARATOR));
        let kind = classify_install(
            &FakeRegistry::per_user(&with_trailing),
            &exe_in(&dir),
            false,
        );
        assert!(kind.is_installable(), "{kind:?}");
    }

    #[test]
    fn does_not_match_a_sibling_folder_sharing_a_text_prefix() {
        let dir = base_dir();
        let sibling = PathBuf::from(format!("{} 2", dir.display()));
        let exe = exe_in(&sibling);
        assert!(!path_is_inside(&exe, &dir));

        let kind = classify_install(&FakeRegistry::per_user(&dir), &exe, true);
        assert!(matches!(kind, InstallKind::Unknown { .. }), "{kind:?}");
    }

    #[test]
    fn rejects_an_executable_outside_the_install_dir_as_unknown() {
        let dir = base_dir();
        let exe = if cfg!(windows) {
            PathBuf::from(r"C:\Users\Cameron\Downloads\fruiterra-gc.exe")
        } else {
            PathBuf::from("/Users/Cameron/Downloads/fruiterra-gc.exe")
        };
        let kind = classify_install(&FakeRegistry::per_user(&dir), &exe, true);
        assert!(matches!(kind, InstallKind::Unknown { .. }), "{kind:?}");
        assert!(!kind.is_installable());
        assert_eq!(kind.install_dir(), None);
    }

    #[test]
    fn rejects_parent_dir_components_that_escape_the_install_dir() {
        let dir = base_dir();
        let exe = dir
            .join("..")
            .join("Fruiterra Graphics Controller 2")
            .join("fruiterra-gc.exe");
        assert!(!path_is_inside(&exe, &dir));
        let exe_inside = dir.join("sub").join("..").join("fruiterra-gc.exe");
        assert!(path_is_inside(&exe_inside, &dir));
    }

    #[test]
    fn treats_an_unreadable_per_user_entry_as_unknown() {
        let kind = classify_install(
            &FakeRegistry::new(Err("access denied".to_owned()), Ok(None)),
            &exe_in(&base_dir()),
            true,
        );
        assert_eq!(
            kind,
            InstallKind::Unknown {
                reason: "access denied".to_owned()
            }
        );
    }

    #[test]
    fn treats_an_unreadable_per_machine_entry_as_unknown() {
        let kind = classify_install(
            &FakeRegistry::new(Ok(None), Err("HKLM denied".to_owned())),
            &exe_in(&base_dir()),
            true,
        );
        assert_eq!(
            kind,
            InstallKind::Unknown {
                reason: "HKLM denied".to_owned()
            }
        );
    }

    #[test]
    fn rejects_non_absolute_and_empty_install_dirs() {
        let exe = base_dir().join("fruiterra-gc.exe");
        assert!(!path_is_inside(&exe, Path::new("")));
        assert!(!path_is_inside(&exe, Path::new("relative/folder")));

        let kind = classify_install(
            &FakeRegistry::new(Ok(Some(PathBuf::from("relative/folder"))), Ok(None)),
            &exe,
            true,
        );
        assert!(matches!(kind, InstallKind::Unknown { .. }), "{kind:?}");
    }

    #[test]
    fn requires_the_executable_to_be_strictly_inside_the_directory() {
        let dir = base_dir();
        assert!(!path_is_inside(&dir, &dir));
        assert!(!path_is_inside(&exe_in(&dir), &exe_in(&dir)));
    }
}
