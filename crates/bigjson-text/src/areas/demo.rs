// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: The demo server failed on `{op}`: {error:system}
pub fn failed_on(error: impl Display, op: impl Display) -> Text { Text::made(format!("The demo server failed on `{op}`: {error}")) }

/// error: The demo server keeps no copies.
pub static NO_COPIES: Text = Text::fixed("The demo server keeps no copies.");

/// error: The demo server has no handler for `{op}`.
pub fn no_handler(op: impl Display) -> Text { Text::made(format!("The demo server has no handler for `{op}`.")) }

/// error: The demo server reads `{name}` only as {kind}.
pub fn reads_only_as(kind: impl Display, name: impl Display) -> Text { Text::made(format!("The demo server reads `{name}` only as {kind}.")) }
