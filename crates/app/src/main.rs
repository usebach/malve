//! The `malve` program: records in the background and saves the replay.

mod args;
#[cfg(windows)]
mod recorder;
#[cfg(windows)]
mod service;
#[cfg(windows)]
mod ui;

use std::process::ExitCode;

use args::Command;

fn main() -> ExitCode {
    let result = args::parse(std::env::args().skip(1)).and_then(|command| match command {
        Command::Help => {
            println!("{}", args::HELP);
            Ok(())
        }
        Command::Version => {
            println!("malve {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        command => run(command),
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn run(command: Command) -> Result<(), String> {
    recorder::run(command)
}

#[cfg(not(windows))]
fn run(_: Command) -> Result<(), String> {
    Err("Malve can only record on Windows so far. macOS and Linux are next.".into())
}
