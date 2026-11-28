//! The replay buffer: the last stretch of compressed video, never raw frames.
//!
//! Frames are kept in groups that each start on a keyframe, because that is
//! the only place a clip can begin. Old groups fall off the front once the
//! rest still covers the replay window, or once the memory limit is reached.
//! Closed groups are shared by reference, so taking a snapshot to save copies
//! almost nothing and recording carries on meanwhile.

mod group;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

pub use group::{AudioSample, Group, Sample};

use crate::media::{AudioFrame, Codec, EncodedFrame, StreamInfo};
use crate::nal::ParameterSets;

#[derive(Debug, Clone, PartialEq)]
pub enum Storage {
    Memory,
    /// Closed groups are written into this directory, which Malve owns.
    Disk(PathBuf),
}

#[derive(Debug, Clone)]
pub struct Limits {
    /// How much footage to keep.
    pub window: Duration,
    /// Most bytes of footage to hold in memory.
    pub memory_bytes: usize,
}

/// A frozen copy of the buffer, ready to be written as a file.
#[derive(Debug)]
pub struct Clip {
    pub info: StreamInfo,
    pub params: ParameterSets,
    pub groups: Vec<Arc<Group>>,
}

impl Clip {
    pub fn duration(&self) -> Duration {
        let first = self.groups.first().map_or(Duration::ZERO, |g| g.start());
        let last = self.groups.last().map_or(Duration::ZERO, |g| g.end());
        last.saturating_sub(first) + frame_duration(self.info.fps)
    }

    pub fn bytes(&self) -> u64 {
        self.groups
            .iter()
            .map(|g| (g.len() + g.audio_len()) as u64)
            .sum()
    }

    /// Keeps only about the last `length`: from the latest group that still
    /// covers all of it.
    pub fn keep_last(&mut self, length: Duration) {
        let Some(end) = self.groups.last().map(|g| g.end()) else {
            return;
        };
        let wanted = end.saturating_sub(length);
        let first = self.groups.iter().rposition(|g| g.start() <= wanted);
        self.groups.drain(..first.unwrap_or(0));
    }
}

pub fn frame_duration(fps: u32) -> Duration {
    Duration::from_secs(1) / fps.max(1)
}

#[derive(Debug)]
pub struct ReplayBuffer {
    limits: Limits,
    storage: Storage,
    info: Option<StreamInfo>,
    params: ParameterSets,
    closed: VecDeque<Arc<Group>>,
    open: Option<Group>,
    /// Bytes of footage currently held in memory.
    memory: usize,
    next_file: u64,
    /// Set when the memory limit, not the window, last removed footage.
    limited_by_memory: bool,
}

impl ReplayBuffer {
    /// Prepares the buffer. In disk mode this creates the directory and
    /// removes footage left behind by an earlier run.
    pub fn new(limits: Limits, storage: Storage) -> io::Result<Self> {
        if let Storage::Disk(dir) = &storage {
            group::prepare_dir(dir)?;
        }
        Ok(Self {
            limits,
            storage,
            info: None,
            params: ParameterSets::default(),
            closed: VecDeque::new(),
            open: None,
            memory: 0,
            next_file: 0,
            limited_by_memory: false,
        })
    }

    /// Changes the window and memory limit while keeping the footage. A
    /// smaller limit takes effect with the next frame.
    pub fn set_limits(&mut self, limits: Limits) {
        self.limits = limits;
    }

    /// Starts over for a new stream.
    pub fn reset(&mut self, info: StreamInfo) {
        self.clear();
        self.params = ParameterSets::default();
        self.info = Some(info);
    }

    fn clear(&mut self) {
        self.closed.clear();
        self.open = None;
        self.memory = 0;
        self.limited_by_memory = false;
    }

