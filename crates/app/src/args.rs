//! The command line.

use std::path::PathBuf;
use std::time::Duration;

pub const HELP: &str = "\
Malve records your screen in the background and saves the last moments.

Usage:
  malve [options]       Record until Ctrl+C. The hotkey saves a clip.
  malve displays        List the displays that can be recorded.

Options:
  --config <file>       Use this config file.
  --save-after <secs>   Record this long, save one clip, then quit.
  --stats               Print how recording is keeping up every 5 seconds.
  -h, --help            Show this help.
  -V, --version         Show the version.";

// Only the Windows recorder reads the options so far.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunArgs {
    pub config: Option<PathBuf>,
    pub save_after: Option<Duration>,
    pub stats: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    #[cfg_attr(not(windows), allow(dead_code))]
    Run(RunArgs),
    Displays,
    Help,
    Version,
}

pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let mut run = RunArgs::default();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value."));
        match arg.as_str() {
            "displays" => return Ok(Command::Displays),
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "--config" => run.config = Some(value()?.into()),
            "--stats" => run.stats = true,
            "--save-after" => {
                let seconds = value()?
                    .parse()
                    .ok()
                    .filter(|&s| s > 0)
                    .ok_or("--save-after needs a number of seconds.")?;
                run.save_after = Some(Duration::from_secs(seconds));
            }
            other => return Err(format!("Unknown argument \"{other}\". Try --help.")),
        }
    }
    Ok(Command::Run(run))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Result<Command, String> {
        parse(args.iter().map(ToString::to_string))
    }

    #[test]
    fn reads_options() {
        let Ok(Command::Run(run)) = parsed(&["--save-after", "5", "--stats"]) else {
            panic!("expected a run command");
        };
        assert_eq!(run.save_after, Some(Duration::from_secs(5)));
        assert!(run.stats);
    }

    #[test]
    fn rejects_bad_input() {
        for args in [&["--save-after"][..], &["--save-after", "0"], &["--nope"]] {
            assert!(parsed(args).is_err(), "{args:?}");
        }
    }
}
