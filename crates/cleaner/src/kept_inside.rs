//! What must stay inside a folder that something else empties whole (REQ-001 of the 0.8.1 review).
//!
//! A tool, or the elevated helper, knows nothing of the user's exclusions nor (the tool) of the
//! protected list, so it runs only when its folder holds nothing of the kind. The scan of the plan
//! is not enough: something may have been created or excluded since. The folder is read again from
//! the disk, right before the launch, by the app and by the CLI.
//!
//! Inside the folder of a tool only a protected place counts (a cloud folder, a personal folder).
//! A name protected anywhere (`.git`, `secrets`, `.env`) came with a package: it is the content
//! the tool deletes. The folder itself takes the full check.
//!
//! Folders are opened only to be listed, links are never entered and cloud files are judged by
//! their name, never opened. The walk stops at the first thing that must stay.

#![cfg(windows)]

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use spacewise_rules::exclusions::ExclusionSet;
use spacewise_rules::matcher::{PatternMatcher, component_matches};
use spacewise_rules::normalize::{ShortNames, UpCase, normalize};
use spacewise_rules::protected::ProtectedSet;
use spacewise_scanner::reparse::ATTR_DIRECTORY;
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, SYNCHRONIZE,
};

use crate::ffi::dispose::{self, DirEntry};
use crate::ffi::{file_info, final_path};
use crate::verify::final_path::strip_verbatim;
use crate::walk_delete::{is_cloud_entry, is_plain_dir};

/// Why a folder cannot be emptied whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeptInside {
    /// It is, or holds, something the user excluded.
    Excluded,
    /// It is protected, or holds a protected place.
    Protected,
    /// Part of it could not be read: nobody can say what it holds.
    Unreadable,
}

/// What to do with one path of the walk.
enum Verdict {
    Stop(KeptInside),
    Enter,
    /// Nothing below it can matter.
    Pass,
}

/// What `folder` holds on the disk, now, that a tool must not delete; `None` when it can empty it,
/// or when the folder is not there. When `cancelled()` turns true the answer is
/// [`KeptInside::Unreadable`].
#[must_use]
pub fn kept_inside(
    protected: &ProtectedSet,
    exclusions: &ExclusionSet,
    (upcase, short): (&dyn UpCase, &dyn ShortNames),
    folder: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Option<KeptInside> {
    walk(folder, cancelled, &|path, is_root| {
        let Ok(path) = normalize(&path.to_string_lossy(), upcase, short) else {
            return Verdict::Stop(KeptInside::Protected);
        };
        let is_protected = if is_root {
            protected.is_protected_normalized(&path)
        } else {
            protected.is_place_protected_normalized(&path)
        };
        if exclusions.is_excluded(&path) {
            Verdict::Stop(KeptInside::Excluded)
        } else if is_protected {
            Verdict::Stop(KeptInside::Protected)
        } else {
            Verdict::Enter
        }
    })
}

/// Whether anything `pattern` designates on the disk, now, is excluded or holds something excluded.
/// Only the folders where an exclusion can still match are opened, so one that cannot be read
/// counts only then.
#[must_use]
pub fn excluded_in_pattern(
    exclusions: &ExclusionSet,
    upcase: &dyn UpCase,
    short: &dyn ShortNames,
    pattern: &PatternMatcher,
) -> Option<KeptInside> {
    if exclusions.is_empty() {
        return None;
    }
    let judge = |path: &Path| match normalize(&path.to_string_lossy(), upcase, short) {
        Err(_) => Verdict::Stop(KeptInside::Excluded),
        Ok(path) if exclusions.is_excluded(&path) => Verdict::Stop(KeptInside::Excluded),
        Ok(path) if exclusions.can_match_below(&path) => Verdict::Enter,
        Ok(_) => Verdict::Pass,
    };
    let mut found = vec![PathBuf::from(pattern.root().as_str())];
    for component in pattern.rest() {
        let mut next = Vec::new();
        for dir in found {
            // Any match below is out of reach of every exclusion.
            if matches!(judge(&dir), Verdict::Pass) {
                continue;
            }
            let entries = match open_folder(&dir) {
                Ok(Some(folder)) => dispose::list_dir(&folder),
                Ok(None) => continue,
                Err(e) => Err(e),
            };
            match entries {
                Ok(entries) => next.extend(
                    entries
                        .iter()
                        .filter(|e| !e.is_dot())
                        .map(entry_name)
                        .filter(|name| {
                            component_matches(component, &upcase.upper(&name.to_string_lossy()))
                        })
                        .map(|name| dir.join(name)),
                ),
                Err(e) if gone(&e) => {}
                Err(_) => return Some(KeptInside::Unreadable),
            }
        }
        found = next;
    }
    found
        .iter()
        .find_map(|path| walk(path, &|| false, &|path, _| judge(path)))
}

fn gone(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::NotFound
}

fn entry_name(entry: &DirEntry) -> OsString {
    OsString::from_wide(&entry.name)
}

/// Opens `path` as itself, only to list it; `None` when it is not a real folder.
fn open_folder(path: &Path) -> io::Result<Option<File>> {
    if !is_plain_dir(fs::symlink_metadata(path)?.file_attributes()) {
        return Ok(None);
    }
    OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY.0 | FILE_READ_ATTRIBUTES.0 | SYNCHRONIZE.0)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
        .map(Some)
}

