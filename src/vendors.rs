//! Native optional vendor operations with staged npm updates and preserved config.

use crate::components::Vendor;
use crate::defaults::{merge_grok, merge_opencode, require_grok_config, require_opencode_config};
use crate::npm_prefix::scratch;
use crate::process::{capture, require_executable, require_tools};
use std::env;
use std::fs;
use std::io::Read;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Pinned uv release (published 2026-11-24). uv is installed from this GitHub
/// release tarball with a verified sha256; the astral.sh install script is
/// never downloaded or executed. Not env-overridable: the pin fails closed.
const UV_VERSION: &str = "0.13.10";
/// sha256 of uv-x86_64-unknown-linux-gnu.tar.gz at tag 0.13.10, matching the
/// release's own uv-x86_64-unknown-linux-gnu.tar.gz.sha256 asset.
const UV_TARBALL_SHA256: &str =
    "bf65ac1a0af10f92c522d91ac096c7c0a39657647b155577e7836c2cbbb4526c";

/// Pinned opencode release tag (published 2026-11-29). opencode is installed
/// from this GitHub release tarball with a verified sha256; the
/// opencode.ai/install script is no longer downloaded or executed.
const OPENCODE_VERSION: &str = "v2.4.3";
/// x86_64 Linux release asset of the pinned opencode tag.
const OPENCODE_ASSET: &str = "opencode-linux-x64.tar.gz";
/// sha256 of opencode-linux-x64.tar.gz at tag v2.4.3, matching the release's
/// own SHA256SUMS asset.
const OPENCODE_TARBALL_SHA256: &str =
    "1bf509e8055b00693bf14d1623fd74712a7c6c107565e2acf38044944e7535d7";
/// Legacy opencode.ai/install URL kept as the accepted default value of
/// OPENCODE_INSTALL_URL; any other value is rejected (the pin fails closed).
const OPENCODE_LEGACY_INSTALL_URL: &str = "https://opencode.ai/install";
/// Official Linux x64 build for Antigravity CLI 1.5.26.
const ANTIGRAVITY_ASSET_URL: &str =
    "https://storage.googleapis.com/antigravity-public/antigravity-cli/1.5.26-5842117080252416/linux-x64/cli_linux_x64.tar.gz";
/// SHA-256 of the archive verified against Google's published SHA-512.
const ANTIGRAVITY_ASSET_SHA256: &str =
    "d89c1b6bdb55695f108265deb7c524cf1a2d93a3d325d23376b0c53c385f90b0";

/// Pinned Mistral Vibe tool spec (PyPI mistral-vibe 3.1.5, released 2026-11-24).
const VIBE_TOOL_SPEC: &str = "mistral-vibe==3.1.5";
/// Pinned Cline npm spec (cline 3.0.76 on registry.npmjs.org, published
/// 2026-11-26; newest version published on/before 2026-11-30).
pub(crate) const CLINE_PACKAGE_SPEC: &str = "cline@3.0.76";
/// Official xAI Grok CLI installer URL. It is the only accepted value of
/// GROK_INSTALL_URL; any other value is rejected (the pin fails closed).
const GROK_INSTALL_URL: &str = "https://x.ai/cli/install.sh";
/// sha256 of the https://x.ai/cli/install.sh script bytes this repo pins
/// (script published on/before 2026-11-30). The downloaded script must match
/// this digest exactly before it is executed.
const GROK_INSTALL_SCRIPT_SHA256: &str =
    "1ae5b99d9e0dd6e32d8ace4fc44508346974c281ad1a53e946b36bccee268619";
/// Pinned Grok CLI stable version passed as the installer script's version
/// argument (`bash <file> 1.0.104`). Not env-overridable (the pin fails closed).
const GROK_PINNED_VERSION: &str = "1.0.104";

