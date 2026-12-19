//! Native barebones installation with no ACC, prompt checkout or shared framework.

use crate::files::{publish, publish_link, write_generated};
use crate::instances::require_home;
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use crate::process::{capture, run_build, require_executable, require_tools};

pub const USAGE: &str = include_str!("../installer/barebones_help.txt");
pub const COMPONENTS: &str = include_str!("../installer/barebones_components.tsv");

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

/// Pinned official Codex npm version: @openai/codex 0.172.0, released
/// 2026-11-24 (the newest release at least one week old as of 2026-12-07).
/// The opt-in npm source installs exactly this version; the pin is
/// fail-closed and intentionally not env-overridable.
const CODEX_NPM_VERSION: &str = "0.172.0";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Component {
    Codex,
    Claude,
    Instances,
    HookTrust,
}

#[derive(Debug)]
pub enum Action {
    Help,
    List,
    Install(Vec<Component>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CodexSource {
    Fork,
    Npm,
}

#[derive(Debug)]
pub struct InstallArgs {
    pub home: PathBuf,
    pub action: Action,
    pub codex_count: Option<u16>,
    pub claude_count: Option<u16>,
    pub skip_hook_trust: Option<bool>,
    pub codex_source: CodexSource,
    pub codex_prefix: PathBuf,
}

/// Reexecute a sudo invocation as its desktop user before creating user files.
/// Parameters: none; sudo identity and original operands come from the process.
/// Returns: None for direct user execution; successful reexecution replaces this process.
pub fn run_as_target() -> Result<(), String> {
    eprintln!("parameters=none");
    if let Ok(user) = std::env::var("SUDO_USER") {
        if !user.is_empty()
            && user != "root"
            && capture(Command::new("id").arg("-u"))?.trim() == "0"
        {
            let entry = capture(Command::new("getent").args(["passwd", &user]))?;
            let home = PathBuf::from(entry.split(':').nth(5).ok_or("target user has no home")?);
            require_home(&home)?;
            let error = Command::new("sudo")
                .args([
                    "-H",
                    "-u",
                    &user,
                    "env",
                    "-u",
                    "SUDO_USER",
                    "-u",
                    "SUDO_UID",
                    "-u",
                    "SUDO_GID",
                    "-u",
                    "CARGO_HOME",
                    "-u",
                    "RUSTUP_HOME",
                ])
                .arg(format!(
                    "PATH={}/.cargo/bin:{}/.local/bin:/usr/local/bin:/usr/bin:/bin",
                    home.display(),
                    home.display()
                ))
                .arg(std::env::current_exe().map_err(|e| e.to_string())?)
                .args(std::env::args_os().skip(1))
                .exec();
            return Err(format!("cannot enter target user {user}: {error}"));
        }
    }
    eprintln!("None");
    Ok(())
}

/// Parse every barebones selector, flag and numeric operand before installation.
/// Parameters: args - raw command tokens; home - default target home.
/// Returns: converted paths, source, selection and counts, or a usage error.
pub fn parse(args: &[String], home: PathBuf) -> Result<InstallArgs, String> {
    eprintln!("args={args:?}, home={home:?}");
    let mut result = InstallArgs {
        home,
        // Hook trust is opt-in: the default barebones set does not include it.
        action: Action::Install(vec![Component::Codex, Component::Claude]),
        codex_count: None,
        claude_count: None,
        skip_hook_trust: None,
        codex_source: CodexSource::Fork,
        codex_prefix: PathBuf::new(),
    };
    let mut source = std::env::var("CODEX_INSTALL_SOURCE").unwrap_or_else(|_| "fork".into());
    let mut tokens = args.iter();
    while let Some(token) = tokens.next() {
        let (flag, inline) = token
            .split_once('=')
            .map_or((token.as_str(), None), |(a, b)| (a, Some(b)));
        match flag {
            "--barebones" | "--default" if inline.is_none() => (),
            "--skip-hook-trust-confirmation" if inline.is_none() => result.skip_hook_trust = Some(true),
            "--require-hook-trust-confirmation" if inline.is_none() => result.skip_hook_trust = Some(false),
            "--help" | "-h" if inline.is_none() => result.action = Action::Help,
            "--list-components" if inline.is_none() => result.action = Action::List,
            "--select" | "--reconfigure" | "--home" | "--codex-instances"
            | "--claude-instances" | "--codex-source" => {
                let value = inline
                    .or_else(|| tokens.next().map(String::as_str))
                    .ok_or(USAGE)?;
                match flag {
                    "--home" => result.home = PathBuf::from(value),
                    "--codex-source" => source = value.into(),
                    "--codex-instances" => {
                        result.codex_count = Some(
                            value
                                .parse::<u16>()
                                .map_err(|_| "Codex count must be an unsigned integer")?,
                        )
                    }
                    "--claude-instances" => {
                        result.claude_count = Some(
                            value
                                .parse::<u16>()
                                .map_err(|_| "Claude count must be an unsigned integer")?,
                        )
                    }
                    _ => {
                        let components = value
                            .split(',')
                            .map(|id| match id {
                                "codex_cli" => Ok(Component::Codex),
                                "claude_code" => Ok(Component::Claude),
                                "agent_instances" => Ok(Component::Instances),
                                "codex_hook_trust" => Ok(Component::HookTrust),
                                _ => Err(format!("unknown barebones component: {id}")),
                            })
                            .collect::<Result<Vec<_>, _>>()?;
                        if matches!(result.action, Action::Install(_)) {
                            result.action = Action::Install(components);
                        }
                    }
                }
            }
            _ => return Err(format!("unknown option: {token}\n{USAGE}")),
        }
    }
    result.codex_source = match source.as_str() {
        "fork" => CodexSource::Fork,
        "npm" => CodexSource::Npm,
        _ => return Err("Codex source must be fork or npm".into()),
    };
    result.codex_prefix = std::env::var_os("CODEX_NPM_PREFIX")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| result.home.join(".local/share/linux_codex_claude_code_setup/npm"));
    eprintln!("{result:?}");
    Ok(result)
}

/// Validate a checked-out clean local branch and resolve its committed revision.
/// Parameters: source - fork checkout; branch - selected local branch.
/// Returns: the commit hash, without switching or modifying the source checkout.
fn require_fork(source: &Path, branch: &str) -> Result<String, String> {
    eprintln!("source={source:?}, branch={branch:?}");
    capture(Command::new("git").args(["check-ref-format", "--branch", branch]))?;
    let checked_out = capture(Command::new("git").arg("-C").arg(source).args([
        "symbolic-ref",
        "--quiet",
        "--short",
        "HEAD",
    ]))?;
    let dirty = capture(Command::new("git").arg("-C").arg(source).args([
        "status",
        "--porcelain",
        "--untracked-files=normal",
        "--",
        "codex-rs",
    ]))?;
    if checked_out.trim() != branch
        || !dirty.is_empty()
        || !source.join("codex-rs/Cargo.toml").is_file()
    {
        return Err(format!(
            "Codex fork must have a clean codex-rs tree checked out on {branch}: {}",
            source.display()
        ));
    }
    let result =
        capture(
            Command::new("git")
                .arg("-C")
                .arg(source)
                .args(["rev-parse", "--verify", "HEAD"]),
        )?
        .trim()
        .to_string();
    eprintln!("{result:?}");
    Ok(result)
}

/// Accept only a matching plain symlink or recognized ACC Codex wrapper.
/// Parameters: launcher - target command; raw - installed CLI path.
/// Returns: None for a replaceable launcher, or an unmanaged collision error.
fn require_codex_launcher(launcher: &Path, raw: &Path) -> Result<(), String> {
    eprintln!("launcher={launcher:?}, raw={raw:?}");
    match fs::symlink_metadata(launcher) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.to_string()),
        Ok(m)
            if m.file_type().is_symlink()
                && fs::read_link(launcher).ok().as_deref() == Some(raw) => {}
        Ok(m)
            if m.is_file()
                && !m.file_type().is_symlink()
                && fs::read_to_string(launcher)
                    .is_ok_and(|s| s.contains("codex-agent-tracker")) => {}
        _ => {
            return Err(format!(
                "refusing to replace unmanaged Codex command: {}",
                launcher.display()
            ))
        }
    }
    eprintln!("None");
    Ok(())
}

