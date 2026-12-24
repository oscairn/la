// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every value of a patch, in one table: its name, range, default, value names, and where a D-50 SysEx block keeps it.
//! The plugin's parameters, its layout, its docs and the `.syx` reader are all made from these tables.
//!
//! Values are kept as the D-50 shows them, so a byte read from a dump is `min + byte`.

use crate::labels::{BIAS, COARSE, SPLIT};

/// One value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spec {
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    /// The names of the values from `min` up; empty: shown as numbers.
    pub labels: &'static [&'static str],
    pub unit: &'static str,
    /// Whole numbers only.
    pub stepped: bool,
    /// Its byte in the D-50 block it belongs to; `None`: the plugin's own.
    pub at: Option<u8>,
}

const fn n(name: &'static str, min: f32, max: f32, default: f32, at: u8) -> Spec {
    Spec { name, min, max, default, labels: &[], unit: "", stepped: true, at: Some(at) }
}

const fn l(name: &'static str, labels: &'static [&'static str], default: f32, at: u8) -> Spec {
    Spec { name, min: 0.0, max: (labels.len() - 1) as f32, default, labels, unit: "", stepped: true, at: Some(at) }
}

const KEYFOLLOW: [&str; 17] = ["-1", "-1/2", "-1/4", "0", "1/8", "1/4", "3/8", "1/2", "5/8", "3/4", "7/8", "1", "5/4", "3/2", "2", "s1", "s2"];
/// The TVF's keyfollow is the WG's without the stretched tunings.
const TVF_KEYFOLLOW: [&str; 15] = ["-1", "-1/2", "-1/4", "0", "1/8", "1/4", "3/8", "1/2", "5/8", "3/4", "7/8", "1", "5/4", "3/2", "2"];
const LFO_SELECT: [&str; 6] = ["+1", "-1", "+2", "-2", "+3", "-3"];
const END: [&str; 2] = ["0", "100"];
const OFF_ON: [&str; 2] = ["Off", "On"];
pub const STRUCTURES: [&str; 7] = ["1: S+S", "2: S+S Ring", "3: P+S", "4: P+S Ring", "5: S+P Ring", "6: P+P", "7: P+P Ring"];
const LFO_WAVES: [&str; 4] = ["Triangle", "Sawtooth", "Square", "Random"];
const LOW_EQ: [&str; 16] = ["63", "75", "88", "105", "125", "150", "175", "210", "250", "300", "350", "420", "500", "600", "700", "840"];
/// Hz.
pub const LOW_EQ_HZ: [f32; 16] = [63.0, 75.0, 88.0, 105.0, 125.0, 150.0, 175.0, 210.0, 250.0, 300.0, 350.0, 420.0, 500.0, 600.0, 700.0, 840.0];
const HIGH_EQ: [&str; 22] = [
    "250", "300", "350", "420", "500", "600", "700", "840", "1.0k", "1.2k", "1.4k", "1.7k", "2.0k", "2.4k", "2.8k", "3.4k", "4.0k", "4.8k", "5.7k", "6.7k",
    "8.0k", "9.5k",
];
pub const HIGH_EQ_HZ: [f32; 22] = [
    250.0, 300.0, 350.0, 420.0, 500.0, 600.0, 700.0, 840.0, 1000.0, 1200.0, 1400.0, 1700.0, 2000.0, 2400.0, 2800.0, 3400.0, 4000.0, 4800.0, 5700.0, 6700.0,
    8000.0, 9500.0,
];
const HIGH_Q: [&str; 9] = ["0.3", "0.5", "0.7", "1.0", "1.4", "2.0", "3.0", "4.2", "6.0"];
pub const HIGH_Q_VALUES: [f32; 9] = [0.3, 0.5, 0.7, 1.0, 1.4, 2.0, 3.0, 4.2, 6.0];
pub const CHORUS_TYPES: [&str; 8] = ["Chorus 1", "Chorus 2", "Flanger 1", "Flanger 2", "Feedback Chorus", "Tremolo", "Chorus Tremolo", "Dimension"];
const MUTE: [&str; 4] = ["Both Off", "P1", "P2", "P1 & P2"];
pub const KEY_MODES: [&str; 9] = ["Whole", "Dual", "Split", "Separate", "Whole Solo", "Dual Solo", "Split Upper Solo", "Split Lower Solo", "Separate Solo"];
const TONES: [&str; 3] = ["Upper", "Lower", "Upper & Lower"];
pub const REVERBS: [&str; 32] = [
    "Small Hall",
    "Medium Hall",
    "Large Hall",
    "Chapel",
    "Box",
    "Small Metal Room",
    "Small Room",
    "Room",
    "Medium Room",
    "Medium Large Room",
    "Large Room",
    "Single Delay",
    "Cross Delay 1",
    "Cross Delay 2",
    "Cross Delay 3",
    "Short Gate",
    "User 17",
    "User 18",
    "User 19",
    "User 20",
    "User 21",
    "User 22",
    "User 23",
    "User 24",
    "User 25",
    "User 26",
    "User 27",
    "User 28",
    "User 29",
    "User 30",
    "User 31",
    "User 32",
];
const CHASE: [&str; 3] = ["U-L", "U-L-L", "U-L-U"];

/// Builds a table and its index constants, in the order of the bytes of its D-50 block.
macro_rules! table {
    ($(#[$doc:meta])* $table:ident, $index:ident { $($name:ident = $spec:expr,)* }) => {
        $(#[$doc])*
        pub const $table: &[Spec] = &[$($spec,)*];
        /// Where each value of the table is.
        #[allow(non_upper_case_globals)]
        pub mod $index {
            table!(@index 0usize, $($name)*);
        }
    };
    (@index $at:expr, $name:ident $($rest:ident)*) => {
        pub const $name: usize = $at;
        table!(@index $at + 1usize, $($rest)*);
    };
    (@index $at:expr,) => {};
}

table! {
    /// A partial: its WG, TVF and TVA, bytes 0x00 to 0x35 of a D-50 partial block.
    PARTIAL, p {
        COARSE = l("WG Pitch Coarse", &COARSE, 36.0, 0x00),
        FINE = n("WG Pitch Fine", -50.0, 50.0, 0.0, 0x01),
        KEYFOLLOW = l("WG Pitch Keyfollow", &KEYFOLLOW, 11.0, 0x02),
        LFO_MODE = l("WG LFO Mode", &["Off", "+", "-", "A&L"], 1.0, 0x03),
        PENV_MODE = l("WG P-ENV Mode", &["Off", "+", "-"], 1.0, 0x04),
        BENDER = l("WG Bender Mode", &["Off", "Keyfollow", "Normal"], 2.0, 0x05),
        WAVEFORM = l("WG Waveform", &["Square", "Sawtooth"], 1.0, 0x06),
        PCM_WAVE = n("WG PCM Wave", 1.0, 128.0, 1.0, 0x07),
        PULSE_WIDTH = n("WG Pulse Width", 0.0, 100.0, 0.0, 0x08),
        PW_VELOCITY = n("WG PW Velocity", -7.0, 7.0, 0.0, 0x09),
        PW_LFO = l("WG PW LFO Select", &LFO_SELECT, 0.0, 0x0a),
        PW_LFO_DEPTH = n("WG PW LFO Depth", 0.0, 100.0, 0.0, 0x0b),
        PW_AFTERTOUCH = n("WG PW Aftertouch", -7.0, 7.0, 0.0, 0x0c),
        CUTOFF = n("TVF Cutoff", 0.0, 100.0, 55.0, 0x0d),
        RESONANCE = n("TVF Resonance", 0.0, 30.0, 6.0, 0x0e),
        TVF_KEYFOLLOW = l("TVF Keyfollow", &TVF_KEYFOLLOW, 7.0, 0x0f),
        TVF_BIAS_POINT = l("TVF Bias Point", &BIAS, 64.0, 0x10),
        TVF_BIAS_LEVEL = n("TVF Bias Level", -7.0, 7.0, 0.0, 0x11),
        TVF_DEPTH = n("TVF ENV Depth", 0.0, 100.0, 40.0, 0x12),
        TVF_VELOCITY = n("TVF ENV Velocity", 0.0, 100.0, 30.0, 0x13),
        TVF_DEPTH_KEYFOLLOW = n("TVF ENV Depth Keyfollow", 0.0, 4.0, 0.0, 0x14),
        TVF_TIME_KEYFOLLOW = n("TVF ENV Time Keyfollow", 0.0, 4.0, 0.0, 0x15),
        TVF_T1 = n("TVF ENV T1", 0.0, 100.0, 0.0, 0x16),
        TVF_T2 = n("TVF ENV T2", 0.0, 100.0, 35.0, 0x17),
        TVF_T3 = n("TVF ENV T3", 0.0, 100.0, 45.0, 0x18),
        TVF_T4 = n("TVF ENV T4", 0.0, 100.0, 55.0, 0x19),
        TVF_T5 = n("TVF ENV T5", 0.0, 100.0, 45.0, 0x1a),
        TVF_L1 = n("TVF ENV L1", 0.0, 100.0, 100.0, 0x1b),
        TVF_L2 = n("TVF ENV L2", 0.0, 100.0, 70.0, 0x1c),
        TVF_L3 = n("TVF ENV L3", 0.0, 100.0, 55.0, 0x1d),
        TVF_SUSTAIN = n("TVF ENV Sustain", 0.0, 100.0, 45.0, 0x1e),
        TVF_END = l("TVF ENV End", &END, 0.0, 0x1f),
        TVF_LFO = l("TVF LFO Select", &LFO_SELECT, 0.0, 0x20),
        TVF_LFO_DEPTH = n("TVF LFO Depth", 0.0, 100.0, 0.0, 0x21),
        TVF_AFTERTOUCH = n("TVF Aftertouch", -7.0, 7.0, 0.0, 0x22),
        LEVEL = n("TVA Level", 0.0, 100.0, 80.0, 0x23),
        TVA_VELOCITY = n("TVA Velocity", -50.0, 50.0, 25.0, 0x24),
        TVA_BIAS_POINT = l("TVA Bias Point", &BIAS, 64.0, 0x25),
        TVA_BIAS_LEVEL = n("TVA Bias Level", -12.0, 0.0, 0.0, 0x26),
        TVA_T1 = n("TVA ENV T1", 0.0, 100.0, 0.0, 0x27),
        TVA_T2 = n("TVA ENV T2", 0.0, 100.0, 30.0, 0x28),
        TVA_T3 = n("TVA ENV T3", 0.0, 100.0, 40.0, 0x29),
        TVA_T4 = n("TVA ENV T4", 0.0, 100.0, 50.0, 0x2a),
        TVA_T5 = n("TVA ENV T5", 0.0, 100.0, 40.0, 0x2b),
        TVA_L1 = n("TVA ENV L1", 0.0, 100.0, 100.0, 0x2c),
        TVA_L2 = n("TVA ENV L2", 0.0, 100.0, 90.0, 0x2d),
        TVA_L3 = n("TVA ENV L3", 0.0, 100.0, 85.0, 0x2e),
        TVA_SUSTAIN = n("TVA ENV Sustain", 0.0, 100.0, 80.0, 0x2f),
        TVA_END = l("TVA ENV End", &END, 0.0, 0x30),
        TVA_VELOCITY_FOLLOW = n("TVA ENV Velocity Follow", 0.0, 4.0, 0.0, 0x31),
        TVA_TIME_KEYFOLLOW = n("TVA ENV Time Keyfollow", 0.0, 4.0, 0.0, 0x32),
        TVA_LFO = l("TVA LFO Select", &LFO_SELECT, 0.0, 0x33),
        TVA_LFO_DEPTH = n("TVA LFO Depth", 0.0, 100.0, 0.0, 0x34),
        TVA_AFTERTOUCH = n("TVA Aftertouch", -7.0, 7.0, 0.0, 0x35),
    }
}

table! {
    /// A tone's common values: bytes 0x0A to 0x2F of a D-50 common block (its name is 0x00 to 0x09).
    TONE, t {
        STRUCTURE = l("Structure", &STRUCTURES, 0.0, 0x0a),
        PENV_VELOCITY = n("P-ENV Velocity", 0.0, 2.0, 0.0, 0x0b),
        PENV_TIME_KEYFOLLOW = n("P-ENV Time Keyfollow", 0.0, 4.0, 0.0, 0x0c),
        PENV_T1 = n("P-ENV T1", 0.0, 50.0, 0.0, 0x0d),
        PENV_T2 = n("P-ENV T2", 0.0, 50.0, 0.0, 0x0e),
        PENV_T3 = n("P-ENV T3", 0.0, 50.0, 0.0, 0x0f),
        PENV_T4 = n("P-ENV T4", 0.0, 50.0, 0.0, 0x10),
        PENV_L0 = n("P-ENV L0", -50.0, 50.0, 0.0, 0x11),
        PENV_L1 = n("P-ENV L1", -50.0, 50.0, 0.0, 0x12),
        PENV_L2 = n("P-ENV L2", -50.0, 50.0, 0.0, 0x13),
        PENV_SUSTAIN = n("P-ENV Sustain", -50.0, 50.0, 0.0, 0x14),
        PENV_END = n("P-ENV End", -50.0, 50.0, 0.0, 0x15),
        PITCH_LFO_DEPTH = n("Pitch LFO Depth", 0.0, 100.0, 0.0, 0x16),
        PITCH_LEVER = n("Pitch Lever Depth", 0.0, 100.0, 30.0, 0x17),
        PITCH_AFTERTOUCH = n("Pitch Aftertouch Depth", 0.0, 100.0, 0.0, 0x18),
        LFO1_WAVE = l("LFO1 Waveform", &LFO_WAVES, 0.0, 0x19),
        LFO1_RATE = n("LFO1 Rate", 0.0, 100.0, 50.0, 0x1a),
        LFO1_DELAY = n("LFO1 Delay", 0.0, 100.0, 0.0, 0x1b),
        LFO1_SYNC = l("LFO1 Sync", &["Off", "On", "Key"], 0.0, 0x1c),
        LFO2_WAVE = l("LFO2 Waveform", &LFO_WAVES, 0.0, 0x1d),
        LFO2_RATE = n("LFO2 Rate", 0.0, 100.0, 30.0, 0x1e),
        LFO2_DELAY = n("LFO2 Delay", 0.0, 100.0, 0.0, 0x1f),
        LFO2_SYNC = l("LFO2 Sync", &OFF_ON, 0.0, 0x20),
        LFO3_WAVE = l("LFO3 Waveform", &LFO_WAVES, 0.0, 0x21),
        LFO3_RATE = n("LFO3 Rate", 0.0, 100.0, 70.0, 0x22),
        LFO3_DELAY = n("LFO3 Delay", 0.0, 100.0, 0.0, 0x23),
        LFO3_SYNC = l("LFO3 Sync", &OFF_ON, 0.0, 0x24),
        LOW_FREQ = l("Low EQ Frequency", &LOW_EQ, 4.0, 0x25),
        LOW_GAIN = n("Low EQ Gain", -12.0, 12.0, 0.0, 0x26),
        HIGH_FREQ = l("High EQ Frequency", &HIGH_EQ, 14.0, 0x27),
        HIGH_Q = l("High EQ Q", &HIGH_Q, 3.0, 0x28),
        HIGH_GAIN = n("High EQ Gain", -12.0, 12.0, 0.0, 0x29),
        CHORUS_TYPE = l("Chorus Type", &CHORUS_TYPES, 0.0, 0x2a),
        CHORUS_RATE = n("Chorus Rate", 0.0, 100.0, 30.0, 0x2b),
        CHORUS_DEPTH = n("Chorus Depth", 0.0, 100.0, 50.0, 0x2c),
        CHORUS_BALANCE = n("Chorus Balance", 0.0, 100.0, 50.0, 0x2d),
        PARTIAL_MUTE = l("Partial Mute", &MUTE, 3.0, 0x2e),
        PARTIAL_BALANCE = n("Partial Balance", 0.0, 100.0, 50.0, 0x2f),
    }
}

const fn own(name: &'static str, min: f32, max: f32, default: f32) -> Spec {
    Spec { name, min, max, default, labels: &[], unit: "", stepped: true, at: None }
}

table! {
    /// The patch: bytes of a D-50 patch block (its name is 0x00 to 0x11), then the plugin's own values.
    PATCH, g {
        KEY_MODE = l("Key Mode", &KEY_MODES, 0.0, 0x12),
        SPLIT_POINT = l("Split Point", &SPLIT, 24.0, 0x13),
        PORTAMENTO_MODE = l("Portamento Mode", &TONES, 2.0, 0x14),
        HOLD_MODE = l("Hold Mode", &TONES, 2.0, 0x15),
        UPPER_KEY_SHIFT = n("Upper Key Shift", -24.0, 24.0, 0.0, 0x16),
        LOWER_KEY_SHIFT = n("Lower Key Shift", -24.0, 24.0, 0.0, 0x17),
        UPPER_FINE_TUNE = n("Upper Fine Tune", -50.0, 50.0, 0.0, 0x18),
        LOWER_FINE_TUNE = n("Lower Fine Tune", -50.0, 50.0, 0.0, 0x19),
        BENDER_RANGE = n("Bender Range", 0.0, 12.0, 2.0, 0x1a),
        AFTERTOUCH_BEND = n("Aftertouch Bend", -12.0, 12.0, 0.0, 0x1b),
        PORTAMENTO_TIME = n("Portamento Time", 0.0, 100.0, 0.0, 0x1c),
        REVERB_TYPE = l("Reverb Type", &REVERBS, 1.0, 0x1e),
        REVERB_BALANCE = n("Reverb Balance", 0.0, 100.0, 25.0, 0x1f),
        TOTAL_VOLUME = n("Total Volume", 0.0, 100.0, 80.0, 0x20),
        TONE_BALANCE = n("Tone Balance", 0.0, 100.0, 50.0, 0x21),
        CHASE_MODE = l("Chase Mode", &CHASE, 0.0, 0x22),
        CHASE_LEVEL = n("Chase Level", 0.0, 100.0, 50.0, 0x23),
        CHASE_TIME = n("Chase Time", 0.0, 100.0, 30.0, 0x24),
        CHASE = l("Chase", &OFF_ON, 0.0, 0x28),
        PORTAMENTO = l("Portamento", &OFF_ON, 0.0, 0x29),
        LEVEL = Spec { unit: "dB", stepped: false, ..own("Level", -48.0, 12.0, 0.0) },
        POLYPHONY = own("Polyphony", 1.0, crate::MAX_POLYPHONY as f32, crate::MAX_POLYPHONY as f32),
        DIGITAL = Spec { labels: &OFF_ON, ..own("32 kHz Character", 0.0, 1.0, 0.0) },
    }
}

/// The two tones and their partials.
pub const UPPER: usize = 0;
pub const LOWER: usize = 1;

/// Where each table starts in a [`Patch`]'s values: the patch, Upper and Lower tone, then Upper partials 1 and 2 and
/// Lower partials 1 and 2.
const TONE_AT: [usize; 2] = [PATCH.len(), PATCH.len() + TONE.len()];
const PARTIAL_AT: usize = PATCH.len() + 2 * TONE.len();
/// How many values a patch has.
pub const COUNT: usize = PARTIAL_AT + 4 * PARTIAL.len();

/// A whole patch's values, as [`Spec`] keeps them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    pub values: [f32; COUNT],
}

/// Which table a value of a patch is in, and its place there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Patch,
    Tone(usize),
    /// Tone, then partial 0 or 1.
    Partial(usize, usize),
}

impl Section {
    pub const ALL: [Section; 7] =
        [Section::Patch, Section::Tone(0), Section::Partial(0, 0), Section::Partial(0, 1), Section::Tone(1), Section::Partial(1, 0), Section::Partial(1, 1)];

    pub fn table(self) -> &'static [Spec] {
        match self {
            Section::Patch => PATCH,
            Section::Tone(_) => TONE,
            Section::Partial(..) => PARTIAL,
        }
    }

    /// Its first value in [`Patch::values`].
    pub fn start(self) -> usize {
        match self {
            Section::Patch => 0,
            Section::Tone(t) => TONE_AT[t],
            Section::Partial(t, k) => PARTIAL_AT + (2 * t + k) * PARTIAL.len(),
        }
    }

    /// What names it, in front of its values' names ("Upper P1 TVF Cutoff"); the patch's go bare.
    pub fn prefix(self) -> &'static str {
        match self {
            Section::Patch => "",
            Section::Tone(0) => "Upper ",
            Section::Tone(_) => "Lower ",
            Section::Partial(0, 0) => "Upper P1 ",
            Section::Partial(0, _) => "Upper P2 ",
            Section::Partial(_, 0) => "Lower P1 ",
            Section::Partial(..) => "Lower P2 ",
        }
    }

    /// The plugin parameter id of its value `i`: the patch's from 1, then a hundred for each section. Permanent.
    pub fn id(self, i: usize) -> u32 {
        let base = match self {
            Section::Patch => 0,
            Section::Tone(t) => 100 * (1 + t as u32),
            Section::Partial(t, k) => 300 + 100 * (2 * t + k) as u32,
        };
        base + 1 + i as u32
    }
}

