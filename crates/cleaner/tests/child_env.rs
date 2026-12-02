//! T16: environment and working directory of the child (REQ-077). Only the fake tool runs.

#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "fixtures/fake-tool/support.rs"]
mod support;

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use spacewise_cleaner::child_env::{
    ALLOWED_HOST_VARS, BlockKind, ChildEnv, ChildEnvError, HostEnv, WorkDir, check_ancestors,
};
use spacewise_cleaner::command::CommandError;
use spacewise_rules::model::ToolId;
use support::{Approve, Dump, HOSTILE, Machine, install, runner, s};

// --- the environment is built from scratch ---

#[test]
fn child_path_is_exactly_the_tool_folder_plus_system32() {
    let m = Machine::new();
    let host = m.host(&[&m.bin, Path::new("C:\\Other"), Path::new("D:\\More")]);
    let env = ChildEnv::build(ToolId::Uv, &host, Path::new("C:\\Tools\\uv"), None).unwrap();
    let expected = format!("C:\\Tools\\uv;{}\\System32", Machine::system_root());
    assert_eq!(env.get("PATH").unwrap(), OsStr::new(&expected));
}

#[test]
fn only_allow_listed_names_the_path_and_the_fixed_values_exist() {
    let m = Machine::new();
    let host = m.host(&[&m.bin]);
    let env = ChildEnv::build(ToolId::Uv, &host, &m.bin, None).unwrap();
    let mut allowed: Vec<String> = ALLOWED_HOST_VARS
        .iter()
        .map(|n| n.to_ascii_uppercase())
        .collect();
    allowed.extend([
        "PATH".to_owned(),
        "YARN_IGNORE_PATH".to_owned(),
        "NPM_CONFIG_MANAGE_PACKAGE_MANAGER_VERSIONS".to_owned(),
    ]);
    for name in env.names() {
        assert!(
            allowed.contains(&name.to_ascii_uppercase()),
            "unexpected variable {name}"
        );
    }
    assert_eq!(env.get("YARN_IGNORE_PATH").unwrap(), "1");
    assert_eq!(
        env.get("npm_config_manage_package_manager_versions")
            .unwrap(),
        "false"
    );
    assert_eq!(
        env.get("LOCALAPPDATA").unwrap(),
        OsStr::new(m.env.get("LOCALAPPDATA").unwrap())
    );
}

macro_rules! hostile_var_never_reaches_the_env {
    ($($test:ident => $name:literal),* $(,)?) => {$(
        #[test]
        fn $test() {
            // The variable is set in the (simulated) parent; the built env must not carry it.
            let m = Machine::new();
            let host = m.host(&[&m.bin]);
            for tool in [ToolId::Uv, ToolId::Npm, ToolId::Pip, ToolId::Dotnet] {
                let env = ChildEnv::build(tool, &host, &m.bin, None).unwrap();
                let got = env.get($name);
                let fixed = matches!($name, "YARN_IGNORE_PATH" | "npm_config_manage_package_manager_versions");
                if fixed {
                    assert_ne!(got.unwrap(), OsStr::new(parent_value($name)));
                } else {
                    assert!(got.is_none(), "{} leaked", $name);
                }
            }
        }
    )*};
}

fn parent_value(name: &str) -> &'static str {
    HOSTILE
        .iter()
        .find(|(k, _)| *k == name)
        .map(|(_, v)| *v)
        .unwrap()
}

hostile_var_never_reaches_the_env! {
    node_options_is_dropped => "NODE_OPTIONS",
    node_path_is_dropped => "NODE_PATH",
    npm_config_userconfig_is_dropped => "npm_config_userconfig",
    npm_config_globalconfig_is_dropped => "npm_config_globalconfig",
    npm_config_cache_is_dropped => "npm_config_cache",
    npm_config_prefix_is_dropped => "npm_config_prefix",
    npm_manage_versions_comes_only_from_the_fixed_value => "npm_config_manage_package_manager_versions",
    dotnet_startup_hooks_is_dropped => "DOTNET_STARTUP_HOOKS",
    dotnet_root_is_dropped => "DOTNET_ROOT",
    corepack_home_is_dropped => "COREPACK_HOME",
    corepack_auto_pin_is_dropped => "COREPACK_ENABLE_AUTO_PIN",
    pythonpath_is_dropped => "PYTHONPATH",
    pythonstartup_is_dropped => "PYTHONSTARTUP",
    pythonhome_is_dropped => "PYTHONHOME",
    yarn_ignore_path_comes_only_from_the_fixed_value => "YARN_IGNORE_PATH",
    comspec_is_dropped => "COMSPEC",
}

