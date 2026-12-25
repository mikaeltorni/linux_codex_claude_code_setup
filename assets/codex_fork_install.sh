#!/usr/bin/env bash
# Build the locally maintained Codex main branch and publish its CLI to
# isolated provider prefixes without changing the source checkout.

# CODEX_FORK_REPO_URL_ALLOWLIST - the only accepted clone-source URL prefix (fail
# closed). Only HTTPS URLs under the owner's GitHub account are trusted;
# anything else (other hosts, ssh://, git@, local paths) is rejected before any
# git command runs. Plain constant: env overrides can never weaken it.
declare -ar CODEX_FORK_REPO_URL_ALLOWLIST=("https://github.com/mikaeltorni/")

# codex_fork_url_allowed - Check a Git URL against CODEX_FORK_REPO_URL_ALLOWLIST.
# Parameters: $1 - URL to check. Returns: 0 when allowlisted; 1 otherwise.
codex_fork_url_allowed() {
  local url="$1" prefix
  for prefix in "${CODEX_FORK_REPO_URL_ALLOWLIST[@]}"; do
    [[ -n "$prefix" && "$url" == "$prefix"* ]] && return 0
  done
  return 1
}

# Resolve a persistent branch selection without changing the user's checkout.
# Parameters: none; CODEX_FORK_REF overrides the target user's saved branch.
# Returns: the validated local branch name on stdout.
codex_fork_selected_branch() {
  printf '%s\n' 'parameters=none' >&2
  local selected="${CODEX_FORK_REF:-}" selection_file="$TARGET_HOME/.config/linux_codex_claude_code_setup/codex-fork-ref"
  if [[ -z "$selected" && -f "$selection_file" ]]; then
    selected="$(run_as_target cat "$selection_file")" || return 1
  fi
  selected="${selected:-main}"
  if ! run_as_target git check-ref-format --branch "$selected" >/dev/null 2>&1; then
    log error "Invalid Codex fork branch selection"
    return 1
  fi
  printf '%s\n' "$selected"
}

# codex_fork_main_revision - Resolve the selected local ref without touching the
# user's current branch, worktree, or uncommitted source changes.
codex_fork_main_revision() {
  printf '%s\n' 'parameters=none' >&2
  local source_dir="${CODEX_FORK_DIR:-$TARGET_HOME/projects/codex}" revision selected
  local fork_url cloned_commit verified_commit
  selected="$(codex_fork_selected_branch)" || return 1
  if [ ! -d "$source_dir/.git" ] && [ ! -f "$source_dir/.git" ]; then
    if [ -e "$source_dir" ]; then
      log error "Codex source path is not a Git checkout: $source_dir"
      return 1
    fi
    fork_url="${CODEX_FORK_REPOSITORY_URL:-https://github.com/mikaeltorni/codex.git}"
    # Fail closed: only allowlisted clone sources are accepted, before any git
    # command runs.
    if ! codex_fork_url_allowed "$fork_url"; then
      log error "CODEX_FORK_REPOSITORY_URL is not allowlisted: $fork_url (allowed: https://github.com/mikaeltorni/)"
      return 1
    fi
    msg "Cloning the Codex fork into $source_dir" >&2
    run_as_target mkdir -p "$(dirname "$source_dir")" || return 1
    run_as_target git clone --branch "$selected" --single-branch "$fork_url" "$source_dir" >&2 || return 1
    # Record and verify the cloned commit so the built code is pinned to a
    # logged SHA instead of whatever the remote happened to serve.
    if ! cloned_commit="$(run_as_target git -C "$source_dir" rev-parse HEAD 2>/dev/null)" || [ -z "$cloned_commit" ]; then
      log error "Could not determine the cloned commit of $source_dir"
      return 1
    fi
    verified_commit="$(run_as_target git -C "$source_dir" rev-parse --verify HEAD 2>/dev/null)" || return 1
    if [ "$verified_commit" != "$cloned_commit" ]; then
      log error "Cloned commit verification failed for $source_dir: $cloned_commit != $verified_commit"
      return 1
    fi
    msg "Cloned the Codex fork at commit: $cloned_commit" >&2
  else
    # The fork is manually managed: an existing checkout is never pulled
    # (silently or via INSTALLER_UPDATE_REPOS); its branch and upstream merges
    # stay under manual control.
    msg "Using existing Codex fork checkout without git pull: $source_dir" >&2
  fi
  if ! run_as_target git -C "$source_dir" cat-file -e refs/heads/"$selected":codex-rs/Cargo.toml; then
    log error "Codex fork has no buildable selected local branch: $source_dir"
    return 1
  fi
  revision="$(run_as_target git -C "$source_dir" rev-parse --verify refs/heads/"$selected")" || return 1
  printf '%s\n' "$revision"
}

