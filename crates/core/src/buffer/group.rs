//! A group of frames starting on a keyframe, held in memory or in a file.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::media::{AudioFrame, Codec, EncodedFrame};
use crate::nal::{self, ParameterSets};

pub(super) const EXTENSION: &str = "malvebuf";

#[derive(Debug, Clone, Copy)]
pub struct Sample {
    pub pts: Duration,
    pub size: u32,
    pub keyframe: bool,
}

/// One AAC frame, kept with the video group it arrived during.
#[derive(Debug, Clone, Copy)]
pub struct AudioSample {
    pub pts: Duration,
    pub size: u32,
}

#[derive(Debug, Clone)]
enum Data {
    Memory(Vec<u8>),
    Disk(Arc<SegmentFile>),
}

/// A buffer file that disappears when nothing refers to it any more, so a
/// clip being saved keeps its footage even after the buffer has moved on.
#[derive(Debug)]
struct SegmentFile {
    path: PathBuf,
}

impl Drop for SegmentFile {
    fn drop(&mut self) {
        // Left-overs are removed on the next start anyway.
        let _ = fs::remove_file(&self.path);
    }
}

#[derive(Debug, Clone)]
pub struct Group {
    samples: Vec<Sample>,
    data: Data,
    len: usize,
    /// Sound is small, about 20 kB a second, so it stays in memory even
    /// when the video goes to disk.
    audio: Vec<AudioSample>,
    audio_bytes: Vec<u8>,
}

impl Group {
    pub(super) fn new() -> Self {
        Self {
            samples: Vec::new(),
            data: Data::Memory(Vec::new()),
            len: 0,
            audio: Vec::new(),
            audio_bytes: Vec::new(),
        }
    }

    /// Appends a frame of sound and returns how many bytes it took.
    pub(super) fn push_audio(&mut self, frame: &AudioFrame) -> usize {
        self.audio.push(AudioSample {
            pts: frame.pts,
            size: frame.data.len() as u32,
        });
        self.audio_bytes.extend_from_slice(&frame.data);
        frame.data.len()
    }

    /// Appends a frame and returns how many bytes it took.
    pub(super) fn push(
        &mut self,
        codec: Codec,
        frame: &EncodedFrame,
        params: &mut ParameterSets,
    ) -> usize {
        let Data::Memory(bytes) = &mut self.data else {
            return 0;
        };
        let size = nal::append_length_prefixed(codec, &frame.data, params, bytes);
        self.samples.push(Sample {
            pts: frame.pts,
            size: size as u32,
            keyframe: frame.keyframe,
        });
        self.len += size;
        size
    }

    pub(super) fn shrink(&mut self) {
        if let Data::Memory(bytes) = &mut self.data {
            bytes.shrink_to_fit();
        }
        self.samples.shrink_to_fit();
        self.audio.shrink_to_fit();
        self.audio_bytes.shrink_to_fit();
    }

    pub(super) fn move_to_disk(&mut self, path: PathBuf) -> io::Result<()> {
        if let Data::Memory(bytes) = &self.data {
            // Constructed first so a half written file is cleaned up too.
            let file = SegmentFile { path };
            fs::write(&file.path, bytes)?;
            self.data = Data::Disk(Arc::new(file));
        }
        Ok(())
    }

    pub fn samples(&self) -> &[Sample] {
        &self.samples
    }

    pub fn audio(&self) -> &[AudioSample] {
        &self.audio
    }

    /// Size of the sound in bytes.
    pub fn audio_len(&self) -> usize {
        self.audio_bytes.len()
    }

    /// Writes the frames of sound, in order.
    pub fn write_audio_to(&self, out: &mut impl Write) -> io::Result<()> {
        out.write_all(&self.audio_bytes)
    }

    pub fn start(&self) -> Duration {
        self.samples.first().map_or(Duration::ZERO, |s| s.pts)
    }

    /// Presentation time of the last frame.
    pub fn end(&self) -> Duration {
        self.samples.last().map_or(Duration::ZERO, |s| s.pts)
    }

    /// Size of the video in bytes, wherever it lives.
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub(super) fn memory_len(&self) -> usize {
        let video = match self.data {
            Data::Memory(_) => self.len,
            Data::Disk(_) => 0,
        };
        video + self.audio_bytes.len()
    }

    /// Writes the length-prefixed frames, in order.
    pub fn write_to(&self, out: &mut impl Write) -> io::Result<()> {
        match &self.data {
            Data::Memory(bytes) => out.write_all(bytes),
            Data::Disk(file) => {
                let copied = io::copy(&mut fs::File::open(&file.path)?, out)?;
                if copied == self.len as u64 {
                    Ok(())
                } else {
                    Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "A buffer file on disk was changed while saving",
                    ))
                }
            }
        }
    }
}

/// Creates the buffer directory and deletes only Malve's own old files.
pub(super) fn prepare_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == EXTENSION) {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}
