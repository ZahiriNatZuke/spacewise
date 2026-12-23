//! T16: command executor (REQ-024, REQ-074, REQ-077). Only the fake tool runs, from a TempDir.

#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "fixtures/fake-tool/support.rs"]
mod support;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use spacewise_cleaner::command::{
    CommandError, NoVerifier, PIP_BOOTSTRAP, PYCACHE_PLACEHOLDER, Preview, Resolver, Runner,
    VerificationStatus, parse_program, quote_arg, tool_name,
};
use spacewise_rules::model::ToolId;
use support::{Approve, Dump, Fixed, Machine, cfg, install, runner, s};

fn dump_of(out: &spacewise_cleaner::command::RunOutcome) -> Dump {
    Dump::parse(&out.stdout)
}

// --- allow-list ---

#[test]
fn only_the_seven_tools_parse_and_everything_else_is_rejected() {
    for t in ["uv", "npm", "pnpm", "yarn", "pip", "dotnet", "cargo-cache"] {
        assert_eq!(tool_name(parse_program(t).unwrap()), t);
    }
    for bad in [
        "ng",
        "cmd",
        "cmd.exe",
        "powershell",
        "uv.exe",
        "npm.cmd",
        "C:\\x\\uv",
        "..\\uv",
        "",
        "UV ",
        "corepack",
    ] {
        assert!(
            matches!(parse_program(bad), Err(CommandError::Rejected(_))),
            "{bad:?} must be rejected"
        );
    }
}

#[test]
fn run_and_preview_reject_a_program_outside_the_list() {
    let m = Machine::new();
    let host = m.host(&[&m.bin]);
    install(&m.bin, "ng.exe");
    let r = runner(&host, &Approve);
    assert!(matches!(
        r.run("ng", &s(&["cache"])),
        Err(CommandError::Rejected(_))
    ));
    assert!(matches!(
        r.preview("cmd.exe", &[]),
        Err(CommandError::Rejected(_))
    ));
}

// --- direct .exe, no shell, no window, no inherited handles ---

#[test]
fn uv_runs_as_a_direct_exe_with_exactly_the_fixed_argv() {
    let m = Machine::new();
    let uv = install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let out = runner(&host, &Approve)
        .run("uv", &s(&["cache", "prune"]))
        .unwrap();
    assert_eq!(out.exit_code, Some(0));
    let d = dump_of(&out);
    assert_eq!(d.args(), s(&["cache", "prune"]));
    let launched = PathBuf::from(d.value("EXE").unwrap());
    assert!(launched.is_absolute());
    assert!(launched.ends_with("uv.exe"));
    assert_eq!(
        launched.to_string_lossy().to_lowercase(),
        uv.canonicalize()
            .unwrap()
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_lowercase()
    );
}

#[test]
fn shell_metacharacters_in_argv_stay_literal_single_arguments() {
    // F5-2: no shell, so `&`, `%PATH%`, quotes and trailing backslashes are plain data.
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let argv = s(&[
        "a b",
        "x\"y",
        "& calc.exe",
        "%PATH%",
        "c:\\dir\\",
        "a|b>c",
        "--f=\"q q\"",
    ]);
    let out = runner(&host, &Approve).run("uv", &argv).unwrap();
    assert_eq!(dump_of(&out).args(), argv);
}

#[test]
fn quote_arg_round_trips_the_hard_cases() {
    assert_eq!(quote_arg("plain"), "plain");
    assert_eq!(quote_arg("a b"), "\"a b\"");
    assert_eq!(quote_arg("x\"y"), "\"x\\\"y\"");
    assert_eq!(quote_arg("c:\\dir\\"), "c:\\dir\\");
    assert_eq!(quote_arg("c:\\my dir\\"), "\"c:\\my dir\\\\\"");
    assert_eq!(quote_arg(""), "\"\"");
}

