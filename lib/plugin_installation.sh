#!/usr/bin/env bash
# Shared-installer compatibility; prompt behavior belongs to native Rust owners.
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
source "$(dirname "${BASH_SOURCE[0]}")/setup_generators.sh"

# Resolve target-owned CLIs without borrowing a command from another user's PATH.
# Parameters: command_name - codex or claude.
# Returns: selected target executable path on stdout.
resolve_target_binary() {
  printf 'command_name=%s\n' "$1" >&2
  local result="$TARGET_HOME/.local/bin/$1"
  if [[ "$1" == codex && -x "$TARGET_HOME/.local/share/linux_codex_claude_code_setup/npm/bin/codex" ]]; then
    result="$TARGET_HOME/.local/share/linux_codex_claude_code_setup/npm/bin/codex"
  fi
  printf '%s\n' "$result"
}

# Invoke the native prompt owner with complete converted target/source settings.
# Parameters: action and operands - public setup-prompts tokens.
# Returns: native status and query output, preserving nonzero failures.
run_prompt_owner() {
  printf 'arguments=%s\n' "$*" >&2
  local bin codex_bin claude_bin status=0
  bin="$(generators_release_bin setup-prompts)" || return 1
  codex_bin="$(resolve_target_binary codex)" || return 1
  claude_bin="$(resolve_target_binary claude)" || return 1
  local -a prompt_runner=()
  if declare -F run_as_target >/dev/null 2>&1; then prompt_runner=(run_as_target); fi
  "${prompt_runner[@]}" env CCS_PROGRAMMING_PROMPTS_REPOSITORY="${CCS_PROGRAMMING_PROMPTS_REPOSITORY:-}" CCS_SETUP_SOURCE_DIR="$SCRIPT_DIR" CODEX_HOMES="${CODEX_HOMES:-}" \
    "$bin" "$@" --home "$TARGET_HOME" \
    --defaults "${CCS_PROMPT_DEFAULTS_FILE:-$SCRIPT_DIR/default.json}" \
    --prompts-root "${PROGRAMMING_PROMPTS_DIR:-$TARGET_HOME/projects/programming_prompts}" \
    --marketplace-dir "${PROGRAMMING_PROMPTS_MARKETPLACE_DIR:-$TARGET_HOME/.local/share/linux_codex_claude_code_setup/programming-prompts-marketplace}" \
    --opencode-config "${OPENCODE_CONFIG_HOME:-$TARGET_HOME/.config/opencode}" \
    --codex "$codex_bin" --claude "$claude_bin" || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# Install the converted catalog selection through the native multi-harness owner.
# Parameters: plugin - prompt identifier; skill - invocation name.
# Returns: native install status; failures propagate.
install_prompt_plugin() {
  printf 'plugin=%s, skill=%s\n' "$1" "$2" >&2
  local status=0
  run_prompt_owner install-plugin "$@" || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# Install the converted catalog selection through the native multi-harness owner.
# Parameters: plugin - prompt identifier; skill - invocation name.
# Returns: native install status; failures propagate.
install_prompt_skill() {
  printf 'plugin=%s, skill=%s\n' "$1" "$2" >&2
  local status=0
  run_prompt_owner install-skill "$@" || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# Install the converted catalog selection through the native multi-harness owner.
# Parameters: plugin - prompt identifier; skill - invocation name.
# Returns: native install status; failures propagate.
install_dispatch_skill() {
  printf 'plugin=%s, skill=%s\n' "$1" "$2" >&2
  local status=0
  run_prompt_owner install-dispatch "$@" || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}
