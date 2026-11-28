//! Ties settings, the engine and a capture session together, and keeps the
//! buffer filling: if recording stops (a resolution change, a driver reset,
//! a closed window), it is started again.

use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use malve_core::engine::{Engine, EngineOptions, Notice};
use malve_core::media::CaptureOptions;
use malve_core::settings::Settings;
use malve_windows::{Event, Session, SingleInstance};

use crate::args::{Command, RunArgs};

const TICK: Duration = Duration::from_millis(250);
const RETRY_AFTER: Duration = Duration::from_secs(3);
const STATS_EVERY: Duration = Duration::from_secs(5);

pub fn run(command: Command) -> Result<(), String> {
    malve_windows::init();
    match command {
        Command::Run(args) => record(args),
        Command::Displays => list_displays(),
        // Answered before the platform is involved.
        Command::Help | Command::Version => Ok(()),
    }
}

fn list_displays() -> Result<(), String> {
    let displays =
        malve_windows::displays().map_err(|e| format!("Could not list the displays: {e}"))?;
    for (number, d) in (1..).zip(displays) {
        let primary = if d.primary { ", primary" } else { "" };
        println!(
            "display:{number}  {}x{}  {} on {}{primary}",
            d.width, d.height, d.name, d.adapter_name
        );
    }
    Ok(())
}

fn record(args: RunArgs) -> Result<(), String> {
    let path = match &args.config {
        Some(path) => path.clone(),
        None => Settings::default_path().ok_or("Could not find a folder for the config file.")?,
    };
    let settings = Settings::load_or_create(&path)?;
    // Taken first: a second instance must not touch the disk buffer.
    let _instance = SingleInstance::acquire()?;

    let hotkey = settings.save_hotkey()?;
    let options = EngineOptions {
        limits: settings.limits(),
        storage: settings.storage()?,
        output_folder: settings.output_folder()?,
        file_name: settings.output.file_name.clone(),
    };
    let output = options.output_folder.clone();
    let (engine, notices) =
        Engine::start(options).map_err(|e| format!("Could not set up the replay buffer: {e}"))?;
    let mut recording = Recording {
        options: settings.capture_options()?,
        engine,
        session: None,
        retry_at: Instant::now(),
        last_failure: String::new(),
    };
    recording.start()?;

    println!("Config:  {}", path.display());
    println!("Clips:   {}", output.display());
    println!(
        "Press {hotkey} to save the last {} seconds. Ctrl+C quits.",
        settings.replay.seconds
    );
    warn_if_memory_is_short(&settings, &recording);

    let remote = recording.engine.remote();
    let started = Instant::now();
    let mut next_stats = STATS_EVERY;
    let mut saving_then_quit = false;

    malve_windows::run_event_loop(hotkey, TICK, |event| {
        if event == Event::Save {
            remote.save();
        }
        recording.supervise();
        if args.stats && started.elapsed() >= next_stats {
            next_stats += STATS_EVERY;
            recording.print_counters();
            remote.status();
        }
        if !saving_then_quit
            && args
                .save_after
                .is_some_and(|after| started.elapsed() >= after)
        {
            saving_then_quit = true;
            recording.print_counters();
            remote.status();
            remote.save();
        }
        // Keep running unless the one wanted clip has been dealt with.
        !(print(&notices) && saving_then_quit)
    })?;

    if let Some(session) = recording.session.take() {
        session.stop()?;
    }
    // Dropping the engine waits for clips still being written.
    drop(recording);
    print(&notices);
    Ok(())
}

struct Recording {
    options: CaptureOptions,
    engine: Engine,
    session: Option<Session>,
    retry_at: Instant,
    last_failure: String,
}

impl Recording {
    fn start(&mut self) -> Result<(), String> {
        let session = Session::start(self.options.clone(), self.engine.sink())?;
        let info = session.info();
        println!(
            "Recording {}x{} at {} fps, {:?}, {:.1} Mbit/s",
            info.width,
            info.height,
            info.fps,
            info.codec,
            f64::from(info.bitrate) / 1e6
        );
        self.session = Some(session);
        Ok(())
    }

    /// Restarts a recording that ended. What was buffered stays available
    /// for saving until the new stream begins.
    fn supervise(&mut self) {
        if self.session.as_ref().is_some_and(Session::is_finished)
            && let Some(session) = self.session.take()
        {
            let reason = session.stop().err();
            self.report(reason.unwrap_or_else(|| "Recording stopped.".into()));
            self.retry_at = Instant::now() + RETRY_AFTER;
        }
        if self.session.is_none() && Instant::now() >= self.retry_at {
            match self.start() {
                Ok(()) => self.last_failure.clear(),
                Err(reason) => {
                    self.report(reason);
                    self.retry_at = Instant::now() + RETRY_AFTER;
                }
            }
        }
    }

    /// Says each problem once, not on every retry.
    fn report(&mut self, reason: String) {
        if reason != self.last_failure {
            eprintln!("{reason} Trying again.");
            self.last_failure = reason;
        }
    }

    fn print_counters(&self) {
        if let Some(session) = &self.session {
            let stats = session.stats();
            println!(
                "Frames: {} submitted, {} encoded, {} dropped, {} with new content",
                stats.submitted.load(Ordering::Relaxed),
                stats.encoded.load(Ordering::Relaxed),
                stats.dropped.load(Ordering::Relaxed),
                stats.fresh.load(Ordering::Relaxed),
            );
        }
    }
}

fn warn_if_memory_is_short(settings: &Settings, recording: &Recording) {
    if settings.replay.storage != malve_core::settings::StorageKind::Memory {
        return;
    }
    let Some(session) = &recording.session else {
        return;
    };
    let per_second = u64::from(session.info().bitrate) / 8;
    let needed = per_second * settings.replay.seconds / (1 << 20);
    if needed > settings.replay.memory_limit_mb as u64 {
        println!(
            "Note: {} seconds need about {needed} MB, more than memory_limit_mb = {}. \
             Clips may be shorter.",
            settings.replay.seconds, settings.replay.memory_limit_mb
        );
    }
}

/// Prints what the engine reported. Returns true if a save was answered.
fn print(notices: &Receiver<Notice>) -> bool {
    let mut answered = false;
    for notice in notices.try_iter() {
        match notice {
            Notice::Saved {
                path,
                duration,
                bytes,
                took,
            } => {
                answered = true;
                println!(
                    "Saved {} ({:.1} s, {:.1} MB, written in {} ms)",
                    path.display(),
                    duration.as_secs_f64(),
                    bytes as f64 / 1e6,
                    took.as_millis()
                );
            }
            Notice::SaveFailed(reason) => {
                answered = true;
                eprintln!("{reason}");
            }
            Notice::BufferFailed(reason) => eprintln!("{reason}"),
            Notice::Status(status) => {
                println!(
                    "Buffer: {:.1} s, {:.1} MB of footage, {:.1} MB in memory{}",
                    status.duration.as_secs_f64(),
                    status.footage_bytes as f64 / 1e6,
                    status.memory_bytes as f64 / 1e6,
                    if status.limited_by_memory {
                        " (at the memory limit)"
                    } else {
                        ""
                    }
                );
            }
        }
    }
    answered
}
