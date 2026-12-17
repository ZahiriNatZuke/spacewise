//! The window's system menu (Restore, Move, Size, Minimize, Maximize, Close) for the own title
//! bar: the window has no native frame, so the right click and Alt+Space on the bar open it here,
//! the same one Windows shows on a native caption (with the system's own wording and language).

use std::io;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    EnableMenuItem, GetSystemMenu, IsZoomed, MENU_ITEM_FLAGS, MF_BYCOMMAND, MF_ENABLED, MF_GRAYED,
    PostMessageW, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenu, WM_SYSCOMMAND,
};

const SC_SIZE: u32 = 0xF000;
const SC_MOVE: u32 = 0xF010;
const SC_MAXIMIZE: u32 = 0xF030;
const SC_RESTORE: u32 = 0xF120;

/// Where the menu opens: a point of the window's client area in CSS pixels. Windows turns it into
/// a screen point with the window's own scale, which the page cannot do when monitors of different
/// scale sit side by side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anchor {
    /// From the left edge of the window.
    pub x: u16,
    /// From the top edge of the window.
    pub y: u16,
}

fn point(window: HWND, at: Anchor) -> io::Result<(i32, i32)> {
    // SAFETY: `window` is this app's own live window.
    let dpi = unsafe { GetDpiForWindow(window) };
    let dpi = if dpi == 0 {
        96
    } else {
        i32::try_from(dpi).unwrap_or(96)
    };
    let mut p = POINT {
        x: i32::from(at.x) * dpi / 96,
        y: i32::from(at.y) * dpi / 96,
    };
    // SAFETY: as above; `p` is valid and is converted in place.
    if !unsafe { ClientToScreen(window, &mut p) }.as_bool() {
        return Err(io::Error::other("no se pudo situar el menú"));
    }
    Ok((p.x, p.y))
}

/// Which of the movable items are on offer: a maximized window can be restored or minimized, but
/// not moved, resized or maximized again; a normal one is the other way round.
#[must_use]
pub fn enabled_commands(maximized: bool) -> [(u32, bool); 4] {
    [
        (SC_RESTORE, maximized),
        (SC_MOVE, !maximized),
        (SC_SIZE, !maximized),
        (SC_MAXIMIZE, !maximized),
    ]
}

fn flags(on: bool) -> MENU_ITEM_FLAGS {
    MF_BYCOMMAND | if on { MF_ENABLED } else { MF_GRAYED }
}

/// Shows the system menu of `hwnd` at the screen point (`x`, `y`), in physical pixels, and posts
/// the chosen command back to the window. Must run on the thread that owns the window.
///
/// # Errors
/// The window has no system menu.
pub fn show(hwnd: isize, at: Anchor) -> io::Result<()> {
    let window = HWND(hwnd as *mut _);
    let (x, y) = point(window, at)?;
    // SAFETY: `window` is the handle of this app's own live window, and every call below only
    // reads or changes that window's own system menu; the menu belongs to the system and is not
    // freed here (`GetSystemMenu` with `false` returns the live one).
    unsafe {
        let menu = GetSystemMenu(window, false);
        if menu.is_invalid() {
            return Err(io::Error::other("la ventana no tiene menú de sistema"));
        }
        for (command, on) in enabled_commands(IsZoomed(window).as_bool()) {
            let _ = EnableMenuItem(menu, command, flags(on));
        }
        // Without the foreground the menu does not close when the user clicks elsewhere.
        let _ = SetForegroundWindow(window);
        let chosen = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            x,
            y,
            None,
            window,
            None,
        );
        let command = u32::try_from(chosen.0).unwrap_or(0);
        if command != 0 {
            PostMessageW(
                Some(window),
                WM_SYSCOMMAND,
                WPARAM(command as usize),
                LPARAM(0),
            )
            .map_err(|e| io::Error::other(e.to_string()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_maximized_window_can_only_be_restored() {
        let on: Vec<u32> = enabled_commands(true)
            .iter()
            .filter(|(_, on)| *on)
            .map(|(c, _)| *c)
            .collect();
        assert_eq!(on, [SC_RESTORE]);
    }

    #[test]
    fn a_normal_window_can_be_moved_sized_and_maximized_but_not_restored() {
        let on: Vec<u32> = enabled_commands(false)
            .iter()
            .filter(|(_, on)| *on)
            .map(|(c, _)| *c)
            .collect();
        assert_eq!(on, [SC_MOVE, SC_SIZE, SC_MAXIMIZE]);
    }
}