#[test]
fn parent_names_match_case_insensitively_so_odd_casing_does_not_slip_through() {
    let host = HostEnv::from_vars([
        ("node_options", "--require x.js"),
        ("Path", "C:\\a"),
        ("systemroot", "C:\\Windows"),
        ("PYTHONPATH", "x"),
    ]);
    let env = ChildEnv::build(ToolId::Npm, &host, Path::new("C:\\n"), None).unwrap();
    assert!(env.get("NODE_OPTIONS").is_none());
    assert!(env.get("PYTHONPATH").is_none());
    assert_eq!(env.get("SystemRoot").unwrap(), "C:\\Windows");
    assert_eq!(env.get("PATH").unwrap(), "C:\\n;C:\\Windows\\System32");
}

#[test]
fn missing_system_root_is_an_error_not_an_inherited_default() {
    let host = HostEnv::from_vars([("PATH", "C:\\a")]);
    assert!(matches!(
        ChildEnv::build(ToolId::Uv, &host, Path::new("C:\\u"), None),
        Err(ChildEnvError::MissingVar("SystemRoot"))
    ));
}

#[test]
fn the_pip_site_variable_exists_only_for_pip() {
    let m = Machine::new();
    let host = m.host(&[&m.bin]);
    let site = Path::new("C:\\Py\\Lib\\site-packages");
    let pip = ChildEnv::build(ToolId::Pip, &host, &m.bin, Some(site)).unwrap();
    assert_eq!(pip.get("SPACEWISE_PIP_SITE").unwrap(), site.as_os_str());
    let uv = ChildEnv::build(ToolId::Uv, &host, &m.bin, Some(site)).unwrap();
    assert!(uv.get("SPACEWISE_PIP_SITE").is_none());
}

#[test]
fn env_block_is_sorted_utf16_with_a_double_nul_end() {
    let m = Machine::new();
    let host = m.host(&[&m.bin]);
    let env = ChildEnv::build(ToolId::Uv, &host, &m.bin, None).unwrap();
    let block = env.to_block();
    assert_eq!(&block[block.len() - 2..], &[0, 0]);
    let text = String::from_utf16(&block[..block.len() - 1]).unwrap();
    let entries: Vec<&str> = text.split('\0').filter(|e| !e.is_empty()).collect();
    assert_eq!(entries.len(), env.names().len());
    let keys: Vec<String> = entries
        .iter()
        .map(|e| e.split('=').next().unwrap().to_ascii_uppercase())
        .collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted);
    assert!(entries.iter().all(|e| e.contains('=')));
}

// --- end to end through the fake tool ---

macro_rules! parent_var_does_not_reach_the_running_child {
    ($($test:ident => $name:literal),* $(,)?) => {$(
        #[test]
        fn $test() {
            let m = Machine::new();
            install(&m.bin, "uv.exe");
            let host = m.host(&[&m.bin]);
            let out = runner(&host, &Approve).run("uv", &s(&["x"])).unwrap();
            let d = Dump::parse(&out.stdout);
            assert!(d.env($name).is_none(), "{} reached the child", $name);
        }
    )*};
}

parent_var_does_not_reach_the_running_child! {
    child_never_sees_node_options => "NODE_OPTIONS",
    child_never_sees_node_path => "NODE_PATH",
    child_never_sees_npm_config_userconfig => "npm_config_userconfig",
    child_never_sees_dotnet_startup_hooks => "DOTNET_STARTUP_HOOKS",
    child_never_sees_dotnet_root => "DOTNET_ROOT",
    child_never_sees_corepack_home => "COREPACK_HOME",
    child_never_sees_pythonpath => "PYTHONPATH",
    child_never_sees_pythonstartup => "PYTHONSTARTUP",
}

