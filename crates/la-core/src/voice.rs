// SPDX-License-Identifier: AGPL-3.0-or-later
//! One sounding tone: its two partials, the structure that joins them (with the ring modulator), and its pitch
//! envelope.

use crate::dsp::{env_time, exp2, ladder_g, run_pair, DcBlock, Env, EnvShape, Ladder, LadderCoefs, Lfo, LfoWave, Osc};
use crate::params::{p, t, Patch};
use crate::pcm::{Bank, Play};
use crate::{Note, CHUNK};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Free,
    Sounding,
    /// Ending in a few milliseconds: replaced, choked or over the polyphony.
    Fading,
}

/// What the tone's controllers are now.
#[derive(Clone, Copy, Default)]
pub struct Controls {
    /// Semitones.
    pub bend: f32,
    /// The modulation lever and channel aftertouch, 0 to 1.
    pub lever: f32,
    pub aftertouch: f32,
    /// The tone's three LFOs that are not key-synced, -1 to 1.
    pub lfos: [f32; 3],
}

const KEYFOLLOW: [f32; 17] = [-1.0, -0.5, -0.25, 0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.0, 1.25, 1.5, 2.0, 1.0, 1.0];
/// Cents per semitone of stretch the WG's two stretched keyfollows add.
const STRETCH: [f32; 2] = [0.3, 0.6];
/// One step of the TVF's cutoff, in octaves: 100 steps from 20 Hz to above hearing.
const CUTOFF_OCTAVE: f32 = 0.103;

/// The structures' partials: whether each is PCM, and whether the second is heard through the ring modulator.
pub fn structure(n: usize) -> ([bool; 2], bool) {
    match n {
        0 => ([false, false], false),
        1 => ([false, false], true),
        2 => ([true, false], false),
        3 => ([true, false], true),
        4 => ([false, true], true),
        5 => ([true, true], false),
        _ => ([true, true], true),
    }
}

pub fn lfo_wave(v: f32) -> LfoWave {
    [LfoWave::Triangle, LfoWave::Sawtooth, LfoWave::Square, LfoWave::Random][(v as usize).min(3)]
}

/// The LFO's rate, 0 to 100, in Hz: 0.05 to about 25.
pub fn lfo_hz(v: f32) -> f32 {
    0.05 * exp2(v * 0.09)
}

/// The LFO's delay, 0 to 100, in seconds; 0 is none.
pub fn lfo_delay(v: f32) -> f32 {
    if v <= 0.0 {
        0.0
    } else {
        env_time(v) * 0.5
    }
}

fn db(x: f32) -> f32 {
    libm::powf(10.0, x / 20.0)
}

/// How far past the bias point a key is, in octaves: 0 on the point's own side.
fn bias(point: f32, key: f32) -> f32 {
    let point = point as usize;
    let at = 33.0 + (point % 64) as f32;
    if point < 64 {
        ((at - key) / 12.0).max(0.0)
    } else {
        ((key - at) / 12.0).max(0.0)
    }
}

/// An LFO select's LFO and sign.
fn select(v: f32) -> (usize, f32) {
    let v = v as usize;
    ((v / 2).min(2), if v.is_multiple_of(2) { 1.0 } else { -1.0 })
}

/// How far a time keyfollow of 0 to 4 shortens times per octave above middle C.
fn time_keyfollow(amount: f32, key: f32) -> f32 {
    libm::powf(2.0, -amount * 0.25 * (key - 60.0) / 12.0)
}

#[derive(Clone, Copy)]
struct Part {
    pcm: bool,
    osc: Osc,
    dc: DcBlock,
    play: Play,
    ladder: Ladder,
    tvf: Env,
    tvf_shape: EnvShape,
    tva: Env,
    tva_shape: EnvShape,
    /// The gain the level, velocity and bias give.
    gain: f32,
    /// The TVA's gain at the end of the last chunk.
    amp: f32,
    /// Cutoff steps before the envelope and the modulation.
    cutoff: f32,
    depth: f32,
    /// Semitones from A4 before modulation, and how much of the bend it follows.
    pitch: f32,
    bend: f32,
    /// The pitch the PCM wave was started at.
    started: f32,
    pulse: f32,
}

