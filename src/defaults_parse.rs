//! Raw plugin-defaults token parsing into typed commands.

use std::path::PathBuf;
use super::defaults_args::{Command, DefaultsArgs, Tool};

/// Parse plugin-defaults arguments.
///
/// Parameters: args - command tokens excluding the program name.
/// Returns: converted defaults path and operation, or a usage error.
pub fn parse_defaults_args(args: &[String]) -> Result<DefaultsArgs, String> {
    defaults_trace!("args={args:?}");
    let mut defaults = PathBuf::from("default.json");
    let mut index = 0;
    if args.first().map(String::as_str) == Some("--defaults") {
        defaults = PathBuf::from(args.get(1).ok_or_else(|| "missing value for --defaults".to_string())?);
        index = 2;
    }
    let command = args.get(index).map(String::as_str).unwrap_or("");
    let rest = &args[index + if command.is_empty() { 0 } else { 1 }..];
    let command = match command {
        "list" if rest.is_empty() => Command::List,
        "validate" => Command::Validate { prompts_root: one_path(rest, "validate")? },
        "merge-claude" => parse_merge_claude(rest)?,
        "claude-hide-account" => parse_hide(rest)?,
        "merge-instructions" => parse_instructions(rest)?,
        "cleanup-legacy" => parse_cleanup_legacy(rest)?,
        "cleanup-migrated-plugin" => parse_cleanup_migrated(rest)?,
        "install-direct-skill" => parse_direct(rest)?,
        "install-cline-skill" => parse_skill(rest, Tool::Cline)?,
        "install-cursor-skill" => parse_skill(rest, Tool::Cursor)?,
        "install-grok-skill" => parse_skill(rest, Tool::Grok)?,
        "install-opencode-skill" => parse_skill(rest, Tool::Opencode)?,
        "install-cline-plugin" => parse_plugin(rest, Tool::Cline)?,
        "install-grok-plugin" => parse_plugin(rest, Tool::Grok)?,
        "install-opencode-plugin" => parse_plugin(rest, Tool::Opencode)?,
        "merge-opencode-config" => parse_opencode(rest)?,
        "merge-grok-config" => parse_grok(rest)?,
        _ => {
            return Err(
                "usage: plugin-defaults [--defaults PATH] {list,validate,merge-claude,claude-hide-account,merge-instructions,cleanup-legacy,cleanup-migrated-plugin,install-direct-skill,install-cline-skill,install-cursor-skill,install-grok-skill,install-opencode-skill,install-cline-plugin,install-grok-plugin,install-opencode-plugin,merge-opencode-config,merge-grok-config}"
                    .to_string(),
            )
        }
    };
    let result = DefaultsArgs { defaults, command };
    defaults_trace!("{result:?}");
    Ok(result)
}

fn one_path(args: &[String], command: &str) -> Result<PathBuf, String> {
    if args.len() != 1 {
        return Err(format!("{command} requires one path"));
    }
    Ok(PathBuf::from(&args[0]))
}

fn parse_merge_claude(args: &[String]) -> Result<Command, String> {
    let mut settings = None;
    let mut marketplace_dir = None;
    let mut plugins = Vec::new();
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--marketplace-dir" {
            marketplace_dir = Some(PathBuf::from(args.get(index + 1).ok_or_else(|| "missing value for --marketplace-dir".to_string())?));
            index += 2;
            continue;
        }
        if settings.is_none() {
            settings = Some(PathBuf::from(&args[index]));
        } else {
            plugins.push(args[index].clone());
        }
        index += 1;
    }
    if plugins.is_empty() {
        return Err("merge-claude requires at least one plugin".to_string());
    }
    Ok(Command::MergeClaude { settings: settings.ok_or_else(|| "merge-claude requires a settings path".to_string())?, marketplace_dir, plugins })
}

fn parse_hide(args: &[String]) -> Result<Command, String> {
    let mut settings = None;
    let mut hide = true;
    for arg in args {
        if arg == "--disable" {
            hide = false;
        } else if settings.is_none() {
            settings = Some(PathBuf::from(arg));
        } else {
            return Err(format!("unrecognized arguments: {arg}"));
        }
    }
    Ok(Command::HideAccount { settings: settings.ok_or_else(|| "claude-hide-account requires a settings path".to_string())?, hide })
}

