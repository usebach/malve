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
    /// second. High is about 44 Mbit/s for 1440p60 in H.264.
    ///
    /// Measured with NVENC on a hard, detailed moving picture at 1440p60:
    /// 29 Mbit/s gave 37.9 dB PSNR, 45 Mbit/s 41.1 dB and 60 Mbit/s 42.8 dB,
    /// while the encoder preset made no difference. Hardware encoders need
    /// the bits, so the steps sit higher than a software encoder would need.
    pub fn bitrate(self, codec: Codec, width: u32, height: u32, fps: u32) -> u32 {
        let milli_bits_per_pixel: u64 = match self {
            Quality::Low => 70,
            Quality::Medium => 120,
            Quality::High => 200,
            Quality::Ultra => 300,
        };
        let pixels = u64::from(width) * u64::from(height) * u64::from(fps);
        let mut bits = pixels * milli_bits_per_pixel / 1000;
        if codec == Codec::Hevc {
            bits = bits * 7 / 10;
        }
        bits.clamp(1_000_000, 500_000_000) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_quality_1440p60_is_about_44_mbit() {
        let bits = Quality::High.bitrate(Codec::H264, 2560, 1440, 60);
        assert_eq!(bits / 1_000_000, 44);
        assert!(Quality::High.bitrate(Codec::Hevc, 2560, 1440, 60) < bits);
    }
}
