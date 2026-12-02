//! Spacewise desktop app: translates commands and events between the UI and the crates.

#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod data_dir;
mod ipc;
mod logging;
mod scheduled_ipc;
mod settings;
mod single_instance;
mod state;
mod updater;

fn main() {
    if let Err(error) = tauri::Builder::default().run(tauri::generate_context!()) {
        eprintln!("error while running the app: {error}");
        std::process::exit(1);
    }
}
