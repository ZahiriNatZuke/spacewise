//! What the app may open with the shell, and only that (REQ-057, REQ-079).
//!
//! Two closed lists: the compiled releases page and the `ms-settings:` page that a rule of the
//! seed declares (validated again here, whatever the caller says). The UI never sends the
//! string: commands pass an id and the backend picks the target.

use spacewise_scanner::volumes::CloudDrive;
use std::io;

use spacewise_rules::model::is_valid_settings_uri;

/// Opens a target with the shell. The real one is `ShellExecuteW`; tests record the calls.
pub trait ShellOpener: Send + Sync {
    /// # Errors
    /// The shell could not open it.
    fn open(&self, target: &str) -> io::Result<()>;

    /// Opens Windows Explorer on the parent folder of `path` with the item selected.
    ///
    /// # Errors
    /// The shell could not do it.
    fn reveal(&self, path: &str) -> io::Result<()>;
}

/// `ShellExecuteW` through the FFI module.
pub struct SystemShell;

impl ShellOpener for SystemShell {
    fn open(&self, target: &str) -> io::Result<()> {
        crate::ffi::shell::shell_open(target)
    }

    fn reveal(&self, path: &str) -> io::Result<()> {
        crate::ffi::shell::reveal_in_explorer(path)
    }
}

/// Opens the compiled releases page (never a URL from the UI or from the update manifest).
///
/// # Errors
/// The shell could not open it.
pub fn open_releases_page(shell: &dyn ShellOpener) -> io::Result<()> {
    shell.open(crate::updater::RELEASES_PAGE)
}

/// Repository of the project.
pub const REPO_URL: &str = "https://github.com/ZahiriNatZuke/spacewise";

/// The links «Acerca de» may open (REQ-010, REQ-011): a closed list the UI picks from by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    Repo,
    Bug,
    Idea,
    License,
    /// The pages the built-in guide links to; they only exist in Spanish and English.
    PrivacyEs,
    PrivacyEn,
    SigningEs,
    SigningEn,
    SecurityEs,
    SecurityEn,
}

/// Percent-encodes everything but the unreserved characters of RFC 3986.
fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The address of a link. The issue forms carry the version and the Windows build in the `id`s
/// of their fields; nothing else about the machine.
#[must_use]
pub fn link_url(link: Link, version: &str, windows_build: u32) -> String {
    let form = |template: &str| {
        format!(
            "{REPO_URL}/issues/new?template={template}&version={}&windows={}",
            encode(version),
            encode(&windows_build.to_string())
        )
    };
    match link {
        Link::Repo => REPO_URL.to_owned(),
        Link::License => format!("{REPO_URL}/blob/main/LICENSE"),
        Link::PrivacyEs => format!("{REPO_URL}/blob/main/docs/privacy.es.md"),
        Link::PrivacyEn => format!("{REPO_URL}/blob/main/docs/privacy.en.md"),
        Link::SigningEs => format!("{REPO_URL}/blob/main/docs/signing.es.md"),
        Link::SigningEn => format!("{REPO_URL}/blob/main/docs/signing.en.md"),
        Link::SecurityEs => format!("{REPO_URL}/blob/main/SECURITY.es.md"),
        Link::SecurityEn => format!("{REPO_URL}/blob/main/SECURITY.md"),
        Link::Bug => form("bug.yml"),
        Link::Idea => form("idea.yml"),
    }
}

/// Opens one of the closed list of links.
///
/// # Errors
/// The shell could not open it.
pub fn open_link(
    shell: &dyn ShellOpener,
    link: Link,
    version: &str,
    windows_build: u32,
) -> io::Result<()> {
    shell.open(&link_url(link, version, windows_build))
}

/// The Recycle Bin as the shell names it: every drive's bin in one window.
const RECYCLE_BIN: &str = "shell:RecycleBinFolder";

/// Opens the Recycle Bin in Windows Explorer. It only shows it.
///
/// # Errors
/// The shell could not open it.
pub fn open_recycle_bin(shell: &dyn ShellOpener) -> io::Result<()> {
    shell.open(RECYCLE_BIN)
}

/// The storage page of each cloud provider with a virtual drive: the only ones that can be opened.
const fn storage_page(cloud: CloudDrive) -> &'static str {
    match cloud {
        // The files of the account, the largest first.
        CloudDrive::GoogleDrive => "https://drive.google.com/drive/quota",
    }
}

/// Opens the storage page of `cloud` in the default browser.
///
/// # Errors
/// The shell could not open it.
pub fn open_cloud_storage(shell: &dyn ShellOpener, cloud: CloudDrive) -> io::Result<()> {
    shell.open(storage_page(cloud))
}

/// Opens an `ms-settings:` page. Anything outside `ms-settings:[a-z0-9-]+` is refused before the
/// shell is reached, so no other scheme, path or argument can get through this function.
///
/// # Errors
/// `InvalidInput` for a URI outside the closed form, or the shell error.
pub fn open_settings_page(shell: &dyn ShellOpener, uri: &str) -> io::Result<()> {
    if !is_valid_settings_uri(uri) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "solo se abren páginas de Configuración de la lista cerrada",
        ));
    }
    shell.open(uri)
}

/// Is this a plain absolute drive path (`C:\folder\item`)? No device or UNC prefix, no control
/// character and none of the characters Windows forbids in a name.
#[must_use]
pub fn is_plain_drive_path(path: &str) -> bool {
    let mut chars = path.chars();
    let drive = matches!(
        (chars.next(), chars.next(), chars.next()),
        (Some(letter), Some(':'), Some('\\')) if letter.is_ascii_alphabetic()
    );
    drive
        && !path
            .chars()
            .any(|c| c.is_control() || matches!(c, '"' | '<' | '>' | '|' | '*' | '?'))
        && !path[3..].contains(':')
}