/// Expose the accepted common runtime while preserving an installed ACC wrapper.
/// Parameters: home - target home; raw - installed common runtime.
/// Returns: None after publishing the plain launcher or retaining the ACC wrapper.
fn expose_codex(home: &Path, raw: &Path) -> Result<(), String> {
    eprintln!("home={home:?}, raw={raw:?}");
    let launcher = home.join(".local/bin/codex");
    require_codex_launcher(&launcher, raw)?;
    if !launcher.is_symlink() && launcher.is_file() {
        eprintln!("Preserving the existing ACC tracking wrapper at {}", launcher.display());
    } else {
        publish_link(&launcher, raw)?;
    }
    eprintln!("None");
    Ok(())
}

/// Prepare the npm launcher in its own package tree and smoke-test the vendor runtime.
/// Parameters: stage - newly installed npm tree; home - target home for the smoke check.
/// Returns: None for a working wrapped runtime, or a preparation/execution error.
fn prepare_npm_codex(stage: &Path, home: &Path) -> Result<(), String> {
    eprintln!("stage={stage:?}, home={home:?}");
    let engine = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("codex-hook-launcher");
    crate::preferences::prepare_runtime(&stage.join("bin/codex"), &engine)?;
    capture(Command::new("timeout").arg("60").arg(stage.join("bin/codex-native"))
        .args(["--dangerously-bypass-hook-trust", "--version"]).env("HOME", home))?;
    eprintln!("None");
    Ok(())
}

