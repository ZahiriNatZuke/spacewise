//! Where `pip` is found on Windows (REQ-024, REQ-074): each lookup path over a simulated file
//! system and environment. Nothing here runs a program; only file existence is involved.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use spacewise_cleaner::command::Resolver;
use spacewise_cleaner::python_lookup::{
    Found, PythonHints, RegisteredPython, pip_candidates, sort_registered, user_folder_of_tag,
    version_of_folder, version_of_tag,
};
use spacewise_rules::model::ToolId;

struct Fs {
    dir: tempfile::TempDir,
}

impl Fs {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    /// A non-empty file standing in for an executable.
    fn exe(&self, rel: &str) -> PathBuf {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"MZ fake").unwrap();
        p
    }

    /// An empty file: what a Microsoft Store app execution alias looks like.
    fn stub(&self, rel: &str) -> PathBuf {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"").unwrap();
        p
    }

    /// The `pip` package inside the `site-packages` folder `rel`.
    fn pip(&self, rel: &str) -> PathBuf {
        let site = self.path(rel);
        std::fs::create_dir_all(site.join("pip")).unwrap();
        std::fs::write(site.join("pip").join("__main__.py"), "#").unwrap();
        site
    }

    /// A full install under `rel`: `python.exe` and `Lib\site-packages\pip`.
    fn install(&self, rel: &str) -> PathBuf {
        self.pip(&format!(r"{rel}\Lib\site-packages"));
        self.exe(&format!(r"{rel}\python.exe"))
    }

    fn hints(&self) -> PythonHints {
        PythonHints {
            local_app_data: Some(self.path("Local")),
            app_data: Some(self.path("Roaming")),
            windir: Some(self.path("Windows")),
            registered: Vec::new(),
        }
    }
}

fn resolver(path_dirs: &[PathBuf], hints: PythonHints) -> Resolver {
    let path = std::env::join_paths(path_dirs).unwrap();
    Resolver::new(&path, &[]).with_python_hints(hints)
}

fn same(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        p.canonicalize()
            .unwrap_or_else(|_| p.to_path_buf())
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_lowercase()
    };
    norm(a) == norm(b)
}

fn resolved(r: &Resolver) -> (PathBuf, PathBuf) {
    let t = r.resolve(ToolId::Pip).expect("pip must resolve");
    (t.exe, t.pip_site.expect("site"))
}

#[test]
fn pip_on_path_is_mapped_back_to_the_python_of_its_install() {
    let fs = Fs::new();
    let python = fs.install(r"Py\Python311");
    fs.exe(r"Py\Python311\Scripts\pip.exe");
    let r = resolver(&[fs.path(r"Py\Python311\Scripts")], fs.hints());
    let (exe, site) = resolved(&r);
    assert!(same(&exe, &python), "{}", exe.display());
    assert!(same(&site, &fs.path(r"Py\Python311\Lib\site-packages")));
    let first = &pip_candidates(&[fs.path(r"Py\Python311\Scripts")], &fs.hints(), &[])[0];
    assert_eq!(first.found, Found::PipOnPath);
}

#[test]
fn pip3_on_path_counts_too() {
    let fs = Fs::new();
    let python = fs.install(r"Py\Python313");
    fs.exe(r"Py\Python313\Scripts\pip3.exe");
    let r = resolver(&[fs.path(r"Py\Python313\Scripts")], fs.hints());
    assert!(same(&resolved(&r).0, &python));
}

#[test]
fn the_py_launcher_in_windir_leads_to_the_registered_interpreters() {
    // The user's case: Python installed for the py launcher only, nothing on PATH.
    let fs = Fs::new();
    fs.exe(r"Windows\py.exe");
    let python = fs.install(r"Programs\Python312");
    let mut hints = fs.hints();
    hints.registered = vec![RegisteredPython {
        tag: "3.12".into(),
        exe: python.clone(),
    }];
    let candidates = pip_candidates(&[], &hints, &[]);
    assert_eq!(candidates[0].found, Found::PyLauncher);
    let r = resolver(&[], hints);
    let (exe, site) = resolved(&r);
    assert!(same(&exe, &python));
    assert!(same(
        &site,
        &fs.path(r"Programs\Python312\Lib\site-packages")
    ));
    // What launches is python.exe, never py.exe.
    assert!(exe.to_string_lossy().to_lowercase().ends_with("python.exe"));
}

