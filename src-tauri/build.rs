#![forbid(unsafe_code)]

fn main() {
    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("app.manifest"));
    let attrs = tauri_build::Attributes::new().windows_attributes(windows);
    if let Err(error) = tauri_build::try_build(attrs) {
        eprintln!("tauri build failed: {error:#}");
        std::process::exit(1);
    }
}
