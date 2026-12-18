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
        // uv when another uv process (an MCP started with uvx) holds the cache lock.
        "--fake-lock" => {
            // Exactly what uv printed on a real machine with two `uvx` MCP servers open.
            eprintln!(
                "Cache is currently in-use, waiting for other uv processes to finish (use `--force` to override)"
            );
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
        // The lock is released quickly: the tool finishes by itself.
        "--fake-lock-brief" => {
            eprintln!("Waiting to acquire lock for `C:\\cache`");
            std::thread::sleep(std::time::Duration::from_millis(300));
            println!("Removed 3 files");
        }
        // Waits for the lock, gets it and then works longer than the grace (as uv does).
        "--fake-lock-then-work" => {
            eprintln!(
                "Cache is currently in-use, waiting for other uv processes to finish (use `--force` to override)"
            );
            std::thread::sleep(std::time::Duration::from_millis(400));
            eprintln!("Pruning cache at: C:\\cache");
            std::thread::sleep(std::time::Duration::from_millis(2000));
            println!("Removed 7 files");
        }
        // Waits for the lock, gets it and then works in silence longer than the grace: a big
        // cache that uv prunes without printing anything.
        "--fake-lock-then-silent-work" => {
            eprintln!(
                "Cache is currently in-use, waiting for other uv processes to finish (use `--force` to override)"
            );
            std::thread::sleep(std::time::Duration::from_millis(300));
            let end = std::time::Instant::now() + std::time::Duration::from_millis(2500);
            let mut n = 0_u64;
            while std::time::Instant::now() < end {
                n = std::hint::black_box(n.wrapping_mul(31).wrapping_add(7));
            }
            println!("Removed 9 files");
        }
        // Prints, works for a while and prints again: what a person watches live.
        "--fake-steps" => {
            println!("\u{1b}[32mstep one\u{1b}[0m");
            let _ = std::io::stdout().flush();
            std::thread::sleep(std::time::Duration::from_millis(1500));
            println!("step two");
        }
        // Works without printing for longer than the idle limit of the test.
        "--fake-silent-work" => {
            let end = std::time::Instant::now() + std::time::Duration::from_millis(4000);
            let mut n = 0_u64;
            while std::time::Instant::now() < end {
                n = std::hint::black_box(n.wrapping_mul(31).wrapping_add(7));
            }
            println!("Removed 5 files");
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
