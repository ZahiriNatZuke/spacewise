//! IPC bridge between the UI and the crates (T20, early part: read-only commands, settings and
//! local data).

pub mod app;
pub mod commands;
pub mod error;
pub mod guard;
pub mod read;
pub mod scan;
pub mod validate;

#[cfg(test)]
mod tests;
