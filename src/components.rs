//! Typed lifecycle interface for optional native CLI installation.

use crate::instances::require_home;
use std::path::{Path, PathBuf};

pub const USAGE: &str =
    "setup-component {install|detect|uninstall} {claude_code|cline_cli|grok_cli|opencode_cli|vibe_cli|antigravity_cli} [--home PATH]";

#[derive(Debug, Clone, Copy)]
pub enum Action {
    Install,
    Detect,
    Uninstall,
}
#[derive(Debug, Clone, Copy)]
pub enum Vendor {
    Cline,
    Grok,
    Opencode,
    Vibe,
    Antigravity,
}
#[derive(Debug, Clone, Copy)]
pub enum Component {
    Claude,
    Vendor(Vendor),
}
#[derive(Debug)]
pub struct Args {
    pub action: Action,
    pub component: Component,
    pub home: PathBuf,
}

/// Convert lifecycle syntax and path operands before routing.
/// Parameters: tokens - raw public arguments; home - default target user's home.
/// Returns: typed lifecycle request or a syntax error.
pub fn parse(tokens: &[String], home: PathBuf) -> Result<Args, String> {
    eprintln!("tokens={tokens:?}, home={home:?}");
    let mut args = Args {
        action: match tokens.first().map(String::as_str) {
            Some("install") => Action::Install,
            Some("detect") => Action::Detect,
            Some("uninstall") => Action::Uninstall,
            _ => return Err(USAGE.into()),
        },
        component: match tokens.get(1).map(String::as_str) {
            Some("claude_code") => Component::Claude,
            Some("cline_cli") => Component::Vendor(Vendor::Cline),
            Some("grok_cli") => Component::Vendor(Vendor::Grok),
            Some("opencode_cli") => Component::Vendor(Vendor::Opencode),
            Some("vibe_cli") => Component::Vendor(Vendor::Vibe),
            Some("antigravity_cli") => Component::Vendor(Vendor::Antigravity),
            _ => return Err(USAGE.into()),
        },
        home,
    };
    let mut tail = tokens[2..].iter();
    while let Some(token) = tail.next() {
        match token.as_str() {
            "--home" => args.home = PathBuf::from(tail.next().ok_or(USAGE)?),
            _ => return Err(USAGE.into()),
        }
    }
    eprintln!("{args:?}");
    Ok(args)
}

/// Validate target resources and delegate exactly one lifecycle operation.
/// Parameters: args - completely parsed lifecycle request.
/// Returns: true for successful installation/removal or an installed detection.
pub fn execute(args: &Args) -> Result<bool, String> {
    eprintln!("args={args:?}");
    require_home(&args.home)?;
    let result = match args.component {
        Component::Claude => execute_claude(args.action, &args.home)?,
        Component::Vendor(vendor) => execute_vendor(args.action, vendor, &args.home)?,
    };
    eprintln!("{result:?}");
    Ok(result)
}

/// Run one Claude Code lifecycle operation.
/// Parameters: action - lifecycle operation; home - validated target home.
/// Returns: true for successful installation/removal or an installed detection.
fn execute_claude(action: Action, home: &Path) -> Result<bool, String> {
    eprintln!("action={action:?}, home={home:?}");
    let result = match action {
        Action::Detect => crate::claude::detect(home),
        Action::Install => {
            crate::claude::install(home)?;
            crate::claude::hide_account_info(home)?;
            true
        }
        Action::Uninstall => {
            crate::claude::uninstall(home)?;
            true
        }
    };
    eprintln!("{result}");
    Ok(result)
}

/// Run one optional vendor lifecycle operation with its environment settings.
/// Parameters: action - operation; vendor - selected CLI; home - validated target home.
/// Returns: true for successful installation/removal or an installed detection.
fn execute_vendor(action: Action, vendor: Vendor, home: &Path) -> Result<bool, String> {
    eprintln!("action={action:?}, vendor={vendor:?}, home={home:?}");
    let settings = crate::vendors::Settings::load(vendor, home);
    let result = match action {
        Action::Detect => crate::vendors::detect(&settings),
        Action::Install => {
            crate::vendors::install(&settings)?;
            true
        }
        Action::Uninstall => {
            crate::vendors::uninstall(&settings)?;
            true
        }
    };
    eprintln!("{result}");
    Ok(result)
}