#[derive(Debug)]
pub(crate) struct Settings {
    vendor: Vendor,
    home: PathBuf,
    command: String,
    prefix: PathBuf,
    config: PathBuf,
    url: String,
    model: String,
    variant: String,
    grok_model: [String; 4],
    channel: String,
    version: String,
}

/// Read an optional operator setting without changing its representation.
/// Parameters: name - environment key; default - fallback value.
/// Returns: selected environment text.
fn setting(name: &str, default: &str) -> String {
    eprintln!("name={name:?}, default={default:?}");
    let value = std::env::var(name)
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default.into());
    eprintln!("{value:?}");
    value
}

impl Settings {
    /// Collect vendor configuration; operations validate the applicable rules.
    /// Parameters: vendor - selected native component; home - target account home.
    /// Returns: vendor paths and environment settings.
    pub(crate) fn load(vendor: Vendor, home: &Path) -> Self {
        eprintln!("vendor={vendor:?}, home={home:?}");
        let (command, prefix, config, url) = match vendor {
            Vendor::Cline => (
                "cline".into(),
                PathBuf::from(setting(
                    "CLINE_NPM_PREFIX",
                    &home
                        .join(".local/share/linux_codex_claude_code_setup/cline-npm")
                        .to_string_lossy(),
                )),
                home.to_path_buf(),
                String::new(),
            ),
            Vendor::Grok => (
                setting("GROK_COMMAND", "grok"),
                PathBuf::from(setting("GROK_HOME", &home.join(".grok").to_string_lossy()))
                    .join("bin"),
                PathBuf::from(setting("GROK_HOME", &home.join(".grok").to_string_lossy()))
                    .join("config.toml"),
                setting("GROK_INSTALL_URL", GROK_INSTALL_URL),
            ),
            Vendor::Antigravity => (
                "agy".into(),
                home.join(".local/share/linux_codex_claude_code_setup/antigravity"),
                home.join(".gemini/antigravity-cli"),
                String::new(),
            ),
            Vendor::Vibe => (
                "vibe".into(),
                home.join(".local/share/uv/tools/mistral-vibe"),
                home.join(".vibe"),
                String::new(),
            ),
            Vendor::Opencode => (
                setting("OPENCODE_COMMAND", "opencode"),
                PathBuf::from(setting(
                    "OPENCODE_INSTALL_DIR",
                    &home.join(".opencode/bin").to_string_lossy(),
                )),
                PathBuf::from(setting(
                    "OPENCODE_CONFIG_HOME",
                    &home.join(".config/opencode").to_string_lossy(),
                ))
                .join("opencode.json"),
                setting("OPENCODE_INSTALL_URL", OPENCODE_LEGACY_INSTALL_URL),
            ),
        };
        let result = Self {
            vendor,
            home: home.into(),
            command,
            prefix,
            config,
            url,
            model: setting("OPENCODE_MODEL", "opencode-go/glm-5.2"),
            variant: setting("OPENCODE_VARIANT", "high"),
            grok_model: [
                setting("GROK_MODEL_NAME", ""),
                setting("GROK_MODEL_ID", ""),
                setting("GROK_MODEL_BASE_URL", ""),
                setting("GROK_API_KEY_ENV", "XAI_API_KEY"),
            ],
            channel: setting("GROK_CHANNEL", "stable"),
            version: setting("GROK_VERSION", ""),
        };
        eprintln!("{result:?}");
        result
    }
}

/// Construct the target user's public launcher path.
/// Parameters: settings - converted vendor configuration.
/// Returns: launcher path.
fn launcher(settings: &Settings) -> PathBuf {
    eprintln!("settings={settings:?}");
    let result = settings.home.join(".local/bin").join(&settings.command);
    eprintln!("{result:?}");
    result
}

