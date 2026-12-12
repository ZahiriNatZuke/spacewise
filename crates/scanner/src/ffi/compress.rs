//! Windows Compression API (`cabinet.dll`, buffer mode) and the two kernel32 calls the saved scan
//! needs to replace its file atomically. Declared by hand, like the rest of `ffi`, so the crate
//! needs no binding crate (REQ-082).
//!
//! Buffer mode (no `COMPRESS_RAW`) stores the uncompressed size inside each compressed block, so
//! `Decompress` refuses a block whose size does not fit the buffer it is given: the caller sizes
//! that buffer from the declared length and never trusts the block itself.

use std::ffi::c_void;
use std::io;
use std::path::Path;

/// `COMPRESS_ALGORITHM_XPRESS_HUFF`.
const COMPRESS_ALGORITHM_XPRESS_HUFF: u32 = 4;
/// `ERROR_INSUFFICIENT_BUFFER`.
const ERROR_INSUFFICIENT_BUFFER: i32 = 122;
/// `MOVEFILE_REPLACE_EXISTING`.
const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
/// `MOVEFILE_WRITE_THROUGH`.
const MOVEFILE_WRITE_THROUGH: u32 = 0x8;

#[link(name = "cabinet")]
unsafe extern "system" {
    fn CreateCompressor(algorithm: u32, routines: *const c_void, handle: *mut isize) -> i32;
    fn Compress(
        handle: isize,
        data: *const c_void,
        data_len: usize,
        out: *mut c_void,
        out_len: usize,
        written: *mut usize,
    ) -> i32;
    fn CloseCompressor(handle: isize) -> i32;
    fn CreateDecompressor(algorithm: u32, routines: *const c_void, handle: *mut isize) -> i32;
    fn Decompress(
        handle: isize,
        data: *const c_void,
        data_len: usize,
        out: *mut c_void,
        out_len: usize,
        written: *mut usize,
    ) -> i32;
    fn CloseDecompressor(handle: isize) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
}

/// An XPRESS Huffman compressor (one per saved file).
pub struct Compressor(isize);

impl Compressor {
    /// # Errors
    /// The OS error when the compressor cannot be created.
    pub fn new() -> io::Result<Self> {
        let mut handle: isize = 0;
        // SAFETY: `handle` is a live writable value for the whole call; no allocation routines.
        let ok = unsafe {
            CreateCompressor(
                COMPRESS_ALGORITHM_XPRESS_HUFF,
                std::ptr::null(),
                std::ptr::addr_of_mut!(handle),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(handle))
    }

    /// Compresses `data` into `out` (cleared first) and returns the compressed length.
    ///
    /// # Errors
    /// The OS error when compression fails.
    pub fn compress(&self, data: &[u8], out: &mut Vec<u8>) -> io::Result<usize> {
        let mut capacity = data.len() + data.len() / 16 + 1024;
        for _ in 0..2 {
            out.clear();
            out.resize(capacity, 0);
            let mut written: usize = 0;
            // SAFETY: `self.0` is a live compressor; `data` and `out` are live buffers of the
            // lengths passed; `written` is a live writable value.
            let ok = unsafe {
                Compress(
                    self.0,
                    data.as_ptr().cast(),
                    data.len(),
                    out.as_mut_ptr().cast(),
                    out.len(),
                    std::ptr::addr_of_mut!(written),
                )
            };
            if ok != 0 {
                out.truncate(written);
                return Ok(written);
            }
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER) || written <= capacity {
                return Err(error);
            }
            capacity = written;
        }
        Err(io::Error::other("compression buffer kept growing"))
    }
}

impl Drop for Compressor {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a compressor owned by this value and closed exactly once, here.
        unsafe { CloseCompressor(self.0) };
    }
}

/// An XPRESS Huffman decompressor (one per loaded file).
pub struct Decompressor(isize);

impl Decompressor {
    /// # Errors
    /// The OS error when the decompressor cannot be created.
    pub fn new() -> io::Result<Self> {
        let mut handle: isize = 0;
        // SAFETY: `handle` is a live writable value for the whole call; no allocation routines.
        let ok = unsafe {
            CreateDecompressor(
                COMPRESS_ALGORITHM_XPRESS_HUFF,
                std::ptr::null(),
                std::ptr::addr_of_mut!(handle),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(handle))
    }

    /// Decompresses `data` into `out`, which must be exactly as long as the declared result;
    /// returns how many bytes were written (the caller checks it equals `out.len()`).
    ///
    /// # Errors
    /// `InvalidData` when the block is malformed or does not fit `out`.
    pub fn decompress(&self, data: &[u8], out: &mut [u8]) -> io::Result<usize> {
        let mut written: usize = 0;
        // SAFETY: `self.0` is a live decompressor; `data` and `out` are live buffers of the
        // lengths passed (the API never writes past `out.len()`); `written` is live and writable.
        let ok = unsafe {
            Decompress(
                self.0,
                data.as_ptr().cast(),
                data.len(),
                out.as_mut_ptr().cast(),
                out.len(),
                std::ptr::addr_of_mut!(written),
            )
        };
        if ok == 0 {
            let os = io::Error::last_os_error();
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("compressed block rejected: {os}"),
            ));
        }
        Ok(written)
    }
}

impl Drop for Decompressor {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a decompressor owned by this value and closed exactly once, here.
        unsafe { CloseDecompressor(self.0) };
    }
}

fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// Moves `from` over `to`, replacing it, and returns only once the move is on disk
/// (`MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH`).
///
/// # Errors
/// The OS error; `to` is untouched when the move fails.
pub fn replace_file(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (wide(from), wide(to));
    // SAFETY: both are live NUL-terminated UTF-16 buffers for the whole call.
    let ok = unsafe {
        MoveFileExW(
            from.as_ptr(),
            to.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_block_round_trips_and_a_bad_one_is_refused() {
        let data: Vec<u8> = (0..200_000u32)
            .flat_map(|i| (i % 97).to_le_bytes())
            .collect();
        let c = Compressor::new().unwrap();
        let mut packed = Vec::new();
        let n = c.compress(&data, &mut packed).unwrap();
        assert!(n < data.len());
        let d = Decompressor::new().unwrap();
        let mut out = vec![0u8; data.len()];
        assert_eq!(d.decompress(&packed, &mut out).unwrap(), data.len());
        assert_eq!(out, data);
        // A buffer shorter than the declared size and garbage are both refused.
        let mut short = vec![0u8; data.len() - 1];
        assert!(d.decompress(&packed, &mut short).is_err());
        let garbage = vec![0xA5u8; 64];
        assert!(d.decompress(&garbage, &mut out).is_err());
    }
}
