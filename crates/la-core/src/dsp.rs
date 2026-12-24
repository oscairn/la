// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pieces a partial, a tone and a patch are made of: envelopes, LFOs, the oscillator, the TVF, the EQ, the chorus,
//! the reverb and the 32 kHz path. None allocates after it is made.

use alloc::vec;
use alloc::vec::Vec;
use core::f32::consts::{PI, TAU};

/// Below this a value is taken as silence and set to zero, so no denormal number is kept.
pub const TINY: f32 = 1.0e-20;

/// A five-stage envelope: from `start` it moves to L1, L2 and L3 in T1 to T3, to the sustain level in T4 and holds it
/// while the key is down, then goes to `end` in T5. Levels 0 to 1, times in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvShape {
    pub start: f32,
    pub levels: [f32; 4],
    pub end: f32,
    pub times: [f32; 5],
}

#[derive(Clone, Copy)]
pub struct Env {
    /// 0..=3 the attack and decay stages, 4 sustain, 5 release, 6 done.
    stage: u8,
    from: f32,
    pub value: f32,
    /// Fraction of the stage done, and its step per sample.
    at: f32,
    step: f32,
}

impl Env {
    pub const IDLE: Env = Env { stage: 6, from: 0.0, value: 0.0, at: 0.0, step: 0.0 };

    pub fn start(&mut self, shape: &EnvShape, rate: f32) {
        *self = Env { stage: 0, from: shape.start, value: shape.start, at: 0.0, step: step(shape.times[0], rate) };
    }

    pub fn release(&mut self, shape: &EnvShape, rate: f32) {
        if self.stage < 5 {
            *self = Env { stage: 5, from: self.value, value: self.value, at: 0.0, step: step(shape.times[4], rate) };
        }
    }

    pub fn done(&self) -> bool {
        self.stage == 6
    }

    /// Advances `n` samples (a control-rate tick) and gives the level.
    pub fn tick(&mut self, shape: &EnvShape, rate: f32, n: usize) -> f32 {
        let target = |stage: u8| match stage {
            0..=3 => shape.levels[stage as usize],
            _ => shape.end,
        };
        if self.stage < 4 || self.stage == 5 {
            self.at += self.step * n as f32;
            if self.at >= 1.0 {
                self.value = target(self.stage);
                self.from = self.value;
                self.at = 0.0;
                self.stage = match self.stage {
                    3 => 4,
                    5 => 6,
                    s => s + 1,
                };
                if self.stage < 4 {
                    self.step = step(shape.times[self.stage as usize], rate);
                }
            } else {
                self.value = self.from + (target(self.stage) - self.from) * self.at;
            }
        }
        if self.stage == 4 {
            self.value = shape.levels[3];
        }
        self.value
    }
}

fn step(seconds: f32, rate: f32) -> f32 {
    1.0 / (seconds * rate).max(1.0)
}

