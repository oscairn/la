// SPDX-License-Identifier: AGPL-3.0-or-later
//! PCM partials: the bank of waves they play, the built-in one (made here from formulas, so no recording ships), and
//! the playback of one wave at a key's pitch.

use alloc::string::String;
use alloc::vec::Vec;
use core::f32::consts::TAU;
use oscairn_sample_playback::view::GUARD_PRE;
use oscairn_sample_playback::SampleView;

/// The rate the built-in waves are made at.
pub const BUILT_IN_RATE: f32 = 32_000.0;
/// Fastest playback, in source frames per output frame, that the view's guard frames allow.
const MAX_STEP: f32 = 32.0;

/// One key/velocity region of a wave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub key_lo: u8,
    pub key_hi: u8,
    pub vel_lo: u8,
    pub vel_hi: u8,
    pub root: u8,
    /// Cents the playback is raised by: what brings the recording to its root.
    pub tune_cents: f32,
    /// Linear.
    pub gain: f32,
    pub start: u32,
    /// The frame after the last; 0: the sample's end.
    pub end: u32,
    pub loop_start: u32,
    pub loop_end: u32,
    pub looped: bool,
    /// Into [`Bank::samples`].
    pub sample: u16,
}

/// A wave: its name and its regions in [`Bank::regions`].
#[derive(Clone, Debug, PartialEq)]
pub struct Wave {
    pub name: String,
    pub first: u32,
    pub count: u32,
}

/// The waves PCM partials choose by number.
#[derive(Clone, Default)]
pub struct Bank {
    pub samples: Vec<SampleView>,
    pub regions: Vec<Region>,
    pub waves: Vec<Wave>,
}

impl Bank {
    /// Bytes of PCM held.
    pub fn bytes(&self) -> u64 {
        self.samples.iter().flat_map(SampleView::buffers).map(|b| b.len() as u64 * 2).sum()
    }

    /// The region of wave `wave` (wrapped into the bank) for a key and velocity: the one holding both, else the
    /// nearest.
    pub fn select(&self, wave: usize, key: u8, vel: u8) -> Option<&Region> {
        let w = self.waves.get(wave % self.waves.len().max(1))?;
        let start = w.first as usize;
        let end = start.checked_add(w.count as usize)?;
        let regions = self.regions.get(start..end)?;
        let dist = |lo: u8, hi: u8, x: u8| if x < lo { lo - x } else { x.saturating_sub(hi) };
        regions.iter().min_by_key(|r| (dist(r.key_lo, r.key_hi, key), dist(r.vel_lo, r.vel_hi, vel)))
    }
}

