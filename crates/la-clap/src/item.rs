// SPDX-License-Identifier: AGPL-3.0-or-later
//! PCM bank items (RFC 0052): the document of an installed bank of waves, `docs/models.md`, and the `.owf` waveforms
//! and `.osp` samples it names. A file is outside input: its size, every field and every range are checked before the
//! engine sees a value.

use oscairn_la_core::{Bank, Region, Wave};
use oscairn_sample_io::pack::{Decoder, Found, Pack};
use oscairn_sample_playback::SampleView;
use samplepack::waveform::{Waveform, MAX_BYTES as MAX_WAVEFORM_BYTES};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};

/// The item type, and its document's `format`.
pub const TYPE: &str = "org.oscairn.la.model";
/// The newest document version this build reads.
pub const VERSION: u32 = 1;
const MAX_BYTES: u64 = 64 * 1024;
/// The most waves a bank has: the most a WG PCM Wave value names.
pub const MAX_WAVES: usize = 128;
/// The most decoded PCM a bank holds in memory (256 MiB).
const MAX_SAMPLE_BYTES: u64 = 256 << 20;

/// A waveform as a bank names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WaveformRef {
    /// Its content id, and the id as text.
    Id([u8; 32], String),
    /// A `.owf` file beside the document.
    Local(String),
}

/// A wave of a bank's document.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveSpec {
    pub name: String,
    pub waveform: WaveformRef,
    pub level: f32,
}

/// A bank document, read and checked, before its waves are loaded.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub id: String,
    pub waves: Vec<WaveSpec>,
}

/// A waveform or sample the bank needs, for `oscairn.asset-dependencies`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetDep {
    pub path: String,
    pub sha256: String,
}

/// Finds content-addressed waveforms and samples through the host (`oscairn.assets/draft-5`).
pub trait SampleResolver {
    fn resolve_waveform(&self, hex_id: &str) -> Option<PathBuf>;
    fn resolve_sample(&self, hex_id: &str, raw_id: &[u8; 32]) -> Result<Option<Found>, String>;
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    format: String,
    version: u32,
    info: Info,
    waves: Vec<RawWave>,
}

/// The host's block: only what the plugin needs is read.
#[derive(Deserialize)]
struct Info {
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawWave {
    name: String,
    waveform: String,
    level: Option<f32>,
}

fn parse_hex_id(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let nibble = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    };
    let bytes = s.as_bytes();
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = (nibble(bytes[2 * i])? << 4) | nibble(bytes[2 * i + 1])?;
    }
    Some(out)
}

fn hex(id: &[u8; 32]) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

fn waveform_ref(s: &str) -> Result<WaveformRef, String> {
    if let Some(raw) = parse_hex_id(s) {
        return Ok(WaveformRef::Id(raw, s.to_ascii_lowercase()));
    }
    if s.is_empty()
        || s.len() > 256
        || s.starts_with('/')
        || s.contains('\\')
        || s.chars().any(char::is_control)
        || s.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..")
        || !s.ends_with(".owf")
    {
        return Err(format!("waves.waveform: {s:?} is neither a 64-hex waveform id nor a relative .owf path"));
    }
    Ok(WaveformRef::Local(s.to_owned()))
}

/// Reads a bank document.
pub fn parse(text: &str) -> Result<Document, String> {
    // The format and version first: a newer document may have fields this build does not know.
    let head: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if head["format"] != TYPE {
        return Err(format!("not an LA PCM bank (its format is not {TYPE})"));
    }
    if head["version"] != VERSION {
        return Err(format!("version {} is not one this plugin reads ({VERSION})", head["version"]));
    }
    let d: Raw = serde_json::from_str(text).map_err(|e| e.to_string())?;
    debug_assert!(d.format == TYPE && d.version == VERSION);
    if d.info.id.is_empty() || d.info.id.len() > 64 {
        return Err("info.id is not 1 to 64 bytes".into());
    }
    if d.waves.is_empty() || d.waves.len() > MAX_WAVES {
        return Err(format!("waves has {} entries: 1 to {MAX_WAVES}", d.waves.len()));
    }
    let mut waves = Vec::with_capacity(d.waves.len());
    for w in d.waves {
        if w.name.is_empty() || w.name.len() > 32 {
            return Err(format!("waves.name {:?} is not 1 to 32 bytes", w.name));
        }
        let level = w.level.unwrap_or(1.0);
        if !(0.0..=4.0).contains(&level) {
            return Err(format!("waves.level is {level}: 0 to 4"));
        }
        waves.push(WaveSpec { name: w.name, waveform: waveform_ref(&w.waveform)?, level });
    }
    Ok(Document { id: d.info.id, waves })
}

fn read_text(path: &Path) -> Result<String, String> {
    let fail = |e: String| format!("{}: {e}", path.display());
    let kind = std::fs::symlink_metadata(path).map_err(|e| fail(e.to_string()))?;
    if !kind.is_file() {
        return Err(fail("not a plain file".into()));
    }
    let mut text = String::new();
    std::fs::File::open(path).and_then(|f| f.take(MAX_BYTES + 1).read_to_string(&mut text)).map_err(|e| fail(e.to_string()))?;
    if text.len() as u64 > MAX_BYTES {
        return Err(fail(format!("larger than {MAX_BYTES} bytes")));
    }
    Ok(text)
}

