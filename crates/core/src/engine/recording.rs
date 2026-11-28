//! A manual recording: everything captured, in one file, until stopped.

use std::path::Path;
use std::time::{Duration, Instant};

use super::Notice;
use crate::media::{EncodedFrame, StreamInfo};
use crate::mp4::StreamWriter;

pub(super) struct Recording(StreamWriter);

impl Recording {
    pub fn start(path: &Path, info: StreamInfo) -> Result<Self, String> {
        StreamWriter::create(path, info)
            .map(Self)
            .map_err(|e| format!("Could not start recording to {}: {e}", path.display()))
    }

    pub fn push(&mut self, frame: &EncodedFrame) -> Result<(), String> {
        self.0
            .push(frame)
            .map_err(|e| format!("The recording could not be written and was stopped: {e}"))
    }

    pub fn duration(&self) -> Duration {
        self.0.duration()
    }

    pub fn finish(self) -> Result<Notice, String> {
        let started = Instant::now();
        let name = self.0.path().display().to_string();
        let (path, duration, bytes) = self
            .0
            .finish()
            .map_err(|e| format!("Could not save the recording {name}: {e}"))?;
        Ok(Notice::Saved {
            path,
            duration,
            bytes,
            took: started.elapsed(),
        })
    }
}
