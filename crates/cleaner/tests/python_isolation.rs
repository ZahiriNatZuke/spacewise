//! REQ-077: the isolated `python.exe -I -S -B -X pycache_prefix=<own>` launch does not run the
//! `.pth` files nor `sitecustomize` of a `site-packages` folder. The traps live in a throwaway
//! venv under a `TempDir`; the real `ChildEnv::build` and `build_args` make the command. A
//! positive control (same interpreter without the flags) proves the traps do fire.
//! Skipped with a message when there is no usable Python on this machine.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use spacewise_cleaner::child_env::{ChildEnv, HostEnv};
use spacewise_cleaner::command::{LaunchForm, ResolvedTool, ToolOrigin, build_args};
use spacewise_rules::model::ToolId;
use spacewise_testkit::sandbox::SandboxRoot;

const LIMIT: Duration = Duration::from_secs(90);

/// Runs `cmd` and kills it after [`LIMIT`].
fn run_limited(mut cmd: Command) -> Output {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn child");
    let start = Instant::now();
    loop {
        if child.try_wait().expect("try_wait").is_some() {
            return child.wait_with_output().expect("collect output");
        }
        if start.elapsed() > LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            panic!("child exceeded {LIMIT:?} and was killed");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn works(exe: &Path) -> bool {
    let mut cmd = Command::new(exe);
    cmd.args([
        "-I",
        "-c",
        "import sys;sys.exit(0 if sys.version_info>=(3,8) else 1)",
    ]);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.status().map(|s| s.success()).unwrap_or(false)
}

/// A real Python found on `PATH` (never the Microsoft Store stub) or through the `py` launcher.
fn find_python() -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let exe = dir.join("python.exe");
            if exe.is_file() && !exe.to_string_lossy().contains("WindowsApps") {
                found.push(exe);
            }
        }
    }
    let py = Command::new("py")
        .args(["-3", "-c", "import sys;print(sys.executable)"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    if let Ok(o) = py
        && o.status.success()
    {
        let p = PathBuf::from(String::from_utf8_lossy(&o.stdout).trim());
        if p.is_file() {
            found.push(p);
        }
    }
    found.into_iter().find(|p| works(p))
}

fn forward(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

#[test]
fn isolated_python_ignores_pth_and_sitecustomize_of_site_packages() {
    let Some(base) = find_python() else {
        eprintln!("SKIPPED python_isolation: no usable Python found (PATH or `py -3`)");
        return;
    };
    let sandbox = SandboxRoot::new();
    let root = sandbox.path().to_path_buf();

    // Throwaway venv (no pip, no downloads, nothing installed in the system Python).
    let venv = root.join("venv");
    let mut mk = Command::new(&base);
    mk.args(["-I", "-m", "venv", "--without-pip"]).arg(&venv);
    let out = run_limited(mk);
    if !out.status.success() {
        eprintln!(
            "SKIPPED python_isolation: cannot create a venv with {}: {}",
            base.display(),
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }
    let py = venv.join("Scripts").join("python.exe");
    assert!(py.is_file(), "venv python missing at {}", py.display());
    eprintln!("python_isolation: interpreter {}", base.display());

    // Traps in the venv's site-packages: each one writes its own sentinel if executed.
    let site = venv.join("Lib").join("site-packages");
    let sentinel_pth = root.join("sentinel-pth.txt");
    let sentinel_site = root.join("sentinel-sitecustomize.txt");
    fs::write(
        site.join("trap.pth"),
        format!(
            "import builtins; open('{}', 'w').write('pth')\n",
            forward(&sentinel_pth)
        ),
    )
    .unwrap();
    fs::write(
        site.join("sitecustomize.py"),
        format!(
            "open('{}', 'w').write('sitecustomize')\n",
            forward(&sentinel_site)
        ),
    )
    .unwrap();

    // Positive control: the same interpreter, without the isolation flags, fires both traps.
    let host = HostEnv::from_process();
    let tool_dir = py.parent().unwrap().to_path_buf();
    let env = ChildEnv::build(ToolId::Pip, &host, &tool_dir, None).expect("child env");
    let apply = |cmd: &mut Command, env: &ChildEnv| {
        cmd.env_clear().current_dir(&root);
        for name in env.names() {
            cmd.env(name, env.get(name).unwrap());
        }
    };
    let mut control = Command::new(&py);
    control.args(["-c", "pass"]);
    apply(&mut control, &env);
    let out = run_limited(control);
    assert!(
        out.status.success(),
        "control failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        sentinel_pth.exists(),
        "control: the .pth trap did not fire (test would be vacuous)"
    );
    assert!(
        sentinel_site.exists(),
        "control: the sitecustomize trap did not fire (test would be vacuous)"
    );
    fs::remove_file(&sentinel_pth).unwrap();
    fs::remove_file(&sentinel_site).unwrap();

    // The real launch: fake `pip` that only leaves a marker proves the fixed bootstrap ran.
    let pip_site = root.join("pip-site");
    fs::create_dir_all(pip_site.join("pip")).unwrap();
    let ran = root.join("pip-ran.txt");
    fs::write(pip_site.join("pip").join("__init__.py"), "").unwrap();
    fs::write(
        pip_site.join("pip").join("__main__.py"),
        format!("open('{}', 'w').write('ran')\n", forward(&ran)),
    )
    .unwrap();
    let pycache = root.join("pycache-own");
    fs::create_dir_all(&pycache).unwrap();

    let env = ChildEnv::build(ToolId::Pip, &host, &tool_dir, Some(&pip_site)).expect("child env");
    let resolved = ResolvedTool {
        tool: ToolId::Pip,
        form: LaunchForm::PythonPip,
        exe: py.clone(),
        script: None,
        pip_site: Some(pip_site.clone()),
        tool_dir: tool_dir.clone(),
        origin: ToolOrigin::Path,
    };
    let args = build_args(&resolved, &[], &pycache.to_string_lossy());
    for flag in ["-I", "-S", "-B", "-X"] {
        assert!(
            args.iter().any(|a| a == flag),
            "production args lack {flag}: {args:?}"
        );
    }
    let mut cmd = Command::new(&py);
    cmd.args(&args);
    apply(&mut cmd, &env);
    let out = run_limited(cmd);

    assert!(
        ran.exists(),
        "the isolated bootstrap did not run (vacuous): status {:?}, stderr {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !sentinel_pth.exists(),
        "REQ-077 violated: a .pth of site-packages was executed"
    );
    assert!(
        !sentinel_site.exists(),
        "REQ-077 violated: sitecustomize of site-packages was imported"
    );
}
