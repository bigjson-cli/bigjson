// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// reason: an object
pub static AN_OBJECT: Text = Text::fixed("an object");

/// question: {first}, and the {unsaved}. {question:text}
pub fn and_unsaved(first: impl Display, question: &Text, unsaved: impl Display) -> Text { Text::made(format!("{first}, and the {unsaved}. {question}")) }

/// error: Another session was opened
pub static ANOTHER_OPENED: Text = Text::fixed("Another session was opened");

/// error: The session {name} cannot be read: {reason:text}
pub fn cannot_be_read(name: impl Display, reason: &Text) -> Text { Text::made(format!("The session {name} cannot be read: {reason}")) }

/// reason: its folder for copies is a link or a file
pub static COPIES_IS_NO_FOLDER: Text = Text::fixed("its folder for copies is a link or a file");

/// question: Data is still coming through the pipe. Save without it?
pub static DATA_STILL_COMING: Text = Text::fixed("Data is still coming through the pipe. Save without it?");

/// part: {count:plain} day ago | {count:plain} days ago
pub fn days_ago(count: u64) -> Text { let is_one = count == 1; if is_one { Text::made(format!("{count} day ago")) } else { Text::made(format!("{count} days ago")) } }

/// warning: The disk does not answer, so bigjson ends without waiting for it. The last changes of the session may be missing.
pub static ENDS_WITHOUT_DISK: Text = Text::fixed("The disk does not answer, so bigjson ends without waiting for it. The last changes of the session may be missing.");

/// question: An export is running. Stop it and switch?
pub static EXPORT_RUNNING: Text = Text::fixed("An export is running. Stop it and switch?");

/// reason: the field {name} is missing
pub fn field_missing(name: impl Display) -> Text { Text::made(format!("the field {name} is missing")) }

/// reason: {name} is not as expected: {error:system}
pub fn field_not_as_expected(error: impl Display, name: impl Display) -> Text { Text::made(format!("{name} is not as expected: {error}")) }

/// reason: a field is there twice
pub static FIELD_TWICE: Text = Text::fixed("a field is there twice");

/// part: {count:plain} file | {count:plain} files
pub fn file_count(count: u64) -> Text { let is_one = count == 1; if is_one { Text::made(format!("{count} file")) } else { Text::made(format!("{count} files")) } }

/// error: The folder of sessions, {path}, cannot be used: {reason:system}
pub fn folder_of_sessions_unusable(path: impl Display, reason: impl Display) -> Text { Text::made(format!("The folder of sessions, {path}, cannot be used: {reason}")) }

/// error: The folder {path} cannot be used for sessions: {error:system}
pub fn folder_unusable(error: impl Display, path: impl Display) -> Text { Text::made(format!("The folder {path} cannot be used for sessions: {error}")) }

/// reason: the name of a copy is not one of bigjson
pub static FOREIGN_COPY_NAME: Text = Text::fixed("the name of a copy is not one of bigjson");

/// reason: the key of a file is not one of bigjson
pub static FOREIGN_KEY: Text = Text::fixed("the key of a file is not one of bigjson");

/// question: Go on without it, and lose what changed?
pub static GO_ON_AND_LOSE: Text = Text::fixed("Go on without it, and lose what changed?");

/// part: {count:plain} hour ago | {count:plain} hours ago
pub fn hours_ago(count: u64) -> Text { let is_one = count == 1; if is_one { Text::made(format!("{count} hour ago")) } else { Text::made(format!("{count} hours ago")) } }

/// question: Standard input is still open. Stop reading it and switch?
pub static INPUT_OPEN: Text = Text::fixed("Standard input is still open. Stop reading it and switch?");

/// error: The session {name} is open
pub fn is_open(name: impl Display) -> Text { Text::made(format!("The session {name} is open")) }

/// reason: a path in it leads outside of its project
pub static LEADS_OUTSIDE: Text = Text::fixed("a path in it leads outside of its project");

/// reason: {name} in its folder is a link, or of another kind
pub fn link_in_folder(name: impl Display) -> Text { Text::made(format!("{name} in its folder is a link, or of another kind")) }

/// reason: it is a link or a file
pub static LINK_OR_FILE: Text = Text::fixed("it is a link or a file");

/// warning: The list {name} in {file} was not found in time, so its place is not restored.
pub fn list_not_found(file: impl Display, name: impl Display) -> Text { Text::made(format!("The list {name} in {file} was not found in time, so its place is not restored.")) }

/// warning: Whether the lists in {file} are still where they were was not found out in time. Their places stay as they are, and the next start looks again.
pub fn lists_unsure(file: impl Display) -> Text { Text::made(format!("Whether the lists in {file} are still where they were was not found out in time. Their places stay as they are, and the next start looks again.")) }

/// reason: its lock is a link or a folder
pub static LOCK_IS_NO_FILE: Text = Text::fixed("its lock is a link or a folder");

/// question: Switch, and lose both?
pub static LOSE_BOTH: Text = Text::fixed("Switch, and lose both?");

/// error: This needs a message of {bytes:plain} bytes. The limit is {max:plain} bytes.
pub fn message_too_large(bytes: u64, max: u64) -> Text { Text::made(format!("This needs a message of {bytes} bytes. The limit is {max} bytes.")) }