/// Install the official npm package without fetching or compiling the fork.
/// Parameters: home - accepted target home; prefix - dedicated installation directory.
/// Returns: installed raw Codex path, or a dependency/vendor/publication error.
fn install_npm_codex(home: &Path, prefix: &Path) -> Result<PathBuf, String> {
    eprintln!("home={home:?}, prefix={prefix:?}");
    crate::npm_prefix::require_prefix(prefix, home)?;
    let raw = prefix.join("bin/codex");
    require_codex_launcher(&home.join(".local/bin/codex"), &raw)?;
    require_tools(&["node", "npm", "timeout"])?;
    let spec = format!("@openai/codex@{CODEX_NPM_VERSION}");
    crate::npm_prefix::install_prepared(prefix, &spec, home, Some("codex"), prepare_npm_codex)?;
    expose_codex(home, &raw)?;
    eprintln!("{raw:?}");
    Ok(raw)
}

/// Default Codex fork clone URL; always under the owner's GitHub namespace.
const DEFAULT_CODEX_FORK_REPOSITORY: &str = "https://github.com/mikaeltorni/codex.git";
/// Clone-source URL prefixes accepted for the Codex fork (fail closed). Only
/// HTTPS URLs under the owner's GitHub account are trusted; anything else
/// (other hosts, ssh/git@ forms, local paths) is rejected before any git
/// command runs. Plain constant: env overrides can never weaken it.
const CODEX_FORK_REPO_URL_ALLOWLIST: &[&str] = &["https://github.com/mikaeltorni/"];

/// Check a Git URL against CODEX_FORK_REPO_URL_ALLOWLIST (fail closed).
/// Parameters: url - clone URL to check.
/// Returns: true when url starts with a non-empty allowlisted prefix, else false.
fn repo_url_allowed(url: &str) -> bool {
    eprintln!("url={url:?}");
    let result = CODEX_FORK_REPO_URL_ALLOWLIST
        .iter()
        .any(|prefix| !prefix.is_empty() && url.starts_with(*prefix));
    eprintln!("{result}");
    result
}

