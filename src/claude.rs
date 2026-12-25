//! Claude Code CLI lifecycle shared by the installer menu and barebones setup.

use crate::defaults::hide_account;
use crate::process::{capture, require_executable, require_tools};
use std::fs;
use std::path::Path;
use std::process::Command;

/// Claude's official installer script URL. It is downloaded to a local file and
/// executed with a pinned version argument; it is never piped into a shell.
const CLAUDE_INSTALL_URL: &str = "https://claude.ai/install.sh";
/// Pinned sha256 of the official https://claude.ai/install.sh script bytes
/// (verified live 2026-12-07). The downloaded installer must match this digest
/// before it is executed; any mismatch refuses the install (fail closed). Plain
/// constant: never read from the environment, so no env override can weaken it.
const CLAUDE_INSTALL_SCRIPT_SHA256: &str =
    "2c5506d110560bf618bbe88f678f2c2a0047c86a9c6585fc84976120b1de0b44";
/// Pinned Claude Code version: npm @anthropic-ai/claude-code 2.1.333, released
/// 2026-11-30. The installer script verifies the binary sha256 from its version
/// manifest, so this pin is fail-closed and intentionally not env-overridable.
const CLAUDE_CODE_VERSION: &str = "2.1.333";

/// Install Claude through its official user installer and preserve its configuration.
/// Parameters: home - accepted target home.
/// Returns: None after the target command is available, or the vendor failure.
pub(crate) fn install(home: &Path) -> Result<(), String> {
    eprintln!("home={home:?}");
    require_tools(&["curl", "bash", "sha256sum", "timeout"])?;
    let launcher = home.join(".local/bin/claude");
    if fs::symlink_metadata(&launcher).is_ok() && !launcher.exists() {
        eprintln!(
            "Removing dangling Claude Code launcher: {}",
            launcher.display()
        );
        fs::remove_file(&launcher).map_err(|e| e.to_string())?;
    }
    let mut paths = vec![home.join(".local/bin")];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let path = std::env::join_paths(paths).map_err(|e| e.to_string())?;
    if require_executable(&launcher).is_err() {
        let script = home.join(format!(
            ".cache/linux_codex_claude_code_setup/claude-install-{}.sh",
            std::process::id()
        ));
        fs::create_dir_all(script.parent().unwrap()).map_err(|e| e.to_string())?;
        let result = (|| {
            capture(
                Command::new("curl")
                    .args([
                        "--proto",
                        "=https",
                        "--tlsv1.2",
                        "-fsSL",
                        "--max-time",
                        "300",
                        CLAUDE_INSTALL_URL,
                        "-o",
                    ])
                    .arg(&script),
            )?;
            // Fail closed: the downloaded installer must match the pinned
            // sha256 before it runs.
            crate::integrity::require_sha256(&script, CLAUDE_INSTALL_SCRIPT_SHA256)?;
            // Run the downloaded script file (never a pipe) with the pinned
            // Claude Code version; the script verifies the binary sha256.
            capture(
                Command::new("timeout")
                    .args(["600", "bash"])
                    .arg(&script)
                    .arg(CLAUDE_CODE_VERSION)
                    .env("HOME", home)
                    .env("PATH", &path),
            )?;
            Ok::<_, String>(())
        })();
        let _ = fs::remove_file(script);
        result?;
    }
    require_executable(&launcher)?;
    for args in [["install", "latest"].as_slice(), ["update"].as_slice()] {
        if let Err(error) = capture(
            Command::new("timeout")
                .arg("300")
                .arg(&launcher)
                .args(args)
                .env("HOME", home)
                .env("PATH", &path),
        ) {
            eprintln!("Claude update failed; retaining the installed executable: {error}");
        }
    }
    eprintln!("None");
    Ok(())
}

/// Hide the signed-in account from the Claude Code UI, keeping other settings.
/// Parameters: home - accepted target home.
/// Returns: None after the settings merge, or its read/write failure.
pub(crate) fn hide_account_info(home: &Path) -> Result<(), String> {
    eprintln!("home={home:?}");
    hide_account(&home.join(".claude/settings.json"), true)?;
    eprintln!("None");
    Ok(())
}

/// Report a target-user launcher or a login-shell command.
/// Parameters: home - accepted target home.
/// Returns: whether Claude Code is available to the target user.
pub(crate) fn detect(home: &Path) -> bool {
    eprintln!("home={home:?}");
    let result = require_executable(&home.join(".local/bin/claude")).is_ok()
        || capture(
            Command::new("bash")
                .args(["-lc", "command -v claude"])
                .env("HOME", home),
        )
        .is_ok();
    eprintln!("{result}");
    result
}

/// Remove the user launcher and account display setting, keeping user data.
/// Parameters: home - accepted target home.
/// Returns: None after removal; an unreadable settings file is left untouched.
pub(crate) fn uninstall(home: &Path) -> Result<(), String> {
    eprintln!("home={home:?}");
    let launcher = home.join(".local/bin/claude");
    if fs::symlink_metadata(&launcher).is_ok() {
        fs::remove_file(&launcher).map_err(|e| e.to_string())?;
    }
    let settings = home.join(".claude/settings.json");
    if settings.is_file() {
        if let Err(error) = hide_account(&settings, false) {
            eprintln!("Claude settings left unchanged: {error}");
        }
    }
    eprintln!("None");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    /// The Claude installer URL, script sha256 pin and pinned version are fixed.
    /// Parameters: none.
    /// Returns: None.
    fn claude_install_pin_is_present() {
        println!("parameters=none");
        assert_eq!(CLAUDE_INSTALL_URL, "https://claude.ai/install.sh");
        assert_eq!(
            CLAUDE_INSTALL_SCRIPT_SHA256,
            "2c5506d110560bf618bbe88f678f2c2a0047c86a9c6585fc84976120b1de0b44"
        );
        assert_eq!(CLAUDE_CODE_VERSION, "2.1.333");
        println!("None");
    }
}
