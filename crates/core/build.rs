//! Turns the app's `icons.json` into Rust tables, so that nothing is parsed when the program starts.

use std::path::PathBuf;
use std::{env, fs};

fn main() {
    use std::fmt::Write as _;

    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let source = manifest.join("../../assets/icons.json");
    println!("cargo:rerun-if-changed={}", source.display());
    println!("cargo:rerun-if-changed=build.rs");
    let text = fs::read_to_string(&source).expect("assets/icons.json");
    // Name to path and search words, in file order.
    let icons: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&text).expect("assets/icons.json is JSON");
    let mut out = String::from("static ALL: &[Icon] = &[\n");
    for (name, v) in &icons {
        let path = v[0].as_str().expect("an icon has a path");
        let words = v[1].as_str().expect("an icon has search words");
        let _ = writeln!(
            out,
            "Icon {{ name: {name:?}, path: {path:?}, words: {words:?} }},"
        );
    }
    out.push_str("];\n/// Places in ALL, sorted by name.\nstatic BY_NAME: &[u16] = &[\n");
    let mut by_name: Vec<(&String, usize)> = icons.keys().zip(0..).collect();
    by_name.sort();
    for (_, i) in by_name {
        let _ = write!(out, "{i},");
    }
    out.push_str("\n];\n");
    let dir = PathBuf::from(env::var_os("OUT_DIR").expect("set by cargo"));
    fs::write(dir.join("icons.rs"), out).expect("writing the icon table");
}
