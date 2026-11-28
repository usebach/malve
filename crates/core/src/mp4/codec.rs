//! The codec description inside the sample table (ISO/IEC 14496-15).

use crate::buffer::Clip;
use crate::media::Codec;
use crate::nal;

use super::boxes::{boxed, u32s};

pub(super) fn brand(clip: &Clip) -> &'static [u8] {
    match clip.info.codec {
        Codec::H264 => b"avc1",
        Codec::Hevc => b"hvc1",
    }
}

pub(super) fn sample_entry(clip: &Clip) -> Vec<u8> {
    let (name, config) = match clip.info.codec {
        Codec::H264 => (b"avc1", avc_config(clip)),
        Codec::Hevc => (b"hvc1", hevc_config(clip)),
    };
    let size = |v: u32| (v as u16).to_be_bytes();
    // BT.709 primaries, transfer and matrix, limited range: what the
    // platform converters produce. Without this, players guess the colours.
    let colr = boxed(b"colr", &[b"nclx", &[0, 1, 0, 1, 0, 1, 0]]);
    let pasp = boxed(b"pasp", &[&u32s(&[1, 1])]);
    boxed(
        name,
        &[
            &[0, 0, 0, 0, 0, 0, 0, 1], // reserved, data reference index
            &[0; 16],
            &size(clip.info.width),
            &size(clip.info.height),
            &u32s(&[0x48_0000, 0x48_0000, 0]), // 72 dpi
            &[0, 1],                           // frames per sample
            &[0; 32],                          // compressor name
            &[0, 0x18, 0xff, 0xff],            // depth, pre-defined
            &config,
            &colr,
            &pasp,
        ],
    )
}

fn sized(unit: &[u8]) -> Vec<u8> {
    let mut out = (unit.len() as u16).to_be_bytes().to_vec();
    out.extend_from_slice(unit);
    out
}

fn avc_config(clip: &Clip) -> Vec<u8> {
    let (sps, pps) = (&clip.params.sps, &clip.params.pps);
    let profile = sps.get(1..4).unwrap_or(&[0x64, 0, 0x33]);
    let mut body = vec![1];
    body.extend_from_slice(profile);
    body.extend_from_slice(&[0xff, 0xe1]); // 4 byte lengths, one SPS
    body.extend(sized(sps));
    body.push(1); // one PPS
    body.extend(sized(pps));
    // High profiles state their chroma format and bit depth: 4:2:0, 8 bit.
    if matches!(profile.first(), Some(100 | 110 | 122 | 144)) {
        body.extend_from_slice(&[0xfd, 0xf8, 0xf8, 0]);
    }
    boxed(b"avcC", &[&body])
}

fn hevc_config(clip: &Clip) -> Vec<u8> {
    let params = &clip.params;
    // After the 2 byte unit header and one byte of ids comes the 12 byte
    // general profile, tier and level, which hvcC repeats verbatim.
    let raw = nal::unescape(&params.sps);
    let mut profile = [0u8; 12];
    if let Some(found) = raw.get(3..15) {
        profile.copy_from_slice(found);
    }
    let mut body = vec![1];
    body.extend_from_slice(&profile);
    body.extend_from_slice(&[
        0xf0, 0x00, // no spatial segmentation
        0xfc, // unknown parallelism
        0xfd, // 4:2:0
        0xf8, 0xf8, // 8 bit luma and chroma
        0, 0,    // average frame rate unknown
        0x0f, // one temporal layer, nested, 4 byte lengths
        3,    // arrays
    ]);
    for (kind, unit) in [(32, &params.vps), (33, &params.sps), (34, &params.pps)] {
        body.extend_from_slice(&[0x80 | kind, 0, 1]);
        body.extend(sized(unit));
    }
    boxed(b"hvcC", &[&body])
}
