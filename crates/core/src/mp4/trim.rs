//! Cuts a part out of a clip by copying frames. A cut can only start on a
//! keyframe, so the result may begin up to one keyframe interval earlier.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::Duration;

use super::boxes::{self, Track};
use super::read;

/// Writes the part of `source` between `start` and `end` to `target`, and
/// returns how long it is.
pub fn trim(source: &Path, target: &Path, start: Duration, end: Duration) -> io::Result<Duration> {
    let mut file = File::open(source)?;
    let (track, offsets) = read::open(source, &mut file)?;
    let mut time = 0u64;
    let mut first = 0;
    let mut after = 0;
    let at = |d: Duration| (d.as_secs_f64() * f64::from(track.timescale)) as u64;
    let (start, end) = (at(start), at(end));
    for (index, frame) in track.frames.iter().enumerate() {
        if frame.keyframe && time <= start {
            first = index;
        }
        if time < end {
            after = index + 1;
        }
        time += u64::from(frame.duration);
    }
    if end <= start || after <= first {
        let text = "The end of the cut must be after its start";
        return Err(io::Error::new(io::ErrorKind::InvalidInput, text));
    }

    let cut = Track {
        frames: track.frames[first..after].to_vec(),
        codec: track.codec.clone(),
        ..track
    };
    super::write_atomically(target, |out| {
        out.write_all(&boxes::header(&cut))?;
        let mut buffer = Vec::new();
        for (frame, &offset) in cut.frames.iter().zip(&offsets[first..after]) {
            buffer.resize(frame.size as usize, 0);
            file.seek(SeekFrom::Start(offset))?;
            file.read_exact(&mut buffer)?;
            out.write_all(&buffer)?;
        }
        Ok(())
    })?;
    Ok(read::duration(cut.ticks(), cut.timescale))
}
