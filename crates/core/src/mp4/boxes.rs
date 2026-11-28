//! The MP4 box tree for a single video track (ISO/IEC 14496-12).

use std::time::Duration;

use crate::buffer::{Clip, frame_duration};

use super::codec;

/// Ticks per second. Divides evenly by all common frame rates.
const TIMESCALE: u32 = 90_000;
/// Movie header time scale.
const MOVIE_TIMESCALE: u32 = 1_000;

/// A box: four byte length, four letter name, content.
pub(super) fn boxed(name: &[u8; 4], content: &[&[u8]]) -> Vec<u8> {
    let size = 8 + content.iter().map(|c| c.len()).sum::<usize>();
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(&(size as u32).to_be_bytes());
    out.extend_from_slice(name);
    for part in content {
        out.extend_from_slice(part);
    }
    out
}

/// A box with a version and flags word in front of its content.
fn full(name: &[u8; 4], version: u8, flags: u32, content: &[&[u8]]) -> Vec<u8> {
    let head = (u32::from(version) << 24 | flags).to_be_bytes();
    let mut parts = vec![&head[..]];
    parts.extend_from_slice(content);
    boxed(name, &parts)
}

pub(super) fn u32s(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

fn ticks(time: Duration) -> u64 {
    ((time.as_nanos() * u128::from(TIMESCALE) + 500_000_000) / 1_000_000_000) as u64
}

/// Per frame durations, sizes and keyframe numbers.
struct Index {
    durations: Vec<u32>,
    sizes: Vec<u32>,
    keyframes: Vec<u32>,
    total: u64,
}

impl Index {
    fn new(clip: &Clip) -> Self {
        let samples = clip.groups.iter().flat_map(|g| g.samples());
        let samples: Vec<_> = samples.collect();
        let first = samples.first().map_or(Duration::ZERO, |s| s.pts);
        // Round positions, not lengths, so errors never add up.
        let at = |i: usize| ticks(samples[i].pts.saturating_sub(first));
        let last = ticks(frame_duration(clip.info.fps)).max(1);
        let durations: Vec<u32> = (0..samples.len())
            .map(|i| match samples.get(i + 1) {
                Some(_) => at(i + 1).saturating_sub(at(i)) as u32,
                None => last as u32,
            })
            .collect();
        Self {
            total: durations.iter().map(|&d| u64::from(d)).sum(),
            durations,
            sizes: samples.iter().map(|s| s.size).collect(),
            keyframes: (1..)
                .zip(&samples)
                .filter(|(_, s)| s.keyframe)
                .map(|(number, _)| number)
                .collect(),
        }
    }
}

/// Everything up to the first byte of footage.
pub(super) fn header(clip: &Clip) -> Vec<u8> {
    let index = Index::new(clip);
    let ftyp = boxed(
        b"ftyp",
        &[
            b"isom",
            &u32s(&[0x200]),
            b"isomiso2mp41",
            codec::brand(clip),
        ],
    );
    let media = clip.bytes();
    // Offsets need 64 bits only once the file passes 4 GiB.
    let large = media > u64::from(u32::MAX) - (64 << 20);
    let mdat_header = if large { 16 } else { 8 };

    // The movie box holds the footage offset, and its size does not depend on
    // the value, so build it once to measure and once for real.
    let measured = moov(clip, &index, 0, large).len();
    let offset = (ftyp.len() + measured + mdat_header) as u64;

    let mut out = ftyp;
    out.extend_from_slice(&moov(clip, &index, offset, large));
    if large {
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(b"mdat");
        out.extend_from_slice(&(media + 16).to_be_bytes());
    } else {
        out.extend_from_slice(&((media + 8) as u32).to_be_bytes());
        out.extend_from_slice(b"mdat");
    }
    out
}

fn moov(clip: &Clip, index: &Index, offset: u64, large: bool) -> Vec<u8> {
    let movie_duration = (index.total * u64::from(MOVIE_TIMESCALE) / u64::from(TIMESCALE)) as u32;
    let identity = u32s(&[0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000]);
    let (width, height) = (clip.info.width, clip.info.height);

    let mvhd = full(
        b"mvhd",
        0,
        0,
        &[
            &u32s(&[0, 0, MOVIE_TIMESCALE, movie_duration, 0x10000]),
            &[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], // volume and reserved
            &identity,
            &[0; 24],
            &u32s(&[2]), // next track id
        ],
    );
    let tkhd = full(
        b"tkhd",
        0,
        7, // enabled, in movie, in preview
        &[
            &u32s(&[0, 0, 1, 0, movie_duration, 0, 0]),
            &[0; 8], // layer, group, volume, reserved
            &identity,
            &u32s(&[width << 16, height << 16]),
        ],
    );
    let mdhd = full(
        b"mdhd",
        1,
        0,
        &[
            &[0; 16], // creation and modification time
            &TIMESCALE.to_be_bytes(),
            &index.total.to_be_bytes(),
            &[0x55, 0xc4, 0, 0], // language "und"
        ],
    );
    let hdlr = full(
        b"hdlr",
        0,
        0,
        &[&[0; 4], b"vide", &[0; 12], b"Malve Video\0"],
    );
    let url = full(b"url ", 0, 1, &[]);
    let dinf = boxed(b"dinf", &[&full(b"dref", 0, 0, &[&u32s(&[1]), &url])]);
    let vmhd = full(b"vmhd", 0, 1, &[&[0; 8]]);
    let minf = boxed(
        b"minf",
        &[&vmhd, &dinf, &sample_table(clip, index, offset, large)],
    );
    let mdia = boxed(b"mdia", &[&mdhd, &hdlr, &minf]);
    let trak = boxed(b"trak", &[&tkhd, &mdia]);
    boxed(b"moov", &[&mvhd, &trak])
}

fn sample_table(clip: &Clip, index: &Index, offset: u64, large: bool) -> Vec<u8> {
    let count = index.sizes.len() as u32;
    let stsd = full(b"stsd", 0, 0, &[&u32s(&[1]), &codec::sample_entry(clip)]);

    // Run length encoded: (how many frames, how long each).
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for &duration in &index.durations {
        match runs.last_mut() {
            Some((n, d)) if *d == duration => *n += 1,
            _ => runs.push((1, duration)),
        }
    }
    let runs: Vec<u32> = runs.iter().flat_map(|&(n, d)| [n, d]).collect();
    let stts = full(
        b"stts",
        0,
        0,
        &[&u32s(&[runs.len() as u32 / 2]), &u32s(&runs)],
    );
    let stss = full(
        b"stss",
        0,
        0,
        &[
            &u32s(&[index.keyframes.len() as u32]),
            &u32s(&index.keyframes),
        ],
    );
    // All frames sit back to back, so a single chunk describes them.
    let stsc = full(b"stsc", 0, 0, &[&u32s(&[1, 1, count, 1])]);
    let stsz = full(b"stsz", 0, 0, &[&u32s(&[0, count]), &u32s(&index.sizes)]);
    let chunks = if large {
        full(b"co64", 0, 0, &[&u32s(&[1]), &offset.to_be_bytes()])
    } else {
        full(b"stco", 0, 0, &[&u32s(&[1, offset as u32])])
    };
    boxed(b"stbl", &[&stsd, &stts, &stss, &stsc, &stsz, &chunks])
}
