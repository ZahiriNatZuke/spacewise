//! Panic fence at the IPC border (REQ-061): a panic inside a command comes back as a typed
//! error and the app keeps running. The payload goes to the log, never to the UI.
//!
//! Note: this only works with `panic = "unwind"`. The release profile keeps it (workspace
//! `Cargo.toml`, `[profile.release]`) and a test below fails if that changes.

use std::panic::{self, AssertUnwindSafe};

use super::error::{IpcError, IpcResult};

/// Runs `body`, turning a panic into [`IpcError::internal`].
pub fn run<T>(body: impl FnOnce() -> IpcResult<T>) -> IpcResult<T> {
    match panic::catch_unwind(AssertUnwindSafe(body)) {
        Ok(result) => result,
        Err(payload) => {
            let what = payload
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "panic sin texto".to_owned());
            tracing::error!(panic = %what, "un comando IPC hizo panic");
            Err(IpcError::internal())
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::ipc::error::ErrorCode;

    // REQ-061: a panic in a command is an error, not a crash.
    #[test]
    fn a_panic_becomes_an_internal_error() {
        let result: IpcResult<u8> = run(|| panic!("boom con C:/ruta/secreta"));
        let error = result.expect_err("must fail");
        assert_eq!(error.code, ErrorCode::Internal);
        assert!(!error.message.contains("secreta"));
    }

    // REQ-061 depends on unwinding: with `abort` a panic would kill the app.
    #[test]
    fn the_release_profile_keeps_panic_unwind() {
        let manifest = include_str!("../../../Cargo.toml");
        let release = manifest
            .split("[profile.release]")
            .nth(1)
            .expect("[profile.release] exists");
        let section = release.split("\n[").next().unwrap();
        let setting = section
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with("panic"))
            .expect("panic is set");
        assert_eq!(setting.replace(' ', ""), "panic=\"unwind\"");
    }

    #[test]
    fn a_normal_result_passes_through() {
        assert_eq!(run(|| Ok(7_u8)), Ok(7));
        let err: IpcResult<u8> = run(|| Err(IpcError::busy("x")));
        assert_eq!(err.expect_err("err").code, ErrorCode::Busy);
    }
}