/// Resolve the fork checkout directory from CODEX_FORK_DIR or the default projects path.
/// Parameters: home - accepted target home.
/// Returns: the selected fork checkout directory.
fn fork_source_dir(home: &Path) -> PathBuf {
    eprintln!("home={home:?}");
    let result = std::env::var_os("CODEX_FORK_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join("projects/codex"));
    eprintln!("{result:?}");
    result
}

/// Resolve and validate the selected fork branch from env, the saved selection, or main.
/// Parameters: home - accepted target home.
/// Returns: the accepted branch name, or a git ref-format/read error.
fn resolve_fork_branch(home: &Path) -> Result<String, String> {
    eprintln!("home={home:?}");
    let selection = home.join(".config/linux_codex_claude_code_setup/codex-fork-ref");
    let branch = match std::env::var("CODEX_FORK_REF") {
        Ok(value) => value,
        Err(_) => match fs::read_to_string(selection) {
            Ok(value) => value.trim().to_string(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => "main".into(),
            Err(e) => return Err(e.to_string()),
        },
    };
    capture(Command::new("git").args(["check-ref-format", "--branch", &branch]))?;
    eprintln!("{branch:?}");
    Ok(branch)
}

/// Clone the allowlisted fork when missing and verify the cloned commit; never pull an existing checkout.
/// Parameters: source - fork checkout directory; branch - accepted branch name.
/// Returns: None after the checkout exists at a verified commit, or a clone/verification error.
fn ensure_fork_checkout(source: &Path, branch: &str) -> Result<(), String> {
    eprintln!("source={source:?}, branch={branch:?}");
    if !source.exists() {
        if let Some(parent) = source.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let repository = std::env::var("CODEX_FORK_REPOSITORY_URL")
            .unwrap_or_else(|_| DEFAULT_CODEX_FORK_REPOSITORY.into());
        if !repo_url_allowed(&repository) {
            return Err(format!(
                "CODEX_FORK_REPOSITORY_URL is not allowlisted: {repository} (allowed: https://github.com/mikaeltorni/)"
            ));
        }
        run_build(
            Command::new("git")
                .args(["clone", "--branch", branch, "--single-branch", &repository])
                .arg(source),
        )?;
        // Record and verify the cloned commit so the built code is pinned to a
        // logged SHA instead of whatever the remote happened to serve.
        let cloned = capture(
            Command::new("git")
                .arg("-C")
                .arg(source)
                .args(["rev-parse", "HEAD"]),
        )?
        .trim()
        .to_string();
        let verified = capture(
            Command::new("git")
                .arg("-C")
                .arg(source)
                .args(["rev-parse", "--verify", "HEAD"]),
        )?
        .trim()
        .to_string();
        if cloned.is_empty() || cloned != verified {
            return Err(format!(
                "Cloned commit verification failed for {}: {cloned} != {verified}",
                source.display()
            ));
        }
        eprintln!("Cloned Codex fork at commit: {cloned}");
    } else {
        // The fork is manually managed: an existing checkout is never pulled
        // (silently or via INSTALLER_UPDATE_REPOS); its branch and upstream
        // merges stay under manual control.
        eprintln!("Using existing Codex fork checkout without git pull: {}", source.display());
    }
    eprintln!("None");
    Ok(())
}

/// Build the selected fork revision and publish the raw and code-mode-host binaries.
/// Parameters: source - verified fork checkout; home - accepted target home; prefix - dedicated installation directory; revision - accepted commit hash; raw - installed raw Codex path.
/// Returns: None after publishing, or a build/publication error.
fn build_fork(source: &Path, home: &Path, prefix: &Path, revision: &str, raw: &Path) -> Result<(), String> {
    eprintln!("source={source:?}, home={home:?}, prefix={prefix:?}, revision={revision:?}, raw={raw:?}");
    let raw = raw.to_path_buf();
    let host_manifest = source.join("codex-rs/code-mode-host/Cargo.toml");
    let needs_host = host_manifest.is_file();
    let workspace = source.join("codex-rs");
    let mut build = Command::new("cargo");
    if needs_host {
        require_tools(&["python3"])?;
        build.envs(v8_environment(source, home)?);
    }
    build
        .current_dir(&workspace)
        .env("HOME", home)
        .env("STABLE_GIT_COMMIT", revision)
        .args([
            "build",
            "--release",
            "--locked",
            "-p",
            "codex-cli",
            "--bin",
            "codex",
        ]);
    if needs_host {
        build.args([
            "-p",
            "codex-code-mode-host",
            "--bin",
            "codex-code-mode-host",
        ]);
    }
    run_build(&mut build)?;
    let build_directory = std::env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| "target".into());
    let target = workspace.join(build_directory).join("release");
    require_executable(&target.join("codex"))?;
    if needs_host {
        require_executable(&target.join("codex-code-mode-host"))?;
    }
    publish(&raw, &target.join("codex"), 0o755)?;
    if needs_host {
        publish(
            &prefix.join("bin/codex-code-mode-host"),
            &target.join("codex-code-mode-host"),
            0o755,
        )?;
    }
    write_generated(&prefix.join("codex-fork-revision"), &format!("{revision}\n"), 0o600)?;
    eprintln!("None");
    Ok(())
}

/// Install one local fork revision without touching optional repositories or credentials.
/// Parameters: home - accepted target home; prefix - dedicated installation directory.
/// Returns: installed raw Codex path, or a fork artifact preparation/build/publish error.
fn install_codex(home: &Path, prefix: &Path) -> Result<PathBuf, String> {
    eprintln!("home={home:?}, prefix={prefix:?}");
    crate::npm_prefix::require_prefix(prefix, home)?;
    require_tools(&["git", "cargo", "cc", "cmake", "pkg-config"])?;
    let source = fork_source_dir(home);
    let branch = resolve_fork_branch(home)?;
    ensure_fork_checkout(&source, &branch)?;
    let revision = require_fork(&source, &branch)?;
    let raw = prefix.join("bin/codex");
    let launcher = home.join(".local/bin/codex");
    require_codex_launcher(&launcher, &raw)?;
    let marker = prefix.join("codex-fork-revision");
    let installed = fs::read_to_string(&marker).ok();
    let host_manifest = source.join("codex-rs/code-mode-host/Cargo.toml");
    let needs_host = host_manifest.is_file();
    if installed.as_deref().map(str::trim) != Some(&revision)
        || crate::preferences::require_runtime(&raw).is_err()
        || needs_host && require_executable(&prefix.join("bin/codex-code-mode-host")).is_err()
    {
        build_fork(&source, home, prefix, &revision, &raw)?;
    }
    expose_codex(home, &raw)?;
    eprintln!("{raw:?}");
    Ok(raw)
}

/// Parse the host tuple printed by the selected fork's Rust toolchain.
/// Parameters: output - complete rustc verbose version output.
/// Returns: the host tuple, or a malformed tool-output error.
fn parse_rust_host(output: &str) -> Result<&str, String> {
    eprintln!("output={output:?}");
    let result = output
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .ok_or("rustc -vV did not report its host target")?;
    eprintln!("{result:?}");
    Ok(result)
}

/// Ask the fork's existing V8 owner to resolve verified artifacts and explicit build overrides.
/// Parameters: source - selected fork checkout; home - accepted installation home and artifact-cache owner.
/// Returns: converted Cargo environment overrides, empty for forks without this helper, or a preparation error.
fn v8_environment(source: &Path, home: &Path) -> Result<BTreeMap<String, String>, String> {
    eprintln!("source={source:?}, home={home:?}");
    let mut result = BTreeMap::new();
    if source.join("scripts/codex_package/v8.py").is_file() {
        require_tools(&["python3", "rustc"])?;
        let version = capture(Command::new("rustc").arg("-vV").current_dir(source.join("codex-rs")).env("HOME", home))?;
        let target = parse_rust_host(&version)?;
        let output = capture(Command::new("python3")
            .current_dir(source)
            .env("HOME", home)
            .env("PYTHONPATH", source)
            .env("CODEX_REPO_ROOT", source)
            .env("CODEX_TARGET", target)
            .env("CODEX_V8_CACHE_ROOT", home.join(".cache/linux_codex_claude_code_setup/v8"))
            .args(["-c", "import json, os; from pathlib import Path; from scripts.codex_package.targets import TARGET_SPECS; from scripts.codex_package.v8 import resolve_codex_v8_cargo_env; print(json.dumps(resolve_codex_v8_cargo_env(TARGET_SPECS[os.environ['CODEX_TARGET']], cache_root=Path(os.environ['CODEX_V8_CACHE_ROOT']))))"]))?;
        result = serde_json::from_str(&output).map_err(|error| format!("invalid Codex V8 environment: {error}"))?;
    }
    eprintln!("{result:?}");
    Ok(result)
}

/// Install Claude through its official user installer and preserve its configuration.
/// Parameters: home - accepted target home.
/// Returns: None after the target command is available, or the vendor failure.
fn install_claude(home: &Path) -> Result<(), String> {
    eprintln!("home={home:?}");
    require_tools(&["curl", "bash", "sha256sum", "timeout"])?;
    let launcher = home.join(".local/bin/claude");
    if !launcher.exists() {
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
                    .env("HOME", home),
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
                .env("HOME", home),
        ) {
            eprintln!("Claude update failed; retaining the installed executable: {error}");
        }
    }
    eprintln!("None");
    Ok(())
}

