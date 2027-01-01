// SPDX-License-Identifier: AGPL-3.0-or-later
//! The plugin through its CLAP interface: notes, state, the bank picker, the layout, the item type and the docs.

use oscairn_la::{clap_entry, item, La, PICKER};
use oscairn_la_core::params::{g, p, t, Section};
use oscairn_plugin::clap_sys::factory::plugin_factory::{clap_plugin_factory, CLAP_PLUGIN_FACTORY_ID};
use oscairn_plugin::clap_sys::host::clap_host;
use oscairn_plugin::clap_sys::plugin::clap_plugin;
use oscairn_plugin::clap_sys::process::{CLAP_PROCESS_CONTINUE, CLAP_PROCESS_SLEEP};
use oscairn_plugin::sys;
use oscairn_plugin::testing::{Harness, Send};
use oscairn_plugin::{Param, Plugin};
use serde_json::{json, Value};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::ptr::null;

const ID: &CStr = c"org.oscairn.la";
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Counts this thread's allocations and frees.
struct Counting;
thread_local!(static CALLS: Cell<u64> = const { Cell::new(0) });
// SAFETY: the system's allocator, with a count beside it.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        CALLS.set(CALLS.get() + 1);
        // SAFETY: the caller's.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        CALLS.set(CALLS.get() + 1);
        // SAFETY: the caller's.
        unsafe { System.dealloc(p, layout) }
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn harness() -> Harness {
    Harness::new(&clap_entry, ID, 48000.0, 512).unwrap()
}

/// Plays blocks of 128 frames, the events in the first one; returns the left side.
fn play(h: &mut Harness, events: &[Send], blocks: usize) -> Vec<f32> {
    let mut all = Vec::new();
    for i in 0..blocks {
        let mut out = [vec![0.0f32; 128], vec![0.0f32; 128]];
        h.process(&mut [], &mut out, if i == 0 { events } else { &[] });
        all.extend_from_slice(&out[0]);
    }
    all
}

fn note() -> Send {
    Send::NoteOn { time: 0, id: 1, key: 48, velocity: 0.8 }
}

fn param(id: u32, value: f64) -> Send {
    Send::Param { time: 0, id, value }
}

fn loud(x: &[f32]) -> bool {
    x.iter().any(|x| x.abs() > 0.01)
}
fn set(section: Section, i: usize, value: f64) -> Send {
    param(section.id(i), value)
}

/// The Upper tone's structure set to `n` (0 to 6).
fn structure(n: f64) -> Send {
    set(Section::Tone(0), t::STRUCTURE, n)
}

#[test]
fn activate_rejects_non_finite_or_non_positive_sample_rates() {
    for rate in [0.0, -48_000.0, 7999.0, 384_001.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(Harness::new(&clap_entry, ID, rate, 512).is_err(), "rate {rate} must be rejected");
    }
}

#[test]
fn a_note_sounds_at_its_sample_ends_once_and_the_plugin_sleeps() {
    let mut h = harness();
    let mut out = [vec![1.0f32; 256], vec![1.0f32; 256]];
    assert_eq!(h.process(&mut [], &mut out, &[]).0, CLAP_PROCESS_SLEEP);
    assert!(out[0].iter().all(|x| *x == 0.0));
    let (status, _) = h.process(&mut [], &mut out, &[Send::NoteOn { time: 100, id: 7, key: 60, velocity: 1.0 }]);
    assert_eq!(status, CLAP_PROCESS_CONTINUE);
    assert!(out[0][..100].iter().all(|x| *x == 0.0) && loud(&out[0][100..]));
    let mut ends = Vec::new();
    let mut status = CLAP_PROCESS_CONTINUE;
    for i in 0..2000 {
        let off = [Send::NoteOff { time: 5, id: 7, key: 60 }];
        let (now, ended) = h.process(&mut [], &mut out, if i == 0 { &off } else { &[] });
        ends.extend(ended.iter().map(|e| (e.id, e.key)));
        status = now;
        if status == CLAP_PROCESS_SLEEP {
            break;
        }
    }
    assert_eq!(ends, [(7, 60)]);
    assert_eq!(status, CLAP_PROCESS_SLEEP, "the reverb's tail rings out");
}

#[test]
fn midi_notes_the_hold_pedal_and_all_notes_off_work() {
    let midi = |a, b, c| Send::Midi { time: 0, data: [a, b, c] };
    let mut h = harness();
    play(&mut h, &[midi(0x90, 48, 100), midi(0xb0, 64, 127)], 40);
    assert!(loud(&play(&mut h, &[midi(0x80, 48, 0)], 200)[24000..]), "the pedal holds the note");
    assert!(!loud(&play(&mut h, &[midi(0xb0, 64, 0)], 400)[48000..]), "and lets it go");
    play(&mut h, &[midi(0x90, 48, 100)], 40);
    assert!(!loud(&play(&mut h, &[midi(0xb1, 123, 0), midi(0xb0, 123, 0)], 400)[48000..]), "all notes off");
}

#[test]
fn wildcard_choke_and_cc120_cc123_release_sustained_notes() {
    let midi = |a, b, c| Send::Midi { time: 0, data: [a, b, c] };
    let cases = [
        ("wildcard NOTE_CHOKE", Send::Choke { time: 0, id: -1, key: -1 }),
        ("CC 120 All Sound Off", midi(0xb0, 120, 0)),
        ("CC 123 All Notes Off", midi(0xb0, 123, 0)),
    ];
    for (label, panic_ev) in cases {
        let mut h = harness();
        // Hold sustain pedal, play key 48 (released under sustain) and key 52 (still held).
        play(
            &mut h,
            &[midi(0xb0, 64, 127), Send::NoteOn { time: 0, id: 1, key: 48, velocity: 0.8 }, Send::NoteOn { time: 0, id: 2, key: 52, velocity: 0.8 }],
            20,
        );
        assert!(loud(&play(&mut h, &[Send::NoteOff { time: 0, id: 1, key: 48 }], 40)[2560..]), "{label}: sustain holds notes");
        let tail = play(&mut h, &[panic_ev], 400);
        assert!(!loud(&tail[tail.len() - 6400..]), "{label}: must silence held and sustained notes");
    }
}

#[test]
fn the_lever_aftertouch_and_bender_change_the_sound() {
    let midi = |a, b, c| Send::Midi { time: 0, data: [a, b, c] };
    let with = |events: &[Send]| {
        let mut h = harness();
        let mut all = vec![set(Section::Tone(0), t::PITCH_LFO_DEPTH, 0.0), set(Section::Partial(0, 0), p::TVF_AFTERTOUCH, 7.0), note()];
        all.extend_from_slice(events);
        play(&mut h, &all, 20)
    };
    let plain = with(&[]);
    for event in [midi(0xb0, 1, 127), midi(0xd0, 127, 0), midi(0xe0, 0, 0)] {
        assert_ne!(with(&[event]), plain, "{event:?}");
    }
}

