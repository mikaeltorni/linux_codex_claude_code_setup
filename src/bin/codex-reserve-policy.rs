//! Public entry for the installer-owned Codex Reserve and subagent concurrency policies.

use codex_claude_setup::reserve_policy::{
    apply_codex_policies, parse_reserve_args, ReserveCommand, USAGE,
};
use std::process::ExitCode;

/// Parse paths and options and delegate all configuration work to the policy operation.
/// Parameters: none; raw tokens come from process arguments.
/// Returns: zero for success, two for usage, one for an operation error.
fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    eprintln!("args_len={}", args.len());
    let (home, codex, disable_reserve) = match parse_reserve_args(&args) {
        Ok(ReserveCommand::Apply {
            home,
            codex,
            disable_reserve,
        }) => (home, codex, disable_reserve),
        Ok(ReserveCommand::Help) => {
            println!("{USAGE}");
            eprintln!("ExitCode::SUCCESS");
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    match apply_codex_policies(&home, &codex, disable_reserve) {
        Ok(_) => {
            eprintln!("ExitCode::SUCCESS");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(1)
        }
    }
}
