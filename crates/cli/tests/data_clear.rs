//! REQ-030: `data clear` through the real binary. `LOCALAPPDATA` of every child is a folder of a
//! `TempDir`: the real data folder is never named. Being "installed" is faked with the
//! debug-only stand-in for `InstallLocation`.
#![cfg(all(windows, debug_assertions))]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::Path;
use std::process::{Command, Output};

use spacewise_testkit::tree::SyntheticTree;

fn cli(local_app_data: &Path, installed: bool, args: &[&str]) -> Output {
    let exe = Path::new(env!("CARGO_BIN_EXE_spacewise-cli"));
    let install_location = if installed {
        exe.parent().unwrap().as_os_str()
    } else {
        local_app_data.as_os_str()
    };
    Command::new(exe)
        .args(args)
        .env("LOCALAPPDATA", local_app_data)
        .env(
            spacewise_cleaner::data_dir::TEST_INSTALL_LOCATION_VAR,
            install_location,
        )
        .output()
        .expect("binary runs")
}

#[test]
fn data_clear_needs_yes_and_the_installed_copy() {
    let t = SyntheticTree::new().unwrap();
    let file = t.file(r"Spacewise\settings.json", b"{}").unwrap();

    assert_eq!(
        cli(t.root(), true, &["data", "clear"]).status.code(),
        Some(2)
    );
    assert!(file.exists());

    let portable = cli(t.root(), false, &["data", "clear", "--yes"]);
    assert_eq!(portable.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&portable.stderr).contains("portable"));
    assert!(file.exists());

    let done = cli(t.root(), true, &["data", "clear", "--yes"]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    assert!(!file.exists());
    let root = t.root().join("Spacewise");
    assert_eq!(
        std::fs::read_dir(root).unwrap().count(),
        0,
        "not even a log"
    );
}
