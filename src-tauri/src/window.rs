//! The main window, built in code so navigation and `window.open` can be blocked (REQ-056).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::{
    App, AppHandle, Manager, Runtime, Url, WebviewWindowBuilder, webview::NewWindowResponse,
    window::Color,
};

/// How long the hidden window waits for `splash_painted` (or `app_ready`) before it is shown
/// anyway, in case the boot script fails.
pub const REVEAL_DEADLINE: Duration = Duration::from_secs(3);

/// Rail green (`--color-rail`): what the WebView paints before the page does. It sits well with
/// both the light and the dark splash, so the system theme need not be read.
const BOOT_BACKGROUND: Color = Color(0x17, 0x3a, 0x33, 0xff);

/// The window is created hidden and shown once, by whichever comes first: the UI saying it has
/// painted (`splash_painted`; `app_ready` as a fallback) or the safety deadline. Later calls do nothing, so the deadline never
/// brings back a window the user already minimized or closed to the tray.
#[derive(Default)]
pub struct Reveal(AtomicBool);

impl Reveal {
    /// `true` only for the first caller: the one that must show the window.
    pub fn claim(&self) -> bool {
        !self.0.swap(true, Ordering::SeqCst)
    }
}

/// Shows and focuses the main window if nobody has revealed it yet.
pub fn reveal_main_window<R: Runtime>(app: &AppHandle<R>) {
    let Some(reveal) = app.try_state::<Reveal>() else {
        return;
    };
    if !reveal.claim() {
        return;
    }
    if let Some(window) = app.get_webview_window(crate::single_instance::MAIN_WINDOW) {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Whether the WebView may navigate to `url`. Only the app's own protocol and, in debug builds,
/// the dev server.
#[must_use]
pub fn navigation_allowed(url: &Url, dev: bool) -> bool {
    let host = url.host_str().unwrap_or_default();
    match url.scheme() {
        "tauri" => host == "localhost",
        "http" | "https" => {
            host == "tauri.localhost" && url.port().is_none()
                || dev && host == "localhost" && url.port() == Some(1420)
        }
        _ => false,
    }
}

/// Creates the `main` window from `tauri.conf.json` (`create: false`) with the guards on.
///
/// # Errors
/// The window cannot be built.
pub fn create_main_window(
    app: &App,
    webview_data: Option<std::path::PathBuf>,
) -> tauri::Result<()> {
    let Some(config) = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == crate::single_instance::MAIN_WINDOW)
    else {
        return Err(tauri::Error::WindowNotFound);
    };
    let dev = cfg!(debug_assertions);
    // Hidden until the UI has painted: a blank white frame never shows (see `Reveal`).
    app.manage(Reveal::default());
    let mut builder = WebviewWindowBuilder::from_config(app.handle(), config)?
        .visible(false)
        .background_color(BOOT_BACKGROUND);
    // Portable (REQ-079): WebView2 keeps its profile in data\EBWebView, never under the default
    // per-identifier folders.
    if let Some(dir) = webview_data {
        builder = builder.data_directory(dir);
    }
    let window = builder
        .on_navigation(move |url| {
            let allowed = navigation_allowed(url, dev);
            if !allowed {
                tracing::warn!("navegación bloqueada");
            }
            allowed
        })
        .on_new_window(|_url, _features| NewWindowResponse::Deny)
        .build()?;
    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd()
        && let Err(e) = crate::ffi::taskbar_icon::set_window_icons(hwnd.0 as isize)
    {
        tracing::warn!("icono de la barra de tareas: {e}");
    }
    let handle = app.handle().clone();
    std::thread::spawn(move || {
        std::thread::sleep(REVEAL_DEADLINE);
        reveal_main_window(&handle);
    });
    Ok(())
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    fn allowed(url: &str, dev: bool) -> bool {
        navigation_allowed(&Url::parse(url).expect("url"), dev)
    }

    // REQ-056: only the app's own origin; everything else is blocked.
    #[test]
    fn only_own_origin_is_allowed() {
        assert!(allowed("tauri://localhost/index.html", false));
        assert!(allowed("http://tauri.localhost/", false));
        assert!(allowed("https://tauri.localhost/x", false));
        for bad in [
            "https://example.com/",
            "http://tauri.localhost.evil.com/",
            "http://localhost:1420/",
            "file:///C:/Windows/win.ini",
            "javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "https://github.com/",
            "tauri://evil/",
            "http://tauri.localhost:8080/",
        ] {
            assert!(!allowed(bad, false), "{bad}");
        }
    }

    #[test]
    fn the_window_is_revealed_once() {
        let reveal = Reveal::default();
        assert!(reveal.claim());
        assert!(!reveal.claim());
        assert!(!reveal.claim());
    }

    #[test]
    fn the_safety_deadline_is_short_but_not_instant() {
        assert!(REVEAL_DEADLINE >= Duration::from_secs(2));
        assert!(REVEAL_DEADLINE <= Duration::from_secs(5));
    }

    #[test]
    fn the_reveal_is_shared_by_every_trigger() {
        // `splash_painted`, `app_ready` and the deadline claim the same flag: whoever is first
        // shows the window, the rest do nothing.
        let reveal = Reveal::default();
        let shown = (0..3).filter(|_| reveal.claim()).count();
        assert_eq!(shown, 1);
    }

    #[test]
    fn the_dev_server_only_in_debug_builds() {
        assert!(allowed("http://localhost:1420/", true));
        assert!(!allowed("http://localhost:1420/", false));
        assert!(!allowed("http://localhost:9999/", true));
    }
}