/// part: {count:plain} minute ago | {count:plain} minutes ago
pub fn minutes_ago(count: u64) -> Text { let is_one = count == 1; if is_one { Text::made(format!("{count} minute ago")) } else { Text::made(format!("{count} minutes ago")) } }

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

/// error: The session cannot be saved: it has no folder for copies
pub static NO_FOLDER_FOR_COPIES: Text = Text::fixed("The session cannot be saved: it has no folder for copies");

/// reason: it does not say its format
pub static NO_FORMAT: Text = Text::fixed("it does not say its format");

/// warning: The folder of the session {name} knows no locks. Do not open it in another bigjson at the same time: both would lose changes.
pub fn no_locks(name: impl Display) -> Text { Text::made(format!("The folder of the session {name} knows no locks. Do not open it in another bigjson at the same time: both would lose changes.")) }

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

/// empty: There are no sessions in {folder}
pub fn none_in(folder: impl Display) -> Text { Text::made(format!("There are no sessions in {folder}")) }

/// error: No session is open. Save the open files as a session first.
pub static NONE_OPEN: Text = Text::fixed("No session is open. Save the open files as a session first.");

/// reason: it is not as expected: {error:system}
pub fn not_as_expected(error: impl Display) -> Text { Text::made(format!("it is not as expected: {error}")) }

/// error: The session cannot be deleted: {error:system}
pub fn not_deleted(error: impl Display) -> Text { Text::made(format!("The session cannot be deleted: {error}")) }

/// error: The session {name} cannot be locked: {error:system}
pub fn not_locked(error: impl Display, name: impl Display) -> Text { Text::made(format!("The session {name} cannot be locked: {error}")) }

/// error: One of these files is not a missing file of this session
pub static NOT_MISSING: Text = Text::fixed("One of these files is not a missing file of this session");

/// warning: {count:plain} file was not opened. {who:text} | {count:plain} files were not opened. {who:text}
pub fn not_opened(count: u64, who: &Text) -> Text { let is_one = count == 1; if is_one { Text::made(format!("{count} file was not opened. {who}")) } else { Text::made(format!("{count} files were not opened. {who}")) } }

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

/// hint: The page asks for each of them.
pub static PAGE_ASKS: Text = Text::fixed("The page asks for each of them.");

/// warning: Somebody else made this session. The page asks for each of them.
pub static PAGE_ASKS_AS_ANOTHER_MADE_IT: Text = Text::fixed("Somebody else made this session. The page asks for each of them.");

/// reason: its path is not a full one
pub static PATH_NOT_FULL: Text = Text::fixed("its path is not a full one");

/// reason: its path is not valid UTF-8
pub static PATH_NOT_UTF8: Text = Text::fixed("its path is not valid UTF-8");

/// reason: `path` is there only with `move`, which is for one file
pub static PATH_ONLY_WITH_MOVE: Text = Text::fixed("`path` is there only with `move`, which is for one file");

/// question: What was piped in is in no session. Delete it and switch?
pub static PIPED_IN_NO_SESSION: Text = Text::fixed("What was piped in is in no session. Delete it and switch?");

/// reason: a session has room for {max:plain} MiB
pub fn room_in_mib(max: u64) -> Text { Text::made(format!("a session has room for {max} MiB")) }

/// reason: a session has room for {max:plain} values
pub fn room_in_values(max: u64) -> Text { Text::made(format!("a session has room for {max} values")) }

/// reason: two files have the same key
pub static SAME_KEY: Text = Text::fixed("two files have the same key");

/// notification: {count:plain} sessions have the name {name}. The one that was used last is open.
pub fn same_name(count: u64, name: impl Display) -> Text { Text::made(format!("{count} sessions have the name {name}. The one that was used last is open.")) }

/// reason: its filters and queries with a star take too much room
pub static STARS_TOO_LARGE: Text = Text::fixed("its filters and queries with a star take too much room");

/// reason: its state has more than {max:plain} MiB
pub fn state_too_large(max: u64) -> Text { Text::made(format!("its state has more than {max} MiB")) }

/// error: This session was open here just now, and something still reads its files: the disk may not answer. Try again in a moment.
pub static STILL_HELD: Text = Text::fixed("This session was open here just now, and something still reads its files: the disk may not answer. Try again in a moment.");

/// part: The session
pub static THE_SESSION: Text = Text::fixed("The session");

/// part: session {name}
pub fn the_session_named(name: impl Display) -> Text { Text::made(format!("session {name}")) }

/// reason: a session has at most {max:plain} files
pub fn too_many_files(max: u64) -> Text { Text::made(format!("a session has at most {max} files")) }

/// error: Too many requests of this tab are waiting
pub static TOO_MANY_REQUESTS: Text = Text::fixed("Too many requests of this tab are waiting");

/// reason: it has more than {max:plain} values
pub fn too_many_values(max: u64) -> Text { Text::made(format!("it has more than {max} values")) }

/// question: The {unsaved}. Switch and lose what changed?
pub fn unsaved_switch(unsaved: impl Display) -> Text { Text::made(format!("The {unsaved}. Switch and lose what changed?")) }

/// part: now
pub static USED_NOW: Text = Text::fixed("now");

/// part: cannot be read
pub static WORD_DAMAGED: Text = Text::fixed("cannot be read");

/// part: open in another bigjson
pub static WORD_ELSEWHERE: Text = Text::fixed("open in another bigjson");
