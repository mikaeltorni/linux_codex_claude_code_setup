#!/usr/bin/env bash
# Shared-menu glue for the native delayed Claude/Cline timer owner.

# Read one variable from an env-style file without evaluating shell code.
# Parameters: file - env file to scan; name - variable name.
# Returns: the raw value on stdout, or nothing when the file/name is absent.
ccs_env_file_value() {
  local file="$1" name="$2" line key value
  printf 'file=%s, name=%s\n' "$file" "$name" >&2
  [[ -r "$file" ]] || return 1
  while IFS= read -r line; do
    key="${line%%=*}"
    value="${line#*=}"
    key="${key#export }"
    key="${key//[[:space:]]/}"
    value="${value//[[:space:]\"\']/}"
    if [[ "$key" == "$name" ]]; then
      printf '%s\n' "$value"
      return 0
    fi
  done < "$file"
  return 1
}

# Print a notice for every autoupdate variable that already exists in the user's
# system before the installer persists it into autoupdate.env.
# Parameters: none; TARGET_HOME identifies the target user's files.
# Returns: always zero; notices go to stderr.
ccs_notice_existing_autoupdate_env() {
  printf 'parameters=none\n' >&2
  local name file value systemd_line systemd_key
  local vars=(CCS_AUTOUPDATE_DELAY_HOURS CCS_AUTOUPDATE_ALLOW_NEWER CCS_AUTOUPDATE_CLAUDE CCS_AUTOUPDATE_CLINE CCS_AUTOUPDATE_ANTIGRAVITY CCS_AUTOUPDATE_OPENCODE CCS_AUTOUPDATE_VIBE)
  local files=("$TARGET_HOME/.bashrc" "$TARGET_HOME/.profile" "$TARGET_HOME/.zshrc" /etc/environment)
  for name in "${vars[@]}"; do
    if [[ -n "${!name+x}" ]]; then
      printf 'Notice: %s already exists in the current environment (%s) - the installer will keep it\n' "$name" "${!name}" >&2
    fi
    for file in "${files[@]}"; do
      if value="$(ccs_env_file_value "$file" "$name")"; then
        printf 'Notice: %s already exists in %s (%s) - the installer will keep it\n' "$name" "$file" "$value" >&2
      fi
    done
    if command -v systemctl >/dev/null 2>&1; then
      while IFS= read -r systemd_line; do
        systemd_key="${systemd_line%%=*}"
        if [[ "$systemd_key" == "$name" ]]; then
          printf 'Notice: %s already exists in the systemd user environment (%s) - the installer will keep it\n' "$name" "${systemd_line#*=}" >&2
        fi
      done < <(systemctl --user show-environment 2>/dev/null || true)
    fi
    if value="$(ccs_env_file_value "$TARGET_HOME/.config/linux_codex_claude_code_setup/autoupdate.env" "$name")"; then
      printf 'Notice: %s already exists in %s (%s) - the installer will overwrite it\n' "$name" "$TARGET_HOME/.config/linux_codex_claude_code_setup/autoupdate.env" "$value" >&2
    fi
  done
  printf '0\n' >&2
  return 0
}

# Install native agent-autoupdate.service and agent-autoupdate.timer.
# Parameters: none; target home, delay and Cline prefix come from the installer.
# Returns: native installation status; silent systemctl activation is best effort.
install_agent_autoupdate() {
  printf 'parameters=none\n' >&2
  local bin status=0 toggle toggles=()
  bin="$(generators_release_bin agent-autoupdate)" || return 1
  ccs_notice_existing_autoupdate_env
  for toggle in CCS_AUTOUPDATE_CLAUDE CCS_AUTOUPDATE_CLINE CCS_AUTOUPDATE_ANTIGRAVITY CCS_AUTOUPDATE_OPENCODE CCS_AUTOUPDATE_VIBE; do
    if [[ -n "${!toggle+x}" ]]; then toggles+=("$toggle=${!toggle}"); fi
  done
  run_as_target env "${toggles[@]}" CCS_AUTOUPDATE_DELAY_HOURS="${CCS_AUTOUPDATE_DELAY_HOURS:-24}" \
    CCS_AUTOUPDATE_ALLOW_NEWER="${CCS_AUTOUPDATE_ALLOW_NEWER:-0}" \
    CLINE_NPM_PREFIX="${CLINE_NPM_PREFIX:-$TARGET_HOME/.local/share/linux_codex_claude_code_setup/cline-npm}" \
    "$bin" install --home "$TARGET_HOME" || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# Detect the installed native user timer without invoking it.
# Parameters: none; TARGET_HOME identifies user unit files.
# Returns: native detection status.
detect_agent_autoupdate() {
  printf 'parameters=none\n' >&2
  local bin status=0
  bin="$(generators_release_bin agent-autoupdate)" || return 1
  run_as_target "$bin" detect --home "$TARGET_HOME" || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# Remove the native timer and owned assets while retaining installed CLIs.
# Parameters: none; TARGET_HOME identifies the target user's units and files.
# Returns: native uninstallation status.
uninstall_agent_autoupdate() {
  printf 'parameters=none\n' >&2
  local bin status=0
  bin="$(generators_release_bin agent-autoupdate)" || return 1
  run_as_target "$bin" uninstall --home "$TARGET_HOME" || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}
