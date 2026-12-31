// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// action: Bulk edit
pub static BULK_EDIT: Text = Text::fixed("Bulk edit");

/// action: Bulk edit {count:record}
pub fn bulk_edit_records(count: u64) -> Text { let count = format::counted(count, "record", "records"); Text::made(format!("Bulk edit {count}")) }

/// action: Clear the search
pub static CLEAR_SEARCH: Text = Text::fixed("Clear the search");

/// action: Collapse all
pub static COLLAPSE_ALL: Text = Text::fixed("Collapse all");

/// hint: Edit the filter
pub static EDIT_FILTER: Text = Text::fixed("Edit the filter");

/// label: Expand levels
pub static EXPAND_LEVELS: Text = Text::fixed("Expand levels");

/// action: Export…
pub static EXPORT_DIALOG: Text = Text::fixed("Export…");

/// action: Export {count:record}…
pub fn export_records(count: u64) -> Text { let count = format::counted(count, "record", "records"); Text::made(format!("Export {count}…")) }

/// action: Filter
pub static FILTER_BUTTON: Text = Text::fixed("Filter");

/// hint: Filter ({key:data})
pub fn filter_hint(key: impl Display) -> Text { Text::made(format!("Filter ({key})")) }

/// label: Filter
pub static FILTER_LINE: Text = Text::fixed("Filter");

/// reader: Found at {path:data}: {value:data}
pub fn found_at(path: impl Display, value: impl Display) -> Text { Text::made(format!("Found at {path}: {value}")) }

/// reader: Found at {path:data}
pub fn found_name(path: impl Display) -> Text { Text::made(format!("Found at {path}")) }

/// reader: Found: {value:data}
pub fn found_near(value: impl Display) -> Text { Text::made(format!("Found: {value}")) }

/// action: Look in all files, {count:number} match
pub fn look_in_all(count: u64) -> Text { let count = format::number(count); Text::made(format!("Look in all files, {count} match")) }

/// status: {count:number} match · {share:percent}
pub fn matched(count: u64, share: f64) -> Text { let count = format::number(count); let share = format::percent(share); Text::made(format!("{count} match · {share}")) }

/// reader: More
pub static MORE: Text = Text::fixed("More");

/// part: search or filter first
pub static NARROW_FIRST: Text = Text::fixed("search or filter first");

/// empty: No record matches in {file:data}
pub fn no_match_in(file: impl Display) -> Text { Text::made(format!("No record matches in {file}")) }

/// empty: No record matches in these {files:number} files
pub fn no_match_in_files(files: u64) -> Text { let files = format::number(files); Text::made(format!("No record matches in these {files} files")) }

/// status: Changes not applied
pub static NOT_APPLIED: Text = Text::fixed("Changes not applied");

/// title: Stages of before
pub static RECENT_STAGES: Text = Text::fixed("Stages of before");

/// action: Remove the filter
pub static REMOVE_FILTER: Text = Text::fixed("Remove the filter");

/// placeholder: Search the records
pub static SEARCH: Text = Text::fixed("Search the records");

/// action: Search everything
pub static SEARCH_EVERYTHING: Text = Text::fixed("Search everything");

/// action: Search in {field:data}
pub fn search_in(field: impl Display) -> Text { Text::made(format!("Search in {field}")) }

/// placeholder: Search the keys and values
pub static SEARCH_IN_OBJECT: Text = Text::fixed("Search the keys and values");

/// reader: Search the records
pub static SEARCH_NAME: Text = Text::fixed("Search the records");

/// action: Search
pub static SEARCH_RECORD: Text = Text::fixed("Search");

/// notification: This search is too long
pub static SEARCH_TOO_LONG: Text = Text::fixed("This search is too long");

/// action: Show all records
pub static SHOW_ALL: Text = Text::fixed("Show all records");

/// status: {count:number} so far
pub fn so_far(count: u64) -> Text { let count = format::number(count); Text::made(format!("{count} so far")) }

/// status: The stages of this file are one filter now. The others are in Recent.
pub static STAGES_JOINED: Text = Text::fixed("The stages of this file are one filter now. The others are in Recent.");

/// status: The stages of this file are too long for one filter. They are in Recent.
pub static STAGES_NOT_JOINED: Text = Text::fixed("The stages of this file are too long for one filter. They are in Recent.");

/// part: still counting
pub static STILL_COUNTING: Text = Text::fixed("still counting");

/// label: Search: {typed:apart}
pub fn was_searched(typed: impl Display) -> Text { let typed = format!("\u{2068}{typed}\u{2069}"); Text::made(format!("Search: {typed}")) }

/// label: Search in {field:apart}: {typed:apart}
pub fn was_searched_in(field: impl Display, typed: impl Display) -> Text { let field = format!("\u{2068}{field}\u{2069}"); let typed = format!("\u{2068}{typed}\u{2069}"); Text::made(format!("Search in {field}: {typed}")) }

/// action: Wrap long lines
pub static WRAP_LINES: Text = Text::fixed("Wrap long lines");

/// action: Zoom
pub static ZOOM: Text = Text::fixed("Zoom");

/// action: Zoom into a list
pub static ZOOM_INTO: Text = Text::fixed("Zoom into a list");
