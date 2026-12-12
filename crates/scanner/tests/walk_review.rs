//! Source review checks of REQ-002 and REQ-061 over this crate.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Production part of a file: everything before its `#[cfg(test)]` module.
fn production(p: &Path) -> String {
    let s = fs::read_to_string(p).unwrap();
    s.split("#[cfg(test)]")
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn crate_sources() -> Vec<PathBuf> {
    let mut v = Vec::new();
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut v);
    assert!(v.len() > 5);
    v
}

#[test]
fn no_data_access_rights_are_requested() {
    for p in crate_sources() {
        let code = production(&p);
        for banned in ["GENERIC_READ", "FILE_READ_DATA", "GENERIC_ALL", "ReadFile"] {
            // The journal and the MFT index are read from the volume handle, which only opens
            // elevated and only as `\\.\X:` (REQ-094): one definition and one use.
            if banned == "GENERIC_READ" && p.ends_with(r"ffi\volume.rs") {
                assert_eq!(code.matches(banned).count(), 2, "{}", p.display());
                assert!(
                    code.contains(
                        r#"open(&format!(r"\\.\{}:", checked(letter)?), GENERIC_READ, 0)"#
                    )
                );
                continue;
            }
            assert!(!code.contains(banned), "{banned} in {}", p.display());
        }
    }
}

#[test]
fn no_unwrap_or_expect_in_production_code() {
    for p in crate_sources() {
        let code = production(&p);
        assert!(!code.contains(".unwrap()"), "unwrap in {}", p.display());
        assert!(!code.contains(".expect("), "expect in {}", p.display());
    }
}

#[test]
fn unsafe_only_inside_ffi_and_each_block_has_safety() {
    for p in crate_sources() {
        let in_ffi = p.components().any(|c| c.as_os_str() == "ffi");
        let code = production(&p);
        if !in_ffi {
            assert!(
                !code.contains("unsafe"),
                "unsafe outside ffi: {}",
                p.display()
            );
            continue;
        }
        let lines: Vec<&str> = code.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            if l.contains("unsafe {") {
                let window = &lines[i.saturating_sub(6)..i];
                assert!(
                    window.iter().any(|w| w.contains("SAFETY")),
                    "unsafe block without SAFETY at {}:{}",
                    p.display(),
                    i + 1
                );
            }
        }
    }
}
