//! Check for the WebView2 runtime before the window is created (T20, REQ-056). The evergreen
//! runtime registers its version under the `EdgeUpdate` client key of the Edge WebView2 product.

use crate::ffi;

/// Product GUID of the evergreen WebView2 runtime.
const CLIENT_GUID: &str = "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

/// Where the runtime version is looked up: (hive, key).
fn locations() -> [(isize, String); 3] {
    [
        (
            ffi::HKEY_LOCAL_MACHINE,
            format!(r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{CLIENT_GUID}"),
        ),
        (
            ffi::HKEY_LOCAL_MACHINE,
            format!(r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{CLIENT_GUID}"),
        ),
        (
            ffi::HKEY_CURRENT_USER,
            format!(r"Software\Microsoft\EdgeUpdate\Clients\{CLIENT_GUID}"),
        ),
    ]
}

/// A version string that names a real install (not empty, not `0.0.0.0`).
#[must_use]
pub fn is_usable_version(version: &str) -> bool {
    let version = version.trim();
    !version.is_empty()
        && version != "0.0.0.0"
        && version
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// Version of the installed runtime, or `None` when it is missing.
#[must_use]
pub fn installed_version() -> Option<String> {
    locations()
        .into_iter()
        .filter_map(|(hive, key)| ffi::registry_string(hive, &key, "pv"))
        .find(|v| is_usable_version(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_strings() {
        assert!(is_usable_version("120.0.2210.91"));
        assert!(!is_usable_version(""));
        assert!(!is_usable_version("0.0.0.0"));
        assert!(!is_usable_version("12..3"));
        assert!(!is_usable_version("abc"));
        assert!(!is_usable_version("1.2.3\u{0}"));
    }

    #[test]
    fn the_missing_message_names_the_download_in_every_language() {
        for language in spacewise_cleaner::language::Language::ALL {
            let message = spacewise_cleaner::texts::text(language, "startup.webview2_missing", &[]);
            assert!(message.contains("https://developer.microsoft.com/microsoft-edge/webview2/"));
            assert!(message.contains("WebView2"));
        }
    }

    // Reading the registry never panics, whatever the machine has.
    #[test]
    fn lookup_does_not_panic() {
        let _ = installed_version();
    }
}
