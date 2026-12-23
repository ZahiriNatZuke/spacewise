//! Spacewise desktop app: translates commands and events between the UI and the crates.

#![deny(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod appearance;
mod cleanup;
mod cloud;
mod data_dir;
mod ffi;
mod helper_client;
mod ipc;
mod logging;
mod native_confirm;
mod placement;
mod platform;
mod portable_update;
mod reports;
mod rule_texts;
mod scheduled_ipc;
mod settings;
mod shell_open;
mod single_instance;
mod state;
mod updater;
mod updater_ipc;
mod webview2;
mod window;

use std::sync::Arc;

use tauri::Manager;

use platform::SystemPlatform;
use spacewise_cleaner::language::Language;
use state::AppState;

/// Title of the native error boxes shown when the app cannot start.
const ERROR_TITLE: &str = "Spacewise";

/// The text of a start-up error in the language of the settings when they can be read, else in the
/// one of the system: the app has not started, so nothing else says which one the user chose.
fn startup_text(key: &str, params: &[(&str, &str)]) -> String {
    let language = data_dir::DataDir::resolve().map_or_else(
        |_| Language::system(),
        |dir| Language::from_settings_or_system(&dir.settings_file()),
    );
    spacewise_cleaner::texts::text(language, key, params)
}

/// Shows `text` and exits. `reason` is a fixed text of the program for the crash report; with
/// `None` (no WebView2 is not a fatal error of the app) nothing is recorded.
#[track_caller]
fn fail_to_start(text: &str, reason: Option<&'static str>) -> ! {
    if let (Some(reason), Some(recorder)) = (reason, reports::service::global()) {
        let at = std::panic::Location::caller();
        recorder.record_startup(at.file(), at.line(), reason);
    }
    ffi::error_box(ERROR_TITLE, text);
    std::process::exit(1);
}

