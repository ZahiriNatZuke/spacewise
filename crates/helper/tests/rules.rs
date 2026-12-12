//! REQ-093: each rule in a sandbox, without admin: the folders of Windows are simulated and the
//! tools that change the system are replaced by a recorder.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::RefCell;
use std::fs;
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;

use spacewise_cleaner::revalidate::VolumeProbe;
use spacewise_helper::ffi::system::{Folders, hold_folders};
use spacewise_helper::protocol::{Outcome, RuleReport};
use spacewise_helper::rules::{self, Machine, Tool, Tools};
use spacewise_rules::elevated;
use spacewise_rules::protected::FixedSyncRoots;
use spacewise_scanner::volumes::VolumeClass;
use spacewise_testkit::tree::SyntheticTree;

struct Volumes(VolumeClass);

impl VolumeProbe for Volumes {
    fn class(&self, _letter: char) -> Option<VolumeClass> {
        Some(self.0)
    }
}

#[derive(Default)]
struct Recorder {
    calls: RefCell<Vec<String>>,
    update_was_stopped: bool,
    fail: Option<i32>,
}

impl Recorder {
    fn call(&self, what: &str) -> io::Result<()> {
        self.calls.borrow_mut().push(what.to_owned());
        match self.fail {
            Some(code) => Err(io::Error::from_raw_os_error(code)),
            None => Ok(()),
        }
    }
}

impl Tools for Recorder {
    fn stop_update_service(&self) -> io::Result<bool> {
        self.call("stop").map(|()| !self.update_was_stopped)
    }

    fn start_update_service(&self) -> io::Result<()> {
        self.call("start")
    }

    fn run(&self, tool: Tool) -> io::Result<()> {
        self.call(&format!("{tool:?}"))
    }

    fn create_guard(&self, path: &Path) -> io::Result<()> {
        fs::File::create_new(path).map(drop)
    }

    fn compact(&self, disk: &Path) -> io::Result<()> {
        let name = disk.file_name().unwrap().to_string_lossy().to_lowercase();
        self.call(&name)
    }

    fn free_bytes(&self) -> io::Result<u64> {
        // Each question finds 1000 bytes more.
        let n = self.calls.borrow().len() as u64;
        Ok(n * 1000)
    }
}

/// `pc\Windows`, `pc\ProgramData` and `pc\Users\usuario` inside the temporary folder.
fn pc() -> (SyntheticTree, Folders) {
    let t = SyntheticTree::new().unwrap();
    let dir = |rel: &str| t.dir(rel).unwrap().to_string_lossy().into_owned();
    let folders = Folders {
        windows: dir(r"pc\Windows"),
        system32: dir(r"pc\Windows\System32"),
        program_data: dir(r"pc\ProgramData"),
        program_files: dir(r"pc\Program Files"),
        program_files_x86: dir(r"pc\Program Files (x86)"),
        profile: dir(r"pc\Users\usuario"),
    };
    (t, folders)
}

fn run_with(id: &str, folders: &Folders, tools: &Recorder, class: VolumeClass) -> RuleReport {
    rules::run(
        id,
        &Machine {
            env: &rules::environment(folders),
            sync: &FixedSyncRoots::default(),
            volumes: &Volumes(class),
            tools,
        },
    )
}

fn run(id: &str, folders: &Folders, tools: &Recorder) -> RuleReport {
    run_with(id, folders, tools, VolumeClass::Fixed)
}