#[test]
fn bad_arguments_are_refused_before_anything_runs() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let r = runner(&host, &Approve);
    for bad in ["", "a\nb", "a\rb", "a\0b"] {
        assert!(
            matches!(
                r.run("uv", &[bad.to_owned()]),
                Err(CommandError::BadArgument(_))
            ),
            "{bad:?}"
        );
    }
}

#[test]
fn child_has_no_window_null_stdin_and_only_the_listed_handles() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let out = runner(&host, &Approve).run("uv", &s(&["x"])).unwrap();
    let d = dump_of(&out);
    assert_eq!(d.value("CONSOLE_WINDOW"), Some("none"));
    assert_eq!(d.value("STDIN_BYTES"), Some("0"));
    let n: u32 = d.value("INHERITED_HANDLES").unwrap().parse().unwrap();
    assert!(
        n <= 3,
        "only stdin/stdout/stderr may be inheritable, got {n}"
    );
}

// --- node tools ---

fn install_node_tool(dir: &Path, package: &str, entry: &str) -> PathBuf {
    install(dir, "node.exe");
    let script = dir
        .join("node_modules")
        .join(package)
        .join("bin")
        .join(entry);
    std::fs::create_dir_all(script.parent().unwrap()).unwrap();
    std::fs::write(&script, "// fake entry point").unwrap();
    script
}

#[test]
fn npm_runs_node_exe_with_the_absolute_npm_cli_js() {
    let m = Machine::new();
    let script = install_node_tool(&m.bin, "npm", "npm-cli.js");
    let host = m.host(&[&m.bin]);
    let out = runner(&host, &Approve)
        .run("npm", &s(&["cache", "clean", "--force"]))
        .unwrap();
    let d = dump_of(&out);
    let args = d.args();
    assert!(PathBuf::from(d.value("EXE").unwrap()).ends_with("node.exe"));
    assert!(Path::new(&args[0]).is_absolute());
    assert!(
        args[0]
            .to_lowercase()
            .ends_with("node_modules\\npm\\bin\\npm-cli.js")
    );
    assert_eq!(
        args[0].to_lowercase(),
        script
            .canonicalize()
            .unwrap()
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_lowercase()
    );
    assert_eq!(&args[1..], s(&["cache", "clean", "--force"]).as_slice());
}

#[test]
fn yarn_and_pnpm_find_their_js_in_the_global_npm_folder_of_the_path() {
    let m = Machine::new();
    let node_dir = m.env.root().join("nodejs");
    install(&node_dir, "node.exe");
    let global = m.env.root().join("npm-global");
    for (pkg, entry) in [("yarn", "yarn.js"), ("pnpm", "pnpm.cjs")] {
        let script = global
            .join("node_modules")
            .join(pkg)
            .join("bin")
            .join(entry);
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        std::fs::write(&script, "//").unwrap();
    }
    let host = m.host(&[&node_dir, &global]);
    let r = runner(&host, &Approve);
    let yarn = dump_of(&r.run("yarn", &s(&["cache", "clean"])).unwrap());
    assert!(
        yarn.args()[0]
            .to_lowercase()
            .ends_with("node_modules\\yarn\\bin\\yarn.js")
    );
    let pnpm = dump_of(&r.run("pnpm", &s(&["store", "prune"])).unwrap());
    assert!(
        pnpm.args()[0]
            .to_lowercase()
            .ends_with("node_modules\\pnpm\\bin\\pnpm.cjs")
    );
}

#[test]
fn pnpm_prefers_a_standalone_exe_over_node() {
    let m = Machine::new();
    install_node_tool(&m.bin, "pnpm", "pnpm.cjs");
    install(&m.bin, "pnpm.exe");
    let host = m.host(&[&m.bin]);
    let out = runner(&host, &Approve)
        .run("pnpm", &s(&["store", "prune"]))
        .unwrap();
    let d = dump_of(&out);
    assert!(PathBuf::from(d.value("EXE").unwrap()).ends_with("pnpm.exe"));
    assert_eq!(d.args(), s(&["store", "prune"]));
}

