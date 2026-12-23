//! The main window, built in code so navigation and `window.open` can be blocked (REQ-056).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::{
    App, AppHandle, Listener, Manager, PhysicalPosition, PhysicalSize, Runtime, Url,
    WebviewWindowBuilder, WindowEvent, webview::NewWindowResponse,
};

use crate::native_confirm;
use crate::placement::{self, Rect, Saved, Screen};
use crate::state::{AppState, RunKind};

/// How long the hidden window waits for `splash_painted` (or `app_ready`) before it is shown
/// anyway, in case the boot script fails.
pub const REVEAL_DEADLINE: Duration = Duration::from_secs(3);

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

/// Set when the user deletes the local data: closing the window must not write its place again.
#[derive(Default)]
pub struct PlacementForgotten(AtomicBool);

pub fn forget_placement<R: Runtime>(app: &AppHandle<R>) {
    if let Some(forgotten) = app.try_state::<PlacementForgotten>() {
        forgotten.0.store(true, Ordering::SeqCst);
    }
}

/// How far closing the window has got.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum CloseStage {
    #[default]
    Open,
    /// The question is on screen, or the work is stopping.
    Asking,
    /// The person chose to close: nothing is asked again.
    Agreed,
}

/// What a request to close the window does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CloseAction {
    Close,
    /// Hold the window and ask about the work that is running.
    Ask(RunKind),
    /// Hold the window: it was already asked.
    Hold,
}

/// Decides a request to close with the work that is running, if any (REQ-019 of the 0.8.1 review).
const fn close_action(running: Option<RunKind>, stage: CloseStage) -> CloseAction {
    match (running, stage) {
        // A download is dropped and nothing was installed: there is nothing to ask.
        (None | Some(RunKind::Update), _) | (_, CloseStage::Agreed) => CloseAction::Close,
        (Some(kind), CloseStage::Open) => CloseAction::Ask(kind),
        (Some(_), CloseStage::Asking) => CloseAction::Hold,
    }
}

/// How often it is checked whether the item in progress ended.
const STOP_POLL: Duration = Duration::from_millis(50);

/// Asks whether to stop what is running and close. On a yes it cancels it and waits for the item in
/// progress; an admin rule is not waited for, because the helper ends it on its own and it can take
/// hours. Returns whether the window closes. It blocks: never on the thread of the window.
pub fn ask_to_stop(state: &AppState, kind: RunKind) -> bool {
    let language = state.lock_settings().settings.language;
    let elevated = kind == RunKind::Elevated;
    if !native_confirm::confirm_close_cleaning(state.dialog.as_ref(), language, elevated) {
        return false;
    }
    if let Some(running) = state.lock_cleanup_run().as_ref() {
        running.cancel.cancel();
    }
    let cleaning = || {
        let slot = state.lock_cleanup_run();
        slot.as_ref().is_some_and(|r| r.kind == RunKind::Cleanup)
    };
    while cleaning() {
        std::thread::sleep(STOP_POLL);
    }
    true
}

type SharedStage = std::sync::Arc<std::sync::Mutex<CloseStage>>;

fn set_stage(stage: &SharedStage, to: CloseStage) {
    *stage
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = to;
}

