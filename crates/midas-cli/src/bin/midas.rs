//! # Midas
//! The main entry point for the migration command.

use std::process::ExitCode;

fn main() -> ExitCode {
  midas_cli::cli::main_entry("midas", false)
}