impl Part {
    const IDLE: Part = Part {
        pcm: false,
        osc: Osc { phase: 0.0 },
        dc: DcBlock { x: 0.0, y: 0.0 },
        play: Play::IDLE,
        ladder: Ladder { s: [0.0; 4] },
        tvf: Env::IDLE,
        tvf_shape: EnvShape { start: 0.0, levels: [0.0; 4], end: 0.0, times: [0.0; 5] },
        tva: Env::IDLE,
        tva_shape: EnvShape { start: 0.0, levels: [0.0; 4], end: 0.0, times: [0.0; 5] },
        gain: 0.0,
        amp: 0.0,
        cutoff: 0.0,
        depth: 0.0,
        pitch: 0.0,
        bend: 0.0,
        started: 0.0,
        pulse: 0.0,
    };
}

#[derive(Clone, Copy)]
pub struct Voice {
    pub state: State,
    pub note: Note,
    pub tone: usize,
    pub held: bool,
    /// Held by the pedal after the key went up.
    pub sustained: bool,
    /// The chase's level for this sounding, 1 for the first.
    level: f32,
    /// Semitones still to glide to the key, and the glide's factor per chunk.
    glide: f32,
    glide_keep: f32,
    fade: f32,
    fade_step: f32,
    lfos: [Lfo; 3],
    penv: Env,
    penv_shape: EnvShape,
    penv_scale: f32,
    parts: [Part; 2],
    /// Which partials the structure has, whether through the ring, and whether each is heard.
    ring: bool,
    on: [bool; 2],
    balance: [f32; 2],
    /// The last chunk's loudness.
    pub loudness: f32,
}

/// What a note gives a tone when it starts.
pub struct Start {
    pub note: Note,
    pub tone: usize,
    /// The key with the tone's shift and fine tune.
    pub key: f32,
    pub vel: f32,
    pub level: f32,
    /// Semitones the glide starts from, from the key; 0: none.
    pub glide: f32,
    pub glide_time: f32,
}

impl Voice {
    pub const FREE: Voice = Voice {
        state: State::Free,
        note: Note { id: -1, port: -1, channel: -1, key: -1 },
        tone: 0,
        held: false,
        sustained: false,
        level: 0.0,
        glide: 0.0,
        glide_keep: 0.0,
        fade: 0.0,
        fade_step: 0.0,
        lfos: [Lfo::new(1), Lfo::new(2), Lfo::new(3)],
        penv: Env::IDLE,
        penv_shape: EnvShape { start: 0.0, levels: [0.0; 4], end: 0.0, times: [0.0; 5] },
        penv_scale: 0.0,
        parts: [Part::IDLE; 2],
        ring: false,
        on: [false; 2],
        balance: [0.0; 2],
        loudness: 0.0,
    };

