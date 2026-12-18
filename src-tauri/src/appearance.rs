//! Appearance of the window: the accent of Windows and the material of the frame (REQ-009,
//! REQ-017).
//!
//! `Window::set_effects` swallows its errors, so the facts that decide whether a material can be
//! shown (Windows build, transparency effects, high contrast) are read first. The material is
//! always the dark variant: it only shows through the frame (title bar and side bar), which is
//! dark green in both themes, and it never changes the theme of the page.

use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::window::{Effect, EffectsBuilder};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::settings::Material;
use crate::state::AppState;

/// Name of the event sent when the appearance changes.
pub const APPEARANCE_EVENT: &str = "appearance://changed";
/// First Windows build with the system backdrop (Windows 11 22H2).
pub const MATERIAL_MIN_BUILD: u32 = 22621;
/// How often the registry is looked at to notice a change made in Windows.
pub const WATCH_INTERVAL: std::time::Duration = std::time::Duration::from_millis(1500);

/// What the machine says about appearance. The real one reads the registry; tests inject values.
pub trait SystemFacts: Send + Sync {
    /// Windows build number, 0 when it cannot be read.
    fn windows_build(&self) -> u32;
    /// «Transparency effects» of Windows.
    fn transparency(&self) -> bool;
    /// The High Contrast theme is on.
    fn high_contrast(&self) -> bool;
    /// Accent colour of Windows as red, green and blue.
    fn accent(&self) -> Option<[u8; 3]>;
}

/// The running Windows.
pub struct SystemWindows;

/// Windows build number of the running system, 0 when unknown.
#[must_use]
pub fn read_windows_build() -> u32 {
    crate::ffi::registry_string(
        crate::ffi::HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "CurrentBuildNumber",
    )
    .and_then(|text| text.trim().parse().ok())
    .unwrap_or(0)
}

/// `AccentColor` of the registry is `0xAABBGGRR`.
#[must_use]
pub fn accent_from_abgr(value: u32) -> [u8; 3] {
    [
        (value & 0xff) as u8,
        ((value >> 8) & 0xff) as u8,
        ((value >> 16) & 0xff) as u8,
    ]
}

impl SystemFacts for SystemWindows {
    fn windows_build(&self) -> u32 {
        read_windows_build()
    }

    fn transparency(&self) -> bool {
        crate::ffi::registry_dword(
            crate::ffi::HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "EnableTransparency",
        )
        .is_none_or(|v| v != 0)
    }

    fn high_contrast(&self) -> bool {
        crate::ffi::high_contrast_on()
    }

    fn accent(&self) -> Option<[u8; 3]> {
        crate::ffi::registry_dword(
            crate::ffi::HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\DWM",
            "AccentColor",
        )
        .map(accent_from_abgr)
    }
}

/// Why a material cannot be chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Blocked {
    /// Windows before 11 22H2.
    Windows,
    /// Transparency effects are off.
    Transparency,
    /// High Contrast is on.
    Contrast,
}

/// Appearance as the interface sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppearanceDto {
    /// Accent colour of Windows now, `#rrggbb`.
    pub accent: Option<String>,
    /// The material really in use.
    pub material: Material,
    /// Why no other material can be set, when that is so.
    pub blocked: Option<Blocked>,
}

/// Why materials are blocked on this machine, if they are.
#[must_use]
pub fn blocked_by(facts: &dyn SystemFacts) -> Option<Blocked> {
    if facts.windows_build() < MATERIAL_MIN_BUILD {
        Some(Blocked::Windows)
    } else if facts.high_contrast() {
        Some(Blocked::Contrast)
    } else if !facts.transparency() {
        Some(Blocked::Transparency)
    } else {
        None
    }
}

/// The appearance for the material the person asked for.
#[must_use]
pub fn compute(facts: &dyn SystemFacts, requested: Material) -> AppearanceDto {
    let blocked = blocked_by(facts);
    AppearanceDto {
        accent: facts
            .accent()
            .map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}")),
        material: if blocked.is_some() {
            Material::Solid
        } else {
            requested
        },
        blocked,
    }
}

/// The effects for a material, in the order they are applied; none is the solid window. The frame is
/// dark in both themes, so the material is always dark. Mica is the «Mica Alt» of Windows (tabbed), the
/// one that keeps more of the colour of the wallpaper. Acrylic has no dark variant in Tauri,
/// but setting dark Mica first leaves the window marked as dark for the acrylic that replaces it.
#[must_use]
pub fn effects_for(material: Material) -> &'static [Effect] {
    match material {
        Material::Solid => &[],
        Material::Mica => &[Effect::TabbedDark],
        Material::Acrylic => &[Effect::MicaDark, Effect::Acrylic],
    }
}

/// Rail green, what the web view paints before the page does, when there is no material.
pub const SOLID_BACKGROUND: tauri::window::Color = tauri::window::Color(0x17, 0x3a, 0x33, 0xff);
/// With a material the web view must be transparent, so the material shows through the page.
pub const CLEAR_BACKGROUND: tauri::window::Color = tauri::window::Color(0, 0, 0, 0);

/// Puts the effects of a material on a window; the solid one has none.
pub fn set_material<R: Runtime>(window: &tauri::WebviewWindow<R>, material: Material) {
    for effect in effects_for(material) {
        let _ = window.set_effects(EffectsBuilder::new().effect(*effect).build());
    }
}

