// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reads Roland D-50 SysEx dumps (`.syx`): the edit buffer of one patch, or the 64 patches of a bank dump, into
//! [`Patch`]es.
//!
//! A dump is a run of DT1 messages, `F0 41 <device> 14 12 <address: 3 bytes> <data> <checksum> F7`, whose data lands at
//! its address, seven bits a byte. A patch is 448 bytes: seven blocks of 64, the Upper tone's partial 1, partial 2
//! and common block, the Lower tone's, then the patch block. The edit buffer starts at 00-00-00 and the patches 1-1
//! to 8-8 at 02-00-00. Messages may be of any length and in any order; what is not a DT1 message for the D-50 is
//! skipped, and a message whose checksum is wrong is refused.

use crate::params::{Patch, Section};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// Bytes in one patch.
pub const PATCH_BYTES: usize = 448;
const TEMPORARY: usize = 0;
const MEMORY: usize = 2 << 14;
const PATCHES: usize = 64;
/// The highest address read: past the 64 patches come the user reverbs, which are not read.
const END: usize = MEMORY + PATCHES * PATCH_BYTES;

/// A patch read from a dump.
#[derive(Clone, Debug, PartialEq)]
pub struct Imported {
    /// 1 to 64 for a patch of the memory (1-1 is 1, 8-8 is 64); 0 for the edit buffer.
    pub number: usize,
    pub name: String,
    /// The Upper and Lower tone's names.
    pub tones: [String; 2],
    pub patch: Patch,
}

/// Why a dump was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// A D-50 message's checksum is wrong; its address.
    Checksum(usize),
    /// A message starts and does not end.
    CutShort,
    /// It holds no whole patch.
    NoPatch,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Error::Checksum(at) => write!(f, "the message for {:02X}-{:02X}-{:02X} has a wrong checksum", at >> 14, (at >> 7) & 0x7f, at & 0x7f),
            Error::CutShort => f.write_str("a SysEx message does not end (no F7)"),
            Error::NoPatch => f.write_str("it holds no whole D-50 patch"),
        }
    }
}

/// The D-50's characters: space, A to Z, a to z, 1 to 9, 0 and '-'.
pub fn character(code: u8) -> char {
    match code {
        1..=26 => (b'A' + code - 1) as char,
        27..=52 => (b'a' + code - 27) as char,
        53..=61 => (b'1' + code - 53) as char,
        62 => '0',
        63 => '-',
        _ => ' ',
    }
}

fn name(bytes: &[u8]) -> String {
    let s: String = bytes.iter().map(|&b| character(b)).collect();
    String::from(s.trim_end())
}

/// Where each block of a patch is, from its first byte.
fn block(section: Section) -> usize {
    match section {
        Section::Partial(tone, k) => 192 * tone + 64 * k,
        Section::Tone(tone) => 192 * tone + 128,
        Section::Patch => 384,
    }
}

/// The patch in 448 bytes. A byte past its value's range is taken as the nearest value.
pub fn decode(bytes: &[u8; PATCH_BYTES], number: usize) -> Imported {
    let mut patch = Patch::default();
    for section in Section::ALL {
        let from = block(section);
        for (i, spec) in section.table().iter().enumerate() {
            if let Some(at) = spec.at {
                let raw = f32::from(bytes[from + usize::from(at)] & 0x7f);
                patch.values[section.start() + i] = (spec.min + raw).clamp(spec.min, spec.max);
            }
        }
    }
    let tone = |t| name(&bytes[block(Section::Tone(t))..][..10]);
    Imported { number, name: name(&bytes[384..402]), tones: [tone(0), tone(1)], patch }
}

