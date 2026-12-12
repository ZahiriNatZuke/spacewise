//! Manifest and delay-loaded imports of `spacewise-helper` (REQ-059), like `spacewise-cli`.

fn main() {
    // `asInvoker`: the app asks for elevation with the `runas` verb, only when the user wants an
    // action that needs it. Double-clicking the binary never shows a UAC prompt.
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("app.manifest");
    println!("cargo:rerun-if-changed={}", manifest.display());
    println!("cargo:rustc-link-arg-bin=spacewise-helper=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bin=spacewise-helper=/MANIFESTINPUT:{}",
        manifest.display()
    );
    println!("cargo:rustc-link-arg-bin=spacewise-helper=delayimp.lib");
    for dll in ["bcrypt", "userenv", "virtdisk"] {
        println!("cargo:rustc-link-arg-bin=spacewise-helper=/DELAYLOAD:{dll}.dll");
    }
}
