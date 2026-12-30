// SPDX-License-Identifier: AGPL-3.0-or-later
//! Oscairn LA as a CLAP instrument, on the Oscairn plugin SDK: a parameter for every value of the patch, the notes
//! and controllers, the chosen PCM bank and the saved state around `oscairn-la-core`.

mod choice;
mod denormals;
pub mod item;

pub use choice::PICKER;
use choice::{Item, Shared};
use denormals::Ftz;
use oscairn_la_core::params::COUNT;
use oscairn_la_core::{Engine, Patch};
use oscairn_plugin::clap_sys::entry::clap_plugin_entry;
use oscairn_plugin::clap_sys::factory::plugin_factory::{clap_plugin_factory, CLAP_PLUGIN_FACTORY_ID};
use oscairn_plugin::clap_sys::host::clap_host;
use oscairn_plugin::clap_sys::plugin::{clap_plugin, clap_plugin_descriptor};
use oscairn_plugin::sys::oscairn_role::OSCAIRN_ROLE_LEVEL;
use oscairn_plugin::{
    Asset, AudioPort, Block, Class, Descriptor, Event, Factory, Host, Memory, Note, NotePort, Param, Params, Plugin, Status, VoiceContext, VoiceNote,
    CLAP_VERSION,
};
use serde::{Deserialize, Serialize};
use std::ffi::{c_char, c_void, CStr};
use std::ptr::null;
use std::sync::Arc;

pub struct La {
    host: Host,
    /// While active.
    engine: Option<Box<Engine>>,
    /// The patch the parameters make, kept here so a block makes it without a copy on the stack.
    patch: Patch,
    shared: Arc<Shared>,
    /// Host voice-budget cap (0: no cap beyond Polyphony).
    voice_limit: usize,
}

/// The choice in the state's body (RFC 0052); the built-in bank leaves the body empty.
#[derive(Serialize, Deserialize)]
struct SavedChoice {
    picker: String,
    #[serde(rename = "type")]
    kind: String,
    id: String,
    sha256: String,
}

fn core_note(n: Note) -> oscairn_la_core::Note {
    oscairn_la_core::Note { id: n.id, port: n.port, channel: n.channel, key: n.key }
}

/// Tells the host a note is over, `at` frames into the run.
fn end(block: &mut Block, note: oscairn_la_core::Note, at: usize) {
    block.note_end(Note { id: note.id, port: note.port, channel: note.channel, key: note.key }, at as u32);
}

impl La {
    /// The engine, with the parameters and the bank as they are now.
    fn current(&mut self, params: &Params) -> Option<&mut Engine> {
        let engine = self.engine.as_deref_mut()?;
        // The table is in the patch's order (build.rs).
        for (i, v) in self.patch.values.iter_mut().enumerate() {
            *v = params.at(i) as f32;
        }
        engine.set(&self.patch);
        if let Some(old) = engine.retired() {
            self.shared.give_back(old);
            self.host.request_callback();
        }
        if !engine.is_changing() {
            if let Some(bank) = self.shared.take() {
                engine.set_bank(bank);
            }
        }
        Some(engine)
    }
}

