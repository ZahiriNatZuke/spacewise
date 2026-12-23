//! Self-update of the portable build (REQ-101, F8-8).
//!
//! On the user's confirmation the release zip is downloaded by the updater plugin (the only
//! network path of the app), checked against the updater's public key embedded in
//! `tauri.conf.json` with the release's `.sig`, and the three executables are unpacked into
//! `<portable>\update\`. Nothing next to the running executables changes then. At the next start,
//! before any window or single-instance check, [`apply_staged`] swaps the executables one by one:
//! each one is renamed to `.old` and the new one moved in; if any step fails, every rename is
//! undone and the old executables stay. If the process dies halfway, the next start finishes or
//! undoes the swap. Then the `update\` folder is removed.

use std::io::{self, Read};
use std::path::{Path, PathBuf};

use base64::Engine;
use minisign_verify::{PublicKey, Signature};

/// Folder of the staged update, next to the executables.
pub const UPDATE_DIR: &str = "update";
/// Written last when staging, with the version: an update without it is incomplete.
pub const READY_FILE: &str = "ready";
/// What `ready` is renamed to when the swap starts: with it, some executables may be moved already.
const SWAPPING_FILE: &str = "swapping";
/// The executable the person starts.
const APP_EXE: &str = "Spacewise.exe";
/// The executables the portable zip carries and the swap replaces, in the order of the swap: the
/// one the person starts goes last, so a cut leaves something to start in all but one instant.
pub const EXECUTABLES: [&str; 3] = ["spacewise-cli.exe", "spacewise-helper.exe", APP_EXE];
/// Suffix of the replaced executables, removed at the following start.
const OLD_SUFFIX: &str = ".old";
/// Largest executable accepted from the zip.
const MAX_EXE_BYTES: u64 = 256 * 1024 * 1024;

/// The configuration that carries the updater public key.
const TAURI_CONF: &str = include_str!("../tauri.conf.json");

/// Why a portable update was refused or not applied.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PortableUpdateError {
    #[error("la clave pública del actualizador no es válida")]
    BadKey,
    #[error("la firma no es válida: {0}")]
    BadSignature(String),
    #[error("la firma no corresponde a este paquete")]
    WrongPackage,
    #[error("el paquete no es válido: {0}")]
    BadPackage(String),
    #[error("no se pudo preparar la actualización: {0}")]
    Io(String),
}

/// Folder of the running executable: the portable folder.
#[must_use]
pub fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()?
        .parent()
        .map(Path::to_path_buf)
}

/// Name of the portable zip of a release, as `release.yml` builds it.
#[must_use]
pub fn zip_name(version: &str) -> String {
    format!("Spacewise-{version}-portable-x64.zip")
}

/// The updater public key of `tauri.conf.json` (`plugins.updater.pubkey`), base64 as stored.
#[must_use]
pub fn embedded_pubkey() -> Option<String> {
    let conf: serde_json::Value = serde_json::from_str(TAURI_CONF).ok()?;
    conf.get("plugins")?
        .get("updater")?
        .get("pubkey")?
        .as_str()
        .map(str::to_owned)
}

fn decode_text(b64: &str) -> Option<String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .ok()?;
    String::from_utf8(bytes).ok()
}

fn comment_field<'a>(trusted_comment: &'a str, name: &str) -> Option<&'a str> {
    trusted_comment
        .split('\t')
        .find_map(|field| field.strip_prefix(name))
}

/// Name of the installer of a release, as the bundler and `release.yml` build it.
#[must_use]
pub fn installer_name(version: &str) -> String {
    format!("Spacewise_{version}_x64-setup.exe")
}

/// Checks `bytes` against `signature_b64` (the base64 text of the release's `.sig`, as the
/// manifest carries it) with `pubkey_b64` (the base64 text of `tauri.conf.json`). Then, and only
/// then, the trusted comment must name this very zip (`file:`) and, when it records one, this
/// version (`version:`): a valid signature of another artifact is refused.
///
/// # Errors
/// `BadKey`, `BadSignature` (tampered bytes, another key, malformed text) or `WrongPackage`.
pub fn verify_package(
    bytes: &[u8],
    signature_b64: &str,
    pubkey_b64: &str,
    version: &str,
) -> Result<(), PortableUpdateError> {
    verify_named(
        bytes,
        signature_b64,
        pubkey_b64,
        &zip_name(version),
        version,
    )
}

/// [`verify_package`] for the installer of the installed build: `latest.json` is not signed, so an
/// older installer with its own valid signature could be announced as a newer version (REQ-028).
///
/// # Errors
/// As [`verify_package`].
pub fn verify_installer(
    bytes: &[u8],
    signature_b64: &str,
    pubkey_b64: &str,
    version: &str,
) -> Result<(), PortableUpdateError> {
    verify_named(
        bytes,
        signature_b64,
        pubkey_b64,
        &installer_name(version),
        version,
    )
}

