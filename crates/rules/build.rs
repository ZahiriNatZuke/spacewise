//! Validates the embedded rules seed at build time (REQ-019): any invalid rule, or a seed
//! over the REQ-062 limits, fails the build naming the rule id. The logic lives in
//! `src/model.rs`, shared with the start-up loader.

#[allow(dead_code)]
#[path = "src/model.rs"]
mod model;

use std::path::Path;

const SEED: &str = "../../docs/rules/disk-rules-seed.json";

fn fail(message: &str) -> ! {
    eprintln!("error: embedded rules seed is invalid: {message}");
    std::process::exit(1);
}

fn main() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(SEED);
    println!("cargo:rerun-if-changed={}", path.display());
    println!("cargo:rerun-if-changed=src/model.rs");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => fail(&format!("cannot read {SEED}: {e}")),
    };
    match model::parse_seed(&text) {
        Err(reason) => fail(&reason),
        Ok(entries) => {
            for entry in entries {
                if let Err(rejected) = entry {
                    fail(&format!("rule `{}`: {}", rejected.id, rejected.reason));
                }
            }
        }
    }
}
