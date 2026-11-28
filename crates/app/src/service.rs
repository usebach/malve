//! What the background program knows and does: the settings, the engine and
//! the capture session. Capture runs while the replay buffer or a recording
//! needs it, and is started again whenever it stops on its own.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use malve_core::engine::{Engine, EngineOptions, Notice};
use malve_core::ipc::{Request, Status};
use malve_core::settings::Settings;
use malve_windows::{MenuLabels, Session, Shell};

const RETRY_AFTER: Duration = Duration::from_secs(3);

pub struct Service {
    path: PathBuf,
    settings: Settings,
    engine: Engine,
    notices: Receiver<Notice>,
    session: Option<Session>,
    replay_on: bool,
    recording: bool,
    retry_at: Instant,
    problem: Option<String>,
    last_saved: Option<PathBuf>,
    saved_count: u64,
    german: bool,
}

fn engine_options(settings: &Settings) -> Result<EngineOptions, String> {
    Ok(EngineOptions {
        limits: settings.limits(),
        storage: settings.storage()?,
        output_folder: settings.output_folder()?,
        file_name: settings.output.file_name.clone(),
    })
}

fn start_engine(settings: &Settings) -> Result<(Engine, Receiver<Notice>), String> {
    Engine::start(engine_options(settings)?)
        .map_err(|e| format!("Could not set up the replay buffer: {e}"))
}

fn is_german(settings: &Settings) -> bool {
    settings.app.language.is_german()
}

impl Service {
    pub fn start(path: PathBuf, settings: Settings) -> Result<Self, String> {
        let (engine, notices) = start_engine(&settings)?;
        let german = is_german(&settings);
        let mut service = Self {
            path,
            settings,
            engine,
            notices,
            session: None,
            replay_on: true,
            recording: false,
            retry_at: Instant::now(),
            problem: None,
            last_saved: None,
            saved_count: 0,
            german,
        };
        service.supervise();
        Ok(service)
    }

    /// Hands hotkeys and menu texts to the shell.
    pub fn apply_to(&mut self, shell: &mut Shell) {
        let result = self
            .settings
            .all_hotkeys()
            .and_then(|keys| shell.set_hotkeys(&keys));
        if let Err(reason) = result {
            self.report(reason);
        }
        if self.german {
            shell.set_menu_labels(MenuLabels {
                open: "Malve öffnen".into(),
                save: "Clip speichern".into(),
                record: "Aufnahme starten oder stoppen".into(),
                quit: "Beenden".into(),
            });
        } else {
            shell.set_menu_labels(MenuLabels::default());
        }
    }

    pub fn hint(&self) -> String {
        let keys = &self.settings.hotkeys;
        format!(
            "{} saves a clip, {} records, {} opens the menu. Ctrl+C quits.",
            keys.save_clip, keys.toggle_recording, keys.open_menu
        )
    }

    pub fn is_recording(&self) -> bool {
        self.recording
    }

    fn report(&mut self, reason: String) {
        // Said once, not on every retry.
        if self.problem.as_deref() != Some(reason.as_str()) {
            eprintln!("{reason}");
            self.problem = Some(reason);
        }
    }

    fn start_session(&mut self) -> Result<(), String> {
        let options = self.settings.capture_options()?;
        let session = Session::start(options, self.engine.sink())?;
        let info = session.info();
        println!(
            "Capturing {}x{} at {} fps, {:?}, {:.1} Mbit/s",
            info.width,
            info.height,
            info.fps,
            info.codec,
            f64::from(info.bitrate) / 1e6
        );
        self.session = Some(session);
        // A restarted stream goes into a new file.
        if self.recording {
            self.engine.remote().record(true);
        }
        Ok(())
    }

    fn stop_session(&mut self) {
        if let Some(session) = self.session.take()
            && let Err(reason) = session.stop()
        {
            self.report(reason);
        }
    }

    /// Starts, restarts or stops capture to match what is wanted.
    pub fn supervise(&mut self) {
        if self.session.as_ref().is_some_and(Session::is_finished) {
            self.stop_session();
            self.retry_at = Instant::now() + RETRY_AFTER;
        }
        if !self.replay_on && !self.recording {
            self.stop_session();
        } else if self.session.is_none() && Instant::now() >= self.retry_at {
            match self.start_session() {
                Ok(()) => self.problem = None,
                Err(reason) => {
                    self.report(reason);
                    self.retry_at = Instant::now() + RETRY_AFTER;
                }
            }
        }
    }

    /// Carries out a request and says why if it could not.
    pub fn handle(&mut self, request: Request, shell: &mut Shell) -> Option<String> {
        let result = match request {
            Request::Status | Request::Quit => Ok(()),
            Request::Save { seconds } => {
                let length = seconds.map(Duration::from_secs);
                self.engine.remote().save(length);
                Ok(())
            }
            Request::Replay { on } => {
                self.replay_on = on;
                self.retry_at = Instant::now();
                self.supervise();
                Ok(())
            }
            Request::Record { on } => self.record(on),
            Request::Length { seconds } => self.set_length(seconds),
            Request::Reload => self.reload(shell),
        };
        shell.set_recording(self.recording);
        result.err()
    }

