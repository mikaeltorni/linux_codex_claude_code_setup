//! Native delayed Claude/Cline updates and user timer lifecycle.
use crate::files::{publish, write_generated};
use crate::instances::require_home;
use crate::process::{capture, require_executable};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// Minimum publication delay for updates in hours (fail closed): registry and
/// env-configured delays below 24 hours are rejected.
const MIN_DELAY_HOURS: f64 = 24.0;
/// Pinned Claude Code version: npm @anthropic-ai/claude-code 2.1.333, released
/// 2026-11-30 (newest version published on/before 2026-11-30). Registry-driven
/// updates install this version by default.
pub(crate) const CLAUDE_PINNED_VERSION: &str = "2.1.333";
/// Pinned Cline version: cline 3.0.76 on registry.npmjs.org, published
/// 2026-11-26. Registry-driven updates install cline@3.0.76 by default.
const CLINE_PINNED_VERSION: &str = "3.0.76";
/// Environment opt-in that allows registry-driven updates to versions newer
/// than the pinned ones (CCS_AUTOUPDATE_ALLOW_NEWER=1).
const ALLOW_NEWER_ENV: &str = "CCS_AUTOUPDATE_ALLOW_NEWER";
/// Per-harness enable toggles (`1` default, `0` disables) for every harness the
/// timer updates on boot and daily.
const HARNESS_TOGGLES: [(&str, &str); 5] = [
    ("claude", "CCS_AUTOUPDATE_CLAUDE"),
    ("cline", "CCS_AUTOUPDATE_CLINE"),
    ("antigravity", "CCS_AUTOUPDATE_ANTIGRAVITY"),
    ("opencode", "CCS_AUTOUPDATE_OPENCODE"),
    ("vibe", "CCS_AUTOUPDATE_VIBE"),
];

/// Decide whether one harness update is enabled from the process env, then the saved env file.
/// Parameters: home - target home; variable - toggle name such as CCS_AUTOUPDATE_VIBE.
/// Returns: false only when the toggle is explicitly `0`.
fn harness_enabled(home: &Path, variable: &str) -> bool {
    eprintln!("home={home:?}, variable={variable}");
    let mut value = std::env::var(variable).ok();
    if value.is_none() {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        let text = fs::read_to_string(config.join("linux_codex_claude_code_setup/autoupdate.env")).unwrap_or_default();
        for line in text.lines() {
            if let Some((key, raw)) = line.trim().split_once('=') {
                if key == variable {
                    value = Some(raw.trim().trim_matches(['\'', '"']).to_string());
                }
            }
        }
    }
    let result = value.as_deref() != Some("0");
    eprintln!("{result}");
    result
}

/// Record each harness's last update outcome as CCS_AUTOUPDATE_STATUS_<HARNESS> lines.
/// Parameters: home - target home; statuses - (harness, status) pairs.
/// Returns: None after writing ~/.local/state/linux_codex_claude_code_setup/autoupdate-status.env.
fn write_status(home: &Path, statuses: &[(String, String)]) -> Result<(), String> {
    eprintln!("home={home:?}, statuses={statuses:?}");
    let dir = home.join(".local/state/linux_codex_claude_code_setup");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_secs();
    let mut text = format!("CCS_AUTOUPDATE_STATUS_TIME={now}\n");
    for (name, status) in statuses {
        text.push_str(&format!("CCS_AUTOUPDATE_STATUS_{}={status}\n", name.to_uppercase()));
    }
    fs::write(dir.join("autoupdate-status.env"), text).map_err(|e| e.to_string())?;
    eprintln!("None");
    Ok(())
}

