//! H.264 and HEVC byte stream handling.
//!
//! Encoders emit Annex B (start codes). MP4 wants every unit prefixed with
//! its length and the parameter sets stored once in the header. Converting as
//! frames arrive means saving a clip is only a header plus a copy.

use crate::media::Codec;

/// The parameter sets a decoder needs before the first frame.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParameterSets {
    /// HEVC only.
    pub vps: Vec<u8>,
    pub sps: Vec<u8>,
    pub pps: Vec<u8>,
}

impl ParameterSets {
    pub fn is_complete(&self, codec: Codec) -> bool {
        let base = !self.sps.is_empty() && !self.pps.is_empty();
        match codec {
            Codec::H264 => base && self.sps.len() >= 4,
            Codec::Hevc => base && !self.vps.is_empty() && self.sps.len() >= 15,
        }
    }
}

/// Splits an Annex B stream into its units, without start codes.
pub fn units(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut next = find_start_code(data, 0);
    std::iter::from_fn(move || {
        loop {
            let (_, begin) = next?;
            next = find_start_code(data, begin);
            let end = next.map_or(data.len(), |(code, _)| code);
            let mut unit = &data[begin..end];
            // A four byte start code leaves its first zero on the unit before.
            while let [rest @ .., 0] = unit {
                unit = rest;
            }
            if !unit.is_empty() {
                return Some(unit);
            }
        }
    })
}

/// Position of the next `00 00 01` and of the byte after it.
fn find_start_code(data: &[u8], from: usize) -> Option<(usize, usize)> {
    let mut i = from;
    while i + 3 <= data.len() {
        // The third byte tells how far we can safely jump.
        match data[i + 2] {
            1 if data[i] == 0 && data[i + 1] == 0 => return Some((i, i + 3)),
            0 => i += 1,
            _ => i += 3,
        }
    }
    None
}

/// Appends one frame to `out` with length prefixes, moving parameter sets
/// into `params`. Returns the number of bytes appended.
pub fn append_length_prefixed(
    codec: Codec,
    annex_b: &[u8],
    params: &mut ParameterSets,
    out: &mut Vec<u8>,
) -> usize {
    let start = out.len();
    for unit in units(annex_b) {
        let slot = match codec {
            Codec::H264 => match unit[0] & 0x1f {
                7 => Some(&mut params.sps),
                8 => Some(&mut params.pps),
                9 => continue, // access unit delimiter
                _ => None,
            },
            Codec::Hevc => match (unit[0] >> 1) & 0x3f {
                32 => Some(&mut params.vps),
                33 => Some(&mut params.sps),
                34 => Some(&mut params.pps),
                35 => continue, // access unit delimiter
                _ => None,
            },
        };
        match slot {
            Some(slot) => {
                slot.clear();
                slot.extend_from_slice(unit);
            }
            None => {
                out.extend_from_slice(&(unit.len() as u32).to_be_bytes());
                out.extend_from_slice(unit);
            }
        }
    }
    out.len() - start
}

/// Removes the emulation prevention bytes, giving the raw payload.
pub fn unescape(unit: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(unit.len());
    let mut zeros = 0;
    for &byte in unit {
        if zeros >= 2 && byte == 3 {
            zeros = 0;
            continue;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        out.push(byte);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_three_and_four_byte_start_codes() {
        let data = [
            0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3, 0, 0, 0, 1, 0x65, 4,
        ];
        let found: Vec<_> = units(&data).collect();
        assert_eq!(found, [&[0x67, 1, 2][..], &[0x68, 3], &[0x65, 4]]);
    }

    #[test]
    fn moves_parameter_sets_out_of_the_frame() {
        let data = [
            0, 0, 1, 0x09, 0xf0, 0, 0, 1, 0x67, 9, 9, 9, 0, 0, 1, 0x68, 7, 0, 0, 1, 0x65, 5,
        ];
        let mut params = ParameterSets::default();
        let mut out = Vec::new();
        let written = append_length_prefixed(Codec::H264, &data, &mut params, &mut out);
        assert_eq!(written, 6);
        assert_eq!(out, [0, 0, 0, 2, 0x65, 5]);
        assert_eq!(params.sps, [0x67, 9, 9, 9]);
        assert_eq!(params.pps, [0x68, 7]);
        assert!(params.is_complete(Codec::H264));
    }

    #[test]
    fn unescapes_emulation_prevention() {
        assert_eq!(unescape(&[0, 0, 3, 1, 0, 0, 3, 0]), [0, 0, 1, 0, 0, 0]);
    }

    #[test]
    fn ignores_data_without_start_codes() {
        assert_eq!(units(&[1, 2, 3, 4]).count(), 0);
        assert_eq!(units(&[]).count(), 0);
    }
}