/// Require safe command/path ownership before external or filesystem effects.
/// Parameters: settings - converted vendor settings.
/// Returns: None for accepted settings, or a contextual validation failure.
fn require_settings(settings: &Settings) -> Result<(), String> {
    eprintln!("settings={settings:?}");
    if settings.command.is_empty()
        || settings.command.contains('/')
        || settings.command == "."
        || settings.command == ".."
    {
        return Err("vendor command must be a basename".into());
    }
    crate::npm_prefix::require_prefix(&settings.prefix, &settings.home)?;
    // The opencode download is pinned to a verified GitHub release; an
    // OPENCODE_INSTALL_URL override would bypass that pin, so reject it.
    if matches!(settings.vendor, Vendor::Opencode) && settings.url != OPENCODE_LEGACY_INSTALL_URL {
        return Err(format!(
            "OPENCODE_INSTALL_URL={:?} is not supported: opencode is installed from the pinned GitHub release {OPENCODE_VERSION} with sha256 verification",
            settings.url
        ));
    }
    // The Grok download is pinned to the sha256-verified xAI installer script
    // run with the pinned stable version; URL, version and channel overrides
    // would bypass those pins, so reject them (the pins fail closed).
    if matches!(settings.vendor, Vendor::Grok) {
        if settings.url != GROK_INSTALL_URL {
            return Err(format!(
                "GROK_INSTALL_URL={:?} is not supported: grok is installed from the pinned, sha256-verified xAI installer script {GROK_INSTALL_URL}",
                settings.url
            ));
        }
        if !settings.version.is_empty() {
            return Err(format!(
                "GROK_VERSION={:?} is not supported: grok is installed at the pinned stable version {GROK_PINNED_VERSION}",
                settings.version
            ));
        }
        if !settings.channel.is_empty() && settings.channel != "stable" {
            return Err(format!(
                "GROK_CHANNEL={:?} is not supported: grok installs the pinned stable release {GROK_PINNED_VERSION}",
                settings.channel
            ));
        }
    }
    eprintln!("None");
    Ok(())
}

/// Validate the vendor's optional model settings before network or filesystem effects.
/// Parameters: settings - converted vendor model configuration.
/// Returns: None for complete valid settings, otherwise a model acceptance error.
fn require_model(settings: &Settings) -> Result<(), String> {
    eprintln!("settings={settings:?}");
    match settings.vendor {
        Vendor::Opencode => require_opencode_config(&settings.model, &settings.variant)?,
        Vendor::Grok => {
            let [name, id, url, key] = &settings.grok_model;
            let present = [name, id, url].iter().filter(|s| !s.is_empty()).count();
            if present != 0 && present != 3 {
                return Err(
                    "GROK_MODEL_NAME, GROK_MODEL_ID, and GROK_MODEL_BASE_URL must be set together"
                        .into(),
                );
            }
            if present == 3 {
                require_grok_config(name, key)?;
            }
        }
        Vendor::Cline | Vendor::Vibe | Vendor::Antigravity => (),
    }
    eprintln!("None");
    Ok(())
}

/// Reject collisions instead of replacing unrelated user commands.
/// Parameters: destination - launcher to create; raw - owned executable target.
/// Returns: None for absent or already managed symlinks.
pub(crate) fn require_launcher(destination: &Path, raw: &Path) -> Result<(), String> {
    eprintln!("destination={destination:?}, raw={raw:?}");
    if fs::symlink_metadata(destination).is_ok()
        && fs::read_link(destination).ok().as_deref() != Some(raw)
    {
        return Err(format!(
            "refusing to replace unmanaged launcher {}",
            destination.display()
        ));
    }
    eprintln!("None");
    Ok(())
}

/// Detect only an executable at the target user's selected installation paths.
/// Parameters: settings - selected component settings.
/// Returns: whether a target-user installation is available.
pub(crate) fn detect(settings: &Settings) -> bool {
    eprintln!("settings={settings:?}");
    let result = matches!(settings.vendor, Vendor::Antigravity)
        && require_executable(&settings.prefix.join(&settings.command)).is_ok()
        || !matches!(settings.vendor, Vendor::Antigravity)
            && (require_executable(&launcher(settings)).is_ok()
                || require_executable(&settings.prefix.join("bin").join(&settings.command))
                    .is_ok()
                || require_executable(&settings.prefix.join(&settings.command)).is_ok());
    eprintln!("{result}");
    result
}

