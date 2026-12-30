// SPDX-License-Identifier: AGPL-3.0-or-later
//! The engine's cost per 128-frame block at 48 kHz with 0, 8, 16 and 32 tones sounding, and a check that the sound
//! is unchanged.
//!
//! `cargo run --release -p oscairn-la-core --example bench` prints the table. `-- --write <file>` also saves a
//! rendering of each scene, `-- --compare <file>` compares a new rendering with a saved one.
//! `-- --work <scene> <tones> <blocks>` only renders, for counting instructions under valgrind.

use oscairn_la_core::params::{g, p, t};
use oscairn_la_core::{Engine, Note, Patch, Section};
use std::time::Instant;

const RATE: f32 = 48_000.0;
const BLOCK: usize = 128;

/// The default patch: one tone of two synth partials.
fn init() -> Patch {
    Patch::default()
}

/// Dual: an Upper of a PWM square ringed with a saw, a Lower of a PCM wave ringed with a synth partial, their LFOs
/// moving pitch, pulse width, cutoff and level, with chorus, reverb and the 32 kHz path on.
fn mixed() -> Patch {
    let mut v = Patch::default();
    let tone = |v: &mut Patch, tone: usize, i: usize, x: f32| v.values[Section::Tone(tone).start() + i] = x;
    let part = |v: &mut Patch, tone: usize, k: usize, i: usize, x: f32| v.values[Section::Partial(tone, k).start() + i] = x;
    v.values[Section::Patch.start() + g::KEY_MODE] = 1.0;
    v.values[Section::Patch.start() + g::DIGITAL] = 1.0;
    v.values[Section::Patch.start() + g::REVERB_TYPE] = 2.0;
    v.values[Section::Patch.start() + g::REVERB_BALANCE] = 40.0;
    tone(&mut v, 0, t::STRUCTURE, 1.0);
    tone(&mut v, 1, t::STRUCTURE, 3.0);
    for tn in 0..2 {
        tone(&mut v, tn, t::PITCH_LFO_DEPTH, 20.0);
        tone(&mut v, tn, t::CHORUS_TYPE, if tn == 0 { 0.0 } else { 6.0 });
        tone(&mut v, tn, t::CHORUS_BALANCE, 60.0);
        tone(&mut v, tn, t::PENV_L0, 20.0);
        tone(&mut v, tn, t::PENV_T1, 30.0);
        for k in 0..2 {
            part(&mut v, tn, k, p::TVF_LFO, 2.0);
            part(&mut v, tn, k, p::TVF_LFO_DEPTH, 40.0);
            part(&mut v, tn, k, p::TVA_LFO, 4.0);
            part(&mut v, tn, k, p::TVA_LFO_DEPTH, 30.0);
            part(&mut v, tn, k, p::RESONANCE, 20.0);
        }
    }
    part(&mut v, 0, 0, p::WAVEFORM, 0.0);
    part(&mut v, 0, 0, p::PULSE_WIDTH, 60.0);
    part(&mut v, 0, 0, p::PW_LFO_DEPTH, 50.0);
    part(&mut v, 0, 1, p::COARSE, 43.0);
    part(&mut v, 1, 0, p::PCM_WAVE, 5.0);
    part(&mut v, 1, 1, p::PULSE_WIDTH, 30.0);
    v
}

fn note(key: i16) -> Note {
    Note { id: key.into(), port: 0, channel: 0, key }
}

/// An engine with `tones` tones sounding.
fn engine(patch: &Patch, tones: usize) -> Engine {
    let mut e = Engine::new(RATE);
    e.set(patch);
    let dual = patch.patch(g::KEY_MODE) == 1.0;
    let notes = if dual { tones / 2 } else { tones };
    for i in 0..notes {
        e.note_on(note(36 + 2 * i as i16), 0.5 + 0.5 * (i % 5) as f32 / 4.0, |_| {});
    }
    assert_eq!(e.sounding(), tones);
    e
}

/// Microseconds per block: the best of several runs of 2,000 blocks.
fn cost(patch: &Patch, tones: usize) -> f64 {
    let mut e = engine(patch, tones);
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    for _ in 0..200 {
        e.render(&mut l, &mut r, |_| {});
    }
    let mut best = f64::MAX;
    for _ in 0..5 {
        let at = Instant::now();
        for _ in 0..2_000 {
            e.render(&mut l, &mut r, |_| {});
            std::hint::black_box(&l);
        }
        best = best.min(at.elapsed().as_secs_f64() * 1.0e6 / 2_000.0);
    }
    assert_eq!(e.sounding(), tones, "every tone still sounds");
    best
}

/// Two seconds held and one released, of `tones` tones.
fn render(patch: &Patch, tones: usize) -> Vec<f32> {
    let mut e = engine(patch, tones);
    let mut out = Vec::new();
    let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    for b in 0..(3 * 48_000 / BLOCK) {
        if b == 2 * 48_000 / BLOCK {
            for i in 0..32 {
                e.note_off(note(36 + 2 * i), |_| {});
            }
        }
        e.render(&mut l, &mut r, |_| {});
        out.extend(l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]));
    }
    out
}

/// The energy, in dB, of each third of an octave from 25 Hz to 20 kHz in each 4,096-frame window of a side.
fn bands(x: &[f32]) -> Vec<Vec<f64>> {
    const N: usize = 4096;
    let edges: Vec<f64> = (0..=29).map(|b| 25.0 * 2f64.powf(b as f64 / 3.0) * 2f64.powf(-1.0 / 6.0)).collect();
    x.chunks_exact(N)
        .map(|w| {
            let mut re: Vec<f64> = w.iter().enumerate().map(|(i, v)| *v as f64 * (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / N as f64).cos())).collect();
            let mut im = vec![0.0; N];
            fft(&mut re, &mut im);
            let mut e = vec![0.0f64; edges.len() - 1];
            for k in 1..N / 2 {
                let hz = k as f64 * RATE as f64 / N as f64;
                if let Some(b) = edges.windows(2).position(|w| hz >= w[0] && hz < w[1]) {
                    e[b] += re[k] * re[k] + im[k] * im[k];
                }
            }
            e.iter().map(|e| 10.0 * (e + 1e-30).log10()).collect()
        })
        .collect()
}

