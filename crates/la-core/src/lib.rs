// SPDX-License-Identifier: AGPL-3.0-or-later
//! Oscairn LA's engine: Linear Arithmetic synthesis in the D-50's plan. A patch has an Upper and a Lower tone, played
//! whole, dual or split; a tone has two partials, each a synth partial (WG, TVF, TVA) or a PCM partial (a wave
//! straight to its TVA), joined by one of seven structures, four of them through a ring modulator. Each tone has its
//! EQ and chorus, the patch its reverb and chase.
//!
//! `no_std`. Only [`Engine::new`] and the bank's loading allocate; nothing that plays allocates, locks or waits, and
//! no denormal number is kept.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

mod dsp;
mod labels;
pub mod params;
pub mod pcm;
pub mod syx;
mod voice;

use alloc::boxed::Box;
use dsp::{Biquad, Chorus, ChorusSettings, DcBlock, Digital, Lfo, Reverb, ReverbSettings};
use params::{g, t};
pub use params::{Patch, Section, Spec};
pub use pcm::{Bank, Region, Wave};
use voice::{lfo_delay, lfo_hz, lfo_wave, Controls, Start, State, Voice};

/// The most tones that sound at once (a dual note uses two).
pub const MAX_POLYPHONY: usize = 32;
/// Room for those, and for the ones they replace to fade.
const VOICES: usize = MAX_POLYPHONY + 16;
/// The engine works in runs of at most this many frames: the rate of its envelopes and LFOs.
pub(crate) const CHUNK: usize = 16;
/// Room for the keys held: every key of a channel.
const KEYS: usize = 128;
/// Chase soundings waiting for their time.
const CHASES: usize = 32;

/// A note's address, as the host gave it. -1 in any field is "any" where a note is looked up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub id: i32,
    pub port: i16,
    pub channel: i16,
    pub key: i16,
}

impl Note {
    fn matches(&self, other: &Note) -> bool {
        let same = |a: i32, b: i32| a == -1 || b == -1 || a == b;
        let short = |a: i16, b: i16| same(a.into(), b.into());
        same(self.id, other.id) && short(self.port, other.port) && short(self.channel, other.channel) && short(self.key, other.key)
    }
}

/// A chase sounding to come.
#[derive(Clone, Copy)]
struct Chase {
    note: Note,
    /// Samples left until it sounds.
    wait: f32,
    /// How many soundings came before it, the first being 1.
    count: u32,
    key: i16,
    vel: f32,
}

pub struct Engine {
    rate: f32,
    patch: Patch,
    built_in: Box<Bank>,
    installed: Option<Box<Bank>>,
    /// A bank waiting for the PCM partials sounding to fade before it comes in.
    next: Option<Option<Box<Bank>>>,
    /// The bank it replaced, for another thread to free.
    old: Option<Box<Bank>>,
    voices: [Voice; VOICES],
    chases: [Option<Chase>; CHASES],
    /// Notes whose pending chases were cancelled by `set_bank`, reported on the next `render`.
    ended_chases: [Option<Note>; CHASES],
    lfos: [[Lfo; 3]; 2],
    /// The notes whose keys are held, sounding or not, for the LFOs' "On" sync: they start again at a note when none is.
    keys_down: [Option<Note>; KEYS],
    /// The last key each tone played, for portamento.
    last_key: [Option<f32>; 2],
    bend: f32,
    lever: f32,
    aftertouch: f32,
    pedal: bool,
    voice_limit: usize,
    eq: [[Biquad; 2]; 2],
    chorus: [Chorus; 2],
    /// Before the reverb: the ring modulator and the PCM waves can carry an offset too.
    dc: [DcBlock; 2],
    reverb: Reverb,
    digital: Digital,
    /// The output gain, followed per chunk so a change does not click.
    gain: f32,
    /// Frames since the output was last above -100 dB: the effects' tails have rung out after a tenth of a second.
    silent: u32,
}

/// The chorus types' centre delay and swing (ms), feedback and tremolo depth.
const CHORUS: [(f32, f32, f32, f32); 8] = [
    (7.0, 2.5, 0.0, 0.0),
    (14.0, 4.0, 0.0, 0.0),
    (1.5, 1.2, 0.5, 0.0),
    (3.0, 2.5, -0.6, 0.0),
    (9.0, 3.0, 0.6, 0.0),
    (0.0, 0.0, 0.0, 1.0),
    (8.0, 2.5, 0.0, 0.6),
    (11.0, 0.6, 0.0, 0.0),
];

