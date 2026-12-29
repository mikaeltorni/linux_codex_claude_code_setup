//! Public native installer checks with real Git and mocked vendor/build boundaries.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Initialize the fixture fork as a committed git repository on branch main.
/// Parameters: fork - fixture fork checkout directory.
/// Returns: None after the fixture commit exists.
fn init_fixture_git(fork: &Path) {
    println!("fork={fork:?}");
    for args in [
        vec!["init", "-q", "-b", "main"],
        vec!["add", "."],
        vec![
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "fixture",
        ],
    ] {
        assert!(Command::new("git")
            .current_dir(fork)
            .args(args)
            .status()
            .unwrap()
            .success());
    }
    println!("None");
}

/// Write the mocked cargo that fabricates a release codex binary per build.
/// Parameters: tools - fixture executable directory.
/// Returns: None after the stub is executable.
fn write_cargo_stub(tools: &Path) {
    println!("tools={tools:?}");
    executable(
        &tools.join("cargo"),
        r#"#!/bin/bash
set -eu
printf '%s\n' "$STABLE_GIT_COMMIT" >> "$HOME/builds"
mkdir -p target/release
cat > target/release/codex <<'CLI'
#!/bin/bash
[[ "${1:-}" != --dangerously-bypass-hook-trust ]] || shift
if [[ "${1:-}" == app-server ]]; then
  while read -r request; do
    id=$(printf '%s' "$request" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
    case "$request" in
      *luna_reserve_auto_switch*)
        printf '\n[features]\nluna_reserve_auto_switch = false\n' >> "$CODEX_HOME/config.toml"
        ;;
      *max_concurrent_threads_per_session*)
        printf '\n[agents]\nmax_concurrent_threads_per_session = 64\n' >> "$CODEX_HOME/config.toml"
        ;;
    esac
    printf '{"id":%s,"result":{}}\n' "$id"
  done
else
  printf 'mock codex\n%s\n' "$CODEX_HOME"
fi
CLI
chmod +x target/release/codex
if [[ "$*" == *codex-code-mode-host* ]]; then
  cp target/release/codex target/release/codex-code-mode-host
fi
"#,
    );
    println!("None");
}