/// What a built-in wave is made of.
#[derive(Clone, Copy)]
enum Recipe {
    /// Partials (frequency over the root, level, decay time in s) and a noise click of this length, s.
    Struck(&'static [(f32, f32, f32)], f32),
    /// Noise through a resonance at this many times the root, of this Q, under an envelope rising and falling, s.
    Breath(f32, f32, f32, f32),
    /// A plucked string (a delay line with a low-pass in its loop) lasting this long, s.
    Pluck(f32),
    /// A sawtooth brightening over this long, s, with this much rosin noise: bowed and blown attacks.
    Swell(f32, f32),
    /// A loop of harmonics (number, level), whole cycles of the root.
    Harmonics(&'static [(u32, f32)]),
    /// A loop of noise.
    Noise,
}

/// The built-in waves: (name, recipe). Their numbers are what a patch names: permanent, new ones go at the end.
const RECIPES: [(&str, Recipe); 24] = [
    ("Marimba", Recipe::Struck(&[(1.0, 1.0, 0.35), (3.93, 0.35, 0.08), (9.2, 0.12, 0.03)], 0.004)),
    ("Vibes", Recipe::Struck(&[(1.0, 1.0, 1.2), (3.99, 0.3, 0.3), (10.6, 0.08, 0.1)], 0.002)),
    (
        "Bell",
        Recipe::Struck(&[(0.5, 0.5, 2.0), (1.0, 1.0, 1.6), (1.19, 0.6, 1.2), (1.5, 0.4, 0.9), (2.0, 0.35, 0.7), (2.74, 0.3, 0.4), (3.76, 0.2, 0.3)], 0.002),
    ),
    ("Glass", Recipe::Struck(&[(1.0, 1.0, 0.9), (2.32, 0.5, 0.5), (4.25, 0.3, 0.3), (6.63, 0.2, 0.2)], 0.001)),
    ("Kalimba", Recipe::Struck(&[(1.0, 1.0, 0.6), (5.95, 0.25, 0.05)], 0.003)),
    ("Steel Drum", Recipe::Struck(&[(1.0, 1.0, 0.5), (2.0, 0.6, 0.35), (3.0, 0.25, 0.2), (4.1, 0.15, 0.1)], 0.003)),
    ("Hammer", Recipe::Struck(&[(1.0, 0.6, 0.15), (2.0, 0.4, 0.1), (3.0, 0.3, 0.06), (4.02, 0.2, 0.04)], 0.012)),
    ("Tine", Recipe::Struck(&[(1.0, 0.5, 0.4), (7.1, 1.0, 0.015)], 0.001)),
    ("Breath", Recipe::Breath(2.0, 1.5, 0.05, 0.25)),
    ("Chiff", Recipe::Breath(6.0, 4.0, 0.002, 0.05)),
    ("Shaku", Recipe::Breath(1.0, 8.0, 0.03, 0.3)),
    ("Hiss", Recipe::Breath(16.0, 0.7, 0.001, 0.08)),
    ("Pluck", Recipe::Pluck(0.6)),
    ("Harp", Recipe::Pluck(1.5)),
    ("Bow", Recipe::Swell(0.12, 0.25)),
    ("Brass", Recipe::Swell(0.05, 0.04)),
    ("Organ", Recipe::Harmonics(&[(1, 1.0), (2, 0.7), (3, 0.5), (4, 0.35), (6, 0.25), (8, 0.2)])),
    ("Odd", Recipe::Harmonics(&[(1, 1.0), (3, 0.33), (5, 0.2), (7, 0.14), (9, 0.11), (11, 0.09)])),
    ("Formant", Recipe::Harmonics(&[(1, 0.3), (2, 0.5), (3, 1.0), (4, 0.8), (5, 0.3), (9, 0.25), (10, 0.3), (11, 0.15)])),
    ("Hollow", Recipe::Harmonics(&[(1, 1.0), (4, 0.5), (8, 0.25), (12, 0.12)])),
    ("Spectrum", Recipe::Harmonics(&[(5, 0.6), (6, 0.8), (7, 1.0), (13, 0.5), (14, 0.4), (19, 0.3), (27, 0.2)])),
    ("Glass Loop", Recipe::Harmonics(&[(1, 1.0), (7, 0.3), (12, 0.25), (17, 0.2)])),
    ("Choir", Recipe::Harmonics(&[(1, 0.6), (2, 1.0), (3, 0.7), (4, 0.25), (8, 0.15), (9, 0.2), (10, 0.12)])),
    ("Noise Loop", Recipe::Noise),
];

/// The period of the loops' fundamental, in frames: a whole number, so a loop of whole cycles meets itself exactly. It
/// is 250 Hz at 32 kHz; the region's tuning brings it to middle C.
const PERIOD: usize = 128;
const LOOP_CYCLES: usize = 32;

fn noise(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed >> 8) as f32 / (1 << 23) as f32 - 1.0
}

/// One built-in wave's frames, a loop if it has one, and how far its pitch is from middle C, cents.
fn make(recipe: Recipe, seed: u32) -> (Vec<f32>, Option<(u32, u32)>, f32) {
    let rate = BUILT_IN_RATE;
    let root = 261.625_58;
    let mut seed = seed | 1;
    let frames = |s: f32| (s * rate) as usize;
    let fade_tail = |x: &mut Vec<f32>| {
        let n = x.len().min(256);
        let len = x.len();
        for (i, v) in x[len - n..].iter_mut().enumerate() {
            *v *= 1.0 - i as f32 / n as f32;
        }
    };
    match recipe {
        Recipe::Struck(partials, click) => {
            let longest = partials.iter().map(|p| p.2).fold(click, f32::max);
            let mut x: Vec<f32> = (0..frames(longest * 1.5))
                .map(|i| {
                    let t = i as f32 / rate;
                    partials.iter().map(|&(ratio, level, decay)| level * libm::expf(-6.9 * t / decay) * libm::sinf(TAU * root * ratio * t)).sum::<f32>()
                })
                .collect();
            let mut low = 0.0;
            for (i, v) in x.iter_mut().take(frames(click)).enumerate() {
                low += (noise(&mut seed) - low) * 0.5;
                *v += 0.6 * low * (1.0 - i as f32 / frames(click) as f32);
            }
            fade_tail(&mut x);
            (x, None, 0.0)
        }
        Recipe::Breath(ratio, q, rise, fall) => {
            // A state-variable band-pass.
            let f = 2.0 * libm::sinf(core::f32::consts::PI * (root * ratio / rate).min(0.24));
            let (mut low, mut band) = (0.0f32, 0.0f32);
            let mut x: Vec<f32> = (0..frames(rise + fall * 1.5))
                .map(|i| {
                    let t = i as f32 / rate;
                    let env = if t < rise { t / rise } else { libm::expf(-6.9 * (t - rise) / fall) };
                    let high = noise(&mut seed) - low - band / q;
                    band += f * high;
                    low += f * band;
                    env * band
                })
                .collect();
            fade_tail(&mut x);
            (x, None, 0.0)
        }
        Recipe::Pluck(length) => {
            let period = rate / root;
            let n = period as usize;
            let mut line: Vec<f32> = (0..n).map(|_| noise(&mut seed)).collect();
            let mut prev = 0.0;
            let mut x = Vec::with_capacity(frames(length));
            // The loop's gain sets the decay: -60 dB over `length`.
            let g = libm::powf(0.001, period / (length * rate));
            for i in 0..frames(length) {
                let v = line[i % n];
                let next = g * 0.5 * (v + prev);
                prev = v;
                line[i % n] = next;
                x.push(v);
            }
            fade_tail(&mut x);
            // The delay line is a whole number of frames long, a little sharp of middle C.
            (x, None, -1200.0 * libm::log2f(rate / n as f32 / root))
        }
        Recipe::Swell(time, rosin) => {
            let len = frames(time * 4.0);
            let mut phase = 0.0f32;
            let mut low = 0.0f32;
            let mut x: Vec<f32> = (0..len)
                .map(|i| {
                    let t = i as f32 / rate;
                    let bright = (t / time).min(1.0);
                    phase += root / rate;
                    phase -= libm::floorf(phase);
                    let saw = 2.0 * phase - 1.0;
                    low += (saw - low) * (0.05 + 0.6 * bright);
                    let env = (t / (0.3 * time)).min(1.0) * (1.0 - 0.3 * (t / (time * 4.0)));
                    env * (low + rosin * noise(&mut seed) * (1.0 - bright * 0.7))
                })
                .collect();
            fade_tail(&mut x);
            (x, None, 0.0)
        }
        Recipe::Harmonics(harmonics) => {
            let len = PERIOD * LOOP_CYCLES;
            let x: Vec<f32> = (0..len)
                .map(|i| harmonics.iter().map(|&(n, level)| level * libm::sinf(TAU * (n as usize * i % PERIOD) as f32 / PERIOD as f32)).sum())
                .collect();
            (x, Some((0, len as u32)), 1200.0 * libm::log2f(root / (rate / PERIOD as f32)))
        }
        Recipe::Noise => {
            let len = frames(0.5);
            let x: Vec<f32> = (0..len).map(|_| noise(&mut seed)).collect();
            (x, Some((0, len as u32)), 0.0)
        }
    }
}

impl Bank {
    /// The built-in bank, Oscairn: every wave made from its formula, each at its own peak level.
    pub fn built_in() -> Bank {
        let mut bank = Bank::default();
        for (i, (name, recipe)) in RECIPES.iter().enumerate() {
            let (x, looped, cents) = make(*recipe, 0x9e37_79b9u32.wrapping_mul(i as u32 + 1));
            let peak = x.iter().fold(1.0e-6f32, |m, v| m.max(v.abs()));
            let pcm: Vec<i16> = x.iter().map(|v| (v / peak * 26_000.0) as i16).collect();
            let Ok(view) = SampleView::whole(&pcm, 1, BUILT_IN_RATE) else { continue };
            let (loop_start, loop_end) = looped.unwrap_or((0, 0));
            bank.regions.push(Region {
                key_lo: 0,
                key_hi: 127,
                vel_lo: 0,
                vel_hi: 127,
                root: 60,
                tune_cents: cents,
                gain: 1.0,
                start: 0,
                end: 0,
                loop_start,
                loop_end,
                looped: looped.is_some(),
                sample: bank.samples.len() as u16,
            });
            bank.waves.push(Wave { name: (*name).into(), first: bank.regions.len() as u32 - 1, count: 1 });
            bank.samples.push(view);
        }
        bank
    }

