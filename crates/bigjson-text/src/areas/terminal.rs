// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: Nothing is piped into bigjson. For example: kubectl logs my-pod | bigjson --from-pipe
pub static NOTHING_PIPED: Text = Text::fixed("Nothing is piped into bigjson. For example: kubectl logs my-pod | bigjson --from-pipe");

/// help: Use this port
pub static PORT: Text = Text::fixed("Use this port");

/// error: Port {port:plain} is in use. Choose another with --port.
pub fn port_in_use(port: u64) -> Text { Text::made(format!("Port {port} is in use. Choose another with --port.")) }
