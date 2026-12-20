//! Where the main window opens (0.7, REQ-009): always inside the work area of a screen that
//! exists, centered the first time, and where the user left it afterwards.
//!
//! The arithmetic is pure and works in physical pixels, the unit Windows uses across screens of
//! different scale. The saved size is logical, so it looks the same on a screen of another scale.

use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use spacewise_cleaner::scheduled_store::write_atomic;

/// File of the data folder with the last placement. Not in `settings.json`: it changes on every
/// close and losing it costs nothing.
pub const FILE_NAME: &str = "window.json";
const VERSION: u32 = 1;
/// The real file is under 200 bytes.
const MAX_FILE_BYTES: u64 = 4 * 1024;

/// Smallest window the screens are designed for, in logical pixels. A screen with less room than
/// this lowers it: a window that does not fit is worse than a tight one.
pub const MIN_SIZE: (f64, f64) = (960.0, 640.0);
/// Default size: a share of the work area, between these two.
const DEFAULT_SMALLEST: (f64, f64) = (1100.0, 720.0);
const DEFAULT_LARGEST: (f64, f64) = (1440.0, 920.0);
const DEFAULT_SHARE: f64 = 0.72;

/// A rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    fn contains(&self, x: i64, y: i64) -> bool {
        let (left, top) = (i64::from(self.x), i64::from(self.y));
        x >= left
            && y >= top
            && x < left + i64::from(self.width)
            && y < top + i64::from(self.height)
    }
}

/// A screen: its work area (without the taskbar) and its scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub work: Rect,
    pub scale: f64,
}

/// What is remembered between runs. While maximized, the rest is the size it restores to.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    pub version: u32,
    /// Top left corner, physical.
    pub x: i32,
    pub y: i32,
    /// Size, logical.
    pub width: f64,
    pub height: f64,
    pub maximized: bool,
}

impl Saved {
    #[must_use]
    pub fn new(x: i32, y: i32, width: f64, height: f64, maximized: bool) -> Self {
        Self {
            version: VERSION,
            x,
            y,
            width,
            height,
            maximized,
        }
    }

    fn is_sane(&self) -> bool {
        let side = |n: f64| n.is_finite() && (1.0..=32_768.0).contains(&n);
        self.version == VERSION && side(self.width) && side(self.height)
    }
}

/// Where to open: the window rectangle and its minimum, both physical.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    pub rect: Rect,
    pub min: (u32, u32),
    pub maximized: bool,
}

/// A logical length in physical pixels of a screen, never more than `room`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn physical(logical: f64, scale: f64, room: u32) -> u32 {
    (logical * scale).round().clamp(1.0, f64::from(room.max(1))) as u32
}

/// The default logical length for a side of the work area.
fn default_side(room: u32, scale: f64, smallest: f64, largest: f64) -> f64 {
    (f64::from(room) / scale * DEFAULT_SHARE).clamp(smallest, largest)
}

/// `start` moved the least so that `len` fits in the room that begins at `from`.
fn fit(start: i32, len: u32, from: i32, room: u32) -> i32 {
    let last = i64::from(from) + i64::from(room) - i64::from(len);
    let at = i64::from(start).min(last).max(i64::from(from));
    i32::try_from(at).unwrap_or(from)
}

fn centered(len: u32, from: i32, room: u32) -> i32 {
    let gap = i64::from(room.saturating_sub(len)) / 2;
    i32::try_from(i64::from(from) + gap).unwrap_or(from)
}

