// Fake external tool for the T16 tests. Compiled by the tests with plain `rustc`.
// It prints what it received (argv, environment, working directory, inherited handles, console)
// as `KEY:value` lines and then acts on a mode flag in argv.

use std::io::{Read, Write};

unsafe extern "system" {
    fn GetHandleInformation(handle: isize, flags: *mut u32) -> i32;
    fn GetConsoleWindow() -> isize;
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut out = String::new();
    out.push_str(&format!("EXE:{}\n", args[0]));
    for (i, a) in args.iter().enumerate().skip(1) {
        out.push_str(&format!("ARG:{i}:{a}\n"));
    }
    let cwd = std::env::current_dir().unwrap();
    out.push_str(&format!("CWD:{}\n", cwd.display()));
    let entries = std::fs::read_dir(&cwd).map(|d| d.count()).unwrap_or(usize::MAX);
    out.push_str(&format!("CWD_ENTRIES:{entries}\n"));
    for (k, v) in std::env::vars_os() {
        out.push_str(&format!("ENV:{}={}\n", k.to_string_lossy(), v.to_string_lossy()));
    }
    let mut inherited = 0;
    let mut h: isize = 4;
    while h <= 65536 {
        let mut flags = 0u32;
        // SAFETY: plain query of a handle value; invalid values just return 0.
        if unsafe { GetHandleInformation(h, &mut flags) } != 0 && flags & 1 != 0 {
            inherited += 1;
        }
        h += 4;
    }
    out.push_str(&format!("INHERITED_HANDLES:{inherited}\n"));
    // SAFETY: no arguments, returns a window handle or 0.
    let window = unsafe { GetConsoleWindow() };
    out.push_str(&format!("CONSOLE_WINDOW:{}\n", if window == 0 { "none" } else { "some" }));
    let mut stdin_bytes = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut stdin_bytes);
    out.push_str(&format!("STDIN_BYTES:{}\n", stdin_bytes.len()));
    print!("{out}");
    let _ = std::io::stdout().flush();

    let mode = args.get(1).map(String::as_str).unwrap_or("");
    match mode {
        "--fake-sleep" => {
            eprintln!("sleeping");
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
        "--fake-fail" => {
            eprintln!("boom");
            std::process::exit(3);
        }
        "--fake-flood" => {
            let chunk = "x".repeat(1000);
            for _ in 0..200 {
                print!("{chunk}");
            }
            let _ = std::io::stdout().flush();
        }
        "--fake-touch" => {
            if let Some(p) = args.get(2) {
                std::fs::write(p, b"launched").unwrap();
            }
        }
        _ => {}
    }
}