fn verify_named(
    bytes: &[u8],
    signature_b64: &str,
    pubkey_b64: &str,
    file_name: &str,
    version: &str,
) -> Result<(), PortableUpdateError> {
    let key_text = decode_text(pubkey_b64).ok_or(PortableUpdateError::BadKey)?;
    let key = PublicKey::decode(&key_text).map_err(|_| PortableUpdateError::BadKey)?;
    let sig_text = decode_text(signature_b64)
        .ok_or_else(|| PortableUpdateError::BadSignature("no es base64".to_owned()))?;
    let signature = Signature::decode(&sig_text)
        .map_err(|e| PortableUpdateError::BadSignature(e.to_string()))?;
    // `true` accepts the non-prehashed form too, like the updater plugin.
    key.verify(bytes, &signature, true)
        .map_err(|e| PortableUpdateError::BadSignature(e.to_string()))?;
    let comment = signature.trusted_comment();
    if comment_field(comment, "file:") != Some(file_name) {
        return Err(PortableUpdateError::WrongPackage);
    }
    if let Some(signed) = comment_field(comment, "version:")
        && signed.trim_start_matches('v') != version.trim_start_matches('v')
    {
        return Err(PortableUpdateError::WrongPackage);
    }
    Ok(())
}

/// The portable package of a manifest (`latest.json`): `portable.windows-x86_64.{url,
/// signature}`. `None` when the release has none (older releases).
#[must_use]
pub fn portable_package(raw_manifest: &serde_json::Value) -> Option<(String, String)> {
    let entry = raw_manifest
        .get("portable")?
        .get(crate::updater::PLATFORM_KEY)?;
    let url = entry.get("url")?.as_str()?.to_owned();
    let signature = entry.get("signature")?.as_str()?.to_owned();
    // The same rule as every other URL of the manifest (REQ-058).
    crate::updater::validate_url(&url).ok()?;
    (!signature.trim().is_empty()).then_some((url, signature))
}

fn io_error(e: &dyn std::fmt::Display) -> PortableUpdateError {
    PortableUpdateError::Io(e.to_string())
}

/// Unpacks the executables of a verified zip into `exe_dir\update\` and writes `ready` last. Any
/// earlier `update\` is replaced. Only the three executables are taken; all must be there.
///
/// # Errors
/// `BadPackage` (not a zip, an executable missing or too large) or `Io`.
pub fn stage(zip_bytes: &[u8], exe_dir: &Path, version: &str) -> Result<(), PortableUpdateError> {
    let mut archive = zip::ZipArchive::new(io::Cursor::new(zip_bytes))
        .map_err(|e| PortableUpdateError::BadPackage(e.to_string()))?;
    let dir = exe_dir.join(UPDATE_DIR);
    if std::fs::symlink_metadata(&dir).is_ok() {
        std::fs::remove_dir_all(&dir).map_err(|e| io_error(&e))?;
    }
    std::fs::create_dir(&dir).map_err(|e| io_error(&e))?;
    let result = (|| {
        for name in EXECUTABLES {
            let mut file = archive
                .by_name(name)
                .map_err(|_| PortableUpdateError::BadPackage(format!("falta {name}")))?;
            if !file.is_file() || file.size() > MAX_EXE_BYTES {
                return Err(PortableUpdateError::BadPackage(format!(
                    "{name} no es válido"
                )));
            }
            let mut data = Vec::new();
            file.by_ref()
                .take(MAX_EXE_BYTES + 1)
                .read_to_end(&mut data)
                .map_err(|e| PortableUpdateError::BadPackage(e.to_string()))?;
            std::fs::write(dir.join(name), &data).map_err(|e| io_error(&e))?;
        }
        std::fs::write(dir.join(READY_FILE), version).map_err(|e| io_error(&e))
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    result
}

/// What the swap needs from the file system; the tests simulate failures.
pub trait SwapFs {
    fn exists(&self, path: &Path) -> bool;
    /// # Errors
    /// The rename failed.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// # Errors
    /// The file could not be removed.
    fn remove_file(&self, path: &Path) -> io::Result<()>;
    /// # Errors
    /// The folder could not be removed.
    fn remove_dir_all(&self, path: &Path) -> io::Result<()>;
    fn read_to_string(&self, path: &Path) -> Option<String>;
    /// Whether only the user, SYSTEM and Administrators can write `path`.
    fn closed_to_others(&self, path: &Path) -> bool;
}

/// The real file system.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemSwapFs;

impl SwapFs for SystemSwapFs {
    fn exists(&self, path: &Path) -> bool {
        std::fs::symlink_metadata(path).is_ok()
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }
    fn remove_dir_all(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_dir_all(path)
    }
    fn read_to_string(&self, path: &Path) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }
    fn closed_to_others(&self, path: &Path) -> bool {
        spacewise_cleaner::closed_folder::closed_to_others(path)
    }
}

/// What [`apply_staged`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyOutcome {
    /// No staged update, or only the rest of one that this process already belongs to.
    Nothing,
    /// The executables were replaced by this version.
    Applied(String),
    /// The swap failed; the old executables are in place.
    RolledBack(String),
    /// The staged update was incomplete and was dropped.
    Discarded,
}

