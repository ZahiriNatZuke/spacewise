//! Crash reports (REQ-012, REQ-013): a closed report, written locally when something fatal
//! happens, shown in full, and sent only with the person's permission.

pub mod model;
pub mod service;

pub use service::{Recorder, Reports, install_panic_hook};
