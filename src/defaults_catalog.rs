//! Shared prompt-catalog loading, validation, listing, and diff helpers.

use serde_json::{Map, Value};
use std::fs;
use std::io;
use std::path::Path;
use super::defaults_args::DISPATCH;
use super::defaults_text::{is_kebab, py_str};

/// Parse and validate the shared prompt catalog before any installation effects.
/// Parameters: path - committed or explicitly selected defaults document.
/// Returns: validated marketplace metadata and prompt entries.
pub(crate) fn load_defaults(path: &Path) -> Result<Value, String> {
    defaults_trace!("path={path:?}");
    let data: Value = serde_json::from_str(&fs::read_to_string(path).map_err(|error| error.to_string())?)
        .map_err(|error| error.to_string())?;
    let marketplace = data.get("marketplace").cloned().unwrap_or_else(|| Value::Object(Map::new()));
    let name = marketplace.get("name").and_then(Value::as_str).unwrap_or("");
    if !is_kebab(name) {
        return Err("marketplace.name must be lower-case kebab-case".to_string());
    }
    let repository = marketplace.get("repository").and_then(Value::as_str).unwrap_or("");
    if !repository.contains('/') {
        return Err("marketplace.repository must use owner/repository form".to_string());
    }
    let mut seen = Vec::new();
    for entry in data.get("plugins").and_then(Value::as_array).into_iter().flatten() {
        let plugin = entry.get("plugin").and_then(Value::as_str).unwrap_or("");
        if !is_kebab(plugin) || seen.iter().any(|name| name == plugin) {
            return Err(format!("invalid or duplicate plugin name: {}", py_str(plugin)));
        }
        let skill = entry.get("skill").and_then(Value::as_str).unwrap_or("");
        if !is_kebab(skill) {
            return Err(format!("invalid skill name for plugin {}", py_str(plugin)));
        }
        if !entry.get("default").and_then(Value::as_bool).is_some() {
            return Err(format!("default must be Boolean for plugin {}", py_str(plugin)));
        }
        let kind = entry.get("kind").and_then(Value::as_str).unwrap_or("plugin");
        if !matches!(kind, "plugin" | "skill" | "dispatch-skill") {
            return Err(format!("invalid prompt kind for {}", py_str(plugin)));
        }
        seen.push(plugin.to_string());
    }
    defaults_trace!("{data:?}");
    Ok(data)
}

pub(crate) fn list_rows(defaults: &Value) -> String {
    let mut out = String::new();
    for entry in plugins(defaults) {
        let state = if entry.get("default").and_then(Value::as_bool) == Some(true) { "on" } else { "off" };
        let kind = entry.get("kind").and_then(Value::as_str).unwrap_or("plugin");
        out.push_str(&format!(
            "{}\t{}\t{}\t{state}\t{kind}\n",
            text(entry, "plugin"),
            text(entry, "skill"),
            text(entry, "label")
        ));
    }
    out
}

pub(crate) fn validate_sources(defaults: &Value, prompts_root: &Path) -> Result<(), String> {
    let entries = plugins(defaults);
    let plugin_entries: Vec<&Value> = entries.iter().copied().filter(|entry| kind(entry) == "plugin").collect();
    let skill_entries: Vec<&Value> = entries.iter().copied().filter(|entry| kind(entry) == "skill").collect();
    let dispatch_entries: Vec<&Value> = entries.iter().copied().filter(|entry| kind(entry) == "dispatch-skill").collect();
    let configured: Vec<String> = plugin_entries.iter().map(|entry| text(entry, "plugin")).collect();
    let mut discovered = Vec::new();
    if let Ok(found) = glob_plugin_names(prompts_root) {
        discovered = found;
    }
    let missing = difference(&discovered, &configured);
    let stale = difference(&configured, &discovered);
    if !missing.is_empty() || !stale.is_empty() {
        return Err(format!(
            "default/plugin mismatch; missing={}, stale={}",
            py_list(&missing),
            py_list(&stale)
        ));
    }
    for entry in plugin_entries {
        let skill = prompts_root.join("plugins").join(text(entry, "plugin")).join("skills").join(text(entry, "skill")).join("SKILL.md");
        if !skill.is_file() {
            return Err(format!("missing configured skill: {}", skill.display()));
        }
    }
    for entry in skill_entries {
        let skill = prompts_root.join("skills").join(text(entry, "skill")).join("SKILL.md");
        if !skill.is_file() {
            return Err(format!("missing configured direct skill: {}", skill.display()));
        }
    }
    for entry in dispatch_entries {
        let skill = prompts_root.join(DISPATCH).join(text(entry, "skill")).join("SKILL.md");
        if !skill.is_file() {
            return Err(format!("missing configured dispatch skill: {}", skill.display()));
        }
    }
    Ok(())
}

fn plugins(defaults: &Value) -> Vec<&Value> {
    defaults.get("plugins").and_then(Value::as_array).map(|items| items.iter().collect()).unwrap_or_default()
}

fn kind(entry: &Value) -> &str {
    entry.get("kind").and_then(Value::as_str).unwrap_or("plugin")
}

pub(crate) fn text(entry: &Value, key: &str) -> String {
    entry.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

fn glob_plugin_names(prompts_root: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    let plugins = prompts_root.join("plugins");
    if !plugins.is_dir() {
        return Ok(names);
    }
    for entry in fs::read_dir(plugins)? {
        let entry = entry?;
        if entry.path().join(".codex-plugin/plugin.json").is_file() {
            if let Some(name) = entry.file_name().to_str() {
                names.push(name.to_string());
            }
        }
    }
    names.sort();
    Ok(names)
}

fn difference(left: &[String], right: &[String]) -> Vec<String> {
    let mut values = left.iter().filter(|item| !right.iter().any(|other| other == *item)).cloned().collect::<Vec<_>>();
    values.sort();
    values
}

fn py_list(items: &[String]) -> String {
    format!("[{}]", items.iter().map(|item| py_str(item)).collect::<Vec<_>>().join(", "))
}
