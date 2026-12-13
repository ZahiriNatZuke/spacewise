//! Categories of the volume bar (REQ-011, REQ-014) and the name-based rules
//! that assign one to every node.
//!
//! The rules look only at one name at a time (a directory or an extension);
//! a directory without a rule inherits its parent's category, so the colour
//! is spread by subfolders: `Users` stays «Otros» while `Users\x\Documents`
//! is «Archivos personales» and `AppData\Local\Temp` is «Temporales y cachés».

use serde::Serialize;

/// Category of a node or segment of the bar. The `serde` names are the keys
/// of `design/palette.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize)]
#[serde(rename_all = "lowercase")]
#[repr(u8)]
pub enum Category {
    /// Juegos.
    Games,
    /// Aplicaciones.
    Apps,
    /// Sistema.
    System,
    /// Desarrollo.
    Dev,
    /// Otros (default).
    #[default]
    Other,
    /// Temporales y cachés.
    Cache,
    /// Archivos personales.
    Personal,
    /// Nube.
    Cloud,
    /// Sistema y no contabilizado (volume level only).
    Unaccounted,
    /// Libre (volume level only).
    Free,
}

impl Category {
    /// The ten segments of the bar, in bar order (`barOrder` of
    /// `design/palette.json`, then the two volume-level segments).
    pub const BAR_ORDER: [Self; 10] = [
        Self::Games,
        Self::Apps,
        Self::System,
        Self::Dev,
        Self::Other,
        Self::Cache,
        Self::Personal,
        Self::Cloud,
        Self::Unaccounted,
        Self::Free,
    ];

    /// Position among [`Self::BAR_ORDER`].
    #[must_use]
    pub const fn bar_index(self) -> usize {
        self as usize
    }
}

fn fold(c: u16) -> u16 {
    if (u16::from(b'A')..=u16::from(b'Z')).contains(&c) {
        c + 32
    } else {
        c
    }
}

/// ASCII case-insensitive equality of a UTF-16 name with a lowercase pattern.
fn eq_ci(name: &[u16], lower: &str) -> bool {
    name.len() == lower.len()
        && name
            .iter()
            .zip(lower.bytes())
            .all(|(&c, b)| fold(c) == u16::from(b))
}

fn starts_ci(name: &[u16], lower: &str) -> bool {
    name.len() >= lower.len()
        && name
            .iter()
            .zip(lower.bytes())
            .all(|(&c, b)| fold(c) == u16::from(b))
}

fn any_eq(name: &[u16], list: &[&str]) -> bool {
    list.iter().any(|p| eq_ci(name, p))
}

/// Lowercase ASCII extension of `name` (at most 8 characters).
fn extension(name: &[u16]) -> Option<([u8; 8], usize)> {
    let dot = name.iter().rposition(|&c| c == u16::from(b'.'))?;
    let ext = name.get(dot + 1..)?;
    if ext.is_empty() || ext.len() > 8 {
        return None;
    }
    let mut buf = [0u8; 8];
    for (slot, &c) in buf.iter_mut().zip(ext) {
        *slot = u8::try_from(fold(c)).ok().filter(u8::is_ascii)?;
    }
    Some((buf, ext.len()))
}

const GAMES: &[&str] = &[
    "steamapps",
    "epic games",
    "gog games",
    "riot games",
    "battle.net",
    "xboxgames",
    "ubisoft game launcher",
    "origin games",
    "ea games",
];
const SYSTEM: &[&str] = &[
    "windows",
    "system volume information",
    "recovery",
    "$winreagent",
    "$sysreset",
    "pagefile.sys",
    "hiberfil.sys",
    "swapfile.sys",
    "winsxs",
    "driverstore",
];
const APPS: &[&str] = &[
    "program files",
    "program files (x86)",
    "windowsapps",
    "programdata",
    // Per-user data and installs of the apps (`AppData\Local\Programs`, `Roaming`): without it
    // all of a user's AppData counted as «Otros».
    "appdata",
];
const DEV: &[&str] = &[
    "node_modules",
    ".git",
    ".cargo",
    ".rustup",
    ".nuget",
    ".gradle",
    ".m2",
    ".pnpm-store",
    ".docker",
    ".android",
    "repos",
    "target",
    "venv",
    ".venv",
    ".npm",
    ".vscode",
    ".conda",
    "anaconda3",
    "miniconda3",
    ".pyenv",
    ".bun",
    ".deno",
];
const CACHE: &[&str] = &[
    "temp",
    "tmp",
    "cache",
    "caches",
    "gpucache",
    "code cache",
    "shadercache",
    "d3dscache",
    "crashdumps",
    "crashpad",
    "inetcache",
    "prefetch",
    "softwaredistribution",
    "$recycle.bin",
    "temporary internet files",
    "__pycache__",
    "windows.old",
];
const PERSONAL: &[&str] = &[
    "documents",
    "pictures",
    "videos",
    "music",
    "downloads",
    "desktop",
    "saved games",
];
const CLOUD: &[&str] = &[
    "dropbox",
    "google drive",
    "icloud drive",
    "iclouddrive",
    "box",
];

