#![forbid(unsafe_code)]

/// Own commands, as in `src/ipc/commands.rs` (`COMMAND_NAMES`; a test keeps both in step).
const COMMANDS: &[&str] = &[
    "list_drives",
    "start_scan",
    "start_cloud_scan",
    "cancel_scan",
    "get_node",
    "get_recommendations",
    "get_cleaned_since",
    "list_saved_scans",
    "load_saved_scan",
    "get_saved_scans_size",
    "delete_saved_scans",
    "get_settings",
    "set_settings",
    "delete_local_data",
    "build_preview",
    "get_plan_files",
    "dry_run",
    "run_cleanup",
    "cancel_cleanup",
    "confirm_unknown_tool",
    "list_approved_tools",
    "revoke_approved_tool",
    "get_recycle_bin",
    "empty_recycle_bin",
    "get_oplog",
    "export_oplog",
    "pick_marker_folder",
    "get_cleanup_busy",
    "open_settings",
    "open_releases_page",
    "open_recycle_bin",
    "open_cloud_storage",
    "open_in_explorer",
    "app_ready",
    "splash_painted",
    "get_cloud_storage",
    "get_free_up",
    "run_free_up",
    "get_stale_tasks",
    "list_scheduled",
    "create_scheduled",
    "update_scheduled",
    "delete_scheduled",
    "get_scheduled_result",
    "mark_scheduled_result_seen",
    "check_for_update",
    "install_update",
    "get_scan_history",
    "get_expert_mode",
    "set_expert_mode",
    "expert_recycle",
    "find_duplicates",
    "cancel_duplicates",
    "recycle_duplicates",
    "elevation_available",
    "elevation_status",
    "run_elevated_rules",
    "start_scan_elevated",
    "get_appearance",
    "get_about",
    "open_link",
    "get_crash_reports",
    "answer_crash_reports",
    "set_crash_permission",
    "record_ui_crash",
];

fn main() {
    // Delay-loaded imports of the app binary (REQ-059): DLLs that are not KnownDLLs are resolved
    // only when first used, from System32. Only the DLLs this binary really imports (see
    // `dumpbin /imports`); `/DEPENDENTLOADFLAG:0x800` is in `.cargo/config.toml`.
    println!("cargo:rustc-link-arg-bin=spacewise-app=delayimp.lib");
    for dll in [
        "dwmapi", "msimg32", "bcrypt", "crypt32", "wintrust", "userenv", "virtdisk",
    ] {
        println!("cargo:rustc-link-arg-bin=spacewise-app=/DELAYLOAD:{dll}.dll");
    }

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
