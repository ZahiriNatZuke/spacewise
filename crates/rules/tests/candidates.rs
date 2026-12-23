//! T13: candidates, real freeable space, project manifests and protected paths
//! (REQ-015, REQ-021, REQ-022, REQ-023, REQ-025, REQ-050) on synthetic trees.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Mutex;

use spacewise_rules::candidates::{
    Candidate, CandidateInputs, CandidateReport, CandidateStage, build_candidates,
    build_candidates_with_stage,
};
use spacewise_rules::detect::Probe;
use spacewise_rules::estimate::{
    FileNote, FileShare, LinkSource, PlanRoot, estimate_one, estimate_plan, estimate_selection,
    estimate_selection_total,
};
use spacewise_rules::exclusions::ExclusionSet;
use spacewise_rules::ffi::links::LinkInfo;
use spacewise_rules::load::{load_embedded, load_seed_str};
use spacewise_rules::model::Method;
use spacewise_rules::normalize::{NoShortNames, UnicodeUpCase, normalize_basic};
use spacewise_rules::policy::{Actionability, InformativeReason};
use spacewise_rules::protected::{FixedSyncRoots, MapEnv, ProtectedSet};
use spacewise_rules::resolve::{MarkerSettings, Resolver};
use spacewise_scanner::tree::{NodeFlags, NodeId, NodeInfo, Tree, TreeBuilder};
use spacewise_scanner::volumes::VolumeClass;

const MIB: u64 = 1024 * 1024;

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// Builds a tree from relative paths under a root name; directories are created on demand.
struct Builder {
    b: TreeBuilder,
    dirs: HashMap<String, NodeId>,
}

impl Builder {
    fn new(root: &str) -> Self {
        let mut b = TreeBuilder::new();
        let id = b
            .add(
                None,
                &w(root),
                NodeInfo {
                    flags: NodeFlags::DIR,
                    ..NodeInfo::default()
                },
            )
            .unwrap();
        Self {
            b,
            dirs: HashMap::from([(String::new(), id)]),
        }
    }

    fn dir(&mut self, rel: &str) -> NodeId {
        if let Some(id) = self.dirs.get(rel) {
            return *id;
        }
        let (parent, name) = rel.rsplit_once('\\').unwrap_or(("", rel));
        let parent_id = self.dir(parent);
        let id = self
            .b
            .add(
                Some(parent_id),
                &w(name),
                NodeInfo {
                    flags: NodeFlags::DIR,
                    ..NodeInfo::default()
                },
            )
            .unwrap();
        self.dirs.insert(rel.to_owned(), id);
        id
    }

    fn file_with(&mut self, rel: &str, bytes: u64, flags: NodeFlags) -> NodeId {
        let (parent, name) = rel.rsplit_once('\\').unwrap_or(("", rel));
        let parent_id = self.dir(parent);
        self.b
            .add(
                Some(parent_id),
                &w(name),
                NodeInfo {
                    flags,
                    logical: bytes,
                    on_disk: bytes,
                },
            )
            .unwrap()
    }

    fn file(&mut self, rel: &str, bytes: u64) -> NodeId {
        self.file_with(rel, bytes, NodeFlags::NONE)
    }

    fn finish(self) -> Tree {
        self.b.finish()
    }
}

/// Link counts by full path (upper-case); a file not listed has one link.
#[derive(Default)]
struct FakeLinks {
    info: HashMap<String, LinkInfo>,
    queried: Mutex<Vec<String>>,
}

impl FakeLinks {
    fn set(&mut self, path: &str, file_index: u64, links: u32) {
        self.info.insert(
            path.to_uppercase(),
            LinkInfo {
                volume_serial: 7,
                file_index,
                links,
            },
        );
    }
}

impl LinkSource for FakeLinks {
    fn link_info(&self, path: &str) -> Option<LinkInfo> {
        self.queried.lock().unwrap().push(path.to_uppercase());
        Some(
            self.info
                .get(&path.to_uppercase())
                .copied()
                .unwrap_or_else(|| {
                    // Unique identity, one link.
                    let index = path.bytes().fold(1u64, |h, b| {
                        h.wrapping_mul(1_099_511_628_211).wrapping_add(u64::from(b))
                    });
                    LinkInfo {
                        volume_serial: 7,
                        file_index: index,
                        links: 1,
                    }
                }),
        )
    }
}

struct DirsProbe(BTreeSet<String>);

impl DirsProbe {
    fn new(dirs: &[&str]) -> Self {
        Self(
            dirs.iter()
                .map(|d| normalize_basic(d).unwrap().as_str().to_owned())
                .collect(),
        )
    }
}

impl Probe for DirsProbe {
    fn dir_exists(&self, path: &str) -> bool {
        normalize_basic(path).is_ok_and(|p| self.0.contains(p.as_str()))
    }

    fn read_text(&self, _path: &str, _max: usize) -> Option<String> {
        None
    }
}

const ENV: &[(&str, &str)] = &[
    ("USERPROFILE", r"C:\Users\usuario"),
    ("APPDATA", r"C:\Users\usuario\AppData\Roaming"),
    ("LOCALAPPDATA", r"C:\Users\usuario\AppData\Local"),
    ("TEMP", r"C:\Users\usuario\AppData\Local\Temp"),
    ("SystemRoot", r"C:\Windows"),
    ("SystemDrive", "C:"),
    ("ProgramData", r"C:\ProgramData"),
    ("ProgramFiles", r"C:\Program Files"),
    ("ProgramFiles(x86)", r"C:\Program Files (x86)"),
];

fn run_with(
    seed: Option<&str>,
    tree: &Tree,
    volume: VolumeClass,
    links: &dyn LinkSource,
) -> CandidateReport {
    let env = MapEnv::new(ENV);
    let protected = ProtectedSet::build_basic(&env, &FixedSyncRoots::default());
    run_protected(seed, tree, volume, links, &env, &protected)
}

fn run_protected(
    seed: Option<&str>,
    tree: &Tree,
    volume: VolumeClass,
    links: &dyn LinkSource,
    env: &MapEnv,
    protected: &ProtectedSet,
) -> CandidateReport {
    let probe = DirsProbe::new(&[r"C:\Users\usuario", r"D:\", r"D:\Projects"]);
    let resolver = Resolver::new(env, protected, &probe, &MarkerSettings::new());
    let rules = seed.map_or_else(|| load_embedded().unwrap(), |s| load_seed_str(s).unwrap());
    build_candidates(&CandidateInputs {
        rules: &rules,
        resolver: &resolver,
        protected,
        tree,
        volume,
        upcase: &UnicodeUpCase,
        links,
        cancelled: &|| false,
    })
}

fn run(tree: &Tree, volume: VolumeClass) -> CandidateReport {
    run_with(None, tree, volume, &FakeLinks::default())
}

fn find<'a>(report: &'a CandidateReport, rule_id: &str) -> Vec<&'a Candidate> {
    report
        .candidates
        .iter()
        .filter(|c| c.rule_id == rule_id)
        .collect()
}

const LOCAL: &str = r"Users\usuario\AppData\Local";