/// Reads an installed item, which must have the id the host gave, and loads its waves.
pub fn load(path: &Path, id: &str, resolver: &dyn SampleResolver) -> Result<(Bank, Vec<AssetDep>), String> {
    let fail = |e: String| format!("{}: {e}", path.display());
    let doc = parse(&read_text(path)?).map_err(fail)?;
    if doc.id != id {
        return Err(fail(format!("its id is {}, not {id}", doc.id)));
    }
    load_waves(&doc, path.parent().unwrap_or_else(|| Path::new(".")), resolver).map_err(fail)
}

/// The `.osp` packs beside the document or in its `samples/` folder.
fn local_packs(dir: &Path) -> HashMap<[u8; 32], Found> {
    let mut found = HashMap::new();
    for folder in [dir.to_path_buf(), dir.join("samples")] {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.extension().and_then(|s| s.to_str()) == Some("osp")).collect();
        paths.sort();
        for path in paths {
            if let Ok(pack) = Pack::open(&path) {
                for (id, at) in pack.samples() {
                    found.entry(id).or_insert(at);
                }
            }
        }
    }
    found
}

fn load_waves(doc: &Document, dir: &Path, resolver: &dyn SampleResolver) -> Result<(Bank, Vec<AssetDep>), String> {
    let mut bank = Bank::default();
    let mut deps = Vec::new();
    let mut sample_ids: Vec<[u8; 32]> = Vec::new();
    let mut index: BTreeMap<[u8; 32], u16> = BTreeMap::new();
    for spec in &doc.waves {
        let (path, expected) = match &spec.waveform {
            WaveformRef::Id(raw, hex) => (resolver.resolve_waveform(hex).unwrap_or_else(|| dir.join(format!("{hex}.owf"))), Some(*raw)),
            WaveformRef::Local(rel) => (dir.join(rel), None),
        };
        let mut bytes = Vec::new();
        std::fs::File::open(&path)
            .and_then(|f| f.take(MAX_WAVEFORM_BYTES as u64 + 1).read_to_end(&mut bytes))
            .map_err(|e| format!("waveform {}: {e}", path.display()))?;
        let wf = Waveform::parse(&bytes).map_err(|e| format!("wave {:?}: not a waveform (samplepack status {})", spec.name, e.code()))?;
        if expected.is_some_and(|id| id != wf.id()) {
            return Err(format!("wave {:?}: the waveform's content does not match its id", spec.name));
        }
        let wf_hex = hex(&wf.id());
        if !deps.iter().any(|d: &AssetDep| d.sha256 == wf_hex) {
            deps.push(AssetDep { path: format!("waveform:{wf_hex}"), sha256: wf_hex });
        }
        let first = bank.regions.len();
        for i in 0..wf.banks() {
            let Some(k) = wf.bank(i) else { continue };
            let sid = *wf.samples().get(usize::from(k.sample)).ok_or_else(|| format!("wave {:?}: a region names no sample", spec.name))?;
            let sample = match index.get(&sid) {
                Some(&n) => n,
                None => {
                    let n = u16::try_from(sample_ids.len()).map_err(|_| "too many samples in the bank".to_owned())?;
                    index.insert(sid, n);
                    sample_ids.push(sid);
                    n
                }
            };
            bank.regions.push(Region {
                key_lo: k.key_lo,
                key_hi: k.key_hi,
                vel_lo: k.vel_lo,
                vel_hi: k.vel_hi,
                root: k.root,
                tune_cents: f32::from(k.transpose) * 100.0 + k.tune as f32,
                gain: 10f32.powf(k.level as f32 * 0.01 / 20.0) * spec.level,
                start: k.start,
                end: k.end,
                loop_start: k.loop_start,
                loop_end: k.loop_end,
                looped: k.loop_mode != 0,
                sample,
            });
        }
        let count = bank.regions.len() - first;
        if count == 0 {
            return Err(format!("wave {:?}: its waveform has no regions", spec.name));
        }
        let first = u32::try_from(first).map_err(|_| "too many regions in the bank".to_owned())?;
        let count = u32::try_from(count).map_err(|_| "too many regions in the bank".to_owned())?;
        bank.waves.push(Wave { name: spec.name.clone(), first, count });
    }
    let mut packs: Option<HashMap<[u8; 32], Found>> = None;
    let mut decoder = Decoder::new();
    let mut total = 0u64;
    for sid in &sample_ids {
        let hex = hex(sid);
        let found = match resolver.resolve_sample(&hex, sid)? {
            Some(f) => f,
            None => packs.get_or_insert_with(|| local_packs(dir)).remove(sid).ok_or_else(|| format!("sample {hex} is not installed"))?,
        };
        let record = found.check().map_err(|e| format!("sample {hex}: {e}"))?;
        let info = record.info();
        total += u64::from(info.frames) * u64::from(info.channels) * 2;
        if total > MAX_SAMPLE_BYTES {
            return Err(format!("the bank's samples need more than {} MiB", MAX_SAMPLE_BYTES >> 20));
        }
        let mut pcm = vec![0i16; info.frames as usize * info.channels as usize];
        record.read(0, &mut pcm, &mut decoder).map_err(|e| format!("sample {hex}: {e}"))?;
        bank.samples.push(SampleView::whole(&pcm, info.channels as u8, info.rate as f32).map_err(|e| format!("sample {hex}: {e}"))?);
        deps.push(AssetDep { path: format!("sample:{hex}"), sha256: hex });
    }
    Ok((bank, deps))
}