struct Frame {
    folder: File,
    /// The path it was asked by and, when another folder on the way is a link, the real one.
    paths: Vec<PathBuf>,
    entries: std::vec::IntoIter<DirEntry>,
}

/// Judges a path; the flag says whether it is the folder the walk started from.
type Judge<'a> = &'a dyn Fn(&Path, bool) -> Verdict;

/// The first verdict that stops, for any of the names of an entry; else whether to enter it.
fn judge_all(judge: Judge<'_>, paths: &[PathBuf]) -> Verdict {
    let mut out = Verdict::Pass;
    for path in paths {
        match judge(path, false) {
            Verdict::Stop(why) => return Verdict::Stop(why),
            Verdict::Enter => out = Verdict::Enter,
            Verdict::Pass => {}
        }
    }
    out
}

fn walk(root: &Path, cancelled: &dyn Fn() -> bool, judge: Judge<'_>) -> Option<KeptInside> {
    match judge(root, true) {
        Verdict::Stop(why) => return Some(why),
        Verdict::Pass => return None,
        Verdict::Enter => {}
    }
    let opened = open_folder(root).and_then(|folder| {
        let Some(folder) = folder else {
            return Ok(None);
        };
        let real = strip_verbatim(&final_path::final_path(&folder)?);
        let entries = dispose::list_dir(&folder)?;
        Ok(Some((folder, real, entries)))
    });
    let (folder, real, entries) = match opened {
        Ok(Some(opened)) => opened,
        // A single file or a link: its own name was all there was to judge.
        Ok(None) => return None,
        Err(e) if gone(&e) => return None,
        Err(_) => return Some(KeptInside::Unreadable),
    };
    let mut paths = vec![root.to_path_buf()];
    if !real
        .as_os_str()
        .eq_ignore_ascii_case(strip_verbatim(root).as_os_str())
    {
        if let Verdict::Stop(why) = judge(&real, true) {
            return Some(why);
        }
        paths.push(real);
    }
    let mut stack = vec![Frame {
        folder,
        paths,
        entries: entries.into_iter(),
    }];
    // Depth first: the open handles are only the chain down to the folder being read.
    while let Some(top) = stack.last_mut() {
        let Some(entry) = top.entries.next() else {
            stack.pop();
            continue;
        };
        if entry.is_dot() {
            continue;
        }
        if cancelled() {
            return Some(KeptInside::Unreadable);
        }
        let name = entry_name(&entry);
        let paths: Vec<PathBuf> = top.paths.iter().map(|dir| dir.join(&name)).collect();
        match judge_all(judge, &paths) {
            Verdict::Stop(why) => return Some(why),
            Verdict::Pass => continue,
            Verdict::Enter => {}
        }
        // A folder that is only in the cloud would download its listing.
        if entry.attributes & ATTR_DIRECTORY != 0
            && is_cloud_entry(entry.attributes, entry.reparse_tag)
        {
            return Some(KeptInside::Unreadable);
        }
        if !is_plain_dir(entry.attributes) {
            continue;
        }
        let listed = dispose::open_child_for_listing(&top.folder, &entry.name).and_then(|child| {
            // What counts is what the handle says now, not the listing.
            let (attributes, _) = file_info::attribute_tag(&child)?;
            if !is_plain_dir(attributes) {
                return Ok(None);
            }
            let entries = dispose::list_dir(&child)?;
            Ok(Some((child, entries)))
        });
        match listed {
            Ok(Some((folder, entries))) => stack.push(Frame {
                folder,
                paths,
                entries: entries.into_iter(),
            }),
            Ok(None) => {}
            Err(e) if gone(&e) => {}
            Err(_) => return Some(KeptInside::Unreadable),
        }
    }
    None
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use spacewise_rules::matcher::Piece;
    use spacewise_rules::normalize::{NoShortNames, UnicodeUpCase, normalize_basic};
    use spacewise_rules::protected::{FixedSyncRoots, MapEnv};

    fn text(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    fn exclude(patterns: &[String]) -> ExclusionSet {
        ExclusionSet::compile(patterns, &MapEnv::new(&[]), &UnicodeUpCase, &NoShortNames).unwrap()
    }

    fn check(folder: &Path, patterns: &[String]) -> Option<KeptInside> {
        check_synced(folder, patterns, &[])
    }

    /// [`check`] with cloud folders in `synced`: protected for where they are.
    fn check_synced(folder: &Path, patterns: &[String], synced: &[&Path]) -> Option<KeptInside> {
        let protected = ProtectedSet::build_basic(
            &MapEnv::new(&[("USERPROFILE", r"C:\Users\usuario")]),
            &FixedSyncRoots(synced.iter().map(|path| text(path)).collect()),
        );
        let names: (&dyn UpCase, &dyn ShortNames) = (&UnicodeUpCase, &NoShortNames);
        kept_inside(&protected, &exclude(patterns), names, folder, &|| false)
    }

    /// `cache\a\b\c.bin` in a temporary folder.
    fn cache() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("cache");
        fs::create_dir_all(cache.join(r"a\b")).unwrap();
        fs::write(cache.join(r"a\b\c.bin"), b"x").unwrap();
        (tmp, cache)
    }

    fn junction(link: &Path, target: &Path) {
        let done = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .unwrap();
        assert!(done.status.success());
    }

    #[test]
    fn it_says_what_stays_at_any_depth() {
        let (_tmp, cache) = cache();
        assert_eq!(check(&cache, &[]), None);
        assert_eq!(check(&cache, &[r"D:\other".to_owned()]), None);
        let deep = text(&cache.join(r"a\b\c.bin"));
        assert_eq!(check(&cache, &[deep]), Some(KeptInside::Excluded));
        assert_eq!(check(&cache, &[text(&cache)]), Some(KeptInside::Excluded));
        let synced = cache.join(r"a\b");
        assert_eq!(
            check_synced(&cache, &[], &[&synced]),
            Some(KeptInside::Protected)
        );
        // An exclusion is what the person can change: it is said first.
        assert_eq!(
            check_synced(&cache, &[text(&synced)], &[&synced]),
            Some(KeptInside::Excluded)
        );
    }

    // They are the content of the tool; a folder with one of those names is not emptied, though.
    #[test]
    fn a_name_protected_anywhere_counts_for_the_folder_and_not_for_what_it_holds() {
        let (_tmp, cache) = cache();
        for dir in [r"a\.git", r"a\secrets", r"a\.ssh", r"steamapps\common"] {
            fs::create_dir_all(cache.join(dir)).unwrap();
        }
        fs::write(cache.join(r"a\.env.local"), b"x").unwrap();
        assert_eq!(check(&cache, &[]), None);
        assert_eq!(
            check(&cache.join(r"a\secrets"), &[]),
            Some(KeptInside::Protected)
        );
        assert_eq!(
            check(&cache.join(r"a\.git"), &[]),
            Some(KeptInside::Protected)
        );
    }

    #[test]
    fn a_missing_folder_keeps_nothing_and_a_link_is_not_entered() {
        let (tmp, cache) = cache();
        assert_eq!(check(&tmp.path().join("gone"), &[]), None);
        let outside = tmp.path().join("outside");
        let synced = outside.join("cloud");
        fs::create_dir_all(&synced).unwrap();
        junction(&cache.join("link"), &outside);
        assert_eq!(check_synced(&cache, &[], &[&synced]), None);
        // The link itself can be excluded by its name.
        let link = text(&cache.join("link"));
        assert_eq!(check(&cache, &[link]), Some(KeptInside::Excluded));
    }

    // The cache was moved to another place with a link: an exclusion names either of the two.
    #[test]
    fn a_folder_reached_through_a_link_is_checked_by_both_names() {
        let (tmp, cache) = cache();
        let link = tmp.path().join("moved");
        junction(&link, tmp.path());
        let by_link = link.join("cache");
        let inside = r"a\b";
        for excluded in [by_link.join(inside), cache.join(inside)] {
            let excluded = text(&excluded);
            assert_eq!(
                check(&by_link, std::slice::from_ref(&excluded)),
                Some(KeptInside::Excluded),
                "{excluded}"
            );
        }
    }

    #[test]
    fn a_stopped_walk_never_says_the_folder_is_free() {
        let (_tmp, cache) = cache();
        let protected = ProtectedSet::build_basic(&MapEnv::new(&[]), &FixedSyncRoots::default());
        let names: (&dyn UpCase, &dyn ShortNames) = (&UnicodeUpCase, &NoShortNames);
        let got = kept_inside(&protected, &ExclusionSet::empty(), names, &cache, &|| true);
        assert!(got.is_some());
    }

    #[test]
    fn a_pattern_is_read_on_the_disk() {
        let (tmp, cache) = cache();
        let root = normalize_basic(&text(tmp.path())).unwrap();
        let pattern = PatternMatcher::new(
            root,
            vec![vec![Piece::Star], vec![Piece::Lit("A".to_owned())]],
        );
        let ask = |patterns: &[String]| {
            excluded_in_pattern(&exclude(patterns), &UnicodeUpCase, &NoShortNames, &pattern)
        };
        assert_eq!(ask(&[]), None);
        assert_eq!(ask(&[r"D:\other".to_owned()]), None);
        assert_eq!(
            ask(&[text(&cache.join(r"a\b"))]),
            Some(KeptInside::Excluded)
        );
        // Next to what the pattern designates, not inside it.
        fs::create_dir_all(cache.join("z")).unwrap();
        assert_eq!(ask(&[text(&cache.join("z"))]), None);
    }
}
