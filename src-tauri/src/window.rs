//! The main window, built in code so navigation and `window.open` can be blocked (REQ-056).

use tauri::{App, Url, WebviewWindowBuilder, webview::NewWindowResponse};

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
    let mut builder = WebviewWindowBuilder::from_config(app.handle(), config)?;
    // Portable (REQ-079): WebView2 keeps its profile in data\EBWebView, never under the default
    // per-identifier folders.
    if let Some(dir) = webview_data {
        builder = builder.data_directory(dir);
    }
    builder
        .on_navigation(move |url| {
            let allowed = navigation_allowed(url, dev);
            if !allowed {
                tracing::warn!("navegación bloqueada");
            }
            allowed
        })
        .on_new_window(|_url, _features| NewWindowResponse::Deny)
        .build()?;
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
    fn the_dev_server_only_in_debug_builds() {
        assert!(allowed("http://localhost:1420/", true));
        assert!(!allowed("http://localhost:1420/", false));
        assert!(!allowed("http://localhost:9999/", true));
    }
}
