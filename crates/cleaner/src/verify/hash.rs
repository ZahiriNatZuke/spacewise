//! SHA-256 with CNG (REQ-073, REQ-074): no hashing crate. Files are read through the handle the
//! verifier holds (opened without write or delete sharing), so the bytes hashed are the bytes
//! the child will read.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};

/// A SHA-256 digest.
pub type Digest = [u8; 32];

#[cfg(windows)]
type Hasher = crate::ffi::cng::Sha256;

#[cfg(not(windows))]
struct Hasher;

#[cfg(not(windows))]
impl Hasher {
    fn new() -> io::Result<Self> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "CNG is Windows-only",
        ))
    }
    fn update(&mut self, _d: &[u8]) -> io::Result<()> {
        Ok(())
    }
    fn finish(self) -> io::Result<Digest> {
        Ok([0; 32])
    }
}

/// SHA-256 of `bytes`.
///
/// # Errors
/// CNG failure.
pub fn sha256_bytes(bytes: &[u8]) -> io::Result<Digest> {
    let mut h = Hasher::new()?;
    h.update(bytes)?;
    h.finish()
}

/// SHA-256 of everything `reader` yields.
///
/// # Errors
/// Read or CNG failure.
pub fn sha256_reader(reader: &mut impl Read) -> io::Result<Digest> {
    let mut h = Hasher::new()?;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n])?;
    }
    h.finish()
}

/// SHA-256 of the whole open `file`, from its first byte (the position is reset).
///
/// # Errors
/// Read or CNG failure.
pub fn sha256_file(file: &File) -> io::Result<Digest> {
    let mut f = file;
    f.seek(SeekFrom::Start(0))?;
    let d = sha256_reader(&mut f);
    f.seek(SeekFrom::Start(0))?;
    d
}

/// Lowercase hex.
#[must_use]
pub fn hex(d: &Digest) -> String {
    use std::fmt::Write as _;
    let mut s = String::with_capacity(64);
    for b in d {
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// Parses 64 hex digits (any case).
#[must_use]
pub fn parse_hex(s: &str) -> Option<Digest> {
    let s = s.as_bytes();
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, pair) in s.chunks(2).enumerate() {
        let hi = char::from(pair[0]).to_digit(16)?;
        let lo = char::from(pair[1]).to_digit(16)?;
        out[i] = u8::try_from(hi * 16 + lo).ok()?;
    }
    Some(out)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn cng_sha256_matches_the_known_vectors() {
        assert_eq!(
            hex(&sha256_bytes(b"").unwrap_or_default()),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(&sha256_bytes(b"abc").unwrap_or_default()),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let big = vec![b'a'; 1_000_000];
        assert_eq!(
            hex(&sha256_reader(&mut big.as_slice()).unwrap_or_default()),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn hex_round_trips() {
        let d = [0xabu8; 32];
        assert_eq!(parse_hex(&hex(&d)), Some(d));
        assert_eq!(parse_hex("zz"), None);
    }
}