# codex_fork_publish_binary PREFIX CLI HOST REVISION - Replace the CLI and its
# code-mode host before recording the fork revision that produced both.
codex_fork_publish_binary() {
  local prefix="$1" source_binary="$2" source_host="$3" revision="$4"
  local destination="$prefix/bin/codex" staged="$prefix/bin/.codex.$$"
  local host_destination="$prefix/bin/codex-code-mode-host" staged_host="$prefix/bin/.codex-code-mode-host.$$"
  local marker="$prefix/codex-fork-revision" staged_marker="$prefix/.codex-fork-revision.$$"
  run_as_target mkdir -p "$prefix/bin" || return 1
  run_as_target install -m 0755 "$source_binary" "$staged" || return 1
  run_as_target install -m 0755 "$source_host" "$staged_host" || {
    run_as_target rm -f "$staged"
    return 1
  }
  run_as_target mv -fT "$staged" "$destination" || {
    run_as_target rm -f "$staged" "$staged_host"
    return 1
  }
  run_as_target mv -fT "$staged_host" "$host_destination" || return 1
  printf '%s\n' "$revision" | run_as_target tee "$staged_marker" >/dev/null || return 1
  run_as_target mv -fT "$staged_marker" "$marker" || return 1
  msg "Installed Codex fork main revision ${revision:0:12} at $destination" >&2
}

# codex_fork_install_main - Build the fork's committed main revision only when
# it differs from the installed binary. A snapshot leaves feature work untouched.
codex_fork_install_main() (
  local source_dir="${CODEX_FORK_DIR:-$TARGET_HOME/projects/codex}"
  local prefix="${CODEX_NPM_PREFIX:-$TARGET_HOME/.local/share/linux_codex_claude_code_setup/npm}"
  local build_root="$TARGET_HOME/.cache/linux_codex_claude_code_setup/codex-main"
  local revision current="" built_binary="$build_root/target/release/codex" snapshot="" cli_source=""
  local built_host="$build_root/target/release/codex-code-mode-host"
  local v8_archive="${RUSTY_V8_ARCHIVE:-}" v8_binding="${RUSTY_V8_SRC_BINDING_PATH:-}" v8_paths="" target=""
  local lock_file="$TARGET_HOME/.local/share/linux_codex_claude_code_setup/codex-fork-build.lock"
  local lock_fd
  apt_install ca-certificates curl git build-essential cmake pkg-config python3 util-linux 1>&2 || return 1
  run_as_target mkdir -p "$(dirname "$lock_file")" || return 1
  run_as_target touch "$lock_file" || return 1
  exec {lock_fd}<>"$lock_file"
  flock -x "$lock_fd" || return 1
  revision="$(codex_fork_main_revision)" || return 1
  if [ -f "$prefix/codex-fork-revision" ]; then
    current="$(run_as_target cat "$prefix/codex-fork-revision")" || return 1
  fi
  if [ "$current" != "$revision" ] || [ ! -x "$prefix/bin/codex" ] || [ -L "$prefix/bin/codex" ] \
      || [ ! -x "$prefix/bin/codex-code-mode-host" ] || [ -L "$prefix/bin/codex-code-mode-host" ]; then
    if ! run_as_target env TARGET_HOME="$TARGET_HOME" bash -c 'command -v cargo >/dev/null 2>&1 || [ -x "$TARGET_HOME/.cargo/bin/cargo" ]'; then
      msg "Installing Rust toolchain bootstrap for Codex fork build" >&2
      run_as_target bash -c '
        set -euo pipefail
        # Pinned rustup 1.29.3 (tag committed 2026-11-02) from the
        # static.rust-lang.org archive, sha256-verified before execution.
        # Never sh.rustup.rs.
        rustup_version="1.29.3"
        rustup_sha256="b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55"
        rustup_base="https://static.rust-lang.org/rustup/archive/${rustup_version}/x86_64-unknown-linux-gnu"
        installer="$(mktemp)"
        installer_sha="$(mktemp)"
        trap "rm -f \"$installer\" \"$installer_sha\"" EXIT
        curl -fsSL --retry 3 "${rustup_base}/rustup-init" -o "$installer"
        curl -fsSL --retry 3 "${rustup_base}/rustup-init.sha256" -o "$installer_sha"
        [ "$(cut -d" " -f1 "$installer_sha")" = "$rustup_sha256" ]
        printf "%s  %s\n" "$rustup_sha256" "$installer" | sha256sum -c -
        chmod 0755 "$installer"
        "$installer" -y --default-toolchain stable --profile minimal --no-modify-path
      ' >&2 || return 1
    fi
    run_as_target mkdir -p "$build_root" || return 1
    snapshot="$(run_as_target mktemp -d "$build_root/source.XXXXXX")" || return 1
    trap 'run_as_target rm -rf "$snapshot"' EXIT
    msg "Preparing committed Codex fork main revision ${revision:0:12}" >&2
    run_as_target git -C "$source_dir" archive --format=tar "$revision" |
      run_as_target tar -x -C "$snapshot" || return 1
    if [ -n "$v8_archive" ] || [ -n "$v8_binding" ]; then
      if [ ! -f "$v8_archive" ] || [ ! -f "$v8_binding" ]; then
        log error "RUSTY_V8_ARCHIVE and RUSTY_V8_SRC_BINDING_PATH must both name existing files"
        return 1
      fi
    else
      target="$(run_as_target env TARGET_HOME="$TARGET_HOME" bash -c 'export PATH="$TARGET_HOME/.cargo/bin:$PATH"; rustc -vV | sed -n "s/^host: //p"')" || return 1
      [ -n "$target" ] || { log error "Unable to identify Rust build target"; return 1; }
      msg "Fetching checksum-verified Codex V8 artifacts for $target" >&2
      v8_paths="$(run_as_target env CODEX_REPO_ROOT="$snapshot" PYTHONPATH="$snapshot" CODEX_V8_CACHE_ROOT="$build_root/v8" CODEX_TARGET="$target" \
        python3 -c 'import os; from pathlib import Path; from scripts.codex_package.targets import TARGET_SPECS; from scripts.codex_package.v8 import fetch_codex_v8_artifacts; pair = fetch_codex_v8_artifacts(TARGET_SPECS[os.environ["CODEX_TARGET"]], cache_root=Path(os.environ["CODEX_V8_CACHE_ROOT"])); print(pair.archive); print(pair.binding)')" || return 1
      v8_archive="${v8_paths%%$'\n'*}"
      v8_binding="${v8_paths#*$'\n'}"
    fi
    msg "Building Codex fork main revision ${revision:0:12} (Cargo progress follows)" >&2
    if [ "$current" = "$revision" ] && [ -x "$prefix/bin/codex" ] && [ ! -L "$prefix/bin/codex" ]; then
      cli_source="$prefix/bin/codex"
      run_as_target env TARGET_HOME="$TARGET_HOME" CODEX_FORK_SOURCE_DIR="$snapshot" CARGO_TARGET_DIR="$build_root/target" STABLE_GIT_COMMIT="$revision" RUSTY_V8_ARCHIVE="$v8_archive" RUSTY_V8_SRC_BINDING_PATH="$v8_binding" \
        bash -c 'set -euo pipefail; export PATH="$TARGET_HOME/.cargo/bin:$PATH"; cd "$CODEX_FORK_SOURCE_DIR/codex-rs"; cargo build --release --locked -p codex-code-mode-host' >&2 || return 1
    else
      cli_source="$built_binary"
      run_as_target env TARGET_HOME="$TARGET_HOME" CODEX_FORK_SOURCE_DIR="$snapshot" CARGO_TARGET_DIR="$build_root/target" STABLE_GIT_COMMIT="$revision" RUSTY_V8_ARCHIVE="$v8_archive" RUSTY_V8_SRC_BINDING_PATH="$v8_binding" \
        bash -c 'set -euo pipefail; export PATH="$TARGET_HOME/.cargo/bin:$PATH"; cd "$CODEX_FORK_SOURCE_DIR/codex-rs"; cargo build --release --locked -p codex-cli -p codex-code-mode-host' >&2 || return 1
    fi
    [ -x "$cli_source" ] || { log error "Codex build produced no binary at $cli_source"; return 1; }
    [ -x "$built_host" ] || { log error "Codex build produced no code-mode host at $built_host"; return 1; }
    codex_fork_publish_binary "$prefix" "$cli_source" "$built_host" "$revision" || return 1
  else
    msg "Codex fork main revision ${revision:0:12} is already installed" >&2
  fi
  printf '%s' "$prefix/bin/codex"
)

