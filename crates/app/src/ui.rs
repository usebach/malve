//! Starting the interface. It is a separate program, so nothing of it is in
//! memory while it is closed.

use std::path::PathBuf;
use std::process::{Child, Command};
use std::thread;
use std::time::Duration;

pub struct Ui {
    config: PathBuf,
    window: Option<Child>,
    menu: Option<Child>,
}

fn running(child: &mut Option<Child>) -> bool {
    match child {
        Some(process) => matches!(process.try_wait(), Ok(None)),
        None => false,
    }
}

impl Ui {
    pub fn new(config: PathBuf) -> Self {
        Self {
            config,
            window: None,
            menu: None,
        }
    }

    fn start(&self, menu: bool) -> Option<Child> {
        let name = format!("malve-ui{}", std::env::consts::EXE_SUFFIX);
        let program = std::env::current_exe().ok()?.with_file_name(name);
        let mut command = Command::new(&program);
        command.arg("--config").arg(&self.config);
        if menu {
            command.arg("--menu");
        }
        command
            .spawn()
            .map_err(|e| eprintln!("Could not start {}: {e}", program.display()))
            .ok()
    }

    /// Opens the main window, or brings it to the front.
    pub fn open(&mut self) {
        if running(&mut self.window) {
            if let Some(child) = &self.window {
                malve_windows::focus_process(child.id());
            }
        } else {
            self.window = self.start(false);
        }
    }

    pub fn toggle_menu(&mut self) {
        if running(&mut self.menu) {
            self.close_menu();
        } else {
            self.menu = self.start(true);
            if let Some(child) = &self.menu {
                let_take_focus(child.id());
            }
        }
    }

    pub fn close_menu(&mut self) {
        if let Some(mut child) = self.menu.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// The menu takes the keyboard itself, which Windows only connects properly
/// that way. This process keeps allowing it until it has, because releasing
/// the hotkey would otherwise withdraw the permission.
fn let_take_focus(process: u32) {
    thread::spawn(move || {
        for _ in 0..150 {
            if malve_windows::is_foreground(process) {
                break;
            }
            malve_windows::allow_foreground(process);
            thread::sleep(Duration::from_millis(20));
        }
    });
}
