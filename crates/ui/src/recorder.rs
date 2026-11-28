//! The interface's view of the background program: polls its status while a
//! window is open and sends it requests. Nothing here blocks the interface.

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::*;
use malve_core::ipc::{Request, Status};

use crate::platform;

const POLL: Duration = Duration::from_millis(500);
/// Polls to wait for a freshly started recorder before giving up.
const STARTUP_POLLS: u32 = 20;

pub struct Recorder {
    config: PathBuf,
    /// `None` while there is no connection.
    pub status: Option<Status>,
    /// Why the last request failed.
    pub error: Option<String>,
    failures: u32,
    _poll: Task<()>,
}

impl Recorder {
    /// Connects, starting the background program if it is not running.
    pub fn new(config: PathBuf, cx: &mut Context<Self>) -> Self {
        let for_start = config.clone();
        let poll = cx.spawn(async move |this, cx| {
            let running = cx
                .background_spawn(async { platform::send(Request::Status) })
                .await;
            if running.is_err()
                && let Err(reason) = platform::start_recorder(&for_start)
            {
                let _ = this.update(cx, |this, cx| {
                    this.error = Some(reason);
                    cx.notify();
                });
            }
            loop {
                let reply = cx
                    .background_spawn(async { platform::send(Request::Status) })
                    .await;
                let alive = this.update(cx, |this, cx| match reply {
                    Ok(reply) => this.update_status(Some(reply.status), cx),
                    Err(_) => {
                        this.failures += 1;
                        this.update_status(None, cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
                cx.background_executor().timer(POLL).await;
            }
        });
        Self {
            config,
            status: None,
            error: None,
            failures: 0,
            _poll: poll,
        }
    }

    fn update_status(&mut self, status: Option<Status>, cx: &mut Context<Self>) {
        if status.is_some() {
            self.failures = 0;
        }
        if self.status != status || self.failures == STARTUP_POLLS {
            self.status = status;
            cx.notify();
        }
    }

    /// True while a recorder that was just started may still appear.
    pub fn connecting(&self) -> bool {
        self.status.is_none() && self.failures < STARTUP_POLLS
    }

    pub fn start(&mut self, cx: &mut Context<Self>) {
        self.failures = 0;
        self.error = platform::start_recorder(&self.config).err();
        cx.notify();
    }

    pub fn send(&mut self, request: Request, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let reply = cx
                .background_spawn(async move { platform::send(request) })
                .await;
            let _ = this.update(cx, |this, cx| {
                match reply {
                    Ok(reply) => {
                        this.error = reply.error;
                        this.status = Some(reply.status);
                    }
                    Err(reason) => this.error = Some(reason),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