/// The D-50's envelope time 0 to 100 as seconds: about 1 ms at 0, 10 s at 100, even steps in the log.
pub fn env_time(t: f32) -> f32 {
    0.001 * libm::powf(10.0, t.clamp(0.0, 100.0) * 0.04)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LfoWave {
    Triangle,
    Sawtooth,
    Square,
    Random,
}

/// A tone's LFO: its phase, the fade-in after its delay and the random wave's held value.
#[derive(Clone, Copy)]
pub struct Lfo {
    phase: f32,
    held: f32,
    /// Seconds since the LFO started.
    age: f32,
    seed: u32,
}

impl Lfo {
    pub const fn new(seed: u32) -> Lfo {
        Lfo { phase: 0.0, held: 0.0, age: 0.0, seed: seed | 1 }
    }

    /// From its start: what a key-synced LFO does at each note.
    pub fn restart(&mut self) {
        self.phase = 0.0;
        self.age = 0.0;
    }

    /// Advances `seconds` and gives the value, -1 to 1, after the delay faded in over as long again.
    pub fn tick(&mut self, wave: LfoWave, hz: f32, delay: f32, seconds: f32) -> f32 {
        self.age = (self.age + seconds).min(1000.0);
        self.phase += hz * seconds;
        if self.phase >= 1.0 {
            self.phase -= libm::floorf(self.phase);
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 17;
            self.seed ^= self.seed << 5;
            self.held = (self.seed >> 8) as f32 / (1 << 23) as f32 - 1.0;
        }
        let p = self.phase;
        let v = match wave {
            LfoWave::Triangle => 1.0 - 4.0 * libm::fabsf(p - 0.5),
            LfoWave::Sawtooth => 2.0 * p - 1.0,
            LfoWave::Square => {
                if p < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            LfoWave::Random => self.held,
        };
        let fade = if delay <= 0.0 { 1.0 } else { ((self.age - delay) / delay.max(0.01)).clamp(0.0, 1.0) };
        v * fade
    }
}

/// A band-limited step: the correction around a jump at phase 0 for a phase moving `dt` per sample.
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

/// The synth partial's wave generator. The square is high for `width` of the cycle. The sawtooth is LA's: a ramp
/// that is cut to silence for the rest of the cycle, so pulse width narrows it as it does the square.
#[derive(Clone, Copy)]
pub struct Osc {
    pub phase: f32,
}

impl Osc {
    /// One sample; `dt` is cycles per sample, `width` 0.02 to 0.98.
    pub fn next(&mut self, saw: bool, dt: f32, width: f32) -> f32 {
        let dt = dt.clamp(1.0e-7, 0.45);
        let p = self.phase;
        let down = p - width + if p < width { 1.0 } else { 0.0 };
        let y = if saw {
            // Rises from -1 to 1 while open, then rests at 0: a jump of -1 at the cut and of -1 at the wrap.
            let mut y = if p < width { 2.0 * p / width - 1.0 } else { 0.0 };
            // `blep` smooths a jump of 2.
            y -= 0.5 * blep(p, dt);
            y -= 0.5 * blep(down, dt);
            y
        } else {
            let mut y = if p < width { 1.0 } else { -1.0 };
            y += blep(p, dt);
            y -= blep(down, dt);
            y
        };
        self.phase = p + dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        y
    }
}

/// A one-pole high-pass near 10 Hz that takes out the offset a narrowed square has (its mean is `2 * width - 1`),
/// so the TVF and the reverb, whose combs gain several times at 0 Hz, are fed a centred wave.
#[derive(Clone, Copy, Default)]
pub struct DcBlock {
    pub(crate) x: f32,
    pub(crate) y: f32,
}

impl DcBlock {
    /// The pole for `rate`: give it to [`DcBlock::run`].
    pub fn pole(rate: f32) -> f32 {
        1.0 - TAU * 10.0 / rate
    }

    pub fn run(&mut self, x: f32, pole: f32) -> f32 {
        let y = x - self.x + pole * self.y;
        self.x = x;
        self.y = if libm::fabsf(y) < TINY { 0.0 } else { y };
        y
    }
}

/// A four-pole low-pass of four one-pole stages in a loop, solved without a delay in the loop (the TVF). `k` is the
/// feedback, 0 to just under 4, where it rings by itself.
#[derive(Clone, Copy, Default)]
pub struct Ladder {
    pub(crate) s: [f32; 4],
}

impl Ladder {
    pub fn run(&mut self, x: f32, g: f32, k: f32) -> f32 {
        let gg = g / (1.0 + g);
        let gg2 = gg * gg;
        let big_g = gg2 * gg2;
        let one = 1.0 / (1.0 + g);
        let s = &self.s;
        let sigma = gg2 * gg * s[0] * one + gg2 * s[1] * one + gg * s[2] * one + s[3] * one;
        let u = (x - k * sigma) / (1.0 + k * big_g);
        // Keeps the resonance bounded when the cutoff moves fast.
        let mut v = u.clamp(-4.0, 4.0);
        for s in self.s.iter_mut() {
            let w = (v - *s) * gg;
            let y = w + *s;
            *s = y + w;
            if libm::fabsf(*s) < TINY {
                *s = 0.0;
            }
            v = y;
        }
        v
    }
}

/// `g` of the TVF for a cutoff in Hz.
pub fn ladder_g(hz: f32, rate: f32) -> f32 {
    libm::tanf(PI * (hz / rate).clamp(1.0e-5, 0.49))
}

/// A biquad, direct form I, with RBJ's shelves and peak.
#[derive(Clone, Copy, Default)]
pub struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl Biquad {
    pub fn low_shelf(hz: f32, db: f32, rate: f32) -> Biquad {
        let a = libm::powf(10.0, db / 40.0);
        let w = TAU * (hz / rate).min(0.49);
        let (sin, cos) = (libm::sinf(w), libm::cosf(w));
        let alpha = sin / 2.0 * core::f32::consts::SQRT_2;
        let sq = 2.0 * libm::sqrtf(a) * alpha;
        Biquad::norm(
            [a * ((a + 1.0) - (a - 1.0) * cos + sq), 2.0 * a * ((a - 1.0) - (a + 1.0) * cos), a * ((a + 1.0) - (a - 1.0) * cos - sq)],
            [(a + 1.0) + (a - 1.0) * cos + sq, -2.0 * ((a - 1.0) + (a + 1.0) * cos), (a + 1.0) + (a - 1.0) * cos - sq],
        )
    }

    pub fn peak(hz: f32, q: f32, db: f32, rate: f32) -> Biquad {
        let a = libm::powf(10.0, db / 40.0);
        let w = TAU * (hz / rate).min(0.49);
        let (sin, cos) = (libm::sinf(w), libm::cosf(w));
        let alpha = sin / (2.0 * q.max(0.1));
        Biquad::norm([1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a], [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a])
    }

    fn norm(b: [f32; 3], a: [f32; 3]) -> Biquad {
        Biquad { b: [b[0] / a[0], b[1] / a[0], b[2] / a[0]], a: [a[1] / a[0], a[2] / a[0]], x: [0.0; 2], y: [0.0; 2] }
    }

    /// New coefficients, keeping what the filter holds.
    pub fn retune(&mut self, other: Biquad) {
        self.b = other.b;
        self.a = other.a;
    }

    pub fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1] - self.a[0] * self.y[0] - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [if libm::fabsf(y) < TINY { 0.0 } else { y }, self.y[0]];
        self.y[0]
    }
}

