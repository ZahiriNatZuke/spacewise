//! Delay-loaded imports of `spacewise-cli` (REQ-059): DLLs that are not KnownDLLs are resolved
//! only when first used, from System32 (`/DEPENDENTLOADFLAG:0x800` is in `.cargo/config.toml`).
//! The list is the one this binary really imports; confirm it with `dumpbin /imports`.

fn main() {
    println!("cargo:rustc-link-arg-bin=spacewise-cli=delayimp.lib");
    for dll in ["bcrypt", "crypt32", "wintrust", "psapi"] {
        println!("cargo:rustc-link-arg-bin=spacewise-cli=/DELAYLOAD:{dll}.dll");
    }
}