/// Where the window opens. `screens` starts with the main one; `None` when there is no usable
/// screen, and then the window keeps what `tauri.conf.json` says.
#[must_use]
pub fn place(saved: Option<Saved>, screens: &[Screen]) -> Option<Placement> {
    let usable =
        |s: &&Screen| s.work.width > 0 && s.work.height > 0 && s.scale.is_finite() && s.scale > 0.0;
    let main = screens.iter().find(usable)?;
    let saved = saved.filter(Saved::is_sane);
    // The screen that holds the middle of the title bar: the part the user grabs.
    let home = saved.and_then(|s| {
        screens.iter().filter(usable).find(|screen| {
            let half = i64::from(physical(s.width, screen.scale, u32::MAX)) / 2;
            screen
                .work
                .contains(i64::from(s.x) + half, i64::from(s.y) + 1)
        })
    });
    let screen = home.unwrap_or(main);
    let work = screen.work;
    let (logical_w, logical_h) = saved.map_or_else(
        || {
            (
                default_side(
                    work.width,
                    screen.scale,
                    DEFAULT_SMALLEST.0,
                    DEFAULT_LARGEST.0,
                ),
                default_side(
                    work.height,
                    screen.scale,
                    DEFAULT_SMALLEST.1,
                    DEFAULT_LARGEST.1,
                ),
            )
        },
        |s| (s.width.max(MIN_SIZE.0), s.height.max(MIN_SIZE.1)),
    );
    let width = physical(logical_w, screen.scale, work.width);
    let height = physical(logical_h, screen.scale, work.height);
    let (x, y) = match (saved, home) {
        (Some(s), Some(_)) => (
            fit(s.x, width, work.x, work.width),
            fit(s.y, height, work.y, work.height),
        ),
        _ => (
            centered(width, work.x, work.width),
            centered(height, work.y, work.height),
        ),
    };
    Some(Placement {
        rect: Rect {
            x,
            y,
            width,
            height,
        },
        min: (
            physical(MIN_SIZE.0, screen.scale, work.width),
            physical(MIN_SIZE.1, screen.scale, work.height),
        ),
        maximized: saved.is_some_and(|s| s.maximized),
    })
}

/// The corner `(x, y)` if it is on `screen`, or the corner of that screen if it is on another one.
#[must_use]
pub fn corner_on(screen: &Rect, x: i32, y: i32) -> (i32, i32) {
    let within = |at: i32, from: i32, length: u32| {
        (i64::from(from)..i64::from(from) + i64::from(length)).contains(&i64::from(at))
    };
    if within(x, screen.x, screen.width) && within(y, screen.y, screen.height) {
        (x, y)
    } else {
        (screen.x, screen.y)
    }
}

/// The saved placement, or `None` if there is none or it cannot be trusted.
#[must_use]
pub fn load(data_dir: &Path) -> Option<Saved> {
    let file = std::fs::File::open(data_dir.join(FILE_NAME)).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return None;
    }
    serde_json::from_slice::<Saved>(&bytes)
        .ok()
        .filter(Saved::is_sane)
}

