use std::path::PathBuf;
use std::time::Duration;

use super::*;
use crate::buffer::{Limits, ReplayBuffer, Storage};
use crate::media::{Codec, EncodedFrame, StreamInfo};

const FPS: u32 = 10;

fn info() -> StreamInfo {
    StreamInfo {
        codec: Codec::H264,
        width: 640,
        height: 360,
        fps: FPS,
        bitrate: 1_000_000,
        audio: None,
    }
}

/// Frame `index` of a stream with one keyframe per second. The payload
/// carries the index so copies can be checked.
fn frame(index: u32) -> EncodedFrame {
    let keyframe = index.is_multiple_of(FPS);
    let mut data = Vec::new();
    if keyframe {
        data.extend_from_slice(&[0, 0, 0, 1, 0x67, 0x64, 0, 0x28]);
        data.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xee]);
    }
    data.extend_from_slice(&[
        0,
        0,
        0,
        1,
        if keyframe { 0x65 } else { 0x41 },
        index as u8,
        9,
    ]);
    EncodedFrame {
        pts: Duration::from_millis(u64::from(index) * 100),
        keyframe,
        data,
    }
}

fn temp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("malve-{name}-{}.mp4", std::process::id()))
}

fn written(name: &str, frames: u32) -> PathBuf {
    let limits = Limits {
        window: Duration::from_secs(60),
        memory_bytes: usize::MAX,
    };
    let mut buffer = ReplayBuffer::new(limits, Storage::Memory).unwrap();
    buffer.reset(info());
    for index in 0..frames {
        buffer.push(&frame(index)).unwrap();
    }
    let path = temp(name);
    write_clip(&path, &buffer.snapshot().unwrap()).unwrap();
    path
}

#[test]
fn reads_back_what_it_wrote() {
    let path = written("read", 45);
    let movie = probe(&path).unwrap();
    assert_eq!((movie.width, movie.height), (640, 360));
    assert_eq!(movie.duration, Duration::from_millis(4500));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn trim_starts_on_the_keyframe_before() {
    let source = written("trim-in", 50);
    let target = temp("trim-out");
    let length = trim(
        &source,
        &target,
        Duration::from_millis(2500),
        Duration::from_millis(4000),
    )
    .unwrap();
    // From the keyframe at 2 s up to 4 s.
    assert_eq!(length, Duration::from_secs(2));
    assert_eq!(probe(&target).unwrap().duration, Duration::from_secs(2));
    // The first frame of the cut is source frame 20.
    let bytes = std::fs::read(&target).unwrap();
    let media = bytes.windows(4).position(|w| w == b"mdat").unwrap() + 4;
    assert_eq!(bytes[media..media + 7], [0, 0, 0, 3, 0x65, 20, 9]);
    std::fs::remove_file(source).unwrap();
    std::fs::remove_file(target).unwrap();
}

#[test]
fn rejects_empty_cuts_and_other_files() {
    let source = written("bad", 20);
    let target = temp("bad-out");
    let second = Duration::from_secs(1);
    assert!(trim(&source, &target, second, second).is_err());
    assert!(!target.exists());
    std::fs::write(&source, b"\0\0\0\x08moovnot really a movie").unwrap();
    assert!(probe(&source).is_err());
    std::fs::write(&source, [0xff; 64]).unwrap();
    assert!(probe(&source).is_err());
    std::fs::remove_file(source).unwrap();
}

#[test]
fn a_streamed_recording_can_be_read() {
    let path = temp("stream");
    let mut writer = StreamWriter::create(&path, info()).unwrap();
    // Starts mid group: everything before the keyframe is dropped.
    for index in 5..40 {
        writer.push(&frame(index)).unwrap();
    }
    assert!(!path.exists());
    let (done, duration, _) = writer.finish().unwrap();
    assert_eq!(duration, Duration::from_secs(3));
    assert_eq!(probe(&done).unwrap().duration, Duration::from_secs(3));
    std::fs::remove_file(done).unwrap();
}

#[test]
fn an_empty_recording_leaves_no_file() {
    let path = temp("empty");
    let writer = StreamWriter::create(&path, info()).unwrap();
    assert!(writer.finish().is_err());
    assert!(!path.exists() && !partial_path(&path).exists());
}
