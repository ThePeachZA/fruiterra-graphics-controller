//! Parsing and lookup for the release `SHA256SUMS.txt` manifest.
//!
//! The release workflow writes one line per artifact in the standard
//! `<64 lowercase hex>  <bare filename>` form. The parser is slightly
//! tolerant of the common single-space and `*` binary-mode variants, but it
//! always requires exactly 64 hex characters and a bare filename.

#![allow(dead_code)] // Wired into the update flow in the next pass.

/// File name of the published checksum manifest.
pub const SUMS_FILE_NAME: &str = "SHA256SUMS.txt";

/// One checksum line: a SHA-256 digest and the bare file name it covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SumEntry {
    /// Expected SHA-256 digest.
    pub hash: [u8; 32],
    /// Bare file name as written in the manifest.
    pub name: String,
}

/// Parses a `SHA256SUMS.txt` payload into its checksum entries.
///
/// Blank lines are ignored. An empty or whitespace-only manifest is rejected,
/// because a release with no checksums cannot verify anything.
pub fn parse_sums(text: &str) -> Result<Vec<SumEntry>, String> {
    let mut entries = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line_number = index + 1;
        if raw.trim().is_empty() {
            continue;
        }
        let entry = parse_sums_line(raw)
            .map_err(|message| format!("{SUMS_FILE_NAME} line {line_number}: {message}"))?;
        entries.push(entry);
    }
    if entries.is_empty() {
        return Err(format!("{SUMS_FILE_NAME} has no checksum entries."));
    }
    Ok(entries)
}

/// Parses one manifest line.
///
/// Accepted separators after the 64 hex characters: two spaces
/// (`<hash>  <name>`), one space (`<hash> <name>`), or one space plus the
/// GNU binary marker (`<hash> *<name>`).
fn parse_sums_line(line: &str) -> Result<SumEntry, String> {
    let bytes = line.as_bytes();
    if bytes.len() <= 64 {
        return Err("expected 64 hex characters followed by a file name".to_owned());
    }
    let hash = decode_hex_32(&bytes[..64])?;
    if bytes[64] != b' ' {
        return Err("expected a space after the checksum".to_owned());
    }

    let mut rest = &line[65..];
    if let Some(after_star) = rest.strip_prefix('*') {
        rest = after_star;
    } else if let Some(after_space) = rest.strip_prefix(' ') {
        rest = after_space;
    }
    let name = rest.trim();
    if name.is_empty() {
        return Err("missing file name".to_owned());
    }
    if name.contains(['/', '\\']) {
        return Err("file name must be bare, without directory separators".to_owned());
    }
    Ok(SumEntry {
        hash,
        name: name.to_owned(),
    })
}

/// Looks up a bare file name in parsed checksum entries.
#[must_use]
pub fn lookup_sum<'a>(entries: &'a [SumEntry], name: &str) -> Option<&'a [u8; 32]> {
    entries
        .iter()
        .find(|entry| entry.name == name)
        .map(|entry| &entry.hash)
}

/// Parses the GitHub API asset `digest` field, which has the form
/// `sha256:<64 hex>`.
pub fn parse_api_digest(digest: &str) -> Result<[u8; 32], String> {
    let trimmed = digest.trim();
    let Some(hex) = trimmed.strip_prefix("sha256:") else {
        return Err(format!(
            "The GitHub asset digest is not in sha256:<hex> form: {trimmed}"
        ));
    };
    if hex.len() != 64 {
        return Err(format!(
            "The GitHub asset digest must have 64 hex characters: {trimmed}"
        ));
    }
    decode_hex_32(hex.as_bytes())
        .map_err(|_| format!("The GitHub asset digest has invalid hex characters: {trimmed}"))
}

/// Decodes 64 ASCII hex digits into a 32-byte SHA-256 digest.
fn decode_hex_32(hex: &[u8]) -> Result<[u8; 32], String> {
    if hex.len() != 64 {
        return Err("expected exactly 64 hex characters".to_owned());
    }
    let mut hash = [0u8; 32];
    for (index, pair) in hex.as_chunks::<2>().0.iter().enumerate() {
        let high = hex_nibble(pair[0])?;
        let low = hex_nibble(pair[1])?;
        hash[index] = (high << 4) | low;
    }
    Ok(hash)
}

