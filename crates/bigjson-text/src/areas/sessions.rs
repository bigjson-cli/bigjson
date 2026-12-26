// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// reason: an object
pub static AN_OBJECT: Text = Text::fixed("an object");

/// error: The session {name} cannot be read: {reason:text}
pub fn cannot_be_read(name: impl Display, reason: &Text) -> Text { Text::made(format!("The session {name} cannot be read: {reason}")) }

/// reason: its folder for copies is a link or a file
pub static COPIES_IS_NO_FOLDER: Text = Text::fixed("its folder for copies is a link or a file");

/// reason: the field {name} is missing
pub fn field_missing(name: impl Display) -> Text { Text::made(format!("the field {name} is missing")) }

/// reason: {name} is not as expected: {error:system}
pub fn field_not_as_expected(error: impl Display, name: impl Display) -> Text { Text::made(format!("{name} is not as expected: {error}")) }

/// reason: a field is there twice
pub static FIELD_TWICE: Text = Text::fixed("a field is there twice");

/// error: The folder of sessions, {path}, cannot be used: {reason:system}
pub fn folder_of_sessions_unusable(path: impl Display, reason: impl Display) -> Text { Text::made(format!("The folder of sessions, {path}, cannot be used: {reason}")) }

/// error: The folder {path} cannot be used for sessions: {error:system}
pub fn folder_unusable(error: impl Display, path: impl Display) -> Text { Text::made(format!("The folder {path} cannot be used for sessions: {error}")) }

/// error: The session {name} is open
pub fn is_open(name: impl Display) -> Text { Text::made(format!("The session {name} is open")) }

/// reason: a path in it leads outside of its project
pub static LEADS_OUTSIDE: Text = Text::fixed("a path in it leads outside of its project");

/// reason: {name} in its folder is a link, or of another kind
pub fn link_in_folder(name: impl Display) -> Text { Text::made(format!("{name} in its folder is a link, or of another kind")) }

/// reason: it is a link or a file
pub static LINK_OR_FILE: Text = Text::fixed("it is a link or a file");

/// reason: its lock is a link or a folder
pub static LOCK_IS_NO_FILE: Text = Text::fixed("its lock is a link or a folder");

/// error: A name has 1 to {max:plain} characters, without / and \
pub fn name_length(max: u64) -> Text { Text::made(format!("A name has 1 to {max} characters, without / and \\")) }

/// error: There is a session {name} already
pub fn name_taken(name: impl Display) -> Text { Text::made(format!("There is a session {name} already")) }

/// error: There is no such session
pub static NO_SUCH_SESSION: Text = Text::fixed("There is no such session");

/// reason: it is not as expected: {error:system}
pub fn not_as_expected(error: impl Display) -> Text { Text::made(format!("it is not as expected: {error}")) }

/// error: The session cannot be deleted: {error:system}
pub fn not_deleted(error: impl Display) -> Text { Text::made(format!("The session cannot be deleted: {error}")) }

/// error: The session {name} cannot be locked: {error:system}
pub fn not_locked(error: impl Display, name: impl Display) -> Text { Text::made(format!("The session {name} cannot be locked: {error}")) }

/// error: The session {name} is open in another bigjson.
pub fn open_elsewhere(name: impl Display) -> Text { Text::made(format!("The session {name} is open in another bigjson.")) }

/// reason: its state has more than {max:plain} MiB
pub fn state_too_large(max: u64) -> Text { Text::made(format!("its state has more than {max} MiB")) }
