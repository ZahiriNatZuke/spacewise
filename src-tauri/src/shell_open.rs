//! What the app may open with the shell, and only that (REQ-057, REQ-079).
//!
//! Two closed lists: the compiled releases page and the `ms-settings:` page that a rule of the
//! seed declares (validated again here, whatever the caller says). The UI never sends the
//! string: commands pass an id and the backend picks the target.

use std::io;

use spacewise_rules::model::is_valid_settings_uri;

/// Opens a target with the shell. The real one is `ShellExecuteW`; tests record the calls.
pub trait ShellOpener: Send + Sync {
    /// # Errors
    /// The shell could not open it.
    fn open(&self, target: &str) -> io::Result<()>;
}

/// `ShellExecuteW` through the FFI module.
pub struct SystemShell;

impl ShellOpener for SystemShell {
    fn open(&self, target: &str) -> io::Result<()> {
        crate::ffi::shell::shell_open(target)
    }
}

/// Opens the compiled releases page (never a URL from the UI or from the update manifest).
///
/// # Errors
/// The shell could not open it.
pub fn open_releases_page(shell: &dyn ShellOpener) -> io::Result<()> {
    shell.open(crate::updater::RELEASES_PAGE)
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
    fn the_releases_page_is_the_compiled_constant() {
        let shell = RecordingShell::default();
        open_releases_page(&shell).expect("open");
        assert_eq!(shell.calls(), [crate::updater::RELEASES_PAGE]);
    }
}
