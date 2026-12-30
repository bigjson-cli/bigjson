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

/// error: This file is small: filters on it are fast without an index
pub static FILE_IS_SMALL: Text = Text::fixed("This file is small: filters on it are fast without an index");

/// error: This file is not in the session, so its indexes have no place there
pub static FILE_NOT_IN_SESSION: Text = Text::fixed("This file is not in the session, so its indexes have no place there");

/// reason: a link or a file is in the place of its folder
pub static FOLDER_TAKEN: Text = Text::fixed("a link or a file is in the place of its folder");

/// error: A list inside a record cannot be indexed. Go back to the file.
pub static LIST_IN_RECORD: Text = Text::fixed("A list inside a record cannot be indexed. Go back to the file.");

/// error: All indexes on fields together take {used:bytes} of the {max:bytes} that they may take. Delete some of them to make room.
pub fn no_room(max: u64, used: u64) -> Text { let max = format::bytes(max); let used = format::bytes(used); Text::made(format!("All indexes on fields together take {used} of the {max} that they may take. Delete some of them to make room.")) }

/// error: There is not enough space for the index
pub static NO_SPACE: Text = Text::fixed("There is not enough space for the index");

/// error: {field} cannot be indexed as a field
pub fn not_a_field(field: impl Display) -> Text { Text::made(format!("{field} cannot be indexed as a field")) }

/// error: The old indexes of this file cannot be deleted, so they are not built again
pub static NOT_BUILT_AGAIN: Text = Text::fixed("The old indexes of this file cannot be deleted, so they are not built again");

/// error: Indexes are kept in a session
pub static NOT_IN_A_SESSION: Text = Text::fixed("Indexes are kept in a session");

/// error: The old indexes of this file cannot be deleted
pub static OLD_NOT_DELETED: Text = Text::fixed("The old indexes of this file cannot be deleted");

/// error: The copy in the session is another one. Reload the file first.
pub static OTHER_COPY: Text = Text::fixed("The copy in the session is another one. Reload the file first.");

/// error: What the session knows of this file cannot be written
pub static SESSION_NOT_WRITTEN: Text = Text::fixed("What the session knows of this file cannot be written");

/// reason: the state of the indexed file was not saved yet
pub static STATE_NOT_SAVED: Text = Text::fixed("the state of the indexed file was not saved yet");

/// error: An index on {field} would take more than half as much space as the file
pub fn too_large_for_file(field: impl Display) -> Text { Text::made(format!("An index on {field} would take more than half as much space as the file")) }

/// error: {max:number} fields are indexed. Delete one to add another.
pub fn too_many(max: u64) -> Text { let max = format::number(max); Text::made(format!("{max} fields are indexed. Delete one to add another.")) }