/// Every whole patch in a dump: the edit buffer's first, then the memory's in their order.
pub fn read(dump: &[u8]) -> Result<Vec<Imported>, Error> {
    let mut image = vec![0u8; END];
    let mut have = vec![false; END];
    let mut rest = dump;
    while let Some(start) = rest.iter().position(|&b| b == 0xf0) {
        let message = &rest[start..];
        let Some(len) = message.iter().position(|&b| b == 0xf7) else { return Err(Error::CutShort) };
        let m = &message[..len];
        rest = &message[len + 1..];
        // F0 41 dev 14 12 a b c data.. sum
        if m.len() < 10 || m[1] != 0x41 || m[3] != 0x14 || m[4] != 0x12 {
            continue;
        }
        let address = (usize::from(m[5]) << 14) | (usize::from(m[6]) << 7) | usize::from(m[7]);
        let body = &m[5..];
        if body.iter().fold(0u32, |a, &b| a.wrapping_add(u32::from(b))) & 0x7f != 0 {
            return Err(Error::Checksum(address));
        }
        for (i, &b) in m[8..m.len() - 1].iter().enumerate() {
            if let (Some(to), Some(seen)) = (image.get_mut(address + i), have.get_mut(address + i)) {
                *to = b;
                *seen = true;
            }
        }
    }
    let mut out = Vec::new();
    let starts = core::iter::once((TEMPORARY, 0)).chain((0..PATCHES).map(|n| (MEMORY + n * PATCH_BYTES, n + 1)));
    for (at, number) in starts {
        if have[at..at + PATCH_BYTES].iter().all(|&h| h) {
            let mut bytes = [0u8; PATCH_BYTES];
            bytes.copy_from_slice(&image[at..at + PATCH_BYTES]);
            out.push(decode(&bytes, number));
        }
    }
    if out.is_empty() {
        return Err(Error::NoPatch);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{g, p, t};

    /// A patch's bytes as a D-50 holds them: every value at its byte, less its minimum, and the names.
    fn encode(patch: &Patch, name: &str) -> [u8; PATCH_BYTES] {
        let mut bytes = [0u8; PATCH_BYTES];
        for section in Section::ALL {
            for (i, spec) in section.table().iter().enumerate() {
                if let Some(at) = spec.at {
                    bytes[block(section) + usize::from(at)] = (patch.values[section.start() + i] - spec.min) as u8;
                }
            }
        }
        let code = |c: char| (0..64).find(|&b| character(b) == c).unwrap();
        for (i, c) in name.chars().enumerate() {
            bytes[384 + i] = code(c);
        }
        bytes[128] = code('U');
        bytes[320] = code('L');
        bytes
    }

    /// DT1 messages of 256 data bytes from `address`, as a bank dump sends them.
    fn messages(address: usize, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for (n, chunk) in data.chunks(256).enumerate() {
            let at = address + n * 256;
            let mut body = vec![(at >> 14) as u8, ((at >> 7) & 0x7f) as u8, (at & 0x7f) as u8];
            body.extend_from_slice(chunk);
            let sum = (128 - body.iter().map(|&b| u32::from(b)).sum::<u32>() % 128) % 128;
            out.extend_from_slice(&[0xf0, 0x41, 0x00, 0x14, 0x12]);
            out.extend_from_slice(&body);
            out.extend_from_slice(&[sum as u8, 0xf7]);
        }
        out
    }

    fn sample() -> Patch {
        let mut patch = Patch::default();
        let v = &mut patch.values;
        v[g::KEY_MODE] = 1.0;
        v[g::UPPER_KEY_SHIFT] = -12.0;
        v[g::REVERB_TYPE] = 31.0;
        v[Section::Tone(0).start() + t::STRUCTURE] = 3.0;
        v[Section::Tone(1).start() + t::PENV_L0] = -50.0;
        v[Section::Tone(1).start() + t::PARTIAL_BALANCE] = 100.0;
        v[Section::Partial(0, 0).start() + p::PCM_WAVE] = 100.0;
        v[Section::Partial(1, 1).start() + p::TVA_VELOCITY] = -50.0;
        v[Section::Partial(1, 1).start() + p::TVA_AFTERTOUCH] = 7.0;
        patch
    }

    #[test]
    fn a_patch_reads_back_every_value_and_its_names() {
        let patch = sample();
        let dump = messages(0, &encode(&patch, "Glass Voices 2-8"));
        let read = read(&dump).unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!((read[0].number, read[0].name.as_str(), &read[0].tones), (0, "Glass Voices 2-8", &[String::from("U"), String::from("L")]));
        assert_eq!(read[0].patch, patch);
    }

    #[test]
    fn a_bank_dump_gives_its_64_patches_in_order_and_skips_its_reverbs() {
        let mut data = Vec::new();
        for n in 0..64 {
            let mut patch = sample();
            patch.values[g::TOTAL_VOLUME] = n as f32;
            data.extend_from_slice(&encode(&patch, "Bank"));
        }
        data.extend_from_slice(&[0x05; 16 * 376]);
        let mut dump = vec![0xf0, 0x7e, 0x00, 0x06, 0x01, 0xf7];
        dump.extend(messages(MEMORY, &data));
        let read = read(&dump).unwrap();
        assert_eq!(read.len(), 64);
        for (n, imported) in read.iter().enumerate() {
            assert_eq!((imported.number, imported.patch.values[g::TOTAL_VOLUME]), (n + 1, n as f32));
        }
    }

    #[test]
    fn a_bad_dump_is_refused_and_a_part_of_one_holds_no_patch() {
        let mut dump = messages(0, &encode(&sample(), "X"));
        let last = dump.len() - 2;
        dump[last] ^= 1;
        assert_eq!(read(&dump), Err(Error::Checksum(0x100)));
        assert_eq!(read(&messages(0, &[0; 64])), Err(Error::NoPatch));
        assert_eq!(read(&[0xf0, 0x41, 0x00]), Err(Error::CutShort));
        assert_eq!(read(b"not sysex"), Err(Error::NoPatch));
    }

    #[test]
    fn bytes_out_of_range_take_the_nearest_value() {
        let mut bytes = encode(&Patch::default(), "");
        bytes[p::RESONANCE] = 127;
        let patch = decode(&bytes, 0).patch;
        assert_eq!(patch.partial(0, 0, p::RESONANCE), 30.0);
    }
}
