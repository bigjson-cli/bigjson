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

/// reason: the name of a copy is not one of bigjson
pub static FOREIGN_COPY_NAME: Text = Text::fixed("the name of a copy is not one of bigjson");

/// reason: the key of a file is not one of bigjson
pub static FOREIGN_KEY: Text = Text::fixed("the key of a file is not one of bigjson");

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

/// reason: it has more than {max:plain} files
pub fn more_files_than(max: u64) -> Text { Text::made(format!("it has more than {max} files")) }

/// error: A name has 1 to {max:plain} characters, without / and \
pub fn name_length(max: u64) -> Text { Text::made(format!("A name has 1 to {max} characters, without / and \\")) }

/// reason: its name is not allowed
pub static NAME_NOT_ALLOWED: Text = Text::fixed("its name is not allowed");

/// error: There is a session {name} already
pub fn name_taken(name: impl Display) -> Text { Text::made(format!("There is a session {name} already")) }

/// reason: it was made by a newer version of bigjson
pub static NEWER_VERSION: Text = Text::fixed("it was made by a newer version of bigjson");

/// reason: it does not say its format
pub static NO_FORMAT: Text = Text::fixed("it does not say its format");

/// reason: it does not say where a file came from
pub static NO_ORIGIN: Text = Text::fixed("it does not say where a file came from");

/// reason: it has no key of its own
pub static NO_OWN_KEY: Text = Text::fixed("it has no key of its own");

/// reason: a file has no path, or two
pub static NO_PATH_OR_TWO: Text = Text::fixed("a file has no path, or two");

/// error: The session has no room for this name. Remove a file or a starred filter first.
pub static NO_ROOM_FOR_NAME: Text = Text::fixed("The session has no room for this name. Remove a file or a starred filter first.");

/// error: The session has no room for the stages of {lists:plain} list in {file}. They are gone when you close the file, leave the session or end bigjson. | The session has no room for the stages of {lists:plain} lists in {file}. They are gone when you close the file, leave the session or end bigjson.
pub fn no_room_for_stages(file: impl Display, lists: u64) -> Text { let is_one = lists == 1; if is_one { Text::made(format!("The session has no room for the stages of {lists} list in {file}. They are gone when you close the file, leave the session or end bigjson.")) } else { Text::made(format!("The session has no room for the stages of {lists} lists in {file}. They are gone when you close the file, leave the session or end bigjson.")) } }

/// error: There is no such session
pub static NO_SUCH_SESSION: Text = Text::fixed("There is no such session");

/// reason: it is not as expected: {error:system}
pub fn not_as_expected(error: impl Display) -> Text { Text::made(format!("it is not as expected: {error}")) }

/// error: The session cannot be deleted: {error:system}
pub fn not_deleted(error: impl Display) -> Text { Text::made(format!("The session cannot be deleted: {error}")) }

/// error: The session {name} cannot be locked: {error:system}
pub fn not_locked(error: impl Display, name: impl Display) -> Text { Text::made(format!("The session {name} cannot be locked: {error}")) }

/// reason: it is not a copy of bigjson
pub static NOT_OWN_COPY: Text = Text::fixed("it is not a copy of bigjson");

/// error: The session does not remember {name}: {reason:text}
pub fn not_remembered(name: impl Display, reason: &Text) -> Text { Text::made(format!("The session does not remember {name}: {reason}")) }

/// error: The session cannot be saved: {reason:system}
pub fn not_saved(reason: impl Display) -> Text { Text::made(format!("The session cannot be saved: {reason}")) }

/// reason: it is not UTF-8: {error:system}
pub fn not_utf8(error: impl Display) -> Text { Text::made(format!("it is not UTF-8: {error}")) }

/// error: The session {name} is open in another bigjson.
pub fn open_elsewhere(name: impl Display) -> Text { Text::made(format!("The session {name} is open in another bigjson.")) }

/// error: Another session was opened meanwhile, so this file was not opened
pub static OPENED_MEANWHILE: Text = Text::fixed("Another session was opened meanwhile, so this file was not opened");

/// reason: its path is not a full one
pub static PATH_NOT_FULL: Text = Text::fixed("its path is not a full one");

/// reason: its path is not valid UTF-8
pub static PATH_NOT_UTF8: Text = Text::fixed("its path is not valid UTF-8");

/// reason: a session has room for {max:plain} MiB
pub fn room_in_mib(max: u64) -> Text { Text::made(format!("a session has room for {max} MiB")) }

/// reason: a session has room for {max:plain} values
pub fn room_in_values(max: u64) -> Text { Text::made(format!("a session has room for {max} values")) }

/// reason: two files have the same key
pub static SAME_KEY: Text = Text::fixed("two files have the same key");

/// reason: its filters and queries with a star take too much room
pub static STARS_TOO_LARGE: Text = Text::fixed("its filters and queries with a star take too much room");

/// reason: its state has more than {max:plain} MiB
pub fn state_too_large(max: u64) -> Text { Text::made(format!("its state has more than {max} MiB")) }

/// reason: a session has at most {max:plain} files
pub fn too_many_files(max: u64) -> Text { Text::made(format!("a session has at most {max} files")) }

/// reason: it has more than {max:plain} values
pub fn too_many_values(max: u64) -> Text { Text::made(format!("it has more than {max} values")) }