    pub fn start(&mut self, s: &Start, patch: &Patch, bank: &Bank, rate: f32) {
        let tone = |i| patch.tone(s.tone, i);
        let (pcm, ring) = structure(tone(t::STRUCTURE) as usize);
        let mute = tone(t::PARTIAL_MUTE) as usize;
        let balance = tone(t::PARTIAL_BALANCE);
        let (key, vel) = (s.key, s.vel);
        let penv_kf = time_keyfollow(tone(t::PENV_TIME_KEYFOLLOW), key);
        let ptime = |i| env_time(2.0 * tone(i)) * penv_kf;
        let semis = |i| tone(i) / 50.0 * 12.0;
        *self = Voice {
            state: State::Sounding,
            note: s.note,
            tone: s.tone,
            held: true,
            sustained: false,
            level: s.level,
            glide: s.glide,
            glide_keep: libm::expf(-(CHUNK as f32) / (s.glide_time.max(1.0e-4) * rate)),
            fade: 1.0,
            fade_step: 0.0,
            lfos: self.lfos,
            penv: Env::IDLE,
            penv_shape: EnvShape {
                start: semis(t::PENV_L0),
                levels: [semis(t::PENV_L1), semis(t::PENV_L2), semis(t::PENV_SUSTAIN), semis(t::PENV_SUSTAIN)],
                end: semis(t::PENV_END),
                times: [ptime(t::PENV_T1), ptime(t::PENV_T2), ptime(t::PENV_T3), 0.0, ptime(t::PENV_T4)],
            },
            // The P-ENV's velocity: 0 none, 2 the most.
            penv_scale: 1.0 - 0.5 * tone(t::PENV_VELOCITY) * (1.0 - vel),
            parts: [Part::IDLE; 2],
            ring,
            on: [mute & 1 != 0, mute & 2 != 0],
            balance: [((100.0 - balance) / 50.0).min(1.0), (balance / 50.0).min(1.0)],
            loudness: 0.0,
        };
        self.penv.start(&self.penv_shape, rate);
        for (k, lfo) in self.lfos.iter_mut().enumerate() {
            let sync = [t::LFO1_SYNC, t::LFO2_SYNC, t::LFO3_SYNC][k];
            // Only LFO1 has the key sync.
            if k == 0 && tone(sync) >= 2.0 {
                lfo.restart();
            }
        }
        for (k, is_pcm) in pcm.into_iter().enumerate() {
            let v = |i| patch.partial(s.tone, k, i);
            let kf_i = (v(p::KEYFOLLOW) as usize).min(16);
            let kf = KEYFOLLOW[kf_i];
            let stretch = if kf_i >= 15 { STRETCH[kf_i - 15] * (key - 60.0) * 0.01 } else { 0.0 };
            let pitch = 60.0 + (key - 60.0) * kf + stretch + (v(p::COARSE) - 36.0) + v(p::FINE) * 0.01 - 69.0;
            let tvf_kf = KEYFOLLOW[(v(p::TVF_KEYFOLLOW) as usize).min(14)];
            let tvf_bias = bias(v(p::TVF_BIAS_POINT), key) * v(p::TVF_BIAS_LEVEL) / 7.0 / CUTOFF_OCTAVE;
            let tvf_times = time_keyfollow(v(p::TVF_TIME_KEYFOLLOW), key);
            let tva_times = time_keyfollow(v(p::TVA_TIME_KEYFOLLOW), key);
            let level = |i| v(i) * 0.01;
            let tvf_shape = EnvShape {
                start: 0.0,
                levels: [level(p::TVF_L1), level(p::TVF_L2), level(p::TVF_L3), level(p::TVF_SUSTAIN)],
                end: v(p::TVF_END),
                times: [p::TVF_T1, p::TVF_T2, p::TVF_T3, p::TVF_T4, p::TVF_T5].map(|i| env_time(v(i)) * tvf_times),
            };
            let mut tva_shape = EnvShape {
                start: 0.0,
                levels: [level(p::TVA_L1), level(p::TVA_L2), level(p::TVA_L3), level(p::TVA_SUSTAIN)],
                end: v(p::TVA_END),
                times: [p::TVA_T1, p::TVA_T2, p::TVA_T3, p::TVA_T4, p::TVA_T5].map(|i| env_time(v(i)) * tva_times),
            };
            // Velocity follow: a harder key, a faster attack.
            tva_shape.times[0] *= libm::powf(2.0, -v(p::TVA_VELOCITY_FOLLOW) * 2.0 * (vel - 0.5));
            let range = v(p::TVA_VELOCITY) / 50.0;
            let by_vel = if range >= 0.0 { 1.0 - range * (1.0 - vel) } else { 1.0 + range * vel };
            let gain = (level(p::LEVEL) * level(p::LEVEL)) * by_vel.max(0.0) * db(v(p::TVA_BIAS_LEVEL) * bias(v(p::TVA_BIAS_POINT), key));
            let depth =
                v(p::TVF_DEPTH) * (1.0 - level(p::TVF_VELOCITY) * (1.0 - vel)) * libm::powf(2.0, -v(p::TVF_DEPTH_KEYFOLLOW) * 0.25 * (key - 60.0) / 12.0);
            let bend = match v(p::BENDER) as usize {
                0 => 0.0,
                1 => kf.max(0.0),
                _ => 1.0,
            };
            let pulse = v(p::PULSE_WIDTH) + v(p::PW_VELOCITY) / 7.0 * 60.0 * (vel - 0.5);
            let part = &mut self.parts[k];
            *part = Part {
                pcm: is_pcm,
                osc: Osc { phase: 0.0 },
                dc: DcBlock::default(),
                play: Play::IDLE,
                ladder: Ladder::default(),
                tvf: Env::IDLE,
                tvf_shape,
                tva: Env::IDLE,
                tva_shape,
                gain,
                amp: 0.0,
                cutoff: v(p::CUTOFF) + tvf_kf * (key - 60.0) / 12.0 / CUTOFF_OCTAVE + tvf_bias,
                depth,
                pitch,
                bend,
                started: pitch + 69.0 + s.glide,
                pulse,
            };
            if is_pcm {
                part.play.start(bank, (v(p::PCM_WAVE) as usize).saturating_sub(1), part.started, (vel * 127.0) as u8, rate);
            }
            part.tvf.start(&part.tvf_shape, rate);
            part.tva.start(&part.tva_shape, rate);
        }
    }

