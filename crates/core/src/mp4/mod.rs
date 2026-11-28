//! Writes, reads and trims MP4 files without ever re-encoding. Nothing here
//! depends on the operating system.

mod boxes;
mod codec;
mod read;
mod stream;
#[cfg(test)]
mod tests;
mod trim;

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub use read::{MovieInfo, probe};
pub use stream::StreamWriter;
pub use trim::trim;

use crate::buffer::{Clip, frame_duration};
use boxes::{Entry, Kind, Track};

/// Ticks per second. Divides evenly by all common frame rates.
const TIMESCALE: u32 = 90_000;

fn ticks(time: Duration) -> u64 {
    ((time.as_nanos() * u128::from(TIMESCALE) + 500_000_000) / 1_000_000_000) as u64
}

/// Writes the clip to `path`. The file appears only once it is complete.
pub fn write_clip(path: &Path, clip: &Clip) -> io::Result<()> {
    let mut track = track_of(clip);
    track.place(0);
    write_atomically(path, |out| {
        out.write_all(&boxes::header(&[track]))?;
        for group in &clip.groups {
            group.write_to(out)?;
        }
        Ok(())
    })
}

/// The name a file has while it is still being written.
fn partial_path(path: &Path) -> PathBuf {
    path.with_extension("mp4.part")
}

fn write_atomically(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>,
) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let partial = partial_path(path);
    let result = File::create(&partial)
        .and_then(|file| {
            let mut out = BufWriter::with_capacity(1 << 20, file);
            write(&mut out)?;
            out.into_inner()?.sync_data()
        })
        .and_then(|()| fs::rename(&partial, path));
    if result.is_err() {
        let _ = fs::remove_file(&partial);
    }
    result
}

fn track_of(clip: &Clip) -> Track {
    let samples: Vec<_> = clip.groups.iter().flat_map(|g| g.samples()).collect();
    let first = samples.first().map_or(Duration::ZERO, |s| s.pts);
    // Round positions, not lengths, so errors never add up.
    let at = |i: usize| ticks(samples[i].pts.saturating_sub(first));
    let last = ticks(frame_duration(clip.info.fps)).max(1) as u32;
    Track {
        kind: Kind::Video {
            width: clip.info.width,
            height: clip.info.height,
        },
        timescale: TIMESCALE,
        codec: codec::sample_entry(&clip.info, &clip.params),
        frames: (0..samples.len())
            .map(|i| Entry {
                duration: match samples.get(i + 1) {
                    Some(_) => at(i + 1).saturating_sub(at(i)) as u32,
                    None => last,
                },
                size: samples[i].size,
                keyframe: samples[i].keyframe,
                offset: 0,
            })
            .collect(),
    }
}
