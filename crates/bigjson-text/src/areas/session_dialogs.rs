// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// warning: It also deletes its copies. For data that came through a pipe there is no other copy.
pub static COPIES_MAYBE_OF_PIPE: Text = Text::fixed("It also deletes its copies. For data that came through a pipe there is no other copy.");

/// warning: It also deletes {count:plain} copy of data that came through a pipe. There is no other copy. | It also deletes {count:plain} copies of data that came through a pipe. There is no other copy.
pub fn copies_of_pipe(count: u64) -> Text { let is_one = count == 1; if is_one { Text::made(format!("It also deletes {count} copy of data that came through a pipe. There is no other copy.")) } else { Text::made(format!("It also deletes {count} copies of data that came through a pipe. There is no other copy.")) } }

/// label: {name} copy
pub fn copy_name(name: impl Display) -> Text { Text::made(format!("{name} copy")) }

/// status: Copying {count:file}…
pub fn copying(count: u64) -> Text { let count = format::counted(count, "file", "files"); Text::made(format!("Copying {count}…")) }

/// status: {count:day}
pub fn days_ago(count: u64) -> Text { let count = format::counted(count, "day", "days"); Text::made(count) }

/// warning: This deletes the session, its filters, indexes and copies ({size:bytes}). Your files stay as they are.
pub fn delete_text(size: u64) -> Text { let size = format::bytes(size); Text::made(format!("This deletes the session, its filters, indexes and copies ({size}). Your files stay as they are.")) }

/// question: Delete {name}?
pub fn delete_title(name: impl Display) -> Text { Text::made(format!("Delete {name}?")) }

/// notification: Deleted {name}
pub fn deleted(name: impl Display) -> Text { Text::made(format!("Deleted {name}")) }

/// action: Duplicate…
pub static DUPLICATE_ASK: Text = Text::fixed("Duplicate…");

/// title: Duplicate session
pub static DUPLICATE_TITLE: Text = Text::fixed("Duplicate session");

/// title: An export is running
pub static EXPORT_RUNS: Text = Text::fixed("An export is running");

/// warning: Opening another session stops it.
pub static EXPORT_STOPS: Text = Text::fixed("Opening another session stops it.");

/// label: Find a session
pub static FIND: Text = Text::fixed("Find a session");

/// action: Switch
pub static GO_OVER: Text = Text::fixed("Switch");

/// status: {count:hour}
pub fn hours_ago(count: u64) -> Text { let count = format::counted(count, "hour", "hours"); Text::made(count) }

/// hint: Indexes are built again when it is opened.
pub static INDEXES_AGAIN: Text = Text::fixed("Indexes are built again when it is opened.");

/// warning: What was piped in is deleted. It cannot be opened again.
pub static INPUT_DELETED: Text = Text::fixed("What was piped in is deleted. It cannot be opened again.");

/// title: Standard input is open
pub static INPUT_OPEN: Text = Text::fixed("Standard input is open");

/// label: Keep the open file | Keep the {count:number} open files
pub fn keep_files(count: u64) -> Text { let is_one = count == 1; let count = format::number(count); if is_one { Text::made(format!("Keep the open file")) } else { Text::made(format!("Keep the {count} open files")) } }

/// action: Leave the session
pub static LEAVE: Text = Text::fixed("Leave the session");

/// hint: leave it first
pub static LEAVE_FIRST: Text = Text::fixed("leave it first");

/// notification: Left {name}.
pub fn left(name: impl Display) -> Text { Text::made(format!("Left {name}.")) }

/// notification: Left {name}. Everything in it is saved.
pub fn left_saved(name: impl Display) -> Text { Text::made(format!("Left {name}. Everything in it is saved.")) }

/// status: {count:minute}
pub fn minutes_ago(count: u64) -> Text { let count = format::counted(count, "minute", "minutes"); Text::made(count) }

/// status: {names}, …
pub fn names_and_more(names: impl Display) -> Text { Text::made(format!("{names}, …")) }

/// action: New session…
pub static NEW_SESSION: Text = Text::fixed("New session…");

/// title: New session
pub static NEW_TITLE: Text = Text::fixed("New session");

/// empty: No matching session
pub static NO_MATCH: Text = Text::fixed("No matching session");

/// label: No session
pub static NO_SESSION: Text = Text::fixed("No session");

/// empty: No sessions yet. A session remembers files, filters, places and indexes.
pub static NO_SESSIONS: Text = Text::fixed("No sessions yet. A session remembers files, filters, places and indexes.");

/// title: The session cannot be saved
pub static NOT_SAVABLE: Text = Text::fixed("The session cannot be saved");

/// status: now
pub static NOW: Text = Text::fixed("now");

/// status: Opening {name}…
pub fn opening(name: impl Display) -> Text { Text::made(format!("Opening {name}…")) }

/// question: Data is still coming through the pipe. Save without it?
pub static PIPE_QUESTION: Text = Text::fixed("Data is still coming through the pipe. Save without it?");

/// warning: Opening another session ends the reading.
pub static READING_ENDS: Text = Text::fixed("Opening another session ends the reading.");

/// hint: Remembers the open files, their filters and places.
pub static REMEMBERS: Text = Text::fixed("Remembers the open files, their filters and places.");

/// action: Rename…
pub static RENAME_ASK: Text = Text::fixed("Rename…");

/// title: Rename session
pub static RENAME_TITLE: Text = Text::fixed("Rename session");

/// notification: Renamed to {name}
pub fn renamed_to(name: impl Display) -> Text { Text::made(format!("Renamed to {name}")) }

/// action: Save as session…
pub static SAVE_AS_SESSION: Text = Text::fixed("Save as session…");

/// title: Save as session
pub static SAVE_AS_TITLE: Text = Text::fixed("Save as session");

/// action: Save without it
pub static SAVE_WITHOUT: Text = Text::fixed("Save without it");

/// reader: Session
pub static SESSION: Text = Text::fixed("Session");

/// reader: Session: {name}
pub fn session_named(name: impl Display) -> Text { Text::made(format!("Session: {name}")) }

/// label: Start empty
pub static START_EMPTY: Text = Text::fixed("Start empty");

/// part: cannot be read
pub static STATE_DAMAGED: Text = Text::fixed("cannot be read");

/// part: open elsewhere
pub static STATE_ELSEWHERE: Text = Text::fixed("open elsewhere");

/// part: open
pub static STATE_OPEN: Text = Text::fixed("open");

/// action: Stop it and switch
pub static STOP_AND_SWITCH: Text = Text::fixed("Stop it and switch");

/// action: Storage…
pub static STORAGE: Text = Text::fixed("Storage…");

/// notification: Session {name} was saved
pub fn was_saved(name: impl Display) -> Text { Text::made(format!("Session {name} was saved")) }

/// status: {count:week}
pub fn weeks_ago(count: u64) -> Text { let count = format::counted(count, "week", "weeks"); Text::made(count) }
