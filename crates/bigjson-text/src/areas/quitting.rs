// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// part: a change is being made
pub static A_CHANGE_RUNS: Text = Text::fixed("a change is being made");

/// part: an export is running
pub static AN_EXPORT_RUNS: Text = Text::fixed("an export is running");

/// part: {before}, and {last:text}
pub fn and_last(before: impl Display, last: &Text) -> Text { Text::made(format!("{before}, and {last}")) }

/// part: {files:text} are being saved
pub fn are_saved(files: &Text) -> Text { Text::made(format!("{files} are being saved")) }

/// warning: {lost:text}. {question:text}
pub fn asked(lost: &Text, question: &Text) -> Text { Text::made(format!("{lost}. {question}")) }

/// status: A change is being made
pub static CHANGE_RUNS: Text = Text::fixed("A change is being made");

/// status: Piped data is still arriving
pub static DATA_COMES: Text = Text::fixed("Piped data is still arriving");

/// status: The piped data is in no session
pub static DATA_IN_NO_SESSION: Text = Text::fixed("The piped data is in no session");

/// part: piped data is still arriving
pub static DATA_STILL_COMES: Text = Text::fixed("piped data is still arriving");

/// warning: Press Ctrl+C again to end bigjson and lose all of it
pub static END_AND_LOSE_ALL: Text = Text::fixed("Press Ctrl+C again to end bigjson and lose all of it");

/// warning: Press Ctrl+C again to end bigjson without it
pub static END_WITHOUT_CHANGE: Text = Text::fixed("Press Ctrl+C again to end bigjson without it");

/// warning: Press Ctrl+C again to end bigjson without saving them
pub static END_WITHOUT_SAVING: Text = Text::fixed("Press Ctrl+C again to end bigjson without saving them");

/// status: An export is running
pub static EXPORT_RUNS: Text = Text::fixed("An export is running");

/// part: {file} has pending changes
pub fn has_changes(file: impl Display) -> Text { Text::made(format!("{file} has pending changes")) }

/// part: {files:text} have pending changes
pub fn have_changes(files: &Text) -> Text { Text::made(format!("{files} have pending changes")) }

/// warning: {lost:text}. {how:text}.
pub fn in_terminal(how: &Text, lost: &Text) -> Text { Text::made(format!("{lost}. {how}.")) }

/// part: {file} is being saved
pub fn is_saved(file: impl Display) -> Text { Text::made(format!("{file} is being saved")) }

/// part: it is in no session
pub static IT_IN_NO_SESSION: Text = Text::fixed("it is in no session");

/// part: {before}, {next:text}
pub fn listed(before: impl Display, next: &Text) -> Text { Text::made(format!("{before}, {next}")) }

/// question: Switch, and lose all of it?
pub static LOSE_ALL: Text = Text::fixed("Switch, and lose all of it?");

/// part: {file} and {others:number} other file | {file} and {others:number} other files
pub fn name_and_others(file: impl Display, others: u64) -> Text { let is_one = others == 1; let others = format::number(others); if is_one { Text::made(format!("{file} and {others} other file")) } else { Text::made(format!("{file} and {others} other files")) } }

/// part: {files} and {last}
pub fn names(files: impl Display, last: impl Display) -> Text { Text::made(format!("{files} and {last}")) }

/// part: {files} and {more:number} more
pub fn names_and_more(files: impl Display, more: u64) -> Text { let more = format::number(more); Text::made(format!("{files} and {more} more")) }

/// part: the piped data is in no session
pub static PIPED_IN_NO_SESSION: Text = Text::fixed("the piped data is in no session");

/// question: {files:text} are being saved. Stop the save, discard the changes and switch?
pub fn stop_all_and_switch(files: &Text) -> Text { Text::made(format!("{files} are being saved. Stop the save, discard the changes and switch?")) }

/// question: Stop the save and switch?
pub static STOP_AND_SWITCH: Text = Text::fixed("Stop the save and switch?");

/// question: A change is being made. Stop it and switch?
pub static STOP_CHANGE_AND_SWITCH: Text = Text::fixed("A change is being made. Stop it and switch?");

/// warning: Press Ctrl+C again to stop the save and end bigjson
pub static STOP_SAVE_AND_END: Text = Text::fixed("Press Ctrl+C again to stop the save and end bigjson");
