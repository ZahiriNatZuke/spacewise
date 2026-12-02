#![forbid(unsafe_code)]

/// Own commands, as in `src/ipc/commands.rs` (`COMMAND_NAMES`; a test keeps both in step).
const COMMANDS: &[&str] = &[
    "list_drives",
    "start_scan",
    "cancel_scan",
    "get_node",
    "get_recommendations",
    "get_settings",
    "set_settings",
    "delete_local_data",
];

fn main() {
    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("app.manifest"));
    // With an app manifest the commands need an explicit permission in a capability: nothing is
    // allowed by default (REQ-057).
    let attrs = tauri_build::Attributes::new()
        .windows_attributes(windows)
        .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS));
    if let Err(error) = tauri_build::try_build(attrs) {
        eprintln!("tauri build failed: {error:#}");
        std::process::exit(1);
    }
}
