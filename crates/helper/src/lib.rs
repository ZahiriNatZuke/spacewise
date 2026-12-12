//! The elevated helper (REQ-092, REQ-093, REQ-094) and the side of the app that talks to it.
//!
//! The app never runs with admin. When the user asks for something that needs it, the app
//! creates a pipe ([`launch`]), starts `spacewise-helper.exe` with a visible UAC prompt and sends
//! it orders of a closed, typed protocol ([`protocol`]): a rule id or a drive letter, never a
//! path, a command or an argument. The helper ([`serve`]) works out everything else from what is
//! compiled into it, and leaves when it is told to, when the pipe breaks or after 60 seconds
//! without orders. There is no service and no elevated task.

pub mod client;
pub mod ffi;
pub mod launch;
pub mod protocol;
pub mod rules;
pub mod serve;
