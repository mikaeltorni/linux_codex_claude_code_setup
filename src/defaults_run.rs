//! Public dispatch that loads the catalog once and routes one typed operation.

use serde_json::Value;
use super::defaults_args::{Command, DefaultsArgs};
use super::defaults_catalog::{list_rows, load_defaults, validate_sources};
use super::defaults_claude::{cleanup_legacy, cleanup_migrated, hide_account, merge_claude, merge_instructions};
use super::defaults_config::{merge_grok, merge_opencode};
use super::defaults_install::{install_direct, install_plugin, install_skill};

/// Run the parsed plugin-defaults command.
///
/// List returns tab-separated catalog rows. Other commands return an empty string.
/// Load configuration once and execute one converted defaults command.
/// Parameters: args - parsed defaults path and command operands.
/// Returns: command output, or a configuration/operation failure.
pub fn run_defaults(args: &DefaultsArgs) -> Result<String, String> {
    defaults_trace!("args={args:?}");
    let defaults = load_defaults(&args.defaults)?;
    let result = run_with_defaults(&args.command, &defaults)?;
    defaults_trace!("{result:?}"); Ok(result)
}

/// Execute a typed defaults operation with an already validated catalog.
/// Parameters: command - converted operation operands; defaults - validated shared catalog.
/// Returns: operation output or its error.
pub(crate) fn run_with_defaults(command: &Command, defaults: &Value) -> Result<String, String> {
    defaults_trace!("command={command:?}, defaults={defaults:?}");
    let result: Result<String, String> = match command {
        Command::List => Ok(list_rows(defaults)),
        Command::Validate { prompts_root } => {
            validate_sources(defaults, prompts_root)?;
            Ok(String::new())
        }
        Command::MergeClaude { settings, marketplace_dir, plugins } => {
            merge_claude(settings, defaults, plugins, marketplace_dir.as_deref())?;
            Ok(String::new())
        }
        Command::HideAccount { settings, hide } => {
            hide_account(settings, *hide)?;
            Ok(String::new())
        }
        Command::MergeInstructions { target, name, body } => {
            merge_instructions(target, name, body)?;
            Ok(String::new())
        }
        Command::CleanupLegacy { home, prompts_root, plugin_name, skill_name, codex_home } => {
            cleanup_legacy(home, prompts_root, plugin_name, skill_name, codex_home.as_deref())?;
            Ok(String::new())
        }
        Command::CleanupMigrated { home, prompts_root, plugin_name, marketplace_name } => {
            cleanup_migrated(home, prompts_root, plugin_name, marketplace_name)?;
            Ok(String::new())
        }
        Command::InstallDirect { home, prompts_root, skill_name, codex_home, source_dir } => {
            install_direct(home, prompts_root, skill_name, codex_home.as_deref(), source_dir)?;
            Ok(String::new())
        }
        Command::InstallSkill { tool, home, source, name } => {
            install_skill(*tool, home, source, name)?;
            Ok(String::new())
        }
        Command::InstallPlugin { tool, home, source, name } => {
            install_plugin(*tool, home, source, name)?;
            Ok(String::new())
        }
        Command::MergeOpencode { target, model, variant } => {
            merge_opencode(target, model, variant)?;
            Ok(String::new())
        }
        Command::MergeGrok { target, name, model_id, base_url, env_key } => {
            merge_grok(target, name, model_id, base_url, env_key)?;
            Ok(String::new())
        }
    };
    let result = result?;
    defaults_trace!("{result:?}");
    Ok(result)
}
