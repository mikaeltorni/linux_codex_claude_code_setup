//! Skill/plugin link installation and managed filesystem placement.

use std::fs;
use std::path::{Path, PathBuf};
use super::defaults_args::{Tool, DISPATCH};
use super::defaults_text::{canonical, is_kebab, link_target, prompts_root_of, py_str};

/// Require the current manifest-free skill source layout.
/// Parameters: source_dir - converted source directory selector.
/// Returns: None for a supported current source layout, otherwise an error.
fn require_source_dir(source_dir: &str) -> Result<(), String> {
    eprintln!("source_dir={source_dir:?}");
    if source_dir != "skills" && source_dir != DISPATCH { return Err(format!("unsupported skill source directory: {}", py_str(source_dir))); }
    eprintln!("None"); Ok(())
}

/// Require an authoritative skill body before creating any runtime link or copy.
/// Parameters: source - converted source directory; label - diagnostic content label.
/// Returns: canonical source directory, or a missing-body error.
fn require_skill_source(source: &Path, label: &str) -> Result<PathBuf, String> {
    eprintln!("source={source:?}, label={label:?}");
    let result = canonical(source);
    if !result.join("SKILL.md").is_file() { return Err(format!("missing {label} source: {}", result.display())); }
    eprintln!("{result:?}"); Ok(result)
}

/// Require a kebab-case native content identifier without changing its acceptance.
/// Parameters: tool - diagnostic harness; noun - skill or plugin; name - converted content name.
/// Returns: None for an accepted identifier, otherwise its legacy diagnostic.
fn require_content_name(tool: &str, noun: &str, name: &str) -> Result<(), String> {
    eprintln!("tool={tool:?}, noun={noun:?}, name={name:?}");
    if !is_kebab(name) { return Err(format!("invalid {tool} {noun} name: {}", py_str(name))); }
    eprintln!("None"); Ok(())
}

/// Install a validated direct/dispatch skill into the selected Codex and Claude homes.
/// Parameters: home - target user; prompts_root - authoritative checkout; skill_name - invocation name; codex_home - optional selected account; source_dir - supported source layout.
/// Returns: None after installation, or a source/I/O failure.
pub(crate) fn install_direct(home: &Path, prompts_root: &Path, skill_name: &str, codex_home: Option<&Path>, source_dir: &str) -> Result<(), String> {
    eprintln!("home={home:?}, prompts_root={prompts_root:?}, skill_name={skill_name:?}, codex_home={codex_home:?}, source_dir={source_dir:?}");
    require_source_dir(source_dir)?;
    let codex_home = codex_home.map(Path::to_path_buf).unwrap_or_else(|| home.join(".codex"));
    let source_skill = require_skill_source(&prompts_root.join(source_dir).join(skill_name), "direct skill")?;
    let codex_skills = codex_home.join("skills");
    fs::create_dir_all(&codex_skills).map_err(|error| error.to_string())?;
    let codex_link = codex_skills.join(skill_name);
    replace_codex_link(&codex_link, &source_skill)?;
    if !codex_link.exists() { std::os::unix::fs::symlink(&source_skill, &codex_link).map_err(|error| error.to_string())?; }
    let claude_skill = home.join(".claude/skills").join(skill_name);
    remove_path(&claude_skill)?;
    copy_tree(&source_skill, &claude_skill)?;
    eprintln!("None"); Ok(())
}

/// Register a direct skill in the user-wide Codex skills directory.
/// Parameters: root - shared Codex skills directory; source - catalog skill directory; name - invocation name.
/// Returns: None for an installed link, otherwise a source, collision, or filesystem error.
pub(crate) fn install_shared_codex_skill(root: &Path, source: &Path, name: &str) -> Result<(), String> {
    eprintln!("root={root:?}, source={source:?}, name={name:?}");
    require_content_name("Codex", "skill", name)?;
    let source = require_skill_source(source, "Codex skill")?;
    place_managed_link(&root.join(name), &source, "Codex", "skill", true)?;
    eprintln!("None");
    Ok(())
}

/// Resolve a standard native-harness skill target and call the shared installation owner.
/// Parameters: tool - native harness; home - target user; source - authoritative skill directory; name - invocation name.
/// Returns: None after native linking, otherwise a validation/collision error.
pub(crate) fn install_skill(tool: Tool, home: &Path, source: &Path, name: &str) -> Result<(), String> {
    eprintln!("tool={tool:?}, home={home:?}, source={source:?}, name={name:?}");
    install_skill_at(tool, &tool.skill_dir(home,name), source, name)?;
    eprintln!("None"); Ok(())
}