# codex_fork_install_to_prefix PREFIX - Copy the main fork binary into one
# provider prefix when its recorded source revision differs.
codex_fork_install_to_prefix() {
  local prefix="$1" main_binary main_prefix revision current=""
  [ -n "$prefix" ] || { log error "Codex provider prefix is required"; return 2; }
  main_binary="$(codex_fork_install_main)" || return 1
  main_prefix="$(dirname "$(dirname "$main_binary")")"
  [ "$prefix" != "$main_prefix" ] || { printf '%s' "$main_binary"; return 0; }
  revision="$(run_as_target cat "$main_prefix/codex-fork-revision")" || return 1
  if [ -f "$prefix/codex-fork-revision" ]; then
    current="$(run_as_target cat "$prefix/codex-fork-revision")" || return 1
  fi
  if [ "$current" != "$revision" ] || [ ! -x "$prefix/bin/codex" ] || [ -L "$prefix/bin/codex" ] \
      || [ ! -x "$prefix/bin/codex-code-mode-host" ] || [ -L "$prefix/bin/codex-code-mode-host" ]; then
    codex_fork_publish_binary "$prefix" "$main_binary" "$main_prefix/bin/codex-code-mode-host" "$revision" || return 1
  else
    msg "Codex fork main revision ${revision:0:12} is already installed at $prefix" >&2
  fi
  printf '%s' "$prefix/bin/codex"
}
