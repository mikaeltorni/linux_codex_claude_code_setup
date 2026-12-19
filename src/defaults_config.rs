//! opencode and Grok configuration validators and merges.

use serde_json::{Map, Value};
use std::fs;
use std::path::Path;
use super::defaults_json::{append_block, object_mut, read_object_allow_empty, write_public_json};
use super::defaults_text::{is_env_key, is_kebab, py_str};

/// Accept the shared opencode model and reasoning-variant contract.
/// Parameters: model - provider/model slug; variant - default, high or max.
/// Returns: None on acceptance, or a configuration error.
pub(crate) fn require_opencode_config(model: &str, variant: &str) -> Result<(), String> {
    eprintln!("model={model:?}, variant={variant:?}");
    if !model.contains('/') {
        return Err(format!("opencode model must be provider/model form: {}", py_str(model)));
    }
    if !matches!(variant, "default" | "high" | "max") {
        return Err(format!("invalid opencode variant: {}", py_str(variant)));
    }
    eprintln!("None");
    Ok(())
}

/// Merge opencode model defaults while preserving unrelated user keys.
/// Parameters: target - user JSON settings; model - provider/model slug; variant - default, high or max.
/// Returns: None after a successful write, or a configuration/I/O error.
pub(crate) fn merge_opencode(target: &Path, model: &str, variant: &str) -> Result<(), String> {
    eprintln!("target={target:?}, model={model:?}, variant={variant:?}");
    require_opencode_config(model, variant)?;
    let mut config = read_object_allow_empty(target)?;
    if !config.contains_key("$schema") {
        config.insert("$schema".to_string(), Value::String("https://opencode.ai/config.json".to_string()));
    }
    config.insert("model".to_string(), Value::String(model.to_string()));
    config.insert("permission".to_string(), Value::String("allow".to_string()));
    let agents = object_mut(&mut config, "agent")?;
    for name in ["build", "plan"] {
        let agent = match agents.get_mut(name) {
            Some(Value::Object(agent)) => agent,
            _ => {
                agents.insert(name.to_string(), Value::Object(Map::new()));
                agents.get_mut(name).and_then(Value::as_object_mut).expect("agent object")
            }
        };
        agent.insert("model".to_string(), Value::String(model.to_string()));
        if variant == "default" {
            agent.shift_remove("variant");
        } else {
            agent.insert("variant".to_string(), Value::String(variant.to_string()));
        }
    }
    write_public_json(target, &Value::Object(config))?;
    eprintln!("None");
    Ok(())
}

/// Accept Grok identifiers without reading an API-key value.
/// Parameters: name - kebab-case model name; env_key - API-key environment-variable name.
/// Returns: None on acceptance, or a configuration error.
pub(crate) fn require_grok_config(name: &str, env_key: &str) -> Result<(), String> {
    eprintln!("name={name:?}, env_key={env_key:?}");
    if !is_kebab(name) || !is_env_key(env_key) {
        return Err("invalid Grok model name or API-key environment variable".to_string());
    }
    eprintln!("None");
    Ok(())
}

/// Merge one managed Grok model block without dropping existing settings.
/// Parameters: target - user TOML path; name - model label; model_id - provider id; base_url - endpoint; env_key - credential variable name only.
/// Returns: None after writing the block, or a configuration/I/O error.
pub(crate) fn merge_grok(target: &Path, name: &str, model_id: &str, base_url: &str, env_key: &str) -> Result<(), String> {
    eprintln!("target={target:?}, name={name:?}, model_id={model_id:?}, base_url={base_url:?}, env_key={env_key:?}");
    require_grok_config(name, env_key)?;
    let start = "# BEGIN linux_codex_claude_code_setup Grok model";
    let end = "# END linux_codex_claude_code_setup Grok model";
    let block = format!(
        "{start}\n[model.{name}]\nmodel = {}\nbase_url = {}\nname = {}\nenv_key = {}\n\n[models]\ndefault = {}\n{end}",
        serde_json::to_string(model_id).unwrap_or_default(),
        serde_json::to_string(base_url).unwrap_or_default(),
        serde_json::to_string(name).unwrap_or_default(),
        serde_json::to_string(env_key).unwrap_or_default(),
        serde_json::to_string(name).unwrap_or_default()
    );
    let current = if target.exists() { fs::read_to_string(target).map_err(|error| error.to_string())? } else { String::new() };
    let updated = if current.contains(start) && current.contains(end) {
        let prefix_at = current.find(start).unwrap_or(0);
        let end_at = current[prefix_at + start.len()..].find(end).map(|at| prefix_at + start.len() + at + end.len());
        match end_at {
            Some(suffix_at) => format!("{}{block}{}", &current[..prefix_at], &current[suffix_at..]),
            None => append_block(&current, &block),
        }
    } else {
        append_block(&current, &block)
    };
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    fs::write(target, updated).map_err(|error| error.to_string())?;
    eprintln!("None");
    Ok(())
}
