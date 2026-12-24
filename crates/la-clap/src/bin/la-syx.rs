// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reads a Roland D-50 SysEx dump and writes a saved state of the plugin for each patch in it.
//!
//!     la-syx <dump.syx> <folder>
//!
//! Each state is `<number> <name>.state` (number 00 is the edit buffer, 01 to 64 the patches 1-1 to 8-8), with every
//! parameter the patch sets and the plugin's own at their defaults, and the built-in PCM bank.

use oscairn_la::La;
use oscairn_la_core::syx;
use oscairn_plugin::{write_state, Plugin};
use std::io::Read;
use std::path::Path;
use std::process::ExitCode;

/// More than a bank dump with its reverbs is not a D-50 dump.
const MAX_BYTES: u64 = 1 << 20;

fn run(dump: &Path, folder: &Path) -> Result<(), String> {
    let mut bytes = Vec::new();
    std::fs::File::open(dump).and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut bytes)).map_err(|e| format!("{}: {e}", dump.display()))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(format!("{}: larger than {MAX_BYTES} bytes", dump.display()));
    }
    let patches = syx::read(&bytes).map_err(|e| format!("{}: {e}", dump.display()))?;
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    for p in patches {
        // The plugin's parameters are in the patch's order.
        let values = La::PARAMS.iter().zip(p.patch.values).map(|(param, v)| (param.id, f64::from(v)));
        let state = write_state(La::STATE_VERSION, values, &[]);
        // The D-50's characters are letters, digits, '-' and space: all fit a file name.
        let name = if p.name.is_empty() { "Untitled" } else { &p.name };
        let path = folder.join(format!("{:02} {name}.state", p.number));
        std::fs::write(&path, state).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("{}", path.display());
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, dump, folder] = args.as_slice() else {
        eprintln!("usage: la-syx <dump.syx> <folder>");
        return ExitCode::from(2);
    };
    match run(Path::new(dump), Path::new(folder)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("la-syx: {e}");
            ExitCode::FAILURE
        }
    }
}
