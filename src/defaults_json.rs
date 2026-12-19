//! Atomic and public JSON settings readers/writers shared by the defaults operations.

use serde_json::{Map, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

pub(crate) fn read_object(path: &Path) -> Result<Map<String, Value>, String> {
    if !path.exists() {
        return Ok(Map::new());
    }
    match serde_json::from_str(&fs::read_to_string(path).map_err(|error| error.to_string())?) {
        Ok(Value::Object(value)) => Ok(value),
        Ok(_) => Ok(Map::new()),
        Err(error) => Err(error.to_string()),
    }
}

pub(crate) fn read_object_allow_empty(path: &Path) -> Result<Map<String, Value>, String> {
    if !path.exists() {
        return Ok(Map::new());
    }
    let raw = fs::read_to_string(path).map_err(|error| error.to_string())?;
    if raw.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str(&raw) {
        Ok(Value::Object(value)) => Ok(value),
        Ok(_) => Ok(Map::new()),
        Err(error) => Err(error.to_string()),
    }
}

pub(crate) fn object_mut<'a>(settings: &'a mut Map<String, Value>, key: &str) -> Result<&'a mut Map<String, Value>, String> {
    if !matches!(settings.get(key), Some(Value::Object(_))) {
        settings.insert(key.to_string(), Value::Object(Map::new()));
    }
    match settings.get_mut(key) {
        Some(Value::Object(value)) => Ok(value),
        _ => Err(format!("{key} is not an object")),
    }
}

pub(crate) fn atomic_json(path: &Path, value: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let temporary = path.with_file_name(format!(".{}", path.file_name().and_then(|name| name.to_str()).unwrap_or("settings.json.tmp")));
    fs::write(&temporary, crate::python_json::dumps(value, true)).map_err(|error| error.to_string())?;
    let mut permissions = fs::metadata(&temporary).map_err(|error| error.to_string())?.permissions();
    permissions.set_mode(0o600);
    fs::set_permissions(&temporary, permissions).map_err(|error| error.to_string())?;
    fs::rename(&temporary, path).map_err(|error| error.to_string())
}

pub(crate) fn write_public_json(path: &Path, value: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    fs::write(path, crate::python_json::dumps(value, true)).map_err(|error| error.to_string())
}

pub(crate) fn append_block(current: &str, block: &str) -> String {
    if current.trim().is_empty() {
        format!("{block}\n")
    } else {
        format!("{}\n\n{block}\n", current.trim_end())
    }
}
