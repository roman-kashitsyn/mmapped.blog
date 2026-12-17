//! Checks an LSP server over stdio.
//! Run with `cargo run -p rftex-lsp --example lsp-check -- gopls serve`.

mod suite;

use std::env;
use std::process::ExitCode;

fn main() -> ExitCode {
    let command: Vec<_> = env::args_os().skip(1).collect();
    if command.is_empty() {
        eprintln!("Usage: lsp-check SERVER [ARGS...]");
        return ExitCode::from(2);
    }
    if suite::run(&command) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
