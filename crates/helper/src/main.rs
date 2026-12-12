//! `spacewise-helper.exe`: see the library.

#![deny(unsafe_code)]
#![windows_subsystem = "windows"]

use std::process::ExitCode;

use spacewise_helper::{ffi, launch, serve};

fn main() -> ExitCode {
    // First instruction (REQ-059): only System32 serves DLLs. The folder of the helper belongs
    // to the user, so it never does.
    if ffi::process::harden_dll_search().is_err() {
        return ExitCode::from(10);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(args) = launch::parse_args(&args) else {
        return ExitCode::from(2);
    };
    if !ffi::process::is_elevated() {
        return ExitCode::from(3);
    }
    let Ok(pipe) = launch::connect(&args) else {
        return ExitCode::from(4);
    };
    match serve::serve(&pipe, &serve::SystemWork, serve::IDLE, args.scope) {
        serve::End::Refused => ExitCode::from(5),
        _ => ExitCode::SUCCESS,
    }
}
