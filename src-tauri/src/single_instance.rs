//! Single instance (REQ-064).
//!
//! When a second instance starts, the arguments it received are untrusted: they are discarded
//! without being read, parsed or logged, and the only effect is to bring the main window of the
//! first instance to the front. They are never interpreted as paths, commands or URLs.
//!
//! Wiring pending for T20 / `main.rs`: `builder.plugin(single_instance::plugin())`, registered
//! before any other plugin.
#![allow(dead_code, reason = "T20 registers the plugin in main.rs")]

use tauri::{AppHandle, Manager, Runtime};

/// Label of the main window (see `tauri.conf.json`).
pub const MAIN_WINDOW: &str = "main";

/// Something that can bring the main window to the front.
pub trait FocusWindow {
    fn focus_main_window(&self);
}

/// Handler of a second instance. Takes the arguments and working directory only to throw them
/// away: the single effect is focusing the window.
pub fn on_second_instance(_args: Vec<String>, _cwd: String, window: &dyn FocusWindow) {
    window.focus_main_window();
}

/// Focus through a Tauri app handle: restore if minimized, show, and give it focus.
struct TauriFocus<'a, R: Runtime>(&'a AppHandle<R>);

impl<R: Runtime> FocusWindow for TauriFocus<'_, R> {
    fn focus_main_window(&self) {
        if let Some(window) = self.0.get_webview_window(MAIN_WINDOW) {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}

/// The Tauri plugin: the second instance exits by itself and calls [`on_second_instance`] in
/// the first one.
#[must_use]
pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri_plugin_single_instance::init(|app, args, cwd| {
        on_second_instance(args, cwd, &TauriFocus(app));
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct Recorder {
        focused: Cell<u32>,
    }

    impl FocusWindow for Recorder {
        fn focus_main_window(&self) {
            self.focused.set(self.focused.get() + 1);
        }
    }

    // REQ-064: arguments of a second instance only focus the window.
    #[test]
    fn hostile_arguments_only_focus_the_window() {
        for arg in [
            "C:\\",
            "--clean",
            "spacewise://run",
            "\\\\servidor\\share",
            "",
        ] {
            let window = Recorder::default();
            on_second_instance(vec![arg.to_owned()], "C:\\Windows".to_owned(), &window);
            assert_eq!(window.focused.get(), 1, "{arg}");
        }
    }

    #[test]
    fn no_arguments_also_focus_once() {
        let window = Recorder::default();
        on_second_instance(Vec::new(), String::new(), &window);
        assert_eq!(window.focused.get(), 1);
    }
}
