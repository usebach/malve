//! The MP4 box tree for a single video track (ISO/IEC 14496-12).

/// Movie header time scale.
const MOVIE_TIMESCALE: u32 = 1_000;

/// One frame in the index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Entry {
    /// In ticks of the track's time scale.
    pub duration: u32,
    pub size: u32,
    pub keyframe: bool,
}

/// Everything the index of a file says about its video.
#[derive(Debug, Clone)]
pub(super) struct Track {
    pub width: u32,
    pub height: u32,
    /// Ticks per second.
    pub timescale: u32,
    /// The complete codec description box (`avc1` or `hvc1`).
    pub codec: Vec<u8>,
    pub frames: Vec<Entry>,
}

impl Track {
    pub fn ticks(&self) -> u64 {
        self.frames.iter().map(|f| u64::from(f.duration)).sum()
    }

    pub fn bytes(&self) -> u64 {
        self.frames.iter().map(|f| u64::from(f.size)).sum()
    }
}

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

pub(super) fn file_type(track: &Track) -> Vec<u8> {
    let codec = track.codec.get(4..8).unwrap_or(b"avc1");
    boxed(b"ftyp", &[b"isom", &u32s(&[0x200]), b"isomiso2mp41", codec])
}

/// Everything up to the first byte of footage, with the index in front.
pub(super) fn header(track: &Track) -> Vec<u8> {
    let ftyp = file_type(track);
    let media = track.bytes();
    // Offsets need 64 bits only once the file passes 4 GiB.
    let large = media > u64::from(u32::MAX) - (64 << 20);
    let mdat_header = if large { 16 } else { 8 };

    // The movie box holds the footage offset, and its size does not depend on
    // the value, so build it once to measure and once for real.
    let measured = movie(track, 0, large).len();
    let offset = (ftyp.len() + measured + mdat_header) as u64;

    let mut out = ftyp;
    out.extend_from_slice(&movie(track, offset, large));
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

/// The `moov` box for footage that starts at `offset` in the file.
pub(super) fn movie(track: &Track, offset: u64, large: bool) -> Vec<u8> {
    let total = track.ticks();
    let movie_duration =
        (total * u64::from(MOVIE_TIMESCALE) / u64::from(track.timescale.max(1))) as u32;
    let identity = u32s(&[0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000]);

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
            &u32s(&[track.width << 16, track.height << 16]),
        ],
    );
    let mdhd = full(
        b"mdhd",
        1,
        0,
        &[
            &[0; 16], // creation and modification time
            &track.timescale.to_be_bytes(),
            &total.to_be_bytes(),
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
        &[&vmhd, &dinf, &sample_table(track, offset, large)],
    );
    let mdia = boxed(b"mdia", &[&mdhd, &hdlr, &minf]);
    let trak = boxed(b"trak", &[&tkhd, &mdia]);
    boxed(b"moov", &[&mvhd, &trak])
}

fn sample_table(track: &Track, offset: u64, large: bool) -> Vec<u8> {
    let frames = &track.frames;
    let count = frames.len() as u32;
    let stsd = full(b"stsd", 0, 0, &[&u32s(&[1]), &track.codec]);

    // Run length encoded: (how many frames, how long each).
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for frame in frames {
        match runs.last_mut() {
            Some((n, d)) if *d == frame.duration => *n += 1,
            _ => runs.push((1, frame.duration)),
        }
    }
    let runs: Vec<u32> = runs.iter().flat_map(|&(n, d)| [n, d]).collect();
    let stts = full(
        b"stts",
        0,
        0,
        &[&u32s(&[runs.len() as u32 / 2]), &u32s(&runs)],
    );

    let keyframes: Vec<u32> = (1..)
        .zip(frames)
        .filter(|(_, f)| f.keyframe)
        .map(|(number, _)| number)
        .collect();
    let stss = full(
        b"stss",
        0,
        0,
        &[&u32s(&[keyframes.len() as u32]), &u32s(&keyframes)],
    );
    // All frames sit back to back, so a single chunk describes them.
    let stsc = full(b"stsc", 0, 0, &[&u32s(&[1, 1, count, 1])]);
    let sizes: Vec<u32> = frames.iter().map(|f| f.size).collect();
    let stsz = full(b"stsz", 0, 0, &[&u32s(&[0, count]), &u32s(&sizes)]);
    let chunks = if large {
        full(b"co64", 0, 0, &[&u32s(&[1]), &offset.to_be_bytes()])
    } else {
        full(b"stco", 0, 0, &[&u32s(&[1, offset as u32])])
    };
    boxed(b"stbl", &[&stsd, &stts, &stss, &stsc, &stsz, &chunks])
}
