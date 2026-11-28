//! Owns the replay buffer on its own thread, so neither disk writes nor
//! saving ever hold up capture.

use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use chrono::Local;

use crate::buffer::{Clip, Limits, ReplayBuffer, Storage};
use crate::media::{CaptureEvent, CaptureSink};
use crate::{mp4, naming};

/// Frames the engine may fall behind by before capture has to wait.
const QUEUE: usize = 256;

#[derive(Debug, Clone)]
pub struct EngineOptions {
    pub limits: Limits,
    pub storage: Storage,
    pub output_folder: PathBuf,
    pub file_name: String,
}

/// What the engine reports back to whatever shows it to the user.
#[derive(Debug)]
pub enum Notice {
    Saved {
        path: PathBuf,
        duration: Duration,
        bytes: u64,
        took: Duration,
    },
    SaveFailed(String),
    /// The buffer lost its footage and starts again.
    BufferFailed(String),
    Status(Status),
}

#[derive(Debug, Clone, Copy)]
pub struct Status {
    pub duration: Duration,
    pub footage_bytes: u64,
    pub memory_bytes: usize,
    pub limited_by_memory: bool,
}

enum Message {
    Capture(CaptureEvent),
    Save,
    Status,
    Stop,
}

pub struct Engine {
    sender: SyncSender<Message>,
    thread: Option<JoinHandle<()>>,
}

/// Lets other threads ask for a save or a status report.
#[derive(Clone)]
pub struct Remote(SyncSender<Message>);

impl Remote {
    pub fn save(&self) {
        let _ = self.0.send(Message::Save);
    }

    pub fn status(&self) {
        let _ = self.0.send(Message::Status);
    }
}

impl Engine {
    pub fn start(options: EngineOptions) -> io::Result<(Self, Receiver<Notice>)> {
        let buffer = ReplayBuffer::new(options.limits.clone(), options.storage.clone())?;
        let (sender, receiver) = mpsc::sync_channel(QUEUE);
        let (notices, notice_receiver) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("malve-buffer".into())
            .spawn(move || run(buffer, options, receiver, notices))?;
        let engine = Self {
            sender,
            thread: Some(thread),
        };
        Ok((engine, notice_receiver))
    }

    /// The end that a capture session writes into.
    pub fn sink(&self) -> CaptureSink {
        let sender = self.sender.clone();
        Box::new(move |event| sender.send(Message::Capture(event)).is_ok())
    }

    pub fn remote(&self) -> Remote {
        Remote(self.sender.clone())
    }
}

impl Drop for Engine {
    /// Waits for clips that are still being written.
    fn drop(&mut self) {
        let _ = self.sender.send(Message::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    mut buffer: ReplayBuffer,
    options: EngineOptions,
    receiver: Receiver<Message>,
    notices: Sender<Notice>,
) {
    let mut saves: Vec<JoinHandle<()>> = Vec::new();
    for message in receiver {
        match message {
            Message::Capture(CaptureEvent::Started(info)) => buffer.reset(info),
            Message::Capture(CaptureEvent::Frame(frame)) => {
                if let Err(error) = buffer.push(&frame) {
                    let text = format!("The disk buffer could not be written: {error}");
                    let _ = notices.send(Notice::BufferFailed(text));
                }
            }
            Message::Save => {
                saves.retain(|save| !save.is_finished());
                match buffer.snapshot() {
                    Some(clip) => saves.extend(save(clip, &options, notices.clone())),
                    None => {
                        let text = "Nothing has been recorded yet.".to_string();
                        let _ = notices.send(Notice::SaveFailed(text));
                    }
                }
            }
            Message::Status => {
                let _ = notices.send(Notice::Status(Status {
                    duration: buffer.duration(),
                    footage_bytes: buffer.footage_bytes(),
                    memory_bytes: buffer.memory_bytes(),
                    limited_by_memory: buffer.limited_by_memory(),
                }));
            }
            Message::Stop => break,
        }
    }
    for save in saves {
        let _ = save.join();
    }
}

fn save(clip: Clip, options: &EngineOptions, notices: Sender<Notice>) -> Option<JoinHandle<()>> {
    let folder = options.output_folder.clone();
    let template = options.file_name.clone();
    let report = notices.clone();
    let spawned = thread::Builder::new()
        .name("malve-save".into())
        .spawn(move || {
            let started = Instant::now();
            let path = naming::clip_path(&folder, &template, Local::now());
            let notice = match mp4::write_clip(&path, &clip) {
                Ok(()) => Notice::Saved {
                    duration: clip.duration(),
                    bytes: clip.bytes(),
                    took: started.elapsed(),
                    path,
                },
                Err(error) => {
                    Notice::SaveFailed(format!("Could not save {}: {error}", path.display()))
                }
            };
            let _ = report.send(notice);
        });
    spawned
        .map_err(|error| {
            let _ = notices.send(Notice::SaveFailed(format!("Could not save: {error}")));
        })
        .ok()
}
