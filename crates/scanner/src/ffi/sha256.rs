//! SHA-256 through CNG (`bcrypt.dll`), for the trailer of the saved scan (REQ-082, REQ-085).
//! Declared by hand, like the rest of `ffi`. Uses the SHA-256 pseudo-handle (Windows 10+), so no
//! algorithm provider has to be opened and the hash object is allocated by the system.

use std::io;

/// `BCRYPT_SHA256_ALG_HANDLE`.
const BCRYPT_SHA256_ALG_HANDLE: isize = 0x41;
/// Length of a SHA-256 digest.
pub const DIGEST_LEN: usize = 32;

#[link(name = "bcrypt")]
unsafe extern "system" {
    fn BCryptCreateHash(
        alg: isize,
        hash: *mut isize,
        object: *mut u8,
        object_len: u32,
        secret: *const u8,
        secret_len: u32,
        flags: u32,
    ) -> i32;
    fn BCryptHashData(hash: isize, input: *const u8, len: u32, flags: u32) -> i32;
    fn BCryptFinishHash(hash: isize, out: *mut u8, len: u32, flags: u32) -> i32;
    fn BCryptDestroyHash(hash: isize) -> i32;
}

fn status(code: i32, what: &str) -> io::Result<()> {
    if code >= 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!("{what}: NTSTATUS 0x{code:08X}")))
    }
}

/// A running SHA-256.
pub struct Sha256 {
    handle: isize,
}

impl Sha256 {
    /// # Errors
    /// The NTSTATUS when CNG cannot create the hash.
    pub fn new() -> io::Result<Self> {
        let mut handle: isize = 0;
        // SAFETY: `handle` is live and writable; a null hash object (length 0) lets the system
        // allocate it, which the pseudo-handle allows; no secret.
        let code = unsafe {
            BCryptCreateHash(
                BCRYPT_SHA256_ALG_HANDLE,
                std::ptr::addr_of_mut!(handle),
                std::ptr::null_mut(),
                0,
                std::ptr::null(),
                0,
                0,
            )
        };
        status(code, "BCryptCreateHash")?;
        Ok(Self { handle })
    }

    /// Adds `data` to the hash.
    ///
    /// # Errors
    /// The NTSTATUS when CNG fails.
    pub fn update(&mut self, data: &[u8]) -> io::Result<()> {
        for chunk in data.chunks(u32::MAX as usize) {
            // `chunks(u32::MAX)` keeps each length within `u32`.
            #[allow(clippy::cast_possible_truncation)]
            let len = chunk.len() as u32;
            // SAFETY: `self.handle` is a live hash; `chunk` is a live buffer of `len` bytes.
            let code = unsafe { BCryptHashData(self.handle, chunk.as_ptr(), len, 0) };
            status(code, "BCryptHashData")?;
        }
        Ok(())
    }

    /// The digest of everything added so far; the hash cannot be used afterwards.
    ///
    /// # Errors
    /// The NTSTATUS when CNG fails.
    pub fn finish(self) -> io::Result<[u8; DIGEST_LEN]> {
        let mut out = [0u8; DIGEST_LEN];
        // SAFETY: `self.handle` is a live hash; `out` is a live 32-byte buffer, the digest size.
        let code = unsafe { BCryptFinishHash(self.handle, out.as_mut_ptr(), DIGEST_LEN as u32, 0) };
        status(code, "BCryptFinishHash")?;
        Ok(out)
    }
}

impl Drop for Sha256 {
    fn drop(&mut self) {
        // SAFETY: `self.handle` is a hash owned by this value and destroyed exactly once, here.
        unsafe { BCryptDestroyHash(self.handle) };
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_digest_of_abc_is_the_standard_one() {
        let mut h = Sha256::new().unwrap();
        h.update(b"ab").unwrap();
        h.update(b"c").unwrap();
        let hex: String = h
            .finish()
            .unwrap()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            hex,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