    fn record(&mut self, on: bool) -> Result<(), String> {
        if on == self.recording {
            return Ok(());
        }
        if on {
            if self.session.is_none() {
                self.start_session()?;
            }
            self.recording = true;
            self.engine.remote().record(true);
        } else {
            self.recording = false;
            self.engine.remote().record(false);
            self.supervise();
        }
        Ok(())
    }

    fn set_length(&mut self, seconds: u64) -> Result<(), String> {
        let mut changed = self.settings.clone();
        changed.replay.seconds = seconds;
        changed.save(&self.path)?;
        let options = engine_options(&changed)?;
        // A longer buffer can move from memory to disk under "auto".
        let storage_changed = options.storage != self.settings.storage()?;
        self.settings = changed;
        if storage_changed {
            self.restart_engine()?;
        } else {
            self.engine.remote().set_options(options);
        }
        Ok(())
    }

    /// Starts a new engine for a new kind of storage. The footage kept so
    /// far is in the old kind, so it is let go.
    fn restart_engine(&mut self) -> Result<(), String> {
        self.stop_session();
        // The old engine finishes its files before the new one clears the
        // buffer folder.
        let (engine, notices) = start_engine(&self.settings)?;
        self.engine = engine;
        self.notices = notices;
        self.retry_at = Instant::now();
        self.supervise();
        Ok(())
    }

    /// Applies the config file, restarting only what the change requires.
    fn reload(&mut self, shell: &mut Shell) -> Result<(), String> {
        let new = Settings::load_or_create(&self.path)?;
        let options = engine_options(&new)?;
        let capture_changed = new.capture_options()? != self.settings.capture_options()?;
        let storage_changed = options.storage != self.settings.storage()?;
        self.settings = new;
        self.german = is_german(&self.settings);
        self.problem = None;

        if storage_changed {
            self.restart_engine()?;
        } else {
            self.engine.remote().set_options(options);
            if capture_changed {
                self.stop_session();
            }
        }
        self.retry_at = Instant::now();
        self.supervise();
        self.apply_to(shell);
        self.problem.clone().map_or(Ok(()), Err)
    }

    /// Passes on what the engine reported. Returns true if a file was saved
    /// or saving failed.
    pub fn collect(&mut self, shell: &mut Shell) -> bool {
        let mut answered = false;
        while let Ok(notice) = self.notices.try_recv() {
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
                    let title = if self.german { "Gespeichert" } else { "Saved" };
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    shell.notify(title, &format!("{name} ({:.0} s)", duration.as_secs_f64()));
                    self.last_saved = Some(path);
                    self.saved_count += 1;
                }
                Notice::SaveFailed(reason) => {
                    answered = true;
                    shell.notify("Malve", &reason);
                    // A recording that failed to write has ended.
                    if self.engine.remote().status().recording.is_none() {
                        self.recording = false;
                        shell.set_recording(false);
                    }
                    self.report(reason);
                }
                Notice::BufferFailed(reason) => self.report(reason),
            }
        }
        answered
    }

    pub fn status(&self) -> Status {
        let engine = self.engine.remote().status();
        let video = self.session.as_ref().map(|session| {
            let info = session.info();
            format!(
                "{}×{} · {} fps · {} · {:.0} Mbit/s",
                info.width,
                info.height,
                info.fps,
                format!("{:?}", info.codec).to_uppercase(),
                f64::from(info.bitrate) / 1e6
            )
        });
        Status {
            replay_on: self.replay_on,
            buffered_seconds: engine.duration.as_secs_f64(),
            window_seconds: self.settings.replay.seconds,
            footage_bytes: engine.footage_bytes,
            memory_bytes: engine.memory_bytes as u64,
            limited_by_memory: engine.limited_by_memory,
            recording_seconds: engine.recording.map(|d| d.as_secs_f64()),
            video,
            dropped_frames: self
                .session
                .as_ref()
                .map_or(0, |s| s.stats().dropped.load(Ordering::Relaxed)),
            last_saved: self.last_saved.clone(),
            saved_count: self.saved_count,
            problem: self.problem.clone(),
        }
    }

    pub fn print_stats(&self) {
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
        let status = self.status();
        println!(
            "Buffer: {:.1} s, {:.1} MB of footage, {:.1} MB in memory",
            status.buffered_seconds,
            status.footage_bytes as f64 / 1e6,
            status.memory_bytes as f64 / 1e6,
        );
    }

    pub fn shut_down(mut self, shell: &mut Shell) {
        self.stop_session();
        self.engine.remote().record(false);
        // Waits until the engine has answered everything before it.
        let _ = self.engine.remote().status();
        self.collect(shell);
    }
}