/// Install Cline using a validated staging prefix and an atomic tree exchange.
/// Parameters: settings - validated target Cline settings.
/// Returns: None after a successful install, or a failure preserving the live tree.
fn install_cline(settings: &Settings) -> Result<(), String> {
    eprintln!("settings={settings:?}");
    require_tools(&["node", "npm", "timeout"])?;
    let version = capture(Command::new("node").arg("--version"))?;
    require_node(&version)?;
    let raw = settings.prefix.join("bin/cline");
    require_launcher(&launcher(settings), &raw)?;
    crate::npm_prefix::install(&settings.prefix, CLINE_PACKAGE_SPEC, &settings.home, Some("cline"))?;
    link(&launcher(settings), &raw)?;
    eprintln!("None");
    Ok(())
}

/// Require the installer family's selected Node major version and npm runtime.
/// Parameters: version - raw Node version response.
/// Returns: None for Node 22, otherwise exact separately executable remediation.
fn require_node(version: &str) -> Result<(), String> {
    eprintln!("version={version:?}");
    if !version.trim().starts_with("v22.") {
        return Err("Node.js 22 is required. Install Node 22 through the base-system installer or a user-local Node manager; sudo-required package step: sudo apt-get install -y nodejs npm".into());
    }
    eprintln!("None");
    Ok(())
}

/// Publish a previously validated launcher without replacing unrelated files.
/// Parameters: destination - public command; raw - installed vendor executable.
/// Returns: None when the managed symlink exists.
pub(crate) fn link(destination: &Path, raw: &Path) -> Result<(), String> {
    eprintln!("destination={destination:?}, raw={raw:?}");
    require_launcher(destination, raw)?;
    fs::create_dir_all(destination.parent().ok_or("launcher has no parent")?)
        .map_err(|e| e.to_string())?;
    if fs::read_link(destination).is_err() {
        symlink(raw, destination).map_err(|e| e.to_string())?;
    }
    eprintln!("None");
    Ok(())
}

/// Install the pinned opencode GitHub release with sha256 verification (fail closed).
/// Downloads the release tarball plus its SHA256SUMS asset, requires both to
/// match the pinned digest, extracts the binary and installs it into the
/// managed opencode bin directory (exposed as ~/.local/bin/opencode).
/// Parameters: settings - validated opencode settings.
/// Returns: None after the verified binary is installed, or a verification error.
fn install_opencode_pinned(settings: &Settings) -> Result<(), String> {
    eprintln!("settings={settings:?}");
    require_tools(&["curl", "sha256sum", "tar", "timeout"])?;
    let work = scratch(
        &settings.home.join(".cache/linux_codex_claude_code_setup"),
        "vendor",
    )?;
    let result: Result<(), String> = (|| {
        let base = format!(
            "https://github.com/anomalyco/opencode/releases/download/{OPENCODE_VERSION}"
        );
        let tarball = work.join(OPENCODE_ASSET);
        let sums = work.join("SHA256SUMS");
        crate::integrity::download(&format!("{base}/{OPENCODE_ASSET}"), &tarball, &settings.home)?;
        crate::integrity::download(&format!("{base}/SHA256SUMS"), &sums, &settings.home)?;
        // The release's own checksum file must contain the pinned digest for the asset.
        let published = fs::read_to_string(&sums).map_err(|e| e.to_string())?;
        let line = published
            .lines()
            .find(|line| line.split_whitespace().nth(1) == Some(OPENCODE_ASSET))
            .ok_or("SHA256SUMS has no entry for the pinned opencode asset")?;
        let published = line
            .split_whitespace()
            .next()
            .ok_or("empty opencode checksum line")?
            .to_ascii_lowercase();
        crate::integrity::verify_sha256_hex(&published, OPENCODE_TARBALL_SHA256)?;
        crate::integrity::require_sha256(&tarball, OPENCODE_TARBALL_SHA256)?;
        let extracted = work.join("extracted");
        fs::create_dir(&extracted).map_err(|e| e.to_string())?;
        capture(
            Command::new("timeout")
                .args(["300", "tar", "-xzf"])
                .arg(&tarball)
                .arg("-C")
                .arg(&extracted)
                .env("HOME", &settings.home),
        )?;
        let binary = extracted.join("opencode");
        require_executable(&binary)?;
        fs::create_dir_all(&settings.prefix).map_err(|e| e.to_string())?;
        let raw = settings.prefix.join(&settings.command);
        fs::copy(&binary, &raw).map_err(|e| e.to_string())?;
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&raw, fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
        Ok(())
    })();
    fs::remove_dir_all(&work).map_err(|e| e.to_string())?;
    eprintln!("{result:?}");
    result
}

