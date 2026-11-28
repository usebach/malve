//! Writes a [`Clip`] as an MP4 file without re-encoding anything.
//!
//! The index goes in front of the footage, so players and browsers can start
//! right away. Nothing here depends on the operating system.

mod boxes;
mod codec;

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;

use crate::buffer::Clip;

/// Writes the clip to `path`. The file appears only once it is complete.
pub fn write_clip(path: &Path, clip: &Clip) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let partial = path.with_extension("mp4.part");
    let result = write_file(&partial, clip).and_then(|()| fs::rename(&partial, path));
    if result.is_err() {
        let _ = fs::remove_file(&partial);
    }
    result
}

fn write_file(path: &Path, clip: &Clip) -> io::Result<()> {
    let mut out = BufWriter::with_capacity(1 << 20, File::create(path)?);
    out.write_all(&boxes::header(clip))?;
    for group in &clip.groups {
        group.write_to(&mut out)?;
    }
    out.into_inner()?.sync_data()
}