/// Maps one ASCII hex digit to its nibble value.
fn hex_nibble(byte: u8) -> Result<u8, String> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(format!("invalid hex character: {:?}", char::from(byte))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL_V1_1_0_SUMS: &str = "\
3320dcc1dfd57cacb60126b696483d7c55770c36ad8223ff7851da77322ae2c2  fruiterra-gc-1.1.0-windows-x64-portable.zip
0f3868a85c429230c173dedddbcaf66dce4c7dc9b07f6bcfee66879644a106c1  fruiterra-gc-1.1.0-windows-x64-setup.exe
";

    fn digest(hex: &str) -> [u8; 32] {
        parse_api_digest(&format!("sha256:{hex}")).expect("valid digest")
    }

    #[test]
    fn parses_the_real_v1_1_0_manifest() {
        let entries = parse_sums(REAL_V1_1_0_SUMS).expect("parse v1.1.0 sums");
        assert_eq!(entries.len(), 2);

        assert_eq!(
            entries[0].name,
            "fruiterra-gc-1.1.0-windows-x64-portable.zip"
        );
        assert_eq!(
            entries[0].hash,
            digest("3320dcc1dfd57cacb60126b696483d7c55770c36ad8223ff7851da77322ae2c2")
        );

        assert_eq!(entries[1].name, "fruiterra-gc-1.1.0-windows-x64-setup.exe");
        assert_eq!(
            entries[1].hash,
            digest("0f3868a85c429230c173dedddbcaf66dce4c7dc9b07f6bcfee66879644a106c1")
        );
    }

    #[test]
    fn parses_crlf_line_endings() {
        let crlf = REAL_V1_1_0_SUMS.replace('\n', "\r\n");
        let entries = parse_sums(&crlf).expect("parse CRLF sums");
        assert_eq!(entries, parse_sums(REAL_V1_1_0_SUMS).unwrap());
        assert!(!entries[1].name.contains('\r'));
    }

    #[test]
    fn lookup_finds_known_names_and_ignores_unknown_ones() {
        let entries = parse_sums(REAL_V1_1_0_SUMS).unwrap();
        assert_eq!(
            lookup_sum(&entries, "fruiterra-gc-1.1.0-windows-x64-setup.exe"),
            Some(&digest(
                "0f3868a85c429230c173dedddbcaf66dce4c7dc9b07f6bcfee66879644a106c1"
            ))
        );
        assert_eq!(
            lookup_sum(&entries, "fruiterra-gc-1.2.0-windows-x64-setup.exe"),
            None
        );
        assert_eq!(lookup_sum(&entries, "other.exe"), None);
    }

    #[test]
    fn tolerates_single_space_and_binary_mode_markers() {
        let text = concat!(
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad one-space.exe\n",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad *binary.exe\n",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  two-spaces.exe\n",
        );
        let entries = parse_sums(text).expect("parse tolerant separators");
        let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["one-space.exe", "binary.exe", "two-spaces.exe"]);
        let expected = digest("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        for entry in entries {
            assert_eq!(entry.hash, expected);
        }
    }

    #[test]
    fn rejects_malformed_hex() {
        let non_hex = format!("{}  setup.exe\n", "z".repeat(64));
        let error = parse_sums(&non_hex).expect_err("non-hex must fail");
        assert!(error.contains("invalid hex character"), "{error}");

        let short = format!("{}  setup.exe\n", "a".repeat(63));
        assert!(parse_sums(&short).is_err(), "63 characters must fail");
    }

    #[test]
    fn rejects_a_missing_filename() {
        let hash = "a".repeat(64);
        assert!(parse_sums(&format!("{hash}  \n")).is_err());
        assert!(parse_sums(&format!("{hash}\n")).is_err());
    }

    #[test]
    fn rejects_directory_separators_in_filenames() {
        let hash = "a".repeat(64);
        assert!(parse_sums(&format!("{hash}  ..\\\\escape.exe\n")).is_err());
        assert!(parse_sums(&format!("{hash}  sub/setup.exe\n")).is_err());
    }

    #[test]
    fn rejects_an_empty_manifest() {
        assert!(parse_sums("").is_err());
        assert!(parse_sums("   \n\r\n").is_err());
    }

    #[test]
    fn reports_the_line_number_for_bad_input() {
        let text = format!("{}  good.exe\nnot-a-checksum bad.exe\n", "a".repeat(64));
        let error = parse_sums(&text).expect_err("second line is malformed");
        assert!(error.contains("line 2"), "{error}");
    }

    #[test]
    fn parses_the_api_digest_field() {
        let hash = parse_api_digest(
            "sha256:0f3868a85c429230c173dedddbcaf66dce4c7dc9b07f6bcfee66879644a106c1",
        )
        .expect("valid digest");
        assert_eq!(
            hash,
            digest("0f3868a85c429230c173dedddbcaf66dce4c7dc9b07f6bcfee66879644a106c1")
        );
    }

    #[test]
    fn rejects_malformed_api_digests() {
        assert!(parse_api_digest("").is_err());
        assert!(parse_api_digest("sha256:short").is_err());
        assert!(parse_api_digest(&format!("md5:{}", "a".repeat(64))).is_err());
        assert!(parse_api_digest(&format!("sha256:{}", "g".repeat(64))).is_err());
    }
}