/// The reverb types: size, decay (s), damping and predelay (ms); a negative size is an echo of the two delays (ms)
/// and the feedback in the place of decay.
const REVERBS: [(f32, f32, f32, f32); 16] = [
    (0.7, 1.6, 0.3, 10.0),
    (0.85, 2.2, 0.35, 15.0),
    (1.0, 3.2, 0.4, 25.0),
    (1.1, 4.5, 0.25, 30.0),
    (0.3, 0.5, 0.2, 0.0),
    (0.4, 0.9, 0.05, 2.0),
    (0.45, 0.8, 0.4, 3.0),
    (0.55, 1.1, 0.4, 5.0),
    (0.6, 1.3, 0.45, 8.0),
    (0.7, 1.6, 0.5, 10.0),
    (0.8, 2.0, 0.5, 12.0),
    (-1.0, 0.3, 102.0, 102.0),
    (-1.0, 0.45, 180.0, 180.0),
    (-1.0, 0.45, 224.0, 224.0),
    (-1.0, 0.45, 148.0, 296.0),
    (1.0, 0.35, 0.3, 0.0),
];

/// Clamps `v` into `[lo, hi]`, returning `fallback` when `v` is NaN or infinite.
#[inline]
fn finite_clamp(v: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        fallback
    }
}

/// Clamps a sample rate into the valid operating range, falling back to 48 kHz for non-finite or non-positive values.
fn safe_rate(rate: f32) -> f32 {
    if rate.is_finite() && rate > 0.0 {
        rate.clamp(8_000.0, 384_000.0)
    } else {
        48_000.0
    }
}

impl Engine {
    /// The most notes that can end in one run.
    pub const VOICES: usize = VOICES;

    pub fn new(rate: f32) -> Engine {
        let rate = safe_rate(rate);
        Engine {
            rate,
            patch: Patch::default(),
            built_in: Box::new(Bank::built_in()),
            installed: None,
            next: None,
            old: None,
            voices: [Voice::FREE; VOICES],
            chases: [None; CHASES],
            ended_chases: [None; CHASES],
            lfos: [[Lfo::new(11), Lfo::new(12), Lfo::new(13)], [Lfo::new(21), Lfo::new(22), Lfo::new(23)]],
            keys_down: [None; KEYS],
            last_key: [None; 2],
            bend: 0.0,
            lever: 0.0,
            aftertouch: 0.0,
            pedal: false,
            voice_limit: 0,
            eq: [[Biquad::default(); 2]; 2],
            chorus: [Chorus::new(rate), Chorus::new(rate)],
            dc: [DcBlock::default(); 2],
            reverb: Reverb::new(rate),
            digital: Digital::default(),
            gain: 0.0,
            silent: u32::MAX,
        }
    }

    /// The bytes an engine's delay lines take at `rate`, beside the engine's own size.
    pub fn delay_bytes(rate: f32) -> u64 {
        let rate = safe_rate(rate);
        let samples = 2 * Chorus::samples(rate) + Reverb::samples(rate);
        samples as u64 * size_of::<f32>() as u64
    }

    /// Ends every note at once and clears the effects. The patch and the bank stay.
    pub fn reset(&mut self) {
        self.voices = [Voice::FREE; VOICES];
        self.chases = [None; CHASES];
        self.ended_chases = [None; CHASES];
        self.keys_down = [None; KEYS];
        self.last_key = [None; 2];
        (self.bend, self.lever, self.aftertouch, self.pedal) = (0.0, 0.0, 0.0, false);
        self.eq = [[Biquad::default(); 2]; 2];
        self.chorus.iter_mut().for_each(Chorus::clear);
        self.dc = [DcBlock::default(); 2];
        self.reverb.clear();
        self.digital = Digital::default();
        self.silent = u32::MAX;
    }

    /// The patch: notes sounding take its changes at once, but what a note sets when it starts (its envelopes'
    /// shapes, its key's scaling, the structure) from the next note.
    pub fn set(&mut self, patch: &Patch) {
        self.patch = *patch;
    }

    pub fn patch(&self) -> &Patch {
        &self.patch
    }

    /// Installs a PCM bank, None the built-in. PCM partials sounding fade first; the bank replaced comes back through
    /// [`Engine::retired`] to be freed off the audio thread.
    pub fn set_bank(&mut self, bank: Option<Box<Bank>>) {
        let rate = self.rate;
        let mut playing = false;
        for v in self.voices.iter_mut().filter(|v| v.state != State::Free) {
            v.fade_out(rate);
            playing = true;
        }
        if playing {
            for c in &mut self.chases {
                if let Some(ch) = c.take() {
                    if let Some(slot) = self.ended_chases.iter_mut().find(|s| s.is_none()) {
                        *slot = Some(ch.note);
                    }
                }
            }
            self.next = Some(bank);
        } else {
            self.old = core::mem::replace(&mut self.installed, bank);
        }
    }

    /// True while a bank waits for the notes sounding to fade or its retired bank has not been collected yet.
    pub fn is_changing(&self) -> bool {
        self.next.is_some() || self.old.is_some()
    }

    /// A replaced bank the audio thread no longer uses, for the main thread to drop.
    pub fn retired(&mut self) -> Option<Box<Bank>> {
        self.old.take()
    }

    fn key_mode(&self) -> usize {
        self.patch.patch(g::KEY_MODE) as usize
    }

