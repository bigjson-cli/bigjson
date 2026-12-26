// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: The connection was lost during the copy
pub static CONNECTION_LOST: Text = Text::fixed("The connection was lost during the copy");

/// error: The file could not be copied: {error:system}
pub fn copy_failed(error: impl Display) -> Text { Text::made(format!("The file could not be copied: {error}")) }

/// error: The session cannot be saved: a copy cannot be copied: {error:system}
pub fn copy_not_saved(error: impl Display) -> Text { Text::made(format!("The session cannot be saved: a copy cannot be copied: {error}")) }

/// error: This file cannot be copied into the session: {error:system}
pub fn file_not_copied(error: impl Display) -> Text { Text::made(format!("This file cannot be copied into the session: {error}")) }

/// reason: the folder for copies is a link or a file, so it is left alone
pub static FOLDER_LEFT_ALONE: Text = Text::fixed("the folder for copies is a link or a file, so it is left alone");

/// error: The name of the file cannot be read
pub static NAME_UNREADABLE: Text = Text::fixed("The name of the file cannot be read");

/// error: There is not enough space to copy the copies into the session
pub static NO_SPACE_FOR_COPIES: Text = Text::fixed("There is not enough space to copy the copies into the session");

/// error: There is not enough space to copy this file into the session
pub static NO_SPACE_FOR_FILE: Text = Text::fixed("There is not enough space to copy this file into the session");

/// error: There is not enough space for the rest of standard input. What came until then stays open.
pub static NO_SPACE_FOR_REST: Text = Text::fixed("There is not enough space for the rest of standard input. What came until then stays open.");

/// error: There is not enough space to store standard input
pub static NO_SPACE_FOR_STDIN: Text = Text::fixed("There is not enough space to store standard input");

/// error: Another session was opened during the copy. Drop the file again.
pub static OTHER_SESSION: Text = Text::fixed("Another session was opened during the copy. Drop the file again.");

/// error: The rest of standard input cannot be stored: {error:system}. What came until then stays open.
pub fn rest_not_stored(error: impl Display) -> Text { Text::made(format!("The rest of standard input cannot be stored: {error}. What came until then stays open.")) }

/// error: The copy was stopped, because nothing more of the file came
pub static STALLED: Text = Text::fixed("The copy was stopped, because nothing more of the file came");

/// label: stdin
pub static STDIN_NAME: Text = Text::fixed("stdin");

/// error: Standard input cannot be stored: {error:system}
pub fn stdin_not_stored(error: impl Display) -> Text { Text::made(format!("Standard input cannot be stored: {error}")) }

/// error: Standard input cannot be read any further: {error:system}. What came until then stays open.
pub fn stdin_read_no_further(error: impl Display) -> Text { Text::made(format!("Standard input cannot be read any further: {error}. What came until then stays open.")) }

/// error: Standard input cannot be read: {error:system}
pub fn stdin_unreadable(error: impl Display) -> Text { Text::made(format!("Standard input cannot be read: {error}")) }

/// reason: bigjson has stopped
pub static STOPPED: Text = Text::fixed("bigjson has stopped");