// --- never .cmd / .bat / .ps1 ---

#[test]
fn a_cmd_bat_or_ps1_shim_is_never_launched() {
    // F5-2: if any shim ran it would create the marker file.
    let m = Machine::new();
    let marker = m.env.root().join("shim-ran.txt");
    let body = format!("@echo off\r\necho x> \"{}\"\r\n", marker.display());
    for name in [
        "npm.cmd",
        "uv.cmd",
        "uv.bat",
        "uv.ps1",
        "pnpm.cmd",
        "yarn.cmd",
        "dotnet.bat",
    ] {
        std::fs::write(m.bin.join(name), &body).unwrap();
    }
    install(&m.bin, "node.exe"); // node exists, but there is no npm-cli.js: only the shim
    let host = m.host(&[&m.bin]);
    let r = runner(&host, &Approve);
    for program in ["npm", "uv", "pnpm", "yarn", "dotnet"] {
        assert!(
            matches!(
                r.run(program, &s(&["cache", "clean"])),
                Err(CommandError::Guide(_))
            ),
            "{program} must fall back to a guide"
        );
        assert!(matches!(
            r.preview(program, &[]).unwrap(),
            Preview::Guide(_)
        ));
    }
    assert!(!marker.exists(), "a shim was executed");
}

// --- own PATH search ---

#[test]
fn relative_and_empty_path_entries_are_dropped() {
    let path = std::env::join_paths(["", ".", "bin", "..\\bin", "C:bin"]).unwrap();
    let resolver = Resolver::new(&path, &[]);
    assert!(resolver.dirs().is_empty(), "got {:?}", resolver.dirs());
    assert!(resolver.resolve(ToolId::Uv).is_err());
}

#[test]
fn the_current_and_the_app_directories_are_never_searched_even_when_absolute() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    // The folder holding the fake uv.exe is excluded as if it were the cwd / app folder.
    let resolver = Resolver::new(m.bin.as_os_str(), std::slice::from_ref(&m.bin));
    assert!(resolver.resolve(ToolId::Uv).is_err());
    // The real process cwd is excluded by `from_host`.
    let cwd = std::env::current_dir().unwrap();
    let host = spacewise_cleaner::child_env::HostEnv::from_vars([("PATH", cwd.as_os_str())]);
    assert!(Resolver::from_host(&host).dirs().is_empty());
}