    /// Adds a frame. An error means the disk rejected footage; the buffer is
    /// then emptied rather than left with a hole in it.
    pub fn push(&mut self, frame: &EncodedFrame) -> io::Result<()> {
        let Some(info) = self.info else {
            return Ok(());
        };
        if frame.keyframe {
            self.close_open_group()?;
            self.open = Some(Group::new());
        }
        // Until the first keyframe there is nothing a decoder could use.
        let Some(open) = self.open.as_mut() else {
            return Ok(());
        };
        let added = open.push(info.codec, frame, &mut self.params);
        self.memory += added;
        self.evict(frame.pts);
        Ok(())
    }

    /// Adds a frame of sound to the group being filled. Sound before the
    /// first keyframe has no picture to go with and is left out.
    pub fn push_audio(&mut self, frame: &AudioFrame) {
        if self.info.is_none_or(|info| info.audio.is_none()) {
            return;
        }
        if let Some(open) = self.open.as_mut() {
            self.memory += open.push_audio(frame);
        }
    }

    fn close_open_group(&mut self) -> io::Result<()> {
        let Some(mut group) = self.open.take() else {
            return Ok(());
        };
        if let Storage::Disk(dir) = &self.storage {
            let path = dir.join(format!("{:08}.{}", self.next_file, group::EXTENSION));
            self.next_file += 1;
            let size = group.len();
            if let Err(error) = group.move_to_disk(path) {
                self.clear();
                return Err(error);
            }
            self.memory = self.memory.saturating_sub(size);
        } else {
            group.shrink();
        }
        self.closed.push_back(Arc::new(group));
        Ok(())
    }

    fn evict(&mut self, now: Duration) {
        // Drop the oldest group only if what follows still fills the window.
        while let Some(next_start) = self.second_start() {
            if now.saturating_sub(next_start) < self.limits.window {
                break;
            }
            self.drop_oldest();
            self.limited_by_memory = false;
        }
        while self.memory > self.limits.memory_bytes && !self.closed.is_empty() {
            self.drop_oldest();
            self.limited_by_memory = true;
        }
        // A single group larger than the whole limit cannot be kept at all.
        if self.memory > self.limits.memory_bytes {
            self.clear();
            self.limited_by_memory = true;
        }
    }

    /// Where the footage would begin if the oldest group were removed.
    fn second_start(&self) -> Option<Duration> {
        match self.closed.len() {
            0 => None,
            1 => self.open.as_ref().map(Group::start),
            _ => Some(self.closed[1].start()),
        }
    }

    fn drop_oldest(&mut self) {
        if let Some(group) = self.closed.pop_front() {
            self.memory = self.memory.saturating_sub(group.memory_len());
        }
    }

    /// Everything buffered right now, or `None` if there is nothing playable.
    pub fn snapshot(&self) -> Option<Clip> {
        let info = self.info?;
        if !self.params.is_complete(info.codec) {
            return None;
        }
        let mut groups: Vec<Arc<Group>> = self.closed.iter().cloned().collect();
        if let Some(open) = &self.open {
            groups.push(Arc::new(open.clone()));
        }
        (!groups.is_empty()).then(|| Clip {
            info,
            params: self.params.clone(),
            groups,
        })
    }

    pub fn duration(&self) -> Duration {
        let first = self.closed.front().map(|g| g.start());
        let first = first.or_else(|| self.open.as_ref().map(Group::start));
        let last = self.open.as_ref().map(Group::end);
        let last = last.or_else(|| self.closed.back().map(|g| g.end()));
        match (first, last, self.info) {
            (Some(first), Some(last), Some(info)) => {
                last.saturating_sub(first) + frame_duration(info.fps)
            }
            _ => Duration::ZERO,
        }
    }

    pub fn memory_bytes(&self) -> usize {
        self.memory
    }

    pub fn footage_bytes(&self) -> u64 {
        let size = |g: &Group| (g.len() + g.audio_len()) as u64;
        let closed: u64 = self.closed.iter().map(|g| size(g)).sum();
        closed + self.open.as_ref().map_or(0, size)
    }

    /// True when the memory limit is keeping the buffer shorter than asked.
    pub fn limited_by_memory(&self) -> bool {
        self.limited_by_memory
    }

    pub fn codec(&self) -> Option<Codec> {
        self.info.map(|info| info.codec)
    }
}
