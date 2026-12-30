#!/usr/bin/env bash
# Component manifest for Codex, Claude Code, Cline, Grok, opencode, and prompt plugins.

ISC_REPO_NAME="linux_codex_claude_code_setup"
ISC_REPO_LABEL="Codex, Claude Code, Cline, Grok, and opencode setup"
ISC_PREFLIGHT="agent_cli_preflight"
ISC_PREFLIGHT_REQUIRED=1
ISC_POSTFLIGHT="configure_codex_reserve_switch"
ISC_COMPONENTS=(
  "codex_cli|Codex CLI|on|install_codex_cli|detect_codex_cli|uninstall_codex_cli|CLIs"
  "claude_code|Claude Code CLI|on|install_claude_code|detect_claude_code|uninstall_claude_code|CLIs"
  "cline_cli|Cline CLI|on|install_cline_cli|detect_cline_cli|uninstall_cline_cli|CLIs"
  "grok_cli|Grok CLI|on|install_grok_cli|detect_grok_cli|uninstall_grok_cli|CLIs"
  "qwen_cli|Local Codex (qwen) CLI|on|install_qwen_cli|detect_qwen_cli|uninstall_qwen_cli|CLIs"
  "openrouter_cli|OpenRouter Codex (openr) CLI|on|install_openrouter_cli|detect_openrouter_cli|uninstall_openrouter_cli|CLIs"
  "vibe_cli|Mistral Vibe CLI|on|install_vibe_cli|detect_vibe_cli|uninstall_vibe_cli|CLIs"
  "antigravity_cli|Google Antigravity CLI|on|install_antigravity_cli|detect_antigravity_cli|uninstall_antigravity_cli|CLIs"
  "opencode_cli|opencode CLI|on|install_opencode_cli|detect_opencode_cli|uninstall_opencode_cli|CLIs"
  "agent_autoupdate|Delayed Claude/Cline auto-update timer (24h supply-chain delay)|on|install_agent_autoupdate|detect_agent_autoupdate|uninstall_agent_autoupdate|Configuration"
  "codex_history_sync|codexsync cross-provider chat-history merge|on|install_codex_history_sync|detect_codex_history_sync|uninstall_codex_history_sync|Configuration"
  "codex_hook_trust|Skip Codex hook trust confirmation|off|install_hook_trust|detect_hook_trust|uninstall_hook_trust|Configuration"
  "agent_instances|Standalone Codex and Claude account instances|off|install_agent_instances|detect_agent_instances|uninstall_agent_instances|Configuration||configure_agent_instances|agent_instances_status|select_configure"
)

register_plugin_component() {
  local plugin="$1" skill="$2" label="$3" state="$4" function_name="install_plugin_${1//-/_}"
  eval "$function_name() { install_prompt_plugin '$plugin' '$skill'; }"
  ISC_COMPONENTS+=("plugin-$plugin|$label|$state|$function_name|||Plugins")
}

register_skill_component() {
  local plugin="$1" skill="$2" label="$3" state="$4" function_name="install_skill_${2//-/_}"
  eval "$function_name() { install_prompt_skill '$plugin' '$skill'; }"
  ISC_COMPONENTS+=("skill-$skill|$label|$state|$function_name|||Skills")
}

# Register an on-demand dispatch skill (programming_prompts dispatch-skills/).
# It installs into the same harness skill directories as a direct skill, but its
# body never lands in AGENTS.md/CLAUDE.md, so it only costs context when the user
# invokes it from the dispatch menu.
register_dispatch_skill_component() {
  local plugin="$1" skill="$2" label="$3" state="$4" function_name="install_dispatch_skill_${2//-/_}"
  eval "$function_name() { install_dispatch_skill '$plugin' '$skill'; }"
  ISC_COMPONENTS+=("dispatch-skill-$skill|$label|$state|$function_name|||Dispatch Skills")
}

# Group component rows by install type so each menu heading is rendered once.
# Preserve default.json ordering within each group.
PROMPT_COMPONENT_TEXT="$(prompt_component_rows)" || return 1
mapfile -t PROMPT_COMPONENT_ROWS <<< "$PROMPT_COMPONENT_TEXT"
for desired_kind in plugin skill dispatch-skill; do
  for row in "${PROMPT_COMPONENT_ROWS[@]}"; do
    IFS=$'\t' read -r plugin skill label state kind <<<"$row"
    [[ -z "$plugin" || "$kind" != "$desired_kind" ]] && continue
    case "$kind" in
      skill) register_skill_component "$plugin" "$skill" "$label" "$state" ;;
      dispatch-skill) register_dispatch_skill_component "$plugin" "$skill" "$label" "$state" ;;
      *) register_plugin_component "$plugin" "$skill" "$label" "$state" ;;
    esac
  done
done