fn old_name(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(OLD_SUFFIX);
    PathBuf::from(name)
}

/// Removes the `.old` executables of an earlier swap (best effort: one still running stays).
pub fn remove_old(fs: &dyn SwapFs, exe_dir: &Path) {
    for name in EXECUTABLES {
        let old = old_name(&exe_dir.join(name));
        if fs.exists(&old)
            && let Err(error) = fs.remove_file(&old)
        {
            tracing::debug!(%error, "un ejecutable anterior sigue en uso");
        }
    }
}

/// Swaps the executables with the staged ones, all or nothing. Called at start-up, before any
/// window, only in the portable build. A swap that an earlier process left half done (it died) is
/// finished here, or undone if it cannot be (REQ-033 of the 0.8.1 review).
pub fn apply_staged(fs: &dyn SwapFs, exe_dir: &Path) -> ApplyOutcome {
    let dir = exe_dir.join(UPDATE_DIR);
    if !fs.exists(&dir) {
        remove_old(fs, exe_dir);
        return ApplyOutcome::Nothing;
    }
    let started = fs.read_to_string(&dir.join(SWAPPING_FILE));
    let ready = fs.read_to_string(&dir.join(READY_FILE));
    // 0.8.1 and earlier left no `swapping`: an executable moved out and not back in says it.
    let half_done = started.is_some()
        || ready.is_some()
            && EXECUTABLES.iter().any(|name| {
                let current = exe_dir.join(name);
                !fs.exists(&current) && fs.exists(&old_name(&current))
            });
    let complete = EXECUTABLES.iter().all(|n| fs.exists(&dir.join(n)));
    let Some(version) = started
        .or(ready)
        .map(|v| v.trim().to_owned())
        .filter(|_| complete || half_done)
    else {
        let _ = fs.remove_dir_all(&dir);
        return ApplyOutcome::Discarded;
    };
    if staged_by_someone_else(fs, exe_dir, &dir) {
        tracing::warn!("la actualización preparada admite escritura de otras cuentas; se descarta");
        if restore_missing(fs, exe_dir) {
            let _ = fs.remove_dir_all(&dir);
        }
        return ApplyOutcome::Discarded;
    }
    // Gone from `update\` only when an earlier start moved it in: this process is already the new
    // one, and starting it again would lead nowhere.
    let relaunch = fs.exists(&dir.join(APP_EXE));
    let result = if half_done {
        Ok(())
    } else {
        remove_old(fs, exe_dir);
        fs.rename(&dir.join(READY_FILE), &dir.join(SWAPPING_FILE))
    }
    .and_then(|()| swap(fs, exe_dir, &dir));
    let outcome = match result {
        Ok(()) if relaunch => ApplyOutcome::Applied(version),
        Ok(()) => ApplyOutcome::Nothing,
        Err(error) => {
            tracing::warn!(%error, "no se pudo aplicar la actualización portable; se mantiene la versión actual");
            let outcome = ApplyOutcome::RolledBack(error.to_string());
            if !undo(fs, exe_dir, &dir) {
                // Something is still missing: `update\` stays and the next start tries again.
                return outcome;
            }
            outcome
        }
    };
    if let Err(error) = fs.remove_dir_all(&dir) {
        tracing::warn!(%error, "no se pudo borrar la carpeta de la actualización");
    }
    outcome
}

/// The folder of the copy is closed to other accounts, but the staged update is not: someone gave
/// it wider permissions, so its executables are not trusted. When the folder of the copy is
/// itself open (a USB stick in exFAT, a shared folder), there is nothing to protect here and the
/// update goes on as always: the portable copy runs from any folder.
fn staged_by_someone_else(fs: &dyn SwapFs, exe_dir: &Path, staged: &Path) -> bool {
    fs.closed_to_others(exe_dir)
        && !(fs.closed_to_others(staged)
            && EXECUTABLES
                .iter()
                .map(|name| staged.join(name))
                .all(|path| !fs.exists(&path) || fs.closed_to_others(&path)))
}

/// Moves the executables one by one, the main one last. An executable that is no longer in
/// `staged` was moved in by an earlier start.
fn swap(fs: &dyn SwapFs, exe_dir: &Path, staged: &Path) -> io::Result<()> {
    for name in EXECUTABLES {
        let (current, new) = (exe_dir.join(name), staged.join(name));
        if !fs.exists(&new) && fs.exists(&current) {
            continue;
        }
        if fs.exists(&current) {
            fs.rename(&current, &old_name(&current))?;
        }
        fs.rename(&new, &current)?;
    }
    Ok(())
}