#[test]
fn the_first_absolute_path_entry_wins_and_later_ones_are_not_used() {
    let m = Machine::new();
    let first = m.env.root().join("first");
    let second = m.env.root().join("second");
    install(&first, "uv.exe");
    install(&second, "uv.exe");
    let host = m.host(&[&first, &second]);
    let out = runner(&host, &Approve).run("uv", &[]).unwrap();
    let exe = PathBuf::from(dump_of(&out).value("EXE").unwrap());
    assert!(
        exe.starts_with(
            first
                .canonicalize()
                .unwrap()
                .to_string_lossy()
                .trim_start_matches(r"\\?\")
        )
    );
}

#[test]
fn a_missing_tool_becomes_a_guide_not_an_error_in_the_preview() {
    let m = Machine::new();
    let host = m.host(&[&m.bin]);
    let r = runner(&host, &Approve);
    assert!(matches!(
        r.preview("uv", &s(&["cache", "prune"])).unwrap(),
        Preview::Guide(_)
    ));
    assert!(matches!(
        r.run("uv", &s(&["cache", "prune"])),
        Err(CommandError::Guide(_))
    ));
}

// --- preview and the verifier hook ---

#[test]
fn preview_shows_paths_exact_line_and_verification_state() {
    let m = Machine::new();
    let script = install_node_tool(&m.bin, "npm", "npm-cli.js");
    let host = m.host(&[&m.bin]);
    let argv = s(&["cache", "clean", "--force"]);
    let Preview::Ready(plan) = runner(&host, &NoVerifier).preview("npm", &argv).unwrap() else {
        panic!("npm must resolve");
    };
    assert!(plan.exe.is_absolute() && plan.exe.ends_with("node.exe"));
    assert_eq!(
        plan.script
            .as_ref()
            .unwrap()
            .to_string_lossy()
            .to_lowercase(),
        script
            .canonicalize()
            .unwrap()
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_lowercase()
    );
    assert!(
        plan.command_line
            .ends_with("npm-cli.js cache clean --force")
            || plan
                .command_line
                .contains("npm-cli.js\" cache clean --force")
    );
    assert_eq!(plan.verification, VerificationStatus::NotVerified);
    // 0.4.1: what a person copies runs in PowerShell as pasted: `&`, the quoted node.exe and
    // script, and the bare arguments.
    let exe = plan.exe.to_string_lossy().replace('\'', "''");
    let js = plan
        .script
        .as_ref()
        .unwrap()
        .to_string_lossy()
        .replace('\'', "''");
    assert_eq!(
        plan.manual_line,
        format!("& '{exe}' '{js}' cache clean --force")
    );
    let Preview::Ready(ok) = runner(&host, &Approve).preview("npm", &argv).unwrap() else {
        panic!("npm must resolve");
    };
    assert_eq!(ok.verification, VerificationStatus::Verified);
}

#[test]
fn nothing_runs_unless_the_verifier_says_verified() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let touched = m.env.root().join("touched.txt");
    let argv = vec![
        "--fake-touch".to_owned(),
        touched.to_string_lossy().into_owned(),
    ];
    for status in [
        VerificationStatus::NotVerified,
        VerificationStatus::Unknown {
            reason: "no version".into(),
        },
        VerificationStatus::Untrusted {
            reason: "bad hash".into(),
        },
    ] {
        let v = Fixed(status.clone());
        let r = Runner::new(&host, Resolver::new(host.search_path(), &[]), &v, cfg());
        match r.run("uv", &argv) {
            Err(CommandError::NotVerified(got)) => assert_eq!(got, status),
            other => panic!("expected NotVerified, got {other:?}"),
        }
    }
    assert!(!touched.exists(), "the tool ran without verification");
    // Default verifier of T16 verifies nothing, so it never runs either.
    assert!(matches!(
        runner(&host, &NoVerifier).run("uv", &argv),
        Err(CommandError::NotVerified(VerificationStatus::NotVerified))
    ));
    assert!(!touched.exists());
    // And with approval it does run (positive control).
    runner(&host, &Approve).run("uv", &argv).unwrap();
    assert!(touched.exists());
}

// --- pip ---

fn install_python(m: &Machine) -> PathBuf {
    let py_dir = m.env.root().join("python");
    install(&py_dir, "python.exe");
    let site = py_dir.join("Lib").join("site-packages");
    std::fs::create_dir_all(site.join("pip")).unwrap();
    std::fs::write(site.join("pip").join("__main__.py"), "#").unwrap();
    site
}

#[test]
fn pip_runs_python_isolated_with_the_fixed_bootstrap_and_the_site_in_the_env() {
    // F5-12/13/14: -I -S -B, own pycache folder, fixed -c, site-packages only via the env var.
    let m = Machine::new();
    let site = install_python(&m);
    let host = m.host(&[&m.env.root().join("python")]);
    let out = runner(&host, &Approve)
        .run("pip", &s(&["cache", "purge"]))
        .unwrap();
    let d = dump_of(&out);
    let a = d.args();
    assert_eq!(&a[..4], s(&["-I", "-S", "-B", "-X"]).as_slice());
    let prefix = a[4]
        .strip_prefix("pycache_prefix=")
        .expect("pycache_prefix");
    assert!(
        prefix.contains("Spacewise\\run\\") && prefix.ends_with(".pyc"),
        "{prefix}"
    );
    assert_eq!(a[5], "-c");
    assert_eq!(a[6], PIP_BOOTSTRAP);
    assert_eq!(&a[7..], s(&["cache", "purge"]).as_slice());
    assert!(
        !a[6].to_lowercase().contains("site-packages"),
        "the path must not be in the code"
    );
    assert!(PIP_BOOTSTRAP.contains("sys.path.append") && !PIP_BOOTSTRAP.contains("insert"));
    assert!(PIP_BOOTSTRAP.contains("runpy.run_module('pip'"));
    let got = PathBuf::from(d.env("SPACEWISE_PIP_SITE").unwrap());
    assert_eq!(
        got.to_string_lossy().to_lowercase(),
        site.canonicalize()
            .unwrap()
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_lowercase()
    );
    // The per-launch folders are gone afterwards.
    assert_eq!(std::fs::read_dir(m.run_dir()).unwrap().count(), 0);
}

