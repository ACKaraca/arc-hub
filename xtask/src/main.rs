//! Repository tasks of `arc-hub`, run as `cargo xtask <task>`:
//!
//! - `layers` checks the workspace against `xtask/layers.toml`.

// A command-line tool reports on the terminal.
#![allow(clippy::print_stdout, clippy::print_stderr)]

mod layers;
mod workspace;

use std::process::ExitCode;

use workspace::Failure;

fn main() -> ExitCode {
    let task = std::env::args().nth(1).unwrap_or_default();
    let result = match task.as_str() {
        "layers" => run_layers(),
        _ => Err("usage: cargo xtask <layers>".to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            eprintln!("xtask {task}: {failure}");
            ExitCode::FAILURE
        }
    }
}

fn run_layers() -> Result<(), Failure> {
    let table = workspace::load_table()?;
    let facts = workspace::load_facts()?;
    let violations = layers::check(&table, &facts);
    for violation in &violations {
        eprintln!("{violation}");
    }
    if violations.is_empty() {
        println!(
            "layers: {} crates respect the layer table",
            facts.workspace.len()
        );
        Ok(())
    } else {
        Err(format!("{} layering violation(s)", violations.len()))
    }
}
