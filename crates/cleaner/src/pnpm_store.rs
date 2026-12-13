//! `pnpm store prune` on the store the user picked, not on the one pnpm would pick (REQ-012).
//!
//! Without help pnpm prunes the store of the drive it runs on, and only the format of its own
//! major version: pnpm 11 reads `v11` and never looks at a `v10` left by pnpm 10. So the store
//! of the candidate goes in `--store-dir`, with its version folder, and [`crate::command`] looks
//! for a pnpm that reads that format. [`hold`] refuses a store that is a link to another folder:
//! pnpm deletes the files in it that have no other hard link, whatever they are.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use spacewise_rules::model::{Rule, ToolId};

use crate::child_env::{BlockKind, Blocked};
use crate::verify::final_path::{attributes, open_no_follow, path_of};
use crate::verify::reason::make;

/// The option that names the store.
pub const STORE_FLAG: &str = "--store-dir";
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
/// Folders of a store whose content pnpm deletes. `tmp` is left out: pnpm removes it whole,
/// without following links, and could not while it is held.
const PRUNED: [&str; 3] = ["files", "index", "links"];

/// Version of the store format of `path` (`v10` is 10), only when it is where pnpm keeps its
/// stores: `X:\.pnpm-store\vN` or `...\pnpm\store\vN`. Any other folder is never a store, so no
/// path from a plan file can send pnpm to empty it.
#[must_use]
pub fn format_of(path: &str) -> Option<u32> {
    let lower = path.to_ascii_lowercase();
    let (drive, rest) = lower.split_once(":\\")?;
    if drive.len() != 1 || !drive.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let parts: Vec<&str> = rest.split('\\').collect();
    if parts
        .iter()
        .any(|p| matches!(*p, "" | "." | "..") || p.contains(['/', ':']))
    {
        return None;
    }
    let ([".pnpm-store", _] | [.., "pnpm", "store", _]) = parts.as_slice() else {
        return None;
    };
    // Exactly as pnpm writes it: given `V10` or `v010` it would work in a `v10` inside.
    match path.rsplit('\\').next()? {
        "v3" => Some(3),
        "v10" => Some(10),
        "v11" => Some(11),
        _ => None,
    }
}

/// The arguments of `rule` for the candidate at `path`: the fixed ones and, for a pnpm store,
/// which one. A store that pnpm would not read as such is named too, so that it is refused
/// instead of cleaning another one. Only the metadata cache (`pnpm-cache`) has no store.
#[must_use]
pub fn argv_for(rule: &Rule, path: &str) -> Vec<String> {
    let mut argv = rule.argv.clone().unwrap_or_default();
    if rule.program == Some(ToolId::Pnpm) && !path.to_ascii_lowercase().ends_with(r"\pnpm-cache") {
        argv.push(STORE_FLAG.to_owned());
        argv.push(path.to_owned());
    }
    argv
}

/// The store named in `argv` and its format.
#[must_use]
pub fn store_of(tool: ToolId, argv: &[String]) -> Option<(&Path, u32)> {
    if tool != ToolId::Pnpm {
        return None;
    }
    let at = argv.iter().position(|a| a == STORE_FLAG)?;
    let path = argv.get(at + 1)?;
    Some((Path::new(path), format_of(path)?))
}

/// The pnpm that is missing for `argv`, for the sentence of the screen.
#[must_use]
pub fn missing(tool: ToolId, argv: &[String]) -> Option<String> {
    let at = argv.iter().position(|a| a == STORE_FLAG)?;
    Some(match store_of(tool, argv) {
        Some((_, 3)) => "pnpm 9".to_owned(),
        Some((_, format)) => format!("pnpm {format}"),
        None => format!("pnpm ({})", argv.get(at + 1)?.rsplit('\\').next()?),
    })
}

