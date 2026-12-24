# Oscairn LA

> **Status: in development.** Every structure, key mode and effect is in. Nothing is released yet. It has not been
> measured on the FANTOM or compared by ear with a D-50.

Oscairn LA (`org.oscairn.la`) is a Linear Arithmetic synthesizer for Oscairn, in the plan of Roland's D-50: short PCM
attacks and loops joined to synthesized tones. It plays out of the box with its built-in bank of waves, made from
formulas, and reads other banks as library items ([PCM banks](models.md)). Every parameter is listed in
[Parameters](parameters.md).

## A patch

A patch has two **tones**, Upper and Lower, and a **key mode**: Whole plays the Upper tone, Dual both, Split the Lower
below the split point and the Upper from it. Separate plays as Split. The Solo modes play one note at a time on the
tones they name (Split Upper Solo: the Upper; Separate Solo as Split Lower Solo), a new note replacing the one
sounding.

A tone has two **partials** and a **structure** that joins them:

| Structure | Partial 1 | Partial 2 | Heard |
| --- | --- | --- | --- |
| 1 | Synth | Synth | P1 and P2 |
| 2 | Synth | Synth | P1 and the ring modulator |
| 3 | PCM | Synth | P1 and P2 |
| 4 | PCM | Synth | P1 and the ring modulator |
| 5 | Synth | PCM | P1 and the ring modulator |
| 6 | PCM | PCM | P1 and P2 |
| 7 | PCM | PCM | P1 and the ring modulator |

The ring modulator multiplies the two partials' outputs, each after its TVA, in each voice. Partial Balance sets P1
against P2, or against the ring modulator's output. Partial Mute turns P1's output and P2's (or the ring's) off.

- A **synth partial** is a WG (a square, or LA's sawtooth, which pulse width narrows by cutting it to silence for
  the rest of the cycle), a TVF (a resonant four-pole low-pass with keyfollow, a bias by key, its envelope with
  velocity and key scaling, an LFO and aftertouch) and a TVA.
- A **PCM partial** plays its wave straight to its TVA, with no TVF.
- The **TVA** and **TVF** envelopes have five times and levels: T1 to L1, T2 to L2, T3 to L3, T4 to the sustain level,
  held while the key is down, and T5 to the end level once it is up.
- A tone has three **LFOs** (triangle, sawtooth, square or random, with a rate and a delay that fades it in; Sync
  On restarts one at the first key down, and LFO1's Key at each key) and one **pitch envelope** (L0, T1 to L1, T2 to L2, T3 to the sustain level, T4 to the end level), which
  each partial follows up, down or not at all. LFO1 is the vibrato, its depth set by the tone, the lever (CC 1) and
  aftertouch.
- After its partials a tone has a two-band **EQ** (a low shelf and a high peak) and a stereo **chorus** of eight
  types: Chorus 1 and 2, Flanger 1 and 2, Feedback Chorus, Tremolo, Chorus Tremolo and Dimension.

The patch mixes the tones by its Tone Balance, then its **reverb** (eleven rooms and halls, four echoes, and Short Gate as a short, large room without the gate;
the D-50's user reverbs 17 to 32 play as 1 to 16), and has **chase**: in the Dual modes, with Chase on, the Lower
tone sounds after the Chase Time (10 ms to 1 s), and again (U-L-L) or by turns with the Upper (U-L-U), each time at
the Chase Level of the last; the repeats stop when the key is up. **Portamento** glides the tones its mode names from the last key.
The **32 kHz Character** switch holds the output at 32 kHz with a 14 kHz low-pass and rounds it to 16 bits.

## Importing D-50 patches

`la-syx` reads a D-50 SysEx dump (`.syx`): the edit buffer of one patch, or the 64 patches of a bank. It writes a
saved state of the plugin for each patch, named after it:

```sh
cargo run --release -p oscairn-la --bin la-syx -- bank.syx out/
python3 tools/release/init_library.py oscairn-la.clap my-d50.olib --states out/   # the states as sounds of a library
```

Every value of the partial, common and patch blocks becomes the parameter of the same name, as
[Parameters](parameters.md) lists them with their bytes; the user reverbs that follow a bank are not read. A PCM wave
number is the wave of the bank chosen, so a patch plays as written only with a bank whose waves are in the D-50's
order ([PCM banks](models.md)). The reader takes messages of any length and in any order, skips other devices'
messages and refuses a wrong checksum.

## What is known and what is not

The structures, the order and range of every value and the SysEx layout follow the MIDI implementation in Roland's
documentation of the D-50, as published for its software version (VC-1); the Chase and Portamento switches (patch
bytes 0x28 and 0x29) may be that version's only, and read as Off from a dump that leaves them 0. How each value sounds
is this plugin's own, not measured from an instrument:

- the curves of times, levels, cutoff, resonance and LFO rates, the depth of each modulation, and the chorus and
  reverb types are plausible choices, not the D-50's;
- that Partial Balance sets P1 against the ring modulator in the ring structures is inferred from the manual's words
  ("a mixture of partial 1 and the ring modulator");
- the two stretched pitch keyfollows (s1, s2) add 0.3 and 0.6 cents per semitone;
- the TVA's end level of 100 holds the note after its release until the voice is needed;
- in the Solo modes a released note does not return to a key still held;
- the D-50's Output Mode is not read: both tones always go through the chorus and the reverb.

The built-in bank is not the D-50's ROM, and the wave numbers of an imported patch play whatever waves the bank has at
those numbers.