/// Link a native skill at a converted standard or explicitly configured target.
/// Parameters: tool - native harness; target - fully converted target link; source - authoritative body directory; name - invocation name.
/// Returns: None after shared source/name/collision validation and linking.
pub(crate) fn install_skill_at(tool: Tool, target: &Path, source: &Path, name: &str) -> Result<(), String> {
    eprintln!("tool={tool:?}, target={target:?}, source={source:?}, name={name:?}");
    require_content_name(tool.label(), "skill", name)?;
    let source = require_skill_source(source, &format!("{} skill",tool.label()))?;
    place_managed_link(target, &source, tool.label(), "skill", matches!(tool, Tool::Cline | Tool::Cursor))?;
    eprintln!("None"); Ok(())
}

/// Resolve a standard native bundle target and call the shared linking owner.
/// Parameters: tool - native harness; home - target user; source - complete plugin directory; name - plugin identifier.
/// Returns: None after validation/linking, otherwise its source/collision error.
pub(crate) fn install_plugin(tool: Tool, home: &Path, source: &Path, name: &str) -> Result<(), String> {
    eprintln!("tool={tool:?}, home={home:?}, source={source:?}, name={name:?}");
    install_plugin_at(tool, &tool.plugin_dir(home,name), source, name)?;
    eprintln!("None"); Ok(())
}

/// Link a complete bundle at the converted standard or explicitly configured target.
/// Parameters: tool - native harness; target - complete bundle link path; source - complete plugin directory; name - plugin identifier.
/// Returns: None after shared identifier/source/collision validation and linking.
pub(crate) fn install_plugin_at(tool: Tool, target: &Path, source: &Path, name: &str) -> Result<(), String> {
    eprintln!("tool={tool:?}, target={target:?}, source={source:?}, name={name:?}");
    require_content_name(tool.label(), "plugin", name)?;
    let source = canonical(source);
    require_bundle_source(tool, &source)?;
    place_managed_link(target, &source, tool.label(), "plugin", false)?;
    eprintln!("None"); Ok(())
}

/// Accept an authoritative plugin bundle before creating a native link.
/// Parameters: tool - diagnostic harness; source - canonical plugin directory.
/// Returns: None when the current bundle has its required skills directory.
fn require_bundle_source(tool: Tool, source: &Path) -> Result<(), String> {
    eprintln!("tool={tool:?}, source={source:?}");
    if !source.join("skills").is_dir() { return Err(format!("missing {} plugin content: {}", tool.label(), source.display())); }
    eprintln!("None"); Ok(())
}

/// Link native content while preserving user-managed paths.
/// Parameters: target - native link path; source - canonical content directory; tool - harness label; noun - content label; same_root - whether replacements must share a checkout.
/// Returns: None for a current or installed link, otherwise a collision or filesystem error.
fn place_managed_link(target: &Path, source: &Path, tool: &str, noun: &str, same_root: bool) -> Result<(), String> {
    eprintln!("target={target:?}, source={source:?}, tool={tool:?}, noun={noun:?}, same_root={same_root}");
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    if target.is_symlink() {
        if link_target(target).as_deref() == Some(source) {
            eprintln!("None");
            return Ok(());
        }
        let old = link_target(target);
        let managed = if same_root {
            prompts_root_of(old.as_deref().unwrap_or(Path::new(""))).as_ref() == prompts_root_of(source).as_ref()
                && prompts_root_of(source).is_some()
        } else {
            old.as_deref().is_some_and(|path| path.ancestors().any(|parent| parent.file_name().and_then(|name| name.to_str()) == Some("programming_prompts")))
        };
        if managed {
            fs::remove_file(target).map_err(|error| error.to_string())?;
        } else {
            return Err(format!("refusing to replace unmanaged {tool} {noun} link: {}", target.display()));
        }
    } else if target.exists() {
        return Err(format!("refusing to replace unmanaged {tool} {noun}: {}", target.display()));
    }
    if !target.exists() {
        std::os::unix::fs::symlink(source, target).map_err(|error| error.to_string())?;
    }
    eprintln!("None");
    Ok(())
}

fn replace_codex_link(link: &Path, source: &Path) -> Result<(), String> {
    if link.is_symlink() || link.exists() {
        let same = link.is_symlink() && link_target(link).as_deref() == Some(canonical(source).as_path());
        if same {
            return Ok(());
        }
        if link.is_dir() && !link.is_symlink() {
            fs::remove_dir_all(link).map_err(|error| error.to_string())?;
        } else if link.symlink_metadata().is_ok() {
            fs::remove_file(link).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn remove_path(path: &Path) -> Result<(), String> {
    if path.is_dir() && !path.is_symlink() {
        fs::remove_dir_all(path).map_err(|error| error.to_string())
    } else if path.symlink_metadata().is_ok() {
        fs::remove_file(path).map_err(|error| error.to_string())
    } else {
        Ok(())
    }
}

fn copy_tree(source: &Path, dest: &Path) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|error| error.to_string())?;
    for entry in fs::read_dir(source).map_err(|error| error.to_string())?.flatten() {
        let from = entry.path();
        let to = dest.join(entry.file_name());
        if from.is_dir() && !from.is_symlink() {
            copy_tree(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}