/// Whether pnpm `major` reads stores of `format`. Only the checked pairs: with any other, pnpm
/// adds its own folder to the path and empties that one, which nobody looked at.
#[must_use]
pub const fn reads(major: u32, format: u32) -> bool {
    match format {
        3 => major >= 5 && major <= 9,
        10 | 11 => major == format,
        _ => false,
    }
}

/// Whether the store and the folders pnpm empties are real folders, for the preview: nothing is
/// created or kept open.
///
/// # Errors
/// One of them is a link or cannot be opened.
pub fn check(store: &Path) -> Result<(), Blocked> {
    open_real(store)?;
    for name in PRUNED {
        let dir = store.join(name);
        match dir.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            _ => drop(open_real(&dir)?),
        }
    }
    Ok(())
}

/// What [`hold`] keeps until pnpm ends. The folders it had to create go away with it.
#[derive(Debug, Default)]
pub struct HeldStore {
    files: Vec<File>,
    created: Vec<PathBuf>,
}

impl Drop for HeldStore {
    fn drop(&mut self) {
        // The markers delete themselves on close; then the folders are empty again, or pnpm's.
        self.files.clear();
        for dir in &self.created {
            let _ = std::fs::remove_dir(dir);
        }
    }
}

/// Opens the store and the folders pnpm empties, without following links, and checks that each
/// one is where its path says. While this lives nobody can swap them for a link: a folder that
/// is missing is created, and each one has a file open inside, because Windows only turns an
/// empty folder into a link.
///
/// # Errors
/// The store, or one of those folders, is a link or cannot be held.
pub fn hold(store: &Path) -> Result<HeldStore, Blocked> {
    let mut held = HeldStore::default();
    held.files.push(open_real(store)?);
    for name in PRUNED {
        let dir = store.join(name);
        match std::fs::create_dir(&dir) {
            Ok(()) => held.created.push(dir.clone()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(refused(&dir)),
        }
        held.files.push(open_real(&dir)?);
        // pnpm only looks at the folders in here, so it never touches this file.
        let marker = dir.join(format!(".spacewise-{}", std::process::id()));
        let file = create_marker(&marker).map_err(|_| refused(&dir))?;
        let real = path_of(&file).map_err(|_| refused(&dir))?;
        held.files.push(file);
        if !same(&real, &marker) {
            return Err(refused(&dir));
        }
    }
    Ok(held)
}

#[cfg(windows)]
fn create_marker(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const DELETE: u32 = 0x0001_0000;
    const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .access_mode(GENERIC_WRITE | DELETE)
        .share_mode(crate::verify::final_path::SHARE_READ_ONLY)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
        .open(path)
}

#[cfg(not(windows))]
fn create_marker(path: &Path) -> io::Result<File> {
    File::create_new(path)
}

fn refused(dir: &Path) -> Blocked {
    Blocked {
        kind: BlockKind::Store,
        path: dir.to_path_buf(),
        reason: make("store_moved", &[("path", &dir.to_string_lossy())]),
    }
}

fn open_real(dir: &Path) -> Result<File, Blocked> {
    let file = open_no_follow(dir, true).map_err(|_| refused(dir))?;
    let meta = file.metadata().map_err(|_| refused(dir))?;
    let real = path_of(&file).map_err(|_| refused(dir))?;
    if !meta.is_dir() || attributes(&meta) & FILE_ATTRIBUTE_REPARSE_POINT != 0 || !same(&real, dir)
    {
        return Err(refused(dir));
    }
    Ok(file)
}

fn same(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| -> PathBuf { PathBuf::from(p.to_string_lossy().to_lowercase()) };
    norm(a) == norm(b)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn only_a_version_folder_names_a_store() {
        assert_eq!(format_of(r"D:\.pnpm-store\v10"), Some(10));
        assert_eq!(format_of(r"D:\.pnpm-store\v3"), Some(3));
        assert_eq!(format_of(r"C:\data\pnpm\store\v11"), Some(11));
        for other in [
            r"C:\pnpm-cache",
            r"D:\.pnpm-store\v",
            r"D:\.pnpm-store\v1x",
            r"D:\.pnpm-store\v10\files",
            r"D:\.pnpm-store\v12",
            r"D:\.pnpm-store\V10",
            r"D:\.pnpm-store\v010",
            r"D:\docs\v10",
            r"D:\x\.pnpm-store\v10",
            r"D:\docs\..\.pnpm-store\v10",
            r"C:\x\pnpm\store\..\v10",
            r"\\server\share\pnpm\store\v10",
        ] {
            assert_eq!(format_of(other), None, "{other}");
        }
    }

    #[test]
    fn each_format_is_read_by_its_own_pnpm() {
        for (major, format, yes) in [
            (10, 10, true),
            (11, 10, false),
            (11, 11, true),
            (12, 11, false),
            (10, 11, false),
            (9, 3, true),
            (11, 3, false),
            (11, 7, false),
        ] {
            assert_eq!(reads(major, format), yes, "pnpm {major}, v{format}");
        }
    }

    #[test]
    fn only_the_pnpm_rule_gets_the_store() {
        let set = spacewise_rules::load::load_embedded().unwrap();
        let rule = |id: &str| set.active().find(|r| r.id == id).unwrap();
        assert_eq!(
            argv_for(rule("pnpm-store-prune"), r"D:\.pnpm-store\v10"),
            ["store", "prune", "--store-dir", r"D:\.pnpm-store\v10"]
        );
        assert_eq!(
            argv_for(rule("pnpm-store-prune"), r"C:\x\pnpm-cache"),
            ["store", "prune"]
        );
        // Named, and not a store that any pnpm reads: it is refused, never swapped for another.
        let odd = argv_for(rule("pnpm-store-prune"), r"D:\.pnpm-store\v12");
        assert_eq!(odd.len(), 4);
        assert!(store_of(ToolId::Pnpm, &odd).is_none());
        assert_eq!(missing(ToolId::Pnpm, &odd).unwrap(), "pnpm (v12)");
        let uv = rule("uv-cache");
        assert_eq!(argv_for(uv, r"C:\x\v10"), uv.argv.clone().unwrap());
    }

    #[cfg(windows)]
    #[test]
    fn a_store_that_links_elsewhere_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let root = path_of(&open_no_follow(dir.path(), true).unwrap()).unwrap();
        let (store, docs) = (root.join("v10"), root.join("docs"));
        std::fs::create_dir_all(store.join("files")).unwrap();
        std::fs::create_dir_all(docs.join("a")).unwrap();
        check(&store).unwrap();

        let junction = |link: &Path, target: &Path| {
            let ok = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .args([link, target])
                .output()
                .unwrap();
            assert!(ok.status.success());
        };
        // While it is held, the folders that were missing cannot become a link.
        let held = hold(&store).unwrap();
        let links = store.join("links");
        assert!(std::fs::remove_dir_all(&links).is_err());
        assert!(std::fs::rename(&links, store.join("old")).is_err());
        assert!(std::fs::rename(&store, root.join("old")).is_err());
        assert!(std::fs::read_dir(&links).unwrap().count() == 1);
        drop(held);
        assert!(!links.exists(), "what it created is gone");
        assert_eq!(std::fs::read_dir(store.join("files")).unwrap().count(), 0);

        // A folder inside the store, the store itself and a folder above it.
        junction(&store.join("links"), &docs);
        assert_eq!(check(&store).unwrap_err().path, links);
        assert_eq!(hold(&store).unwrap_err().path, links);
        assert_eq!(std::fs::read_dir(&docs).unwrap().count(), 1, "untouched");
        junction(&root.join("v11"), &docs);
        assert!(hold(&root.join("v11")).is_err());
        std::fs::create_dir(docs.join("v10")).unwrap();
        junction(&root.join("up"), &docs);
        assert!(hold(&root.join("up").join("v10")).is_err());
    }
}