#[test]
fn the_audio_thread_never_allocates() {
    let mut h = harness();
    let mut out = [vec![0.0f32; 128], vec![0.0f32; 128]];
    let mut events: Vec<Send> = (0..90).map(|i| Send::NoteOn { time: i, id: i as i32, key: 20 + i as i16, velocity: 0.9 }).collect();
    events.extend([
        param(g::KEY_MODE as u32 + 1, 1.0),
        param(g::CHASE as u32 + 1, 1.0),
        param(g::CHASE_MODE as u32 + 1, 2.0),
        param(g::DIGITAL as u32 + 1, 1.0),
        param(g::REVERB_TYPE as u32 + 1, 13.0),
        param(g::POLYPHONY as u32 + 1, 9.0),
        set(Section::Tone(1), t::STRUCTURE, 6.0),
        set(Section::Tone(1), t::CHORUS_TYPE, 6.0),
        Send::Midi { time: 120, data: [0xe0, 0x7f, 0x7f] },
        Send::Midi { time: 121, data: [0xd0, 0x40, 0] },
        Send::Midi { time: 127, data: [0xb0, 64, 127] },
    ]);
    let before = CALLS.get();
    for i in 0..200 {
        h.process(&mut [], &mut out, if i % 50 == 0 { &events } else { &[] });
        if i % 50 == 25 {
            let n = i as f64 / 50.0;
            h.process(&mut [], &mut out, &[structure(n), param(g::KEY_MODE as u32 + 1, n * 2.0)]);
        }
    }
    assert_eq!(CALLS.get(), before);
}

#[test]
fn a_state_brings_back_the_sound() {
    let mut h = harness();
    let mut events: Vec<Send> = La::PARAMS.iter().map(|p| param(p.id, p.clamp(p.min + 0.7 * (p.max - p.min)))).collect();
    events.push(param(g::POLYPHONY as u32 + 1, 8.0));
    play(&mut h, &events, 1);
    let state = h.save().unwrap();
    let x = play(&mut h, &[note()], 50);
    let mut again = harness();
    assert_ne!(play(&mut harness(), &[note()], 50), x, "the values are not the defaults'");
    assert!(again.load(&state));
    // The LFOs run free: as long as the first instance's before its note.
    play(&mut again, &[], 1);
    assert_eq!(play(&mut again, &[note()], 50), x);
    assert_eq!(again.save().unwrap(), state);
    // A damaged state is refused and changes nothing.
    assert!(!again.load(&state[..state.len() - 1]) && !again.load(b"other"));
    assert_eq!(again.save().unwrap(), state);
}

/// A saved state and an automation lane name the parameters by these numbers: the first and last of each section.
#[test]
fn the_parameters_are_permanent() {
    let at = |id: u32| La::PARAMS.iter().find(|p| p.id == id).map(|p| (p.name, p.min, p.max, p.default)).unwrap();
    assert_eq!(La::PARAMS.len(), 315);
    assert_eq!(at(1), ("Key Mode", 0.0, 8.0, 0.0));
    assert_eq!(at(21), ("Level", -48.0, 12.0, 0.0));
    assert_eq!(at(23), ("32 kHz Character", 0.0, 1.0, 0.0));
    assert_eq!(at(101), ("Upper Structure", 0.0, 6.0, 0.0));
    assert_eq!(at(238), ("Lower Partial Balance", 0.0, 100.0, 50.0));
    assert_eq!(at(301), ("Upper P1 WG Pitch Coarse", 0.0, 72.0, 36.0));
    assert_eq!(at(654), ("Lower P2 TVA Aftertouch", -7.0, 7.0, 0.0));
    // The rest are in docs/parameters.md, which the_parameter_docs_are_the_table checks.
}

// ---- the bank picker, against a host that lists items

struct Item {
    id: String,
    sha256: String,
    path: PathBuf,
}

/// A host with `oscairn.assets/draft-5`.
struct Lister {
    items: Vec<Item>,
    dirty: Cell<u32>,
}

unsafe fn lister<'a>(h: *const clap_host) -> &'a Lister {
    // SAFETY: the test's host, its data a Lister that outlives the plugin.
    unsafe { &*(*h).host_data.cast::<Lister>() }
}

fn copy(s: &str, to: &mut [c_char]) {
    for (to, from) in to.iter_mut().zip(s.bytes().chain([0])) {
        *to = from as c_char;
    }
}

fn c_item(i: &Item) -> sys::oscairn_item {
    let mut item = sys::oscairn_item { version: 1, ..Default::default() };
    copy(item::TYPE, &mut item.type_);
    copy(&i.id, &mut item.id);
    copy(&i.sha256, &mut item.sha256);
    copy(i.path.to_str().unwrap(), &mut item.path);
    item
}

unsafe extern "C" fn item_count(h: *const clap_host, kind: *const c_char, version: u32) -> u32 {
    // SAFETY: the plugin's terminated string.
    assert_eq!((unsafe { CStr::from_ptr(kind) }.to_str(), version), (Ok(item::TYPE), 1));
    // SAFETY: our host.
    unsafe { lister(h) }.items.len() as u32
}

unsafe extern "C" fn item_get(h: *const clap_host, index: u32, out: *mut sys::oscairn_item) -> bool {
    // SAFETY: our host, and the plugin's struct.
    unsafe { lister(h).items.get(index as usize).map(|i| *out = c_item(i)).is_some() }
}

unsafe extern "C" fn mark_dirty(h: *const clap_host) {
    // SAFETY: our host.
    let l = unsafe { lister(h) };
    l.dirty.set(l.dirty.get() + 1);
}

static ASSETS: sys::oscairn_host_assets =
    sys::oscairn_host_assets { resolve: None, library_root: None, create: None, resolve_sample: None, item_count: Some(item_count), item_get: Some(item_get) };
static STATE: oscairn_plugin::clap_sys::ext::state::clap_host_state = oscairn_plugin::clap_sys::ext::state::clap_host_state { mark_dirty: Some(mark_dirty) };

unsafe extern "C" fn extension(_: *const clap_host, id: *const c_char) -> *const c_void {
    // SAFETY: the plugin's terminated string.
    match unsafe { CStr::from_ptr(id) } {
        x if x == sys::ids::OSCAIRN_EXT_ASSETS => std::ptr::from_ref(&ASSETS).cast(),
        x if x == c"clap.state" => std::ptr::from_ref(&STATE).cast(),
        _ => null(),
    }
}

unsafe extern "C" fn nothing(_: *const clap_host) {}

/// An instance in that host. The fields drop in order: the plugin first.
struct Hosted {
    plugin: *const clap_plugin,
    lister: Box<Lister>,
    _host: Box<clap_host>,
}

impl Drop for Hosted {
    fn drop(&mut self) {
        // SAFETY: the live plugin, inactive; its host is still there.
        unsafe { (*self.plugin).destroy.unwrap()(self.plugin) }
    }
}

impl Hosted {
    fn new(items: Vec<Item>) -> Hosted {
        let lister = Box::new(Lister { items, dirty: Cell::new(0) });
        let host = Box::new(clap_host {
            clap_version: oscairn_plugin::CLAP_VERSION,
            host_data: std::ptr::from_ref(&*lister).cast_mut().cast(),
            name: c"test".as_ptr(),
            vendor: c"".as_ptr(),
            url: c"".as_ptr(),
            version: c"0".as_ptr(),
            get_extension: Some(extension),
            request_restart: Some(nothing),
            request_process: Some(nothing),
            request_callback: Some(nothing),
        });
        // SAFETY: the plugin's entry, called as a host does.
        unsafe {
            assert!(clap_entry.init.unwrap()(c"".as_ptr()));
            let factory = clap_entry.get_factory.unwrap()(CLAP_PLUGIN_FACTORY_ID.as_ptr()).cast::<clap_plugin_factory>();
            let plugin = (*factory).create_plugin.unwrap()(factory, &*host, ID.as_ptr());
            assert!((*plugin).init.unwrap()(plugin));
            Hosted { plugin, lister, _host: host }
        }
    }

    fn table<T>(&self, id: &CStr) -> &T {
        // SAFETY: the callers name the table's own type.
        unsafe { &*(*self.plugin).get_extension.unwrap()(self.plugin, id.as_ptr()).cast::<T>() }
    }