fn parse_instructions(args: &[String]) -> Result<Command, String> {
    if args.len() != 3 {
        return Err("merge-instructions requires a target, name, and body".to_string());
    }
    Ok(Command::MergeInstructions { target: PathBuf::from(&args[0]), name: args[1].clone(), body: PathBuf::from(&args[2]) })
}

fn parse_cleanup_legacy(args: &[String]) -> Result<Command, String> {
    let mut position = Vec::new();
    let mut codex_home = None;
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--codex-home" {
            codex_home = Some(PathBuf::from(args.get(index + 1).ok_or_else(|| "missing value for --codex-home".to_string())?));
            index += 2;
        } else {
            position.push(args[index].clone());
            index += 1;
        }
    }
    if position.len() != 4 {
        return Err("cleanup-legacy requires home, prompts root, plugin, and skill".to_string());
    }
    Ok(Command::CleanupLegacy { home: PathBuf::from(&position[0]), prompts_root: PathBuf::from(&position[1]), plugin_name: position[2].clone(), skill_name: position[3].clone(), codex_home })
}

fn parse_cleanup_migrated(args: &[String]) -> Result<Command, String> {
    if args.len() != 4 {
        return Err("cleanup-migrated-plugin requires four arguments".to_string());
    }
    Ok(Command::CleanupMigrated { home: PathBuf::from(&args[0]), prompts_root: PathBuf::from(&args[1]), plugin_name: args[2].clone(), marketplace_name: args[3].clone() })
}

fn parse_direct(args: &[String]) -> Result<Command, String> {
    let mut position = Vec::new();
    let mut codex_home = None;
    let mut source_dir = "skills".to_string();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--codex-home" => {
                codex_home = Some(PathBuf::from(args.get(index + 1).ok_or_else(|| "missing value for --codex-home".to_string())?));
                index += 2;
            }
            "--source-dir" => {
                source_dir = args.get(index + 1).ok_or_else(|| "missing value for --source-dir".to_string())?.clone();
                index += 2;
            }
            _ => {
                position.push(args[index].clone());
                index += 1;
            }
        }
    }
    if position.len() != 4 {
        return Err("install-direct-skill requires home, prompts root, prompt, and skill".to_string());
    }
    Ok(Command::InstallDirect { home: PathBuf::from(&position[0]), prompts_root: PathBuf::from(&position[1]), skill_name: position[3].clone(), codex_home, source_dir })
}

fn parse_skill(args: &[String], tool: Tool) -> Result<Command, String> {
    if args.len() != 3 {
        return Err("skill install requires home, source, and name".to_string());
    }
    Ok(Command::InstallSkill { tool, home: PathBuf::from(&args[0]), source: PathBuf::from(&args[1]), name: args[2].clone() })
}

fn parse_plugin(args: &[String], tool: Tool) -> Result<Command, String> {
    if args.len() != 3 {
        return Err("plugin install requires home, source, and name".to_string());
    }
    Ok(Command::InstallPlugin { tool, home: PathBuf::from(&args[0]), source: PathBuf::from(&args[1]), name: args[2].clone() })
}

fn parse_opencode(args: &[String]) -> Result<Command, String> {
    if args.len() != 3 {
        return Err("merge-opencode-config requires a target, model, and variant".to_string());
    }
    Ok(Command::MergeOpencode { target: PathBuf::from(&args[0]), model: args[1].clone(), variant: args[2].clone() })
}

fn parse_grok(args: &[String]) -> Result<Command, String> {
    if args.len() != 5 {
        return Err("merge-grok-config requires a target, name, model, base URL, and env key".to_string());
    }
    Ok(Command::MergeGrok { target: PathBuf::from(&args[0]), name: args[1].clone(), model_id: args[2].clone(), base_url: args[3].clone(), env_key: args[4].clone() })
}
