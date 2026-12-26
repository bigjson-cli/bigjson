// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: The index cannot be written: {reason:system}
pub fn cannot_be_written(reason: impl Display) -> Text { Text::made(format!("The index cannot be written: {reason}")) }

/// error: This is a fault of bigjson
pub static FAULT: Text = Text::fixed("This is a fault of bigjson");

/// error: This file is small: filters on it are fast without an index.
pub static FILE_IS_SMALL: Text = Text::fixed("This file is small: filters on it are fast without an index.");

/// error: This file is not in the session, so its indexes have no place there.
pub static FILE_NOT_IN_SESSION: Text = Text::fixed("This file is not in the session, so its indexes have no place there.");

/// reason: a link or a file is in the place of its folder
pub static FOLDER_TAKEN: Text = Text::fixed("a link or a file is in the place of its folder");

/// error: A list inside a record cannot be indexed. Go back to the file.
pub static LIST_IN_RECORD: Text = Text::fixed("A list inside a record cannot be indexed. Go back to the file.");

/// error: There is not enough space for the index
pub static NO_SPACE: Text = Text::fixed("There is not enough space for the index");

/// error: Indexes are kept in a session.
pub static NOT_IN_A_SESSION: Text = Text::fixed("Indexes are kept in a session.");

/// reason: the state of the indexed file was not saved yet
pub static STATE_NOT_SAVED: Text = Text::fixed("the state of the indexed file was not saved yet");

/// error: {max:plain} fields are indexed. Delete one to add another.
pub fn too_many(max: u64) -> Text { Text::made(format!("{max} fields are indexed. Delete one to add another.")) }