#[test]
fn pip_preview_uses_a_placeholder_for_the_pycache_folder() {
    let m = Machine::new();
    install_python(&m);
    let host = m.host(&[&m.env.root().join("python")]);
    let Preview::Ready(plan) = runner(&host, &Approve)
        .preview("pip", &s(&["cache", "purge"]))
        .unwrap()
    else {
        panic!("pip must resolve");
    };
    assert!(
        plan.command_line
            .contains(&format!("pycache_prefix={PYCACHE_PLACEHOLDER}"))
            || plan.command_line.contains("pycache_prefix=")
    );
    assert!(plan.command_line.contains(" -I -S -B -X "));
    // 0.4.1: the pasted line never needs the app's environment (`SPACEWISE_PIP_SITE`).
    let exe = plan.exe.to_string_lossy().replace('\'', "''");
    assert_eq!(plan.manual_line, format!("& '{exe}' -I -m pip cache purge"));
    assert!(!plan.manual_line.contains("SPACEWISE"));
}

#[test]
fn python_without_the_pip_package_is_a_guide() {
    let m = Machine::new();
    install(&m.env.root().join("python"), "python.exe");
    let host = m.host(&[&m.env.root().join("python")]);
    assert!(matches!(
        runner(&host, &Approve).run("pip", &[]),
        Err(CommandError::Guide(_))
    ));
}

// --- time limit, exit code, output cap ---

#[test]
fn the_time_limit_kills_the_process_and_records_exit_code_and_stderr() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let v = Approve;
    let r = Runner::new(
        &host,
        Resolver::new(host.search_path(), &[]),
        &v,
        spacewise_cleaner::command::RunConfig {
            timeout: Duration::from_secs(2),
            max_time: Duration::from_secs(120),
            output_cap: 64 * 1024,
            lock_grace: spacewise_cleaner::command::LOCK_GRACE,
        },
    );
    let started = Instant::now();
    let out = r.run("uv", &s(&["--fake-sleep"])).unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "the 60 s sleep was not cut"
    );
    assert!(out.timed_out);
    assert_eq!(out.exit_code, Some(1));
    assert!(out.stderr.contains("sleeping"), "stderr: {:?}", out.stderr);
    assert_eq!(std::fs::read_dir(m.run_dir()).unwrap().count(), 0);
}

fn quick_lock_runner<'a>(
    host: &'a spacewise_cleaner::child_env::HostEnv,
    v: &'a Approve,
) -> Runner<'a> {
    Runner::new(
        host,
        Resolver::new(host.search_path(), &[]),
        v,
        spacewise_cleaner::command::RunConfig {
            timeout: Duration::from_secs(60),
            max_time: Duration::from_secs(120),
            output_cap: 64 * 1024,
            lock_grace: Duration::from_secs(1),
        },
    )
}