    /// The built-in waves' names, in number order.
    pub fn built_in_names() -> impl Iterator<Item = &'static str> {
        RECIPES.iter().map(|r| r.0)
    }
}

/// One PCM partial's place in its wave.
#[derive(Clone, Copy)]
pub struct Play {
    pub active: bool,
    sample: u16,
    frame: u32,
    frac: f32,
    /// Source frames per output frame at the note's own pitch.
    step: f32,
    end: u32,
    loop_start: u32,
    loop_end: u32,
    looped: bool,
    gain: f32,
}

impl Play {
    pub const IDLE: Play = Play { active: false, sample: 0, frame: 0, frac: 0.0, step: 1.0, end: 0, loop_start: 0, loop_end: 0, looped: false, gain: 0.0 };

    /// Starts wave `wave` for `key` (fractional: the partial's own tuning) at `vel` 0 to 127, from `rate`.
    pub fn start(&mut self, bank: &Bank, wave: usize, key: f32, vel: u8, rate: f32) {
        let Some(r) = bank.select(wave, key.clamp(0.0, 127.0) as u8, vel) else { return *self = Play::IDLE };
        let Some(view) = bank.samples.get(usize::from(r.sample)) else { return *self = Play::IDLE };
        let total = view.frames();
        let end = if r.end == 0 || r.end > total { total } else { r.end };
        let semitones = key - f32::from(r.root) + r.tune_cents * 0.01;
        *self = Play {
            active: total > 1,
            sample: r.sample,
            frame: r.start.min(total.saturating_sub(1)),
            frac: 0.0,
            step: libm::powf(2.0, semitones / 12.0) * view.rate() / rate,
            end,
            loop_start: r.loop_start,
            loop_end: r.loop_end,
            looped: r.looped && r.loop_end > r.loop_start && r.loop_end <= end,
            gain: r.gain,
        };
    }