/// Run the official Grok installer script from an exclusively owned downloaded
/// file. The script is downloaded to a file (never piped into a shell), verified
/// against the pinned sha256 (fail closed), then run with the pinned stable
/// version argument. Opencode uses the pinned GitHub release path instead.
/// Parameters: settings - validated Grok settings.
/// Returns: None after a successful bounded vendor installation.
fn install_official(settings: &Settings) -> Result<(), String> {
    eprintln!("settings={settings:?}");
    if matches!(settings.vendor, Vendor::Opencode) {
        return install_opencode_pinned(settings);
    }
    require_tools(&["curl", "bash", "sha256sum", "timeout"])?;
    let work = scratch(
        &settings.home.join(".cache/linux_codex_claude_code_setup"),
        "vendor",
    )?;
    let result: Result<(), String> = (|| {
        let script = work.join("install.sh");
        // Never pipe a remote script into a shell: download to a local file.
        crate::integrity::download(&settings.url, &script, &settings.home)?;
        if matches!(settings.vendor, Vendor::Grok) {
            // Fail closed: the downloaded installer must match the pinned
            // sha256 before it runs.
            crate::integrity::require_sha256(&script, GROK_INSTALL_SCRIPT_SHA256)?;
        }
        let original_path = env::var_os("PATH").unwrap_or_default();
        let local_bin = settings.home.join(".local/bin");
        let mut command = Command::new("timeout");
        command.args(["900", "bash"]).arg(&script).env("HOME", &settings.home);
        if matches!(settings.vendor, Vendor::Grok) {
            // Explicit stable version argument supported by the script.
            command.arg(GROK_PINNED_VERSION);
        }
        match settings.vendor {
            Vendor::Grok => {
                // xAI leaves public launchers alone when its native directory is on PATH.
                let path = env::join_paths(
                    [&settings.prefix, &local_bin]
                        .into_iter()
                        .cloned()
                        .chain(env::split_paths(&original_path)),
                )
                .map_err(|e| e.to_string())?;
                // This installer owns public PATH setup. Do not have xAI move
                // its native directory to the front of Bash PATH again.
                command
                    .env("GROK_BIN_DIR", &settings.prefix)
                    .env("PATH", path)
                    .env("SHELL", "");
            }
            _ => {
                let path = env::join_paths(
                    std::iter::once(local_bin).chain(env::split_paths(&original_path)),
                )
                .map_err(|e| e.to_string())?;
                command.env("OPENCODE_INSTALL_DIR", &settings.prefix).env("PATH", path);
            }
        }
        capture(&mut command)?;
        Ok(())
    })();
    fs::remove_dir_all(&work).map_err(|e| e.to_string())?;
    eprintln!("{result:?}");
    result
}