const CACHE_EXT: &[&str] = &["tmp", "dmp", "etl", "log", "bak"];
const PERSONAL_EXT: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "heic", "raw", "mp4", "mkv", "mov", "avi", "mp3", "flac", "wav",
    "doc", "docx", "xls", "xlsx", "ppt", "pptx", "pdf", "txt",
];

/// Category a directory gets from its own name, or `None` when no rule names it
/// (it then inherits its parent's category).
#[must_use]
pub fn dir_rule(name: &[u16]) -> Option<Category> {
    if any_eq(name, CACHE) {
        Some(Category::Cache)
    } else if any_eq(name, GAMES) {
        Some(Category::Games)
    } else if any_eq(name, SYSTEM) {
        Some(Category::System)
    } else if any_eq(name, APPS) {
        Some(Category::Apps)
    } else if any_eq(name, DEV) {
        Some(Category::Dev)
    } else if any_eq(name, PERSONAL) {
        Some(Category::Personal)
    } else if any_eq(name, CLOUD) || starts_ci(name, "onedrive") {
        Some(Category::Cloud)
    } else {
        None
    }
}

/// Category a direct child of the scan root shows whatever its contents weigh, or `None` when
/// it takes the dominant category of its bytes like any folder without a rule.
///
/// `Users` holds every profile: the documents of each person next to the data of their apps
/// (`AppData`) and their caches. Naming it after whichever of those weighs most («Aplicaciones»)
/// reads as wrong, so it is shown as the personal files it is. Only the label of the folder
/// changes: the files inside keep their own category, so the bar is the same.
#[must_use]
pub fn top_level_dir_label(name: &[u16]) -> Option<Category> {
    eq_ci(name, "users").then_some(Category::Personal)
}

/// Category of a directory named `name` whose parent has `parent`.
#[must_use]
pub fn classify_dir(parent: Category, name: &[u16]) -> Category {
    dir_rule(name).unwrap_or(parent)
}

/// Category of a file named `name` inside a directory of category `parent`.
/// Only system files, temporary-looking extensions and, where nothing more
/// specific applies, media and documents override the parent.
#[must_use]
pub fn classify_file(parent: Category, name: &[u16]) -> Category {
    if any_eq(name, SYSTEM) {
        return Category::System;
    }
    let Some((buf, len)) = extension(name) else {
        return parent;
    };
    let ext = &buf[..len];
    let is = |list: &[&str]| list.iter().any(|e| e.as_bytes() == ext);
    if is(CACHE_EXT) && matches!(parent, Category::Other | Category::System) {
        Category::Cache
    } else if parent == Category::Other && is(PERSONAL_EXT) {
        Category::Personal
    } else {
        parent
    }
}

/// Category of a scan root from its last path component (`C:\` gives
/// [`Category::Other`]).
#[must_use]
pub fn classify_root(path: &[u16]) -> Category {
    let last = path
        .rsplit(|&c| c == u16::from(b'\\') || c == u16::from(b'/'))
        .find(|part| !part.is_empty());
    match last {
        Some(name) => classify_dir(Category::Other, name),
        None => Category::Other,
    }
}

/// The bar of one volume: bytes per segment (REQ-011, REQ-014).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct VolumeBreakdown {
    /// Capacity of the volume.
    pub capacity: u64,
    /// Bytes per segment, indexed by [`Category::bar_index`].
    pub bytes: [u64; 10],
    /// The scan found more than Windows reports as used: categories stay as
    /// scanned, `free` shrinks, and the identity fails if the scan also
    /// exceeds the capacity.
    pub scanned_exceeds_used: bool,
}

