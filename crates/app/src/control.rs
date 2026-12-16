//! Local control token persistence.
//!
//! The token lives beside `app.json` in a plain file so the v1 state schema is
//! unchanged. Writes go through a temporary file and rename, and the file is
//! never included in project bundles or backups.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

const TOKEN_FILE: &str = "control-token";
const MAX_TOKEN_LEN: usize = 128;

/// Reads the saved token or generates and saves one when it is missing.
pub(crate) fn load_or_create_token() -> Result<String, String> {
    fgc_core::ensure_app_dirs().map_err(|error| error.to_string())?;
    let path = fgc_core::data_dir()
        .map_err(|error| error.to_string())?
        .join(TOKEN_FILE);
    if let Some(token) = read_token_at(&path)? {
        return Ok(token);
    }

    let token = fgc_server::generate_control_token();
    write_token_at(&path, &token)?;
    Ok(token)
}

/// Generates a replacement token and saves it atomically.
pub(crate) fn create_token() -> Result<String, String> {
    fgc_core::ensure_app_dirs().map_err(|error| error.to_string())?;
    let path = fgc_core::data_dir()
        .map_err(|error| error.to_string())?
        .join(TOKEN_FILE);
    let token = fgc_server::generate_control_token();
    write_token_at(&path, &token)?;
    Ok(token)
}

/// Saves a user-chosen control password.
pub(crate) fn save_token(token: &str) -> Result<String, String> {
    fgc_core::ensure_app_dirs().map_err(|error| error.to_string())?;
    let path = fgc_core::data_dir()
        .map_err(|error| error.to_string())?
        .join(TOKEN_FILE);
    let token = normalize_token(token)?;
    write_token_at(&path, &token)?;
    Ok(token)
}

fn read_token_at(path: &Path) -> Result<Option<String>, String> {
    let bytes = match fs::read_to_string(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("could not read control token: {error}")),
    };
    let token = bytes.trim();
    if is_token(token) {
        Ok(Some(token.to_owned()))
    } else {
        Ok(None)
    }
}

fn write_token_at(path: &Path, token: &str) -> Result<(), String> {
    if !is_token(token) {
        return Err("control password is invalid".to_owned());
    }

    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "control token path has no file name".to_owned())?;
    let temporary = path.with_file_name(format!("{name}.tmp-{}", std::process::id()));
    let _ = fs::remove_file(&temporary);

    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|error| format!("could not create control token file: {error}"))?;
    let temporary = path.with_file_name(format!("{name}.tmp-{}", std::process::id()));
    file.write_all(token.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|error| format!("could not write control token: {error}"))?;
    drop(file);

    if path.exists() {
        fs::remove_file(path)
            .map_err(|error| format!("could not replace control token: {error}"))?;
    }
    fs::rename(&temporary, path)
        .map_err(|error| format!("could not install control token: {error}"))
}

fn normalize_token(token: &str) -> Result<String, String> {
    let token = token.trim();
    if is_token(token) {
        Ok(token.to_owned())
    } else if token.is_empty() {
        Err("Control password cannot be empty.".to_owned())
    } else if token.chars().count() > MAX_TOKEN_LEN {
        Err(format!(
            "Control password is too long (max {MAX_TOKEN_LEN} characters)."
        ))
    } else {
        Err("Control password cannot contain line breaks or control characters.".to_owned())
    }
}

fn is_token(token: &str) -> bool {
    let length = token.chars().count();
    !token.is_empty() && length <= MAX_TOKEN_LEN && !token.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_tokens_have_a_valid_shape() {
        let token = fgc_server::generate_control_token();
        assert!(is_token(&token));
    }

    #[test]
    fn custom_passwords_are_accepted() {
        assert!(is_token("court-side-password"));
        assert!(is_token("  spaced pass  ".trim()));
    }

    #[test]
    fn empty_and_control_passwords_are_rejected() {
        assert!(!is_token(""));
        assert!(!is_token("line\nbreak"));
    }

    #[test]
    fn password_length_is_counted_in_characters() {
        assert!(is_token(&"é".repeat(MAX_TOKEN_LEN)));
        assert!(!is_token(&"é".repeat(MAX_TOKEN_LEN + 1)));
    }

    #[test]
    fn token_round_trips_through_disk() {
        let directory = tempfile::tempdir().expect("temp directory");
        let path = directory.path().join("control-token");
        let token = fgc_server::generate_control_token();

        write_token_at(&path, &token).expect("write token");
        let loaded = read_token_at(&path).expect("read token");

        assert_eq!(loaded.as_deref(), Some(token.as_str()));
    }

    #[test]
    fn missing_token_file_loads_as_none() {
        let directory = tempfile::tempdir().expect("temp directory");
        let loaded = read_token_at(&directory.path().join("control-token")).expect("read token");
        assert_eq!(loaded, None);
    }
}