fn main() {
    // First instruction (REQ-059): nothing may load a DLL from the current directory.
    // Only System32 first: the folder of the .exe joins the search only if this is the registered
    // installation, because a portable copy can sit in any folder, e.g. Downloads (REQ-079).
    let hardening = ffi::harden_dll_search(false).and_then(|()| {
        if data_dir::process_is_installed() {
            ffi::harden_dll_search(true)
        } else {
            Ok(())
        }
    });
    if let Err(error) = hardening {
        fail_to_start(
            &startup_text("startup.dll_hardening", &[("error", &error.to_string())]),
            // Too early for a report: the data folder is not known yet.
            None,
        );
    }
    // A portable update staged in `update\` replaces the executables before anything else runs
    // (REQ-101); a failure keeps the current ones.
    portable_update::apply_at_start();
    // Explicit AppUserModelID, the one of the Start menu shortcut, before any window exists.
    #[cfg(windows)]
    if let Err(e) = ffi::taskbar_icon::set_process_app_user_model_id() {
        eprintln!("AppUserModelID: {e}");
    }
    if webview2::installed_version().is_none() {
        fail_to_start(&startup_text("startup.webview2_missing", &[]), None);
    }
    let result = tauri::Builder::default()
        // The single-instance plugin goes first: a second copy only focuses the first one.
        .plugin(single_instance::plugin())
        // Updates (REQ-046): the request is made by Rust; the capability gives the UI no plugin command.
        .plugin(updater::updater_plugin())
        .plugin(updater::process_plugin())
        .invoke_handler(tauri::generate_handler![
            ipc::commands::list_drives,
            ipc::commands::start_scan,
            ipc::commands::start_cloud_scan,
            ipc::commands::cancel_scan,
            ipc::commands::get_node,
            ipc::commands::get_recommendations,
            ipc::commands::get_cleaned_since,
            ipc::commands::list_saved_scans,
            ipc::commands::load_saved_scan,
            ipc::commands::get_saved_scans_size,
            ipc::commands::delete_saved_scans,
            ipc::commands::get_settings,
            ipc::commands::set_settings,
            ipc::commands::delete_local_data,
            ipc::commands::build_preview,
            ipc::commands::get_plan_files,
            ipc::commands::dry_run,
            ipc::commands::run_cleanup,
            ipc::commands::cancel_cleanup,
            ipc::commands::confirm_unknown_tool,
            ipc::commands::list_approved_tools,
            ipc::commands::revoke_approved_tool,
            ipc::commands::get_recycle_bin,
            ipc::commands::empty_recycle_bin,
            ipc::commands::get_oplog,
            ipc::commands::export_oplog,
            ipc::commands::pick_marker_folder,
            ipc::commands::get_cleanup_busy,
            ipc::commands::open_settings,
            ipc::commands::open_releases_page,
            ipc::commands::open_recycle_bin,
            ipc::commands::open_cloud_storage,
            ipc::commands::open_in_explorer,
            ipc::commands::app_ready,
            ipc::commands::splash_painted,
            scheduled_ipc::get_stale_tasks,
            ipc::commands::get_cloud_storage,
            ipc::commands::get_free_up,
            ipc::commands::run_free_up,
            scheduled_ipc::list_scheduled,
            scheduled_ipc::create_scheduled,
            scheduled_ipc::update_scheduled,
            scheduled_ipc::delete_scheduled,
            scheduled_ipc::get_scheduled_result,
            scheduled_ipc::mark_scheduled_result_seen,
            updater_ipc::check_for_update,
            updater_ipc::install_update,
            ipc::commands::get_scan_history,
            ipc::commands::get_expert_mode,
            ipc::commands::set_expert_mode,
            ipc::commands::expert_recycle,
            ipc::commands::find_duplicates,
            ipc::commands::cancel_duplicates,
            ipc::commands::recycle_duplicates,
            ipc::commands::elevation_available,
            ipc::commands::elevation_status,
            ipc::commands::run_elevated_rules,
            ipc::commands::start_scan_elevated,
            ipc::commands::get_appearance,
            ipc::commands::get_about,
            ipc::commands::open_link,
            ipc::commands::get_crash_reports,
            ipc::commands::answer_crash_reports,
            ipc::commands::set_crash_permission,
            ipc::commands::record_ui_crash,
        ])
        .on_window_event(appearance::on_window_event)
        .setup(|app| {
            // After the plugin has had its say: only the first instance touches the data folder.
            // A setup error would end in a panic with no message: show it and exit here instead.
            let state = AppState::init(Arc::new(SystemPlatform)).unwrap_or_else(|error| {
                fail_to_start(
                    &startup_text("startup.data_folder", &[("error", &error.to_string())]),
                    Some("data folder unusable"),
                )
            });
            // From here a panic or a failed start leaves a report (a folder that cannot be
            // used above never gets one).
            reports::install_panic_hook(&state.reports.recorder);
            let plan = state.reports.resume_at_start(&state);
            // REQ-070: a task that points at an old CLI is rewritten; a failure is only logged.
            // Off the main thread so a slow Task Scheduler never delays the window.
            // Only the installed build rewrites tasks: the portable one points at its own CLI
            // and only warns about tasks whose CLI moved (REQ-100).
            let installed_cli = (state.data_dir.mode() != data_dir::DataMode::Portable)
                .then(|| state.cli_path.clone())
                .flatten();
            let (scheduler, cli) = (Arc::clone(&state.scheduler), installed_cli);
            let tasks = scheduled_ipc::store(&state);
            std::thread::spawn(move || {
                scheduled_ipc::correct_at_startup(scheduler.as_ref(), cli.as_deref(), &tasks);
            });
            // Before the window exists, so WebView2 has nothing locked yet (REQ-049).
            state.data_dir.finish_pending_webview_cleanup();
            let webview_data = state.data_dir.webview_data_dir();
            let look = appearance::current(&state);
            let material = look.material;
            app.manage(state);
            app.manage(window::PlacementForgotten::default());
            app.manage(appearance::LastSent(std::sync::Mutex::new(Some(look))));
            window::create_main_window(app, webview_data, material)?;
            appearance::spawn_watcher(app.handle().clone());
            ipc::commands::run_plan(app.handle(), plan);
            ipc::commands::spawn_crash_watcher(app.handle().clone());
            Ok(())
        })
        .run(tauri::generate_context!());
    if let Err(error) = result {
        fail_to_start(
            &startup_text("startup.failed", &[("error", &error.to_string())]),
            Some("the app failed to run"),
        );
    }
}
