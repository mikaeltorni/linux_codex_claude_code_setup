//! Validate prompt defaults and merge product settings without losing user data.
//!
//! Thin facade over the focused `defaults_*` sibling modules: every original
//! public name is re-exported here so every caller works unchanged.

// Keep native discovery diagnostics separate from unconditional CLI errors.
macro_rules! defaults_trace {
    ($($arg:tt)*) => {
        if std::env::var("MT_STACK_VERBOSE").as_deref() == Ok("1") {
            eprintln!($($arg)*);
        }
    };
}

#[path = "defaults_args.rs"]
mod defaults_args;
#[path = "defaults_catalog.rs"]
mod defaults_catalog;
#[path = "defaults_claude.rs"]
mod defaults_claude;
#[path = "defaults_config.rs"]
mod defaults_config;
#[path = "defaults_install.rs"]
mod defaults_install;
#[path = "defaults_json.rs"]
mod defaults_json;
#[path = "defaults_parse.rs"]
mod defaults_parse;
#[path = "defaults_run.rs"]
mod defaults_run;
#[path = "defaults_text.rs"]
mod defaults_text;

pub use defaults_args::{Command, DefaultsArgs, Tool};
pub use defaults_parse::parse_defaults_args;
pub use defaults_run::run_defaults;
pub(crate) use defaults_catalog::load_defaults;
pub(crate) use defaults_claude::hide_account;
pub(crate) use defaults_config::{merge_grok, merge_opencode, require_grok_config, require_opencode_config};
pub(crate) use defaults_install::{install_plugin_at, install_shared_codex_skill, install_skill_at};
pub(crate) use defaults_run::run_with_defaults;
