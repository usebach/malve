use super::*;
use crate::media::AudioFrame;

const FPS: u32 = 10;

fn info() -> StreamInfo {
    StreamInfo {
        codec: Codec::H264,
        width: 64,
        height: 64,
        fps: FPS,
        bitrate: 1_000_000,
        audio: None,
    }
}

/// Frame `index` of a stream with one keyframe per second.
fn frame(index: u32, payload: usize) -> EncodedFrame {
    let keyframe = index.is_multiple_of(FPS);
    let mut data = Vec::new();
    if keyframe {
        data.extend_from_slice(&[0, 0, 0, 1, 0x67, 0x64, 0, 0x28]);
        data.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xee]);
    }
    data.extend_from_slice(&[0, 0, 0, 1, if keyframe { 0x65 } else { 0x41 }]);
    data.extend(std::iter::repeat_n(0xab, payload));
    EncodedFrame {
        pts: Duration::from_millis(u64::from(index) * 100),
        keyframe,
        data,
    }
}

/// About a 20th of a second of sound, starting at `millis`.
fn sound(millis: u64) -> AudioFrame {
    AudioFrame {
        pts: Duration::from_millis(millis),
        data: vec![0x21; 50],
    }
}

fn with_sound() -> StreamInfo {
    StreamInfo {
        audio: Some(crate::media::AudioInfo {
            sample_rate: 48_000,
            channels: 2,
            bitrate: 160_000,
        }),
        ..info()
    }
}

fn buffer(seconds: u64, memory_bytes: usize, storage: Storage) -> ReplayBuffer {
    let limits = Limits {
        window: Duration::from_secs(seconds),
        memory_bytes,
    };
    let mut buffer = ReplayBuffer::new(limits, storage).unwrap();
    buffer.reset(info());
    buffer
}

fn fill(buffer: &mut ReplayBuffer, frames: u32, payload: usize) {
    for index in 0..frames {
        buffer.push(&frame(index, payload)).unwrap();
    }
}

#[test]
fn keeps_the_window_and_at_most_one_group_more() {
    let mut buffer = buffer(3, usize::MAX, Storage::Memory);
    for index in 0..200 {
        buffer.push(&frame(index, 10)).unwrap();
        if index >= 40 {
            let held = buffer.duration();
            assert!(held >= Duration::from_secs(3), "{index}: {held:?}");
            assert!(held <= Duration::from_secs(4), "{index}: {held:?}");
        }
    }
}

#[test]
fn clip_always_starts_on_a_keyframe() {
    let mut buffer = buffer(2, usize::MAX, Storage::Memory);
    fill(&mut buffer, 57, 10);
    let clip = buffer.snapshot().unwrap();
    assert!(clip.groups.iter().all(|g| g.samples()[0].keyframe));
}

#[test]
fn never_exceeds_the_memory_limit() {
    let mut buffer = buffer(60, 5_000, Storage::Memory);
    for index in 0..300 {
        buffer.push(&frame(index, 100)).unwrap();
        assert!(buffer.memory_bytes() <= 5_000);
    }
    assert!(buffer.limited_by_memory());
    assert!(buffer.duration() < Duration::from_secs(60));
}

#[test]
fn keeps_only_the_last_part_when_asked() {
    let mut buffer = buffer(60, usize::MAX, Storage::Memory);
    fill(&mut buffer, 95, 10);
    let mut clip = buffer.snapshot().unwrap();
    clip.keep_last(Duration::from_secs(3));
    assert!(clip.duration() >= Duration::from_secs(3));
    assert!(clip.duration() <= Duration::from_secs(4));
    // Asking for more than there is keeps everything.
    let mut all = buffer.snapshot().unwrap();
    all.keep_last(Duration::from_secs(100));
    assert_eq!(all.duration(), buffer.duration());
}

#[test]
fn ignores_frames_before_the_first_keyframe() {
    let mut buffer = buffer(5, usize::MAX, Storage::Memory);
    buffer.push(&frame(3, 10)).unwrap();
    assert!(buffer.snapshot().is_none());
}

#[test]
fn a_new_stream_empties_the_buffer() {
    let mut buffer = buffer(5, usize::MAX, Storage::Memory);
    fill(&mut buffer, 25, 10);
    buffer.reset(info());
    assert!(buffer.snapshot().is_none());
    assert_eq!(buffer.memory_bytes(), 0);
}

#[test]
fn disk_storage_matches_memory_and_cleans_up() {
    let dir = std::env::temp_dir().join(format!("malve-test-{}", std::process::id()));
    let bytes = |clip: &Clip| {
        let mut out = Vec::new();
        for group in &clip.groups {
            group.write_to(&mut out).unwrap();
        }
        out
    };
    let files = || std::fs::read_dir(&dir).unwrap().count();

    let mut memory = buffer(3, usize::MAX, Storage::Memory);
    let mut disk = buffer(3, usize::MAX, Storage::Disk(dir.clone()));
    fill(&mut memory, 100, 50);
    fill(&mut disk, 100, 50);

    // Only the group still being filled stays in memory.
    assert!(disk.memory_bytes() < memory.memory_bytes() / 2);
    assert_eq!(files(), 3);

    let saved = disk.snapshot().unwrap();
    let expected = bytes(&memory.snapshot().unwrap());
    // Recording on must not pull files out from under a clip being saved.
    for index in 100..200 {
        disk.push(&frame(index, 50)).unwrap();
    }
    assert_eq!(bytes(&saved), expected);

    drop(saved);
    drop(disk);
    assert_eq!(files(), 0);
    std::fs::remove_dir(&dir).unwrap();
}

/// Pushes `seconds` of a stream with one frame of sound every 50 ms.
fn fill_with_sound(buffer: &mut ReplayBuffer, seconds: u32) {
    for index in 0..seconds * FPS {
        buffer.push(&frame(index, 10)).unwrap();
        let at = u64::from(index) * 100;
        buffer.push_audio(&sound(at));
        buffer.push_audio(&sound(at + 50));
    }
}

#[test]
fn sound_leaves_together_with_its_video() {
    let mut buffer = buffer(3, usize::MAX, Storage::Memory);
    buffer.reset(with_sound());
    fill_with_sound(&mut buffer, 10);
    let clip = buffer.snapshot().unwrap();
    let first_video = clip.groups[0].start();
    let first_sound = clip.groups[0].audio()[0].pts;
    assert_eq!(first_sound, first_video);
    let sound: usize = clip.groups.iter().map(|g| g.audio().len()).sum();
    // Two frames of sound for every frame of video kept.
    let video: usize = clip.groups.iter().map(|g| g.samples().len()).sum();
    assert_eq!(sound, video * 2);
    let video_bytes: usize = clip.groups.iter().map(|g| g.len()).sum();
    assert_eq!(clip.bytes(), (video_bytes + sound * 50) as u64);
}

#[test]
fn sound_counts_towards_memory_even_on_disk() {
    let dir = std::env::temp_dir().join(format!("malve-sound-{}", std::process::id()));
    let mut buffer = buffer(60, usize::MAX, Storage::Disk(dir.clone()));
    buffer.reset(with_sound());
    fill_with_sound(&mut buffer, 3);
    // The video of closed groups is on disk; their sound is not.
    assert!(buffer.memory_bytes() >= 2 * 20 * 50);
    drop(buffer);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn sound_without_an_audio_stream_is_ignored() {
    let mut buffer = buffer(60, usize::MAX, Storage::Memory);
    buffer.push(&frame(0, 10)).unwrap();
    buffer.push_audio(&sound(0));
    assert_eq!(buffer.snapshot().unwrap().groups[0].audio().len(), 0);
}