    /// The key went up (and no pedal holds it).
    pub fn release(&mut self, rate: f32) {
        self.held = false;
        self.sustained = false;
        self.penv.release(&self.penv_shape, rate);
        for part in &mut self.parts {
            part.tvf.release(&part.tvf_shape, rate);
            part.tva.release(&part.tva_shape, rate);
        }
    }

    /// Ends it in 3 ms.
    pub fn fade_out(&mut self, rate: f32) {
        if self.state == State::Sounding {
            self.state = State::Fading;
            self.fade_step = 1.0 / (0.003 * rate);
        }
    }

    pub fn released(&self) -> bool {
        !self.held && !self.sustained
    }

    /// Adds `out.len()` (at most [`CHUNK`]) samples into `out`; true when it is over.
    pub fn render(&mut self, out: &mut [f32], patch: &Patch, bank: &Bank, c: &Controls, rate: f32) -> bool {
        let n = out.len();
        if n == 0 {
            return false;
        }
        let seconds = n as f32 / rate;
        let tone = |i| patch.tone(self.tone, i);
        // The LFOs: the tone's, or this note's own for a key-synced LFO1.
        let mut lfos = c.lfos;
        if tone(t::LFO1_SYNC) >= 2.0 {
            lfos[0] = self.lfos[0].tick(lfo_wave(tone(t::LFO1_WAVE)), lfo_hz(tone(t::LFO1_RATE)), lfo_delay(tone(t::LFO1_DELAY)), seconds);
        }
        self.glide *= self.glide_keep;
        if libm::fabsf(self.glide) < 1.0e-3 {
            self.glide = 0.0;
        }
        let penv = self.penv.tick(&self.penv_shape, rate, n) * self.penv_scale;
        // Vibrato from LFO1: its own depth, the lever's and aftertouch's, up to a semitone each.
        let auto = tone(t::PITCH_LFO_DEPTH) * 0.01;
        let manual = (tone(t::PITCH_LEVER) * c.lever + tone(t::PITCH_AFTERTOUCH) * c.aftertouch) * 0.01;
        let mut bufs = [[0.0f32; CHUNK]; 2];
        let mut over = true;
        let mut tvf: [Option<(LadderCoefs, f32, f32)>; 2] = [None; 2];
        for (k, buf) in bufs.iter_mut().enumerate() {
            let part = &mut self.parts[k];
            let v = |i| patch.partial(self.tone, k, i);
            let vibrato = lfos[0]
                * match v(p::LFO_MODE) as usize {
                    0 => 0.0,
                    1 => auto + manual,
                    2 => -(auto + manual),
                    _ => manual,
                };
            let pe = match v(p::PENV_MODE) as usize {
                1 => penv,
                2 => -penv,
                _ => 0.0,
            };
            let semis = part.pitch + self.glide + pe + vibrato + c.bend * part.bend;
            let level = part.tva.tick(&part.tva_shape, rate, n);
            if !(part.tva.done() && part.tva_shape.end == 0.0) {
                over = false;
            }
            let (lfo, sign) = select(v(p::TVA_LFO));
            let trem = (1.0 + sign * lfos[lfo] * v(p::TVA_LFO_DEPTH) * 0.005 + c.aftertouch * v(p::TVA_AFTERTOUCH) / 14.0).max(0.0);
            let amp = level * part.gain * trem;
            let (from, step) = (part.amp, (amp - part.amp) / n as f32);
            part.amp = amp;
            if part.pcm {
                let ratio = exp2((semis + 69.0 - part.started) / 12.0);
                part.play.run(bank, ratio, &mut buf[..n], from, step);
            } else {
                let dt = 440.0 * exp2(semis / 12.0) / rate;
                let (lfo, sign) = select(v(p::PW_LFO));
                let pw_raw = part.pulse + sign * lfos[lfo] * v(p::PW_LFO_DEPTH) * 0.5 + c.aftertouch * v(p::PW_AFTERTOUCH) / 7.0 * 50.0;
                let pw = if pw_raw.is_finite() { pw_raw.clamp(0.0, 100.0) } else { 0.0 };
                let saw = v(p::WAVEFORM) >= 1.0;
                // Pulse width narrows the square from half the cycle and the sawtooth from the whole of it.
                let width = if saw { 1.0 - 0.0096 * pw } else { 0.5 - 0.0048 * pw };
                let env = part.tvf.tick(&part.tvf_shape, rate, n);
                let (lfo, sign) = select(v(p::TVF_LFO));
                let steps_raw =
                    part.cutoff + env * part.depth + sign * lfos[lfo] * v(p::TVF_LFO_DEPTH) * 0.2 + c.aftertouch * v(p::TVF_AFTERTOUCH) / 7.0 * 20.0;
                let steps = if steps_raw.is_finite() { steps_raw.clamp(0.0, 110.0) } else { 55.0 };
                let g = ladder_g(20.0 * exp2(steps * CUTOFF_OCTAVE), rate);
                let res = v(p::RESONANCE);
                let feedback = 3.9 * if res.is_finite() { res.clamp(0.0, 30.0) } else { 0.0 } / 30.0;
                // The feedback takes level away from the pass band; this gives some of it back.
                let makeup = 1.0 + 0.5 * feedback;
                part.osc.run(saw, dt, width, &mut buf[..n]);
                tvf[k] = Some((LadderCoefs::new(g, feedback), makeup * from, makeup * step));
            }
        }
        let pole = DcBlock::pole(rate);
        if let [Some(a), Some(b)] = tvf {
            let [pa, pb] = &mut self.parts;
            let [ba, bb] = &mut bufs;
            run_pair([&mut pa.dc, &mut pb.dc], [&mut pa.ladder, &mut pb.ladder], [&a.0, &b.0], pole, &mut ba[..n], &mut bb[..n]);
        } else {
            for (k, t) in tvf.iter().enumerate() {
                let (Some((coefs, _, _)), part) = (t, &mut self.parts[k]) else { continue };
                for x in &mut bufs[k][..n] {
                    *x = part.ladder.run(part.dc.run(*x, pole), coefs);
                }
            }
        }
        for (k, t) in tvf.iter().enumerate() {
            let Some((_, from, step)) = *t else { continue };
            // Out of the filters' loop, where it holds no sample back, so the compiler makes it a vector loop.
            for (i, x) in bufs[k][..n].iter_mut().enumerate() {
                *x *= from + step * i as f32;
            }
            self.parts[k].dc.flush();
            self.parts[k].ladder.flush();
        }
        let [a, b] = &bufs;
        let (g1, g2) = (if self.on[0] { self.balance[0] } else { 0.0 }, if self.on[1] { self.balance[1] } else { 0.0 });
        // The ring's factor of 2 and the chase's level, once for the chunk.
        let (g1, g2) = (g1 * self.level, g2 * self.level * if self.ring { 2.0 } else { 1.0 });
        let fading = self.state == State::Fading;
        let mut loud = 0.0f32;
        for (i, out) in out.iter_mut().enumerate() {
            let second = if self.ring { a[i] * b[i] } else { b[i] };
            let mut y = g1 * a[i] + g2 * second;
            if fading {
                y *= self.fade;
                self.fade = (self.fade - self.fade_step).max(0.0);
            }
            loud = loud.max(libm::fabsf(y));
            *out += y;
        }
        self.loudness = loud;
        over || (self.state == State::Fading && self.fade <= 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_structure_names_its_partials() {
        let names = crate::params::STRUCTURES;
        for (i, name) in names.iter().enumerate() {
            let (pcm, ring) = structure(i);
            let kinds: [&str; 2] = pcm.map(|x| if x { "P" } else { "S" });
            assert!(name.contains(&*alloc::format!("{}+{}", kinds[0], kinds[1])), "{name}");
            assert_eq!(name.contains("Ring"), ring, "{name}");
        }
        assert_eq!(crate::params::TONE[t::STRUCTURE].labels.len(), 7);
        assert_eq!(crate::params::PARTIAL.len(), 54);
    }
}