    /// Fills `out` with the next frames, at `ratio` times the note's pitch, times a gain from `from` rising by
    /// `step` a frame.
    pub fn run(&mut self, bank: &Bank, ratio: f32, out: &mut [f32], from: f32, step: f32) {
        out.fill(0.0);
        if !self.active {
            return;
        }
        let Some((data, channels)) = bank.samples.get(usize::from(self.sample)).and_then(|v| v.buffers().next().map(|b| (b, v.channels()))) else {
            self.active = false;
            return;
        };
        let c = usize::from(channels);
        let raw_advance = self.step * ratio;
        let advance = if raw_advance.is_finite() { raw_advance.clamp(0.0, MAX_STEP) } else { 0.0 };
        for (n, x) in out.iter_mut().enumerate() {
            if !self.looped && self.frame + 1 >= self.end {
                self.active = false;
                return;
            }
            let at = |k: u32| -> f32 {
                let mut i = self.frame + k;
                if self.looped && i >= self.loop_end {
                    i = self.loop_start + (i - self.loop_end) % (self.loop_end - self.loop_start);
                }
                // The view keeps GUARD_PRE frames before the first.
                let idx = (GUARD_PRE as usize - 1 + i as usize) * c;
                data.get(idx).map_or(0.0, |&s| f32::from(s) * (1.0 / 32768.0))
            };
            let y = cubic([at(0), at(1), at(2), at(3)], self.frac);
            self.frac += advance;
            let whole = self.frac as u32;
            self.frac -= whole as f32;
            self.frame += whole;
            if self.looped && self.frame >= self.loop_end {
                self.frame = self.loop_start + (self.frame - self.loop_end) % (self.loop_end - self.loop_start);
            }
            *x = y * self.gain * (from + step * n as f32);
        }
    }
}

fn cubic(y: [f32; 4], t: f32) -> f32 {
    let a = -0.5 * y[0] + 1.5 * y[1] - 1.5 * y[2] + 0.5 * y[3];
    let b = y[0] - 2.5 * y[1] + 2.0 * y[2] - 0.5 * y[3];
    let c = -0.5 * y[0] + 0.5 * y[2];
    ((a * t + b) * t + c) * t + y[1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_bank_has_every_wave_and_its_loops_play_on() {
        let bank = Bank::built_in();
        assert_eq!(bank.waves.len(), RECIPES.len());
        for w in 0..bank.waves.len() {
            let mut p = Play::IDLE;
            p.start(&bank, w, 60.0, 100, 48_000.0);
            let mut x = vec![0.0; 4 * 48_000];
            x.chunks_mut(16).for_each(|x| p.run(&bank, 1.0, x, 1.0, 0.0));
            assert!(x.iter().all(|v| v.is_finite() && v.abs() < 1.5), "{}", bank.waves[w].name);
            assert!(x[..4800].iter().any(|v| v.abs() > 0.05), "{} sounds", bank.waves[w].name);
            assert_eq!(p.active, bank.regions[w].looped, "{} ends unless it loops", bank.waves[w].name);
        }
    }

    #[test]
    fn wave_select_handles_regions_past_u16_max() {
        let region = Region {
            key_lo: 0,
            key_hi: 127,
            vel_lo: 0,
            vel_hi: 127,
            root: 60,
            tune_cents: 0.0,
            gain: 1.0,
            start: 0,
            end: 0,
            loop_start: 0,
            loop_end: 0,
            looped: false,
            sample: 0,
        };
        let mut bank = Bank { samples: Vec::new(), regions: vec![region; 66_000], waves: Vec::new() };
        bank.regions[65_600].root = 72;
        bank.waves.push(Wave { name: "high".into(), first: 65_600, count: 1 });
        assert_eq!(bank.select(0, 60, 100).unwrap().root, 72);
    }
}
