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

/// error: Another session was opened during the copy. Drop the file again.
pub static OTHER_SESSION: Text = Text::fixed("Another session was opened during the copy. Drop the file again.");

/// error: The copy was stopped, because nothing more of the file came
pub static STALLED: Text = Text::fixed("The copy was stopped, because nothing more of the file came");