/// An in-place radix-2 FFT.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let (c, s) = ((std::f64::consts::TAU / len as f64).cos(), -(std::f64::consts::TAU / len as f64).sin());
        for start in (0..n).step_by(len) {
            let (mut wr, mut wi) = (1.0, 0.0);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                (re[b], im[b]) = (re[a] - tr, im[a] - ti);
                re[a] += tr;
                im[a] += ti;
                (wr, wi) = (wr * c - wi * s, wr * s + wi * c);
            }
        }
        len <<= 1;
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let scenes = [("init (Whole, S+S)", init()), ("mixed (Dual, ring, PWM, PCM, LFOs, chorus, reverb, 32 kHz)", mixed())];
    if args.get(1).map(String::as_str) == Some("--work") {
        let num = |i: usize| args[i].parse::<usize>().expect("a number");
        let mut e = engine(&scenes[num(2)].1, num(3));
        let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
        for _ in 0..num(4) {
            e.render(&mut l, &mut r, |_| {});
        }
        std::hint::black_box(&l);
        return;
    }
    println!("| Scene | 0 | 8 | 16 | 32 tones | rest + per tone |\n|---|---|---|---|---|---|");
    for (name, patch) in &scenes {
        let counts = [0usize, 8, 16, 32];
        let us = counts.map(|n| cost(patch, n));
        // A least-squares line through the four points.
        let (mx, my) = (counts.iter().sum::<usize>() as f64 / 4.0, us.iter().sum::<f64>() / 4.0);
        let slope =
            counts.iter().zip(&us).map(|(&x, y)| (x as f64 - mx) * (y - my)).sum::<f64>() / counts.iter().map(|&x| (x as f64 - mx).powi(2)).sum::<f64>();
        println!("| {name} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} + {:.2} µs |", us[0], us[1], us[2], us[3], my - slope * mx, slope);
    }
    // Each scene with every tone, then with one note alone, whose spectra no other note's phase changes.
    let takes: Vec<(String, Vec<f32>)> = scenes
        .iter()
        .flat_map(|(name, p)| {
            let one = if p.patch(g::KEY_MODE) == 1.0 { 2 } else { 1 };
            [(format!("{name}, 32 tones"), render(p, 32)), (format!("{name}, one note"), render(p, one))]
        })
        .collect();
    let audio: Vec<f32> = takes.iter().flat_map(|(_, a)| a.iter().copied()).collect();
    match args.get(1).map(String::as_str) {
        Some("--write") => {
            let bytes: Vec<u8> = audio.iter().flat_map(|x| x.to_le_bytes()).collect();
            std::fs::write(&args[2], bytes).expect("write");
        }
        Some("--compare") => {
            let bytes = std::fs::read(&args[2]).expect("read");
            let old: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
            assert_eq!(old.len(), audio.len());
            let len = audio.len() / takes.len();
            for (s, (name, _)) in takes.iter().enumerate() {
                let (a, b) = (&old[s * len..(s + 1) * len], &audio[s * len..(s + 1) * len]);
                let max = a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
                let rms = |x: &mut dyn Iterator<Item = f32>| (x.map(|v| (v * v) as f64).sum::<f64>() / a.len() as f64).sqrt();
                let signal = rms(&mut a.iter().copied());
                let diff = rms(&mut a.iter().zip(b).map(|(x, y)| x - y));
                // The spectra, which a phase moved by a rounding does not change: the largest difference of any third
                // of an octave within 60 dB of its window's loudest.
                // Also over the whole take, where two partials' slow beating, which such a phase moves, evens out.
                let (mut worst, mut at, mut average) = (0.0f64, (0, 0), 0.0f64);
                for side in 0..2 {
                    let pick = |x: &[f32]| x.iter().skip(side).step_by(2).copied().collect::<Vec<f32>>();
                    let (ba, bb) = (bands(&pick(a)), bands(&pick(b)));
                    let mut sums = vec![[0.0f64; 2]; ba[0].len()];
                    for (w, (wa, wb)) in ba.iter().zip(&bb).enumerate() {
                        let top = wa.iter().copied().fold(f64::MIN, f64::max);
                        for (k, (ea, eb)) in wa.iter().zip(wb).enumerate() {
                            sums[k][0] += 10f64.powf(ea / 10.0);
                            sums[k][1] += 10f64.powf(eb / 10.0);
                            if *ea > top - 60.0 && (ea - eb).abs() > worst {
                                (worst, at) = ((ea - eb).abs(), (w, k));
                            }
                        }
                    }
                    let top = sums.iter().map(|s| s[0]).fold(0.0, f64::max);
                    for s in sums.iter().filter(|s| s[0] > top * 1e-6) {
                        average = average.max(10.0 * (s[0] / s[1]).log10().abs());
                    }
                }
                let hz = 25.0 * 2f64.powf(at.1 as f64 / 3.0);
                println!(
                    "{name}: samples: max diff {max:.2e}, {:.1} dB below the signal; thirds of an octave: within {average:.3} dB over the take, \
                     {worst:.3} dB in the worst window (at {:.2} s, {hz:.0} Hz)",
                    20.0 * (signal / diff.max(1e-30)).log10(),
                    at.0 as f64 * 4096.0 / RATE as f64
                );
            }
        }
        _ => {}
    }
}
