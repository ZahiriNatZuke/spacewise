//! IPC bridge between the UI and the crates (T20): read-only commands, settings, local data and
//! the cleanup commands.

pub mod app;
pub mod clean;
pub mod commands;
pub mod elevated;
pub mod error;
pub mod guard;
pub mod open;
pub mod read;
pub mod scan;
pub mod validate;
pub mod zones;

#[cfg(test)]
mod tests;
