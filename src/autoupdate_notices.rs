//! Report delayed-update settings that exist before the installer saves its own.

use std::path::Path;
use std::process::Command;

const VARIABLES: [&str; 7] = [
    "CCS_AUTOUPDATE_DELAY_HOURS",
    "CCS_AUTOUPDATE_ALLOW_NEWER",
    "CCS_AUTOUPDATE_CLAUDE",
    "CCS_AUTOUPDATE_CLINE",
    "CCS_AUTOUPDATE_ANTIGRAVITY",
    "CCS_AUTOUPDATE_OPENCODE",
    "CCS_AUTOUPDATE_VIBE",
];

/// Read one assignment from shell-style text without evaluating it.
/// Parameters: text - file contents; name - variable name.
/// Returns: the value without quotes or spaces, or None when not assigned.
fn assigned(text: &str, name: &str) -> Option<String> {
    eprintln!("text=<{} bytes>, name={name:?}", text.len());
    let result = text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        let key = key.trim();
        let key = key.strip_prefix("export ").unwrap_or(key).trim();
        (key == name).then(|| {
            value
                .chars()
                .filter(|c| !c.is_whitespace() && !matches!(c, '"' | '\''))
                .collect()
        })
    });
    eprintln!("{result:?}");
    result
}

/// Read the user manager's environment when one is reachable.
/// Parameters: none.
/// Returns: the environment listing, or empty text without a user manager.
fn manager_environment() -> String {
    eprintln!("parameters=none");
    let result = Command::new("systemctl")
        .args(["--user", "show-environment"])
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    // The listing holds unrelated session values, so only its size is logged.
    eprintln!("result=<{} bytes>", result.len());
    result
}

/// Collect one notice for each place that already defines an updater variable.
/// Parameters: home - target user's home.
/// Returns: notices in lookup order; unreadable files count as absent.
pub(crate) fn collect(home: &Path) -> Vec<String> {
    eprintln!("home={home:?}");
    let manager = manager_environment();
    let mut files = Vec::new();
    for path in [
        home.join(".bashrc"),
        home.join(".profile"),
        home.join(".zshrc"),
        "/etc/environment".into(),
    ] {
        let bytes = std::fs::read(&path).unwrap_or_default();
        files.push((String::from_utf8_lossy(&bytes).into_owned(), path));
    }
    let saved = home.join(".config/linux_codex_claude_code_setup/autoupdate.env");
    let saved_text = std::fs::read_to_string(&saved).unwrap_or_default();
    let mut result = Vec::new();
    for name in VARIABLES {
        let notice = |place: String, value: String, outcome: &str| {
            format!("Notice: {name} already exists in {place} ({value}) - the installer will {outcome} it")
        };
        if let Ok(value) = std::env::var(name) {
            result.push(notice("the current environment".into(), value, "keep"));
        }
        for (text, path) in &files {
            if let Some(value) = assigned(text, name) {
                result.push(notice(path.display().to_string(), value, "keep"));
            }
        }
        if let Some(value) = assigned(&manager, name) {
            result.push(notice("the systemd user environment".into(), value, "keep"));
        }
        if let Some(value) = assigned(&saved_text, name) {
            result.push(notice(saved.display().to_string(), value, "overwrite"));
        }
    }
    eprintln!("result=<{} notices>", result.len());
    result
}
