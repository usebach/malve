//! Reads the index of an MP4 file with one video track, which covers every
//! file Malve writes. Files are treated as untrusted: every length is checked.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

use super::boxes::{Entry, Track};

/// A larger index than this is not a clip.
const MAX_INDEX: u64 = 64 << 20;
const MAX_FRAMES: usize = 5_000_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MovieInfo {
    pub duration: Duration,
    pub width: u32,
    pub height: u32,
}

/// Duration and size of a clip.
pub fn probe(path: &Path) -> io::Result<MovieInfo> {
    let (track, _) = open(path, &mut File::open(path)?)?;
    Ok(MovieInfo {
        duration: duration(track.ticks(), track.timescale),
        width: track.width,
        height: track.height,
    })
}

pub(super) fn duration(ticks: u64, timescale: u32) -> Duration {
    Duration::from_secs_f64(ticks as f64 / f64::from(timescale.max(1)))
}

fn bad(path: &Path) -> io::Error {
    let text = format!("{} is not an MP4 file Malve can read", path.display());
    io::Error::new(io::ErrorKind::InvalidData, text)
}

/// The track and, for every frame, where its bytes start in the file.
pub(super) fn open(path: &Path, file: &mut File) -> io::Result<(Track, Vec<u64>)> {
    let length = file.metadata()?.len();
    let mut position = 0u64;
    while position + 8 <= length {
        file.seek(SeekFrom::Start(position))?;
        let mut head = [0; 16];
        file.read_exact(&mut head[..8])?;
        let mut size = u64::from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]));
        let mut header = 8;
        if size == 1 {
            file.read_exact(&mut head[8..16])?;
            let mut wide = [0; 8];
            wide.copy_from_slice(&head[8..16]);
            size = u64::from_be_bytes(wide);
            header = 16;
        }
        if size < header || size > length - position {
            return Err(bad(path));
        }
        if &head[4..8] == b"moov" {
            if size > MAX_INDEX {
                return Err(bad(path));
            }
            let mut body = vec![0; (size - header) as usize];
            file.read_exact(&mut body)?;
            let (track, offsets) = parse(&body).ok_or_else(|| bad(path))?;
            let ends_inside = offsets.iter().zip(&track.frames).all(|(&o, f)| {
                o.checked_add(u64::from(f.size))
                    .is_some_and(|e| e <= length)
            });
            return ends_inside
                .then_some((track, offsets))
                .ok_or_else(|| bad(path));
        }
        position += size;
    }
    Err(bad(path))
}

/// The content of the first child box called `name`.
fn child<'a>(mut data: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
    while data.len() >= 8 {
        let size = word(data, 0)? as usize;
        let body = data.get(8..size)?;
        if &data[4..8] == name {
            return Some(body);
        }
        data = &data[size..];
    }
    None
}

fn word(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn long(data: &[u8], at: usize) -> Option<u64> {
    Some(u64::from(word(data, at)?) << 32 | u64::from(word(data, at + 4)?))
}

/// A table: version and flags, a count, then `count` rows of `width` words.
fn table(data: &[u8], width: usize) -> Option<Vec<u32>> {
    let count = word(data, 4)? as usize;
    if count > MAX_FRAMES {
        return None;
    }
    (0..count * width).map(|i| word(data, 8 + i * 4)).collect()
}

fn parse(moov: &[u8]) -> Option<(Track, Vec<u64>)> {
    // The first track whose handler says it is video.
    let mut rest = moov;
    let (trak, mdia) = loop {
        let size = word(rest, 0)? as usize;
        let body = rest.get(8..size)?;
        if rest.get(4..8) == Some(b"trak")
            && let Some(mdia) = child(body, b"mdia")
            && child(mdia, b"hdlr").and_then(|h| h.get(8..12)) == Some(b"vide")
        {
            break (body, mdia);
        }
        rest = rest.get(size.max(8)..)?;
    };
    let tkhd = child(trak, b"tkhd")?;
    // Width and height are the last two words, as 16.16 numbers.
    let width = word(tkhd, tkhd.len().checked_sub(8)?)? >> 16;
    let height = word(tkhd, tkhd.len().checked_sub(4)?)? >> 16;
    let mdhd = child(mdia, b"mdhd")?;
    let timescale = word(mdhd, if *mdhd.first()? == 1 { 20 } else { 12 })?;
    let stbl = child(child(mdia, b"minf")?, b"stbl")?;

    let stsd = child(stbl, b"stsd")?;
    let codec_size = word(stsd, 8)? as usize;
    let codec = stsd.get(8..8usize.checked_add(codec_size)?)?.to_vec();

    let stsz = child(stbl, b"stsz")?;
    let (fixed, count) = (word(stsz, 4)?, word(stsz, 8)? as usize);
    if count > MAX_FRAMES {
        return None;
    }
    let sizes: Vec<u32> = match fixed {
        0 => (0..count)
            .map(|i| word(stsz, 12 + i * 4))
            .collect::<Option<_>>()?,
        size => vec![size; count],
    };

    let mut durations = Vec::with_capacity(count);
    for run in table(child(stbl, b"stts")?, 2)?.as_chunks::<2>().0 {
        let n = (run[0] as usize).min(count - durations.len());
        durations.extend(std::iter::repeat_n(run[1], n));
    }
    if durations.len() != count {
        return None;
    }
    // Without a keyframe table every frame is one.
    let mut keyframes = vec![child(stbl, b"stss").is_none(); count];
    if let Some(stss) = child(stbl, b"stss") {
        for number in table(stss, 1)? {
            *keyframes.get_mut((number as usize).checked_sub(1)?)? = true;
        }
    }

    let chunks: Vec<u64> = match child(stbl, b"stco") {
        Some(stco) => table(stco, 1)?.into_iter().map(u64::from).collect(),
        None => {
            let co64 = child(stbl, b"co64")?;
            let n = (word(co64, 4)? as usize).min(MAX_FRAMES);
            (0..n)
                .map(|i| long(co64, 8 + i * 8))
                .collect::<Option<_>>()?
        }
    };
    // Which chunks hold how many frames: (first chunk, frames, description).
    let runs = table(child(stbl, b"stsc")?, 3)?;
    let mut offsets = Vec::with_capacity(count);
    let mut run = 0;
    for (index, &start) in chunks.iter().enumerate() {
        while runs
            .get((run + 1) * 3)
            .is_some_and(|&first| first as usize <= index + 1)
        {
            run += 1;
        }
        let mut offset = start;
        for _ in 0..*runs.get(run * 3 + 1)? {
            let Some(&size) = sizes.get(offsets.len()) else {
                break;
            };
            offsets.push(offset);
            offset = offset.checked_add(u64::from(size))?;
        }
    }
    if offsets.len() != count {
        return None;
    }
    let frames = (0..count)
        .map(|i| Entry {
            duration: durations[i],
            size: sizes[i],
            keyframe: keyframes[i],
        })
        .collect();
    Some((
        Track {
            width,
            height,
            timescale,
            codec,
            frames,
        },
        offsets,
    ))
}
