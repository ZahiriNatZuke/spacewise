//! SHA-256 with CNG (`BCryptCreateHash`/`BCryptHashData`/`BCryptFinishHash`), so no hashing
//! crate is needed (T40).

#![cfg(windows)]

use std::io;

use windows::Win32::Security::Cryptography::{
    BCRYPT_ALG_HANDLE, BCRYPT_HASH_HANDLE, BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS,
    BCRYPT_SHA256_ALGORITHM, BCryptCloseAlgorithmProvider, BCryptCreateHash, BCryptDestroyHash,
    BCryptFinishHash, BCryptHashData, BCryptOpenAlgorithmProvider,
};
use windows::core::PCWSTR;

fn check(status: windows::Win32::Foundation::NTSTATUS, what: &str) -> io::Result<()> {
    if status.0 >= 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{what} failed: 0x{:08X}",
            status.0
        )))
    }
}

/// Streaming SHA-256.
pub struct Sha256 {
    alg: BCRYPT_ALG_HANDLE,
    hash: BCRYPT_HASH_HANDLE,
}

// SAFETY-relevant note: the handles are owned exclusively by this value and CNG hash objects
// may be used from any thread (not concurrently), which `&mut self` guarantees.
unsafe impl Send for Sha256 {}

impl Sha256 {
    /// Opens the SHA-256 provider and a hash object.
    ///
    /// # Errors
    /// CNG failure.
    pub fn new() -> io::Result<Self> {
        let mut alg = BCRYPT_ALG_HANDLE::default();
        // SAFETY: `alg` is a valid out pointer; the algorithm id is a static wide string.
        let st = unsafe {
            BCryptOpenAlgorithmProvider(
                &mut alg,
                BCRYPT_SHA256_ALGORITHM,
                PCWSTR::null(),
                BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
            )
        };
        check(st, "BCryptOpenAlgorithmProvider")?;
        let mut me = Self {
            alg,
            hash: BCRYPT_HASH_HANDLE::default(),
        };
        // SAFETY: `alg` is open; with no hash-object buffer CNG allocates it (Windows 7+).
        let st = unsafe { BCryptCreateHash(me.alg, &mut me.hash, None, None, 0) };
        check(st, "BCryptCreateHash")?;
        Ok(me)
    }

    /// Adds `data`.
    ///
    /// # Errors
    /// CNG failure.
    pub fn update(&mut self, data: &[u8]) -> io::Result<()> {
        for chunk in data.chunks(1 << 30) {
            // SAFETY: `hash` is a live hash object; `chunk` is a valid slice under 4 GiB.
            let st = unsafe { BCryptHashData(self.hash, chunk, 0) };
            check(st, "BCryptHashData")?;
        }
        Ok(())
    }

    /// Final digest.
    ///
    /// # Errors
    /// CNG failure.
    pub fn finish(self) -> io::Result<[u8; 32]> {
        let mut out = [0u8; 32];
        // SAFETY: `hash` is live and `out` has exactly the SHA-256 digest length.
        let st = unsafe { BCryptFinishHash(self.hash, &mut out, 0) };
        check(st, "BCryptFinishHash")?;
        Ok(out)
    }
}

impl Drop for Sha256 {
    fn drop(&mut self) {
        if !self.hash.is_invalid() {
            // SAFETY: the hash object is owned by `self` and destroyed once.
            let _ = unsafe { BCryptDestroyHash(self.hash) };
        }
        if !self.alg.is_invalid() {
            // SAFETY: the provider is owned by `self` and closed once.
            let _ = unsafe { BCryptCloseAlgorithmProvider(self.alg, 0) };
        }
    }
}
