use std::time::Duration;

use super::*;
use crate::media::{Codec, EncodedFrame};

fn frame(index: u32) -> CaptureEvent {
    let keyframe = index.is_multiple_of(10);
    let mut data = Vec::new();
    if keyframe {
        data.extend_from_slice(&[0, 0, 0, 1, 0x67, 0x64, 0, 0x28]);
        data.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xee]);
    }
    data.extend_from_slice(&[0, 0, 0, 1, if keyframe { 0x65 } else { 0x41 }, 1]);
    CaptureEvent::Frame(EncodedFrame {
        pts: Duration::from_millis(u64::from(index) * 100),
        keyframe,
        data,
    })
}

#[test]
fn saves_clips_and_recordings() {
    let folder = std::env::temp_dir().join(format!("malve-engine-{}", std::process::id()));
    let options = EngineOptions {
        limits: Limits {
            window: Duration::from_secs(30),
            memory_bytes: usize::MAX,
        },
        storage: Storage::Memory,
        output_folder: folder.clone(),
        file_name: "test".into(),
    };
    let (engine, notices) = Engine::start(options).unwrap();
    let remote = engine.remote();
    let mut sink = engine.sink();
    sink(CaptureEvent::Started(StreamInfo {
        codec: Codec::H264,
        width: 64,
        height: 64,
        fps: 10,
        bitrate: 1_000_000,
        audio: None,
    }));
    remote.record(true);
    for index in 0..100 {
        sink(frame(index));
    }
    assert_eq!(remote.status().recording, Some(Duration::from_secs(10)));
    remote.record(false);
    remote.save(Some(Duration::from_secs(3)));
    assert_eq!(remote.status().recording, None);

    let mut lengths: Vec<Duration> = (0..2)
        .map(|_| match notices.recv().unwrap() {
            Notice::Saved { duration, .. } => duration,
            other => panic!("{other:?}"),
        })
        .collect();
    lengths.sort();
    // The clip starts on the keyframe before the last three seconds.
    assert_eq!(lengths, [Duration::from_secs(4), Duration::from_secs(10)]);
    drop(engine);
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
    std::fs::remove_dir_all(folder).unwrap();
}