#[test]
fn the_rules_that_delete_empty_their_folders_and_nothing_else() {
    // Rule, file it deletes, file next to it that stays.
    let cases = [
        (
            "windows-temp",
            r"pc\Windows\Temp\a\b.tmp",
            r"pc\Windows\System32\kernel32.dll",
        ),
        (
            "windows-update-cache",
            r"pc\Windows\SoftwareDistribution\Download\x\y.cab",
            r"pc\Windows\SoftwareDistribution\DataStore\DataStore.edb",
        ),
        (
            "wer-reports",
            r"pc\ProgramData\Microsoft\Windows\WER\ReportArchive\r.wer",
            r"pc\ProgramData\Microsoft\Windows\Start Menu\x.lnk",
        ),
        (
            "kernel-dumps",
            r"pc\Windows\Minidump\m.dmp",
            r"pc\Windows\notepad.exe",
        ),
        (
            "windows-logs",
            r"pc\Windows\Logs\CBS\CBS.log",
            r"pc\Windows\WinSxS\manifest.xml",
        ),
        (
            "nvidia-app-ota",
            r"pc\ProgramData\NVIDIA Corporation\NVIDIA App\UpdateFramework\ota-artifacts\p\i.exe",
            r"pc\ProgramData\NVIDIA Corporation\NVIDIA App\UpdateFramework\state.json",
        ),
        (
            "game-pso-libs",
            r"pc\ProgramData\Naughty Dog\Game\psolibs\p.bin",
            r"pc\ProgramData\Naughty Dog\Game\save.bin",
        ),
    ];
    for (id, gone, stays) in cases {
        let (t, folders) = pc();
        let gone = t.file(gone, &vec![1; 50_000]).unwrap();
        let stays = t.file(stays, b"x").unwrap();
        let report = run(id, &folders, &Recorder::default());
        assert_eq!(report.outcome, Outcome::Done, "{id}: {report:?}");
        assert!(report.deleted >= 1 && report.freed_bytes >= 50_000, "{id}");
        assert!(!gone.exists() && stays.exists(), "{id}");
        // Again: nothing left to do.
        let again = run(id, &folders, &Recorder::default());
        assert_eq!(again.outcome, Outcome::Nothing, "{id}");
    }
}

#[test]
fn the_folder_of_the_rule_itself_stays() {
    let (t, folders) = pc();
    t.file(r"pc\Windows\Temp\x.tmp", b"x").unwrap();
    run("windows-temp", &folders, &Recorder::default());
    assert!(t.path(r"pc\Windows\Temp").is_dir());
}