/// Install the pinned uv release from GitHub with sha256 verification (fail closed).
/// Parameters: settings - target user's paths; work - owned scratch directory; destination - expected local uv binary.
/// Returns: None after the verified binary is installed at the destination.
fn install_pinned_uv(settings: &Settings, work: &Path, destination: &Path) -> Result<(), String> {
    eprintln!("settings={settings:?}, work={work:?}, destination={destination:?}");
    require_tools(&["curl", "sha256sum", "tar", "timeout"])?;
    let base = format!(
        "https://github.com/astral-sh/uv/releases/download/{UV_VERSION}"
    );
    let asset = "uv-x86_64-unknown-linux-gnu.tar.gz";
    let tarball = work.join(asset);
    let checksum = work.join(format!("{asset}.sha256"));
    crate::integrity::download(&format!("{base}/{asset}"), &tarball, &settings.home)?;
    crate::integrity::download(&format!("{base}/{asset}.sha256"), &checksum, &settings.home)?;
    // The release's own checksum asset must agree with the pinned digest.
    let published = fs::read_to_string(&checksum).map_err(|e| e.to_string())?;
    let published = published
        .split_whitespace()
        .next()
        .ok_or("empty uv checksum asset")?
        .to_ascii_lowercase();
    crate::integrity::verify_sha256_hex(&published, UV_TARBALL_SHA256)?;
    crate::integrity::require_sha256(&tarball, UV_TARBALL_SHA256)?;
    let extracted = work.join("extracted");
    fs::create_dir(&extracted).map_err(|e| e.to_string())?;
    capture(
        Command::new("timeout")
            .args(["120", "tar", "-xzf"])
            .arg(&tarball)
            .arg("-C")
            .arg(&extracted)
            .env("HOME", &settings.home),
    )?;
    let binary = extracted.join("uv-x86_64-unknown-linux-gnu").join("uv");
    require_executable(&binary)?;
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::copy(&binary, destination).map_err(|e| e.to_string())?;
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(destination, fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    eprintln!("None");
    Ok(())
}

/// Find uv or install the pinned user-local release for a clean home.
/// Parameters: settings - target user's paths.
/// Returns: uv executable path or an installation error.
fn ensure_uv(settings: &Settings) -> Result<PathBuf, String> {
    eprintln!("settings={settings:?}");
    let local = settings.home.join(".local/bin/uv");
    if require_executable(&local).is_ok() {
        eprintln!("{local:?}");
        return Ok(local);
    }
    if let Some(path) = crate::process::binary("uv") {
        eprintln!("{path:?}");
        return Ok(path);
    }
    let directory = scratch(&settings.home.join(".local/share"), "uv-installer")?;
    let result = install_pinned_uv(settings, &directory, &local);
    let _ = fs::remove_dir_all(&directory);
    result?;
    require_executable(&local)?;
    eprintln!("{local:?}");
    Ok(local)
}

/// Install Vibe through uv without changing native credentials or configuration.
/// Parameters: settings - target user's paths.
/// Returns: None when an executable is available, or installation failure.
fn install_vibe(settings: &Settings) -> Result<(), String> {
    eprintln!("settings={settings:?}");
    if !detect(settings) {
        let uv = ensure_uv(settings)?;
        capture(
            Command::new(uv)
                .args(["tool", "install", VIBE_TOOL_SPEC])
                .env("HOME", &settings.home),
        )?;
        require_executable(&launcher(settings))?;
    }
    eprintln!("None");
    Ok(())
}

/// Recognize the tracker-owned Grok shell launcher without executing it.
/// Parameters: path - public launcher path to inspect.
/// Returns: whether the launcher belongs to Agent Command Center.
fn is_acc_grok_launcher(path: &Path) -> bool {
    eprintln!("path={path:?}");
    let result = fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
        && fs::File::open(path).is_ok_and(|file| {
            let mut prefix = Vec::new();
            file.take(4096).read_to_end(&mut prefix).is_ok()
                && prefix.starts_with(b"#!")
                && {
                    let script = String::from_utf8_lossy(&prefix);
                    script.contains("codex-agent-tracker") && script.contains("raw-launch --kind grok")
                }
        });
    eprintln!("{result}");
    result
}

/// Install the pinned stable Grok CLI before exposing it through the user's public command.
/// Parameters: settings - validated Grok installer settings.
/// Returns: None when the native CLI and public launcher are ready.
fn install_grok(settings: &Settings) -> Result<(), String> {
    eprintln!("settings={settings:?}");
    let executable = settings.prefix.join("grok");
    let destination = launcher(settings);
    let tracking = is_acc_grok_launcher(&destination);
    if !tracking {
        require_launcher(&destination, &executable)?;
    }
    install_official(settings)?;
    require_executable(&executable)?;
    // No auto-update call: the sha256-verified installer already installed the
    // pinned stable release, and GROK_VERSION/GROK_CHANNEL overrides are
    // rejected in require_settings (fail closed).
    let [name, id, url, key] = &settings.grok_model;
    if !name.is_empty() {
        merge_grok(&settings.config, name, id, url, key)?;
    }
    if !tracking {
        link(&destination, &executable)?;
    }
    eprintln!("None");
    Ok(())
}

/// Stage and publish the verified Antigravity executable.
/// Parameters: settings - validated target paths.
/// Returns: None after installation or an error before publishing invalid bytes.
fn install_antigravity(settings: &Settings) -> Result<(), String> {
    eprintln!("settings={settings:?}");
    require_antigravity_platform()?;
    require_tools(&["curl", "sha256sum", "tar", "timeout"])?;
    let raw = settings.prefix.join(&settings.command);
    let destination = launcher(settings);
    fs::create_dir_all(&settings.prefix).map_err(|error| error.to_string())?;
    let work = scratch(&settings.prefix, "download")?;
    let result: Result<(), String> = (|| {
        let archive = work.join("antigravity.tar.gz");
        crate::integrity::download(ANTIGRAVITY_ASSET_URL, &archive, &settings.home)?;
        crate::integrity::require_sha256(&archive, ANTIGRAVITY_ASSET_SHA256)?;
        capture(
            Command::new("timeout")
                .args(["300", "tar", "-xzf"])
                .arg(&archive)
                .arg("-C")
                .arg(&work)
                .arg("antigravity"),
        )?;
        let binary = work.join("antigravity");
        require_executable(&binary)?;
        let wrapper = work.join("agy");
        fs::write(
            &wrapper,
            r#"#!/bin/sh
set -eu
export AGY_CLI_DISABLE_AUTO_UPDATE=true
binary_dir=$(dirname -- "$(readlink -f -- "$0")")
exec "$binary_dir/antigravity" "$@"
"#,
        )
        .map_err(|error| error.to_string())?;
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755))
            .map_err(|error| error.to_string())?;
        fs::rename(binary, settings.prefix.join("antigravity")).map_err(|error| error.to_string())?;
        fs::rename(wrapper, &raw).map_err(|error| error.to_string())?;
        if fs::symlink_metadata(&destination).is_err() {
            link(&destination, &raw)?;
        }
        Ok(())
    })();
    let cleanup = fs::remove_dir_all(&work).map_err(|error| error.to_string());
    let result = result.and(cleanup);
    eprintln!("{result:?}");
    result
}