    /// The tones a key plays, and whether each is solo.
    fn tones(&self, key: i16) -> ([Option<bool>; 2], bool) {
        let split = 36 + finite_clamp(self.patch.patch(g::SPLIT_POINT), 0.0, 60.0, 24.0) as i16;
        let upper = key >= split;
        let (u, l) = match self.key_mode() {
            0 => (Some(false), None),
            1 => (Some(false), Some(false)),
            2 | 3 => (upper.then_some(false), (!upper).then_some(false)),
            4 => (Some(true), None),
            5 => (Some(true), Some(true)),
            6 => (upper.then_some(true), (!upper).then_some(false)),
            _ => (upper.then_some(false), (!upper).then_some(true)),
        };
        ([u, l], matches!(self.key_mode(), 1 | 5))
    }

    /// `ended` is given each note that is over: here those replaced.
    pub fn note_on(&mut self, note: Note, velocity: f32, mut ended: impl FnMut(Note)) {
        let key = note.key.clamp(0, 127);
        let vel = finite_clamp(velocity, 0.0, 1.0, 0.0);
        if self.keys_down.iter().all(Option::is_none) {
            // An LFO synced "On" starts again at the first key down.
            for (tone, lfos) in self.lfos.iter_mut().enumerate() {
                for (k, lfo) in lfos.iter_mut().enumerate() {
                    if self.patch.tone(tone, [t::LFO1_SYNC, t::LFO2_SYNC, t::LFO3_SYNC][k]) >= 1.0 {
                        lfo.restart();
                    }
                }
            }
        }
        if let Some(slot) = self.keys_down.iter_mut().find(|k| k.is_none()) {
            *slot = Some(note);
        }
        let (tones, dual) = self.tones(key);
        let chase = dual && self.patch.patch(g::CHASE) >= 1.0;
        for (tone, solo) in tones.into_iter().enumerate() {
            let Some(solo) = solo else { continue };
            if chase && tone == params::LOWER {
                self.queue(Chase { note, wait: self.chase_wait(), count: 1, key, vel });
                continue;
            }
            if solo {
                for v in self.voices.iter_mut().filter(|v| v.state == State::Sounding && v.tone == tone) {
                    v.fade_out(self.rate);
                }
            }
            self.sound(note, tone, key, vel, 1.0, &mut ended);
        }
    }

    fn chase_wait(&self) -> f32 {
        (0.01 + 0.01 * self.patch.patch(g::CHASE_TIME)) * self.rate
    }

    fn queue(&mut self, chase: Chase) {
        if let Some(slot) = self.chases.iter_mut().find(|c| c.is_none()) {
            *slot = Some(chase);
        }
    }

    /// Starts a tone of a note.
    fn sound(&mut self, note: Note, tone: usize, key: i16, vel: f32, level: f32, ended: &mut impl FnMut(Note)) {
        let shift = [g::UPPER_KEY_SHIFT, g::LOWER_KEY_SHIFT][tone];
        let fine = [g::UPPER_FINE_TUNE, g::LOWER_FINE_TUNE][tone];
        let played = f32::from(key) + self.patch.patch(shift) + self.patch.patch(fine) * 0.01;
        let mode = self.patch.patch(g::PORTAMENTO_MODE) as usize;
        let glides = self.patch.patch(g::PORTAMENTO) >= 1.0 && (mode == 2 || mode == tone);
        let glide = match (glides, self.last_key[tone]) {
            (true, Some(last)) => last - played,
            _ => 0.0,
        };
        self.last_key[tone] = Some(played);
        self.limit(self.polyphony() - 1);
        let i = self.voices.iter().position(|v| v.state == State::Free).or_else(|| self.quietest(|v| v.state == State::Fading));
        let Some(i) = i else { return };
        if self.voices[i].state != State::Free {
            let old = self.voices[i].note;
            self.voices[i].state = State::Free;
            self.report(old, ended);
        }
        let start = Start { note, tone, key: played, vel, level, glide, glide_time: 0.002 * libm::powf(10.0, self.patch.patch(g::PORTAMENTO_TIME) * 0.03) };
        let bank = self.installed.as_deref().unwrap_or(&self.built_in);
        self.voices[i].start(&start, &self.patch, bank, self.rate);
    }

    /// Tells `ended` the note is over if no voice or chase is left for it.
    fn report(&self, note: Note, ended: &mut impl FnMut(Note)) {
        let left = self.voices.iter().any(|v| v.state != State::Free && v.note == note) || self.chases.iter().flatten().any(|c| c.note == note);
        if !left {
            ended(note);
        }
    }

    fn polyphony(&self) -> usize {
        let p = self.patch.patch(g::POLYPHONY) as usize;
        let cap = if self.voice_limit == 0 { MAX_POLYPHONY } else { self.voice_limit.min(MAX_POLYPHONY) };
        p.min(cap).clamp(1, MAX_POLYPHONY)
    }

    /// Sets a host's voice budget (0: none beyond the Polyphony), fading what is over it.
    pub fn set_voice_limit(&mut self, limit: usize) {
        self.voice_limit = limit;
        self.limit(self.polyphony());
    }

