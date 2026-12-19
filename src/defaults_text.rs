//! Text, path, and name-normalization helpers shared by the defaults operations.

use std::fs;
use std::path::{Path, PathBuf};

pub(crate) fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

pub(crate) fn link_target(path: &Path) -> Option<PathBuf> {
    let raw = fs::read_link(path).ok()?;
    let joined = if raw.is_absolute() { raw } else { path.parent()?.join(raw) };
    Some(joined.canonicalize().unwrap_or(joined))
}

pub(crate) fn prompts_root_of(path: &Path) -> Option<PathBuf> {
    path.ancestors().find(|parent| parent.file_name().and_then(|name| name.to_str()) == Some("programming_prompts")).map(Path::to_path_buf)
}

pub(crate) fn is_kebab(text: &str) -> bool {
    let mut parts = text.split('-');
    match parts.next() {
        Some(part) if !part.is_empty() && part.chars().all(is_kebab_char) => {}
        _ => return false,
    }
    parts.all(|part| !part.is_empty() && part.chars().all(is_kebab_char))
}

fn is_kebab_char(ch: char) -> bool {
    ch.is_ascii_lowercase() || ch.is_ascii_digit()
}

pub(crate) fn is_env_key(text: &str) -> bool {
    let mut chars = text.chars();
    match chars.next() {
        Some(ch) if ch.is_ascii_uppercase() => chars.all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_'),
        _ => false,
    }
}

pub(crate) fn py_str(text: &str) -> String {
    if text.contains('\'') {
        format!("\"{text}\"")
    } else {
        format!("'{text}'")
    }
}