/// A delay line of a fixed length, read between samples.
pub struct Delay {
    buf: Vec<f32>,
    at: usize,
}

impl Delay {
    pub fn new(len: usize) -> Delay {
        Delay { buf: vec![0.0; len.max(4)], at: 0 }
    }

    pub fn clear(&mut self) {
        self.buf.fill(0.0);
    }

    pub fn push(&mut self, x: f32) {
        self.at = if self.at + 1 == self.buf.len() { 0 } else { self.at + 1 };
        self.buf[self.at] = if libm::fabsf(x) < TINY { 0.0 } else { x };
    }

    /// `samples` ago, 0 the last pushed; at most the length less two.
    pub fn read(&self, samples: f32) -> f32 {
        let n = self.buf.len();
        let d = samples.clamp(0.0, (n - 2) as f32);
        let whole = d as usize;
        let frac = d - whole as f32;
        let i = (self.at + n - whole) % n;
        let j = (i + n - 1) % n;
        self.buf[i] + (self.buf[j] - self.buf[i]) * frac
    }

    pub fn tap(&self, samples: usize) -> f32 {
        let n = self.buf.len();
        self.buf[(self.at + n - samples.min(n - 1)) % n]
    }
}

/// The tone's chorus: one mono input, two modulated taps in quadrature for the sides. `feedback` makes it a flanger.
pub struct Chorus {
    line: Delay,
    phase: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChorusSettings {
    /// Centre delay, ms, and how far the taps swing, ms.
    pub delay_ms: f32,
    pub depth_ms: f32,
    pub hz: f32,
    pub feedback: f32,
    /// 0 dry only to 1 wet only.
    pub balance: f32,
}

impl Chorus {
    pub fn new(rate: f32) -> Chorus {
        Chorus { line: Delay::new((0.05 * rate) as usize + 4), phase: 0.0 }
    }

    pub fn clear(&mut self) {
        self.line.clear();
    }

    /// Its LFO's phase, 0 to 1.
    pub fn phase(&self) -> f32 {
        self.phase
    }