#[test]
fn the_per_user_py_launcher_counts_as_the_launcher() {
    let fs = Fs::new();
    fs.exe(r"Local\Programs\Python\Launcher\py.exe");
    let python = fs.install(r"Elsewhere\Python310");
    let mut hints = fs.hints();
    hints.registered = vec![RegisteredPython {
        tag: "3.10".into(),
        exe: python.clone(),
    }];
    assert!(hints.has_py_launcher());
    let candidates = pip_candidates(&[], &hints, &[]);
    assert_eq!(candidates[0].found, Found::PyLauncher);
    assert!(same(&resolved(&resolver(&[], hints)).0, &python));
}

#[test]
fn python_on_path_skips_the_store_aliases_and_takes_the_next_one() {
    let fs = Fs::new();
    // The alias comes first on PATH, as on a fresh Windows; even a pip next to it is ignored.
    fs.stub(r"Local\Microsoft\WindowsApps\python.exe");
    fs.stub(r"Local\Microsoft\WindowsApps\python3.exe");
    fs.pip(r"Local\Microsoft\WindowsApps\Lib\site-packages");
    let python = fs.install(r"Tools\Python312");
    let dirs = [
        fs.path(r"Local\Microsoft\WindowsApps"),
        fs.path(r"Tools\Python312"),
    ];
    let candidates = pip_candidates(&dirs, &fs.hints(), &[]);
    assert!(
        candidates
            .iter()
            .all(|c| !c.python.to_string_lossy().contains("WindowsApps")),
        "{candidates:?}"
    );
    assert_eq!(candidates[0].found, Found::PythonOnPath);
    assert!(same(&resolved(&resolver(&dirs, fs.hints())).0, &python));
}

#[test]
fn an_empty_python_exe_anywhere_is_treated_as_an_alias() {
    let fs = Fs::new();
    fs.stub(r"Odd\python.exe");
    fs.pip(r"Odd\Lib\site-packages");
    let hints = fs.hints();
    assert!(hints.is_store_stub(&fs.path(r"Odd\python.exe")));
    assert!(pip_candidates(&[fs.path("Odd")], &hints, &[]).is_empty());
    assert!(
        resolver(&[fs.path("Odd")], hints)
            .resolve(ToolId::Pip)
            .is_err()
    );
}

#[test]
fn python3_exe_on_path_is_found() {
    let fs = Fs::new();
    fs.pip(r"P\Lib\site-packages");
    let python3 = fs.exe(r"P\python3.exe");
    let r = resolver(&[fs.path("P")], fs.hints());
    assert!(same(&resolved(&r).0, &python3));
}

#[test]
fn per_user_installs_are_found_newest_first() {
    let fs = Fs::new();
    fs.install(r"Local\Programs\Python\Python39");
    let newest = fs.install(r"Local\Programs\Python\Python312");
    fs.install(r"Local\Programs\Python\Python310");
    let candidates = pip_candidates(&[], &fs.hints(), &[]);
    assert!(candidates.iter().all(|c| c.found == Found::PerUser));
    assert!(same(&candidates[0].python, &newest));
    assert!(same(&resolved(&resolver(&[], fs.hints())).0, &newest));
}

#[test]
fn a_user_site_under_appdata_is_paired_with_an_interpreter_of_its_version() {
    // `pip install --user`: Scripts\pip.exe and site-packages under %APPDATA%\Python\Python312.
    let fs = Fs::new();
    let python = fs.exe(r"Local\Programs\Python\Python312\python.exe");
    fs.exe(r"Roaming\Python\Python312\Scripts\pip.exe");
    let site = fs.pip(r"Roaming\Python\Python312\site-packages");
    fs.pip(r"Roaming\Python\Python311\site-packages");
    let dirs = [fs.path(r"Roaming\Python\Python312\Scripts")];
    let (exe, got) = resolved(&resolver(&dirs, fs.hints()));
    assert!(same(&exe, &python));
    assert!(same(&got, &site), "{}", got.display());
}

#[test]
fn a_registered_tag_names_its_user_site() {
    let fs = Fs::new();
    let python = fs.exe(r"Custom\python.exe");
    let site = fs.pip(r"Roaming\Python\Python311-32\site-packages");
    let mut hints = fs.hints();
    hints.registered = vec![RegisteredPython {
        tag: "3.11-32".into(),
        exe: python.clone(),
    }];
    let (exe, got) = resolved(&resolver(&[], hints));
    assert!(same(&exe, &python));
    assert!(same(&got, &site));
}