/// Whether a request to close is held. The question goes on a thread of its own: a dialog on the
/// thread of the window would leave the app without answering.
fn hold_close(window: &tauri::WebviewWindow, stage: &SharedStage) -> bool {
    let running = window
        .state::<AppState>()
        .lock_cleanup_run()
        .as_ref()
        .map(|r| r.kind);
    let now = *stage
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match close_action(running, now) {
        CloseAction::Close => false,
        CloseAction::Hold => true,
        CloseAction::Ask(kind) => {
            set_stage(stage, CloseStage::Asking);
            let (window, stage) = (window.clone(), SharedStage::clone(stage));
            std::thread::spawn(move || {
                if ask_to_stop(&window.state::<AppState>(), kind) {
                    set_stage(&stage, CloseStage::Agreed);
                    if let Err(error) = window.close() {
                        tracing::warn!(%error, "no se pudo cerrar la ventana");
                        set_stage(&stage, CloseStage::Open);
                    }
                } else {
                    set_stage(&stage, CloseStage::Open);
                }
            });
            true
        }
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
    material: crate::settings::Material,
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
        // Transparent window: the page paints its own background, and a material shows
        // through the frame. Shadow, borders and resizing are the window's own.
        .transparent(true)
        .background_color(if material == crate::settings::Material::Solid {
            crate::appearance::SOLID_BACKGROUND
        } else {
            crate::appearance::CLEAR_BACKGROUND
        });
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
    // Still hidden: the user never sees it jump.
    let data_dir = app
        .state::<crate::state::AppState>()
        .data_dir
        .root()
        .to_path_buf();
    let normal = apply_placement(&window, &data_dir);
    remember_placement(&window, data_dir, normal);
    // Before the window is shown: no flash of the wrong background.
    crate::appearance::set_material(&window, material);
    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd()
        && let Err(e) = crate::ffi::taskbar_icon::set_window_icons(hwnd.0 as isize)
    {
        tracing::warn!("icono de la barra de tareas: {e}");
    }
    #[cfg(windows)]
    listen_for_system_menu(&window);
    let handle = app.handle().clone();
    std::thread::spawn(move || {
        std::thread::sleep(REVEAL_DEADLINE);
        reveal_main_window(&handle);
    });
    Ok(())
}

/// Sizes and places the window for the screens there are now (REQ-009). Whatever fails leaves the
/// values of `tauri.conf.json`. Returns the place the window has when it is not maximized.
fn apply_placement(window: &tauri::WebviewWindow, data_dir: &std::path::Path) -> Option<Saved> {
    let main = window.primary_monitor().ok().flatten();
    let all = window.available_monitors().unwrap_or_default();
    let screens: Vec<Screen> = main
        .iter()
        .chain(all.iter())
        .map(|m| {
            let work = m.work_area();
            Screen {
                work: Rect {
                    x: work.position.x,
                    y: work.position.y,
                    width: work.size.width,
                    height: work.size.height,
                },
                scale: m.scale_factor(),
            }
        })
        .collect();
    let to = placement::place(placement::load(data_dir), &screens)?;
    let (rect, min) = (to.rect, to.min);
    let done = window
        .set_min_size(Some(PhysicalSize::new(min.0, min.1)))
        // First the place: on a screen of another scale Windows resizes the window by itself.
        .and_then(|()| window.set_position(PhysicalPosition::new(rect.x, rect.y)))
        .and_then(|()| window.set_size(PhysicalSize::new(rect.width, rect.height)))
        .and_then(|()| window.set_position(PhysicalPosition::new(rect.x, rect.y)))
        // In logical pixels from here on: the smallest size follows the window to a screen of
        // another scale.
        .and_then(|()| {
            let scale = window.scale_factor()?;
            let min = PhysicalSize::new(min.0, min.1).to_logical::<f64>(scale);
            window.set_min_size(Some(min))
        });
    // Before maximizing: a session that opens and closes maximized never sees the normal size.
    let normal = current_place(window);
    let done = done.and_then(|()| {
        if to.maximized {
            window.maximize()
        } else {
            Ok(())
        }
    });
    if let Err(e) = done {
        tracing::warn!("window placement: {e}");
    }
    normal
}

fn current_place(window: &tauri::WebviewWindow) -> Option<Saved> {
    let at = window.outer_position().ok()?;
    let size = window.inner_size().ok()?;
    let size = size.to_logical::<f64>(window.scale_factor().ok()?);
    Some(Saved::new(at.x, at.y, size.width, size.height, false))
}

/// Follows the window, holds its close while something runs and writes its placement when it closes. While it is maximized or minimized
/// the last normal place stays, so restoring it gives back what the user had.
fn remember_placement(
    window: &tauri::WebviewWindow,
    data_dir: std::path::PathBuf,
    normal: Option<Saved>,
) {
    // Minimized, the window no longer says it was maximized: what it last was counts.
    let was_maximized = AtomicBool::new(window.is_maximized().unwrap_or(false));
    let last = std::sync::Mutex::new(normal);
    let target = window.clone();
    let stage = SharedStage::default();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event
            && hold_close(&target, &stage)
        {
            api.prevent_close();
            return;
        }
        let mut last = last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match event {
            WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
                if !target.is_minimized().unwrap_or(true) {
                    was_maximized.store(target.is_maximized().unwrap_or(false), Ordering::SeqCst);
                }
                let normal = !target.is_maximized().unwrap_or(true)
                    && !target.is_minimized().unwrap_or(true)
                    && !target.is_fullscreen().unwrap_or(true);
                if normal {
                    *last = current_place(&target).or(*last);
                }
            }
            WindowEvent::CloseRequested { .. } => {
                let forgotten = target.try_state::<PlacementForgotten>();
                if forgotten.is_some_and(|f| f.0.load(Ordering::SeqCst)) {
                    return;
                }
                let maximized = if target.is_minimized().unwrap_or(false) {
                    was_maximized.load(Ordering::SeqCst)
                } else {
                    target.is_maximized().unwrap_or(false)
                };
                let mut place = last
                    .or_else(|| current_place(&target))
                    .map(|s| Saved { maximized, ..s });
                // Maximized and then sent to another screen: it opens again on that one.
                if maximized
                    && let Some(place) = place.as_mut()
                    && let Ok(Some(screen)) = target.current_monitor()
                {
                    let (at, size) = (screen.position(), screen.size());
                    let area = Rect {
                        x: at.x,
                        y: at.y,
                        width: size.width,
                        height: size.height,
                    };
                    (place.x, place.y) = placement::corner_on(&area, place.x, place.y);
                }
                if let Some(place) = place
                    && let Err(e) = placement::save(&data_dir, &place)
                {
                    tracing::warn!("window placement not saved: {e}");
                }
            }
            _ => {}
        }
    });
}

