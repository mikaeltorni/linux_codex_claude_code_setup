//! Typed plugin-defaults arguments: shared catalog selector, subcommands, and native tools.

use std::path::{Path, PathBuf};

pub(crate) const DISPATCH: &str = "dispatch-skills";

/// One plugin-defaults invocation.
#[derive(Debug)]
pub struct DefaultsArgs {
    /// Committed defaults document.
    pub defaults: PathBuf,
    /// Subcommand and its operands.
    pub command: Command,
}

/// Subcommands accepted by `plugin-defaults`.
#[derive(Debug)]
pub enum Command {
    /// Print the catalog as tab-separated rows.
    List,
    /// Check the prompts checkout against the catalog.
    Validate { prompts_root: PathBuf },
    /// Merge Claude marketplace and plugin selections.
    MergeClaude {
        settings: PathBuf,
        marketplace_dir: Option<PathBuf>,
        plugins: Vec<String>,
    },
    /// Set or clear the Claude hide-account environment value.
    HideAccount { settings: PathBuf, hide: bool },
    /// Insert a managed instructions block.
    MergeInstructions { target: PathBuf, name: String, body: PathBuf },
    /// Remove legacy skill links and matching Claude copies.
    CleanupLegacy {
        home: PathBuf,
        prompts_root: PathBuf,
        plugin_name: String,
        skill_name: String,
        codex_home: Option<PathBuf>,
    },
    /// Remove a migrated plugin's links and Claude selection.
    CleanupMigrated {
        home: PathBuf,
        prompts_root: PathBuf,
        plugin_name: String,
        marketplace_name: String,
    },
    /// Install a direct skill into Codex and Claude.
    InstallDirect {
        home: PathBuf,
        prompts_root: PathBuf,
        skill_name: String,
        codex_home: Option<PathBuf>,
        source_dir: String,
    },
    /// Link a native skill for Cline, Cursor, Grok, or opencode.
    InstallSkill { tool: Tool, home: PathBuf, source: PathBuf, name: String },
    /// Link a plugin bundle for Cline, Grok, or opencode.
    InstallPlugin { tool: Tool, home: PathBuf, source: PathBuf, name: String },
    /// Merge an opencode model and variant.
    MergeOpencode { target: PathBuf, model: String, variant: String },
    /// Merge a Grok model block.
    MergeGrok {
        target: PathBuf,
        name: String,
        model_id: String,
        base_url: String,
        env_key: String,
    },
}

/// Native tool whose skill directory this command updates.
#[derive(Clone, Copy, Debug)]
pub enum Tool {
    /// Cline's `~/.cline` tree.
    Cline,
    /// Cursor's `~/.cursor` tree.
    Cursor,
    /// Grok's `~/.grok` tree.
    Grok,
    /// opencode's `~/.config/opencode` tree.
    Opencode,
}

impl Tool {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Tool::Cline => "Cline",
            Tool::Cursor => "Cursor",
            Tool::Grok => "Grok",
            Tool::Opencode => "opencode",
        }
    }

    pub(crate) fn skill_dir(self, home: &Path, name: &str) -> PathBuf {
        match self {
            Tool::Cline => home.join(".cline/skills").join(name),
            Tool::Cursor => home.join(".cursor/skills").join(name),
            Tool::Grok => home.join(".grok/skills").join(name),
            Tool::Opencode => home.join(".config/opencode/skills").join(name),
        }
    }

    pub(crate) fn plugin_dir(self, home: &Path, name: &str) -> PathBuf {
        match self {
            Tool::Cline => home.join(".cline/plugins").join(name),
            Tool::Cursor => home.join(".cursor/plugins").join(name),
            Tool::Grok => home.join(".grok/plugins").join(name),
            Tool::Opencode => home.join(".config/opencode/plugins").join(name),
        }
    }
}