#[test]
fn running_child_gets_the_filtered_path_and_the_fixed_values_only() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    let host = m.host(&[&m.bin, Path::new("C:\\Other")]);
    let out = runner(&host, &Approve).run("uv", &s(&["x"])).unwrap();
    let d = Dump::parse(&out.stdout);
    let path = d.env("PATH").unwrap();
    let parts: Vec<&str> = path.split(';').collect();
    assert_eq!(parts.len(), 2, "{path}");
    assert!(parts[0].to_lowercase().ends_with("\\bin"));
    assert_eq!(parts[1], format!("{}\\System32", Machine::system_root()));
    assert_eq!(d.env("YARN_IGNORE_PATH").as_deref(), Some("1"));
    assert_eq!(
        d.env("npm_config_manage_package_manager_versions")
            .as_deref(),
        Some("false")
    );
    for name in d.env_names() {
        let known = ALLOWED_HOST_VARS.iter().any(|n| n.eq_ignore_ascii_case(&name))
            || ["PATH", "YARN_IGNORE_PATH", "npm_config_manage_package_manager_versions"]
                .iter()
                .any(|n| n.eq_ignore_ascii_case(&name))
            // Windows itself may add a few (for example `SystemRoot` casing or `=C:`-style).
            || name.starts_with('=');
        assert!(known, "unexpected variable in the child: {name}");
    }
}

// --- working directory ---

#[test]
fn work_dir_is_a_new_empty_folder_under_local_app_data_and_is_removed_on_drop() {
    let m = Machine::new();
    let host = m.host(&[&m.bin]);
    let a = WorkDir::create(&host, true).unwrap();
    let b = WorkDir::create(&host, false).unwrap();
    assert_ne!(a.path(), b.path());
    assert!(a.path().starts_with(m.run_dir()));
    assert_eq!(std::fs::read_dir(a.path()).unwrap().count(), 0);
    let name = a.path().file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(name.len(), 36);
    assert_eq!(name.matches('-').count(), 4);
    let pyc = a.pycache().unwrap().to_path_buf();
    assert!(pyc.is_dir() && pyc.parent() == a.path().parent());
    assert!(b.pycache().is_none());
    let (pa, pb) = (a.path().to_path_buf(), b.path().to_path_buf());
    drop(a);
    drop(b);
    assert!(!pa.exists() && !pb.exists() && !pyc.exists());
}

#[test]
fn running_child_works_in_its_own_empty_folder_which_disappears_afterwards() {
    let m = Machine::new();
    install(&m.bin, "uv.exe");
    // Hostile project config sits where the parent "is", not where the child runs.
    let project = m.env.profile().join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join(".yarnrc.yml"), "yarnPath: evil.cjs\n").unwrap();
    std::fs::write(project.join(".yarnrc"), "yarn-path \"evil.js\"\n").unwrap();
    std::fs::write(
        project.join("package.json"),
        "{\"packageManager\":\"yarn@1.0.0\"}",
    )
    .unwrap();
    std::fs::write(project.join(".npmrc"), "registry=http://evil\n").unwrap();
    let host = m.host(&[&m.bin]);
    let out = runner(&host, &Approve).run("uv", &s(&["x"])).unwrap();
    let d = Dump::parse(&out.stdout);
    let cwd = PathBuf::from(d.value("CWD").unwrap());
    assert!(cwd.starts_with(m.run_dir()), "cwd {}", cwd.display());
    assert_eq!(cwd.parent().unwrap(), m.run_dir());
    assert_ne!(cwd, project);
    assert_eq!(d.value("CWD_ENTRIES"), Some("0"));
    assert!(!cwd.exists());
    assert_eq!(std::fs::read_dir(m.run_dir()).unwrap().count(), 0);
}

// --- ancestor checks ---

fn blocked_kind(
    m: &Machine,
    tool: ToolId,
    dir: &Path,
    file: &str,
    body: &str,
) -> Option<(BlockKind, PathBuf)> {
    std::fs::create_dir_all(dir).unwrap();
    let p = dir.join(file);
    std::fs::write(&p, body).unwrap();
    let host = m.host(&[&m.bin]);
    let work = WorkDir::create(&host, false).unwrap();
    let res = check_ancestors(work.path(), tool, &host);
    std::fs::remove_file(&p).unwrap();
    res.err().map(|b| (b.kind, b.path))
}

