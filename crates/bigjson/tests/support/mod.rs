//! What the tests of the server share.
//!
//! Each test file is a program of its own and uses only a part of this.
#![allow(dead_code)]

pub mod examples;
pub mod http;
pub mod indexes;
pub mod page;
pub mod program;
pub mod server;
pub mod session;
pub mod tab;

use std::time::Duration;

/// Longer than anything here takes on a slow machine. A test that waits for
/// something that never comes fails then, instead of hanging.
pub const PATIENCE: Duration = Duration::from_secs(20);
