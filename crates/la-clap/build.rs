// SPDX-License-Identifier: AGPL-3.0-or-later
//! Writes the plugin's parameter table from the engine's: one parameter for each value of a patch, in the order of
//! `Patch::values`, so the plugin's index `i` is the patch's value `i`.

use oscairn_la_core::params::{Section, COUNT};
use std::fmt::Write;

fn main() {
    let mut sections = Section::ALL;
    sections.sort_by_key(|s| s.start());
    let mut out = String::from("&[\n");
    for s in sections {
        let page = match s {
            Section::Patch => "Patch".to_owned(),
            _ => s.prefix().trim_end().to_owned(),
        };
        for (i, spec) in s.table().iter().enumerate() {
            let name = format!("{}{}", s.prefix(), spec.name);
            // A partial's values are grouped by their block: WG, TVF or TVA.
            let module = match s {
                Section::Partial(..) => format!("{page}/{}", spec.name.split(' ').next().unwrap_or_default()),
                Section::Tone(_) => format!("{page}/Common"),
                Section::Patch => page.clone(),
            };
            let f = |x: f32| format!("{:?}", f64::from(x));
            write!(out, "    Param::new({}, {name:?}, {}, {}, {}).module({module:?})", s.id(i), f(spec.min), f(spec.max), f(spec.default)).unwrap();
            if spec.stepped {
                out.push_str(".stepped()");
            }
            if !spec.labels.is_empty() {
                write!(out, ".labels(&{:?})", spec.labels).unwrap();
            }
            if !spec.unit.is_empty() {
                write!(out, ".unit({:?})", spec.unit).unwrap();
            }
            if name == "Level" {
                out.push_str(".role(OSCAIRN_ROLE_LEVEL)");
            }
            out.push_str(",\n");
        }
    }
    out.push_str("]\n");
    assert_eq!(out.matches("Param::new").count(), COUNT);
    let path = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("params.rs");
    std::fs::write(path, out).unwrap();
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../la-core/src");
}