/// Remembers the placement.
///
/// # Errors
/// The file cannot be written.
pub fn save(data_dir: &Path, saved: &Saved) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(saved).map_err(std::io::Error::other)?;
    write_atomic(&data_dir.join(FILE_NAME), &bytes)
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    fn screen(x: i32, y: i32, width: u32, height: u32, scale: f64) -> Screen {
        Screen {
            work: Rect {
                x,
                y,
                width,
                height,
            },
            scale,
        }
    }

    fn inside(p: &Placement, s: &Screen) -> bool {
        let (r, w) = (p.rect, s.work);
        r.x >= w.x
            && r.y >= w.y
            && i64::from(r.x) + i64::from(r.width) <= i64::from(w.x) + i64::from(w.width)
            && i64::from(r.y) + i64::from(r.height) <= i64::from(w.y) + i64::from(w.height)
    }

    #[test]
    fn the_first_time_it_is_centered_and_fits_on_every_common_screen() {
        for (w, h) in [
            (1024, 768),
            (1280, 720),
            (1366, 768),
            (1920, 1080),
            (2560, 1440),
            (3440, 1440),
            (3840, 2160),
        ] {
            for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
                let s = screen(0, 0, w, h - 48, scale);
                let p = place(None, &[s]).expect("placement");
                assert!(inside(&p, &s), "{w}x{h} at {scale}: {p:?}");
                let left = p.rect.x;
                let right = i32::try_from(w - p.rect.width).unwrap() - left;
                assert!((left - right).abs() <= 1, "{w}x{h} at {scale}: {p:?}");
                assert!(p.min.0 <= p.rect.width && p.min.1 <= p.rect.height);
            }
        }
    }

    #[test]
    fn a_small_laptop_at_150_lowers_the_minimum_to_its_work_area() {
        let s = screen(0, 0, 1366, 720, 1.5);
        let p = place(None, &[s]).expect("placement");
        assert_eq!((p.rect.width, p.rect.height), (1366, 720));
        assert_eq!(p.min, (1366, 720));
    }

    #[test]
    fn the_default_grows_with_the_screen_up_to_a_limit() {
        let size = |w, h| {
            let p = place(None, &[screen(0, 0, w, h, 1.0)]).expect("placement");
            (p.rect.width, p.rect.height)
        };
        assert_eq!(size(1366, 720), (1100, 720));
        assert_eq!(size(1920, 1032), (1382, 743));
        assert_eq!(size(3840, 2112), (1440, 920));
    }

    #[test]
    fn it_comes_back_where_it_was_also_on_a_second_screen_to_the_left() {
        let screens = [
            screen(0, 0, 1920, 1032, 1.0),
            screen(-2560, -200, 2560, 1392, 1.25),
        ];
        let saved = Saved::new(-2000, 100, 1200.0, 800.0, true);
        let p = place(Some(saved), &screens).expect("placement");
        assert_eq!((p.rect.x, p.rect.y), (-2000, 100));
        assert_eq!((p.rect.width, p.rect.height), (1500, 1000));
        assert!(p.maximized);
    }

    #[test]
    fn a_screen_that_is_gone_centers_it_on_the_main_one() {
        let main = screen(0, 0, 1920, 1032, 1.0);
        let saved = Saved::new(4000, 300, 1200.0, 800.0, false);
        let p = place(Some(saved), &[main]).expect("placement");
        assert_eq!(p.rect.x, 360);
        assert_eq!((p.rect.width, p.rect.height), (1200, 800));
    }

    #[test]
    fn half_off_the_edge_or_too_large_is_brought_back_inside() {
        let main = screen(0, 0, 1366, 720, 1.0);
        for saved in [
            Saved::new(700, 500, 1100.0, 700.0, false),
            Saved::new(0, 0, 3000.0, 2000.0, false),
            Saved::new(-400, 10, 1100.0, 700.0, false),
        ] {
            let p = place(Some(saved), &[main]).expect("placement");
            assert!(inside(&p, &main), "{saved:?} -> {p:?}");
        }
    }

    #[test]
    fn nonsense_is_ignored() {
        let main = screen(0, 0, 1920, 1032, 1.0);
        let fresh = place(None, &[main]);
        for bad in [
            Saved::new(0, 0, f64::NAN, 700.0, false),
            Saved::new(0, 0, 0.0, 700.0, false),
            Saved::new(0, 0, 1e9, 700.0, true),
            Saved {
                version: 9,
                ..Saved::new(5, 5, 1100.0, 700.0, true)
            },
        ] {
            assert_eq!(place(Some(bad), &[main]), fresh);
        }
        assert_eq!(place(None, &[]), None);
        assert_eq!(place(None, &[screen(0, 0, 0, 0, 1.0)]), None);
        let extreme = Saved::new(i32::MAX, i32::MIN, 1100.0, 700.0, false);
        assert!(inside(&place(Some(extreme), &[main]).expect("p"), &main));
    }

    #[test]
    fn a_window_maximized_on_another_screen_goes_back_to_that_screen() {
        let second = Rect {
            x: 1920,
            y: 0,
            width: 2560,
            height: 1440,
        };
        assert_eq!(corner_on(&second, 300, 200), (1920, 0));
        assert_eq!(corner_on(&second, 2000, 100), (2000, 100));
        assert_eq!(corner_on(&second, 1920 + 2560, 100), (1920, 0));
    }

    #[test]
    fn it_is_saved_and_read_back_and_a_damaged_file_is_ignored() {
        let dir = tempfile::tempdir().expect("dir");
        assert_eq!(load(dir.path()), None);
        let saved = Saved::new(-12, 34, 1200.5, 800.0, true);
        save(dir.path(), &saved).expect("save");
        assert_eq!(load(dir.path()), Some(saved));
        for bad in [
            "".to_owned(),
            "{}".to_owned(),
            r#"{"version":1,"x":1,"y":1,"width":0,"height":1,"maximized":false}"#.to_owned(),
            " ".repeat(5000),
        ] {
            std::fs::write(dir.path().join(FILE_NAME), bad).expect("write");
            assert_eq!(load(dir.path()), None);
        }
    }
}