/// Run a harness's own self-updater (antigravity, opencode, vibe) with a timeout.
/// Parameters: home - target home; name - harness name.
/// Returns: `missing` when the launcher is absent, otherwise `updated` after success.
fn self_update(home: &Path, name: &str) -> Result<String, String> {
    eprintln!("home={home:?}, name={name}");
    let (launcher, mut command) = match name {
        "antigravity" => {
            let bin = home.join(".local/bin/agy");
            let mut c = Command::new("timeout");
            c.arg("600").arg(&bin).arg("update");
            (bin, c)
        }
        "opencode" => {
            let bin = home.join(".local/bin/opencode");
            let mut c = Command::new("timeout");
            c.arg("600").arg(&bin).arg("upgrade");
            (bin, c)
        }
        _ => {
            let bin = home.join(".local/bin/vibe");
            let mut c = Command::new("timeout");
            c.args(["600", "uv", "tool", "upgrade", "mistral-vibe"]);
            (bin, c)
        }
    };
    if require_executable(&launcher).is_err() {
        eprintln!("missing");
        return Ok("missing".into());
    }
    let path = format!("{}:{}", home.join(".local/bin").display(), std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".into()));
    capture(command.env("HOME", home).env("PATH", path).stdin(std::process::Stdio::null()))?;
    eprintln!("updated");
    Ok("updated".into())
}

#[derive(Debug)]
pub enum Action {
    Run,
    Install,
    Detect,
    Notices,
    Uninstall,
    Resolve {
        installed: String,
        hours: f64,
        now: i64,
    },
}
#[derive(Debug)]
pub struct Args {
    pub home: PathBuf,
    pub action: Action,
    pub hours: Option<f64>,
}

/// Convert all action, numeric and path operands before executing updates.
/// Parameters: tokens - complete raw public arguments; home - target process home.
/// Returns: a fully typed request or usage error.
pub fn parse(tokens: &[String], home: PathBuf) -> Result<Args, String> {
    eprintln!("tokens={tokens:?}, home={home:?}");
    let mut result = Args { home, hours: None, action: match tokens.first().map(String::as_str) {
        None | Some("run") => Action::Run, Some("install") => Action::Install,
        Some("detect") => Action::Detect,
        Some("notices") => Action::Notices, Some("uninstall") => Action::Uninstall,
        Some("resolve") if tokens.len() == 4 => Action::Resolve { installed: tokens[1].clone(), hours: tokens[2].parse().map_err(|_| "delay must be numeric")?, now: tokens[3].parse().map_err(|_| "now must be Unix seconds")? },
        _ => return Err("agent-autoupdate {run|install|detect|notices|uninstall} [--home PATH] [--delay-hours HOURS]; resolve INSTALLED HOURS NOW_UNIX".into()),
    }};
    if !matches!(result.action, Action::Resolve { .. }) {
        let mut rest = tokens.iter().skip(1);
        while let Some(flag) = rest.next() {
            match flag.as_str() {
                "--home" => result.home = PathBuf::from(rest.next().ok_or("missing home")?),
                "--delay-hours" => {
                    result.hours = Some(
                        rest.next()
                            .ok_or("missing hours")?
                            .parse()
                            .map_err(|_| "delay must be numeric")?,
                    )
                }
                _ => return Err(format!("unknown updater option: {flag}")),
            }
        }
    }
    eprintln!("{result:?}");
    Ok(result)
}

/// Parse an exact stable version without accepting prerelease or metadata suffixes.
/// Parameters: version - raw version text.
/// Returns: numeric semantic version parts or absence for non-stable text.
fn stable(version: &str) -> Option<[u64; 3]> {
    eprintln!("version={version:?}");
    let parts = version.split('.').collect::<Vec<_>>();
    let result = if parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    {
        parts
            .iter()
            .map(|p| p.parse::<u64>())
            .collect::<Result<Vec<_>, _>>()
            .ok()
            .and_then(|v| v.try_into().ok())
    } else {
        None
    };
    eprintln!("{result:?}");
    result
}

/// Require a finite delay of at least MIN_DELAY_HOURS before selecting a release.
/// Parameters: hours - converted delay in hours.
/// Returns: None for an accepted delay or a domain error.
fn require_delay(hours: f64) -> Result<(), String> {
    eprintln!("hours={hours:?}");
    if !hours.is_finite() || hours < MIN_DELAY_HOURS {
        return Err(format!(
            "delay must be finite and at least {MIN_DELAY_HOURS} hours (CCS_AUTOUPDATE_DELAY_HOURS)"
        ));
    }
    eprintln!("None");
    Ok(())
}

/// Read the explicit opt-in for registry-driven updates beyond the pinned versions.
/// Parameters: none; the process environment carries the opt-in flag.
/// Returns: whether newer-than-pinned registry updates are allowed.
fn allow_newer() -> bool {
    let result = std::env::var(ALLOW_NEWER_ENV)
        .ok()
        .filter(|v| !v.is_empty())
        .as_deref()
        == Some("1");
    eprintln!("{result}");
    result
}

/// Select the pinned version when it advances the installed version.
/// Parameters: installed - installed version text; pinned - pinned version text.
/// Returns: the pinned version when newer than installed (or installed unknown), else None.
fn pinned_update(installed: &str, pinned: &str) -> Option<String> {
    eprintln!("installed={installed:?}, pinned={pinned:?}");
    let current = stable(installed.trim());
    let result = match stable(pinned) {
        Some(pin) if current.is_none_or(|cur| pin > cur) => Some(pinned.to_string()),
        _ => None,
    };
    eprintln!("{result:?}");
    result
}

/// Require an npm time response before considering package publication data.
/// Parameters: releases - decoded npm timestamp table.
/// Returns: the accepted object or a response-shape error.
fn require_releases(releases: &Value) -> Result<&serde_json::Map<String, Value>, String> {
    eprintln!("releases={releases:?}");
    let result = releases
        .as_object()
        .ok_or("npm time response must be an object")?;
    eprintln!("{result:?}");
    Ok(result)
}

/// Select the newest eligible stable release that advances the installed version.
/// Parameters: installed - installed version text; hours - converted publication delay; now - current Unix seconds; releases - decoded npm timestamp table.
/// Returns: selected version or absence when no forward release has aged enough.
pub fn resolve(
    installed: &str,
    hours: f64,
    now: i64,
    releases: &Value,
) -> Result<Option<String>, String> {
    eprintln!("installed={installed:?}, hours={hours:?}, now={now}, releases={releases:?}");
    require_delay(hours)?;
    let entries = require_releases(releases)?;
    let current = stable(installed.trim());
    let mut candidates = entries
        .iter()
        .filter_map(|(version, stamp)| {
            stable(version)
                .filter(|v| current.is_none_or(|i| *v > i))
                .map(|key| (key, version, stamp))
        })
        .collect::<Vec<_>>();
    candidates.sort_unstable_by_key(|item| std::cmp::Reverse(item.0));
    let mut result = None;
    for (_, version, stamp) in candidates {
        let timestamp = stamp.as_str().ok_or("npm publication time must be text")?;
        let epoch = capture(Command::new("date").args(["-u", "-d", timestamp, "+%s"]))?
            .trim()
            .parse::<i64>()
            .map_err(|_| "invalid publication timestamp")?;
        if epoch as f64 <= now as f64 - hours * 3600.0 {
            result = Some(version.clone());
            break;
        }
    }
    eprintln!("{result:?}");
    Ok(result)
}

/// Read only known assignments from a legacy env file without evaluating shell code.
/// Parameters: home - target home.
/// Returns: converted saved delay, optional npm prefix and explicit newer-version opt-in.
fn saved(home: &Path) -> Result<(f64, Option<PathBuf>, bool), String> {
    eprintln!("home={home:?}");
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    let path = config.join("linux_codex_claude_code_setup/autoupdate.env");
    let text = match fs::read_to_string(path) {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let mut hours = std::env::var("CCS_AUTOUPDATE_DELAY_HOURS").unwrap_or_else(|_| "24".into());
    let mut allow = std::env::var(ALLOW_NEWER_ENV).unwrap_or_else(|_| "0".into());
    let mut prefix = std::env::var_os("CLINE_NPM_PREFIX").map(PathBuf::from);
    for line in text.lines() {
        if let Some((key, value)) = line.trim().split_once('=') {
            let value = value.trim().trim_matches(['\'', '"']);
            match key {
                "CCS_AUTOUPDATE_DELAY_HOURS" => hours = value.into(),
                "CLINE_NPM_PREFIX" => prefix = Some(PathBuf::from(value)),
                _ if key == ALLOW_NEWER_ENV => allow = value.into(),
                _ => (),
            }
        }
    }
    let result = (
        hours.parse().map_err(|_| "saved delay must be numeric")?,
        prefix,
        allow == "1",
    );
    eprintln!("{result:?}");
    Ok(result)
}

/// Read an installed CLI version only from this target user's own launcher.
/// Parameters: command - target executable; home - target account environment.
/// Returns: extracted stable version text or an empty version for a missing CLI.
fn installed(command: &Path, home: &Path) -> Result<String, String> {
    eprintln!("command={command:?}, home={home:?}");
    let text = if require_executable(command).is_ok() {
        capture(Command::new(command).arg("--version").env("HOME", home))?
    } else {
        String::new()
    };
    let result = text
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .find(|v| stable(v).is_some())
        .unwrap_or("")
        .to_string();
    eprintln!("{result:?}");
    Ok(result)
}

/// Resolve one package from npm without invoking an inherited user's CLI.
/// Parameters: package - npm registry package; current - installed version; hours - accepted delay; now - update clock.
/// Returns: forward eligible version or absence.
fn registry(package: &str, current: &str, hours: f64, now: i64) -> Result<Option<String>, String> {
    eprintln!("package={package:?}, current={current:?}, hours={hours:?}, now={now}");
    let raw =
        capture(Command::new("timeout").args(["120", "npm", "view", package, "time", "--json"]))?;
    let releases: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let result = resolve(current, hours, now, &releases)?;
    eprintln!("{result:?}");
    Ok(result)
}

/// Update Claude and Cline independently while preserving every Codex runtime.
/// Registry-driven updates install the pinned versions by default; versions
/// newer than the pins require the explicit CCS_AUTOUPDATE_ALLOW_NEWER=1 opt-in.
/// Parameters: home - validated target home; hours - accepted publication delay; prefix - dedicated Cline prefix; allow_newer - explicit newer-version opt-in.
/// Returns: None after best-effort independent updates; failures are printed for service diagnostics.
fn run(home: &Path, hours: f64, prefix: &Path, allow_newer: bool) -> Result<(), String> {
    eprintln!("home={home:?}, hours={hours:?}, prefix={prefix:?}, allow_newer={allow_newer}");
    require_delay(hours)?;
    crate::npm_prefix::require_prefix(prefix, home)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs() as i64;
    let mut statuses: Vec<(String, String)> = Vec::new();
    for (package, name, pinned) in [
        ("@anthropic-ai/claude-code", "claude", CLAUDE_PINNED_VERSION),
        ("cline", "cline", CLINE_PINNED_VERSION),
    ] {
        let toggle = HARNESS_TOGGLES.iter().find(|(h, _)| *h == name).map(|(_, v)| *v).unwrap_or("");
        if !harness_enabled(home, toggle) {
            println!("{name} autoupdate disabled by {toggle}=0");
            statuses.push((name.into(), "disabled".into()));
            continue;
        }
        let result: Result<String, String> = (|| {
            let command = home.join(".local/bin").join(name);
            if name == "claude" && require_executable(&command).is_err() {
                println!("claude missing; skipping Claude Code");
                return Ok("missing".into());
            }
            let current = installed(&command, home)?;
            let version = if allow_newer {
                registry(package, &current, hours, now)?
            } else {
                pinned_update(&current, pinned)
            };
            if let Some(version) = version {
                if name == "claude" {
                    capture(
                        Command::new("timeout")
                            .arg("300")
                            .arg(&command)
                            .args(["install", &version])
                            .env("HOME", home),
                    )?;
                } else {
                    crate::vendors::require_launcher(&command, &prefix.join("bin/cline"))?;
                    crate::npm_prefix::install(
                        prefix,
                        &format!("cline@{version}"),
                        home,
                        Some("cline"),
                    )?;
                    crate::vendors::link(&command, &prefix.join("bin/cline"))?;
                }
                return Ok("updated".into());
            }
            Ok("current".into())
        })();
        statuses.push((name.into(), match result {
            Ok(status) => status,
            Err(error) => {
                eprintln!("{name} update skipped: {error}");
                "failed".into()
            }
        }));
    }
    for (name, toggle) in &HARNESS_TOGGLES[2..] {
        if !harness_enabled(home, toggle) {
            println!("{name} autoupdate disabled by {toggle}=0");
            statuses.push(((*name).into(), "disabled".into()));
            continue;
        }
        statuses.push(((*name).into(), self_update(home, name).unwrap_or_else(|error| {
            eprintln!("{name} update skipped: {error}");
            "failed".into()
        })));
    }
    if let Err(error) = write_status(home, &statuses) {
        eprintln!("status write skipped: {error}");
    }
    eprintln!("None");
    Ok(())
}

/// Apply a timer operation or delayed update using fully parsed settings.
/// Parameters: args - typed lifecycle or resolver request; releases - optional resolver input object.
/// Returns: selected version text or a lifecycle result flag for process status.
pub fn execute(args: &Args, releases: Option<&Value>) -> Result<(String, bool), String> {
    eprintln!("args={args:?}, releases={releases:?}");
    if let Action::Resolve {
        installed,
        hours,
        now,
    } = &args.action
    {
        let result = (
            resolve(
                installed,
                *hours,
                *now,
                releases.ok_or("missing npm times")?,
            )?
            .unwrap_or_default(),
            true,
        );
        eprintln!("{result:?}");
        return Ok(result);
    }
    if !matches!(args.action, Action::Run) {
        require_home(&args.home)?;
    }
    let systemd = args.home.join(".config/systemd/user");
    let timer = systemd.join("agent-autoupdate.timer");
    if matches!(args.action, Action::Notices) {
        for notice in crate::autoupdate_notices::collect(&args.home) {
            eprintln!("{notice}");
        }
        let result = (String::new(), true);
        eprintln!("{result:?}");
        return Ok(result);
    }
    if matches!(args.action, Action::Detect) {
        let result = (String::new(), timer.is_file());
        eprintln!("{result:?}");
        return Ok(result);
    }
    let config = args
        .home
        .join(".config/linux_codex_claude_code_setup/autoupdate.env");
    let engine = args
        .home
        .join(".local/share/linux_codex_claude_code_setup/agent-autoupdate");
    match args.action {
        Action::Uninstall => uninstall_timer(&args.home, &systemd, &engine, &config)?,
        Action::Run | Action::Install => {
            let (saved_hours, saved_prefix, saved_allow_newer) = saved(&args.home)?;
            let hours = args.hours.unwrap_or(saved_hours);
            require_delay(hours)?;
            let allow_newer = allow_newer() || saved_allow_newer;
            let prefix = saved_prefix.unwrap_or_else(|| {
                args.home
                    .join(".local/share/linux_codex_claude_code_setup/cline-npm")
            });
            if matches!(args.action, Action::Run) {
                run(&args.home, hours, &prefix, allow_newer)?;
            } else {
                install_timer(&systemd, &engine, &config, &prefix, hours, &args.home, allow_newer)?;
            }
        }
        _ => unreachable!("resolved/detected above"),
    }
    let result = (String::new(), true);
    eprintln!("{result:?}");
    Ok(result)
}

/// Reload the user manager without treating a headless session as an installation failure.
/// Parameters: none; systemctl addresses the current target user's manager.
/// Returns: None after attempting the silent daemon reload.
fn reload_manager() {
    eprintln!("parameters=none");
    if let Err(error) = capture(Command::new("systemctl").args(["--user", "daemon-reload"])) {
        eprintln!("user manager unavailable; units retained: {error}");
    }
    eprintln!("None");
}

/// Publish native updater assets and silently enable only its user timer.
/// Parameters: systemd - target user units; engine - installed native updater; config - saved env path; prefix - dedicated Cline prefix; hours - converted delay; home - target account home; allow_newer - explicit newer-version opt-in to persist.
/// Returns: None after writing units and attempting live activation.
fn install_timer(
    systemd: &Path,
    engine: &Path,
    config: &Path,
    prefix: &Path,
    hours: f64,
    home: &Path,
    allow_newer: bool,
) -> Result<(), String> {
    eprintln!("systemd={systemd:?}, engine={engine:?}, config={config:?}, prefix={prefix:?}, hours={hours:?}, home={home:?}, allow_newer={allow_newer}");
    require_delay(hours)?;
    crate::npm_prefix::require_prefix(prefix, home)?;
    publish(
        engine,
        &std::env::current_exe().map_err(|e| e.to_string())?,
        0o755,
    )?;
    write_generated(
        config,
        &format!(
            "CCS_AUTOUPDATE_DELAY_HOURS={hours}\nCLINE_NPM_PREFIX={}\n{ALLOW_NEWER_ENV}={}\n{}",
            prefix.display(),
            if allow_newer { "1" } else { "0" },
            HARNESS_TOGGLES
                .iter()
                .map(|(_, v)| format!("{v}={}\n", if harness_enabled(home, v) { "1" } else { "0" }))
                .collect::<String>()
        ),
        0o600,
    )?;
    let escaped = engine
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%");
    write_generated(&systemd.join("agent-autoupdate.service"), &format!("[Unit]\nDescription=Delayed auto-update for Claude Code, Cline, Antigravity, opencode and Vibe\nAfter=default.target\n[Service]\nType=oneshot\nExecStart=\"{escaped}\" run\n"), 0o644)?;
    write_generated(&systemd.join("agent-autoupdate.timer"), "[Unit]\nDescription=Agent harness updates on boot and daily\n[Timer]\nOnStartupSec=2min\nOnUnitActiveSec=1d\nPersistent=true\n[Install]\nWantedBy=timers.target\n", 0o644)?;
    for name in ["agent-autoupdate.sh", "npm_atomic_install.sh"] {
        let legacy = engine.with_file_name(name);
        if legacy.is_file() {
            fs::remove_file(legacy).map_err(|e| e.to_string())?;
        }
    }
    reload_manager();
    if let Err(error) = capture(Command::new("systemctl").args([
        "--user",
        "enable",
        "--now",
        "agent-autoupdate.timer",
    ])) {
        eprintln!("timer activation deferred to next user login: {error}");
    }
    eprintln!("None");
    Ok(())
}

/// Remove only updater assets and units while retaining every installed CLI.
/// Parameters: home - target user; systemd - unit directory; engine - installed updater; config - managed env file.
/// Returns: None after removal and silent user-manager reload.
fn uninstall_timer(
    home: &Path,
    systemd: &Path,
    engine: &Path,
    config: &Path,
) -> Result<(), String> {
    eprintln!("home={home:?}, systemd={systemd:?}, engine={engine:?}, config={config:?}");
    let _ = capture(Command::new("systemctl").args([
        "--user",
        "disable",
        "--now",
        "agent-autoupdate.timer",
    ]));
    for path in [
        systemd.join("agent-autoupdate.timer"),
        systemd.join("agent-autoupdate.service"),
        engine.to_path_buf(),
        config.to_path_buf(),
        home.join(".local/share/linux_codex_claude_code_setup/agent-autoupdate.sh"),
        home.join(".local/share/linux_codex_claude_code_setup/npm_atomic_install.sh"),
    ] {
        if path.exists() {
            fs::remove_file(path).map_err(|e| e.to_string())?;
        }
    }

    reload_manager();
    eprintln!("None");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    /// The delay floor rejects every value under 24 hours and accepts 24+.
    /// Parameters: none.
    /// Returns: None.
    fn delay_floor_is_twenty_four_hours() {
        println!("parameters=none");
        for bad in [0.0, 1.0, 12.0, 23.0, 23.999, -1.0, f64::NAN, f64::INFINITY] {
            let result = require_delay(bad);
            assert!(result.is_err(), "delay {bad} must be rejected: {result:?}");
            assert!(result.unwrap_err().contains("at least 24 hours"));
        }
        assert!(require_delay(24.0).is_ok());
        assert!(require_delay(48.0).is_ok());
        println!("None");
    }

    #[test]
    /// Pinned updates advance only up to the pinned version, never downgrade.
    /// Parameters: none.
    /// Returns: None.
    fn pinned_update_targets_the_pin_only() {
        println!("parameters=none");
        assert_eq!(
            pinned_update("1.2.3", CLAUDE_PINNED_VERSION).as_deref(),
            Some("2.1.333")
        );
        assert_eq!(
            pinned_update("", CLAUDE_PINNED_VERSION).as_deref(),
            Some("2.1.333")
        );
        assert_eq!(pinned_update("2.1.333", CLAUDE_PINNED_VERSION), None);
        assert_eq!(pinned_update("3.0.0", CLAUDE_PINNED_VERSION), None);
        assert_eq!(
            pinned_update("1.2.3", CLINE_PINNED_VERSION).as_deref(),
            Some("3.0.76")
        );
        assert_eq!(
            format!("cline@{CLINE_PINNED_VERSION}"),
            crate::vendors::CLINE_PACKAGE_SPEC
        );
        println!("None");
    }

    #[test]
    /// Pinned autoupdate constants match the audited registry releases.
    /// Parameters: none.
    /// Returns: None.
    fn pinned_autoupdate_constants_are_present() {
        println!("parameters=none");
        assert_eq!(MIN_DELAY_HOURS, 24.0);
        assert_eq!(CLAUDE_PINNED_VERSION, "2.1.333");
        assert_eq!(CLINE_PINNED_VERSION, "3.0.76");
        assert_eq!(ALLOW_NEWER_ENV, "CCS_AUTOUPDATE_ALLOW_NEWER");
    }

    /// Verify per-harness toggles default on and honor an explicit 0 in the saved env file.
    /// Parameters: none.
    /// Returns: None; panics on mismatch.
    #[test]
    fn harness_toggles_default_on_and_disable_with_zero() {
        eprintln!("parameters=none");
        let home = std::env::temp_dir().join(format!("ccs-toggle-{}", std::process::id()));
        let config = home.join(".config/linux_codex_claude_code_setup");
        fs::create_dir_all(&config).unwrap();
        fs::write(config.join("autoupdate.env"), "CCS_AUTOUPDATE_TEST_ONLY_VIBE=0\n").unwrap();
        assert!(!harness_enabled(&home, "CCS_AUTOUPDATE_TEST_ONLY_VIBE"));
        assert!(harness_enabled(&home, "CCS_AUTOUPDATE_TEST_ONLY_OPENCODE"));
        write_status(&home, &[("vibe".into(), "disabled".into())]).unwrap();
        let status = fs::read_to_string(home.join(".local/state/linux_codex_claude_code_setup/autoupdate-status.env")).unwrap();
        assert!(status.contains("CCS_AUTOUPDATE_STATUS_VIBE=disabled"));
        fs::remove_dir_all(home).unwrap();
        eprintln!("None");
    }
}