/// Name of the event the title bar emits to ask for the system menu.
pub const SYSTEM_MENU_EVENT: &str = "titlebar-system-menu";

/// Where the title bar wants the system menu: a point of the window in CSS pixels. Windows turns
/// it into a screen point with the window's own scale, never the page.
#[derive(serde::Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct MenuPoint {
    x: u16,
    y: u16,
}

/// Parses the event payload; anything else is ignored.
fn parse_menu_point(payload: &str) -> Option<(u16, u16)> {
    serde_json::from_str::<MenuPoint>(payload)
        .ok()
        .map(|p| (p.x, p.y))
}

/// Opens the window's system menu when the title bar asks for it (right click, Alt+Space). The
/// menu is modal, so it runs on the main thread, the one that owns the window.
#[cfg(windows)]
fn listen_for_system_menu(window: &tauri::WebviewWindow) {
    let target = window.clone();
    window.listen(SYSTEM_MENU_EVENT, move |event| {
        let Some((x, y)) = parse_menu_point(event.payload()) else {
            return;
        };
        let at = crate::ffi::system_menu::Anchor { x, y };
        let Ok(hwnd) = target.hwnd() else {
            return;
        };
        let hwnd = hwnd.0 as isize;
        let _ = target.run_on_main_thread(move || {
            if let Err(e) = crate::ffi::system_menu::show(hwnd, at) {
                tracing::warn!("menú de sistema: {e}");
            }
        });
    });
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
    fn the_menu_point_is_two_small_whole_numbers_or_nothing() {
        assert_eq!(parse_menu_point(r#"{"x":10,"y":32}"#), Some((10, 32)));
        for bad in [
            "",
            "null",
            r#"{"x":1}"#,
            r#"{"x":-4,"y":2}"#,
            r#"{"x":"a","y":2}"#,
            r#"{"x":1.5,"y":2}"#,
            r#"{"x":1,"y":70000}"#,
            r#"{"x":1,"y":2,"z":3}"#,
        ] {
            assert_eq!(parse_menu_point(bad), None, "{bad}");
        }
    }

    // REQ-019 of the 0.8.1 review: without work the window closes as always; with it, it asks once.
    #[test]
    fn closing_asks_only_while_something_runs_and_only_once() {
        use CloseStage::{Agreed, Asking, Open};
        for stage in [Open, Asking, Agreed] {
            assert_eq!(close_action(None, stage), CloseAction::Close, "{stage:?}");
            // An update is not a cleanup (REQ-029).
            let update = close_action(Some(RunKind::Update), stage);
            assert_eq!(update, CloseAction::Close, "{stage:?}");
        }
        for kind in [RunKind::Cleanup, RunKind::Elevated] {
            assert_eq!(close_action(Some(kind), Open), CloseAction::Ask(kind));
            assert_eq!(close_action(Some(kind), Asking), CloseAction::Hold);
            assert_eq!(close_action(Some(kind), Agreed), CloseAction::Close);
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