impl VolumeBreakdown {
    /// Builds the bar: `scanned` are the bytes per node category (the first
    /// eight segments of [`Category::BAR_ORDER`]), `used` is what Windows
    /// reports as used (capacity minus free).
    ///
    /// `sum(categories) + unaccounted + free == capacity` whenever
    /// `scanned_total <= used <= capacity`; the gap between `used` and the
    /// scan becomes [`Category::Unaccounted`].
    #[must_use]
    pub fn compute(scanned: &[u64; 8], capacity: u64, used: u64) -> Self {
        let mut bytes = [0u64; 10];
        let mut total = 0u64;
        for (slot, &v) in bytes.iter_mut().zip(scanned) {
            *slot = v;
            total = total.saturating_add(v);
        }
        let used = used.min(capacity);
        bytes[Category::Unaccounted.bar_index()] = used.saturating_sub(total);
        bytes[Category::Free.bar_index()] = capacity.saturating_sub(used.max(total));
        Self {
            capacity,
            bytes,
            scanned_exceeds_used: total > used,
        }
    }

    /// Bytes of one segment.
    #[must_use]
    pub fn get(&self, c: Category) -> u64 {
        self.bytes[c.bar_index()]
    }

    /// Sum of all ten segments.
    #[must_use]
    pub fn total(&self) -> u64 {
        self.bytes.iter().fold(0u64, |a, &b| a.saturating_add(b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn directory_rules_are_case_insensitive_and_inherit() {
        let o = Category::Other;
        assert_eq!(classify_dir(o, &w("STEAMAPPS")), Category::Games);
        assert_eq!(classify_dir(o, &w("Program Files")), Category::Apps);
        assert_eq!(classify_dir(o, &w("Windows")), Category::System);
        assert_eq!(classify_dir(o, &w("node_modules")), Category::Dev);
        assert_eq!(classify_dir(o, &w("Documents")), Category::Personal);
        assert_eq!(classify_dir(o, &w("OneDrive - Acme")), Category::Cloud);
        assert_eq!(classify_dir(o, &w("Temp")), Category::Cache);
        assert_eq!(classify_dir(Category::Games, &w("Bin")), Category::Games);
        assert_eq!(classify_dir(o, &w("AppData")), Category::Apps);
        assert_eq!(classify_dir(o, &w(".npm")), Category::Dev);
    }

    #[test]
    fn caches_inside_appdata_stay_caches() {
        let appdata = classify_dir(Category::Other, &w("AppData"));
        let local = classify_dir(appdata, &w("Local"));
        assert_eq!(local, Category::Apps);
        assert_eq!(classify_dir(local, &w("Temp")), Category::Cache);
    }

    #[test]
    fn cache_inside_a_game_is_still_cache() {
        assert_eq!(
            classify_dir(Category::Games, &w("ShaderCache")),
            Category::Cache
        );
    }

    #[test]
    fn file_extensions_override_only_when_nothing_specific_applies() {
        let o = Category::Other;
        assert_eq!(classify_file(o, &w("a.TMP")), Category::Cache);
        assert_eq!(classify_file(o, &w("a.JPG")), Category::Personal);
        assert_eq!(classify_file(Category::Apps, &w("a.jpg")), Category::Apps);
        assert_eq!(classify_file(o, &w("pagefile.sys")), Category::System);
        assert_eq!(classify_file(Category::Dev, &w("noext")), Category::Dev);
        assert_eq!(classify_file(o, &w("a.verylongextension")), o);
    }

    #[test]
    fn root_uses_its_last_component() {
        assert_eq!(
            classify_root(&w(r"C:\Users\usuario\Documents")),
            Category::Personal
        );
        assert_eq!(classify_root(&w(r"C:\")), Category::Other);
        assert_eq!(classify_root(&w(r"D:\Games\steamapps\")), Category::Games);
    }

    #[test]
    fn bar_adds_up_to_the_capacity() {
        let scanned = [10, 20, 30, 40, 50, 60, 70, 80];
        let b = VolumeBreakdown::compute(&scanned, 1000, 600);
        assert_eq!(b.get(Category::Unaccounted), 600 - 360);
        assert_eq!(b.get(Category::Free), 400);
        assert_eq!(b.total(), 1000);
        assert!(!b.scanned_exceeds_used);
    }

    #[test]
    fn scan_above_used_keeps_categories_and_flags_it() {
        let b = VolumeBreakdown::compute(&[500, 0, 0, 0, 0, 0, 0, 0], 1000, 400);
        assert_eq!(b.get(Category::Unaccounted), 0);
        assert_eq!(b.get(Category::Free), 500);
        assert!(b.scanned_exceeds_used);
    }

    #[test]
    fn bar_order_matches_discriminants() {
        for (i, c) in Category::BAR_ORDER.iter().enumerate() {
            assert_eq!(c.bar_index(), i);
        }
    }
}