#[test]
fn an_emptied_folder_always_keeps_one_guard() {
    let (t, folders) = pc();
    let guards = || -> Vec<_> {
        fs::read_dir(t.path(r"pc\Windows\Temp"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect()
    };
    t.file(r"pc\Windows\Temp\x.tmp", b"x").unwrap();
    let report = run("windows-temp", &folders, &Recorder::default());
    assert_eq!((report.outcome, report.kept), (Outcome::Done, 0));
    let first = guards();
    assert!(first.len() == 1 && first[0].starts_with("spacewise-keep-"));

    // The next cleanup leaves a new one and takes the old one away.
    t.file(r"pc\Windows\Temp\y.tmp", b"x").unwrap();
    run("windows-temp", &folders, &Recorder::default());
    let second = guards();
    assert!(second.len() == 1 && second != first, "{second:?}");
}

#[test]
fn held_folders_cannot_be_swapped() {
    let (t, _) = pc();
    let disk = t.file(r"pc\Users\usuario\disk\d.vhdx", b"x").unwrap();
    let folder = disk.parent().unwrap();
    let held = hold_folders(&disk).unwrap();
    assert!(fs::rename(folder, t.path("elsewhere")).is_err());
    drop(held);
    fs::rename(folder, t.path("elsewhere")).unwrap();
    t.junction(r"pc\Users\usuario\disk", &t.path("elsewhere"))
        .unwrap();
    assert!(hold_folders(&disk).is_err(), "through a link");
}

#[test]
fn a_single_dump_file_is_deleted() {
    let (t, folders) = pc();
    let dump = t.file(r"pc\Windows\MEMORY.DMP", &[1; 9_000]).unwrap();
    let report = run("kernel-dumps", &folders, &Recorder::default());
    assert_eq!((report.outcome, report.deleted), (Outcome::Done, 1));
    assert!(!dump.exists());
}

#[test]
fn what_the_protected_list_covers_stays() {
    let (t, folders) = pc();
    let git = t.file(r"pc\Windows\Temp\repo\.git\config", b"x").unwrap();
    let junk = t.file(r"pc\Windows\Temp\junk.tmp", b"x").unwrap();
    let report = run("windows-temp", &folders, &Recorder::default());
    assert_eq!(report.outcome, Outcome::Partial);
    assert!(report.kept >= 1);
    assert!(git.exists() && !junk.exists());
}

#[test]
fn a_link_inside_is_removed_without_following_it() {
    let (t, folders) = pc();
    let precious = t.file(r"outside\precious.txt", b"x").unwrap();
    t.dir(r"pc\Windows\Temp").unwrap();
    let link = t
        .junction(r"pc\Windows\Temp\link", &t.path("outside"))
        .unwrap();
    run("windows-temp", &folders, &Recorder::default());
    assert!(precious.exists());
    assert!(fs::symlink_metadata(link).is_err());
}

#[test]
fn a_rule_folder_reached_through_a_link_is_not_touched() {
    // The folder of the rule is a link.
    let (t, folders) = pc();
    let precious = t.file(r"outside\precious.txt", b"x").unwrap();
    t.junction(r"pc\Windows\Temp", &t.path("outside")).unwrap();
    let report = run("windows-temp", &folders, &Recorder::default());
    assert_eq!(report.outcome, Outcome::Nothing);
    assert!(precious.exists());

    // A folder above it is a link, also where the rule has a wildcard.
    let (t, folders) = pc();
    let precious = t.file(r"outside\psolibs\precious.txt", b"x").unwrap();
    t.dir(r"pc\ProgramData\Naughty Dog").unwrap();
    t.junction(r"pc\ProgramData\Naughty Dog\Game", &t.path("outside"))
        .unwrap();
    let report = run("game-pso-libs", &folders, &Recorder::default());
    assert_eq!(report.outcome, Outcome::Nothing);
    assert!(precious.exists());
}

#[test]
fn the_part_of_a_rule_in_the_profile_is_left_to_the_app() {
    let (t, folders) = pc();
    let own = t
        .file(
            r"pc\Users\usuario\AppData\Local\Microsoft\Windows\WER\r.wer",
            b"x",
        )
        .unwrap();
    let report = run("wer-reports", &folders, &Recorder::default());
    assert_eq!(report.outcome, Outcome::Nothing);
    assert!(own.exists());
}

#[test]
fn files_in_use_are_reported_as_such() {
    let (t, folders) = pc();
    let file = t.file(r"pc\Windows\Temp\used.log", b"x").unwrap();
    let _open = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&file)
        .unwrap();
    let report = run("windows-temp", &folders, &Recorder::default());
    assert_eq!(report.outcome, Outcome::InUse, "{report:?}");
    assert!(file.exists());
}

#[test]
fn nothing_is_deleted_on_a_drive_that_is_not_fixed() {
    let (t, folders) = pc();
    let file = t.file(r"pc\Windows\Temp\x.tmp", b"x").unwrap();
    let report = run_with(
        "windows-temp",
        &folders,
        &Recorder::default(),
        VolumeClass::Removable,
    );
    assert_eq!(report.outcome, Outcome::Failed);
    assert!(file.exists());
}

#[test]
fn the_update_service_is_stopped_and_comes_back_as_it_was() {
    let (t, folders) = pc();
    let file = r"pc\Windows\SoftwareDistribution\Download\x.cab";
    t.file(file, b"x").unwrap();
    let tools = Recorder::default();
    run("windows-update-cache", &folders, &tools);
    assert_eq!(*tools.calls.borrow(), ["stop", "start"]);

    let tools = Recorder {
        update_was_stopped: true,
        ..Recorder::default()
    };
    run("windows-update-cache", &folders, &tools);
    assert_eq!(*tools.calls.borrow(), ["stop"], "it was not running");

    // Without stopping it, nothing is deleted.
    let file = t.file(file, b"x").unwrap();
    let tools = Recorder {
        fail: Some(5),
        ..Recorder::default()
    };
    let report = run("windows-update-cache", &folders, &tools);
    assert_eq!((report.outcome, report.code), (Outcome::Failed, Some(5)));
    assert!(file.exists());
}

#[test]
fn the_official_tools_run_and_what_they_free_is_measured() {
    for (id, tool) in [
        ("delivery-optimization", "DeliveryOptimization"),
        ("winsxs", "ComponentCleanup"),
    ] {
        let (_t, folders) = pc();
        let tools = Recorder::default();
        let report = run(id, &folders, &tools);
        assert_eq!((report.outcome, report.freed_bytes), (Outcome::Done, 1000));
        assert_eq!(*tools.calls.borrow(), [tool]);

        let broken = Recorder {
            fail: Some(87),
            ..Recorder::default()
        };
        let report = run(id, &folders, &broken);
        assert_eq!((report.outcome, report.code), (Outcome::Failed, Some(87)));
    }
}

/// These two rules name fixed paths of `C:`, so what is there depends on the computer.
#[test]
fn hibernation_and_the_previous_windows_need_something_to_clean() {
    for (id, tool, paths) in [
        ("hiberfil", "HibernateOff", &[r"C:\hiberfil.sys"][..]),
        (
            "windows-old",
            "PreviousWindows",
            &[r"C:\Windows.old", r"C:\$Windows.~BT", r"C:\$Windows.~WS"][..],
        ),
    ] {
        let there = paths.iter().any(
            |p| !matches!(fs::symlink_metadata(p), Err(e) if e.kind() == io::ErrorKind::NotFound),
        );
        let (_t, folders) = pc();
        let tools = Recorder::default();
        let report = run(id, &folders, &tools);
        if there {
            assert_eq!(*tools.calls.borrow(), [tool]);
        } else {
            assert_eq!(report.outcome, Outcome::Nothing, "{id}");
            assert!(tools.calls.borrow().is_empty());
        }
    }
}

#[test]
fn virtual_disks_are_compacted_and_never_deleted() {
    let (t, folders) = pc();
    let local = r"pc\Users\usuario\AppData\Local";
    let docker = t
        .file(&format!(r"{local}\Docker\wsl\disk\docker_data.vhdx"), b"x")
        .unwrap();
    let wsl = t
        .file(&format!(r"{local}\wsl\{{0f6f}}\ext4.vhdx"), b"x")
        .unwrap();
    for (id, name) in [
        ("docker-vhdx", "docker_data.vhdx"),
        ("wsl-distro-vhdx", "ext4.vhdx"),
    ] {
        let tools = Recorder::default();
        let report = run(id, &folders, &tools);
        assert_eq!(*tools.calls.borrow(), [name]);
        assert_eq!(report.outcome, Outcome::Nothing, "it did not shrink");

        let busy = Recorder {
            fail: Some(32),
            ..Recorder::default()
        };
        assert_eq!(run(id, &folders, &busy).outcome, Outcome::InUse);
    }
    assert!(docker.exists() && wsl.exists());
}

#[test]
fn a_rule_outside_the_table_does_nothing() {
    let (t, folders) = pc();
    let file = t.file(r"pc\Windows\Prefetch\x.pf", b"x").unwrap();
    for id in ["prefetch", "package-cache", "pagefile", "user-temp", "x"] {
        let tools = Recorder::default();
        assert_eq!(run(id, &folders, &tools).outcome, Outcome::Failed, "{id}");
        assert!(tools.calls.borrow().is_empty());
    }
    assert!(file.exists());
}

#[test]
fn the_command_lines_are_fixed_and_live_in_system32() {
    for tool in [
        Tool::DeliveryOptimization,
        Tool::ComponentCleanup,
        Tool::HibernateOff,
        Tool::PreviousWindows,
    ] {
        let (exe, args, _) = rules::command_of(tool);
        assert!(!exe.contains("..") && !exe.contains(':'), "{exe}");
        assert!(args.iter().all(|a| !a.contains('%')), "{args:?}");
    }
    let script = rules::command_of(Tool::DeliveryOptimization).1;
    assert!(script.contains(&"-NoProfile"));
    // The modules of the user are out of the search before anything is loaded.
    let text = script.last().unwrap();
    assert!(text.find("PSModulePath").unwrap() < text.find("Import-Module").unwrap());
}

#[test]
fn the_folders_do_not_come_from_the_environment() {
    let real = Folders::read().unwrap();
    assert!(Path::new(&real.system32).join("kernel32.dll").is_file());
    assert!(Path::new(&real.profile).is_dir());
    assert!(Path::new(&real.program_data).is_dir());
    assert_eq!(elevated::rule_ids().count(), 13);
}