    /// Fades tones until at most `keep` sound: released ones first, the quietest first.
    fn limit(&mut self, keep: usize) {
        for _ in keep..self.voices.iter().filter(|v| v.state == State::Sounding).count() {
            let next = self.quietest(|v| v.state == State::Sounding && v.released()).or_else(|| self.quietest(|v| v.state == State::Sounding));
            if let Some(i) = next {
                self.voices[i].fade_out(self.rate);
            }
        }
    }

    fn quietest(&self, of: impl Fn(&Voice) -> bool) -> Option<usize> {
        self.voices.iter().enumerate().filter(|(_, v)| of(v)).min_by(|(_, a), (_, b)| a.loudness.total_cmp(&b.loudness)).map(|(i, _)| i)
    }

    /// Whether the pedal holds a tone, by the Hold Mode.
    fn holds(&self, tone: usize) -> bool {
        let mode = self.patch.patch(g::HOLD_MODE) as usize;
        self.pedal && (mode == 2 || mode == tone)
    }

    /// Forgets the held keys `note` names, whether or not a voice still plays them (solo and a full polyphony fade them).
    fn key_up(&mut self, note: &Note) {
        for k in &mut self.keys_down {
            if k.is_some_and(|k| k.matches(note)) {
                *k = None;
            }
        }
    }

    pub fn note_off(&mut self, note: Note, mut ended: impl FnMut(Note)) {
        let rate = self.rate;
        self.key_up(&note);
        for i in 0..VOICES {
            let v = &self.voices[i];
            if v.state == State::Sounding && v.held && v.note.matches(&note) {
                if self.holds(v.tone) {
                    let v = &mut self.voices[i];
                    v.held = false;
                    v.sustained = true;
                } else {
                    self.voices[i].release(rate);
                }
            }
        }
        // A chase sounds no more once its key is up.
        for i in 0..CHASES {
            if let Some(ch) = self.chases[i] {
                if ch.note.matches(&note) && ch.count > 1 {
                    self.chases[i] = None;
                    self.report(ch.note, &mut ended);
                }
            }
        }
    }

    /// Ends a note in a few milliseconds.
    pub fn choke(&mut self, note: Note, mut ended: impl FnMut(Note)) {
        self.key_up(&note);
        for v in self.voices.iter_mut().filter(|v| v.note.matches(&note)) {
            v.fade_out(self.rate);
        }
        for i in 0..CHASES {
            if let Some(ch) = self.chases[i] {
                if ch.note.matches(&note) {
                    self.chases[i] = None;
                    self.report(ch.note, &mut ended);
                }
            }
        }
    }

    /// The hold pedal (CC 64).
    pub fn pedal(&mut self, down: bool) {
        self.pedal = down;
        if !down {
            let rate = self.rate;
            for v in self.voices.iter_mut().filter(|v| v.state == State::Sounding && v.sustained) {
                v.release(rate);
            }
        }
    }

    /// The bender, -1 to 1.
    pub fn pitch_bend(&mut self, bend: f32) {
        self.bend = finite_clamp(bend, -1.0, 1.0, 0.0);
    }

    /// The modulation lever (CC 1), 0 to 1.
    pub fn lever(&mut self, value: f32) {
        self.lever = finite_clamp(value, 0.0, 1.0, 0.0);
    }

    /// Channel aftertouch, 0 to 1.
    pub fn aftertouch(&mut self, value: f32) {
        self.aftertouch = finite_clamp(value, 0.0, 1.0, 0.0);
    }

