use serde::{Deserialize, Serialize};

use crate::media::Codec;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Low,
    Medium,
    High,
    Ultra,
}

impl Quality {
    /// Bitrate in bits per second, scaled with the number of pixels per
    /// second. High is about 29 Mbit/s for 1440p60 in H.264.
    pub fn bitrate(self, codec: Codec, width: u32, height: u32, fps: u32) -> u32 {
        let milli_bits_per_pixel: u64 = match self {
            Quality::Low => 50,
            Quality::Medium => 80,
            Quality::High => 130,
            Quality::Ultra => 200,
        };
        let pixels = u64::from(width) * u64::from(height) * u64::from(fps);
        let mut bits = pixels * milli_bits_per_pixel / 1000;
        if codec == Codec::Hevc {
            bits = bits * 7 / 10;
        }
        bits.clamp(1_000_000, 500_000_000) as u32
    }
}