    pub fn run(&mut self, x: f32, s: &ChorusSettings, rate: f32) -> (f32, f32) {
        self.phase += s.hz / rate;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        let ms = rate * 0.001;
        let l = (s.delay_ms + s.depth_ms * libm::sinf(TAU * self.phase)) * ms;
        let r = (s.delay_ms + s.depth_ms * libm::cosf(TAU * self.phase)) * ms;
        let (wl, wr) = (self.line.read(l), self.line.read(r));
        self.line.push(x + s.feedback * wl);
        let dry = 1.0 - s.balance;
        (dry * x + s.balance * wl, dry * x + s.balance * wr)
    }
}

/// The patch's reverb: four combs and two all-passes on each side (Schroeder and Moorer's plan), its room set by
/// `size` (0.3 to 1.2 of the base lengths), `decay` (seconds to -60 dB) and `damp` (0 bright to 1 dark).
pub struct Reverb {
    combs: [[Delay; 4]; 2],
    lows: [[f32; 4]; 2],
    passes: [[Delay; 2]; 2],
    pre: Delay,
    echo: [Delay; 2],
    lengths: [[usize; 4]; 2],
    pass_lengths: [[usize; 2]; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReverbSettings {
    pub size: f32,
    pub decay: f32,
    pub damp: f32,
    pub pre_ms: f32,
    /// 0 dry only to 1 wet only.
    pub balance: f32,
}

const COMBS: [f32; 4] = [29.7, 37.1, 41.1, 43.7];
const PASSES: [f32; 2] = [5.0, 1.7];
/// The right side's lengths are a little longer, so the sides differ.
const SPREAD: f32 = 1.037;

impl Reverb {
    pub fn new(rate: f32) -> Reverb {
        let ms = rate * 0.001;
        let max = 1.2 * SPREAD * ms;
        Reverb {
            combs: core::array::from_fn(|_| core::array::from_fn(|i| Delay::new((COMBS[i] * max) as usize + 4))),
            lows: [[0.0; 4]; 2],
            passes: core::array::from_fn(|_| core::array::from_fn(|i| Delay::new((PASSES[i] * SPREAD * ms) as usize + 4))),
            pre: Delay::new((0.1 * rate) as usize + 4),
            echo: [Delay::new((0.4 * rate) as usize + 4), Delay::new((0.4 * rate) as usize + 4)],
            lengths: [[1; 4]; 2],
            pass_lengths: core::array::from_fn(|side| core::array::from_fn(|i| (PASSES[i] * ms * if side == 1 { SPREAD } else { 1.0 }) as usize)),
        }
    }

    pub fn clear(&mut self) {
        self.combs.iter_mut().flatten().chain(self.passes.iter_mut().flatten()).for_each(Delay::clear);
        self.pre.clear();
        self.echo.iter_mut().for_each(Delay::clear);
        self.lows = [[0.0; 4]; 2];
    }

    pub fn set_size(&mut self, size: f32, rate: f32) {
        let ms = rate * 0.001;
        for (side, lengths) in self.lengths.iter_mut().enumerate() {
            for (n, comb) in lengths.iter_mut().zip(COMBS) {
                *n = ((comb * size.clamp(0.3, 1.2) * ms * if side == 1 { SPREAD } else { 1.0 }) as usize).max(1);
            }
        }
    }

    /// The delay types instead of the reverb: an echo on each side after `left_ms` and `right_ms` (at most 400), each
    /// fed back into the other.
    #[allow(clippy::too_many_arguments)]
    pub fn echo(&mut self, l: f32, r: f32, left_ms: f32, right_ms: f32, feedback: f32, balance: f32, rate: f32) -> (f32, f32) {
        let ms = rate * 0.001;
        let (a, b) = (self.echo[0].read(left_ms * ms), self.echo[1].read(right_ms * ms));
        let x = 0.5 * (l + r);
        self.echo[0].push(x + feedback * b);
        self.echo[1].push(feedback * a);
        let dry = 1.0 - balance;
        (dry * l + balance * a, dry * r + balance * b)
    }

    pub fn run(&mut self, l: f32, r: f32, s: &ReverbSettings, rate: f32) -> (f32, f32) {
        self.pre.push(0.5 * (l + r));
        let x = 0.25 * self.pre.read(s.pre_ms * rate * 0.001);
        let mut out = [0.0f32; 2];
        for (side, out) in out.iter_mut().enumerate() {
            let mut sum = 0.0;
            for i in 0..4 {
                let n = self.lengths[side][i];
                let g = libm::powf(0.001, n as f32 / (s.decay.max(0.1) * rate));
                let y = self.combs[side][i].tap(n - 1);
                let low = &mut self.lows[side][i];
                *low = y + (*low - y) * s.damp;
                if libm::fabsf(*low) < TINY {
                    *low = 0.0;
                }
                self.combs[side][i].push(x + g * *low);
                sum += y;
            }
            for i in 0..2 {
                let n = self.pass_lengths[side][i].max(1);
                let d = self.passes[side][i].tap(n - 1);
                let v = sum + 0.5 * d;
                self.passes[side][i].push(v);
                sum = d - 0.5 * v;
            }
            *out = sum;
        }
        let dry = 1.0 - s.balance;
        (dry * l + s.balance * out[0], dry * r + s.balance * out[1])
    }
}

/// The 32 kHz path: holds each sample for a 32 kHz period, as a 32 kHz converter would, and rounds to 16 bits. A
/// one-pole low-pass near 14 kHz before it stands in for the original's output filter.
#[derive(Clone, Copy, Default)]
pub struct Digital {
    held: [f32; 2],
    at: f32,
    low: [f32; 2],
}

impl Digital {
    pub fn run(&mut self, l: f32, r: f32, rate: f32) -> (f32, f32) {
        let a = 1.0 - libm::expf(-TAU * 14_000.0f32.min(0.45 * rate) / rate);
        for (low, x) in self.low.iter_mut().zip([l, r]) {
            *low += (x - *low) * a;
            if libm::fabsf(*low) < TINY {
                *low = 0.0;
            }
        }
        self.at += 32_000.0 / rate;
        if self.at >= 1.0 {
            self.at -= libm::floorf(self.at);
            self.held = self.low.map(|x| libm::roundf(x * 32768.0) / 32768.0);
        }
        (self.held[0], self.held[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_envelope_walks_its_stages_and_ends() {
        let shape = EnvShape { start: 0.0, levels: [1.0, 0.5, 0.25, 0.75], end: 0.0, times: [0.01, 0.01, 0.01, 0.01, 0.01] };
        let mut e = Env::IDLE;
        e.start(&shape, 1000.0);
        let mut v = [0.0; 5];
        for x in &mut v {
            for _ in 0..10 {
                *x = e.tick(&shape, 1000.0, 1);
            }
        }
        assert_eq!(v, [1.0, 0.5, 0.25, 0.75, 0.75]);
        e.release(&shape, 1000.0);
        for _ in 0..10 {
            e.tick(&shape, 1000.0, 1);
        }
        assert!(e.done() && e.value == 0.0);
    }

    #[test]
    fn the_oscillators_stay_in_range_and_pulse_width_narrows_the_saw() {
        for saw in [false, true] {
            let mut o = Osc { phase: 0.0 };
            let x: Vec<f32> = (0..4800).map(|_| o.next(saw, 440.0 / 48000.0, 0.5)).collect();
            assert!(x.iter().all(|v| v.abs() <= 1.6), "saw {saw}");
        }
        let mut o = Osc { phase: 0.0 };
        let silent = (0..1000).filter(|_| o.next(true, 0.01, 0.25) == 0.0).count();
        assert!((700..=760).contains(&silent), "{silent}");
    }

    #[test]
    fn the_tvf_passes_lows_cuts_highs_and_rings_with_resonance() {
        let rms = |hz: f32, k: f32| {
            let mut f = Ladder::default();
            let g = ladder_g(1000.0, 48000.0);
            let x: Vec<f32> = (0..9600).map(|i| f.run(libm::sinf(TAU * hz * i as f32 / 48000.0), g, k)).collect();
            libm::sqrtf(x[4800..].iter().map(|v| v * v).sum::<f32>() / 4800.0)
        };
        assert!(rms(100.0, 0.0) > 0.65 && rms(8000.0, 0.0) < 0.01);
        assert!(rms(1000.0, 3.5) > 2.0 * rms(1000.0, 0.0));
    }
}