    fn choose_as(&self, picker: &CStr, kind: &str, item: Option<&Item>) -> Result<(), String> {
        let t = self.table::<sys::oscairn_plugin_item_choice>(sys::ids::OSCAIRN_EXT_ITEM_CHOICE);
        let (kind, item) = (CString::new(kind).unwrap(), item.map(c_item));
        let mut message = [0 as c_char; 200];
        let p = item.as_ref().map_or(null(), std::ptr::from_ref);
        // SAFETY: the plugin's call, with our strings and buffer.
        unsafe {
            let ok = t.set_item.unwrap()(self.plugin, picker.as_ptr(), kind.as_ptr(), p, message.as_mut_ptr(), 200);
            ok.then_some(()).ok_or_else(|| CStr::from_ptr(message.as_ptr()).to_str().unwrap().to_owned())
        }
    }

    fn choose(&self, item: Option<&Item>) -> Result<(), String> {
        self.choose_as(&CString::new(PICKER).unwrap(), item::TYPE, item)
    }

    fn chosen(&self) -> Option<(String, String)> {
        let t = self.table::<sys::oscairn_plugin_item_choice>(sys::ids::OSCAIRN_EXT_ITEM_CHOICE);
        let (mut id, mut sha) = ([0 as c_char; 65], [0 as c_char; 65]);
        // SAFETY: the plugin's call, with two buffers of 65 bytes.
        unsafe {
            t.get_item.unwrap()(self.plugin, c"model".as_ptr(), id.as_mut_ptr(), sha.as_mut_ptr())
                .then(|| [id, sha].map(|s| CStr::from_ptr(s.as_ptr()).to_str().unwrap().to_owned()).into())
        }
    }

    fn assets(&self) -> Vec<(String, String, bool)> {
        let t = self.table::<sys::oscairn_plugin_asset_dependencies>(sys::ids::OSCAIRN_EXT_ASSET_DEPENDENCIES);
        // SAFETY: the plugin's calls and our struct.
        unsafe {
            (0..t.count.unwrap()(self.plugin))
                .map(|i| {
                    let mut r = sys::oscairn_asset_ref { library: [0; 64], path: [0; 1024], sha256: [0; 65] };
                    assert!(t.get.unwrap()(self.plugin, i, &mut r));
                    let text = |s: &[c_char]| CStr::from_ptr(s.as_ptr()).to_str().unwrap().to_owned();
                    assert_eq!(text(&r.library), "");
                    (text(&r.path), text(&r.sha256), t.optional.unwrap()(self.plugin, i))
                })
                .collect()
        }
    }

    fn save(&self) -> Vec<u8> {
        use oscairn_plugin::clap_sys::{ext::state::clap_plugin_state, stream::clap_ostream};
        unsafe extern "C" fn write(s: *const clap_ostream, p: *const c_void, n: u64) -> i64 {
            // SAFETY: our stream, its ctx our Vec, and the plugin's bytes.
            unsafe { (*(*s).ctx.cast::<Vec<u8>>()).extend_from_slice(std::slice::from_raw_parts(p.cast(), n as usize)) };
            n as i64
        }
        let mut out = Vec::new();
        let stream = clap_ostream { ctx: std::ptr::from_mut(&mut out).cast(), write: Some(write) };
        // SAFETY: the plugin's call, our stream alive through it.
        assert!(unsafe { self.table::<clap_plugin_state>(c"clap.state").save.unwrap()(self.plugin, &stream) });
        out
    }

    fn load(&self, bytes: &[u8]) -> bool {
        use oscairn_plugin::clap_sys::{ext::state::clap_plugin_state, stream::clap_istream};
        unsafe extern "C" fn read(s: *const clap_istream, p: *mut c_void, n: u64) -> i64 {
            // SAFETY: our stream, its ctx our slice, and the plugin's buffer.
            unsafe {
                let rest = &mut *(*s).ctx.cast::<&[u8]>();
                let n = rest.len().min(n as usize);
                std::ptr::copy_nonoverlapping(rest.as_ptr(), p.cast(), n);
                *rest = &rest[n..];
                n as i64
            }
        }
        let mut rest = bytes;
        let stream = clap_istream { ctx: std::ptr::from_mut(&mut rest).cast(), read: Some(read) };
        // SAFETY: as save.
        unsafe { self.table::<clap_plugin_state>(c"clap.state").load.unwrap()(self.plugin, &stream) }
    }

    fn set(&self, param_id: u32, value: f64) {
        use oscairn_plugin::clap_sys::events::*;
        use oscairn_plugin::clap_sys::ext::params::clap_plugin_params;
        let event = clap_event_param_value {
            header: clap_event_header { size: size_of::<clap_event_param_value>() as u32, time: 0, space_id: 0, type_: CLAP_EVENT_PARAM_VALUE, flags: 0 },
            param_id,
            cookie: std::ptr::null_mut(),
            note_id: -1,
            port_index: -1,
            channel: -1,
            key: -1,
            value,
        };
        unsafe extern "C" fn one(_: *const clap_input_events) -> u32 {
            1
        }
        unsafe extern "C" fn get(l: *const clap_input_events, _: u32) -> *const clap_event_header {
            // SAFETY: our list, its ctx the event.
            unsafe { (*l).ctx.cast() }
        }
        unsafe extern "C" fn push(_: *const clap_output_events, _: *const clap_event_header) -> bool {
            true
        }
        let list = clap_input_events { ctx: std::ptr::from_ref(&event).cast_mut().cast(), size: Some(one), get: Some(get) };
        let out = clap_output_events { ctx: std::ptr::null_mut(), try_push: Some(push) };
        // SAFETY: the plugin's call, our lists alive through it.
        unsafe { self.table::<clap_plugin_params>(c"clap.params").flush.unwrap()(self.plugin, &list, &out) }
    }

    /// Activates, plays a note for 50 blocks of 128 frames and deactivates; `meanwhile` runs after 25 of them.
    fn sound(&self, meanwhile: impl FnOnce()) -> Vec<f32> {
        use oscairn_plugin::clap_sys::{audio_buffer::clap_audio_buffer, events::*, process::clap_process};
        unsafe extern "C" fn size(l: *const clap_input_events) -> u32 {
            // SAFETY: our list: its ctx is null or the event.
            u32::from(!unsafe { (*l).ctx }.is_null())
        }
        unsafe extern "C" fn get(l: *const clap_input_events, _: u32) -> *const clap_event_header {
            // SAFETY: as size.
            unsafe { (*l).ctx.cast() }
        }
        unsafe extern "C" fn push(_: *const clap_output_events, _: *const clap_event_header) -> bool {
            true
        }
        let on = clap_event_note {
            header: clap_event_header { size: size_of::<clap_event_note>() as u32, time: 0, space_id: 0, type_: CLAP_EVENT_NOTE_ON, flags: 0 },
            note_id: -1,
            port_index: 0,
            channel: 0,
            key: 48,
            velocity: 0.8,
        };
        let mut meanwhile = Some(meanwhile);
        let mut all = Vec::new();
        // SAFETY: CLAP's order of calls on a live plugin; every pointer lives through its call.
        unsafe {
            let p = &*self.plugin;
            assert!(p.activate.unwrap()(p, 48000.0, 1, 128) && p.start_processing.unwrap()(p));
            for i in 0..50 {
                if i == 25 {
                    meanwhile.take().unwrap()();
                }
                let mut channels = [[0.0f32; 128]; 2];
                let [l, r] = &mut channels;
                let mut data = [l.as_mut_ptr(), r.as_mut_ptr()];
                let mut out = clap_audio_buffer { data32: data.as_mut_ptr(), data64: std::ptr::null_mut(), channel_count: 2, latency: 0, constant_mask: 0 };
                let ctx = if i % 25 == 0 { std::ptr::from_ref(&on).cast_mut().cast() } else { std::ptr::null_mut() };
                let in_events = clap_input_events { ctx, size: Some(size), get: Some(get) };
                let out_events = clap_output_events { ctx: std::ptr::null_mut(), try_push: Some(push) };
                let process = clap_process {
                    steady_time: -1,
                    frames_count: 128,
                    transport: null(),
                    audio_inputs: null(),
                    audio_outputs: &mut out,
                    audio_inputs_count: 0,
                    audio_outputs_count: 1,
                    in_events: &in_events,
                    out_events: &out_events,
                };
                p.process.unwrap()(p, &process);
                all.extend_from_slice(&channels[0]);
            }
            p.stop_processing.unwrap()(p);
            p.deactivate.unwrap()(p);
        }
        all
    }
}