    /// Every voice sounding (fading included): its note and loudness.
    pub fn active_notes(&self) -> impl Iterator<Item = (Note, f32)> + '_ {
        self.voices.iter().filter(|v| v.state != State::Free).map(|v| (v.note, v.loudness))
    }

    /// The voices in use, those fading included.
    pub fn sounding(&self) -> usize {
        self.voices.iter().filter(|v| v.state != State::Free).count()
    }

    /// Nothing sounds, nothing is waiting to, and the effects' tails have rung out.
    pub fn quiet(&self) -> bool {
        self.sounding() == 0 && self.chases.iter().all(Option::is_none) && self.silent as f32 > 0.1 * self.rate
    }

    fn chorus_settings(&self, tone: usize) -> (ChorusSettings, f32) {
        let v = |i| self.patch.tone(tone, i);
        let (delay, swing, feedback, tremolo) = CHORUS[(v(t::CHORUS_TYPE) as usize).min(7)];
        let depth = v(t::CHORUS_DEPTH) * 0.01;
        let s = ChorusSettings {
            delay_ms: delay.max(swing * depth + 0.1),
            depth_ms: swing * depth,
            hz: 0.05 * libm::powf(2.0, v(t::CHORUS_RATE) * 0.076),
            feedback,
            balance: if delay == 0.0 { 0.0 } else { v(t::CHORUS_BALANCE) * 0.01 },
        };
        (s, tremolo * depth * v(t::CHORUS_BALANCE) * 0.01)
    }

    fn reverb_settings(&self) -> (ReverbSettings, Option<(f32, f32, f32)>) {
        let (size, decay, damp, pre) = REVERBS[self.patch.patch(g::REVERB_TYPE) as usize % 16];
        let balance = self.patch.patch(g::REVERB_BALANCE) * 0.01;
        if size < 0.0 {
            return (ReverbSettings { size: 0.5, decay: 0.1, damp: 0.0, pre_ms: 0.0, balance }, Some((damp, pre, decay)));
        }
        (ReverbSettings { size, decay, damp, pre_ms: pre, balance }, None)
    }

    /// Renders into both sides, replacing what they hold. `ended` is given each note that is over.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32], mut ended: impl FnMut(Note)) {
        for i in 0..CHASES {
            if let Some(note) = self.ended_chases[i].take() {
                self.report(note, &mut ended);
            }
        }
        let rate = self.rate;
        self.limit(self.polyphony());
        // A voice's two partials can each reach full scale: 12 dB of room keeps a chord of eight below it.
        let vol = finite_clamp(self.patch.patch(g::TOTAL_VOLUME), 0.0, 100.0, 80.0);
        let lvl = finite_clamp(self.patch.patch(g::LEVEL), -48.0, 12.0, 0.0);
        let gain = 0.25 * libm::powf(vol * 0.01, 2.0) * libm::powf(10.0, lvl / 20.0);
        let balance = finite_clamp(self.patch.patch(g::TONE_BALANCE), 0.0, 100.0, 50.0);
        let tone_gain = [((100.0 - balance) / 50.0).min(1.0), (balance / 50.0).min(1.0)];
        let (reverb, echo) = self.reverb_settings();
        self.reverb.set_size(reverb.size, reverb.decay, rate);
        let digital = self.patch.patch(g::DIGITAL) >= 1.0;
        let digital_coef = Digital::coef(rate);
        let pole = DcBlock::pole(rate);
        let chorus = [self.chorus_settings(0), self.chorus_settings(1)];
        for tone in 0..2 {
            let v = |i| self.patch.tone(tone, i);
            let low = Biquad::low_shelf(params::LOW_EQ_HZ[(v(t::LOW_FREQ) as usize).min(15)], v(t::LOW_GAIN), rate);
            let high = Biquad::peak(
                params::HIGH_EQ_HZ[(v(t::HIGH_FREQ) as usize).min(21)],
                params::HIGH_Q_VALUES[(v(t::HIGH_Q) as usize).min(8)],
                v(t::HIGH_GAIN),
                rate,
            );
            self.eq[tone][0].retune(low);
            self.eq[tone][1].retune(high);
        }
        let frames = left.len().min(right.len());
        for (left, right) in left[..frames].chunks_mut(CHUNK).zip(right[..frames].chunks_mut(CHUNK)) {
            let n = left.len();
            self.chase(n as f32, &mut ended);
            let seconds = n as f32 / rate;
            let mut controls = [Controls::default(); 2];
            for (tone, c) in controls.iter_mut().enumerate() {
                let v = |i| self.patch.tone(tone, i);
                for (k, lfo) in self.lfos[tone].iter_mut().enumerate() {
                    let [wave, hz, delay] =
                        [[t::LFO1_WAVE, t::LFO1_RATE, t::LFO1_DELAY], [t::LFO2_WAVE, t::LFO2_RATE, t::LFO2_DELAY], [t::LFO3_WAVE, t::LFO3_RATE, t::LFO3_DELAY]]
                            [k];
                    c.lfos[k] = lfo.tick(lfo_wave(v(wave)), lfo_hz(v(hz)), lfo_delay(v(delay)), seconds);
                }
                c.bend = self.bend * self.patch.patch(g::BENDER_RANGE) + self.aftertouch * self.patch.patch(g::AFTERTOUCH_BEND);
                c.lever = self.lever;
                c.aftertouch = self.aftertouch;
            }
            let mut bus = [[0.0f32; CHUNK]; 2];
            let bank = self.installed.as_deref().unwrap_or(&self.built_in);
            for i in 0..VOICES {
                let v = &mut self.voices[i];
                if v.state == State::Free {
                    continue;
                }
                let tone = v.tone;
                if v.render(&mut bus[tone][..n], &self.patch, bank, &controls[tone], rate) {
                    v.state = State::Free;
                    let note = v.note;
                    self.report(note, &mut ended);
                }
            }
            if self.next.is_some() && self.sounding() == 0 {
                if let Some(next) = self.next.take() {
                    self.old = core::mem::replace(&mut self.installed, next);
                }
            }
            let to = gain;
            let from = self.gain;
            self.gain = if libm::fabsf(to - from) < 1.0e-6 { to } else { from + (to - from) * (n as f32 / (0.01 * rate)).min(1.0) };
            for (chorus, (s, _)) in self.chorus.iter_mut().zip(&chorus) {
                chorus.start(s, rate);
            }
            for i in 0..n {
                let (mut l, mut r) = (0.0, 0.0);
                for tone in 0..2 {
                    let low = self.eq[tone][0].run(bus[tone][i]);
                    let x = self.eq[tone][1].run(low);
                    let (s, trem) = &chorus[tone];
                    let lfo = self.chorus[tone].lfo(s, rate);
                    let (a, b) = self.chorus[tone].run(x, s, lfo, rate);
                    // A tremolo: the sides in opposite phase, at the chorus's rate.
                    let phase = lfo.0;
                    let (ta, tb) = (1.0 - trem * 0.5 * (1.0 + phase), 1.0 - trem * 0.5 * (1.0 - phase));
                    l += a * ta * tone_gain[tone];
                    r += b * tb * tone_gain[tone];
                }
                (l, r) = (self.dc[0].run(l, pole), self.dc[1].run(r, pole));
                let (mut l2, mut r2) = match echo {
                    Some((left_ms, right_ms, feedback)) => self.reverb.echo(l, r, left_ms, right_ms, feedback, reverb.balance, rate),
                    None => self.reverb.run(l, r, &reverb, rate),
                };
                if digital {
                    (l2, r2) = self.digital.run(l2, r2, digital_coef, rate);
                }
                let out_l = l2 * self.gain;
                let out_r = r2 * self.gain;
                l = if out_l.is_finite() { out_l } else { 0.0 };
                r = if out_r.is_finite() { out_r } else { 0.0 };
                left[i] = l;
                right[i] = r;
                self.silent = if l.abs().max(r.abs()) > 1.0e-5 { 0 } else { self.silent.saturating_add(1) };
            }
            self.dc.iter_mut().for_each(DcBlock::flush);
        }
    }

    /// Counts down the chases by `frames`, sounding those whose time has come and queueing the next of each.
    fn chase(&mut self, frames: f32, ended: &mut impl FnMut(Note)) {
        let level = self.patch.patch(g::CHASE_LEVEL) * 0.01;
        let mode = self.patch.patch(g::CHASE_MODE) as usize;
        let wait = self.chase_wait();
        for i in 0..CHASES {
            let Some(mut c) = self.chases[i] else { continue };
            c.wait -= frames;
            if c.wait > 0.0 {
                self.chases[i] = Some(c);
                continue;
            }
            self.chases[i] = None;
            // U-L sounds the Lower once; U-L-L the Lower again and again; U-L-U Lower and Upper by turns.
            let tone = if mode == 2 && c.count % 2 == 0 { params::UPPER } else { params::LOWER };
            let gain = libm::powf(level, (c.count - 1) as f32);
            self.sound(c.note, tone, c.key, c.vel, gain, ended);
            let next = gain * level;
            if mode > 0 && next > 0.01 && c.count < 16 {
                self.chases[i] = Some(Chase { wait: wait + c.wait, count: c.count + 1, ..c });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(e: &mut Engine, frames: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
        for (l, r) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            e.render(l, r, |_| {});
        }
        (l, r)
    }

    fn note(key: i16) -> Note {
        Note { id: key.into(), port: 0, channel: 0, key }
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn every_structure_sounds_and_ends_after_its_release() {
        for s in 0..7 {
            let mut e = Engine::new(48_000.0);
            let mut p = Patch::default();
            p.values[Section::Tone(0).start() + t::STRUCTURE] = s as f32;
            e.set(&p);
            e.note_on(note(60), 0.8, |_| {});
            let (l, _) = play(&mut e, 24_000);
            assert!(rms(&l[..9600]) > 0.0025 && l.iter().all(|x| x.is_finite() && x.abs() < 4.0), "structure {} sounds", s + 1);
            e.note_off(note(60), |_| {});
            let mut ends = 0;
            for _ in 0..200 {
                let (mut l, mut r) = ([0.0; 960], [0.0; 960]);
                e.render(&mut l, &mut r, |_| ends += 1);
            }
            assert_eq!((ends, e.sounding()), (1, 0), "structure {} ends once", s + 1);
        }
    }

    #[test]
    fn a_dual_note_ends_once_and_a_split_plays_one_tone_each_side() {
        let mut e = Engine::new(48_000.0);
        let mut p = Patch::default();
        p.values[g::KEY_MODE] = 1.0;
        e.set(&p);
        e.note_on(note(60), 0.8, |_| {});
        assert_eq!(e.sounding(), 2);
        e.note_off(note(60), |_| {});
        let mut ends = 0;
        for _ in 0..200 {
            let (mut l, mut r) = ([0.0; 960], [0.0; 960]);
            e.render(&mut l, &mut r, |_| ends += 1);
        }
        assert_eq!(ends, 1);
        p.values[g::KEY_MODE] = 2.0;
        e.set(&p);
        e.note_on(note(40), 0.8, |_| {});
        e.note_on(note(80), 0.8, |_| {});
        let tones: Vec<usize> = e.voices.iter().filter(|v| v.state != State::Free).map(|v| v.tone).collect();
        assert_eq!(tones, [params::LOWER, params::UPPER]);
    }

    #[test]
    fn the_ring_modulator_changes_the_sound() {
        let sound = |s: f32| {
            let mut e = Engine::new(48_000.0);
            let mut p = Patch::default();
            p.values[Section::Tone(0).start() + t::STRUCTURE] = s;
            p.values[Section::Partial(0, 1).start() + params::p::COARSE] = 43.0;
            e.set(&p);
            e.note_on(note(60), 0.8, |_| {});
            play(&mut e, 9600).0
        };
        assert_ne!(sound(0.0), sound(1.0));
    }

    #[test]
    fn an_lfo_synced_on_starts_again_once_every_key_is_up() {
        let phase = |e: &Engine| e.lfos[params::UPPER][0].phase;
        // Whole and solo; the solo's first key fades while it is held. Then a polyphony of one, and a choked note.
        for (mode, polyphony, choke) in [(0.0, 32.0, false), (4.0, 32.0, false), (0.0, 1.0, false), (4.0, 32.0, true)] {
            let mut e = Engine::new(48_000.0);
            let mut p = Patch::default();
            p.values[g::KEY_MODE] = mode;
            p.values[g::POLYPHONY] = polyphony;
            p.values[Section::Tone(params::UPPER).start() + t::LFO1_SYNC] = 1.0;
            e.set(&p);
            e.note_on(note(60), 0.8, |_| {});
            play(&mut e, 4800);
            let running = phase(&e);
            assert!(running > 0.0);
            e.note_on(note(64), 0.8, |_| {});
            assert_eq!(phase(&e), running, "mode {mode}: a second key leaves it running");
            play(&mut e, 4800);
            if choke {
                e.choke(note(60), |_| {});
            } else {
                e.note_off(note(60), |_| {});
            }
            let running = phase(&e);
            e.note_on(note(67), 0.8, |_| {});
            assert_eq!(phase(&e), running, "mode {mode}: one key is still down");
            e.note_off(note(64), |_| {});
            e.note_off(note(67), |_| {});
            e.note_on(note(60), 0.8, |_| {});
            assert_eq!(phase(&e), 0.0, "mode {mode}, polyphony {polyphony}: it starts again");
        }
    }

    #[test]
    fn delay_bytes_is_what_the_delay_lines_take() {
        for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            let e = Engine::new(rate);
            let r = &e.reverb;
            let lines = e.chorus.iter().map(|c| &c.line).chain(r.combs.iter().flatten()).chain(r.passes.iter().flatten()).chain([&r.pre]).chain(&r.echo);
            assert_eq!(Engine::delay_bytes(rate), lines.map(|l| 4 * l.len() as u64).sum::<u64>(), "{rate} Hz");
        }
    }

    #[test]
    fn chase_sounds_the_lower_tone_later() {
        let mut e = Engine::new(48_000.0);
        let mut p = Patch::default();
        p.values[g::KEY_MODE] = 1.0;
        p.values[g::CHASE] = 1.0;
        p.values[g::CHASE_MODE] = 1.0;
        e.set(&p);
        e.note_on(note(60), 0.8, |_| {});
        assert_eq!(e.sounding(), 1);
        play(&mut e, 48_000);
        assert!(e.sounding() >= 3, "{}", e.sounding());
    }

    #[test]
    fn a_changed_bank_waits_for_the_notes_to_fade() {
        let mut e = Engine::new(48_000.0);
        e.note_on(note(60), 0.8, |_| {});
        play(&mut e, 512);
        e.set_bank(Some(Box::new(Bank::built_in())));
        assert!(e.is_changing());
        play(&mut e, 4800);
        assert!(!e.is_changing() && e.retired().is_none() && e.installed.is_some());
        e.set_bank(None);
        assert!(e.retired().is_some());
    }

    /// A patch of two narrowed squares, one swept by an LFO, through the large hall at full wet: the output is
    /// centred, where the combs used to gain the squares' offset several times.
    fn pwm_squares_through_the_reverb() -> Patch {
        let mut p = Patch::default();
        for k in 0..2 {
            let at = Section::Partial(0, k).start();
            p.values[at + params::p::WAVEFORM] = 0.0;
            p.values[at + params::p::PULSE_WIDTH] = 80.0;
        }
        p.values[Section::Partial(0, 1).start() + params::p::PW_LFO_DEPTH] = 100.0;
        p.values[Section::Patch.start() + g::REVERB_TYPE] = 2.0;
        p.values[Section::Patch.start() + g::REVERB_BALANCE] = 100.0;
        p
    }

    #[test]
    fn a_narrowed_square_through_the_reverb_has_no_offset() {
        let mut e = Engine::new(48_000.0);
        e.set(&pwm_squares_through_the_reverb());
        e.note_on(note(48), 0.8, |_| {});
        let (l, r) = play(&mut e, 4 * 48_000);
        for side in [&l, &r] {
            let tail = &side[48_000..];
            let mean = tail.iter().sum::<f32>() / tail.len() as f32;
            assert!(rms(tail) > 0.01, "it sounds");
            assert!(mean.abs() < 0.002, "offset {mean} of rms {}", rms(tail));
        }
    }

    #[test]
    fn out_of_range_keyfollow_and_mismatched_buffers_never_panic() {
        let mut e = Engine::new(48_000.0);
        let mut p = Patch::default();
        p.values[Section::Partial(0, 0).start() + params::p::KEYFOLLOW] = 99.0;
        p.values[Section::Partial(0, 1).start() + params::p::KEYFOLLOW] = f32::INFINITY;
        p.values[Section::Partial(0, 0).start() + params::p::RESONANCE] = 100.0;
        e.set(&p);
        e.note_on(note(60), 0.8, |_| {});
        let mut left = vec![0.0f32; 32];
        let mut right = vec![0.0f32; 10];
        e.render(&mut left, &mut right, |_| {});
        assert!(left[..10].iter().chain(right.iter()).all(|x| x.is_finite()));
        e.render(&mut [], &mut [], |_| {});
    }

    #[test]
    fn non_finite_inputs_and_all_sample_rates_and_block_sizes_stay_finite() {
        for rate in [8_000.0, 44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0, 384_000.0] {
            let mut e = Engine::new(rate);
            let mut p = Patch::default();
            p.values[Section::Partial(0, 0).start() + params::p::RESONANCE] = 30.0;
            p.values[Section::Partial(0, 0).start() + params::p::CUTOFF] = 100.0;
            p.values[g::DIGITAL] = 1.0;
            e.set(&p);
            e.note_on(note(60), 0.9, |_| {});
            for frames in [0usize, 1, 16, 4096] {
                let (mut l, mut r) = (vec![0.0f32; frames], vec![0.0f32; frames]);
                e.render(&mut l, &mut r, |_| {});
                assert!(l.iter().chain(r.iter()).all(|x| x.is_finite() && x.abs() < 20.0), "rate={rate} frames={frames}");
            }
        }
        let mut e = Engine::new(f32::NAN);
        e.note_on(note(60), f32::NAN, |_| {});
        e.pitch_bend(f32::NAN);
        e.lever(f32::INFINITY);
        e.aftertouch(f32::NEG_INFINITY);
        let (mut l, mut r) = ([0.0f32; 64], [0.0f32; 64]);
        e.render(&mut l, &mut r, |_| {});
        assert!(l.iter().chain(r.iter()).all(|x| x.is_finite()));
    }

    #[test]
    fn out_of_range_split_point_does_not_overflow() {
        let mut e = Engine::new(48_000.0);
        let mut p = Patch::default();
        p.values[g::KEY_MODE] = 2.0; // Split
        p.values[g::SPLIT_POINT] = f32::INFINITY;
        e.set(&p);
        e.note_on(note(60), 0.8, |_| {});
        p.values[g::SPLIT_POINT] = 50_000.0;
        e.set(&p);
        e.note_on(note(64), 0.8, |_| {});
    }

    #[test]
    fn is_changing_remains_true_while_retired_bank_is_uncollected() {
        let mut e = Engine::new(48_000.0);
        e.set_bank(Some(Box::new(Bank::default())));
        e.set_bank(Some(Box::new(Bank::default())));
        assert!(e.is_changing(), "retired bank has not been collected yet");
        assert!(e.retired().is_some());
        assert!(!e.is_changing());
    }

    #[test]
    fn choke_emits_note_end_when_only_chase_remains() {
        let mut e = Engine::new(48_000.0);
        let mut p = Patch::default();
        p.values[g::KEY_MODE] = 1.0; // Dual
        p.values[g::CHASE] = 1.0;
        p.values[g::CHASE_TIME] = 100.0; // ~1s chase delay
                                         // Make Upper TVA finish quickly so only the pending Chase remains.
        let p0 = Section::Partial(params::UPPER, 0).start();
        let p1 = Section::Partial(params::UPPER, 1).start();
        for at in [p0, p1] {
            p.values[at + params::p::TVA_L1] = 100.0;
            p.values[at + params::p::TVA_L2] = 0.0;
            p.values[at + params::p::TVA_L3] = 0.0;
            p.values[at + params::p::TVA_SUSTAIN] = 0.0;
            p.values[at + params::p::TVA_T1] = 0.0;
            p.values[at + params::p::TVA_T2] = 0.0;
            p.values[at + params::p::TVA_T3] = 0.0;
            p.values[at + params::p::TVA_T4] = 0.0;
            p.values[at + params::p::TVA_T5] = 0.0;
        }
        e.set(&p);
        let n = Note { id: 42, port: 0, channel: 0, key: 60 };
        let mut ended = Vec::new();
        e.note_on(n, 0.8, |x| ended.push(x));
        e.note_off(n, |x| ended.push(x));
        // Render 100 ms: Upper voice ends, but Chase (count=1) is still waiting (~900 ms left), so no NOTE_END yet.
        let (mut l, mut r) = ([0.0f32; 4800], [0.0f32; 4800]);
        e.render(&mut l, &mut r, |x| ended.push(x));
        assert_eq!(e.sounding(), 0, "upper voice should have finished");
        assert!(ended.is_empty(), "chase is still pending, so note must not have ended yet");
        // Now choke cancels the pending chase: NOTE_END must be emitted immediately.
        e.choke(n, |x| ended.push(x));
        assert_eq!(ended, [n]);
    }
}
