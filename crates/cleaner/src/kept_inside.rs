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
//! A tool may go through a link and delete at its target, so the folder cannot be one, and a link
//! inside must lead to the same folder. The helper deletes without following them.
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
use spacewise_rules::protected::{EnvSource, ProtectedSet, expand_template};
use spacewise_scanner::reparse::{ATTR_DIRECTORY, ATTR_REPARSE_POINT, is_name_surrogate};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, SYNCHRONIZE,
};

use crate::decide::embedded_rule;
use crate::ffi::dispose::{self, DirEntry};
use crate::ffi::{file_info, final_path};
use crate::pnpm_store;
use crate::verify::final_path::strip_verbatim;
use crate::walk_delete::{is_cloud_entry, is_plain_dir};

/// Why a folder cannot be emptied whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeptInside {
    /// It is, or holds, something the user excluded.
    Excluded,
    /// It is protected, or holds a protected place.
    Protected,
    /// Part of it could not be read, or a link leads out of it: nobody can say what would go.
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
    let judge = |path: &Path, is_root: bool| {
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
    };
    // pnpm lists there the projects that use the store, each one a link to its folder. Of those it
    // only removes the links.
    let projects =
        pnpm_store::format_of(&folder.to_string_lossy()).map(|_| folder.join("projects"));
    let stays_inside = |link: &Path, real_root: &Path| {
        projects.is_some() && link.parent() == projects.as_deref() || leads_inside(link, real_root)
    };
    walk(folder, cancelled, &judge, Some(&stays_inside)).or_else(|| {
        // The walk does not enter a link; the tool would.
        match fs::symlink_metadata(folder) {
            Ok(meta) if meta.file_attributes() & ATTR_REPARSE_POINT != 0 => {
                Some(KeptInside::Unreadable)
            }
            Ok(_) => None,
            Err(e) if gone(&e) => None,
            Err(_) => Some(KeptInside::Unreadable),
        }
    })
}

/// [`kept_inside`] for every folder that the tool of a rule empties: `folder`, the one of the
/// candidate, and those of [`Rule::also_cleans`].
///
/// [`Rule::also_cleans`]: spacewise_rules::model::Rule::also_cleans
#[must_use]
pub fn kept_from_tool(
    protected: &ProtectedSet,
    exclusions: &ExclusionSet,
    names: (&dyn UpCase, &dyn ShortNames),
    env: &dyn EnvSource,
    (rule_id, folder): (&str, &Path),
    cancelled: &dyn Fn() -> bool,
) -> Option<KeptInside> {
    kept_inside(protected, exclusions, names, folder, cancelled)
        .or_else(|| kept_in_other_folders(protected, exclusions, names, env, rule_id, cancelled))
}

/// The part of [`kept_from_tool`] that the scan does not see: the folders of
/// [`Rule::also_cleans`]. One that cannot be worked out here is [`KeptInside::Unreadable`].
///
/// [`Rule::also_cleans`]: spacewise_rules::model::Rule::also_cleans
#[must_use]
pub fn kept_in_other_folders(
    protected: &ProtectedSet,
    exclusions: &ExclusionSet,
    names: (&dyn UpCase, &dyn ShortNames),
    env: &dyn EnvSource,
    rule_id: &str,
    cancelled: &dyn Fn() -> bool,
) -> Option<KeptInside> {
    let Some(rule) = embedded_rule(rule_id) else {
        return Some(KeptInside::Unreadable);
    };
    rule.also_cleans
        .iter()
        .find_map(|template| match expand_template(template, env) {
            Some(path) => kept_inside(protected, exclusions, names, Path::new(&path), cancelled),
            None => Some(KeptInside::Unreadable),
        })
}

