//! The types that cross the line between a platform crate and the core.

use std::time::Duration;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    /// Plays everywhere. The default.
    H264,
    /// Smaller files at the same quality, but not every player opens them.
    Hevc,
}

/// What to record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    PrimaryDisplay,
    /// A display by its position in the platform's list, starting at 1.
    Display(usize),
    /// The first window whose title contains this text.
    Window(String),
}

/// Everything a platform needs to start capturing and encoding.
#[derive(Debug, Clone, PartialEq)]
pub struct CaptureOptions {
    pub source: Source,
    pub fps: u32,
    /// Output height in pixels. `None` records at the source's own size.
    pub height: Option<u32>,
    pub codec: Codec,
    pub quality: crate::settings::Quality,
    /// Overrides the bitrate that `quality` would pick.
    pub bitrate_mbps: Option<u32>,
    pub cursor: bool,
    /// Time between keyframes. A clip can only start on one.
    pub keyframe_interval: Duration,
}

impl CaptureOptions {
    /// Target bitrate in bits per second for the given output size.
    pub fn bitrate(&self, width: u32, height: u32) -> u32 {
        match self.bitrate_mbps {
            Some(mbps) => mbps.saturating_mul(1_000_000),
            None => self.quality.bitrate(self.codec, width, height, self.fps),
        }
    }
}

/// The shape of an encoded video stream, with its sound if there is any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamInfo {
    pub codec: Codec,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// Target bitrate in bits per second.
    pub bitrate: u32,
    pub audio: Option<AudioInfo>,
}

/// The shape of an encoded audio stream: AAC Low Complexity, which every
/// player that opens MP4 also plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioInfo {
    pub sample_rate: u32,
    pub channels: u16,
    /// Target bitrate in bits per second.
    pub bitrate: u32,
}

impl AudioInfo {
    /// Samples per channel in one AAC frame.
    pub const FRAME_SAMPLES: u32 = 1024;

    /// The AudioSpecificConfig (ISO/IEC 14496-3) a decoder needs before the
    /// first frame: object type, sample rate and channel layout.
    pub fn config(&self) -> [u8; 2] {
        const RATES: [u32; 13] = [
            96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
        ];
        let rate = RATES
            .iter()
            .position(|&r| r == self.sample_rate)
            .unwrap_or(3) as u16;
        // Object type 2 (Low Complexity), five bits; rate, four; channels, four.
        let bits = 2 << 11 | rate << 7 | (self.channels & 0xf) << 3;
        bits.to_be_bytes()
    }

    /// How long one AAC frame lasts.
    pub fn frame_duration(&self) -> Duration {
        Duration::from_secs(u64::from(Self::FRAME_SAMPLES)) / self.sample_rate.max(1)
    }
}

/// One compressed frame as an encoder produced it.
#[derive(Debug, Clone)]
pub struct EncodedFrame {
    /// Time since the capture started.
    pub pts: Duration,
    /// True for frames a decoder can start from.
    pub keyframe: bool,
    /// Annex B byte stream. Keyframes carry the parameter sets.
    pub data: Vec<u8>,
}

/// One compressed AAC frame, raw, without an ADTS header.
#[derive(Debug, Clone)]
pub struct AudioFrame {
    /// Time since the capture started, on the same clock as the video.
    pub pts: Duration,
    pub data: Vec<u8>,
}

/// What a capture session tells the engine.
#[derive(Debug)]
pub enum CaptureEvent {
    /// A new stream begins. Anything buffered before cannot be joined to it.
    Started(StreamInfo),
    Frame(EncodedFrame),
    Audio(AudioFrame),
}

/// Where a capture session sends its events. Returns `false` once nobody is
/// listening, which tells the session to stop.
pub type CaptureSink = Box<dyn FnMut(CaptureEvent) -> bool + Send>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_stereo_48_khz_aac() {
        let audio = AudioInfo {
            sample_rate: 48_000,
            channels: 2,
            bitrate: 160_000,
        };
        assert_eq!(audio.config(), [0x11, 0x90]);
        assert_eq!(audio.frame_duration().as_micros(), 21_333);
    }
}