/// Puts the old executables back, from what the folders hold. A new one that replaced nothing
/// stays: there is no old one to put back. Returns whether none is missing.
fn undo(fs: &dyn SwapFs, exe_dir: &Path, staged: &Path) -> bool {
    for name in EXECUTABLES {
        let (current, new) = (exe_dir.join(name), staged.join(name));
        if !fs.exists(&new)
            && fs.exists(&current)
            && fs.exists(&old_name(&current))
            && let Err(error) = fs.rename(&current, &new)
        {
            tracing::error!(%error, "no se pudo deshacer un cambio de ejecutable");
        }
    }
    restore_missing(fs, exe_dir)
}

/// Brings back from `.old` every executable that is missing. Returns whether all of them that
/// have a `.old` are in place.
fn restore_missing(fs: &dyn SwapFs, exe_dir: &Path) -> bool {
    let mut all = true;
    for name in EXECUTABLES {
        let current = exe_dir.join(name);
        let old = old_name(&current);
        if !fs.exists(&current)
            && fs.exists(&old)
            && let Err(error) = fs.rename(&old, &current)
        {
            tracing::error!(%error, "no se pudo restaurar un ejecutable");
            all = false;
        }
    }
    all
}

/// Start-up step of a portable copy: applies a staged update and, when the executables were
/// replaced, starts the new `Spacewise.exe` with the same arguments and ends this process. The
/// installed build does nothing here: it updates through its installer.
pub fn apply_at_start() {
    if crate::data_dir::process_is_installed() {
        return;
    }
    let Some(dir) = exe_dir() else { return };
    if let ApplyOutcome::Applied(version) = apply_staged(&SystemSwapFs, &dir) {
        let relaunch = std::process::Command::new(dir.join(APP_EXE))
            .args(std::env::args_os().skip(1))
            .spawn();
        match relaunch {
            Ok(_) => std::process::exit(0),
            // This process keeps running from the `.old` image; the next start is the new one.
            Err(error) => eprintln!("Spacewise {version}: {error}"),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use super::*;

    const DATA: &[u8] = b"spacewise portable zip test bytes";
    // Generated for these tests with a throwaway Ed25519 key in minisign format (prehashed, the
    // form `tauri signer sign` writes), base64 like the manifest and `tauri.conf.json` carry them.
    const PUBKEY_A: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDlERTJDMUZCOTJFQ0JDQkUKUldTK3ZPeVMrOEhpblU1Yno0SS9mdHFlMnRZbjhvcDVpYUVHbFhVS2o1MlF5RHhzM2crV1JuYWUK";
    const SIG_A: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTK3ZPeVMrOEhpbld4WlBqL2kvck1HdGh1dTdCNzNtRjJKYlRyU1J6NkhJZlc1UVY0WndTT2RzT2p5V0g1QjZKWDZ1K0hDYzJyNU5KbkNtbHAxbm54NGpsdnlGUmZkcmdrPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzY1NTAwMDAwCWZpbGU6U3BhY2V3aXNlLTAuMy4wLXBvcnRhYmxlLXg2NC56aXAKN2ovWlZDTTBSTEVaSHlxV1NHZUFRcThqZXlEbzEwQ2JJNWloSE1PQkxvck5zaHJRWjFEbjNQcUNkSkpHUmVkVlpodklhQzg3c0FiSG9YWURQaythQUE9PQo=";
    const SIG_A_OTHER_FILE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTK3ZPeVMrOEhpbld4WlBqL2kvck1HdGh1dTdCNzNtRjJKYlRyU1J6NkhJZlc1UVY0WndTT2RzT2p5V0g1QjZKWDZ1K0hDYzJyNU5KbkNtbHAxbm54NGpsdnlGUmZkcmdrPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzY1NTAwMDAwCWZpbGU6U3BhY2V3aXNlXzAuMy4wX3g2NC1zZXR1cC5leGUKQkpsOGtQdjlweU80cDBNVjd6bVF0c0J5MVpmM2ZYeVcwTzFmZ2hQMk0rY1NsYXlTZHZRMXJ5WGZXaWxyWmhkMnU1emRoeDVnZmxnSzBMRElaVnN1RGc9PQo=";
    const SIG_A_OLD_VERSION: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTK3ZPeVMrOEhpbld4WlBqL2kvck1HdGh1dTdCNzNtRjJKYlRyU1J6NkhJZlc1UVY0WndTT2RzT2p5V0g1QjZKWDZ1K0hDYzJyNU5KbkNtbHAxbm54NGpsdnlGUmZkcmdrPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzY1NTAwMDAwCWZpbGU6U3BhY2V3aXNlLTAuMy4wLXBvcnRhYmxlLXg2NC56aXAJdmVyc2lvbjowLjIuMQpranVCQzg5di9PSFVhdWhLWDkvbUcrNTE5MjVYTWhBbGxVY25PbmtkYWltV3ppN3pIZU5tbkpobkV6WlBXR05IdFh6UkZwNXlsVTNxdTdUeG1Wb2lDUT09Cg==";
    const SIG_B: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTWTRpc1FzaE80M3FzQ21xaWI1aC9DNTFhZVIrclFqajhsRGlFWElRREFUMWtodU5jeVpoZzRMUno2U2JQTzhBdTNOOVZpVjJNUXh1UC9RdFFHcXZ5VGlqR1cvQ0tKOEFzPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzY1NTAwMDAwCWZpbGU6U3BhY2V3aXNlLTAuMy4wLXBvcnRhYmxlLXg2NC56aXAKazVNU1pXL2t6R3J4cTdXOXh5dmF5cUNhUmplcDFVbk1uVlpWQXpEODE2UDdVSHpnTzlwMlJJbm1qUDFyS29ONlU1MFBWWVNrQUZEZGJHNnY3OEZjQnc9PQo=";
    const SIG_B_AS_A: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTK3ZPeVMrOEhpbmFzQ21xaWI1aC9DNTFhZVIrclFqajhsRGlFWElRREFUMWtodU5jeVpoZzRMUno2U2JQTzhBdTNOOVZpVjJNUXh1UC9RdFFHcXZ5VGlqR1cvQ0tKOEFzPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzY1NTAwMDAwCWZpbGU6U3BhY2V3aXNlLTAuMy4wLXBvcnRhYmxlLXg2NC56aXAKazVNU1pXL2t6R3J4cTdXOXh5dmF5cUNhUmplcDFVbk1uVlpWQXpEODE2UDdVSHpnTzlwMlJJbm1qUDFyS29ONlU1MFBWWVNrQUZEZGJHNnY3OEZjQnc9PQo=";

    // Signed with another throwaway key: a comment with `version:9.9.9` and no `file:`.
    const PUBKEY_C: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEFDOEU4OEIzRDAyNzY5OUEKUldTc2pvaXowQ2RwbW5laVZKTVJQWXJ6eU9uQmF4NmNlbUhrblUvRzJiVVcxWFVic2pEWmJUS1kK";
    const SIG_C_NO_FILE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTc2pvaXowQ2RwbWk1L3ZMRk9KYzB2eEI5bVRKNmlscHdJYzdaN21VQ2pvdjUrWHhFNklKY0FsMmY4bGJFS2tsZUNDQmIwNWkyTmFlcWtUMEY0d09kSkF6ZTJoU3U2TEFrPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzY1NTAwMDAwCXZlcnNpb246OS45LjkKNm1UTW5UK3kvU0JNVkhIYmw2MGdTTG1WdVdaMm5nQ3l0TTQyNEtTa013a3R5Qm03bUFXYW8xQjltd2JqdzlmUEJHOXNrclh2d096RUNyVFd4OVo0Q1E9PQo=";

    /// REQ-028 of the 0.8.1 review: the published signatures (`file:`, no `version:`) are accepted
    /// for the version they name; an older installer announced as a newer one is refused, and so
    /// is the signature of the zip or one that names no file.
    #[test]
    fn an_installer_must_be_signed_with_the_name_of_its_version() {
        let check = |sig, key, version| verify_installer(DATA, sig, key, version);
        assert_eq!(check(SIG_A_OTHER_FILE, PUBKEY_A, "0.3.0"), Ok(()));
        for (sig, key, version) in [
            (SIG_A_OTHER_FILE, PUBKEY_A, "9.9.9"),
            (SIG_A, PUBKEY_A, "0.3.0"),
            (SIG_C_NO_FILE, PUBKEY_C, "9.9.9"),
        ] {
            assert_eq!(
                check(sig, key, version),
                Err(PortableUpdateError::WrongPackage),
                "{version}"
            );
        }
        assert!(matches!(
            verify_installer(b"other bytes", SIG_A_OTHER_FILE, PUBKEY_A, "0.3.0"),
            Err(PortableUpdateError::BadSignature(_))
        ));
    }

    /// REQ-101: a valid signature of this zip is accepted.
    #[test]
    fn req101_valid_signature_is_accepted() {
        assert_eq!(verify_package(DATA, SIG_A, PUBKEY_A, "0.3.0"), Ok(()));
    }

    /// REQ-101: one changed byte breaks the signature.
    #[test]
    fn req101_tampered_package_is_refused() {
        let mut tampered = DATA.to_vec();
        tampered[0] ^= 1;
        assert!(matches!(
            verify_package(&tampered, SIG_A, PUBKEY_A, "0.3.0"),
            Err(PortableUpdateError::BadSignature(_))
        ));
    }

    /// REQ-101: a signature made with another key is refused, also when it claims the key id.
    #[test]
    fn req101_another_key_is_refused() {
        for sig in [SIG_B, SIG_B_AS_A] {
            assert!(matches!(
                verify_package(DATA, sig, PUBKEY_A, "0.3.0"),
                Err(PortableUpdateError::BadSignature(_))
            ));
        }
        assert_eq!(
            verify_package(DATA, SIG_A, "not base64!", "0.3.0"),
            Err(PortableUpdateError::BadKey)
        );
    }

    /// F8-8: a valid signature of another artifact or version is not this package.
    #[test]
    fn req101_signature_of_another_artifact_is_refused() {
        assert_eq!(
            verify_package(DATA, SIG_A_OTHER_FILE, PUBKEY_A, "0.3.0"),
            Err(PortableUpdateError::WrongPackage)
        );
        assert_eq!(
            verify_package(DATA, SIG_A_OLD_VERSION, PUBKEY_A, "0.3.0"),
            Err(PortableUpdateError::WrongPackage)
        );
        assert_eq!(
            verify_package(DATA, SIG_A, PUBKEY_A, "0.3.1"),
            Err(PortableUpdateError::WrongPackage)
        );
    }

    #[test]
    fn the_embedded_key_is_the_one_of_the_config() {
        let key = embedded_pubkey().expect("pubkey in tauri.conf.json");
        let text = decode_text(&key).expect("base64");
        assert!(PublicKey::decode(&text).is_ok());
    }

    #[test]
    fn the_portable_entry_of_the_manifest() {
        let raw = serde_json::json!({
            "version": "0.3.0",
            "portable": { "windows-x86_64": { "url": "https://github.com/x.zip", "signature": "s" } }
        });
        assert_eq!(
            portable_package(&raw),
            Some(("https://github.com/x.zip".to_owned(), "s".to_owned()))
        );
        let elsewhere = serde_json::json!({
            "portable": { "windows-x86_64": { "url": "https://example.com/x.zip", "signature": "s" } }
        });
        assert_eq!(portable_package(&elsewhere), None);
        assert_eq!(
            portable_package(&serde_json::json!({ "version": "0.3.0" })),
            None
        );
    }

    fn zip_with(names: &[&str]) -> Vec<u8> {
        let mut out = io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut out);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            for name in names {
                writer.start_file(*name, options).unwrap();
                std::io::Write::write_all(&mut writer, name.as_bytes()).unwrap();
            }
            writer.finish().unwrap();
        }
        out.into_inner()
    }

    #[test]
    fn staging_takes_only_the_executables() {
        let dir = tempfile::tempdir().unwrap();
        let zip = zip_with(&[
            "LEEME.txt",
            "Spacewise.exe",
            "spacewise-cli.exe",
            "spacewise-helper.exe",
            "LICENSE",
        ]);
        stage(&zip, dir.path(), "0.3.0").unwrap();
        let update = dir.path().join(UPDATE_DIR);
        assert_eq!(
            std::fs::read(update.join("Spacewise.exe")).unwrap(),
            b"Spacewise.exe"
        );
        assert_eq!(
            std::fs::read_to_string(update.join(READY_FILE)).unwrap(),
            "0.3.0"
        );
        assert!(!update.join("LEEME.txt").exists());
        // Nothing next to the executables changed.
        assert!(!dir.path().join("Spacewise.exe").exists());
        assert_eq!(
            std::fs::read(update.join("spacewise-helper.exe")).unwrap(),
            b"spacewise-helper.exe"
        );
        // A zip without the helper is refused and leaves no `update\`.
        let short = zip_with(&["Spacewise.exe", "spacewise-cli.exe"]);
        assert!(matches!(
            stage(&short, dir.path(), "0.3.0"),
            Err(PortableUpdateError::BadPackage(_))
        ));
        assert!(!update.exists());
    }

    /// A file system in memory whose `fail_on`-th rename fails.
    #[derive(Default)]
    struct MemFs {
        files: RefCell<BTreeMap<PathBuf, String>>,
        renames: RefCell<u32>,
        fail_on: Option<u32>,
        /// Paths that other accounts can write; everything else is closed.
        open: Vec<PathBuf>,
        /// The process dies right after this rename (a panic the test catches).
        dies_after: Option<u32>,
    }

    impl MemFs {
        fn with(files: &[(&str, &str)], fail_on: Option<u32>) -> Self {
            Self {
                files: RefCell::new(
                    files
                        .iter()
                        .map(|(p, c)| (PathBuf::from(p), (*c).to_owned()))
                        .collect(),
                ),
                renames: RefCell::new(0),
                fail_on,
                open: Vec::new(),
                dies_after: None,
            }
        }
        fn open_to_others(mut self, paths: &[&str]) -> Self {
            self.open = paths.iter().map(PathBuf::from).collect();
            self
        }
        fn get(&self, p: &str) -> Option<String> {
            self.files.borrow().get(Path::new(p)).cloned()
        }
    }

    impl SwapFs for MemFs {
        fn exists(&self, path: &Path) -> bool {
            self.files
                .borrow()
                .keys()
                .any(|k| k == path || k.starts_with(path))
        }
        fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
            *self.renames.borrow_mut() += 1;
            if Some(*self.renames.borrow()) == self.fail_on {
                return Err(io::Error::other("simulated failure"));
            }
            let content = self
                .files
                .borrow_mut()
                .remove(from)
                .ok_or_else(|| io::Error::other("missing"))?;
            self.files.borrow_mut().insert(to.to_path_buf(), content);
            assert!(
                Some(*self.renames.borrow()) != self.dies_after,
                "the process dies here"
            );
            Ok(())
        }
        fn remove_file(&self, path: &Path) -> io::Result<()> {
            self.files.borrow_mut().remove(path);
            Ok(())
        }
        fn remove_dir_all(&self, path: &Path) -> io::Result<()> {
            self.files.borrow_mut().retain(|k, _| !k.starts_with(path));
            Ok(())
        }
        fn read_to_string(&self, path: &Path) -> Option<String> {
            self.files.borrow().get(path).cloned()
        }
        fn closed_to_others(&self, path: &Path) -> bool {
            !self.open.iter().any(|open| open == path)
        }
    }

    const STAGED: [(&str, &str); 7] = [
        (r"P\Spacewise.exe", "old app"),
        (r"P\spacewise-cli.exe", "old cli"),
        (r"P\spacewise-helper.exe", "old helper"),
        (r"P\update\Spacewise.exe", "new app"),
        (r"P\update\spacewise-cli.exe", "new cli"),
        (r"P\update\spacewise-helper.exe", "new helper"),
        (r"P\update\ready", "0.3.0"),
    ];

    /// REQ-101: the staged executables replace the old ones and `update\` goes away.
    #[test]
    fn req101_swap_applies_and_removes_the_folder() {
        let fs = MemFs::with(&STAGED, None);
        assert_eq!(
            apply_staged(&fs, Path::new("P")),
            ApplyOutcome::Applied("0.3.0".to_owned())
        );
        assert_eq!(fs.get(r"P\Spacewise.exe").as_deref(), Some("new app"));
        assert_eq!(fs.get(r"P\spacewise-cli.exe").as_deref(), Some("new cli"));
        assert_eq!(
            fs.get(r"P\spacewise-helper.exe").as_deref(),
            Some("new helper")
        );
        assert_eq!(fs.get(r"P\Spacewise.exe.old").as_deref(), Some("old app"));
        assert_eq!(
            fs.get(r"P\spacewise-helper.exe.old").as_deref(),
            Some("old helper")
        );
        assert!(!fs.exists(Path::new(r"P\update")));
    }

    /// A copy that has no helper yet (one made by a version that did not carry it) gets it.
    #[test]
    fn a_copy_without_the_helper_gets_it() {
        let files: Vec<(&str, &str)> = STAGED
            .iter()
            .copied()
            .filter(|(path, _)| *path != r"P\spacewise-helper.exe")
            .collect();
        let fs = MemFs::with(&files, None);
        assert_eq!(
            apply_staged(&fs, Path::new("P")),
            ApplyOutcome::Applied("0.3.0".to_owned())
        );
        assert_eq!(
            fs.get(r"P\spacewise-helper.exe").as_deref(),
            Some("new helper")
        );
    }

    /// In a folder closed to other accounts, an `update\` that others can write is dropped, and
    /// so is one with a single executable they can write. In an open folder (exFAT, a shared
    /// one) the update is applied as always.
    #[test]
    fn a_staged_update_others_can_write_is_dropped_in_a_closed_folder() {
        for open in [r"P\update", r"P\update\spacewise-helper.exe"] {
            let fs = MemFs::with(&STAGED, None).open_to_others(&[open]);
            assert_eq!(
                apply_staged(&fs, Path::new("P")),
                ApplyOutcome::Discarded,
                "{open}"
            );
            assert_eq!(fs.get(r"P\Spacewise.exe").as_deref(), Some("old app"));
            assert_eq!(
                fs.get(r"P\spacewise-helper.exe").as_deref(),
                Some("old helper")
            );
            assert!(!fs.exists(Path::new(r"P\update")));
        }
        let everywhere = MemFs::with(&STAGED, None).open_to_others(&["P", r"P\update"]);
        assert_eq!(
            apply_staged(&everywhere, Path::new("P")),
            ApplyOutcome::Applied("0.3.0".to_owned())
        );
    }

    /// The three executables, or `None` for a missing one.
    fn installed(fs: &MemFs) -> [Option<String>; 3] {
        [
            fs.get(r"P\Spacewise.exe"),
            fs.get(r"P\spacewise-cli.exe"),
            fs.get(r"P\spacewise-helper.exe"),
        ]
    }

    fn version(prefix: &str) -> [Option<String>; 3] {
        ["app", "cli", "helper"].map(|name| Some(format!("{prefix} {name}")))
    }

    /// Runs a start that dies right after rename `at`, and leaves the files as they were then.
    fn die_after(fs: &mut MemFs, at: u32) -> bool {
        *fs.renames.borrow_mut() = 0;
        fs.fail_on = None;
        fs.dies_after = Some(at);
        let died = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            apply_staged(fs, Path::new("P"))
        }))
        .is_err();
        fs.dies_after = None;
        *fs.renames.borrow_mut() = 0;
        died
    }

    /// REQ-033 of the 0.8.1 review: whatever the rename after which the process dies, the next
    /// start leaves the three executables of one version and no `update\`.
    #[test]
    fn a_swap_cut_after_any_rename_is_finished_by_the_next_start() {
        let mut at = 0;
        loop {
            at += 1;
            let mut fs = MemFs::with(&STAGED, None);
            if !die_after(&mut fs, at) {
                break;
            }
            let app_was_new = fs.get(r"P\Spacewise.exe").as_deref() == Some("new app");
            let outcome = apply_staged(&fs, Path::new("P"));
            assert_eq!(installed(&fs), version("new"), "{at}");
            assert!(!fs.exists(Path::new(r"P\update")), "{at}");
            // Started again only when this process is not the new one yet: never in a loop.
            let expected = if app_was_new {
                ApplyOutcome::Nothing
            } else {
                ApplyOutcome::Applied("0.3.0".to_owned())
            };
            assert_eq!(outcome, expected, "{at}");
            assert_eq!(
                apply_staged(&fs, Path::new("P")),
                ApplyOutcome::Nothing,
                "{at}"
            );
        }
        assert!(at > 6, "only {at} renames were tried");
    }

    /// The main executable goes last: until the very end the old one is still there to start.
    #[test]
    fn the_main_executable_is_the_last_one_swapped() {
        for at in 1..=5 {
            let mut fs = MemFs::with(&STAGED, None);
            assert!(die_after(&mut fs, at));
            assert_eq!(
                fs.get(r"P\Spacewise.exe").as_deref(),
                Some("old app"),
                "{at}"
            );
        }
    }

    /// A cut swap that cannot be finished either is undone: the three old executables are back.
    #[test]
    fn a_cut_swap_that_fails_again_is_undone() {
        for at in 1..=6 {
            for fail_on in 1..=6 {
                let mut fs = MemFs::with(&STAGED, None);
                assert!(die_after(&mut fs, at));
                fs.fail_on = Some(fail_on);
                let outcome = apply_staged(&fs, Path::new("P"));
                let expected = match outcome {
                    ApplyOutcome::Applied(_) => version("new"),
                    ApplyOutcome::RolledBack(_) => version("old"),
                    other => panic!("{at}/{fail_on}: {other:?}"),
                };
                assert_eq!(installed(&fs), expected, "{at}/{fail_on}");
                assert!(!fs.exists(Path::new(r"P\update")), "{at}/{fail_on}");
            }
        }
    }

    /// 0.8.1 moved the three old executables out first and the new main one in first: a cut
    /// there started the new app without the others, and dropped them with `update\`.
    #[test]
    fn a_swap_cut_by_an_earlier_version_is_finished_too() {
        let fs = MemFs::with(
            &[
                (r"P\Spacewise.exe", "new app"),
                (r"P\Spacewise.exe.old", "old app"),
                (r"P\spacewise-cli.exe.old", "old cli"),
                (r"P\spacewise-helper.exe.old", "old helper"),
                (r"P\update\spacewise-cli.exe", "new cli"),
                (r"P\update\spacewise-helper.exe", "new helper"),
                (r"P\update\ready", "0.3.0"),
            ],
            None,
        );
        assert_eq!(apply_staged(&fs, Path::new("P")), ApplyOutcome::Nothing);
        assert_eq!(installed(&fs), version("new"));
        assert!(!fs.exists(Path::new(r"P\update")));
    }

    /// REQ-101: a failure at any step of the swap leaves the old executables in place.
    #[test]
    fn req101_swap_failure_keeps_the_old_executables() {
        // Renames: the mark of the start, then out and in for each executable.
        for fail_on in 1..=7 {
            let fs = MemFs::with(&STAGED, Some(fail_on));
            let outcome = apply_staged(&fs, Path::new("P"));
            assert!(
                matches!(outcome, ApplyOutcome::RolledBack(_)),
                "{fail_on}: {outcome:?}"
            );
            assert_eq!(
                fs.get(r"P\Spacewise.exe").as_deref(),
                Some("old app"),
                "{fail_on}"
            );
            assert_eq!(
                fs.get(r"P\spacewise-cli.exe").as_deref(),
                Some("old cli"),
                "{fail_on}"
            );
            assert_eq!(
                fs.get(r"P\spacewise-helper.exe").as_deref(),
                Some("old helper"),
                "{fail_on}"
            );
            assert!(!fs.exists(Path::new(r"P\update")));
        }
    }

    #[test]
    fn an_incomplete_update_is_dropped() {
        let fs = MemFs::with(&STAGED[..6], None);
        assert_eq!(apply_staged(&fs, Path::new("P")), ApplyOutcome::Discarded);
        assert_eq!(fs.get(r"P\Spacewise.exe").as_deref(), Some("old app"));
        assert!(!fs.exists(Path::new(r"P\update")));
        let none = MemFs::with(&STAGED[..3], None);
        assert_eq!(apply_staged(&none, Path::new("P")), ApplyOutcome::Nothing);
    }
}
