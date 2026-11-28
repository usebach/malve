//! The MP4 box tree (ISO/IEC 14496-12) for a video track and, when there is
//! sound, an audio track beside it.

/// Movie header time scale.
const MOVIE_TIMESCALE: u32 = 1_000;

/// One frame in the index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Entry {
    /// In ticks of the track's time scale.
    pub duration: u32,
    pub size: u32,
    pub keyframe: bool,
    /// Where the frame starts, counted from the first byte of footage.
    pub offset: u64,
}

/// What kind of media a track carries, with what only that kind has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Video { width: u32, height: u32 },
}

/// Everything the index of a file says about one track.
#[derive(Debug, Clone)]
pub(super) struct Track {
    pub kind: Kind,
    /// Ticks per second.
    pub timescale: u32,
    /// The complete codec description box, such as `avc1`.
    pub codec: Vec<u8>,
    pub frames: Vec<Entry>,
}

impl Track {
    pub fn ticks(&self) -> u64 {
        self.frames.iter().map(|f| u64::from(f.duration)).sum()
    }

    /// Gives the frames offsets one after another from `start`, for footage
    /// written back to back. Returns where the next byte would go.
    pub fn place(&mut self, mut start: u64) -> u64 {
        for frame in &mut self.frames {
            frame.offset = start;
            start += u64::from(frame.size);
        }
        start
    }

