//! The library half of the `bigjson` program: command line, HTTP and WebSocket
//! server, file browsing, preferences and the embedded UI.
//!
//! `main.rs` calls into this library. Tests use it to start a server in the
//! test process.

pub mod assets;
pub mod browse;
pub mod cli;
mod export;
pub mod failure;
pub mod files;
pub mod folders;
mod pipe;
pub mod prefs;
pub mod protocol;
mod saved_sessions;
pub mod server;
pub mod session;
mod sources;
mod stages;

#[doc(hidden)]
pub use export::command::run_export_with;
pub use export::command::{refuse_words, run_export};