/// Sets the material and the matching web view background on the main window.
pub fn apply<R: Runtime>(app: &AppHandle<R>, material: Material) {
    let Some(window) = app.get_webview_window(crate::single_instance::MAIN_WINDOW) else {
        return;
    };
    let background = if material == Material::Solid {
        SOLID_BACKGROUND
    } else {
        CLEAR_BACKGROUND
    };
    // Transparent first when a material comes on, opaque last when it goes off: no flash.
    if material == Material::Solid {
        let _ = window.set_effects(None);
        let _ = window.set_background_color(Some(background));
    } else {
        let _ = window.set_background_color(Some(background));
        set_material(&window, material);
    }
}

/// The last appearance sent, to notify only changes.
#[derive(Default)]
pub struct LastSent(pub Mutex<Option<AppearanceDto>>);

/// The appearance now, from the facts and the settings in memory.
#[must_use]
pub fn current(state: &AppState) -> AppearanceDto {
    let requested = state.lock_settings().settings.material;
    compute(state.facts.as_ref(), requested)
}

/// Recomputes the appearance, applies the material and sends the event when it changed (or when
/// `force` is set, to apply again). Never blocks the main thread: call it from a command of the
/// async pool or a thread.
pub fn refresh<R: Runtime>(app: &AppHandle<R>, force: bool) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let dto = current(&state);
    let changed = {
        let Some(last) = app.try_state::<LastSent>() else {
            return;
        };
        let mut held = last
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let changed = held.as_ref() != Some(&dto);
        *held = Some(dto.clone());
        changed
    };
    if changed || force {
        apply(app, dto.material);
    }
    if changed && let Err(error) = app.emit(APPEARANCE_EVENT, &dto) {
        tracing::warn!(%error, "no se pudo avisar del cambio de apariencia");
    }
}

/// Windows went light or dark: the window library marks the window with the new theme, so the
/// material is applied again. Works in a thread because `refresh` must not block the main one.
pub fn on_window_event<R: Runtime>(window: &tauri::Window<R>, event: &tauri::WindowEvent) {
    if matches!(event, tauri::WindowEvent::ThemeChanged(_)) {
        let app = window.app_handle().clone();
        std::thread::spawn(move || refresh(&app, true));
    }
}

/// Looks for changes made in Windows (accent, transparency, contrast) and sends them.
pub fn spawn_watcher<R: Runtime>(app: AppHandle<R>) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(WATCH_INTERVAL);
            refresh(&app, false);
        }
    });
}

/// Shares the facts reader with the state.
#[must_use]
pub fn system_facts() -> Arc<dyn SystemFacts> {
    Arc::new(SystemWindows)
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
pub mod testing {
    use super::SystemFacts;

    /// Facts set by the test.
    pub struct FakeFacts {
        pub build: u32,
        pub transparency: bool,
        pub contrast: bool,
        pub accent: Option<[u8; 3]>,
    }

    impl Default for FakeFacts {
        fn default() -> Self {
            Self {
                build: 26200,
                transparency: true,
                contrast: false,
                accent: Some([0, 120, 212]),
            }
        }
    }

    impl SystemFacts for FakeFacts {
        fn windows_build(&self) -> u32 {
            self.build
        }
        fn transparency(&self) -> bool {
            self.transparency
        }
        fn high_contrast(&self) -> bool {
            self.contrast
        }
        fn accent(&self) -> Option<[u8; 3]> {
            self.accent
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::FakeFacts;
    use super::*;

    #[test]
    fn a_material_is_kept_when_nothing_blocks_it() {
        let dto = compute(&FakeFacts::default(), Material::Mica);
        assert_eq!(dto.material, Material::Mica);
        assert_eq!(dto.blocked, None);
        assert_eq!(dto.accent.as_deref(), Some("#0078d4"));
    }

    #[test]
    fn the_build_gate_is_22621() {
        let old = FakeFacts {
            build: 22620,
            ..FakeFacts::default()
        };
        let dto = compute(&old, Material::Acrylic);
        assert_eq!(
            (dto.material, dto.blocked),
            (Material::Solid, Some(Blocked::Windows))
        );
        let unknown = FakeFacts {
            build: 0,
            ..FakeFacts::default()
        };
        assert_eq!(
            compute(&unknown, Material::Mica).blocked,
            Some(Blocked::Windows)
        );
        let new = FakeFacts {
            build: 22621,
            ..FakeFacts::default()
        };
        assert_eq!(compute(&new, Material::Mica).material, Material::Mica);
    }

    #[test]
    fn transparency_off_and_high_contrast_block_with_their_reason() {
        let off = FakeFacts {
            transparency: false,
            ..FakeFacts::default()
        };
        let dto = compute(&off, Material::Mica);
        assert_eq!(
            (dto.material, dto.blocked),
            (Material::Solid, Some(Blocked::Transparency))
        );
        let contrast = FakeFacts {
            contrast: true,
            transparency: false,
            ..FakeFacts::default()
        };
        assert_eq!(
            compute(&contrast, Material::Mica).blocked,
            Some(Blocked::Contrast)
        );
    }

    #[test]
    fn the_accent_is_read_as_abgr() {
        assert_eq!(accent_from_abgr(0xffd4_7800), [0x00, 0x78, 0xd4]);
        let none = FakeFacts {
            accent: None,
            ..FakeFacts::default()
        };
        assert_eq!(compute(&none, Material::Solid).accent, None);
    }

    #[test]
    fn the_material_is_always_the_dark_variant() {
        assert!(effects_for(Material::Solid).is_empty());
        assert!(matches!(effects_for(Material::Mica), [Effect::TabbedDark]));
        assert!(matches!(
            effects_for(Material::Acrylic).first(),
            Some(Effect::MicaDark)
        ));
        assert!(matches!(
            effects_for(Material::Acrylic).last(),
            Some(Effect::Acrylic)
        ));
    }
}
