//! Spacewise testkit crate: synthetic NTFS trees, sandbox guard and simulated environment.
//!
//! Everything here operates strictly inside a `TempDir`; nothing touches the real user profile.

#![deny(unsafe_code)]

pub mod env;
mod ffi;
pub mod sandbox;
pub mod tree;

pub use ffi::process_handle_count;
