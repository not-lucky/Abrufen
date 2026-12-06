//! Thin process entrypoint for the `abrufen` binary.

use std::io;
use std::process::ExitCode;

use abrufen_cli::{Cli, EXIT_OK, EXIT_USAGE, run};
use clap::Parser;
use clap::error::ErrorKind;

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(parsed) => parsed,
        Err(err) => {
            let is_help_or_version = matches!(
                err.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            );
            let _ = err.print();
            return ExitCode::from(if is_help_or_version {
                EXIT_OK
            } else {
                EXIT_USAGE
            });
        }
    };

    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    run(cli, &mut stdout, &mut stderr)
}