/// Require a platform with an audited Antigravity binary.
/// Parameters: none.
/// Returns: None on supported Linux targets or a platform error.
fn require_antigravity_platform() -> Result<(), String> {
    eprintln!("parameters=none");
    if !cfg!(all(
        target_os = "linux",
        target_arch = "x86_64",
        target_env = "gnu"
    )) {
        return Err("The pinned Antigravity CLI requires x86-64 glibc Linux".into());
    }
    eprintln!("None");
    Ok(())
}

/// Install the selected optional CLI and merge only its managed configuration.
/// Parameters: settings - converted vendor and target configuration.
/// Returns: None after installation, validation and persistent PATH configuration.
pub(crate) fn install(settings: &Settings) -> Result<(), String> {
    eprintln!("settings={settings:?}");
    require_settings(settings)?;
    require_model(settings)?;
    match settings.vendor {
        Vendor::Cline => install_cline(settings)?,
        Vendor::Vibe => install_vibe(settings)?,
        Vendor::Antigravity => install_antigravity(settings)?,
        Vendor::Grok => install_grok(settings)?,
        Vendor::Opencode => {
            let raw = settings.prefix.join(&settings.command);
            require_launcher(&launcher(settings), &raw)?;
            install_official(settings)?;
            require_executable(&raw)?;
            link(&launcher(settings), &raw)?;
            merge_opencode(&settings.config, &settings.model, &settings.variant)?;
        }
    }
    crate::standalone::configure_path(&settings.home)?;
    eprintln!("None");
    Ok(())
}

