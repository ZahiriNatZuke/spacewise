//! Embeds `data/known-tools.json` (REQ-075, T40/T41): validates it and writes a compact form to
//! `OUT_DIR`. A broken or oversized table fails the build.

#[path = "build_support/known_tools.rs"]
mod known_tools;

use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default());
    let table = manifest.join("data").join("known-tools.json");
    println!("cargo:rerun-if-changed=data/known-tools.json");
    println!("cargo:rerun-if-changed=build_support/known_tools.rs");
    let json = match std::fs::read(&table) {
        Ok(j) => j,
        Err(e) => panic!("cannot read {}: {e}", table.display()),
    };
    let generated = match known_tools::generate(&json) {
        Ok(g) => g,
        Err(e) => panic!("{e}"),
    };
    if let Err(e) = std::fs::write(out.join("known_tools_hashes.bin"), &generated.hashes_bin) {
        panic!("cannot write the embedded hashes: {e}");
    }
    if let Err(e) = std::fs::write(out.join("known_tools.rs"), &generated.rust_src) {
        panic!("cannot write the embedded table: {e}");
    }
}