#[test]
fn the_registry_is_the_last_step_without_the_launcher() {
    let fs = Fs::new();
    let per_user = fs.install(r"Local\Programs\Python\Python311");
    let registered = fs.install(r"Machine\Python313");
    let mut hints = fs.hints();
    hints.registered = vec![RegisteredPython {
        tag: "3.13".into(),
        exe: registered.clone(),
    }];
    let candidates = pip_candidates(&[], &hints, &[]);
    let order: Vec<Found> = candidates.iter().map(|c| c.found).collect();
    assert_eq!(order.first(), Some(&Found::PerUser));
    assert_eq!(order.last(), Some(&Found::Registry));
    assert!(same(&resolved(&resolver(&[], hints.clone())).0, &per_user));

    // Without pip in the per-user install, the registered one is used.
    std::fs::remove_dir_all(fs.path(r"Local\Programs\Python\Python311\Lib")).unwrap();
    assert!(same(&resolved(&resolver(&[], hints)).0, &registered));
}

#[test]
fn the_steps_come_in_the_documented_order() {
    let fs = Fs::new();
    fs.exe(r"Windows\py.exe");
    fs.install(r"A");
    fs.exe(r"A\Scripts\pip.exe");
    fs.install(r"B");
    fs.install(r"Local\Programs\Python\Python312");
    let reg = fs.install(r"C\Python313");
    let mut hints = fs.hints();
    hints.registered = vec![RegisteredPython {
        tag: "3.13".into(),
        exe: reg,
    }];
    let dirs = [fs.path(r"A\Scripts"), fs.path("B")];
    let order: Vec<Found> = pip_candidates(&dirs, &hints, &[])
        .iter()
        .map(|c| c.found)
        .collect();
    let mut steps = order.clone();
    steps.dedup();
    assert_eq!(
        steps,
        [
            Found::PipOnPath,
            Found::PyLauncher,
            Found::PythonOnPath,
            Found::PerUser
        ],
        "{order:?}"
    );
}

#[test]
fn an_interpreter_without_pip_anywhere_leaves_the_rule_as_a_guide() {
    let fs = Fs::new();
    fs.exe(r"Local\Programs\Python\Python312\python.exe");
    fs.exe(r"Windows\py.exe");
    let mut hints = fs.hints();
    hints.registered = vec![RegisteredPython {
        tag: "3.12".into(),
        exe: fs.path(r"Local\Programs\Python\Python312\python.exe"),
    }];
    let err = resolver(&[], hints)
        .resolve(ToolId::Pip)
        .expect_err("no pip package anywhere");
    assert!(err.0.contains("pip"), "{}", err.0);
}

#[test]
fn an_interpreter_in_an_excluded_directory_is_never_used() {
    let fs = Fs::new();
    fs.install(r"Local\Programs\Python\Python312");
    let excluded = [fs.path(r"Local\Programs\Python\Python312")];
    assert!(pip_candidates(&[], &fs.hints(), &excluded).is_empty());
    let r = Resolver::new(std::ffi::OsStr::new(""), &excluded).with_python_hints(fs.hints());
    assert!(r.resolve(ToolId::Pip).is_err());
}

#[test]
fn relative_registry_paths_are_ignored() {
    let fs = Fs::new();
    let mut hints = fs.hints();
    hints.registered = vec![RegisteredPython {
        tag: "3.12".into(),
        exe: PathBuf::from(r"relative\python.exe"),
    }];
    assert!(pip_candidates(&[], &hints, &[]).is_empty());
}

#[test]
fn versions_tags_and_user_folders_parse() {
    assert_eq!(version_of_folder("Python312"), Some((3, 12)));
    assert_eq!(version_of_folder("python39-32"), Some((3, 9)));
    assert_eq!(version_of_folder("Python"), None);
    assert_eq!(version_of_folder("Launcher"), None);
    assert_eq!(version_of_folder("Python3"), None);
    assert_eq!(version_of_tag("3.12"), Some((3, 12)));
    assert_eq!(version_of_tag("3.12-32"), Some((3, 12)));
    assert_eq!(version_of_tag("3.13t"), Some((3, 13)));
    assert_eq!(version_of_tag("ContinuumAnalytics"), None);
    assert_eq!(user_folder_of_tag("3.12").as_deref(), Some("Python312"));
    assert_eq!(
        user_folder_of_tag("3.12-32").as_deref(),
        Some("Python312-32")
    );
    let mut list = vec![
        RegisteredPython {
            tag: "3.9".into(),
            exe: PathBuf::from(r"C:\a\python.exe"),
        },
        RegisteredPython {
            tag: "3.12".into(),
            exe: PathBuf::from(r"C:\b\python.exe"),
        },
        RegisteredPython {
            tag: "3.12-32".into(),
            exe: PathBuf::from(r"C:\c\python.exe"),
        },
    ];
    sort_registered(&mut list);
    let tags: Vec<&str> = list.iter().map(|r| r.tag.as_str()).collect();
    assert_eq!(tags, ["3.12", "3.12-32", "3.9"]);
}
