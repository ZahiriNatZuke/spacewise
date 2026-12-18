//! IPC bridge between the UI and the crates (T20): read-only commands, settings, local data and
//! the cleanup commands.

pub mod about;
pub mod app;
pub mod clean;
pub mod cleaned;
pub mod cloud;
pub mod commands;
pub mod crash;
pub mod elevated;
pub mod error;
pub mod guard;
pub mod history;
pub mod manual;
pub mod open;
pub mod oplog;
pub mod plan_files;
pub mod read;
pub mod saved;
pub mod scan;
pub mod validate;
pub mod zones;

#[cfg(test)]
mod tests;
