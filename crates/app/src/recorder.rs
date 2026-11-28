//! The running background program: reacts to hotkeys, the tray and the
//! interface, and keeps the [`Service`] supervised.

use std::time::{Duration, Instant};

use malve_core::ipc::{Reply, Request};
use malve_core::settings::Settings;
use malve_windows::{Action, Event, Shell, SingleInstance, TrayCommand};

use crate::args::{Command, RunArgs};
use crate::service::Service;
use crate::ui::Ui;

const TICK: Duration = Duration::from_millis(250);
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
    let mut shell = Shell::new()?;
    let mut ui = Ui::new(path.clone());
    let mut service = Service::start(path.clone(), settings)?;
    service.apply_to(&mut shell);

    println!("Config: {}", path.display());
    println!("{}", service.hint());

    let started = Instant::now();
    let mut next_stats = STATS_EVERY;
    let mut saving_then_quit = false;

    shell.run(TICK, |shell, event| {
        let mut running = true;
        match event {
            Event::Hotkey(Action::Save) | Event::Tray(TrayCommand::Save) => {
                service.handle(Request::Save { seconds: None }, shell);
            }
            Event::Hotkey(Action::ToggleRecording) | Event::Tray(TrayCommand::ToggleRecording) => {
                let on = !service.is_recording();
                if let Some(reason) = service.handle(Request::Record { on }, shell) {
                    shell.notify("Malve", &reason);
                }
            }
            Event::Hotkey(Action::Menu) => {
                shell.take_foreground();
                ui.toggle_menu();
            }
            Event::Tray(TrayCommand::Open) => ui.open(),
            Event::Tray(TrayCommand::Quit) => running = false,
            Event::Request(request, reply) => {
                running = request != Request::Quit;
                let error = service.handle(request, shell);
                let _ = reply.send(Reply {
                    error,
                    status: service.status(),
                });
            }
            Event::Tick => {
                service.supervise();
                if args.stats && started.elapsed() >= next_stats {
                    next_stats += STATS_EVERY;
                    service.print_stats();
                }
                if !saving_then_quit
                    && args
                        .save_after
                        .is_some_and(|after| started.elapsed() >= after)
                {
                    saving_then_quit = true;
                    service.print_stats();
                    service.handle(Request::Save { seconds: None }, shell);
                }
            }
        }
        let answered = service.collect(shell);
        // Keep running unless the one wanted clip has been dealt with.
        running && !(answered && saving_then_quit)
    })?;

    ui.close_menu();
    // Finishes a recording and waits for clips still being written.
    service.shut_down(&mut shell);
    Ok(())
}
