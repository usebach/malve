//! Writes a recording of unknown length: footage goes to disk as it arrives
//! and the index follows at the end.

use std::fs::{self, File};
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::boxes::{self, Entry, Kind, Track};
use super::{TIMESCALE, codec, ticks};
use crate::buffer::frame_duration;
use crate::media::{EncodedFrame, StreamInfo};
use crate::nal::{self, ParameterSets};

/// While it is written the file ends in `.part`. A recording interrupted by
/// a crash stays like that and cannot be played.
pub struct StreamWriter {
    path: PathBuf,
    info: StreamInfo,
    params: ParameterSets,
    out: Option<BufWriter<File>>,
    frames: Vec<Entry>,
    /// Position of the `mdat` box, whose length is filled in at the end.
    media_start: u64,
    first: Duration,
    last: Duration,
    scratch: Vec<u8>,
}

impl StreamWriter {
    pub fn create(path: &Path, info: StreamInfo) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = BufWriter::with_capacity(1 << 20, File::create(super::partial_path(path))?);
        let probe = Track {
            kind: Kind::Video {
                width: info.width,
                height: info.height,
            },
            timescale: TIMESCALE,
            codec: codec::sample_entry(&info, &ParameterSets::default()),
            frames: Vec::new(),
        };
        let file_type = boxes::file_type(&probe);
        out.write_all(&file_type)?;
        // A 64 bit length, so recordings may grow past 4 GiB.
        out.write_all(&1u32.to_be_bytes())?;
        out.write_all(b"mdat")?;
        out.write_all(&0u64.to_be_bytes())?;
        Ok(Self {
            path: path.to_path_buf(),
            info,
            params: ParameterSets::default(),
            out: Some(out),
            frames: Vec::new(),
            media_start: file_type.len() as u64,
            first: Duration::ZERO,
            last: Duration::ZERO,
            scratch: Vec::new(),
        })
    }

    /// Adds a frame. Frames before the first keyframe are left out.
    pub fn push(&mut self, frame: &EncodedFrame) -> io::Result<()> {
        if self.frames.is_empty() {
            if !frame.keyframe {
                return Ok(());
            }
            self.first = frame.pts;
        }
        self.scratch.clear();
        let size = nal::append_length_prefixed(
            self.info.codec,
            &frame.data,
            &mut self.params,
            &mut self.scratch,
        );
        if let Some(previous) = self.frames.last_mut() {
            let gap = ticks(frame.pts.saturating_sub(self.first))
                .saturating_sub(ticks(self.last.saturating_sub(self.first)));
            previous.duration = gap as u32;
        }
        if let Some(out) = self.out.as_mut() {
            out.write_all(&self.scratch)?;
        }
        self.last = frame.pts;
        self.frames.push(Entry {
            duration: ticks(frame_duration(self.info.fps)).max(1) as u32,
            size: size as u32,
            keyframe: frame.keyframe,
            offset: 0,
        });
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn duration(&self) -> Duration {
        match self.frames.is_empty() {
            true => Duration::ZERO,
            false => self.last.saturating_sub(self.first) + frame_duration(self.info.fps),
        }
    }

    /// Writes the index and gives the file its final name.
    pub fn finish(mut self) -> io::Result<(PathBuf, Duration, u64)> {
        let duration = self.duration();
        let Some(out) = self.out.take() else {
            return Err(io::Error::other("The recording was already closed"));
        };
        let partial = super::partial_path(&self.path);
        if self.frames.is_empty() || !self.params.is_complete(self.info.codec) {
            drop(out);
            let _ = fs::remove_file(&partial);
            return Err(io::Error::other("Nothing was recorded"));
        }
        let mut track = Track {
            kind: Kind::Video {
                width: self.info.width,
                height: self.info.height,
            },
            timescale: TIMESCALE,
            codec: codec::sample_entry(&self.info, &self.params),
            frames: std::mem::take(&mut self.frames),
        };
        let bytes = track.place(0);
        let base = self.media_start + 16;
        let large = base + bytes > u64::from(u32::MAX);
        let mut file = out.into_inner()?;
        file.write_all(&boxes::movie(&[track], base, large))?;
        file.seek(SeekFrom::Start(self.media_start + 8))?;
        file.write_all(&(bytes + 16).to_be_bytes())?;
        file.sync_data()?;
        drop(file);
        fs::rename(&partial, &self.path)?;
        Ok((self.path.clone(), duration, bytes))
    }
}