/// Add the standard user command directory to future Bash/login shells once.
/// Parameters: home - accepted target home.
/// Returns: None after preserving and extending the user's shell files.
pub(crate) fn configure_path(home: &Path) -> Result<(), String> {
    eprintln!("home={home:?}");
    let line = "export PATH=\"$HOME/.local/bin:$PATH\"";
    let grok_line = "export PATH=\"$HOME/.grok/bin:$PATH\"";
    for name in [".bashrc", ".profile"] {
        let path = home.join(name);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e.to_string()),
        };
        // Older Grok installers could put their native directory after the
        // managed PATH line, causing a fresh shell to bypass an ACC wrapper.
        if !text
            .lines()
            .rev()
            .find(|saved| *saved == line || *saved == grok_line)
            .is_some_and(|saved| saved == line)
        {
            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .mode(0o644)
                .open(path)
                .map_err(|e| e.to_string())?;
            writeln!(
                file,
                "\n# User CLI commands (linux_codex_claude_code_setup)\n{line}"
            )
            .map_err(|e| e.to_string())?;
        }
    }
    eprintln!("None");
    Ok(())
}

/// Apply the parsed selection and configure native instance aliases when requested.
/// Parameters: args - completely parsed user selection and target paths.
/// Returns: human-readable result, or the first installation/configuration failure.
pub fn execute(args: &InstallArgs) -> Result<String, String> {
    eprintln!("args={args:?}");
    let result = match &args.action {
        Action::Help => USAGE.into(),
        Action::List => COMPONENTS.into(),
        Action::Install(components) => {
            require_home(&args.home)?;
            let raw = if components.contains(&Component::Codex) {
                Some(match args.codex_source {
                    CodexSource::Fork => install_codex(&args.home, &args.codex_prefix)?,
                    CodexSource::Npm => install_npm_codex(&args.home, &args.codex_prefix)?,
                })
            } else {
                None
            };
            if components.contains(&Component::Claude) {
                install_claude(&args.home)?;
            }
            let instances = std::env::current_exe()
                .map_err(|e| e.to_string())?
                .with_file_name("agent-instances");
            let installed_instances = args.home.join(".local/bin/agent-instances");
            publish(&installed_instances, &instances, 0o755)?;
            publish(
                &args.home.join(".local/bin/setup-install"),
                &std::env::current_exe().map_err(|e| e.to_string())?,
                0o755,
            )?;
            if components.contains(&Component::Instances)
                || args.codex_count.is_some()
                || args.claude_count.is_some()
            {
                let mut command = Command::new(&installed_instances);
                command.env("HOME", &args.home).arg("configure");
                if let Some(count) = args.codex_count {
                    command.args(["--codex", &count.to_string()]);
                }
                if let Some(count) = args.claude_count {
                    command.args(["--claude", &count.to_string()]);
                }
                if args.codex_count.is_none() && args.claude_count.is_none() {
                    let saved = args
                        .home
                        .join(".config/linux_codex_claude_code_setup/instances.json");
                    command = Command::new(&installed_instances);
                    command.env("HOME", &args.home);
                    if saved.exists() {
                        command.arg("reapply");
                    } else {
                        command.args(["configure", "--codex", "3", "--claude", "1"]);
                    }
                }
                capture(&mut command)?;
            }
            let hook_engine = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("codex-hook-launcher");
            let installed_hook_engine = args.home.join(".local/bin/codex-hook-launcher");
            publish(&installed_hook_engine, &hook_engine, 0o755)?;
            publish(&args.home.join(".local/bin/setup-preferences"), &hook_engine.with_file_name("setup-preferences"), 0o755)?;
            if raw.is_some() || components.contains(&Component::HookTrust) || args.skip_hook_trust.is_some() {
                crate::preferences::configure(&args.home, args.skip_hook_trust, &installed_hook_engine)?;
            }
            if let Some(raw) = raw {
                if args.codex_source == CodexSource::Fork {
                    crate::reserve_policy::disable_reserve_switch(&args.home, &raw)?;
                }
            }
            configure_path(&args.home)?;
            "Barebones installation complete. Sign in separately through each CLI; add ~/.local/bin to your current PATH to use the installed commands.".into()
        }
    };
    eprintln!("{result:?}");
    Ok(result)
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

    #[test]
    /// The official npm Codex spec is pinned to an exact non-empty version (fail closed).
    /// Parameters: none.
    /// Returns: None.
    fn codex_npm_version_pin_is_present() {
        println!("parameters=none");
        assert_eq!(CODEX_NPM_VERSION, "0.172.0");
        assert!(!CODEX_NPM_VERSION.contains("latest"));
        println!("None");
    }

    #[test]
    /// The fork clone-source allowlist accepts only the owner prefix (fail closed).
    /// Parameters: none.
    /// Returns: None.
    fn repo_url_allowlist_is_fail_closed() {
        println!("parameters=none");
        assert!(repo_url_allowed(DEFAULT_CODEX_FORK_REPOSITORY));
        assert!(repo_url_allowed("https://github.com/mikaeltorni/codex.git"));
        for bad in [
            "https://example.invalid/codex.git",
            "https://github.com/other-owner/codex.git",
            "git@github.com:mikaeltorni/codex.git",
            "ssh://git@github.com/mikaeltorni/codex.git",
            "/local/path/codex",
            "",
        ] {
            assert!(!repo_url_allowed(bad), "{bad}");
        }
        println!("None");
    }
}