    /// The track's length in movie ticks.
    fn movie_ticks(&self) -> u64 {
        self.ticks() * u64::from(MOVIE_TIMESCALE) / u64::from(self.timescale.max(1))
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
pub(super) fn full(name: &[u8; 4], version: u8, flags: u32, content: &[&[u8]]) -> Vec<u8> {
    let head = (u32::from(version) << 24 | flags).to_be_bytes();
    let mut parts = vec![&head[..]];
    parts.extend_from_slice(content);
    boxed(name, &parts)
}

pub(super) fn u32s(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

/// The file type box, naming the video codec as a compatible brand.
pub(super) fn file_type(video: &Track) -> Vec<u8> {
    let codec = video.codec.get(4..8).unwrap_or(b"avc1");
    boxed(b"ftyp", &[b"isom", &u32s(&[0x200]), b"isomiso2mp41", codec])
}

/// Bytes of footage the tracks point into.
fn media_bytes(tracks: &[Track]) -> u64 {
    tracks
        .iter()
        .flat_map(|t| &t.frames)
        .map(|f| f.offset + u64::from(f.size))
        .max()
        .unwrap_or(0)
}

/// Everything up to the first byte of footage, with the index in front. The
/// first track names the file type.
pub(super) fn header(tracks: &[Track]) -> Vec<u8> {
    let ftyp = tracks.first().map(file_type).unwrap_or_default();
    let media = media_bytes(tracks);
    // Offsets need 64 bits only once the file passes 4 GiB.
    let large = media > u64::from(u32::MAX) - (64 << 20);
    let mdat_header = if large { 16 } else { 8 };

    // The movie box holds the footage offset, and its size does not depend on
    // the value, so build it once to measure and once for real.
    let measured = movie(tracks, 0, large).len();
    let base = (ftyp.len() + measured + mdat_header) as u64;

    let mut out = ftyp;
    out.extend_from_slice(&movie(tracks, base, large));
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

const IDENTITY: [u32; 9] = [0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000];

/// The `moov` box for footage that starts at `base` in the file.
pub(super) fn movie(tracks: &[Track], base: u64, large: bool) -> Vec<u8> {
    let duration = tracks.iter().map(Track::movie_ticks).max().unwrap_or(0) as u32;
    let mvhd = full(
        b"mvhd",
        0,
        0,
        &[
            &u32s(&[0, 0, MOVIE_TIMESCALE, duration, 0x10000]),
            &[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], // volume and reserved
            &u32s(&IDENTITY),
            &[0; 24],
            &u32s(&[tracks.len() as u32 + 1]), // next track id
        ],
    );
    let traks: Vec<Vec<u8>> = (1..)
        .zip(tracks)
        .map(|(id, track)| trak(track, id, base, large))
        .collect();
    let mut parts: Vec<&[u8]> = vec![&mvhd];
    parts.extend(traks.iter().map(Vec::as_slice));
    boxed(b"moov", &parts)
}

fn trak(track: &Track, id: u32, base: u64, large: bool) -> Vec<u8> {
    let duration = track.movie_ticks() as u32;
    let Kind::Video { width, height } = track.kind;
    let tkhd = full(
        b"tkhd",
        0,
        7, // enabled, in movie, in preview
        &[
            &u32s(&[0, 0, id, 0, duration, 0, 0]),
            &[0; 8], // layer, group, volume, reserved
            &u32s(&IDENTITY),
            &u32s(&[width << 16, height << 16]),
        ],
    );
    let mdhd = full(
        b"mdhd",
        1,
        0,
        &[
            &[0; 16], // creation and modification time
            &track.timescale.to_be_bytes(),
            &track.ticks().to_be_bytes(),
            &[0x55, 0xc4, 0, 0], // language "und"
        ],
    );
    let hdlr = full(
        b"hdlr",
        0,
        0,
        &[&[0; 4], b"vide", &[0; 12], b"Malve Video\0"],
    );
    let header = full(b"vmhd", 0, 1, &[&[0; 8]]);
    let url = full(b"url ", 0, 1, &[]);
    let dinf = boxed(b"dinf", &[&full(b"dref", 0, 0, &[&u32s(&[1]), &url])]);
    let minf = boxed(
        b"minf",
        &[&header, &dinf, &sample_table(track, base, large)],
    );
    let mdia = boxed(b"mdia", &[&mdhd, &hdlr, &minf]);
    boxed(b"trak", &[&tkhd, &mdia])
}

/// Frames that sit back to back form one chunk: (offset, frames in it).
fn chunks(frames: &[Entry]) -> Vec<(u64, u32)> {
    let mut chunks: Vec<(u64, u32)> = Vec::new();
    let mut end = None;
    for frame in frames {
        match chunks.last_mut() {
            Some((_, count)) if end == Some(frame.offset) => *count += 1,
            _ => chunks.push((frame.offset, 1)),
        }
        end = Some(frame.offset + u64::from(frame.size));
    }
    chunks
}

fn sample_table(track: &Track, base: u64, large: bool) -> Vec<u8> {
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
    // Without a keyframe table every frame counts as one, as audio needs.
    let stss = (keyframes.len() < frames.len()).then(|| {
        full(
            b"stss",
            0,
            0,
            &[&u32s(&[keyframes.len() as u32]), &u32s(&keyframes)],
        )
    });

    let chunks = chunks(frames);
    // Which chunks hold how many frames: (first chunk, frames, description),
    // with a row only where the count changes.
    let mut rows: Vec<u32> = Vec::new();
    for (number, &(_, frames)) in (1..).zip(&chunks) {
        if rows.len() < 3 || rows[rows.len() - 2] != frames {
            rows.extend_from_slice(&[number, frames, 1]);
        }
    }
    let stsc = full(
        b"stsc",
        0,
        0,
        &[&u32s(&[rows.len() as u32 / 3]), &u32s(&rows)],
    );
    let sizes: Vec<u32> = frames.iter().map(|f| f.size).collect();
    let stsz = full(b"stsz", 0, 0, &[&u32s(&[0, count]), &u32s(&sizes)]);
    let starts = chunks.iter().map(|&(offset, _)| base + offset);
    let offsets = if large {
        let wide: Vec<u8> = starts.flat_map(u64::to_be_bytes).collect();
        full(b"co64", 0, 0, &[&u32s(&[chunks.len() as u32]), &wide])
    } else {
        let narrow: Vec<u32> = starts.map(|o| o as u32).collect();
        full(
            b"stco",
            0,
            0,
            &[&u32s(&[chunks.len() as u32]), &u32s(&narrow)],
        )
    };
    let mut parts: Vec<&[u8]> = vec![&stsd, &stts];
    if let Some(stss) = &stss {
        parts.push(stss);
    }
    parts.extend_from_slice(&[&stsc, &stsz, &offsets]);
    boxed(b"stbl", &parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(offset: u64, size: u32) -> Entry {
        Entry {
            duration: 1,
            size,
            keyframe: true,
            offset,
        }
    }

    #[test]
    fn frames_back_to_back_share_a_chunk() {
        let frames = [entry(0, 5), entry(5, 5), entry(100, 2), entry(102, 2)];
        assert_eq!(chunks(&frames), [(0, 2), (100, 2)]);
    }

    #[test]
    fn places_frames_one_after_another() {
        let mut track = Track {
            kind: Kind::Video {
                width: 1,
                height: 1,
            },
            timescale: 10,
            codec: Vec::new(),
            frames: vec![entry(0, 3), entry(0, 4)],
        };
        assert_eq!(track.place(10), 17);
        assert_eq!(chunks(&track.frames), [(10, 2)]);
    }
}