fn c_tree() -> Tree {
    let mut b = Builder::new(r"C:\");
    b.file(&format!(r"{LOCAL}\CrashDumps\a.dmp"), 50 * MIB);
    b.file(&format!(r"{LOCAL}\D3DSCache\a.bin"), 30 * MIB);
    b.file(&format!(r"{LOCAL}\NVIDIA\DXCache\a.bin"), 10 * MIB);
    b.file(&format!(r"{LOCAL}\pnpm\store\v11\a.bin"), 20 * MIB);
    b.file(
        &format!(r"{LOCAL}\ms-playwright\chromium-1255\a.bin"),
        5 * MIB,
    );
    // A Playwright MCP profile in the same folder: its own rule, never counted as a browser.
    b.file(
        &format!(r"{LOCAL}\ms-playwright\mcp-chrome-2269096\Default\Cookies"),
        MIB,
    );
    b.file(&format!(r"{LOCAL}\Microsoft\Windows\WER\a.wer"), 7 * MIB);
    b.finish()
}

#[test]
fn req015_candidates_are_ordered_by_freeable_space_with_their_fields() {
    let report = run(&c_tree(), VolumeClass::Fixed);
    let order: Vec<&str> = report
        .candidates
        .iter()
        .map(|c| c.rule_id.as_str())
        .collect();
    assert_eq!(
        order,
        [
            "crashdumps",
            "d3d-shader-cache",
            "pnpm-store-prune",
            "nvidia-dxcache",
            "wer-reports",
            "playwright-browsers",
            "playwright-mcp-profiles"
        ]
    );
    let top = &report.candidates[0];
    assert_eq!(top.freeable_bytes(), 50 * MIB);
    assert_eq!(top.estimate.logical, 50 * MIB);
    assert!(top.path.ends_with(r"AppData\Local\CrashDumps"));
    assert!(top.regenerates);
    assert!(top.permanent_delete_allowed);
    // Descending by freeable space.
    assert!(
        report
            .candidates
            .windows(2)
            .all(|p| p[0].freeable_bytes() >= p[1].freeable_bytes())
    );
}

#[test]
fn req022_actionability_of_matched_candidates() {
    let report = run(&c_tree(), VolumeClass::Fixed);
    assert_eq!(
        find(&report, "crashdumps")[0].actionability,
        Actionability::Executable
    );
    assert_eq!(
        find(&report, "pnpm-store-prune")[0].actionability,
        Actionability::Executable
    );
    // 0.4.1: the app moves the browsers to the Recycle Bin itself; no guide to copy.
    let browsers = find(&report, "playwright-browsers");
    assert_eq!(browsers.len(), 1);
    assert!(browsers[0].path.ends_with(r"ms-playwright\chromium-1255"));
    assert_eq!(browsers[0].actionability, Actionability::Executable);
    assert!(
        find(&report, "playwright-mcp-profiles")[0]
            .path
            .ends_with("mcp-chrome-2269096")
    );
    // An admin rule, but this folder is in the profile: it needs no admin (REQ-093).
    assert_eq!(
        find(&report, "wer-reports")[0].actionability,
        Actionability::Executable
    );
}

#[test]
fn req022_the_same_candidates_on_a_removable_volume_are_all_informative() {
    let report = run(&c_tree(), VolumeClass::Removable);
    assert!(report.candidates.len() >= 5);
    for c in &report.candidates {
        assert_eq!(
            c.actionability,
            Actionability::Informative(InformativeReason::RemovableVolume),
            "{}",
            c.rule_id
        );
        assert!(!c.preselected, "{}", c.rule_id);
        assert!(!c.permanent_delete_allowed, "{}", c.rule_id);
    }
}

#[test]
fn req023_only_safe_candidates_are_preselected() {
    let report = run(&c_tree(), VolumeClass::Fixed);
    let selected: BTreeSet<&str> = report
        .candidates
        .iter()
        .filter(|c| c.preselected)
        .map(|c| c.rule_id.as_str())
        .collect();
    assert_eq!(
        selected,
        BTreeSet::from(["crashdumps", "d3d-shader-cache", "nvidia-dxcache"])
    );
    // `pnpm-store-prune` is executable but `revisar`: the user must tick it.
    let pnpm = &find(&report, "pnpm-store-prune")[0];
    assert!(!pnpm.preselected);
    assert!(!pnpm.permanent_delete_allowed);
}

#[test]
fn req050_command_candidates_do_not_offer_permanent_delete() {
    let mut b = Builder::new(r"C:\");
    b.file(&format!(r"{LOCAL}\npm-cache\a.bin"), MIB);
    b.file(&format!(r"{LOCAL}\D3DSCache\a.bin"), MIB);
    let report = run(&b.finish(), VolumeClass::Fixed);
    assert!(!find(&report, "npm-cache")[0].permanent_delete_allowed);
    assert!(find(&report, "d3d-shader-cache")[0].permanent_delete_allowed);
}

#[test]
fn req025_node_modules_needs_package_json_next_to_it() {
    let mut b = Builder::new(r"D:\");
    b.file(r"Projects\with\node_modules\x.js", 4 * MIB);
    b.file(r"Projects\with\package.json", 1);
    b.file(r"Projects\without\node_modules\x.js", 4 * MIB);
    // `package.json` is not a sibling: it is inside another folder.
    b.file(r"Projects\elsewhere\src\package.json", 1);
    b.file(r"Projects\elsewhere\node_modules\x.js", 4 * MIB);
    let report = run(&b.finish(), VolumeClass::Fixed);
    let found: Vec<&str> = find(&report, "node-modules-projects")
        .iter()
        .map(|c| c.path.as_str())
        .collect();
    assert_eq!(found, [r"D:\Projects\with\node_modules"]);
}

#[test]
fn req025_other_generated_folders_need_their_own_manifest() {
    let mut b = Builder::new(r"D:\");
    b.file(r"Projects\rs\target\a.rlib", MIB);
    b.file(r"Projects\rs\Cargo.toml", 1);
    b.file(r"Projects\py\.venv\a.py", MIB);
    b.file(r"Projects\py\pyproject.toml", 1);
    b.file(r"Projects\web\dist\a.js", MIB);
    b.file(r"Projects\web\package.json", 1);
    b.file(r"Projects\nomanifest\target\a.rlib", MIB);
    b.file(r"Projects\nomanifest\dist\a.js", MIB);
    let report = run(&b.finish(), VolumeClass::Fixed);
    let found: BTreeSet<&str> = find(&report, "node-modules-projects")
        .iter()
        .map(|c| c.path.as_str())
        .collect();
    assert_eq!(
        found,
        BTreeSet::from([
            r"D:\Projects\rs\target",
            r"D:\Projects\py\.venv",
            r"D:\Projects\web\dist"
        ])
    );
}

#[test]
fn req025_angular_cache_needs_angular_json_next_to_the_dot_angular_folder() {
    let mut b = Builder::new(r"D:\");
    b.file(r"Projects\ng\.angular\cache\a.bin", 8 * MIB);
    b.file(r"Projects\ng\angular.json", 1);
    b.file(r"Projects\other\.angular\cache\a.bin", 8 * MIB);
    // Two levels below `{Projects}` (the second pattern of the rule).
    b.file(r"Projects\mono\app\.angular\cache\a.bin", 8 * MIB);
    b.file(r"Projects\mono\app\angular.json", 1);
    // `angular.json` inside `.angular` does not count: it must be next to it.
    b.file(r"Projects\odd\.angular\angular.json", 1);
    b.file(r"Projects\odd\.angular\cache\a.bin", 8 * MIB);
    let report = run(&b.finish(), VolumeClass::Fixed);
    let found: BTreeSet<&str> = find(&report, "angular-cache")
        .iter()
        .map(|c| c.path.as_str())
        .collect();
    assert_eq!(
        found,
        BTreeSet::from([
            r"D:\Projects\ng\.angular\cache",
            r"D:\Projects\mono\app\.angular\cache"
        ])
    );
}

#[test]
fn nothing_protected_becomes_a_candidate() {
    let seed = r#"[
      {"id":"proj-secrets","name_es":"n","name_en":"n","loss_es":"l","loss_en":"l","category":"dev",
       "path_patterns":["{Projects}\\*\\.ssh","{Projects}\\*\\.scratch"],
       "risk":"seguro","method":"delete","requires_admin":false,"regenerates":true},
      {"id":"in-documents","name_es":"n","name_en":"n","loss_es":"l","loss_en":"l","category":"dev",
       "path_patterns":["%USERPROFILE%\\Documents\\cache"],
       "risk":"seguro","method":"delete","requires_admin":false,"regenerates":true}
    ]"#;
    let mut b = Builder::new(r"D:\");
    b.file(r"Projects\a\.ssh\id_rsa", MIB);
    b.file(r"Projects\a\.scratch\x", MIB);
    let report = run_with(
        Some(seed),
        &b.finish(),
        VolumeClass::Fixed,
        &FakeLinks::default(),
    );
    let paths: Vec<&str> = report.candidates.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(paths, [r"D:\Projects\a\.scratch"], "`.ssh` is protected");
    // A pattern whose root is inside a protected zone is disabled with a reason.
    assert!(report.disabled.iter().any(|d| d.id == "in-documents"));

    let mut c = Builder::new(r"C:\");
    c.file(r"Users\usuario\Documents\cache\x", MIB);
    let report = run_with(
        Some(seed),
        &c.finish(),
        VolumeClass::Fixed,
        &FakeLinks::default(),
    );
    assert!(report.candidates.is_empty());
}

/// A probe that says Steam is installed (registry key) without a library list.
struct SteamNoLibrary(DirsProbe);

impl Probe for SteamNoLibrary {
    fn dir_exists(&self, path: &str) -> bool {
        self.0.dir_exists(path)
    }

    fn read_text(&self, path: &str, max: usize) -> Option<String> {
        self.0.read_text(path, max)
    }

    fn steam_registry_path(&self) -> Option<String> {
        Some(r"C:\Program Files (x86)\Steam".to_owned())
    }
}

#[test]
fn rules_of_a_tool_that_is_not_installed_are_left_out_without_a_warning() {
    // No Steam in the fake machine: the `{SteamLibrary}` rules neither match nor warn.
    let report = run(&c_tree(), VolumeClass::Fixed);
    assert!(report.disabled.iter().all(|d| d.id != "steam-shadercache"));
    assert!(find(&report, "steam-shadercache").is_empty());
}

#[test]
fn rules_of_an_installed_tool_without_its_folder_are_reported_with_the_marker() {
    let env = MapEnv::new(ENV);
    let protected = ProtectedSet::build_basic(&env, &FixedSyncRoots::default());
    let probe = SteamNoLibrary(DirsProbe::new(&[
        r"C:\Users\usuario",
        r"D:\",
        r"D:\Projects",
    ]));
    let resolver = Resolver::new(&env, &protected, &probe, &MarkerSettings::new());
    let rules = load_embedded().unwrap();
    let report = build_candidates(&CandidateInputs {
        rules: &rules,
        resolver: &resolver,
        protected: &protected,
        tree: &c_tree(),
        volume: VolumeClass::Fixed,
        upcase: &UnicodeUpCase,
        links: &FakeLinks::default(),
        cancelled: &|| false,
    });
    let steam = report
        .disabled
        .iter()
        .find(|d| d.id == "steam-shadercache")
        .expect("reported");
    assert_eq!(steam.marker.as_deref(), Some("SteamLibrary"));
    assert!(!steam.reason.is_empty());
}

// ---- REQ-021: real freeable space -------------------------------------------------------

fn d3d_tree(extra: impl FnOnce(&mut Builder)) -> Tree {
    let mut b = Builder::new(r"C:\");
    for i in 0..10 {
        b.file(&format!(r"{LOCAL}\D3DSCache\f{i}.bin"), 10 * MIB);
    }
    extra(&mut b);
    b.finish()
}

fn d3d_root(tree: &Tree) -> NodeId {
    let report = run(tree, VolumeClass::Fixed);
    find(&report, "d3d-shader-cache")[0].node
}

#[test]
fn req021_hardlinks_outside_the_selection_count_zero_and_are_flagged() {
    let tree = d3d_tree(|_| {});
    let mut links = FakeLinks::default();
    for i in 0..10 {
        links.set(
            &format!(r"C:\{LOCAL}\D3DSCache\f{i}.bin"),
            100 + i,
            2, // the other link lives outside the scanned root
        );
    }
    let root = d3d_root(&tree);
    let est = estimate_one(&tree, root, &links);
    assert_eq!(est.on_disk, 0);
    assert_eq!(est.logical, 0);
    assert_eq!(est.shared_files, 10);
    assert_eq!(est.shared_on_disk, 100 * MIB);
    assert!(est.has_shared());

    let report = run_with(None, &tree, VolumeClass::Fixed, &links);
    let c = &find(&report, "d3d-shader-cache")[0];
    assert_eq!(c.freeable_bytes(), 0);
    assert!(c.estimate.has_shared());
}

#[test]
fn req021_without_external_hardlinks_the_whole_100_mib_is_freed() {
    let tree = d3d_tree(|_| {});
    let est = estimate_one(&tree, d3d_root(&tree), &FakeLinks::default());
    assert_eq!(est.on_disk, 100 * MIB);
    assert_eq!(est.files, 10);
    assert!(!est.has_shared());
}

#[test]
fn req021_hardlinks_all_inside_the_selection_free_the_file_once() {
    // Each file has a second link in the same folder; the tree holds the size on one link.
    let tree = d3d_tree(|b| {
        for i in 0..10 {
            b.file_with(
                &format!(r"{LOCAL}\D3DSCache\link{i}.bin"),
                0,
                NodeFlags::HARDLINK,
            );
        }
    });
    let mut links = FakeLinks::default();
    for i in 0..10 {
        links.set(&format!(r"C:\{LOCAL}\D3DSCache\f{i}.bin"), 200 + i, 2);
        links.set(&format!(r"C:\{LOCAL}\D3DSCache\link{i}.bin"), 200 + i, 2);
    }
    let est = estimate_one(&tree, d3d_root(&tree), &links);
    assert_eq!(est.on_disk, 100 * MIB);
    assert_eq!(est.files, 10);
    assert_eq!(est.shared_files, 0);
}

#[test]
fn req021_a_link_in_another_candidate_counts_when_both_are_selected() {
    let mut b = Builder::new(r"C:\");
    b.file(&format!(r"{LOCAL}\D3DSCache\a.bin"), 40 * MIB);
    b.file_with(
        &format!(r"{LOCAL}\CrashDumps\a.bin"),
        0,
        NodeFlags::HARDLINK,
    );
    b.file(&format!(r"{LOCAL}\CrashDumps\own.bin"), MIB);
    let tree = b.finish();
    let mut links = FakeLinks::default();
    links.set(&format!(r"C:\{LOCAL}\D3DSCache\a.bin"), 9, 2);
    links.set(&format!(r"C:\{LOCAL}\CrashDumps\a.bin"), 9, 2);
    let report = run_with(None, &tree, VolumeClass::Fixed, &links);
    let d3d = find(&report, "d3d-shader-cache")[0].node;
    let dumps = find(&report, "crashdumps")[0].node;

    // Alone, each candidate frees nothing: the other link keeps the data.
    assert_eq!(estimate_one(&tree, d3d, &links).on_disk, 0);
    assert_eq!(estimate_one(&tree, dumps, &links).on_disk, MIB);
    // Selected together, the bytes are attributed once, to the first path in ordinal order
    // (`CrashDumps` < `D3DSCache`), whatever the order of the selection.
    for order in [[d3d, dumps], [dumps, d3d]] {
        let est = estimate_selection(&tree, &order, &links);
        let by_node = |n: NodeId| est[order.iter().position(|&x| x == n).unwrap()].on_disk;
        assert_eq!(by_node(dumps), 41 * MIB);
        assert_eq!(by_node(d3d), 0);
    }
}

#[test]
fn req021_cloud_only_files_are_never_opened_and_count_zero() {
    let tree = d3d_tree(|b| {
        b.file_with(
            &format!(r"{LOCAL}\D3DSCache\cloud.bin"),
            0,
            NodeFlags::CLOUD_ONLY,
        );
    });
    let links = FakeLinks::default();
    let est = estimate_one(&tree, d3d_root(&tree), &links);
    assert_eq!(est.cloud_files, 1);
    assert_eq!(est.on_disk, 100 * MIB);
    let queried = links.queried.lock().unwrap();
    assert_eq!(queried.len(), 10);
    assert!(queried.iter().all(|p| !p.ends_with("CLOUD.BIN")));
}

#[test]
fn req021_a_file_that_cannot_be_opened_counts_zero() {
    struct Unreadable;
    impl LinkSource for Unreadable {
        fn link_info(&self, _path: &str) -> Option<LinkInfo> {
            None
        }
    }
    let tree = d3d_tree(|_| {});
    let est = estimate_one(&tree, d3d_root(&tree), &Unreadable);
    assert_eq!(est.on_disk, 0);
    assert_eq!(est.unreadable_files, 10);
}

#[test]
fn req021_attribution_is_stable_across_two_runs() {
    let tree = d3d_tree(|b| {
        b.file_with(&format!(r"{LOCAL}\D3DSCache\z.bin"), 0, NodeFlags::HARDLINK);
    });
    let mut links = FakeLinks::default();
    links.set(&format!(r"C:\{LOCAL}\D3DSCache\f0.bin"), 5, 2);
    links.set(&format!(r"C:\{LOCAL}\D3DSCache\z.bin"), 5, 2);
    let root = d3d_root(&tree);
    let first = estimate_one(&tree, root, &links);
    let second = estimate_one(&tree, root, &links);
    assert_eq!(first, second);
    assert_eq!(first.on_disk, 100 * MIB);
}

/// The same estimate through the real Windows file system: real hardlinks, real opens.
#[cfg(windows)]
mod windows_files {
    use super::*;
    use spacewise_rules::estimate::SystemLinks;
    use spacewise_testkit::tree::SyntheticTree;

    /// Mirrors a real directory in a tree: files get `size` bytes each (nominal).
    fn mirror(root: &std::path::Path, size: u64, hardlink_dup: &[&str]) -> Tree {
        let mut b = Builder::new(&root.to_string_lossy());
        for entry in walk(root) {
            let rel = entry
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let dup = hardlink_dup.iter().any(|d| rel.ends_with(d));
            b.file_with(
                &rel,
                if dup { 0 } else { size },
                if dup {
                    NodeFlags::HARDLINK
                } else {
                    NodeFlags::NONE
                },
            );
        }
        b.finish()
    }

    fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
        out.sort();
        out
    }

    fn node(tree: &Tree, rel: &str) -> NodeId {
        let mut cur = 0;
        for part in rel.split('\\') {
            cur = tree
                .children(cur)
                .find(|&c| tree.name_lossy(c) == part)
                .unwrap();
        }
        cur
    }

    #[test]
    fn req021_real_hardlinks_outside_the_folder_count_zero() {
        let t = SyntheticTree::new().unwrap();
        // 100 "MiB" folder whose files are linked from `outside`.
        let mut originals = Vec::new();
        for i in 0..4 {
            originals.push(t.file(&format!(r"cand\f{i}.bin"), b"data").unwrap());
        }
        for (i, original) in originals.iter().enumerate() {
            t.hardlink(&format!(r"outside\l{i}.bin"), original).unwrap();
        }
        // A folder with no external links.
        for i in 0..4 {
            t.file(&format!(r"plain\f{i}.bin"), b"data").unwrap();
        }
        let tree = mirror(t.root(), 25 * MIB, &[r"outside\l0.bin"]);

        let linked = estimate_one(&tree, node(&tree, "cand"), &SystemLinks);
        assert_eq!(linked.on_disk, 0);
        assert_eq!(linked.shared_files, 4, "{linked:?}");

        let plain = estimate_one(&tree, node(&tree, "plain"), &SystemLinks);
        assert_eq!(plain.on_disk, 100 * MIB);
        assert_eq!(plain.shared_files, 0);

        // Selecting both folders puts all links inside the selection.
        let both = estimate_selection(
            &tree,
            &[node(&tree, "cand"), node(&tree, "outside")],
            &SystemLinks,
        );
        assert_eq!(both[0].shared_files + both[1].shared_files, 0);
        assert_eq!(both[0].on_disk + both[1].on_disk, 100 * MIB);
    }
}

// ---- REQ-022 / REQ-030: informative rules over protected paths ----------------------------

/// A link source that fails the test if any file is asked about.
struct NoLinksAllowed;

impl LinkSource for NoLinksAllowed {
    fn link_info(&self, path: &str) -> Option<LinkInfo> {
        panic!("a file was opened: {path}");
    }
}

fn system_tree() -> Tree {
    let mut b = Builder::new(r"C:\");
    b.file(r"Windows\Temp\a.tmp", 40 * MIB);
    b.file(r"Windows\SoftwareDistribution\Download\a.cab", 30 * MIB);
    b.file(r"Windows\Prefetch\a.pf", 3 * MIB);
    b.file(r"Windows\WinSxS\a.dll", 20 * MIB);
    b.file(r"$Recycle.Bin\S-1\a.bin", 5 * MIB);
    b.file(r"hiberfil.sys", 8 * 1024 * MIB);
    b.finish()
}

#[test]
fn req022_rules_over_protected_paths_are_shown_but_never_executable() {
    let report = run_with(None, &system_tree(), VolumeClass::Fixed, &NoLinksAllowed);
    for (rule, size) in [
        ("windows-temp", 40 * MIB),
        ("windows-update-cache", 30 * MIB),
        ("prefetch", 3 * MIB),
        ("winsxs", 20 * MIB),
        ("recycle-bin", 5 * MIB),
        ("hiberfil", 8 * 1024 * MIB),
    ] {
        let found = find(&report, rule);
        assert_eq!(
            found.len(),
            1,
            "{rule} must produce a candidate; disabled: {:?}",
            report
                .disabled
                .iter()
                .filter(|d| d.id == rule)
                .collect::<Vec<_>>()
        );
        let c = found[0];
        assert!(
            matches!(
                c.actionability,
                Actionability::Informative(_) | Actionability::Guide | Actionability::Elevated
            ),
            "{rule}: {:?}",
            c.actionability
        );
        assert!(!c.preselected, "{rule}");
        assert!(!c.permanent_delete_allowed, "{rule}");
        assert_eq!(c.freeable_bytes(), size, "{rule}");
        assert!(
            c.estimate.from_tree_only,
            "{rule}: size comes from the tree"
        );
        assert!(
            !report
                .disabled
                .iter()
                .any(|d| d.id == rule && d.reason.contains("protegida")),
            "{rule} must not be disabled as protected"
        );
    }
    assert_eq!(
        find(&report, "recycle-bin")[0].actionability,
        Actionability::Guide
    );
    // The report never counts them as space the app frees.
    assert_eq!(report.total_freeable_bytes(), 0);
}

#[test]
fn req030_protected_never_becomes_executable() {
    let seed = r#"[
      {"id":"exec-in-windows","name_es":"n","name_en":"n","loss_es":"l","loss_en":"l","category":"temp",
       "path_patterns":["%SystemRoot%\\Temp"],
       "risk":"seguro","method":"delete","requires_admin":false,"regenerates":true},
      {"id":"exec-in-downloads","name_es":"n","name_en":"n","loss_es":"l","loss_en":"l","category":"temp",
       "path_patterns":["%USERPROFILE%\\Downloads"],
       "risk":"revisar","method":"recycle","requires_admin":false,"regenerates":false},
      {"id":"info-in-windows","name_es":"n","name_en":"n","loss_es":"l","loss_en":"l","category":"temp",
       "path_patterns":["%SystemRoot%\\Temp"],
       "risk":"seguro","method":"delete","requires_admin":true,"regenerates":true}
    ]"#;
    let mut b = Builder::new(r"C:\");
    b.file(r"Windows\Temp\a.tmp", MIB);
    b.file(r"Users\usuario\Downloads\a.exe", MIB);
    let report = run_with(Some(seed), &b.finish(), VolumeClass::Fixed, &NoLinksAllowed);
    // Executable rules over a protected root stay disabled and give no candidate.
    assert!(find(&report, "exec-in-windows").is_empty());
    assert!(find(&report, "exec-in-downloads").is_empty());
    for id in ["exec-in-windows", "exec-in-downloads"] {
        assert!(
            report
                .disabled
                .iter()
                .any(|d| d.id == id && d.reason.contains("protegida")),
            "{id}"
        );
    }
    // The informative one over the same folder is shown, and only as informative.
    let info = find(&report, "info-in-windows");
    assert_eq!(info.len(), 1);
    assert_eq!(
        info[0].actionability,
        Actionability::Informative(InformativeReason::RequiresAdmin)
    );
    assert!(!info[0].preselected && !info[0].permanent_delete_allowed);
}

#[test]
fn req030_candidates_over_protected_paths_never_allow_permanent_delete_on_a_fixed_volume() {
    let mut b = Builder::new(r"C:\");
    b.file(r"Windows\Logs\CBS\a.log", 9 * MIB);
    b.file(r"Windows\Temp\a.tmp", MIB);
    let report = run_with(None, &b.finish(), VolumeClass::Fixed, &NoLinksAllowed);
    assert!(!report.candidates.is_empty());
    for c in &report.candidates {
        assert_ne!(c.actionability, Actionability::Executable, "{}", c.rule_id);
        assert!(!c.permanent_delete_allowed, "{}", c.rule_id);
        assert!(!c.preselected, "{}", c.rule_id);
    }
}

#[test]
fn req022_display_only_rules_do_not_relax_the_other_root_checks() {
    // An ancestor of a protected path, or the profile, stays disabled even for an informative rule.
    let seed = r#"[
      {"id":"info-ancestor","name_es":"n","name_en":"n","loss_es":"l","loss_en":"l","category":"temp",
       "path_patterns":["%LOCALAPPDATA%\\Packages\\*\\LocalState\\x.bin"],
       "risk":"revisar","method":"command","command":"x","guide_only":true,
       "requires_admin":true,"regenerates":false},
      {"id":"info-profile","name_es":"n","name_en":"n","loss_es":"l","loss_en":"l","category":"temp",
       "path_patterns":["%USERPROFILE%"],
       "risk":"revisar","method":"command","command":"x","guide_only":true,
       "requires_admin":true,"regenerates":false}
    ]"#;
    let mut b = Builder::new(r"C:\");
    b.file(
        r"Users\usuario\AppData\Local\Packages\p\LocalState\x.bin",
        MIB,
    );
    let report = run_with(Some(seed), &b.finish(), VolumeClass::Fixed, &NoLinksAllowed);
    assert!(report.candidates.is_empty());
    for id in ["info-ancestor", "info-profile"] {
        assert!(report.disabled.iter().any(|d| d.id == id), "{id}");
    }
}

// ---- REQ-021: nested candidates ----------------------------------------------------------

fn nested_tree() -> Tree {
    let mut b = Builder::new(r"C:\");
    b.file(&format!(r"{LOCAL}\Temp\own.tmp"), 10 * MIB);
    b.file(&format!(r"{LOCAL}\Temp\wsl-crashes\a.dmp"), 30 * MIB);
    b.finish()
}

fn index_of(report: &CandidateReport, rule: &str) -> usize {
    report
        .candidates
        .iter()
        .position(|c| c.rule_id == rule)
        .unwrap()
}

#[test]
fn req021_nested_candidates_show_their_own_size_and_name_their_container() {
    let report = run(&nested_tree(), VolumeClass::Fixed);
    let outer = index_of(&report, "user-temp");
    let inner = index_of(&report, "wsl-crashes");
    assert_eq!(report.candidates[outer].freeable_bytes(), 40 * MIB);
    assert_eq!(report.candidates[inner].freeable_bytes(), 30 * MIB);
    assert_eq!(report.candidates[outer].nested_in, None);
    assert_eq!(report.candidates[inner].nested_in, Some(outer));
}

#[test]
fn req021_a_file_in_two_selected_candidates_counts_once() {
    let report = run(&nested_tree(), VolumeClass::Fixed);
    let outer = index_of(&report, "user-temp");
    let inner = index_of(&report, "wsl-crashes");
    assert_eq!(report.selection_freeable_bytes(&[outer, inner]), 40 * MIB);
    assert_eq!(report.selection_freeable_bytes(&[inner, outer]), 40 * MIB);
    assert_eq!(report.selection_freeable_bytes(&[outer]), 40 * MIB);
    assert_eq!(report.selection_freeable_bytes(&[inner]), 30 * MIB);
    assert_eq!(report.selection_freeable_bytes(&[]), 0);
    assert_eq!(report.total_freeable_bytes(), 40 * MIB);
}

/// A report where `chain[i]` is `(method, nested_in)`.
fn chain(items: &[(Method, Option<usize>)]) -> CandidateReport {
    let sample = run(&nested_tree(), VolumeClass::Fixed).candidates[0].clone();
    CandidateReport {
        candidates: items
            .iter()
            .map(|&(method, nested_in)| {
                let mut candidate = sample.clone();
                candidate.method = method;
                candidate.nested_in = nested_in;
                candidate
            })
            .collect(),
        disabled: Vec::new(),
    }
}

#[test]
fn req031_a_plan_runs_each_folder_once_and_tools_go_after_what_they_hold() {
    use Method::{Command, Delete, Recycle};
    // A tool in a tool, with two folders.
    let tools = chain(&[
        (Command, None),
        (Command, Some(0)),
        (Delete, Some(1)),
        (Recycle, Some(0)),
    ]);
    let layout = tools.plan_layout(&[0, 1, 2, 3]);
    assert_eq!(layout.run, [2, 1, 3, 0]);
    assert!(layout.contained.is_empty());
    assert_eq!(tools.plan_layout(&[0, 2]).run, [2, 0]);

    // Folder > tool > folder: all of it goes with the outermost folder, the tool as well.
    let mixed = chain(&[(Delete, None), (Command, Some(0)), (Delete, Some(1))]);
    let layout = mixed.plan_layout(&[2, 1, 0]);
    assert_eq!(layout.run, [0]);
    assert_eq!(layout.contained, [(2, 0), (1, 0)]);

    // Tool > folder > folder: the folder holds the inner one and runs before the tool.
    let under = chain(&[(Command, None), (Delete, Some(0)), (Delete, Some(1))]);
    let layout = under.plan_layout(&[0, 1, 2]);
    assert_eq!(layout.run, [1, 0]);
    assert_eq!(layout.contained, [(2, 1)]);

    // Repeated and unknown ids add nothing.
    assert_eq!(under.plan_layout(&[1, 1, 99]).run, [1]);
}

#[test]
fn req021_estimate_selection_counts_nested_roots_once_in_any_order() {
    let tree = nested_tree();
    let report = run(&tree, VolumeClass::Fixed);
    let outer = report.candidates[index_of(&report, "user-temp")].node;
    let inner = report.candidates[index_of(&report, "wsl-crashes")].node;
    let links = FakeLinks::default();
    for roots in [[outer, inner], [inner, outer]] {
        let total = estimate_selection_total(&tree, &roots, &links);
        assert_eq!(total.on_disk, 40 * MIB);
    }
    let both = estimate_selection(&tree, &[inner, outer], &links);
    assert_eq!(
        both[0].on_disk, 0,
        "the inner root adds nothing next to the outer one"
    );
    assert_eq!(both[1].on_disk, 40 * MIB);
    let alone = estimate_selection_total(&tree, &[inner], &links);
    assert_eq!(alone.on_disk, 30 * MIB);
}

// ---- REQ-030: protected entries inside a candidate (checkpoint T19, H1 and H2) -------------

fn temp_with_project() -> Tree {
    let mut b = Builder::new(r"C:\");
    b.file(&format!(r"{LOCAL}\Temp\own.tmp"), 10 * MIB);
    b.file(&format!(r"{LOCAL}\Temp\proyecto\build.log"), 5 * MIB);
    b.file(
        &format!(r"{LOCAL}\Temp\proyecto\.git\objects\pack.bin"),
        20 * MIB,
    );
    b.file(&format!(r"{LOCAL}\Temp\proyecto\.env"), MIB);
    b.file(&format!(r"{LOCAL}\Temp\proyecto\secrets\key.txt"), MIB);
    b.finish()
}

#[test]
fn req030_a_candidate_with_protected_entries_inside_is_cleaned_only_entry_by_entry() {
    let report = run(&temp_with_project(), VolumeClass::Fixed);
    let temp = find(&report, "user-temp");
    assert_eq!(temp.len(), 1);
    let temp = temp[0];
    assert!(
        temp.protected_inside,
        "`.git`, `.env` and `secrets` lie inside"
    );
    assert!(temp.contents_only, "never offered whole");
    assert_eq!(
        temp.freeable_bytes(),
        15 * MIB,
        "the protected entries free nothing: only own.tmp and build.log count"
    );
    assert_eq!(report.total_freeable_bytes(), 15 * MIB);
}

// The protected entries are found however deep they lie, with names that the normalization
// changes (trailing dots and spaces, mixed case).
/// Files with names the list protects anywhere, inside `folder`.
fn add_protected_names(b: &mut Builder, folder: &str) {
    for rel in [r"pkg\.git\HEAD", r"pkg\secrets\k.js", r"pkg\.env.local"] {
        b.file(&format!(r"{folder}\{rel}"), MIB);
    }
}

// A package in the cache of a tool may bring a `.git`, a `secrets` or a `.env`: they are the
// content the tool came to delete. The same names stay in place inside a rule that deletes files.
#[test]
fn req001_a_protected_name_holds_back_a_file_rule_but_not_a_tool() {
    let mut b = Builder::new(r"C:\");
    for folder in ["npm-cache", "Temp"] {
        let folder = format!(r"{LOCAL}\{folder}");
        b.file(&format!(r"{folder}\a.bin"), 10 * MIB);
        add_protected_names(&mut b, &folder);
    }
    let report = run(&b.finish(), VolumeClass::Fixed);
    let npm = find(&report, "npm-cache")[0];
    assert!(npm.protected_entries.is_empty(), "{npm:?}");
    assert!(!npm.protected_inside);
    assert_eq!(npm.freeable_bytes(), 13 * MIB, "the tool deletes them too");
    let temp = find(&report, "user-temp")[0];
    assert_eq!(temp.protected_entries.len(), 3, "{temp:?}");
    assert!(temp.protected_inside);
    assert_eq!(temp.freeable_bytes(), 10 * MIB);
}

// `%TEMP%` inside the cache: what the file rule leaves in place says nothing about the tool, in
// the reason nor in the size.
#[test]
fn req001_what_another_rule_left_by_name_does_not_count_for_the_tool_around_it() {
    let temp = r"C:\Users\usuario\AppData\Local\npm-cache\tmp";
    let pairs: Vec<(&str, &str)> = ENV
        .iter()
        .map(|&(k, v)| if k == "TEMP" { (k, temp) } else { (k, v) })
        .collect();
    let env = MapEnv::new(&pairs);
    let protected = ProtectedSet::build_basic(&env, &FixedSyncRoots::default());
    let mut b = Builder::new(r"C:\");
    b.file(&format!(r"{LOCAL}\npm-cache\tmp\a.bin"), 10 * MIB);
    add_protected_names(&mut b, &format!(r"{LOCAL}\npm-cache\tmp"));
    let tree = b.finish();
    let links = FakeLinks::default();
    let report = run_protected(None, &tree, VolumeClass::Fixed, &links, &env, &protected);
    let npm = find(&report, "npm-cache")[0];
    assert!(npm.protected_entries.is_empty(), "{npm:?}");
    assert_eq!(npm.freeable_bytes(), 13 * MIB);
    let temp = find(&report, "user-temp")[0];
    assert!(temp.nested_in.is_some());
    assert_eq!(temp.protected_entries.len(), 3);
    assert_eq!(temp.freeable_bytes(), 10 * MIB);
}

// What the list protects for where it is still counts for a tool.
#[test]
fn req001_a_protected_place_inside_the_folder_of_a_tool_counts() {
    let env = MapEnv::new(ENV);
    let keep = format!(r"C:\{LOCAL}\npm-cache\keep");
    let exclusions = ExclusionSet::compile(&[keep], &env, &UnicodeUpCase, &NoShortNames).unwrap();
    let protected =
        ProtectedSet::build_basic(&env, &FixedSyncRoots::default()).with_exclusions(exclusions);
    let mut b = Builder::new(r"C:\");
    b.file(&format!(r"{LOCAL}\npm-cache\a.bin"), 10 * MIB);
    b.file(&format!(r"{LOCAL}\npm-cache\keep\b.bin"), MIB);
    let tree = b.finish();
    let links = FakeLinks::default();
    let report = run_protected(None, &tree, VolumeClass::Fixed, &links, &env, &protected);
    let npm = find(&report, "npm-cache")[0];
    assert_eq!(npm.protected_entries.len(), 1);
    assert!(npm.protected_inside);
    assert_eq!(npm.freeable_bytes(), 10 * MIB);
}

#[test]
fn req030_protected_entries_deep_inside_a_candidate_are_found() {
    let mut b = Builder::new(r"C:\");
    b.file(&format!(r"{LOCAL}\Temp\a\b. \c\d\e\f\g\own.tmp"), 10 * MIB);
    b.file(
        &format!(r"{LOCAL}\Temp\a\b. \c\d\e\f\g\.GIT\objects\x"),
        20 * MIB,
    );
    b.file(&format!(r"{LOCAL}\Temp\z\Secrets\key.txt"), MIB);
    let report = run(&b.finish(), VolumeClass::Fixed);
    let temp = find(&report, "user-temp");
    assert_eq!(temp.len(), 1);
    assert!(temp[0].protected_inside);
    assert_eq!(temp[0].freeable_bytes(), 10 * MIB);
}

// The scan screen shows where the rules are: every rule, then every candidate, then the sizes.
#[test]
fn the_stages_of_the_candidates_are_reported_in_order() {
    let tree = temp_with_project();
    let env = MapEnv::new(ENV);
    let protected = ProtectedSet::build_basic(&env, &FixedSyncRoots::default());
    let probe = DirsProbe::new(&[r"C:\Users\usuario"]);
    let resolver = Resolver::new(&env, &protected, &probe, &MarkerSettings::new());
    let rules = load_embedded().unwrap();
    let stages = Mutex::new(Vec::new());
    let report = build_candidates_with_stage(
        &CandidateInputs {
            rules: &rules,
            resolver: &resolver,
            protected: &protected,
            tree: &tree,
            volume: VolumeClass::Fixed,
            upcase: &UnicodeUpCase,
            links: &FakeLinks::default(),
            cancelled: &|| false,
        },
        &|s| stages.lock().unwrap().push(s),
    );
    let stages = stages.into_inner().unwrap();
    let total = rules.entries.len();
    assert_eq!(
        stages.first(),
        Some(&CandidateStage::Matching { done: 0, total })
    );
    assert!(stages.contains(&CandidateStage::Matching {
        done: total - 1,
        total
    }));
    let candidates = report.candidates.len();
    assert!(candidates > 0);
    assert!(stages.contains(&CandidateStage::Checking {
        done: candidates - 1,
        total: candidates
    }));
    assert_eq!(stages.last(), Some(&CandidateStage::Measuring));
}

#[test]
fn req030_the_root_of_a_rule_without_wildcards_is_cleaned_only_inside() {
    // `%TEMP%` is the pattern of `user-temp`: the candidate is the folder itself.
    let report = run(&nested_tree(), VolumeClass::Fixed);
    let temp = &report.candidates[index_of(&report, "user-temp")];
    assert!(temp.contents_only);
    assert!(!temp.protected_inside);
    assert_eq!(temp.freeable_bytes(), 40 * MIB);
}

#[test]
fn req030_a_wildcard_match_without_protected_entries_is_offered_whole() {
    let mut b = Builder::new(r"C:\");
    b.file(
        &format!(r"{LOCAL}\Google\Chrome\User Data\Default\Cache\data_1"),
        8 * MIB,
    );
    let report = run(&b.finish(), VolumeClass::Fixed);
    let cache = find(&report, "chrome-cache");
    assert_eq!(cache.len(), 1);
    assert!(!cache[0].contents_only);
    assert!(!cache[0].protected_inside);
    assert_eq!(cache[0].freeable_bytes(), 8 * MIB);
}

#[test]
fn a_cancelled_estimate_stops_without_reading_the_files() {
    use spacewise_rules::estimate::estimate_selection_cancellable;
    let tree = d3d_tree(|_| {});
    let root = d3d_root(&tree);
    let links = FakeLinks::default();

    let live = estimate_selection_cancellable(&tree, &[root], &links, &HashSet::new(), &|| false);
    let cut = estimate_selection_cancellable(&tree, &[root], &links, &HashSet::new(), &|| true);

    // Not cancelled: the same figure as the plain estimate.
    assert_eq!(live[0], estimate_selection(&tree, &[root], &links)[0]);
    assert_eq!(live[0].on_disk, 100 * MIB);
    // Cancelled from the start: the files of the batch are not queried and nothing is counted.
    assert_eq!(cut[0].on_disk, 0);
}

// ---- REQ-030 with REQ-097: excluded and protected entries in the same candidate ------------

/// `%TEMP%` holding 17 MiB that can go, plus every way an excluded and a protected entry can
/// meet: (a) an excluded folder, (b) a protected entry, (c) an excluded folder inside a
/// protected one and (d) a protected entry inside an excluded folder.
fn temp_with_kept_entries() -> Tree {
    let mut b = Builder::new(r"C:\");
    b.file(&format!(r"{LOCAL}\Temp\own.tmp"), 10 * MIB);
    b.file(&format!(r"{LOCAL}\Temp\build\out.log"), 5 * MIB);
    b.file(&format!(r"{LOCAL}\Temp\proyecto\notes.txt"), 2 * MIB);
    // (a) and (d): `keep` is excluded and holds a protected `.env`.
    b.file(&format!(r"{LOCAL}\Temp\keep\big.bin"), 300 * MIB);
    b.file(&format!(r"{LOCAL}\Temp\keep\.env"), 50 * MIB);
    // (b) and (c): `.git` is protected and holds an excluded `objects`.
    b.file(&format!(r"{LOCAL}\Temp\proyecto\.git\pack.bin"), 900 * MIB);
    b.file(
        &format!(r"{LOCAL}\Temp\proyecto\.git\objects\o.bin"),
        100 * MIB,
    );
    b.finish()
}

const KEPT_EXCLUSIONS: &[&str] = &[r"%TEMP%\keep", r"%TEMP%\proyecto\.git\objects"];

fn exclusion_set(patterns: &[&str]) -> spacewise_rules::exclusions::ExclusionSet {
    let list: Vec<String> = patterns.iter().map(|p| (*p).to_owned()).collect();
    spacewise_rules::exclusions::ExclusionSet::compile(
        &list,
        &MapEnv::new(ENV),
        &UnicodeUpCase,
        &spacewise_rules::normalize::NoShortNames,
    )
    .unwrap()
}

/// What the cleaner may really take from `root`: the files that the protected list with the
/// exclusions layered on it (the set the cleaning executors use) leaves free.
fn cleanable_bytes(tree: &Tree, root: NodeId, patterns: &[&str]) -> u64 {
    let layered = ProtectedSet::build_basic(&MapEnv::new(ENV), &FixedSyncRoots::default())
        .with_exclusions(exclusion_set(patterns));
    let mut total = 0;
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        if tree.is_dir(id) {
            stack.extend(tree.children(id));
        } else if !layered.is_protected(&tree.path(id)) {
            total += tree.on_disk(id);
        }
    }
    total
}

fn temp_after_exclusions(tree: &Tree, patterns: &[&str]) -> (CandidateReport, usize) {
    let report = spacewise_rules::exclusions::apply_to_report(
        run(tree, VolumeClass::Fixed),
        tree,
        &exclusion_set(patterns),
        &UnicodeUpCase,
        &spacewise_rules::normalize::NoShortNames,
        &FakeLinks::default(),
    );
    let index = index_of(&report, "user-temp");
    (report, index)
}

#[test]
fn req097_excluded_and_protected_entries_are_each_left_out_of_the_estimate_once() {
    let tree = temp_with_kept_entries();
    let (report, index) = temp_after_exclusions(&tree, KEPT_EXCLUSIONS);
    let temp = &report.candidates[index];
    assert!(temp.protected_inside && temp.contents_only);
    let cleanable = cleanable_bytes(&tree, temp.node, KEPT_EXCLUSIONS);
    assert_eq!(cleanable, 17 * MIB, "the oracle itself");
    assert_eq!(
        temp.freeable_bytes(),
        cleanable,
        "neither the protected `.git` nor the excluded `keep` count, and nothing counts twice"
    );
    assert_eq!(temp.estimate.logical, 17 * MIB);
    assert_eq!(temp.estimate.files, 3);
    assert_eq!(report.total_freeable_bytes(), 17 * MIB);
    assert_eq!(report.selection_freeable_bytes(&[index]), 17 * MIB);
}

#[test]
fn req097_each_way_an_excluded_and_a_protected_entry_meet_frees_only_the_rest() {
    let tree = temp_with_kept_entries();
    // One shape at a time: (a) an excluded folder with (b) the protected `.git`, then (c) an
    // excluded folder inside the protected one, then (d) a protected entry inside an excluded
    // folder. Each figure must be what the cleaner may really take.
    for patterns in [
        &[r"%TEMP%\keep"][..],
        &[r"%TEMP%\proyecto\.git\objects"][..],
        &[r"%TEMP%\keep\**"][..],
        &[r"%TEMP%\proyecto"][..],
        KEPT_EXCLUSIONS,
    ] {
        let (report, index) = temp_after_exclusions(&tree, patterns);
        let temp = &report.candidates[index];
        assert_eq!(
            temp.freeable_bytes(),
            cleanable_bytes(&tree, temp.node, patterns),
            "{patterns:?}"
        );
    }
    // Without exclusions the protected entries alone are left out (`.env` in `keep` too).
    let report = run(&tree, VolumeClass::Fixed);
    let temp = &report.candidates[index_of(&report, "user-temp")];
    assert_eq!(temp.freeable_bytes(), (17 + 300) * MIB);
    assert_eq!(temp.protected_entries.len(), 2, "`.git` and `.env`");
}

// ---- 0.4 REQ-008 and REQ-031: the figures of a plan, file by file ----------------------------

#[test]
fn req008_the_files_of_a_plan_add_up_to_its_figures_and_say_why_they_are_zero() {
    let mut b = Builder::new(r"C:\");
    let alone = b.file(r"tool\own.bin", 100);
    let inner = b.file(r"tool\web\a.js", 10);
    let with_tool = b.file(r"tool\web\linked.js", 7);
    let in_tool = b.file(r"tool\linked.js", 7);
    let outside = b.file(r"tool\web\outside.js", 5);
    b.file(r"keep\outside.js", 5);
    let twin_a = b.file(r"cache\1.bin", 3);
    let twin_b = b.file(r"cache\2.bin", 3);
    let cloud = b.file_with(r"cache\cloud.bin", 9, NodeFlags::CLOUD_ONLY);
    b.file(r"cache\.git\kept", 50);
    let (tool, web, cache, git) = (
        b.dir("tool"),
        b.dir(r"tool\web"),
        b.dir("cache"),
        b.dir(r"cache\.git"),
    );
    let tree = b.finish();
    let mut links = FakeLinks::default();
    for (index, files) in [
        (1, [r"C:\tool\web\linked.js", r"C:\tool\linked.js"]),
        (2, [r"C:\tool\web\outside.js", r"C:\keep\outside.js"]),
        (3, [r"C:\cache\1.bin", r"C:\cache\2.bin"]),
    ] {
        for file in files {
            links.set(file, index, 2);
        }
    }
    let figures = |roots: &[PlanRoot]| {
        let mut heard: Vec<FileShare> = Vec::new();
        let est = estimate_plan(&tree, roots, &links, &HashSet::from([git]), &mut |s| {
            heard.push(s);
        });
        for (i, e) in est.iter().enumerate() {
            let sum: u64 = heard.iter().filter(|s| s.root == i).map(|s| s.bytes).sum();
            assert_eq!(sum, e.on_disk, "root {i}");
        }
        let notes: HashMap<NodeId, (usize, u64, FileNote)> = heard
            .iter()
            .map(|s| (s.node, (s.root, s.bytes, s.note)))
            .collect();
        assert_eq!(notes.len(), heard.len(), "each file once");
        (est.iter().map(|e| e.on_disk).collect::<Vec<_>>(), notes)
    };
    let root = |node, tool| PlanRoot { node, tool };
    // The order of the roots changes nothing: what is inside the tool counts for itself.
    for roots in [
        [root(tool, true), root(web, false), root(cache, false)],
        [root(web, false), root(tool, true), root(cache, false)],
    ] {
        let at = |node| roots.iter().position(|r| r.node == node).unwrap();
        let (sizes, notes) = figures(&roots);
        assert_eq!(
            (sizes[at(tool)], sizes[at(web)], sizes[at(cache)]),
            (107, 10, 3)
        );
        assert_eq!(notes[&alone], (at(tool), 100, FileNote::Counted));
        assert_eq!(notes[&inner], (at(web), 10, FileNote::Counted));
        // Both names are in the plan: it counts for the tool, which may not run.
        assert_eq!(notes[&with_tool], (at(web), 0, FileNote::SameFile));
        assert_eq!(notes[&in_tool], (at(tool), 7, FileNote::Counted));
        assert_eq!(notes[&outside], (at(web), 0, FileNote::Shared));
        assert_eq!(notes[&twin_a], (at(cache), 3, FileNote::Counted));
        assert_eq!(notes[&twin_b], (at(cache), 0, FileNote::SameFile));
        assert_eq!(notes[&cloud], (at(cache), 0, FileNote::Cloud));
        assert_eq!(notes.len(), 8, "what is protected is not walked");
    }
    // Without the tool, the folder promises the same, and never what the tool would free.
    let (sizes, notes) = figures(&[root(web, false)]);
    assert_eq!(sizes, [10]);
    assert_eq!(notes[&with_tool], (0, 0, FileNote::Shared));
}

// ---- REQ-003: recent temporary files stay -------------------------------------------------

mod recent {
    use std::collections::HashMap;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime};

    use spacewise_rules::candidates::build_candidates_with_dates;
    use spacewise_rules::recent::{DateSource, EntryDates};

    use super::*;

    const HOUR: u64 = 3600;

    /// `(created, written)` in hours before now (negative: the future) by path below `Temp`; what
    /// is not listed is old, and `None` cannot be read. Folders list what is listed below them.
    struct FakeDates {
        now: SystemTime,
        entries: HashMap<PathBuf, Option<(i64, i64)>>,
    }

    fn ticks(now: SystemTime, hours_ago: i64) -> u64 {
        let unix = now
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let at = i64::try_from(unix).unwrap() - hours_ago * 3600;
        (u64::try_from(at).unwrap() + 11_644_473_600) * 10_000_000
    }

    impl FakeDates {
        fn dates(&self, path: &Path) -> io::Result<EntryDates> {
            let (created, written) = match self.entries.get(path) {
                Some(Some(hours)) => *hours,
                Some(None) => return Err(io::ErrorKind::PermissionDenied.into()),
                None => (48, 48),
            };
            Ok(EntryDates {
                created: ticks(self.now, created),
                written: ticks(self.now, written),
                is_folder: path.extension().is_none(),
                is_cloud: false,
            })
        }
    }

    impl DateSource for FakeDates {
        fn entry(&self, path: &Path) -> io::Result<EntryDates> {
            self.dates(path)
        }

        fn children(&self, folder: &Path) -> io::Result<Vec<(PathBuf, EntryDates)>> {
            self.entries
                .keys()
                .filter(|p| p.parent() == Some(folder))
                .map(|p| Ok((p.clone(), self.dates(p)?)))
                .collect()
        }
    }

    fn temp(rel: &str) -> PathBuf {
        PathBuf::from(format!(r"C:\{LOCAL}\Temp\{rel}"))
    }

    fn run_dated(tree: &Tree, dates: &[(&str, Option<(i64, i64)>)]) -> CandidateReport {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(500_000 * HOUR);
        let source = FakeDates {
            now,
            entries: dates.iter().map(|(p, d)| (temp(p), *d)).collect(),
        };
        let env = MapEnv::new(ENV);
        let protected = ProtectedSet::build_basic(&env, &FixedSyncRoots::default());
        let probe = DirsProbe::new(&[r"C:\Users\usuario"]);
        let resolver = Resolver::new(&env, &protected, &probe, &MarkerSettings::new());
        build_candidates_with_dates(
            &CandidateInputs {
                rules: &load_embedded().unwrap(),
                resolver: &resolver,
                protected: &protected,
                tree,
                volume: VolumeClass::Fixed,
                upcase: &UnicodeUpCase,
                links: &FakeLinks::default(),
                cancelled: &|| false,
            },
            &|_| {},
            &source,
            now,
        )
    }

    #[test]
    fn req003_recent_entries_of_temp_are_left_out_of_the_estimate() {
        let mut b = Builder::new(r"C:\");
        for (name, mib) in [
            ("old.tmp", 1),
            ("new.tmp", 2),
            ("copied.tmp", 4),
            ("future.tmp", 8),
            ("unreadable.tmp", 16),
            (r"old\a\b\c.tmp", 32),
            (r"live\a\b\c.tmp", 64),
            (r"denied\a.tmp", 128),
            ("edge.tmp", 256),
        ] {
            b.file(&format!(r"{LOCAL}\Temp\{name}"), mib * MIB);
        }
        let tree = b.finish();
        let old = Some((48, 48));
        let report = run_dated(
            &tree,
            &[
                ("new.tmp", Some((0, 0))),
                // Copied now from an old file: the write date is the old one.
                ("copied.tmp", Some((0, 900))),
                ("future.tmp", Some((48, -5))),
                ("unreadable.tmp", None),
                ("edge.tmp", Some((25, 25))),
                (r"old\a", old),
                (r"old\a\b", old),
                (r"old\a\b\c.tmp", old),
                (r"live\a", old),
                (r"live\a\b", old),
                (r"live\a\b\c.tmp", Some((48, 1))),
                (r"denied\a.tmp", None),
            ],
        );
        let temp = find(&report, "user-temp")[0];
        let mut kept: Vec<String> = temp
            .recent_entries
            .iter()
            .map(|n| tree.name_lossy(*n))
            .collect();
        kept.sort();
        assert_eq!(
            kept,
            [
                "copied.tmp",
                "denied",
                "future.tmp",
                "live",
                "new.tmp",
                "unreadable.tmp"
            ]
        );
        assert_eq!(temp.freeable_bytes(), (1 + 32 + 256) * MIB);
        let index = index_of(&report, "user-temp");
        let (roots, left_out) = report
            .plan_layout(&[index])
            .estimate_inputs(&report.candidates);
        let plan = estimate_plan(&tree, &roots, &FakeLinks::default(), &left_out, &mut |_| {});
        assert_eq!(plan[0].on_disk, temp.freeable_bytes(), "the plan agrees");
    }

    /// REQ-003: with nothing left to clean the row is not offered; what another rule or the
    /// protected list explains still is.
    #[test]
    fn req003_a_temp_folder_with_only_recent_entries_is_not_offered() {
        let mut b = Builder::new(r"C:\");
        b.file(&format!(r"{LOCAL}\Temp\new.tmp"), MIB);
        b.file(&format!(r"{LOCAL}\Temp\wsl-crashes\a.dmp"), 2 * MIB);
        let tree = b.finish();
        let now = Some((0, 0));
        let report = run_dated(&tree, &[("new.tmp", now), ("wsl-crashes", now)]);
        assert!(find(&report, "user-temp").is_empty());
        let crashes = find(&report, "wsl-crashes")[0];
        assert_eq!(
            (crashes.freeable_bytes(), crashes.nested_in),
            (2 * MIB, None)
        );

        let mut b = Builder::new(r"C:\");
        b.file(&format!(r"{LOCAL}\Temp\.git\a.pack"), MIB);
        let report = run_dated(&b.finish(), &[]);
        let temp = find(&report, "user-temp")[0];
        assert!(temp.protected_inside && temp.freeable_bytes() == 0);
    }

    /// Another rule that designates a recent folder cleans it on its own, counted once.
    #[test]
    fn req003_a_recent_folder_with_its_own_rule_is_not_part_of_temp() {
        let tree = nested_tree();
        let report = run_dated(&tree, &[("wsl-crashes", Some((0, 0)))]);
        let outer = index_of(&report, "user-temp");
        let inner = index_of(&report, "wsl-crashes");
        assert_eq!(report.candidates[outer].freeable_bytes(), 10 * MIB);
        assert_eq!(report.candidates[inner].freeable_bytes(), 30 * MIB);
        assert_eq!(report.candidates[inner].nested_in, None);
        let layout = report.plan_layout(&[outer, inner]);
        assert!(layout.contained.is_empty(), "both run");
        let (roots, left_out) = layout.estimate_inputs(&report.candidates);
        let plan = estimate_plan(&tree, &roots, &FakeLinks::default(), &left_out, &mut |_| {});
        assert_eq!(plan.iter().map(|e| e.on_disk).sum::<u64>(), 40 * MIB);
        assert_eq!(plan[0].on_disk, 10 * MIB);
    }

    #[test]
    fn req003_the_users_exclusions_do_not_bring_recent_entries_back() {
        use spacewise_rules::exclusions::{ExclusionSet, apply_to_report};
        use spacewise_rules::normalize::NoShortNames;

        let mut b = Builder::new(r"C:\");
        b.file(&format!(r"{LOCAL}\Temp\old.tmp"), MIB);
        b.file(&format!(r"{LOCAL}\Temp\new.tmp"), 2 * MIB);
        b.file(&format!(r"{LOCAL}\Temp\mine\a.tmp"), 4 * MIB);
        let tree = b.finish();
        let report = run_dated(&tree, &[("new.tmp", Some((0, 0)))]);
        let env = MapEnv::new(ENV);
        let exclusions = ExclusionSet::compile(
            &[format!(r"C:\{LOCAL}\Temp\mine")],
            &env,
            &UnicodeUpCase,
            &NoShortNames,
        )
        .unwrap();
        let report = apply_to_report(
            report,
            &tree,
            &exclusions,
            &UnicodeUpCase,
            &NoShortNames,
            &FakeLinks::default(),
        );
        assert_eq!(find(&report, "user-temp")[0].freeable_bytes(), MIB);
    }
}

// ---- REQ-006: Steam downloads without a game ----------------------------------------------

fn steam_report(files: &[&str], steamapps: NodeFlags) -> Vec<String> {
    let mut b = Builder::new(r"C:\");
    let library = r"Program Files (x86)\Steam";
    let parent = b.dir(library);
    let id =
        b.b.add(
            Some(parent),
            &w("steamapps"),
            NodeInfo {
                flags: NodeFlags::DIR.with(steamapps),
                ..NodeInfo::default()
            },
        )
        .unwrap();
    b.dirs.insert(format!(r"{library}\steamapps"), id);
    for file in files {
        b.file(&format!(r"{library}\steamapps\{file}"), MIB);
    }
    let report = run(&b.finish(), VolumeClass::Fixed);
    find(&report, "steam-downloading")
        .iter()
        .map(|c| c.path.rsplit('\\').next().unwrap().to_owned())
        .collect()
}

#[test]
fn req006_only_steam_downloads_without_a_game_are_proposed() {
    let files = [
        r"downloading\570\a.bin",
        r"downloading\730\a.bin",
        r"downloading\temp\a.bin",
        r"downloading\state_570_571.patch",
        r"downloading\440",
        "AppManifest_730.ACF",
    ];
    assert_eq!(steam_report(&files, NodeFlags::NONE), ["570"]);
    for mark in [
        NodeFlags::UNREADABLE,
        NodeFlags::TRUNCATED,
        NodeFlags::NOT_ENTERED,
    ] {
        assert!(steam_report(&files, mark).is_empty(), "{mark:?}");
    }
}

/// REQ-007: the local history of an IDE next to its caches is never reached.
#[test]
fn req007_jetbrains_local_history_is_not_reached() {
    let mut b = Builder::new(r"C:\");
    for folder in ["caches", "index", "LocalHistory", "plugins", "projects"] {
        b.file(
            &format!(r"{LOCAL}\JetBrains\WebStorm2025.3\{folder}\a.bin"),
            MIB,
        );
    }
    let report = run(&b.finish(), VolumeClass::Fixed);
    let mut found: Vec<&str> = find(&report, "jetbrains-caches")
        .iter()
        .map(|c| c.path.rsplit('\\').next().unwrap())
        .collect();
    found.sort_unstable();
    assert_eq!(found, ["caches", "index"]);
}
