// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// action: All sessions…
pub static ALL_SESSIONS: Text = Text::fixed("All sessions…");

/// label: Go on with
pub static GO_ON_WITH: Text = Text::fixed("Go on with");

/// empty: {name} has no files yet
pub fn no_files(name: impl Display) -> Text { Text::made(format!("{name} has no files yet")) }

/// empty: None of the files of this session could be opened
pub static NONE_OPENED: Text = Text::fixed("None of the files of this session could be opened");

/// status: {count:file}
pub fn session_files(count: u64) -> Text { let count = format::counted(count, "file", "files"); Text::made(format!("{count}")) }

/// label: {name}: {state}
pub fn session_state(name: impl Display, state: impl Display) -> Text { Text::made(format!("{name}: {state}")) }

/// label: {name} · bigjson
pub fn tab_title(name: impl Display) -> Text { Text::made(format!("{name} · bigjson")) }