/// 0.4.1: `uv cache prune` waited forever for the lock of a running `uvx`, and the app with it.
#[test]
fn a_tool_that_keeps_waiting_for_a_lock_is_stopped_and_says_why() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let v = Approve;
    let r = quick_lock_runner(&host, &v);
    let started = Instant::now();
    let err = r.run("uv", &s(&["--fake-lock"])).unwrap_err();
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "the wait was not cut: {:?}",
        started.elapsed()
    );
    match err {
        CommandError::InUse { tool, said } => {
            assert_eq!(tool, "uv");
            assert!(said.contains("waiting for other uv processes"), "{said}");
        }
        other => panic!("expected InUse, got {other:?}"),
    }
    assert_eq!(std::fs::read_dir(m.run_dir()).unwrap().count(), 0);
}

#[test]
fn a_short_wait_for_a_lock_is_not_stopped() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let v = Approve;
    let out = quick_lock_runner(&host, &v)
        .run("uv", &s(&["--fake-lock-brief"]))
        .unwrap();
    assert_eq!(out.exit_code, Some(0));
    assert!(out.stdout.contains("Removed 3 files"));
}

/// Once the tool says something else after waiting, it got the lock: the grace does not run on
/// while it works (0.4.1, found in the security review).
#[test]
fn a_tool_that_got_the_lock_and_works_is_not_stopped() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let v = Approve;
    let out = quick_lock_runner(&host, &v)
        .run("uv", &s(&["--fake-lock-then-work"]))
        .unwrap();
    assert_eq!(out.exit_code, Some(0));
    assert!(out.stdout.contains("Removed 7 files"));
}

/// It said it waits, got the lock and then works without printing for longer than the grace: its
/// CPU and file work tell it apart from a tool still waiting (0.4.1, found in the result review).
#[test]
fn a_tool_that_got_the_lock_and_works_in_silence_is_not_stopped() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let v = Approve;
    let out = quick_lock_runner(&host, &v)
        .run("uv", &s(&["--fake-lock-then-silent-work"]))
        .unwrap();
    assert_eq!(out.exit_code, Some(0));
    assert!(out.stdout.contains("Removed 9 files"));
}

fn limits(timeout: u64, max_time: u64) -> spacewise_cleaner::command::RunConfig {
    spacewise_cleaner::command::RunConfig {
        timeout: Duration::from_secs(timeout),
        max_time: Duration::from_secs(max_time),
        ..spacewise_cleaner::command::RunConfig::default()
    }
}

/// 0.4.2: the limit counts only the time a tool does nothing; one that works is not cut.
#[test]
fn a_tool_that_works_longer_than_the_idle_limit_is_not_cut() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let v = Approve;
    let r = Runner::new(
        &host,
        Resolver::new(host.search_path(), &[]),
        &v,
        limits(2, 60),
    );
    let out = r.run("uv", &s(&["--fake-silent-work"])).unwrap();
    assert!(!out.timed_out);
    assert_eq!(out.exit_code, Some(0));
    assert!(out.stdout.contains("Removed 5 files"));
}

#[test]
fn a_tool_that_never_ends_is_cut_at_the_total_limit_even_if_it_works() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let v = Approve;
    let r = Runner::new(
        &host,
        Resolver::new(host.search_path(), &[]),
        &v,
        limits(60, 1),
    );
    let out = r.run("uv", &s(&["--fake-silent-work"])).unwrap();
    assert!(out.timed_out);
}

/// 0.4.2: the screen shows what the tool says while it runs, not when it ends.
#[test]
fn what_a_tool_prints_is_told_while_it_runs() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let heard = std::cell::RefCell::new(Vec::<(Duration, Vec<String>)>::new());
    let started = Instant::now();
    let live = |u: &spacewise_cleaner::live::LiveUpdate<'_>| {
        heard
            .borrow_mut()
            .push((started.elapsed(), u.lines.to_vec()));
    };
    let v = Approve;
    runner(&host, &v)
        .run_expecting(
            "uv",
            &s(&["--fake-steps"]),
            &spacewise_cleaner::command::RunExpectation {
                sha256: None,
                allow_manual_approval: true,
                cancel: None,
                live: Some(&live),
            },
        )
        .unwrap();
    let heard = heard.into_inner();
    let says = |lines: &[String], text: &str| lines.iter().any(|l| l == text);
    assert!(heard[0].1.is_empty(), "the start is told before any output");
    assert!(
        heard
            .iter()
            .any(|(_, l)| says(l, "step one") && !says(l, "step two")),
        "nothing was told while it ran: {heard:?}"
    );
    assert!(
        says(&heard.last().unwrap().1, "step two"),
        "the end is told"
    );
    // In silence it is still told, about once a second.
    let first = heard.iter().position(|(_, l)| says(l, "step one")).unwrap();
    assert!(
        heard[first + 1..]
            .iter()
            .any(|(_, l)| says(l, "step one") && !says(l, "step two")),
        "silence was not told: {heard:?}"
    );
}

