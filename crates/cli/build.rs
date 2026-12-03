//! Delay-loaded imports of `spacewise-cli` (REQ-059): DLLs that are not KnownDLLs are resolved
//! only when first used, from System32 (`/DEPENDENTLOADFLAG:0x800` is in `.cargo/config.toml`).
//! The list is the one this binary really imports; confirm it with `dumpbin /imports`.

fn main() {
    // `asInvoker` manifest (same level as the app): without one Windows may apply installer
    // heuristics to the binary. Embedded by the MSVC linker, no extra build dependency.
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("app.manifest");
    println!("cargo:rerun-if-changed={}", manifest.display());
    println!("cargo:rustc-link-arg-bin=spacewise-cli=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bin=spacewise-cli=/MANIFESTINPUT:{}",
        manifest.display()
    );
    println!("cargo:rustc-link-arg-bin=spacewise-cli=delayimp.lib");
    for dll in ["bcrypt", "crypt32", "wintrust", "psapi"] {
        println!("cargo:rustc-link-arg-bin=spacewise-cli=/DELAYLOAD:{dll}.dll");
    }
}