/// Write the mocked curl that serves the pinned claude.ai installer fixture.
/// Parameters: tools - fixture executable directory.
/// Returns: None after the stub is executable.
fn write_curl_stub(tools: &Path) {
    println!("tools={tools:?}");
    executable(
        &tools.join("curl"),
        r#"#!/bin/bash
set -eu
[[ "$*" == *https://claude.ai/install.sh* ]] || exit 92
while [[ $# -gt 0 ]]; do
  if [[ "$1" == -o ]]; then
    cat > "$2" <<'INSTALL'
# pinned-claude-installer
#!/bin/bash
printf '%s\n' "$*" >> "$HOME/claude-installer-args"
mkdir -p "$HOME/.local/bin"
printf '#!/bin/sh\nprintf "mock claude\\n%%s\\n" "$CLAUDE_CONFIG_DIR"\n' > "$HOME/.local/bin/claude"
chmod +x "$HOME/.local/bin/claude"
INSTALL
    exit 0
  fi
  shift
done
exit 93
"#,
    );
    println!("None");
}

/// Write the mocked sha256sum that reports the pinned digest for the marked fixture download.
/// Parameters: tools - fixture executable directory.
/// Returns: None after the stub is executable.
fn write_sha256sum_stub(tools: &Path) {
    println!("tools={tools:?}");
    // Report the pinned claude.ai/install.sh digest for the marked fixture
    // download; delegate every other file to the real coreutils sha256sum so
    // tampered content genuinely fails the pin.
    executable(
        &tools.join("sha256sum"),
        r#"#!/bin/bash
set -eu
if [[ -f "${1:-}" ]] && grep -q 'pinned-claude-installer' "$1"; then
  printf '%s  %s\n' '2c5506d110560bf618bbe88f678f2c2a0047c86a9c6585fc84976120b1de0b44' "$1"
else
  exec /usr/bin/sha256sum "$@"
fi
"#,
    );
    println!("None");
}

/// Allocate an isolated home, fork and executable fixture directory.
/// Parameters: label - unique case name.
/// Returns: fixture root, home, local fork and child PATH.
fn fixture(label: &str) -> (PathBuf, PathBuf, PathBuf, String) {
    println!("label={label:?}");
    let root = std::env::temp_dir().join(format!("setup-install-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let home = root.join("home with spaces");
    let fork = root.join("fork");
    let tools = root.join("tools");
    for path in [&home, &tools, &fork.join("codex-rs")] {
        fs::create_dir_all(path).unwrap();
    }
    fs::write(
        fork.join("codex-rs/Cargo.toml"),
        "[workspace]\nmembers=[]\n",
    )
    .unwrap();
    fs::write(fork.join(".gitignore"), "codex-rs/target/\n").unwrap();
    init_fixture_git(&fork);
    write_cargo_stub(&tools);
    write_curl_stub(&tools);
    write_sha256sum_stub(&tools);
    let path = format!("{}:{}", tools.display(), std::env::var("PATH").unwrap());
    let result = (root, home, fork, path);
    println!("{result:?}");
    result
}

/// Write a vendor/build fixture executable with owner execution permissions.
/// Parameters: path - executable path; body - complete script content.
/// Returns: None.
fn executable(path: &Path, body: &str) {
    println!("path={path:?}, body={body:?}");
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    println!("None");
}

/// Invoke the public native installer with no shared-framework or ACC checkout.
/// Parameters: home - fixture target; fork - fixture source; path - mocked PATH; args - public options.
/// Returns: installer status and captured output.
fn run(home: &Path, fork: &Path, path: &str, args: &[&str]) -> Output {
    println!("home={home:?}, fork={fork:?}, path={path:?}, args={args:?}");
    let result = Command::new(env!("CARGO_BIN_EXE_setup-install"))
        .env("HOME", home)
        .env_remove("SUDO_USER")
        .env("PATH", path)
        .env("CODEX_FORK_DIR", fork)
        .env("CCS_SETUP_SOURCE_DIR", env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap();
    println!("{result:?}");
    result
}

#[test]
/// Install only Claude plus requested native aliases without cloning optional repositories.
/// Parameters: none.
/// Returns: None.
fn claude_only_install_is_standalone_and_repeatable() {
    println!("parameters=none");
    let (root, home, fork, path) = fixture("claude");
    for iteration in 0..2 {
        let alternate = home.to_str().unwrap();
        let args = if iteration == 0 {
            vec![
                "--barebones",
                "--select",
                "claude_code",
                "--claude-instances",
                "2",
            ]
        } else {
            vec![
                "--reconfigure=claude_code",
                "--claude-instances=2",
                "--home",
                alternate,
            ]
        };
        let result = run(&home, &fork, &path, &args);
        assert!(result.status.success(), "{result:?}");
        assert!(!home.join("projects").exists());
        assert!(!home.join("builds").exists());
        assert!(!home.join(".codex").exists());
        // The downloaded installer file ran with the pinned version argument.
        if iteration == 0 {
            assert_eq!(
                fs::read_to_string(home.join("claude-installer-args")).unwrap(),
                "2.1.333\n"
            );
        }
        let launched = Command::new(home.join(".local/bin/cc2"))
            .env("HOME", &home)
            .arg("--version")
            .output()
            .unwrap();
        assert!(launched.status.success(), "{launched:?}");
        assert_eq!(
            String::from_utf8(launched.stdout).unwrap(),
            format!(
                "mock claude\n{}\n",
                home.join(".claude-account-2").display()
            )
        );
    }
    fs::remove_dir_all(root).unwrap();
    println!("None");
}

#[test]
/// A downloaded claude.ai/install.sh that fails the pinned sha256 is never executed.
/// Parameters: none.
/// Returns: None.
fn claude_install_rejects_a_script_hash_mismatch() {
    println!("parameters=none");
    let (root, home, fork, path) = fixture("claude-tampered");
    // Replace the download stub with one that serves unmarked (tampered) bytes,
    // so the fixture sha256sum reports the real digest and the pin must fail.
    executable(
        &root.join("tools/curl"),
        r#"#!/bin/bash
set -eu
[[ "$*" == *https://claude.ai/install.sh* ]] || exit 92
while [[ $# -gt 0 ]]; do
  if [[ "$1" == -o ]]; then
    printf 'tampered installer\n' > "$2"
    exit 0
  fi
  shift
done
exit 93
"#,
    );
    let result = run(
        &home,
        &fork,
        &path,
        &["--barebones", "--select", "claude_code"],
    );
    assert!(!result.status.success(), "{result:?}");
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(stderr.contains("sha256 mismatch"), "{stderr}");
    assert!(!home.join("claude-installer-args").exists());
    assert!(!home.join(".local/bin/claude").exists());
    fs::remove_dir_all(root).unwrap();
    println!("None");
}

#[test]
/// Build a clean selected Codex revision once, configure accounts and reject source drift.
/// Parameters: none.
/// Returns: None.
fn codex_install_uses_the_selected_local_revision() {
    println!("parameters=none");
    let (root, home, fork, path) = fixture("codex");
    for _ in 0..2 {
        let result = run(
            &home,
            &fork,
            &path,
            &[
                "--barebones",
                "--select=codex_cli",
                "--codex-instances",
                "3",
            ],
        );
        assert!(result.status.success(), "{result:?}");
        assert!(!home.join(".local/bin/claude").exists());
        let launched = Command::new(home.join(".local/bin/cx3"))
            .env("HOME", &home)
            .arg("--version")
            .output()
            .unwrap();
        assert!(launched.status.success(), "{launched:?}");
        assert_eq!(
            String::from_utf8(launched.stdout).unwrap(),
            format!("mock codex\n{}\n", home.join(".codex-account-3").display())
        );
        let account3_config =
            fs::read_to_string(home.join(".codex-account-3/config.toml")).unwrap();
        assert!(account3_config.contains("luna_reserve_auto_switch = false"));
        assert!(account3_config.contains("max_concurrent_threads_per_session = 64"));
    }
    assert_eq!(
        fs::read_to_string(home.join("builds"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    fs::remove_file(home.join(".local/share/linux_codex_claude_code_setup/npm/bin/codex-native")).unwrap();
    let repaired = run(&home, &fork, &path, &["--barebones", "--select", "codex_cli"]);
    assert!(repaired.status.success(), "{repaired:?}");
    assert!(home.join(".local/share/linux_codex_claude_code_setup/npm/bin/codex-native").is_file());
    let raw = home.join(".local/share/linux_codex_claude_code_setup/npm/bin/codex");
    let before = fs::read(&raw).unwrap();
    fs::write(fork.join("codex-rs/Cargo.toml"), "dirty source\n").unwrap();
    let rejected = run(
        &home,
        &fork,
        &path,
        &["--barebones", "--select", "codex_cli"],
    );
    assert!(!rejected.status.success(), "{rejected:?}");
    assert_eq!(fs::read(&raw).unwrap(), before);
    assert_eq!(
        fs::read_to_string(home.join("builds"))
            .unwrap()
            .lines()
            .count(),
        2
    );
    fs::remove_dir_all(root).unwrap();
    println!("None");
}

#[test]
/// Keep listing/help read-only and reject all malformed selection/count forms before effects.
/// Parameters: none.
/// Returns: None.
fn discovery_and_rejection_are_read_only() {
    println!("parameters=none");
    let (root, home, fork, path) = fixture("syntax");
    for args in [
        vec!["--barebones", "--help"],
        vec!["--barebones", "--help", "--select", "codex_cli"],
        vec!["--barebones", "--list-components"],
    ] {
        let result = run(&home, &fork, &path, &args);
        assert!(result.status.success(), "{result:?}");
        assert!(String::from_utf8(result.stdout)
            .unwrap()
            .contains("claude_code"));
        assert_eq!(fs::read_dir(&home).unwrap().count(), 0);
    }
    for args in [
        vec!["--barebones", "--unknown"],
        vec!["--barebones", "--select"],
        vec!["--barebones", "--select", ""],
        vec!["--barebones", "--select", "bad"],
        vec!["--barebones", "--codex-instances", "x"],
        vec!["--barebones", "--claude-instances", "-1"],
        vec!["--barebones", "--claude-instances", "1.5"],
    ] {
        let result = run(&home, &fork, &path, &args);
        assert!(!result.status.success(), "{args:?}: {result:?}");
        assert_eq!(fs::read_dir(&home).unwrap().count(), 0, "{args:?}");
    }
    fs::remove_dir_all(root).unwrap();
    println!("None");
}

#[test]
/// Keep native defaults repeatable and repair a missing mandatory code-mode host.
/// Parameters: none.
/// Returns: None.
fn default_install_includes_the_code_mode_host() {
    println!("parameters=none");
    let (root, home, fork, path) = fixture("host");
    fs::create_dir(fork.join("codex-rs/code-mode-host")).unwrap();
    fs::write(
        fork.join("codex-rs/code-mode-host/Cargo.toml"),
        "[package]\nname='codex-code-mode-host'\nversion='0.1.0'\n",
    )
    .unwrap();
    assert!(Command::new("git")
        .current_dir(&fork)
        .args(["add", "."])
        .status()
        .unwrap()
        .success());
    assert!(Command::new("git")
        .current_dir(&fork)
        .args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "host"
        ])
        .status()
        .unwrap()
        .success());
    for args in [vec!["--barebones", "--default"], vec![]] {
        let result = run(&home, &fork, &path, &args);
        assert!(result.status.success(), "{result:?}");
        assert!(home.join(".local/bin/codex").is_symlink());
        assert!(home.join(".local/bin/claude").is_file());
        assert!(home
            .join(".local/share/linux_codex_claude_code_setup/npm/bin/codex-code-mode-host")
            .is_file());
    }
    assert_eq!(
        fs::read_to_string(home.join("builds"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    fs::remove_file(
        home.join(".local/share/linux_codex_claude_code_setup/npm/bin/codex-code-mode-host"),
    )
    .unwrap();
    assert!(run(
        &home,
        &fork,
        &path,
        &["--barebones", "--select", "codex_cli"]
    )
    .status
    .success());
    assert!(home
        .join(".local/share/linux_codex_claude_code_setup/npm/bin/codex-code-mode-host")
        .is_file());
    assert_eq!(
        fs::read_to_string(home.join("builds"))
            .unwrap()
            .lines()
            .count(),
        2
    );
    fs::remove_dir_all(root).unwrap();
    println!("None");
}

#[test]
/// Prepare the fork's verified V8 environment before building and preserve installed state on resolver failure.
/// Parameters: none.
/// Returns: None.
fn fork_v8_artifacts_are_prepared_before_cargo() {
    println!("parameters=none");
    let (root, home, fork, path) = fixture("v8-artifacts");
    let package = fork.join("scripts/codex_package");
    fs::create_dir_all(&package).unwrap();
    fs::write(package.join("targets.py"), "TARGET_SPECS = {'fixture-linux-gnu': 'fixture-target'}\n").unwrap();
    fs::write(package.join("v8.py"), r#"import os
import sys
from pathlib import Path

def resolve_codex_v8_cargo_env(spec, *, cache_root):
    """Provide fixture artifacts or reject preparation before Cargo.
    Parameters: spec - parsed Rust target; cache_root - accepted artifact cache.
    Returns: prepared Cargo environment.
    """
    print(f"spec={spec!r}, cache_root={cache_root!r}", file=sys.stderr)
    assert spec == 'fixture-target'
    assert Path(os.environ['CODEX_REPO_ROOT']) == Path.cwd()
    if (Path(os.environ['HOME']) / 'reject-v8').exists():
        raise RuntimeError('fixture artifact verification failed')
    cache_root.mkdir(parents=True, exist_ok=True)
    archive = cache_root / 'verified archive.a.gz'
    binding = cache_root / 'verified binding.rs'
    archive.write_text('verified archive')
    binding.write_text('verified binding')
    with (Path(os.environ['HOME']) / 'v8-preparations').open('a') as calls:
        calls.write('prepared\n')
    result = {'RUSTY_V8_ARCHIVE': str(archive), 'RUSTY_V8_SRC_BINDING_PATH': str(binding)}
    print(result, file=sys.stderr)
    return result
"#).unwrap();
    fs::create_dir_all(fork.join("codex-rs/code-mode-host")).unwrap();
    fs::write(fork.join("codex-rs/code-mode-host/Cargo.toml"), "[package]\nname='codex-code-mode-host'\nversion='0.1.0'\n").unwrap();
    executable(&root.join("tools/rustc"), "#!/bin/sh\nprintf 'host: fixture-linux-gnu\\n'\n");
    let cargo = root.join("tools/cargo");
    let original = fs::read_to_string(&cargo).unwrap();
    executable(&cargo, &original.replacen("set -eu\n", r#"set -eu
test -f "${RUSTY_V8_ARCHIVE:-}" || exit 94
test -f "${RUSTY_V8_SRC_BINDING_PATH:-}" || exit 95
test "$(cat "$RUSTY_V8_ARCHIVE")" = 'verified archive' || exit 96
test "$(cat "$RUSTY_V8_SRC_BINDING_PATH")" = 'verified binding' || exit 97
"#, 1));
    for args in [vec!["add", "."], vec!["-c", "user.name=test", "-c", "user.email=test@example.invalid", "commit", "-qm", "v8 fixture"]] {
        assert!(Command::new("git").current_dir(&fork).args(args).status().unwrap().success());
    }
    let options = ["--barebones", "--select", "codex_cli"];
    let first = run(&home, &fork, &path, &options);
    assert!(first.status.success(), "V8 setup must precede Cargo: {first:?}");
    assert!(run(&home, &fork, &path, &options).status.success());
    assert_eq!(fs::read_to_string(home.join("v8-preparations")).unwrap(), "prepared\n");
    let prefix = home.join(".local/share/linux_codex_claude_code_setup/npm");
    let payload = fs::read(prefix.join("bin/codex")).unwrap();
    let marker = fs::read(prefix.join("codex-fork-revision")).unwrap();
    fs::remove_file(prefix.join("bin/codex-code-mode-host")).unwrap();
    fs::write(home.join("reject-v8"), "reject").unwrap();
    let rejected = run(&home, &fork, &path, &options);
    assert!(!rejected.status.success(), "{rejected:?}");
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("fixture artifact verification failed"));
    assert_eq!(fs::read_to_string(home.join("builds")).unwrap().lines().count(), 1);
    assert_eq!(fs::read(prefix.join("bin/codex")).unwrap(), payload);
    assert_eq!(fs::read(prefix.join("codex-fork-revision")).unwrap(), marker);
    fs::remove_file(home.join("reject-v8")).unwrap();
    assert!(run(&home, &fork, &path, &options).status.success());
    assert_eq!(fs::read_to_string(home.join("v8-preparations")).unwrap(), "prepared\nprepared\n");
    assert!(prefix.join("bin/codex-code-mode-host").is_file());
    fs::remove_dir_all(root).unwrap();
    println!("None");
}

#[test]
/// Switch npm to the default fork and back without changing the source checkout.
/// Parameters: none.
/// Returns: None.
fn codex_source_switches_preserve_the_fork_default() {
    println!("parameters=none");
    let (root, home, fork, path) = fixture("source-switch");
    executable(&root.join("tools/npm"), r#"#!/bin/bash
set -eu
[[ "$*" == *'@openai/codex@0.172.0'* ]] || exit 91
stage="$4"
mkdir -p "$stage/bin" "$stage/lib/node_modules/@openai/codex/bin"
cat > "$stage/lib/node_modules/@openai/codex/bin/codex.js" <<'CLI'
#!/bin/bash
[[ "${1:-}" != --dangerously-bypass-hook-trust ]] || shift
if [[ "${1:-}" == app-server ]]; then
  while read -r request; do
    id=$(printf '%s' "$request" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
    case "$request" in
      *max_concurrent_threads_per_session*)
        printf '\n[agents]\nmax_concurrent_threads_per_session = 64\n' >> "$CODEX_HOME/config.toml"
        ;;
      *luna_reserve_auto_switch*)
        printf '\n[features]\nluna_reserve_auto_switch = false\n' >> "$CODEX_HOME/config.toml"
        ;;
    esac
    printf '{"id":%s,"result":{}}\n' "$id"
  done
else
  echo npm-codex
fi
CLI
chmod +x "$stage/lib/node_modules/@openai/codex/bin/codex.js"
ln -s ../lib/node_modules/@openai/codex/bin/codex.js "$stage/bin/codex"
"#);
    let prefix = home.join(".local/share/linux_codex_claude_code_setup/npm");
    for source in [Some("npm"), None, Some("fork"), Some("npm")] {
        let mut args = vec!["--barebones", "--select", "codex_cli"];
        if let Some(value) = source {
            args.extend(["--codex-source", value]);
        }
        let result = run(&home, &fork, &path, &args);
        assert!(result.status.success(), "{source:?}: {result:?}");
        assert_eq!(prefix.join("bin/codex-native").is_symlink(), source == Some("npm"));
        assert_eq!(prefix.join("codex-fork-revision").exists(), source != Some("npm"));
    }
    let cfg = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    assert!(cfg.contains("max_concurrent_threads_per_session = 64"));
    assert!(cfg.contains("luna_reserve_auto_switch = false"));
    assert_eq!(fs::read_to_string(home.join("builds")).unwrap().lines().count(), 1);
    assert_eq!(capture_git_branch(&fork), "main");
    fs::remove_dir_all(root).unwrap();
    println!("None");
}

/// Read a fixture's active branch through Git's public interface.
/// Parameters: fork - source checkout.
/// Returns: trimmed checked-out branch name.
fn capture_git_branch(fork: &Path) -> String {
    println!("fork={fork:?}");
    let output = Command::new("git").arg("-C").arg(fork).args(["branch", "--show-current"]).output().unwrap();
    assert!(output.status.success());
    let result = String::from_utf8(output.stdout).unwrap().trim().to_owned();
    println!("{result:?}");
    result
}

#[test]
/// Publish both native executables from absolute and workspace-relative Cargo targets.
/// Parameters: none.
/// Returns: None.
fn codex_uses_configured_cargo_target_directory() {
    println!("parameters=none");
    for label in ["absolute", "relative"] {
        let (root, home, fork, path) = fixture(label);
        let workspace = fork.join("codex-rs");
        let target = if label == "absolute" {
            root.join("shared build directory")
        } else {
            PathBuf::from("custom build directory")
        };
        fs::create_dir_all(workspace.join("code-mode-host")).unwrap();
        fs::write(
            workspace.join("code-mode-host/Cargo.toml"),
            "[package]\nname='codex-code-mode-host'\nversion='0.1.0'\n",
        )
        .unwrap();
        fs::write(
            fork.join(".gitignore"),
            "codex-rs/target/\ncodex-rs/custom build directory/\n",
        )
        .unwrap();
        for args in [
            vec!["add", "."],
            vec!["-c", "user.name=test", "-c", "user.email=test@example.invalid",
                 "commit", "-qm", "Code Mode fixture"],
        ] {
            assert!(Command::new("git")
                .current_dir(&fork)
                .args(args)
                .status()
                .unwrap()
                .success());
        }
        let cargo = root.join("tools/cargo");
        let original = fs::read_to_string(&cargo).unwrap();
        executable(
            &cargo,
            &original.replace("target/release", r#""${CARGO_TARGET_DIR:?}/release""#),
        );
        let prefix = home.join(".local/share/linux_codex_claude_code_setup/npm");
        for _ in 0..2 {
            let result = Command::new(env!("CARGO_BIN_EXE_setup-install"))
                .env("HOME", &home)
                .env_remove("SUDO_USER")
                .env("PATH", &path)
                .env("CODEX_FORK_DIR", &fork)
                .env("CARGO_TARGET_DIR", &target)
                .env("CCS_SETUP_SOURCE_DIR", env!("CARGO_MANIFEST_DIR"))
                .args(["--barebones", "--select", "codex_cli"])
                .output()
                .unwrap();
            assert!(result.status.success(), "{label}: {result:?}");
        }
        for (source, installed) in [
            ("codex", "codex-native"),
            ("codex-code-mode-host", "codex-code-mode-host"),
        ] {
            let built = workspace.join(&target).join("release").join(source);
            assert!(
                fs::read(built).unwrap() == fs::read(prefix.join("bin").join(installed)).unwrap(),
                "{label}: wrong installed bytes for {installed}"
            );
        }
        assert!(!workspace.join("target").exists());
        assert_eq!(fs::read_to_string(home.join("builds")).unwrap().lines().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }
    println!("None");
}
