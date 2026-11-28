//! Owns the replay buffer on its own thread, so neither disk writes nor
//! saving ever hold up capture.

mod recording;
#[cfg(test)]
mod tests;

use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use chrono::Local;

use crate::buffer::{Clip, Limits, ReplayBuffer, Storage};
use crate::media::{CaptureEvent, CaptureSink, StreamInfo};
use crate::{mp4, naming};
use recording::Recording;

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
    /// A clip or a recording is on disk.
    Saved {
        path: PathBuf,
        duration: Duration,
        bytes: u64,
        took: Duration,
    },
    SaveFailed(String),
    /// The buffer lost its footage and starts again.
    BufferFailed(String),
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Status {
    pub duration: Duration,
    pub footage_bytes: u64,
    pub memory_bytes: usize,
    pub limited_by_memory: bool,
    /// How long the running recording is, if there is one.
    pub recording: Option<Duration>,
}

enum Message {
    Capture(CaptureEvent),
    /// The whole buffer, or only about the given length of it.
    Save(Option<Duration>),
    Record(bool),
    Options(Box<EngineOptions>),
    Status(Sender<Status>),
    Stop,
}

pub struct Engine {
    sender: SyncSender<Message>,
    thread: Option<JoinHandle<()>>,
}

/// Lets other threads control the engine.
#[derive(Clone)]
pub struct Remote(SyncSender<Message>);

impl Remote {
    /// Saves the whole buffer, or only about the last `length` of it.
    pub fn save(&self, length: Option<Duration>) {
        let _ = self.0.send(Message::Save(length));
    }

    /// Starts or stops writing everything captured into one file.
    pub fn record(&self, on: bool) {
        let _ = self.0.send(Message::Record(on));
    }

    /// Applies new limits and output settings without losing footage. A new
    /// storage kind needs a new engine.
    pub fn set_options(&self, options: EngineOptions) {
        let _ = self.0.send(Message::Options(Box::new(options)));
    }

    pub fn status(&self) -> Status {
        let (reply, answer) = mpsc::channel();
        let _ = self.0.send(Message::Status(reply));
        answer.recv().unwrap_or_default()
    }
}

impl Engine {
    pub fn start(options: EngineOptions) -> io::Result<(Self, Receiver<Notice>)> {
        let buffer = ReplayBuffer::new(options.limits.clone(), options.storage.clone())?;
        let (sender, receiver) = mpsc::sync_channel(QUEUE);
        let (notices, notice_receiver) = mpsc::channel();
        let worker = Worker {
            buffer,
            options,
            notices,
            saves: Vec::new(),
            stream: None,
            recording: None,
        };
        let thread = thread::Builder::new()
            .name("malve-buffer".into())
            .spawn(move || worker.run(receiver))?;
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
    /// Waits for clips and recordings that are still being written.
    fn drop(&mut self) {
        let _ = self.sender.send(Message::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Worker {
    buffer: ReplayBuffer,
    options: EngineOptions,
    notices: Sender<Notice>,
    saves: Vec<JoinHandle<()>>,
    stream: Option<StreamInfo>,
    recording: Option<Recording>,
}

impl Worker {
    fn run(mut self, receiver: Receiver<Message>) {
        for message in receiver {
            match message {
                Message::Capture(CaptureEvent::Started(info)) => {
                    // A new stream cannot be appended to the old file.
                    self.finish_recording();
                    self.stream = Some(info);
                    self.buffer.reset(info);
                }
                Message::Capture(CaptureEvent::Frame(frame)) => {
                    if let Err(error) = self.buffer.push(&frame) {
                        let text = format!("The disk buffer could not be written: {error}");
                        let _ = self.notices.send(Notice::BufferFailed(text));
                    }
                    if let Some(recording) = &mut self.recording
                        && let Err(reason) = recording.push(&frame)
                    {
                        self.fail(reason);
                        self.finish_recording();
                    }
                }
                Message::Capture(CaptureEvent::Audio(frame)) => {
                    self.buffer.push_audio(&frame);
                }
                Message::Save(length) => self.save(length),
                Message::Record(true) => self.start_recording(),
                Message::Record(false) => self.finish_recording(),
                Message::Options(options) => {
                    self.buffer.set_limits(options.limits.clone());
                    self.options = *options;
                }
                Message::Status(reply) => {
                    let _ = reply.send(Status {
                        duration: self.buffer.duration(),
                        footage_bytes: self.buffer.footage_bytes(),
                        memory_bytes: self.buffer.memory_bytes(),
                        limited_by_memory: self.buffer.limited_by_memory(),
                        recording: self.recording.as_ref().map(Recording::duration),
                    });
                }
                Message::Stop => break,
            }
        }
        self.finish_recording();
        for save in self.saves {
            let _ = save.join();
        }
    }

    fn fail(&self, reason: String) {
        let _ = self.notices.send(Notice::SaveFailed(reason));
    }

    fn next_path(&self) -> PathBuf {
        let options = &self.options;
        naming::clip_path(&options.output_folder, &options.file_name, Local::now())
    }

    fn start_recording(&mut self) {
        if self.recording.is_some() {
            return;
        }
        let Some(info) = self.stream else {
            return self.fail("Nothing is being captured yet.".into());
        };
        match Recording::start(&self.next_path(), info) {
            Ok(recording) => self.recording = Some(recording),
            Err(reason) => self.fail(reason),
        }
    }

    fn finish_recording(&mut self) {
        let Some(recording) = self.recording.take() else {
            return;
        };
        let notice = match recording.finish() {
            Ok(notice) => notice,
            Err(reason) => Notice::SaveFailed(reason),
        };
        let _ = self.notices.send(notice);
    }

    fn save(&mut self, length: Option<Duration>) {
        self.saves.retain(|save| !save.is_finished());
        let Some(mut clip) = self.buffer.snapshot() else {
            return self.fail("Nothing has been recorded yet.".into());
        };
        if let Some(length) = length {
            clip.keep_last(length);
        }
        let path = self.next_path();
        let notices = self.notices.clone();
        let spawned = thread::Builder::new()
            .name("malve-save".into())
            .spawn(move || {
                let _ = notices.send(write(path, &clip));
            });
        match spawned {
            Ok(thread) => self.saves.push(thread),
            Err(error) => self.fail(format!("Could not save: {error}")),
        }
    }
}

fn write(path: PathBuf, clip: &Clip) -> Notice {
    let started = Instant::now();
    match mp4::write_clip(&path, clip) {
        Ok(()) => Notice::Saved {
            duration: clip.duration(),
            bytes: clip.bytes(),
            took: started.elapsed(),
            path,
        },
        Err(error) => Notice::SaveFailed(format!("Could not save {}: {error}", path.display())),
    }
}