/// Remove managed executables while retaining authentication and user config.
/// Parameters: settings - target component paths.
/// Returns: None after removal or when already absent.
pub(crate) fn uninstall(settings: &Settings) -> Result<(), String> {
    eprintln!("settings={settings:?}");
    require_settings(settings)?;
    if matches!(settings.vendor, Vendor::Vibe) {
        if detect(settings) {
            let uv = ensure_uv(settings)?;
            capture(
                Command::new(uv)
                    .args(["tool", "uninstall", "mistral-vibe"])
                    .env("HOME", &settings.home),
            )?;
        }
        eprintln!("None");
        return Ok(());
    }
    let destination = launcher(settings);
    let raw = match settings.vendor {
        Vendor::Cline => settings.prefix.join("bin/cline"),
        Vendor::Grok => settings.prefix.join("grok"),
        _ => settings.prefix.join(&settings.command),
    };
    if fs::read_link(&destination).ok().as_deref() == Some(&raw) {
        fs::remove_file(&destination).map_err(|e| e.to_string())?;
    } else if matches!(settings.vendor, Vendor::Grok) && destination.exists() {
        fs::remove_file(&destination).map_err(|e| e.to_string())?;
    }
    if matches!(settings.vendor, Vendor::Opencode) {
        if raw.exists() {
            fs::remove_file(&raw).map_err(|e| e.to_string())?;
        }
    } else if settings.prefix.exists() {
        fs::remove_dir_all(&settings.prefix).map_err(|e| e.to_string())?;
    }
    eprintln!("None");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    /// Pinned vendor constants match the audited releases from on/before 2026-11-30.
    /// Parameters: none.
    /// Returns: None.
    fn pinned_vendor_constants_are_present() {
        println!("parameters=none");
        assert_eq!(UV_VERSION, "0.13.10");
        assert_eq!(
            UV_TARBALL_SHA256,
            "bf65ac1a0af10f92c522d91ac096c7c0a39657647b155577e7836c2cbbb4526c"
        );
        assert_eq!(OPENCODE_VERSION, "v2.4.3");
        assert_eq!(OPENCODE_ASSET, "opencode-linux-x64.tar.gz");
        assert_eq!(
            OPENCODE_TARBALL_SHA256,
            "1bf509e8055b00693bf14d1623fd74712a7c6c107565e2acf38044944e7535d7"
        );
        assert_eq!(VIBE_TOOL_SPEC, "mistral-vibe==3.1.5");
        assert_eq!(CLINE_PACKAGE_SPEC, "cline@3.0.76");
        assert_eq!(GROK_INSTALL_URL, "https://x.ai/cli/install.sh");
        assert_eq!(
            GROK_INSTALL_SCRIPT_SHA256,
            "1ae5b99d9e0dd6e32d8ace4fc44508346974c281ad1a53e946b36bccee268619"
        );
        assert_eq!(GROK_PINNED_VERSION, "1.0.104");
        println!("None");
    }
}