impl Plugin for La {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: c"org.oscairn.la",
        name: c"Oscairn LA",
        vendor: c"Oscairn",
        url: c"https://github.com/oscairn/la",
        version: match CStr::from_bytes_with_nul(concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes()) {
            Ok(v) => v,
            Err(_) => panic!("a version with a NUL"),
        },
        description: c"Linear Arithmetic synthesis: synth and PCM partials in seven structures, with ring modulation, chorus, reverb and chase",
        features: &[c"instrument", c"synthesizer", c"stereo"],
    };
    const PARAMS: &'static [Param] = include!(concat!(env!("OUT_DIR"), "/params.rs"));
    const AUDIO_OUTPUTS: &'static [AudioPort] = &[AudioPort::STEREO];
    const NOTE_INPUTS: &'static [NotePort] = &[NotePort::CLAP_AND_MIDI];
    const DECLARES_MEMORY: bool = true;
    const LISTS_ASSETS: bool = true;
    const VOICE_BUDGET: bool = true;

    fn new(host: Host) -> La {
        La { host, engine: None, patch: Patch::default(), shared: Shared::starting(), voice_limit: 0 }
    }
    fn accepts_rate(rate: f64) -> bool {
        (8000.0..=384_000.0).contains(&rate)
    }
    fn activate(&mut self, rate: f64, _max_frames: u32) {
        let mut engine = Box::new(Engine::new(rate as f32));
        engine.set_bank(self.shared.bank());
        engine.set_voice_limit(self.voice_limit);
        self.engine = Some(engine);
    }
    fn deactivate(&mut self) {
        self.engine = None;
        self.shared.collect();
    }
    fn reset(&mut self) {
        if let Some(engine) = &mut self.engine {
            engine.reset();
        }
    }
    fn event(&mut self, event: &Event, block: &mut Block) {
        let Some(engine) = self.current(block.params()) else { return };
        match *event {
            Event::NoteOn { note, velocity } => engine.note_on(core_note(note), velocity as f32, |n| end(block, n, 0)),
            Event::NoteOff { note, .. } => engine.note_off(core_note(note), |n| end(block, n, 0)),
            Event::Choke(note) => engine.choke(core_note(note), |n| end(block, n, 0)),
            Event::Midi { data: [status, lsb, msb], .. } if status & 0xf0 == 0xe0 => {
                let raw = (i32::from(msb & 0x7f) << 7) | i32::from(lsb & 0x7f);
                engine.pitch_bend((raw - 8192) as f32 / 8192.0);
            }
            Event::Midi { data: [status, value, _], .. } if status & 0xf0 == 0xd0 => engine.aftertouch(f32::from(value & 0x7f) / 127.0),
            Event::Midi { data: [status, controller, value], .. } if status & 0xf0 == 0xb0 => {
                let channel = core_note(Note { channel: i16::from(status & 0x0f), ..Note::ANY });
                match controller {
                    1 => engine.lever(f32::from(value & 0x7f) / 127.0),
                    64 => engine.pedal(value >= 64),
                    120 => engine.choke(channel, |n| end(block, n, 0)),
                    121 => {
                        engine.pedal(false);
                        engine.pitch_bend(0.0);
                        engine.lever(0.0);
                        engine.aftertouch(0.0);
                    }
                    123 => {
                        engine.pedal(false);
                        engine.note_off(channel, |n| end(block, n, 0));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    fn render(&mut self, block: &mut Block) {
        let _ftz = Ftz::new();
        let frames = block.frames();
        let Some(engine) = self.current(block.params()) else { return };
        // The notes that ended, told once the outputs are given back.
        let mut over = [oscairn_la_core::Note { id: -1, port: -1, channel: -1, key: -1 }; Engine::VOICES];
        let mut count = 0;
        if let Some([left, right]) = block.outputs::<2>(0) {
            engine.render(left, right, |n| {
                if count < over.len() {
                    over[count] = n;
                    count += 1;
                }
            });
        }
        for n in &over[..count] {
            end(block, *n, frames);
        }
        if let Some(old) = self.engine.as_deref_mut().and_then(Engine::retired) {
            self.shared.give_back(old);
            self.host.request_callback();
        }
    }
    fn on_main_thread(&mut self) {
        self.shared.collect();
    }
    fn status(&self, _input_silent: bool) -> Status {
        if self.engine.as_ref().is_none_or(|e| e.quiet()) {
            Status::Sleep
        } else {
            Status::Continue
        }
    }
    fn save(&self, body: &mut Vec<u8>) {
        if let Some(Item { id, sha256 }) = self.shared.item() {
            let saved = SavedChoice { picker: PICKER.into(), kind: item::TYPE.into(), id, sha256 };
            body.extend(serde_json::to_vec(&saved).unwrap_or_default());
        }
    }
    fn load(&mut self, _version: u32, body: &[u8], _params: &Params) -> Result<(), String> {
        let item = if body.is_empty() {
            None
        } else {
            let saved: SavedChoice = serde_json::from_slice(body).map_err(|e| format!("the state's bank: {e}"))?;
            (saved.picker == PICKER && saved.kind == item::TYPE).then_some(Item { id: saved.id, sha256: saved.sha256 })
        };
        self.shared.restore(item);
        Ok(())
    }
    fn memory(&self, rate: f64, _max_frames: u32) -> Option<Memory> {
        Some(Memory {
            shared_bytes: 0,
            context_bytes: std::mem::size_of::<Engine>() as u64 + Engine::delay_bytes(rate as f32) + built_in_bytes(),
            asset_bytes: self.shared.sample_bytes(),
        })
    }
    fn assets(&self, out: &mut Vec<Asset>) {
        if let Some(Item { id, sha256 }) = self.shared.item() {
            // The built-in bank plays without it.
            out.push(Asset { library: String::new(), path: format!("{}:{id}", item::TYPE), sha256, optional: true });
        }
        for dep in self.shared.deps() {
            out.push(Asset { library: String::new(), path: dep.path, sha256: dep.sha256, optional: true });
        }
    }
    fn set_voice_limits(&mut self, limit: u32, contexts: &[VoiceContext]) {
        let mut cap = limit;
        for c in contexts {
            if c.limit > 0 && (cap == 0 || c.limit < cap) {
                cap = c.limit;
            }
        }
        self.voice_limit = cap as usize;
        if let Some(engine) = &mut self.engine {
            engine.set_voice_limit(self.voice_limit);
        }
    }
    fn active_voices(&self) -> (u32, f64) {
        (self.engine.as_ref().map_or(0, |e| e.sounding() as u32), 0.0)
    }
    fn voice_notes(&self, out: &mut [VoiceNote]) -> usize {
        let Some(engine) = &self.engine else { return 0 };
        let mut n = 0;
        for (slot, (note, loudness)) in out.iter_mut().zip(engine.active_notes()) {
            *slot = VoiceNote { note_id: note.id, port_index: note.port, channel: note.channel, key: note.key, voices: 1, loudness };
            n += 1;
        }
        n
    }
}

/// The built-in bank's PCM, made once.
fn built_in_bytes() -> u64 {
    static BYTES: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *BYTES.get_or_init(|| oscairn_la_core::Bank::built_in().bytes())
}

const _: () = assert!(La::PARAMS.len() == COUNT);

static SDK: Factory = Factory::new(&[Class::of::<La>()]);

/// The SDK's factory.
fn sdk() -> &'static clap_plugin_factory {
    // SAFETY: the SDK's table for this id, which lives as long as the binary.
    unsafe { &*SDK.get(CLAP_PLUGIN_FACTORY_ID.as_ptr()).cast::<clap_plugin_factory>() }
}

unsafe extern "C" fn plugin_count(_: *const clap_plugin_factory) -> u32 {
    // SAFETY: the SDK's function and its own factory, as in the two below.
    sdk().get_plugin_count.map_or(0, |f| unsafe { f(sdk()) })
}

unsafe extern "C" fn plugin_descriptor(_: *const clap_plugin_factory, index: u32) -> *const clap_plugin_descriptor {
    // SAFETY: as plugin_count.
    sdk().get_plugin_descriptor.map_or(null(), |f| unsafe { f(sdk(), index) })
}

unsafe extern "C" fn create_plugin(_: *const clap_plugin_factory, host: *const clap_host, id: *const c_char) -> *const clap_plugin {
    // SAFETY: as plugin_count, with the host's arguments; `give` takes what the SDK made for it.
    unsafe { choice::give(sdk().create_plugin.map_or(null(), |f| f(sdk(), host, id)), host) }
}

static FACTORY: clap_plugin_factory =
    clap_plugin_factory { get_plugin_count: Some(plugin_count), get_plugin_descriptor: Some(plugin_descriptor), create_plugin: Some(create_plugin) };

unsafe extern "C" fn get_factory(id: *const c_char) -> *const c_void {
    // SAFETY: the host's terminated id.
    if !id.is_null() && unsafe { CStr::from_ptr(id) } == CLAP_PLUGIN_FACTORY_ID {
        return std::ptr::from_ref(&FACTORY).cast();
    }
    null()
}

/// The CLAP entry point.
#[no_mangle]
#[allow(non_upper_case_globals)]
pub static clap_entry: clap_plugin_entry =
    clap_plugin_entry { clap_version: CLAP_VERSION, init: Some(Factory::init), deinit: Some(Factory::deinit), get_factory: Some(get_factory) };
