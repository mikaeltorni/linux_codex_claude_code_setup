//! Fail-closed sha256 verification and hardened downloads for pinned vendor artifacts.

use crate::process::{capture, require_tools};
use std::path::Path;
use std::process::Command;

/// Normalize and validate a pinned sha256 digest constant (fail closed).
/// Parameters: expected - pinned hex digest constant from source code.
/// Returns: lowercase 64-character hex digest, or a pin-validation error.
fn pin(expected: &str) -> Result<String, String> {
    eprintln!("expected={expected:?}");
    let result = expected.trim().to_ascii_lowercase();
    if result.len() != 64 || !result.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!(
            "pinned sha256 must be a non-empty 64-character hex digest, got {expected:?}"
        ));
    }
    eprintln!("{result:?}");
    Ok(result)
}

/// Compare an actual digest with a pinned expected digest.
/// Parameters: actual - computed digest text; expected - pinned digest constant.
/// Returns: None when they match, otherwise a mismatch or invalid-pin error.
pub(crate) fn verify_sha256_hex(actual: &str, expected: &str) -> Result<(), String> {
    eprintln!("actual={actual:?}, expected={expected:?}");
    let expected = pin(expected)?;
    let actual = actual.trim().to_ascii_lowercase();
    if actual != expected {
        return Err(format!("sha256 mismatch: expected {expected}, got {actual}"));
    }
    eprintln!("None");
    Ok(())
}

/// Compute the lowercase hex sha256 of a local file with coreutils sha256sum.
/// Parameters: path - downloaded artifact to hash.
/// Returns: hex digest, or the sha256sum failure.
fn sha256_hex(path: &Path) -> Result<String, String> {
    eprintln!("path={path:?}");
    require_tools(&["sha256sum"])?;
    let output = capture(Command::new("sha256sum").arg(path))?;
    let result = output
        .split_whitespace()
        .next()
        .ok_or_else(|| format!("sha256sum produced no digest for {}", path.display()))?
        .to_ascii_lowercase();
    eprintln!("{result:?}");
    Ok(result)
}

/// Verify a downloaded artifact against a pinned sha256 digest (fail closed).
/// The pin is validated before any tool runs, so it can never be empty or weak.
/// Parameters: path - downloaded artifact; expected - pinned hex digest constant.
/// Returns: None when the artifact matches the pin, otherwise a verification error.
pub(crate) fn require_sha256(path: &Path, expected: &str) -> Result<(), String> {
    eprintln!("path={path:?}, expected={expected:?}");
    let expected = pin(expected)?;
    let actual = sha256_hex(path)?;
    verify_sha256_hex(&actual, &expected)?;
    eprintln!("None");
    Ok(())
}

/// Download a URL to a local file with hardened curl flags; never pipe the result.
/// Parameters: url - https artifact URL; destination - local file to create; home - target user home for curl.
/// Returns: None after the file is written, or the curl failure.
pub(crate) fn download(url: &str, destination: &Path, home: &Path) -> Result<(), String> {
    eprintln!("url={url:?}, destination={destination:?}, home={home:?}");
    require_tools(&["curl"])?;
    capture(
        Command::new("curl")
            .args([
                "--proto",
                "=https",
                "--tlsv1.2",
                "-fsSL",
                "--max-time",
                "300",
                url,
                "-o",
            ])
            .arg(destination)
            .env("HOME", home),
    )?;
    eprintln!("None");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// sha256 of the exact bytes "hello\n" (verified with coreutils sha256sum).
    const HELLO_SHA256: &str =
        "5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03";

    #[test]
    /// Accept a digest that matches the pin, normalizing case and whitespace.
    /// Parameters: none.
    /// Returns: None.
    fn verify_sha256_hex_accepts_a_matching_digest() {
        println!("parameters=none");
        assert!(verify_sha256_hex(HELLO_SHA256, HELLO_SHA256).is_ok());
        assert!(verify_sha256_hex(HELLO_SHA256, &HELLO_SHA256.to_uppercase()).is_ok());
        assert!(verify_sha256_hex(&format!("  {HELLO_SHA256}  "), HELLO_SHA256).is_ok());
        println!("None");
    }

    #[test]
    /// Reject a digest that does not match the pin.
    /// Parameters: none.
    /// Returns: None.
    fn verify_sha256_hex_rejects_mismatch() {
        println!("parameters=none");
        let wrong = "0".repeat(64);
        let result = verify_sha256_hex(HELLO_SHA256, &wrong);
        assert!(result.is_err(), "{result:?}");
        assert!(result.unwrap_err().contains("sha256 mismatch"));
        println!("None");
    }

    #[test]
    /// Fail closed on empty or malformed pinned digests.
    /// Parameters: none.
    /// Returns: None.
    fn verify_sha256_hex_fails_closed_on_bad_pin() {
        println!("parameters=none");
        for bad in [
            "",
            "   ",
            "abc",
            &"0".repeat(63),
            &"0".repeat(65),
            &"g".repeat(64),
        ] {
            let result = verify_sha256_hex(HELLO_SHA256, bad);
            assert!(result.is_err(), "pin {bad:?} must be rejected: {result:?}");
        }
        println!("None");
    }

    #[test]
    /// Verify a real file end to end and reject mismatch/empty pins.
    /// Parameters: none.
    /// Returns: None.
    fn require_sha256_verifies_and_rejects_a_real_file() {
        println!("parameters=none");
        let dir = std::env::temp_dir().join(format!("integrity-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("hello.txt");
        fs::write(&file, "hello\n").unwrap();
        let actual = sha256_hex(&file).unwrap();
        assert_eq!(actual, HELLO_SHA256);
        assert!(require_sha256(&file, &actual).is_ok());
        let wrong = require_sha256(&file, &"0".repeat(64));
        assert!(wrong.is_err(), "{wrong:?}");
        // An empty pin fails closed before any external tool runs.
        let empty = require_sha256(&file, "");
        assert!(empty.is_err(), "{empty:?}");
        fs::remove_dir_all(&dir).unwrap();
        println!("None");
    }
}