/// Whether `link` leads to `real_root` or to something in it. A target on the network is not asked
/// for.
fn leads_inside(link: &Path, real_root: &Path) -> bool {
    let on_network = |target: PathBuf| {
        strip_verbatim(&target)
            .as_os_str()
            .to_string_lossy()
            .starts_with(r"\\")
    };
    !fs::read_link(link).map_or(true, on_network)
        && fs::canonicalize(link).is_ok_and(|real| strip_verbatim(&real).starts_with(real_root))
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
        .find_map(|path| walk(path, &|| false, &|path, _| judge(path), None))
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

/// Whether a link to a folder, and what it leads to, stays in the real folder of the walk.
type LinkCheck<'a> = &'a dyn Fn(&Path, &Path) -> bool;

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

/// Without `stays_inside`, links are passed by without looking at where they lead.
fn walk(
    root: &Path,
    cancelled: &dyn Fn() -> bool,
    judge: Judge<'_>,
    stays_inside: Option<LinkCheck<'_>>,
) -> Option<KeptInside> {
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
        paths.push(real.clone());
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
            if entry.attributes & ATTR_DIRECTORY != 0
                && let Some(stays_inside) = stays_inside
                && !(is_name_surrogate(entry.reparse_tag)
                    && paths.first().is_some_and(|link| stays_inside(link, &real)))
            {
                return Some(KeptInside::Unreadable);
            }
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
            // It has just turned into a link.
            Ok(None) if stays_inside.is_some() => return Some(KeptInside::Unreadable),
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
    fn a_missing_folder_keeps_nothing_and_a_link_out_of_it_stops() {
        let (tmp, cache) = cache();
        assert_eq!(check(&tmp.path().join("gone"), &[]), None);
        let outside = tmp.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        junction(&cache.join("link"), &outside);
        // A tool may go through it and delete out of its folder.
        assert_eq!(check(&cache, &[]), Some(KeptInside::Unreadable));
        // The link itself can be excluded by its name.
        let link = text(&cache.join("link"));
        assert_eq!(check(&cache, &[link]), Some(KeptInside::Excluded));
    }

    #[test]
    fn a_link_that_stays_in_the_folder_is_let_through_and_a_broken_one_stops() {
        let (_tmp, cache) = cache();
        junction(&cache.join("link"), &cache.join("a"));
        assert_eq!(check(&cache, &[]), None);
        fs::create_dir(cache.join("gone")).unwrap();
        junction(&cache.join(r"a\broken"), &cache.join("gone"));
        fs::remove_dir(cache.join("gone")).unwrap();
        assert_eq!(check(&cache, &[]), Some(KeptInside::Unreadable));
    }

    // The folder next to it starts with the same letters, but it is another one.
    #[test]
    fn a_link_to_a_folder_with_a_longer_name_goes_out() {
        let (tmp, cache) = cache();
        let twin = tmp.path().join("cache2");
        fs::create_dir(&twin).unwrap();
        junction(&cache.join("link"), &twin);
        assert_eq!(check(&cache, &[]), Some(KeptInside::Unreadable));
    }

    // Swapped for a link after the preview: the tool would empty the target.
    #[test]
    fn a_folder_that_is_itself_a_link_is_never_free() {
        let (tmp, cache) = cache();
        let link = tmp.path().join("packages");
        junction(&link, &cache);
        for patterns in [vec![], vec![text(&cache.join("a"))]] {
            assert_eq!(check(&link, &patterns), Some(KeptInside::Unreadable));
        }
    }

    // pnpm lists there, with links, the projects that use the store; it only removes the links.
    #[test]
    fn the_projects_of_a_pnpm_store_may_be_anywhere() {
        let tmp = tempfile::tempdir().unwrap();
        let store = tmp.path().join(r"pnpm\store\v11");
        let project = tmp.path().join("project");
        for dir in [&store.join("projects"), &store.join("files"), &project] {
            fs::create_dir_all(dir).unwrap();
        }
        junction(&store.join(r"projects\0a1b"), &project);
        assert_eq!(check(&store, &[]), None);
        junction(&store.join(r"files\0a"), &project);
        assert_eq!(check(&store, &[]), Some(KeptInside::Unreadable));
    }

    // The cache was moved to another place with a link: an exclusion names either of the two.
    #[test]
    fn a_folder_reached_through_a_link_is_checked_by_both_names() {
        let (tmp, cache) = cache();
        let link = tmp.path().join("moved");
        junction(&link, tmp.path());
        let by_link = link.join("cache");
        let inside = r"a\b";
        // The temp folder can come in its 8.3 form (CI runners); the real name is the long one, as
        // the system gives it and as an exclusion is kept.
        let real = strip_verbatim(&fs::canonicalize(&cache).unwrap());
        for excluded in [by_link.join(inside), real.join(inside)] {
            let excluded = text(&excluded);
            assert_eq!(
                check(&by_link, std::slice::from_ref(&excluded)),
                Some(KeptInside::Excluded),
                "{excluded}"
            );
        }
    }

    // Every folder the tool of the rule empties, each one from its variable.
    #[test]
    fn the_other_folders_of_a_tool_are_checked_too() {
        let (tmp, cache) = cache();
        let protected = ProtectedSet::build_basic(&MapEnv::new(&[]), &FixedSyncRoots::default());
        let names: (&dyn UpCase, &dyn ShortNames) = (&UnicodeUpCase, &NoShortNames);
        let base = text(tmp.path());
        let vars = [("LOCALAPPDATA", base.as_str()), ("TEMP", base.as_str())];
        let ask = |rule: &str, env: &[(&str, &str)], patterns: &[String]| {
            let of = (rule, cache.as_path());
            let env = MapEnv::new(env);
            kept_from_tool(&protected, &exclude(patterns), names, &env, of, &|| false)
        };
        for rel in [r"NuGet\v3-cache", r"NuGet\plugins-cache", "NuGetScratch"] {
            let folder = tmp.path().join(rel);
            fs::create_dir_all(folder.join("keep")).unwrap();
            let keep = [text(&folder.join("keep"))];
            assert_eq!(ask("nuget-cache", &vars, &[]), None);
            assert_eq!(
                ask("nuget-cache", &vars, &keep),
                Some(KeptInside::Excluded),
                "{rel}"
            );
            assert_eq!(ask("npm-cache", &vars, &keep), None);
        }
        assert_eq!(
            ask("nuget-cache", &vars[..1], &[]),
            Some(KeptInside::Unreadable),
            "nobody knows where that folder is"
        );
        let profile = [("USERPROFILE", base.as_str())];
        let git = tmp.path().join(r".cargo\git\db");
        fs::create_dir_all(&git).unwrap();
        assert_eq!(ask("cargo-registry", &profile, &[]), None);
        assert_eq!(
            ask("cargo-registry", &profile, &[text(&git)]),
            Some(KeptInside::Excluded)
        );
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
