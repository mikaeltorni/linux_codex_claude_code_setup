#!/usr/bin/env bash
# lifecycle.sh - Detection and uninstall functions for the CLI components.
#
# detect_* report live install state for --detect; uninstall_* reverse what the
# install_* functions created. The shared runtime clears each component's receipt
# after a successful uninstall.

source "$(dirname "${BASH_SOURCE[0]}")/setup_generators.sh"

# detect_codex_cli - true when a `codex` launcher is on the user's PATH dir or
# the isolated Codex binary exists.
detect_codex_cli() {
  [ -e "$TARGET_HOME/.local/bin/codex" ] || [ -x "$CODEX_NPM_PREFIX/bin/codex" ]
}

# detect_codex_wrapper - true when ~/.local/bin/codex is the tracking-aware
# wrapper (a regular file referencing the agent tracker), not the plain symlink.
detect_codex_wrapper() {
  local f="$TARGET_HOME/.local/bin/codex"
  [ -f "$f" ] && ! [ -L "$f" ] && grep -q 'codex-agent-tracker' "$f" 2>/dev/null
}

# detect_claude_code - true when claude is installed for the target user.
# Parameters: none; target paths come from the installer environment.
# Returns: native lifecycle status.
detect_claude_code() {
  printf 'parameters=none\n' >&2
  local status=0
  run_native_component detect claude_code || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# detect_cline_cli - true when either the managed isolated Cline binary or a
# system/user Cline command is available for the target user.
# Parameters: none; target paths come from the installer environment.
# Returns: native lifecycle status.
detect_cline_cli() {
  printf 'parameters=none\n' >&2
  local status=0
  run_native_component detect cline_cli || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# detect_grok_cli - true when the configured Grok command is user-accessible.
# Parameters: none; target paths come from the installer environment.
# Returns: native lifecycle status.
detect_grok_cli() {
  printf 'parameters=none\n' >&2
  local status=0
  run_native_component detect grok_cli || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# detect_qwen_cli - true when the plain qwen launcher or its Codex home exists.
# Parameters: none; target provider resources come from installer settings.
# Returns: native provider detect status.
detect_qwen_cli() {
  printf 'parameters=none\n' >&2
  local status=0
  run_provider_owner detect qwen || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# detect_openrouter_cli - true when the plain openr launcher or its Codex home exists.
# Parameters: none; target provider resources come from installer settings.
# Returns: native provider detect status.
detect_openrouter_cli() {
  printf 'parameters=none\n' >&2
  local status=0
  run_provider_owner detect openrouter || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# detect_opencode_cli - true when the opencode command is user-accessible, either
# through the shared ~/.local/bin launcher or the official ~/.opencode/bin binary.
# Parameters: none; target paths come from the installer environment.
# Returns: native lifecycle status.
detect_opencode_cli() {
  printf 'parameters=none\n' >&2
  local status=0
  run_native_component detect opencode_cli || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# uninstall_codex_cli - remove the codex launcher and isolated fork binary.
uninstall_codex_cli() {
  msg "Removing Codex CLI launcher and isolated fork binary"
  run_as_target rm -f "$TARGET_HOME/.local/bin/codex"
  run_as_target rm -rf "$CODEX_NPM_PREFIX"
}

# uninstall_codex_wrapper - remove the tracking wrapper. If the raw Codex binary
# still exists, restore the plain launcher symlink so `codex` keeps working.
uninstall_codex_wrapper() {
  local bin="$TARGET_HOME/.local/bin/codex" raw="$CODEX_NPM_PREFIX/bin/codex"
  msg "Removing tracking-aware Codex wrapper"
  run_as_target rm -f "$bin"
  if [ -x "$raw" ]; then
    run_as_target ln -sf "$raw" "$bin"
    msg "Restored plain Codex launcher (codex_cli remains installed)"
  fi
}

# uninstall_claude_code - remove the launcher, keep ~/.claude configuration.
# Parameters: none; target paths come from the installer environment.
# Returns: native lifecycle status.
uninstall_claude_code() {
  printf 'parameters=none\n' >&2
  msg "Removing Claude Code binary (leaving ~/.claude config intact)"
  local status=0
  run_native_component uninstall claude_code || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}


# uninstall_cline_cli - Remove only this repository's isolated Cline install.
# A separately installed system-wide /usr/bin/cline is deliberately preserved.
# Parameters: none; target paths come from the installer environment.
# Returns: native lifecycle status.
uninstall_cline_cli() {
  printf 'parameters=none\n' >&2
  local status=0
  run_native_component uninstall cline_cli || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}


# uninstall_opencode_cli - Remove the managed launcher and the official binary
# while preserving ~/.config/opencode (user agents, skills, plugins, auth).
# Parameters: none; target paths come from the installer environment.
# Returns: native lifecycle status.
uninstall_opencode_cli() {
  printf 'parameters=none\n' >&2
  local status=0
  run_native_component uninstall opencode_cli || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# uninstall_qwen_cli - remove the plain qwen launcher and isolated runtime.
# Parameters: none; target provider resources come from installer settings.
# Returns: native provider uninstall status.
uninstall_qwen_cli() {
  printf 'parameters=none\n' >&2
  local status=0
  run_provider_owner uninstall qwen || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# uninstall_openrouter_cli - remove the plain openr launcher and isolated runtime.
# Parameters: none; target provider resources come from installer settings.
# Returns: native provider uninstall status.
uninstall_openrouter_cli() {
  printf 'parameters=none\n' >&2
  local status=0
  run_provider_owner uninstall openrouter || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# uninstall_grok_cli - Remove the managed launcher while preserving ~/.grok.
# Parameters: none; target paths come from the installer environment.
# Returns: native lifecycle status.
uninstall_grok_cli() {
  printf 'parameters=none\n' >&2
  local status=0
  run_native_component uninstall grok_cli || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# Detect Vibe in the target user's installation.
# Parameters: none. Returns: native detection status.
detect_vibe_cli() {
  printf 'parameters=none\n' >&2
  local status=0
  run_native_component detect vibe_cli || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# Remove Vibe while retaining its user configuration.
# Parameters: none. Returns: native removal status.
uninstall_vibe_cli() {
  printf 'parameters=none\n' >&2
  local status=0
  run_native_component uninstall vibe_cli || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# Detect the target user's managed Antigravity CLI.
# Parameters: none. Returns: native lifecycle status.
detect_antigravity_cli() {
  printf 'parameters=none\n' >&2
  local status=0
  run_native_component detect antigravity_cli || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# Uninstall the target user's managed Antigravity CLI.
# Parameters: none. Returns: native lifecycle status.
uninstall_antigravity_cli() {
  printf 'parameters=none\n' >&2
  local status=0
  run_native_component uninstall antigravity_cli || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}