/// 0.4.1: «Detener» used to wait for the running tool to end by itself.
#[test]
fn stopping_the_cleanup_ends_the_running_tool_at_once() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let v = Approve;
    let r = quick_lock_runner(&host, &v);
    let cancel = spacewise_cleaner::engine::CancelToken::new();
    let stopper = {
        let cancel = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            cancel.cancel();
        })
    };
    let started = Instant::now();
    let err = r
        .run_expecting(
            "uv",
            &s(&["--fake-sleep"]),
            &spacewise_cleaner::command::RunExpectation {
                sha256: None,
                allow_manual_approval: true,
                cancel: Some(cancel),
                live: None,
            },
        )
        .unwrap_err();
    stopper.join().unwrap();
    assert!(matches!(err, CommandError::Cancelled), "{err:?}");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(std::fs::read_dir(m.run_dir()).unwrap().count(), 0);
}

/// REQ-011: stopping while the tool is being checked means it never starts.
#[test]
fn stopping_during_the_check_never_starts_the_tool() {
    use spacewise_cleaner::command::{ResolvedTool, ToolVerifier, Verification};
    use spacewise_cleaner::engine::CancelToken;

    struct StopsMeanwhile(CancelToken);

    impl ToolVerifier for StopsMeanwhile {
        fn verify(&self, _tool: &ResolvedTool) -> Verification {
            self.0.cancel();
            Verification::of(VerificationStatus::Verified)
        }
    }

    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let v = StopsMeanwhile(CancelToken::new());
    let told = std::cell::Cell::new(0);
    let live = |_: &spacewise_cleaner::live::LiveUpdate<'_>| told.set(told.get() + 1);
    let err = runner(&host, &v)
        .run_expecting(
            "uv",
            &s(&["x"]),
            &spacewise_cleaner::command::RunExpectation {
                sha256: None,
                allow_manual_approval: true,
                cancel: Some(v.0.clone()),
                live: Some(&live),
            },
        )
        .unwrap_err();
    assert!(matches!(err, CommandError::Cancelled), "{err:?}");
    assert_eq!(told.get(), 0, "the process never started");
    assert_eq!(std::fs::read_dir(m.run_dir()).unwrap().count(), 0);
}

#[test]
fn exit_code_and_stderr_of_a_failing_tool_are_returned() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let out = runner(&host, &Approve)
        .run("uv", &s(&["--fake-fail"]))
        .unwrap();
    assert_eq!(out.exit_code, Some(3));
    assert!(!out.timed_out);
    assert!(out.stderr.contains("boom"));
}

#[test]
fn output_is_capped_without_blocking_the_child() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin]);
    let v = Approve;
    let r = Runner::new(
        &host,
        Resolver::new(host.search_path(), &[]),
        &v,
        spacewise_cleaner::command::RunConfig {
            timeout: Duration::from_secs(60),
            max_time: Duration::from_secs(120),
            output_cap: 1000,
            lock_grace: spacewise_cleaner::command::LOCK_GRACE,
        },
    );
    let out = r.run("uv", &s(&["--fake-flood"])).unwrap();
    assert_eq!(out.exit_code, Some(0));
    assert!(out.truncated);
    assert!(out.stdout.len() <= 1000);
}