/// Shows a path of the last scan in Windows Explorer, with the item selected. The path comes from
/// the scan tree (the backend resolves it from a node id); one outside the plain drive form is
/// refused before the shell is reached.
///
/// # Errors
/// `InvalidInput` for a path outside the plain form, or the shell error.
pub fn reveal_scanned_path(shell: &dyn ShellOpener, path: &str) -> io::Result<()> {
    if !is_plain_drive_path(path) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "solo se muestran rutas absolutas de un disco",
        ));
    }
    shell.reveal(path)
}

#[cfg(test)]
pub mod testing {
    use std::io;
    use std::sync::Mutex;

    use super::ShellOpener;

    /// Records what would have been opened.
    #[derive(Default)]
    pub struct RecordingShell {
        pub opened: Mutex<Vec<String>>,
        pub fail: bool,
    }

    impl ShellOpener for RecordingShell {
        fn open(&self, target: &str) -> io::Result<()> {
            if self.fail {
                return Err(io::Error::other("simulado"));
            }
            self.opened
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(target.to_owned());
            Ok(())
        }

        fn reveal(&self, path: &str) -> io::Result<()> {
            self.open(&format!("reveal:{path}"))
        }
    }

    impl RecordingShell {
        pub fn calls(&self) -> Vec<String> {
            self.opened
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::RecordingShell;
    use super::*;

    #[test]
    fn settings_pages_outside_the_closed_form_never_reach_the_shell() {
        let shell = RecordingShell::default();
        for bad in [
            "https://example.com",
            "calc.exe",
            "ms-settings:",
            "ms-settings:a b",
            "ms-settings:A",
            "ms-settings:x?y=1",
            "file:///C:/Windows/System32/cmd.exe",
        ] {
            assert!(open_settings_page(&shell, bad).is_err(), "{bad}");
        }
        assert!(shell.calls().is_empty());
        open_settings_page(&shell, "ms-settings:storagesense").expect("valid page");
        assert_eq!(shell.calls(), ["ms-settings:storagesense"]);
    }

    #[test]
    fn only_plain_drive_paths_are_revealed() {
        let shell = RecordingShell::default();
        for bad in [
            "",
            "C:",
            "C:folder",
            r"\\server\share\x",
            r"\\?\C:\x",
            r"relative\path",
            "C:\\a\\\"b",
            r"C:\a|b",
            "C:\\a\nb",
            r"C:\a:stream",
            "http://example.com",
            "calc.exe",
        ] {
            assert!(reveal_scanned_path(&shell, bad).is_err(), "{bad:?}");
        }
        assert!(shell.calls().is_empty());
        reveal_scanned_path(&shell, r"C:\Users\usuario").expect("plain path");
        reveal_scanned_path(&shell, r"C:\").expect("drive root");
        assert_eq!(shell.calls(), [r"reveal:C:\Users\usuario", r"reveal:C:\"]);
    }

    #[test]
    fn the_releases_page_is_the_compiled_constant() {
        let shell = RecordingShell::default();
        open_releases_page(&shell).expect("open");
        assert_eq!(shell.calls(), [crate::updater::RELEASES_PAGE]);
    }

    #[test]
    fn links_are_a_closed_list_with_prefilled_forms() {
        let shell = RecordingShell::default();
        for (link, build) in [
            (Link::Repo, 1),
            (Link::License, 1),
            (Link::Bug, 26200),
            (Link::Idea, 22621),
        ] {
            open_link(&shell, link, "0.5.0-beta 1&x", build).expect("open");
        }
        let calls = shell.calls();
        assert_eq!(calls[0], REPO_URL);
        assert_eq!(calls[1], format!("{REPO_URL}/blob/main/LICENSE"));
        assert_eq!(
            calls[2],
            format!(
                "{REPO_URL}/issues/new?template=bug.yml&version=0.5.0-beta%201%26x&windows=26200"
            )
        );
        assert!(
            calls[3].contains("template=idea.yml&version=") && calls[3].ends_with("&windows=22621")
        );
        assert!(
            calls
                .iter()
                .all(|c| c.starts_with("https://github.com/ZahiriNatZuke/spacewise"))
        );
        // Anything else is not a link of the list.
        for bad in ["\"calc\"", "\"https://example.com\"", "\"Bug\"", "\"\""] {
            assert!(serde_json::from_str::<Link>(bad).is_err(), "{bad}");
        }
    }

    /// The pages of the guide exist in Spanish and English only; every name opens its own address.
    #[test]
    fn the_guide_pages_open_their_own_address() {
        let shell = RecordingShell::default();
        let cases = [
            ("\"privacy_es\"", "docs/privacy.es.md"),
            ("\"privacy_en\"", "docs/privacy.en.md"),
            ("\"signing_es\"", "docs/signing.es.md"),
            ("\"signing_en\"", "docs/signing.en.md"),
            ("\"security_es\"", "SECURITY.es.md"),
            ("\"security_en\"", "SECURITY.md"),
        ];
        for (name, _) in cases {
            let link: Link = serde_json::from_str(name).expect("a link of the list");
            open_link(&shell, link, "1.0.0", 22621).expect("open");
        }
        let calls = shell.calls();
        for (call, (name, path)) in calls.iter().zip(cases) {
            assert_eq!(call, &format!("{REPO_URL}/blob/main/{path}"), "{name}");
        }
    }

    #[test]
    fn the_recycle_bin_is_a_constant_of_the_shell() {
        let shell = RecordingShell::default();
        open_recycle_bin(&shell).expect("open");
        assert_eq!(shell.calls(), ["shell:RecycleBinFolder"]);
    }
}
