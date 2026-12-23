//! Where Windows says the personal folders are now (REQ-009): the person can move them from their
//! properties.

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
    FOLDERID_Videos, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath,
};
use windows::core::GUID;

use crate::protected::PersonalFolderSource;

/// The personal folders of the user this process runs as.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemPersonalFolders;

impl PersonalFolderSource for SystemPersonalFolders {
    fn read_personal_folders(&self) -> (Vec<String>, Vec<String>) {
        let mut paths = Vec::new();
        let mut warnings = Vec::new();
        for (name, id) in [
            ("Documents", FOLDERID_Documents),
            ("Desktop", FOLDERID_Desktop),
            ("Pictures", FOLDERID_Pictures),
            ("Videos", FOLDERID_Videos),
            ("Music", FOLDERID_Music),
            ("Downloads", FOLDERID_Downloads),
        ] {
            match path_of(&id) {
                Ok(path) => paths.push(path),
                Err(e) => warnings.push(format!(
                    "personal folder {name} could not be located (0x{:08X})",
                    e.code().0
                )),
            }
        }
        (paths, warnings)
    }
}

fn path_of(id: &GUID) -> windows::core::Result<String> {
    // SAFETY: `id` is a live GUID; the returned string is freed below.
    let text = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None) }?;
    // SAFETY: a NUL-terminated string returned by the shell, live until it is freed.
    let out = String::from_utf16_lossy(unsafe { text.as_wide() });
    // SAFETY: allocated by the shell with CoTaskMemAlloc and freed once.
    unsafe { CoTaskMemFree(Some(text.0.cast())) };
    Ok(out)
}
