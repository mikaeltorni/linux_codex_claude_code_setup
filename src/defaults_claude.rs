//! Claude settings merges and legacy/migrated cleanup operations.

use serde_json::{Map, Value};
use std::fs;
use std::path::Path;
use super::defaults_catalog::text;
use super::defaults_json::{append_block, atomic_json, object_mut, read_object};
use super::defaults_text::{canonical, is_kebab, link_target};

pub(crate) fn merge_claude(settings_path: &Path, defaults: &Value, enabled: &[String], marketplace_dir: Option<&Path>) -> Result<(), String> {
    let mut settings = read_object(settings_path)?;
    let marketplace = defaults.get("marketplace").cloned().unwrap_or_else(|| Value::Object(Map::new()));
    let name = text(&marketplace, "name");
    let mut source = Map::new();
    if let Some(directory) = marketplace_dir {
        source.insert("source".to_string(), Value::String("directory".to_string()));
        source.insert("path".to_string(), Value::String(directory.display().to_string()));
    } else {
        source.insert("source".to_string(), Value::String("github".to_string()));
        source.insert("repo".to_string(), Value::String(text(&marketplace, "repository")));
    }
    let auto_update = marketplace.get("auto_update").and_then(Value::as_bool).unwrap_or(true);
    let mut entry = Map::new();
    entry.insert("source".to_string(), Value::Object(source));
    entry.insert("autoUpdate".to_string(), Value::Bool(auto_update));
    object_mut(&mut settings, "extraKnownMarketplaces")?.insert(name.clone(), Value::Object(entry));
    let enabled_plugins = object_mut(&mut settings, "enabledPlugins")?;
    for plugin in enabled {
        enabled_plugins.insert(format!("{plugin}@{name}"), Value::Bool(true));
    }
    atomic_json(settings_path, &Value::Object(settings))
}

pub(crate) fn hide_account(settings_path: &Path, hide: bool) -> Result<(), String> {
    let mut settings = read_object(settings_path)?;
    let mut env = match settings.get("env").cloned() {
        Some(Value::Object(env)) => env,
        _ => Map::new(),
    };
    if hide {
        env.insert("CLAUDE_CODE_HIDE_ACCOUNT_INFO".to_string(), Value::String("1".to_string()));
        settings.insert("env".to_string(), Value::Object(env));
    } else {
        env.shift_remove("CLAUDE_CODE_HIDE_ACCOUNT_INFO");
        if env.is_empty() {
            settings.shift_remove("env");
        } else {
            settings.insert("env".to_string(), Value::Object(env));
        }
    }
    atomic_json(settings_path, &Value::Object(settings))
}

pub(crate) fn merge_instructions(target: &Path, name: &str, body_path: &Path) -> Result<(), String> {
    let start = format!("<!-- programming-prompts:{name}:start -->");
    let end = format!("<!-- programming-prompts:{name}:end -->");
    let body = fs::read_to_string(body_path).map_err(|error| error.to_string())?;
    let block = format!("{start}\n{}\n{end}", body.trim());
    let current = if target.exists() { fs::read_to_string(target).map_err(|error| error.to_string())? } else { String::new() };
    let updated = if let Some(prefix_at) = current.find(&start) {
        if let Some(end_at) = current[prefix_at + start.len()..].find(&end) {
            let suffix_at = prefix_at + start.len() + end_at + end.len();
            format!("{}{block}{}", &current[..prefix_at], &current[suffix_at..])
        } else {
            append_block(&current, &block)
        }
    } else {
        append_block(&current, &block)
    };
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    fs::write(target, updated).map_err(|error| error.to_string())
}

pub(crate) fn cleanup_legacy(home: &Path, prompts_root: &Path, plugin_name: &str, skill_name: &str, codex_home: Option<&Path>) -> Result<(), String> {
    let codex_home = codex_home.map(Path::to_path_buf).unwrap_or_else(|| home.join(".codex"));
    let source_skill = prompts_root.join("plugins").join(plugin_name).join("skills").join(skill_name);
    let mut names = vec![skill_name.to_string()];
    if skill_name == "programming-guidelines" || skill_name == "general-programming-guidelines" {
        names.push("programming-guidelines".to_string());
        names.push("programming_guidelines".to_string());
    }
    names.dedup();
    let prompts_root = canonical(prompts_root);
    for name in names {
        let path = codex_home.join("skills").join(name);
        if !path.is_symlink() {
            continue;
        }
        if let Some(target) = link_target(&path) {
            if target.starts_with(&prompts_root) {
                fs::remove_file(&path).map_err(|error| error.to_string())?;
            }
        }
    }
    let claude_copy = home.join(".claude/skills").join(plugin_name);
    if !claude_copy.is_dir() || claude_copy.is_symlink() {
        return Ok(());
    }
    let manifest = claude_copy.join(".codex-plugin/plugin.json");
    let copied_plugin = fs::read_to_string(&manifest).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok()).and_then(|value| value.get("name").and_then(Value::as_str).map(|name| name == plugin_name)).unwrap_or(false);
    let entries = fs::read_dir(&claude_copy).map_err(|error| error.to_string())?.flatten().map(|entry| entry.file_name()).collect::<Vec<_>>();
    let direct = claude_copy.join("SKILL.md");
    let source_md = source_skill.join("SKILL.md");
    let copied_single = entries.len() == 1 && entries[0] == "SKILL.md" && direct.is_file() && source_md.is_file() && fs::read(&direct).ok() == fs::read(&source_md).ok();
    if copied_plugin || copied_single {
        fs::remove_dir_all(&claude_copy).map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub(crate) fn cleanup_migrated(home: &Path, prompts_root: &Path, plugin_name: &str, marketplace_name: &str) -> Result<(), String> {
    if !is_kebab(plugin_name) || !is_kebab(marketplace_name) {
        return Err("invalid migrated plugin or marketplace name".to_string());
    }
    let old_bundle = canonical(&prompts_root.join("plugins").join(plugin_name));
    for parent in [".cline/plugins", ".grok/plugins", ".config/opencode/plugins"] {
        let link = home.join(parent).join(plugin_name);
        if link.is_symlink() && link_target(&link).as_deref() == Some(old_bundle.as_path()) {
            fs::remove_file(&link).map_err(|error| error.to_string())?;
        }
    }
    let settings_path = home.join(".claude/settings.json");
    if settings_path.is_file() {
        let mut settings = read_object(&settings_path)?;
        let selector = format!("{plugin_name}@{marketplace_name}");
        if let Some(Value::Object(enabled)) = settings.get_mut("enabledPlugins") {
            if enabled.shift_remove(&selector).is_some() {
                atomic_json(&settings_path, &Value::Object(settings))?;
            }
        }
    }
    Ok(())
}