/// A bank of one wave: `owf`, beside the document.
fn document(id: &str, owf: &str) -> Value {
    json!({ "format": item::TYPE, "version": 1, "info": { "id": id, "name": "Test" }, "waves": [{ "name": "Sine", "waveform": owf }] })
}

/// A folder of the test's own, with a pack of two samples and a waveform of them: low and high velocities.
fn samples(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("oscairn-la-{}-{test}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sine =
        |hz: f64, amp: f64| -> Vec<i16> { (0..9728).map(|i| (amp * (std::f64::consts::TAU * hz * i as f64 / 48_000.0).sin() * 28_000.0) as i16).collect() };
    let ids = write_synthetic_pack(&dir.join("la.osp"), &[sine(440.0, 0.3), sine(440.0, 0.85)]);
    write_synthetic_waveform(&dir.join("sine.owf"), &ids);
    dir
}

/// An item in that folder.
fn install(dir: &Path, id: &str, sha: char, document: &Value) -> Item {
    let path = dir.join(format!("{id}{sha}.json"));
    std::fs::write(&path, document.to_string()).unwrap();
    Item { id: id.into(), sha256: sha.to_string().repeat(64), path }
}

/// A host with nothing: its sound with the Upper tone's structure P+P.
fn pcm(h: &Hosted) -> Vec<f32> {
    h.set(Section::Tone(0).id(t::STRUCTURE), 5.0);
    h.sound(|| ())
}

#[test]
fn a_bank_is_chosen_played_saved_and_its_samples_reported() {
    let dir = samples("choice");
    let item = install(&dir, "sines", 'a', &document("sines", "sine.owf"));
    let named = Some(("sines".to_owned(), "a".repeat(64)));
    let h = Hosted::new(vec![install(&dir, "sines", 'a', &document("sines", "sine.owf"))]);
    let built_in = pcm(&h);
    assert_eq!((h.choose(None), h.chosen()), (Ok(()), None));
    assert!(h.assets().is_empty());
    let empty = h.save();

    assert_eq!(h.choose(Some(&item)), Ok(()));
    assert_eq!((h.chosen(), h.lister.dirty.get()), (named.clone(), 2));
    let assets = h.assets();
    assert_eq!(assets[0], ("org.oscairn.la.model:sines".to_owned(), "a".repeat(64), true));
    assert_eq!(assets.iter().filter(|a| a.0.starts_with("waveform:")).count(), 1);
    assert_eq!(assets.iter().filter(|a| a.0.starts_with("sample:")).count(), 2);
    let bank = pcm(&h);
    assert!(loud(&bank) && bank.iter().all(|x| x.is_finite()));
    assert_ne!(bank, built_in);
    let memory = h.table::<sys::oscairn_plugin_memory>(sys::ids::OSCAIRN_EXT_MEMORY);
    let mut info = sys::oscairn_memory_t::default();
    // SAFETY: the live plugin and our struct.
    assert!(unsafe { memory.estimate.unwrap()(h.plugin, 48_000.0, 128, &mut info) });
    assert!(info.asset_bytes >= 2 * 2 * 9728, "{}", info.asset_bytes);

    // The state names it, and another instance finds it; the built-in's state clears it again.
    let state = h.save();
    let other = Hosted::new(vec![install(&dir, "sines", 'a', &document("sines", "sine.owf"))]);
    assert!(other.load(&state));
    assert_eq!((other.chosen(), pcm(&other) == bank), (named, true));
    assert!(other.load(&empty));
    assert_eq!((other.chosen(), pcm(&other) == built_in), (None, true));
}

#[test]
fn a_refused_bank_changes_nothing() {
    let dir = samples("refused");
    let h = Hosted::new(vec![]);
    let good = install(&dir, "good", 'a', &document("good", "sine.owf"));
    h.choose(Some(&good)).unwrap();
    let refused = |item: &Item, why: &str| {
        let e = h.choose(Some(item)).unwrap_err();
        assert!(e.contains(why), "{e:?} does not say {why:?}");
        assert_eq!(h.chosen().unwrap().0, "good");
    };
    refused(&install(&dir, "other", 'b', &document("name", "sine.owf")), "not other");
    refused(&Item { path: "/nowhere/model.json".into(), ..install(&dir, "x", 'b', &json!({})) }, "/nowhere");
    refused(&install(&dir, "y", 'b', &json!({ "big": "x".repeat(70_000) })), "larger than");
    refused(&install(&dir, "z", 'b', &document("z", "missing.owf")), "missing.owf");
    refused(&install(&dir, "z", 'b', &document("z", "../sine.owf")), "relative .owf path");
    let many: Vec<Value> = (0..129).map(|_| json!({ "name": "Sine", "waveform": "sine.owf" })).collect();
    for (field, value, why) in [
        ("version", json!(2), "version 2"),
        ("format", json!("org.oscairn.ep.model"), "not an LA PCM bank"),
        ("waves", json!([]), "0 entries"),
        ("waves", json!(many), "129 entries"),
        ("waves", json!([{ "name": "Sine", "waveform": "sine.owf", "level": 5 }]), "waves.level"),
        ("waves", json!([{ "name": "", "waveform": "sine.owf" }]), "waves.name"),
        ("waves", json!([{ "name": "Sine", "waveform": "sine.owf", "loop": true }]), "unknown field"),
        ("strings", json!(3), "unknown field"),
    ] {
        let mut d = document("bad", "sine.owf");
        d[field] = value;
        refused(&install(&dir, "bad", 'c', &d), why);
    }
    assert!(h.choose_as(c"voicing", item::TYPE, None).is_err() && h.choose_as(c"model", "org.oscairn.ep.model", None).is_err());
}

/// RFC 0052, "Which item a state gets".
#[test]
fn a_state_gets_the_same_item_then_the_same_contents_then_the_same_id() {
    let dir = samples("match");
    let make = |id: &str, sha| install(&dir, id, sha, &document(id, "sine.owf"));
    let h = Hosted::new(vec![]);
    let built_in = pcm(&Hosted::new(vec![]));
    h.choose(Some(&make("one", 'a'))).unwrap();
    let state = h.save();
    let gets = |items: Vec<Item>| {
        let h = Hosted::new(items);
        assert!(h.load(&state));
        let (id, sha) = h.chosen().unwrap();
        (id, sha.chars().next().unwrap(), pcm(&h) == built_in)
    };
    assert_eq!(gets(vec![make("one", 'b'), make("two", 'a'), make("one", 'a')]), ("one".into(), 'a', false));
    assert_eq!(gets(vec![make("one", 'b'), make("two", 'a')]), ("two".into(), 'a', false));
    assert_eq!(gets(vec![make("two", 'c'), make("one", 'b')]), ("one".into(), 'b', false));
    // Not installed: the built-in plays, and the state goes on naming the item.
    assert_eq!(gets(vec![make("two", 'c')]), ("one".into(), 'a', true));
}

#[test]
fn a_bank_changed_while_a_note_sounds_never_allocates_on_the_audio_thread() {
    let dir = samples("swap");
    let item = install(&dir, "sines", 'a', &document("sines", "sine.owf"));
    let h = Hosted::new(vec![]);
    h.set(Section::Tone(0).id(t::STRUCTURE), 5.0);
    let mut during = 0;
    let x = h.sound(|| {
        h.choose(Some(&item)).unwrap();
        during = CALLS.get();
    });
    assert!(x.iter().all(|v| v.is_finite()) && loud(&x[25 * 128..]));
    assert!(during > 0);
}

/// Two squares narrowed to 80, one swept by LFO 1, through the large hall at full wet.
fn pwm_squares_through_the_reverb() -> Vec<Send> {
    let mut events = Vec::new();
    for k in 0..2 {
        events.extend([set(Section::Partial(0, k), p::WAVEFORM, 0.0), set(Section::Partial(0, k), p::PULSE_WIDTH, 80.0)]);
    }
    events.extend([
        set(Section::Partial(0, 1), p::PW_LFO_DEPTH, 100.0),
        set(Section::Patch, g::REVERB_TYPE, 2.0),
        set(Section::Patch, g::REVERB_BALANCE, 100.0),
    ]);
    events
}

#[test]
fn a_pulse_width_modulated_square_through_the_reverb_stays_centred() {
    let mut h = harness();
    let mut events = pwm_squares_through_the_reverb();
    events.push(note());
    let x = play(&mut h, &events, 4 * 375);
    let tail = &x[48_000..];
    let mean = tail.iter().sum::<f32>() / tail.len() as f32;
    assert!(loud(tail));
    assert!(mean.abs() < 0.005, "offset {mean}");
}

/// Every state under `tests/states/<version>/` (each written by that version) opens, saves the same bytes again
/// and sounds. The packages repository's `state-check` plays the same files with the published builds.
#[test]
fn the_saved_states_of_every_release_open_and_sound() {
    let mut count = 0;
    for version in std::fs::read_dir(Path::new(ROOT).join("tests/states")).unwrap() {
        let version = version.unwrap().path();
        if !version.is_dir() {
            continue;
        }
        for file in std::fs::read_dir(&version).unwrap() {
            let file = file.unwrap().path();
            if file.extension().is_none_or(|e| e != "state") {
                continue;
            }
            let bytes = std::fs::read(&file).unwrap();
            let mut h = harness();
            assert!(h.load(&bytes), "{}", file.display());
            assert_eq!(h.save().unwrap(), bytes, "{}", file.display());
            let x = play(&mut h, &[note()], 40);
            assert!(x.iter().all(|x| x.is_finite()) && loud(&x), "{}", file.display());
            count += 1;
        }
    }
    assert!(count >= 3, "{count} states");
}

/// Writes a release's states: run it on the release's own tag, then `cargo test -p oscairn-la --test plugin
/// write_the_states -- --ignored`.
#[test]
#[ignore = "writes tests/states/<version>/"]
fn write_the_states() {
    let out = Path::new(ROOT).join("tests/states").join(env!("CARGO_PKG_VERSION"));
    std::fs::create_dir_all(&out).unwrap();
    let cases: [(&str, Vec<Send>); 3] = [
        ("default.state", vec![]),
        ("pwm-squares-hall.state", pwm_squares_through_the_reverb()),
        ("pcm-ring-flanger.state", vec![structure(3.0), set(Section::Tone(0), t::CHORUS_TYPE, 2.0), param(g::KEY_MODE as u32 + 1, 1.0)]),
    ];
    for (name, events) in cases {
        let mut h = harness();
        play(&mut h, &events, 1);
        std::fs::write(out.join(name), h.save().unwrap()).unwrap();
    }
}

// ---- the files beside the build

fn read(path: &str) -> String {
    std::fs::read_to_string(Path::new(ROOT).join(path)).unwrap()
}

/// A generated file that must be as checked in: `LA_BLESS=1 cargo test` writes it.
fn generated(path: &str, text: &str) {
    if std::env::var_os("LA_BLESS").is_some() {
        std::fs::write(Path::new(ROOT).join(path), text).unwrap();
    }
    // A Windows checkout may end its lines with CR LF.
    assert!(read(path).replace("\r\n", "\n") == text, "{path} is not what the parameter table makes: run LA_BLESS=1 cargo test");
}

/// Parameters bound to the 4-partial structure overview widget (`widgets/la-structure.slint`).
fn overview_widget_params() -> Vec<Value> {
    [
        Section::Patch.id(g::KEY_MODE),
        Section::Patch.id(g::TONE_BALANCE),
        Section::Patch.id(g::REVERB_TYPE),
        Section::Patch.id(g::REVERB_BALANCE),
        Section::Patch.id(g::TOTAL_VOLUME),
        Section::Tone(0).id(t::STRUCTURE),
        Section::Tone(0).id(t::PARTIAL_MUTE),
        Section::Tone(0).id(t::PARTIAL_BALANCE),
        Section::Tone(0).id(t::CHORUS_BALANCE),
        Section::Partial(0, 0).id(p::LEVEL),
        Section::Partial(0, 0).id(p::CUTOFF),
        Section::Partial(0, 0).id(p::WAVEFORM),
        Section::Partial(0, 0).id(p::PCM_WAVE),
        Section::Partial(0, 1).id(p::LEVEL),
        Section::Partial(0, 1).id(p::CUTOFF),
        Section::Partial(0, 1).id(p::WAVEFORM),
        Section::Partial(0, 1).id(p::PCM_WAVE),
        Section::Tone(1).id(t::STRUCTURE),
        Section::Tone(1).id(t::PARTIAL_MUTE),
        Section::Tone(1).id(t::PARTIAL_BALANCE),
        Section::Tone(1).id(t::CHORUS_BALANCE),
        Section::Partial(1, 0).id(p::LEVEL),
        Section::Partial(1, 0).id(p::CUTOFF),
        Section::Partial(1, 0).id(p::WAVEFORM),
        Section::Partial(1, 0).id(p::PCM_WAVE),
        Section::Partial(1, 1).id(p::LEVEL),
        Section::Partial(1, 1).id(p::CUTOFF),
        Section::Partial(1, 1).id(p::WAVEFORM),
        Section::Partial(1, 1).id(p::PCM_WAVE),
    ]
    .into_iter()
    .map(|id| json!({ "id": id }))
    .collect()
}

/// Overview page with the interactive 4-partial LA structure widget and quick performance controls.
fn overview_page(compact: bool) -> Value {
    let widget = json!({
        "element": "widget",
        "label": "LA Structure",
        "source": "widgets/la-structure.slint",
        "component": "LaStructure",
        "api": 1,
        "parameters": overview_widget_params(),
        "fallback": { "element": "list", "label": "Upper Structure", "parameter": { "id": Section::Tone(0).id(t::STRUCTURE) } },
        "place": if compact { json!({ "x": 0, "y": 0, "w": 12, "h": 5 }) } else { json!({ "x": 0, "y": 0, "w": 16, "h": 6 }) }
    });
    let mut elements = vec![widget];
    if compact {
        elements.extend([
            json!({ "element": "list", "label": "Upper Struct", "parameter": { "id": Section::Tone(0).id(t::STRUCTURE) }, "place": { "x": 0, "y": 5, "w": 3, "h": 1 } }),
            json!({ "element": "list", "label": "Lower Struct", "parameter": { "id": Section::Tone(1).id(t::STRUCTURE) }, "place": { "x": 3, "y": 5, "w": 3, "h": 1 } }),
            json!({ "element": "slider", "label": "Tone Bal", "parameter": { "id": Section::Patch.id(g::TONE_BALANCE) }, "place": { "x": 6, "y": 5, "w": 3, "h": 1 } }),
            json!({ "element": "slider", "label": "Reverb Bal", "parameter": { "id": Section::Patch.id(g::REVERB_BALANCE) }, "place": { "x": 9, "y": 5, "w": 3, "h": 1 } }),
        ]);
    } else {
        elements.extend([
            json!({ "element": "list", "label": "Key Mode", "parameter": { "id": Section::Patch.id(g::KEY_MODE) }, "place": { "x": 0, "y": 6, "w": 2, "h": 2 } }),
            json!({ "element": "list", "label": "Upper Structure", "parameter": { "id": Section::Tone(0).id(t::STRUCTURE) }, "place": { "x": 2, "y": 6, "w": 2, "h": 2 } }),
            json!({ "element": "list", "label": "Lower Structure", "parameter": { "id": Section::Tone(1).id(t::STRUCTURE) }, "place": { "x": 4, "y": 6, "w": 2, "h": 2 } }),
            json!({ "element": "knob", "label": "Upper P1 Cutoff", "parameter": { "id": Section::Partial(0, 0).id(p::CUTOFF) }, "place": { "x": 6, "y": 6, "w": 2, "h": 2 } }),
            json!({ "element": "knob", "label": "Upper P2 Cutoff", "parameter": { "id": Section::Partial(0, 1).id(p::CUTOFF) }, "place": { "x": 8, "y": 6, "w": 2, "h": 2 } }),
            json!({ "element": "knob", "label": "Tone Balance", "parameter": { "id": Section::Patch.id(g::TONE_BALANCE) }, "place": { "x": 10, "y": 6, "w": 2, "h": 2 } }),
            json!({ "element": "knob", "label": "Reverb Balance", "parameter": { "id": Section::Patch.id(g::REVERB_BALANCE) }, "place": { "x": 12, "y": 6, "w": 2, "h": 2 } }),
            json!({ "element": "knob", "label": "Patch Volume", "parameter": { "id": Section::Patch.id(g::TOTAL_VOLUME) }, "place": { "x": 14, "y": 6, "w": 2, "h": 2 } }),
        ]);
    }
    json!({ "id": "overview", "title": "Overview", "elements": elements })
}

/// The pages of a section, its values split by block: each page's title, id and the values' places in its table.
fn pages(section: Section, id: &str, compact: bool) -> Vec<(&'static str, String, Vec<usize>)> {
    let parts: Vec<(&str, Vec<usize>)> = match (section, compact) {
        (Section::Patch, false) => vec![("Patch", (0..g::DIGITAL + 1).collect())],
        (Section::Patch, true) => vec![
            (
                "Main",
                vec![
                    g::KEY_MODE,
                    g::SPLIT_POINT,
                    g::PORTAMENTO,
                    g::PORTAMENTO_MODE,
                    g::PORTAMENTO_TIME,
                    g::HOLD_MODE,
                    g::UPPER_KEY_SHIFT,
                    g::LOWER_KEY_SHIFT,
                    g::UPPER_FINE_TUNE,
                    g::LOWER_FINE_TUNE,
                    g::BENDER_RANGE,
                    g::AFTERTOUCH_BEND,
                ],
            ),
            (
                "FX & Out",
                vec![
                    g::REVERB_TYPE,
                    g::REVERB_BALANCE,
                    g::TOTAL_VOLUME,
                    g::TONE_BALANCE,
                    g::CHASE,
                    g::CHASE_MODE,
                    g::CHASE_LEVEL,
                    g::CHASE_TIME,
                    g::LEVEL,
                    g::POLYPHONY,
                    g::DIGITAL,
                ],
            ),
        ],
        (Section::Tone(_), false) => vec![("Pitch & LFO", (0..t::LOW_FREQ).collect()), ("EQ, Chorus & Mix", (t::LOW_FREQ..t::PARTIAL_BALANCE + 1).collect())],
        (Section::Tone(_), true) => vec![
            ("Pitch", (0..t::LFO1_WAVE).collect()),
            ("LFO 1-3", (t::LFO1_WAVE..t::LOW_FREQ).collect()),
            ("EQ & Chorus", (t::LOW_FREQ..t::PARTIAL_BALANCE + 1).collect()),
        ],
        (Section::Partial(..), _) => {
            vec![("WG", (0..p::CUTOFF).collect()), ("TVF", (p::CUTOFF..p::LEVEL).collect()), ("TVA", (p::LEVEL..p::TVA_AFTERTOUCH + 1).collect())]
        }
    };
    parts
        .into_iter()
        .map(|(title, indices)| (title, format!("{id}-{}", title.split(' ').next().unwrap().trim_end_matches(',').to_lowercase()), indices))
        .collect()
}

/// A page of a section's values: full uses 2x2 cells on 16x8; compact uses 3x1 cells on 12x6 (4 per row) for 800x480.
fn page(section: Section, title: &str, id: &str, indices: Vec<usize>, compact: bool, with_picker: bool) -> Value {
    let mut elements = Vec::new();
    if with_picker {
        let place = if compact { json!({ "x": 0, "y": 0, "w": 6, "h": 1 }) } else { json!({ "x": 0, "y": 0, "w": 4, "h": 2 }) };
        elements.push(json!({ "element": "item-picker", "id": PICKER, "type": item::TYPE, "label": "PCM Bank", "none": "Oscairn",
                              "maxVersion": item::VERSION, "place": place }));
    }
    let mut cell = elements.len() * 2;
    let (per_row, cw, ch, max_cells) = if compact { (4, 3, 1, 24) } else { (8, 2, 2, 32) };
    for i in indices {
        let spec = section.table()[i];
        let kind = if (section == Section::Patch && i == g::POLYPHONY) || (matches!(section, Section::Partial(..)) && i == p::PCM_WAVE) {
            "stepper"
        } else if spec.labels.is_empty() {
            if compact {
                "slider"
            } else {
                "knob"
            }
        } else if spec.labels == ["Off", "On"] {
            "switch"
        } else {
            "list"
        };
        let label = match (section, i) {
            (Section::Patch, g::TOTAL_VOLUME) => "Patch Volume",
            (Section::Patch, g::LEVEL) => "Output Level",
            _ => spec.name,
        };
        let place = json!({ "x": cw * (cell % per_row), "y": ch * (cell / per_row), "w": cw, "h": ch });
        let mut el = json!({ "element": kind, "label": label, "parameter": { "id": section.id(i) }, "place": place });
        if section == Section::Patch {
            if matches!(i, g::CHASE_MODE | g::CHASE_LEVEL | g::CHASE_TIME) {
                el["visible"] = json!({ "parameter": { "id": Section::Patch.id(g::CHASE) }, "value": 1 });
            } else if matches!(i, g::PORTAMENTO_MODE | g::PORTAMENTO_TIME) {
                el["visible"] = json!({ "parameter": { "id": Section::Patch.id(g::PORTAMENTO) }, "value": 1 });
            }
        }
        elements.push(el);
        cell += 1;
    }
    assert!(cell <= max_cells, "{title} has {cell} cells, more than {max_cells}");
    json!({ "id": id, "title": title, "elements": elements })
}

/// The layout (version 2, RFC 0051): Overview (4-partial structure), Patch, and Upper/Lower tones with nested pages.
fn build_layout(compact: bool) -> String {
    let patch_page = if compact {
        let leaves: Vec<Value> =
            pages(Section::Patch, "patch", true).into_iter().enumerate().map(|(idx, (t, pid, r))| page(Section::Patch, t, &pid, r, true, idx == 0)).collect();
        json!({ "id": "patch", "title": "Patch", "pages": leaves })
    } else {
        page(Section::Patch, "Patch", "patch", (0..g::DIGITAL + 1).collect(), false, true)
    };
    let mut top = vec![overview_page(compact), patch_page];
    for (tone, name) in [(0, "Upper"), (1, "Lower")] {
        let id = name.to_lowercase();
        let mut kids = vec![];
        for (section, title, sid) in [
            (Section::Tone(tone), "Common", format!("{id}-common")),
            (Section::Partial(tone, 0), "Partial 1", format!("{id}-p1")),
            (Section::Partial(tone, 1), "Partial 2", format!("{id}-p2")),
        ] {
            let leaves: Vec<Value> = pages(section, &sid, compact).into_iter().map(|(t, pid, r)| page(section, t, &pid, r, compact, false)).collect();
            kids.push(json!({ "id": sid, "title": title, "pages": leaves }));
        }
        top.push(json!({ "id": id, "title": name, "pages": kids }));
    }
    let screen = if compact {
        json!({ "mode": "compact", "min": { "width": 480, "height": 270 }, "grid": { "columns": 12, "rows": 6 } })
    } else {
        json!({ "mode": "full", "min": { "width": 960, "height": 540 }, "grid": { "columns": 16, "rows": 8 } })
    };
    let doc = json!({ "format": "oscairn.layout", "version": 2, "screen": screen, "pages": top });
    serde_json::to_string_pretty(&doc).unwrap() + "\n"
}

/// Every leaf page under a page tree.
fn leaf_pages(page: &Value) -> Vec<&Value> {
    match page["pages"].as_array() {
        Some(kids) => kids.iter().flat_map(leaf_pages).collect(),
        None => vec![page],
    }
}

/// Every element of a page and the pages under it.
fn elements(page: &Value) -> Vec<&Value> {
    leaf_pages(page).into_iter().flat_map(|p| p["elements"].as_array().unwrap()).collect()
}

/// By the host's own reader, which is what refuses a layout at install.
#[test]
fn the_layout_passes_the_hosts_check_and_shows_every_parameter() {
    let text = build_layout(false);
    let compact_text = build_layout(true);
    generated("Layouts/la.json", &text);
    generated("Layouts/la-compact.json", &compact_text);

    let of = |p: &Param| oscairn_layout::Param { id: p.id, name: p.name.into(), module: p.module.into(), stepped: p.is_stepped(), ..Default::default() };
    let params: Vec<_> = La::PARAMS.iter().map(of).collect();
    oscairn_layout::check(text.as_bytes(), "la.json", &params).unwrap();
    oscairn_layout::check(compact_text.as_bytes(), "la-compact.json", &params).unwrap();
    let drawn = oscairn_layout::read(text.as_bytes(), "la.json", &params).unwrap();
    let compact_drawn = oscairn_layout::read(compact_text.as_bytes(), "la-compact.json", &params).unwrap();

    // Desktop 1280x800 picks full; FANTOM-07 800x480 picks compact.
    let pair = [drawn, compact_drawn];
    assert_eq!(oscairn_layout::pick(&pair, 1200.0, 680.0), Some(0));
    assert_eq!(oscairn_layout::pick(&pair, 760.0, 360.0), Some(1));

    // Widget files referenced by both layouts exist and fit within the 16 KiB per-file limit.
    let layouts_dir = Path::new(ROOT).join("Layouts");
    for rel in ["widgets/la-structure.slint", "widgets/parts.slint"] {
        let widget_path = oscairn_layout::widget_file(&layouts_dir, rel).unwrap();
        let widget_bytes = std::fs::read(&widget_path).unwrap();
        assert!(widget_bytes.len() <= 16_384, "{rel} is {} bytes", widget_bytes.len());
    }

    let mut ids: Vec<u64> = La::PARAMS.iter().map(|p| u64::from(p.id)).collect();
    ids.sort_unstable();
    for (name, src) in [("la.json", &text), ("la-compact.json", &compact_text)] {
        let layout: Value = serde_json::from_str(src).unwrap();
        let top = layout["pages"].as_array().unwrap();
        // Pages after Overview expose every parameter exactly once, with one PCM bank picker.
        let param_elements: Vec<&Value> = top[1..].iter().flat_map(elements).collect();
        let mut shown: Vec<u64> = param_elements.iter().filter_map(|e| e["parameter"]["id"].as_u64()).collect();
        shown.sort_unstable();
        assert_eq!(shown, ids, "{name}: each parameter once");
        assert_eq!(param_elements.iter().filter(|e| e["element"] == "item-picker").count(), 1, "{name}");

        let cols = layout["screen"]["grid"]["columns"].as_u64().unwrap();
        let rows = layout["screen"]["grid"]["rows"].as_u64().unwrap();
        for leaf in top.iter().flat_map(leaf_pages) {
            let places: Vec<[u64; 4]> =
                leaf["elements"].as_array().unwrap().iter().map(|e| ["x", "y", "w", "h"].map(|k| e["place"][k].as_u64().unwrap())).collect();
            for (i, a) in places.iter().enumerate() {
                assert!(a[0] + a[2] <= cols && a[1] + a[3] <= rows, "{name} {}: {a:?} exceeds {cols}x{rows}", leaf["title"]);
                for b in &places[..i] {
                    let apart = |k: usize| a[k] + a[k + 2] <= b[k] || b[k] + b[k + 2] <= a[k];
                    assert!(apart(0) || apart(1), "{name} {}: {a:?} and {b:?} overlap", leaf["title"]);
                }
            }
        }
    }
}

/// Every parameter, documented from the table itself.
fn parameter_docs() -> String {
    let mut s = String::from(
        "# Parameters\n\nEvery value of a patch is a parameter. Values are kept as the D-50 shows them, so a byte of a D-50 SysEx block is the \
         value less its minimum; the last column is that byte's offset in its block (see [the importer](overview.md#importing-d-50-patches)). \
         The ids are permanent: a saved state and an automation lane name the parameters by them.\n\nThis file is made from the \
         engine's table (`crates/la-core/src/params.rs`) by `LA_BLESS=1 cargo test`, and a test checks it is up to date.\n",
    );
    for section in Section::ALL {
        let name = match section {
            Section::Patch => "Patch".to_owned(),
            Section::Tone(_) => format!("{} tone (common block)", section.prefix().trim_end()),
            Section::Partial(..) => format!("{} partial (partial block)", section.prefix().trim_end()),
        };
        s += &format!("\n## {name}\n\n| Id | Parameter | Values | Default | D-50 byte |\n| --- | --- | --- | --- | --- |\n");
        for (i, spec) in section.table().iter().enumerate() {
            let value = |v: f32| if spec.labels.is_empty() { format!("{v}") } else { spec.labels[(v - spec.min) as usize].to_owned() };
            let values = match spec.labels.len() {
                0 => format!("{} to {}{}", spec.min, spec.max, if spec.unit.is_empty() { String::new() } else { format!(" {}", spec.unit) }),
                1..=9 => spec.labels.join(", "),
                n => format!("{} … {} ({n})", spec.labels[0], spec.labels[n - 1]),
            };
            let byte = spec.at.map_or("—".to_owned(), |b| format!("0x{b:02X}"));
            s += &format!("| {} | {}{} | {values} | {} | {byte} |\n", section.id(i), section.prefix(), spec.name, value(spec.default));
        }
    }
    s
}

#[test]
fn the_parameter_docs_are_the_table() {
    generated("docs/parameters.md", &parameter_docs());
    let docs = read("docs/parameters.md");
    for p in La::PARAMS {
        assert!(docs.contains(&format!("| {} | {} |", p.id, p.name)), "{} is documented", p.name);
    }
}

#[test]
fn the_item_type_is_the_one_the_plugin_reads() {
    let t: Value = serde_json::from_str(&read("Types/org.oscairn.la/model.json")).unwrap();
    assert_eq!((&t["id"], &t["recognize"]["format"]), (&json!(item::TYPE), &json!(item::TYPE)));
    assert_eq!(t["folder"], "Items/org.oscairn.la.model");
    assert_eq!(t["recognize"]["folder"], ".ola-model");
}

/// The example is what a reader copies: it must read, and every field it has must be in the field table.
#[test]
fn the_documented_bank_reads_and_its_fields_are_documented() {
    let text = read("docs/models.md");
    let example = text.split("```json").nth(1).unwrap().split("```").next().unwrap();
    let doc = item::parse(example).unwrap();
    assert_eq!(doc.waves.len(), 3);
    for field in ["info.id", "info.name", "waves", "waves[].name", "waves[].waveform", "waves[].level"] {
        assert!(text.contains(&format!("| `{field}` |")), "{field} is documented");
    }
}

/// The built-in bank's waves, as the docs list them.
#[test]
fn the_built_in_waves_are_documented() {
    let text = read("docs/models.md");
    for (i, name) in oscairn_la_core::Bank::built_in_names().enumerate() {
        assert!(text.contains(&format!("| {} | {name} |", i + 1)), "wave {} {name}", i + 1);
    }
}

/// Encodes mono 48 kHz 16-bit PCM into verbatim 256-sample FLAC blocks for synthetic `.osp` test fixtures.
fn encode_verbatim_flac(pcm: &[i16]) -> (Vec<u8>, Vec<u32>) {
    use samplepack::flac;
    let mut data = Vec::new();
    let mut table = vec![0u32];
    for (idx, chunk) in pcm.chunks(256).enumerate() {
        let mut frame = vec![0xFF, 0xF8, (8 << 4) | 10, 4 << 1];
        let mut num = [0u8; 7];
        let nlen = flac::coded_number(idx as u32, &mut num);
        frame.extend_from_slice(&num[..nlen]);
        frame.push(flac::crc8(&frame));
        frame.push(0x02);
        for &s in chunk {
            frame.extend_from_slice(&s.to_be_bytes());
        }
        let crc = flac::crc16(&frame);
        frame.extend_from_slice(&crc.to_be_bytes());
        data.extend_from_slice(&frame);
        table.push(data.len() as u32);
    }
    (data, table)
}

fn write_synthetic_pack(path: &Path, samples: &[Vec<i16>]) -> Vec<[u8; 32]> {
    use samplepack::pack::{self, IndexEntry, RecordParams, VerifyScratch, PAGE};
    let mut file = vec![0u8; PAGE];
    pack::write_pack_header(&mut file).unwrap();
    let mut vs = VerifyScratch::new();
    let mut entries = Vec::new();
    let mut ids = Vec::new();
    for pcm in samples {
        let (frame_data, table) = encode_verbatim_flac(pcm);
        let p = RecordParams {
            channels: 1,
            rate: 48_000,
            block_size: 256,
            frames: pcm.len() as u32,
            window: 0,
            credit: "synthetic test",
            frame_data: &frame_data,
            table: &table,
        };
        let len = pack::record_len(&p).unwrap();
        let offset = file.len() as u64;
        let mut rec = vec![0u8; len];
        let info = pack::write_record(&p, &mut vs, &mut rec).unwrap();
        file.extend_from_slice(&rec);
        entries.push(IndexEntry { id: info.id, offset, length: len as u64, preload: PAGE as u64 });
        ids.push(info.id);
    }
    let tlen = pack::trailer_len(entries.len()).unwrap();
    let toff = file.len() as u64;
    let mut trailer = vec![0u8; tlen];
    pack::write_trailer(&entries, toff, &mut trailer).unwrap();
    file.extend_from_slice(&trailer);
    std::fs::write(path, &file).unwrap();
    ids
}

fn write_synthetic_waveform(path: &Path, ids: &[[u8; 32]]) -> [u8; 32] {
    use samplepack::waveform::{self, KeyBank, Waveform};
    let banks = [
        KeyBank { key_lo: 21, key_hi: 108, vel_lo: 1, vel_hi: 63, root: 69, sample: 0, ..Default::default() },
        KeyBank { key_lo: 21, key_hi: 108, vel_lo: 64, vel_hi: 127, root: 69, sample: 1, ..Default::default() },
    ];
    let len = waveform::file_len(&banks, ids).unwrap();
    let mut buf = vec![0u8; len];
    waveform::build(&banks, ids, &mut buf).unwrap();
    let wf_id = Waveform::parse(&buf).unwrap().id();
    std::fs::write(path, &buf).unwrap();
    wf_id
}

/// A D-50 dump of one patch in the edit buffer, its values those of `values` by parameter id, and its name.
fn dump(values: &[(u32, f32)], name: &[u8]) -> Vec<u8> {
    let mut bytes = [0u8; 448];
    for section in Section::ALL {
        let block = match section {
            Section::Partial(tone, k) => 192 * tone + 64 * k,
            Section::Tone(tone) => 192 * tone + 128,
            Section::Patch => 384,
        };
        for (i, spec) in section.table().iter().enumerate() {
            let value = values.iter().find(|v| v.0 == section.id(i)).map_or(spec.default, |v| v.1);
            if let Some(at) = spec.at {
                bytes[block + usize::from(at)] = (value - spec.min) as u8;
            }
        }
    }
    bytes[384..384 + name.len()].copy_from_slice(name);
    let mut out = Vec::new();
    for (n, chunk) in bytes.chunks(256).enumerate() {
        let at = n * 256;
        let mut body = vec![0, (at >> 7) as u8, (at & 0x7f) as u8];
        body.extend_from_slice(chunk);
        let sum = (128 - body.iter().map(|&b| u32::from(b)).sum::<u32>() % 128) % 128;
        out.extend([0xf0, 0x41, 0x10, 0x14, 0x12]);
        out.extend(body);
        out.extend([sum as u8, 0xf7]);
    }
    out
}

#[test]
fn a_syx_dump_becomes_states_the_plugin_opens() {
    let dir = std::env::temp_dir().join(format!("oscairn-la-{}-syx", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let set = [(g::KEY_MODE as u32 + 1, 1.0), (Section::Tone(1).id(t::STRUCTURE), 6.0), (Section::Partial(1, 1).id(p::PCM_WAVE), 17.0)];
    // "Pad 1": P a d space 1, in the D-50's characters.
    std::fs::write(dir.join("in.syx"), dump(&set, &[16, 27, 30, 0, 53])).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_la-syx")).arg(dir.join("in.syx")).arg(dir.join("out")).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let state = std::fs::read(dir.join("out/00 Pad 1.state")).unwrap();
    let mut h = harness();
    assert!(h.load(&state));
    let bytes = h.save().unwrap();
    let saved = oscairn_plugin::read_state(&bytes).unwrap().unwrap();
    for (id, value) in set {
        assert_eq!(saved.values.iter().find(|v| v.0 == id).unwrap().1, f64::from(value));
    }
    assert!(loud(&play(&mut h, &[note()], 20)));
    std::fs::write(dir.join("text.syx"), "not a dump").unwrap();
    let bad = std::process::Command::new(env!("CARGO_BIN_EXE_la-syx")).arg(dir.join("text.syx")).arg(dir.join("x")).output().unwrap();
    assert!(!bad.status.success() && String::from_utf8_lossy(&bad.stderr).contains("no whole D-50 patch"));
}
