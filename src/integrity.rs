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