impl Default for Patch {
    fn default() -> Patch {
        let mut values = [0.0; COUNT];
        for s in Section::ALL {
            for (v, spec) in values[s.start()..].iter_mut().zip(s.table()) {
                *v = spec.default;
            }
        }
        Patch { values }
    }
}

impl Patch {
    pub fn patch(&self, i: usize) -> f32 {
        self.values[i]
    }
    pub fn tone(&self, tone: usize, i: usize) -> f32 {
        self.values[TONE_AT[tone] + i]
    }
    pub fn partial(&self, tone: usize, partial: usize, i: usize) -> f32 {
        self.values[Section::Partial(tone, partial).start() + i]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_follow_the_d50_blocks_and_their_defaults_fit() {
        for (table, first, last) in [(PARTIAL, 0x00, 0x35), (TONE, 0x0a, 0x2f)] {
            for (i, s) in table.iter().enumerate() {
                assert_eq!(s.at, Some(first + i as u8), "{}", s.name);
            }
            assert_eq!(table.last().unwrap().at, Some(last));
        }
        for s in PARTIAL.iter().chain(TONE).chain(PATCH) {
            assert!(s.min <= s.default && s.default <= s.max, "{}", s.name);
            assert!(s.labels.is_empty() || s.labels.len() == (s.max - s.min) as usize + 1, "{}", s.name);
        }
        let mut ids: Vec<u32> = Section::ALL.iter().flat_map(|s| (0..s.table().len()).map(|i| s.id(i))).collect();
        assert_eq!(ids.len(), COUNT);
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), COUNT, "ids are unique");
    }
}
