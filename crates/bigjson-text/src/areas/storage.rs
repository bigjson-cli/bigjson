// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// status: Adding up…
pub static ADDING_UP: Text = Text::fixed("Adding up…");

/// label: Index cache of files without a session
pub static CACHE_WITHOUT_SESSION: Text = Text::fixed("Index cache of files without a session");

/// action: Clear
pub static CLEAR: Text = Text::fixed("Clear");

/// status: Clearing…
pub static CLEARING: Text = Text::fixed("Clearing…");

/// label: Copies outside of sessions
pub static COPIES_OUTSIDE: Text = Text::fixed("Copies outside of sessions");

/// question: Delete the copies ({size:bytes})?
pub fn delete_copies_title(size: u64) -> Text { let size = format::bytes(size); Text::made(format!("Delete the copies ({size})?")) }

/// warning: Copies of dropped files and of piped data are deleted. Your own files stay as they are. For piped data there is no other copy.
pub static DELETE_COPIES_WARNING: Text = Text::fixed("Copies of dropped files and of piped data are deleted. Your own files stay as they are. For piped data there is no other copy.");

/// action: Delete…
pub static DELETE_SESSION: Text = Text::fixed("Delete…");

/// label: Indexes on fields: {used:bytes} of {max:bytes}
pub fn field_indexes(max: u64, used: u64) -> Text { let max = format::bytes(max); let used = format::bytes(used); Text::made(format!("Indexes on fields: {used} of {max}")) }

/// notification: Freed {size:bytes}
pub fn freed(size: u64) -> Text { let size = format::bytes(size); Text::made(format!("Freed {size}")) }

/// label: In {path}
pub fn in_folder(path: impl Display) -> Text { Text::made(format!("In {path}")) }

/// action: Open
pub static OPEN_SESSION: Text = Text::fixed("Open");

/// label: Copies {size}
pub fn row_copies(size: impl Display) -> Text { Text::made(format!("Copies {size}")) }

/// label: Indexes {size}
pub fn row_indexes(size: impl Display) -> Text { Text::made(format!("Indexes {size}")) }

/// label: Sessions
pub static SESSIONS: Text = Text::fixed("Sessions");

/// title: Storage
pub static TITLE: Text = Text::fixed("Storage");

/// label: Indexes not used for 30 days
pub static UNUSED_INDEXES: Text = Text::fixed("Indexes not used for 30 days");