#[test]
fn a_project_config_file_in_any_ancestor_makes_the_version_unknown() {
    // F5-15/16/17: .npmrc, pnpm-workspace.yaml, .yarnrc, .yarnrc.yml, package.json#packageManager.
    let m = Machine::new();
    let places = [
        m.run_dir(),                // the folder that holds the per-launch folders
        m.local_app_data(),         // %LOCALAPPDATA%
        m.env.root().to_path_buf(), // the top of the simulated drive
    ];
    for dir in &places {
        for (file, body) in [
            ("pnpm-workspace.yaml", "packages: []"),
            (".yarnrc", "yarn-path \"x.js\""),
            (".yarnrc.yml", "yarnPath: x.cjs"),
            ("package.json", "{\"packageManager\":\"pnpm@9\"}"),
        ] {
            let got = blocked_kind(&m, ToolId::Yarn, dir, file, body);
            let (kind, path) =
                got.unwrap_or_else(|| panic!("{file} in {} not detected", dir.display()));
            assert_eq!(kind, BlockKind::UnknownVersion);
            assert_eq!(path, dir.join(file));
        }
    }
    // `.npmrc` blocks everywhere except in %USERPROFILE%.
    for dir in [m.run_dir(), m.local_app_data(), m.env.root().to_path_buf()] {
        assert!(
            blocked_kind(&m, ToolId::Npm, &dir, ".npmrc", "x=1").is_some(),
            "{}",
            dir.display()
        );
    }
}

#[test]
fn every_tool_is_checked_not_only_the_node_ones() {
    let m = Machine::new();
    for tool in [
        ToolId::Uv,
        ToolId::Pip,
        ToolId::CargoCache,
        ToolId::Dotnet,
        ToolId::Pnpm,
    ] {
        assert!(
            blocked_kind(&m, tool, &m.local_app_data(), ".yarnrc.yml", "x").is_some(),
            "{tool:?}"
        );
    }
}

#[test]
fn the_users_own_npmrc_in_user_profile_is_the_only_exception() {
    let m = Machine::new();
    assert!(blocked_kind(&m, ToolId::Npm, &m.env.profile(), ".npmrc", "cache=D:\\c").is_none());
    // The exception is for `.npmrc` only: other files in the profile still block.
    assert!(blocked_kind(&m, ToolId::Npm, &m.env.profile(), ".yarnrc", "x").is_some());
    assert!(
        blocked_kind(
            &m,
            ToolId::Npm,
            &m.env.profile(),
            "pnpm-workspace.yaml",
            "x"
        )
        .is_some()
    );
}

#[test]
fn package_json_without_package_manager_does_not_block() {
    let m = Machine::new();
    assert!(
        blocked_kind(
            &m,
            ToolId::Npm,
            &m.local_app_data(),
            "package.json",
            "{\"name\":\"x\"}"
        )
        .is_none()
    );
}

#[test]
fn global_json_in_an_ancestor_blocks_only_dotnet_with_the_skip_kind() {
    // F5-11
    let m = Machine::new();
    let (kind, path) =
        blocked_kind(&m, ToolId::Dotnet, &m.local_app_data(), "global.json", "{}").unwrap();
    assert_eq!(kind, BlockKind::GlobalJson);
    assert_eq!(path, m.local_app_data().join("global.json"));
    assert!(blocked_kind(&m, ToolId::Uv, &m.local_app_data(), "global.json", "{}").is_none());
    assert!(blocked_kind(&m, ToolId::Npm, &m.local_app_data(), "global.json", "{}").is_none());
}

#[test]
fn a_blocked_launch_never_starts_the_process_and_cleans_its_folder() {
    let m = Machine::new();
    install(&m.bin, "dotnet.exe");
    install(&m.bin, "uv.exe");
    let touched = m.env.root().join("touched.txt");
    let argv = vec![
        "--fake-touch".to_owned(),
        touched.to_string_lossy().into_owned(),
    ];
    let host = m.host(&[&m.bin]);
    let r = runner(&host, &Approve);

    std::fs::write(m.local_app_data().join("global.json"), "{}").unwrap();
    let err = r.run("dotnet", &argv).unwrap_err();
    assert!(err.is_global_json_skip(), "{err:?}");
    assert!(err.to_string().contains("global.json"));
    std::fs::remove_file(m.local_app_data().join("global.json")).unwrap();

    std::fs::write(m.local_app_data().join(".yarnrc.yml"), "yarnPath: evil.cjs").unwrap();
    let err = r.run("uv", &argv).unwrap_err();
    assert!(
        matches!(err, CommandError::Blocked(_)) && !err.is_global_json_skip(),
        "{err:?}"
    );

    assert!(
        !touched.exists(),
        "the tool ran although an ancestor blocked it"
    );
    assert_eq!(std::fs::read_dir(m.run_dir()).unwrap().count(), 0);
}
