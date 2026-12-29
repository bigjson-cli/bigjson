// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// label: record ≈{number:number}
pub fn about(number: u64) -> Text { let number = format::number(number); Text::made(format!("record ≈{number}")) }

/// action: Back to 
pub static BACK_TO: Text = Text::fixed("Back to ");

/// part: clears the filter
pub static CLEARS_FILTER: Text = Text::fixed("clears the filter");

/// empty: Click on a value in the record to filter by it.
pub static CLICK_VALUE: Text = Text::fixed("Click on a value in the record to filter by it.");

/// action: Copy path
pub static COPY_PATH: Text = Text::fixed("Copy path");

/// action: Copy record as JSON
pub static COPY_RECORD: Text = Text::fixed("Copy record as JSON");

/// error: The browser did not allow copying
pub static COPY_REFUSED: Text = Text::fixed("The browser did not allow copying");

/// action: Copy value
pub static COPY_VALUE: Text = Text::fixed("Copy value");

/// part: {count:text} · {size:bytes}
pub fn count_and_size(count: &Text, size: u64) -> Text { let size = format::bytes(size); Text::made(format!("{count} · {size}")) }

/// reader: Filter by this
pub static FILTER_BY_THIS: Text = Text::fixed("Filter by this");

/// part: {count:item}
pub fn item_count(count: u64) -> Text { let count = format::counted(count, "item", "items"); Text::made(count) }

/// part: {count:key}
pub fn key_count(count: u64) -> Text { let count = format::counted(count, "key", "keys"); Text::made(count) }

/// reader: Actions for this line
pub static LINE_ACTIONS: Text = Text::fixed("Actions for this line");

/// part: … +{size:bytes}
pub fn more_bytes(size: u64) -> Text { let size = format::bytes(size); Text::made(format!("… +{size}")) }

/// error: No file is open.
pub static NO_FILE_OPEN: Text = Text::fixed("No file is open.");

/// empty: No record matches the filter
pub static NO_MATCH: Text = Text::fixed("No record matches the filter");

/// empty: No records are left at this stage
pub static NO_RECORDS_LEFT: Text = Text::fixed("No records are left at this stage");

/// error: These records are not open.
pub static NOT_OPEN: Text = Text::fixed("These records are not open.");

/// notification: This part is shown as soon as the file has been read so far.
pub static NOT_READ_YET: Text = Text::fixed("This part is shown as soon as the file has been read so far.");

/// error: This can be opened as soon as the number of the record is known.
pub static NUMBER_UNKNOWN: Text = Text::fixed("This can be opened as soon as the number of the record is known.");

/// label: record {number:number}
pub fn numbered(number: u64) -> Text { let number = format::number(number); Text::made(format!("record {number}")) }

/// error: Only an array or an object can be opened on its own.
pub static ONLY_CONTAINER: Text = Text::fixed("Only an array or an object can be opened on its own.");

/// error: This part of the file is gone.
pub static PART_GONE: Text = Text::fixed("This part of the file is gone.");

/// part: reading…
pub static READING: Text = Text::fixed("reading…");

/// status: reading the file…
pub static READING_FILE: Text = Text::fixed("reading the file…");

/// hint: record {number} · {share}
pub fn scroll_tip(number: impl Display, share: impl Display) -> Text { Text::made(format!("record {number} · {share}")) }

/// action: Search on
pub static SEARCH_ON: Text = Text::fixed("Search on");

/// status: search stopped
pub static SEARCH_STOPPED: Text = Text::fixed("search stopped");

/// status: search stopped · {count:number} records checked
pub fn search_stopped_checked(count: u64) -> Text { let count = format::number(count); Text::made(format!("search stopped · {count} records checked")) }

/// status: searching…
pub static SEARCHING: Text = Text::fixed("searching…");

/// status: searching… {count:number} records checked
pub fn searching_checked(count: u64) -> Text { let count = format::number(count); Text::made(format!("searching… {count} records checked")) }

/// action: Show in context
pub static SHOW_IN_CONTEXT: Text = Text::fixed("Show in context");

/// action: Show more
pub static SHOW_MORE: Text = Text::fixed("Show more");

/// part: shows the stage above
pub static STAGE_ABOVE: Text = Text::fixed("shows the stage above");

/// error: Syntax error at byte {offset:number}: {reason}
pub fn syntax_error(offset: u64, reason: impl Display) -> Text { let offset = format::number(offset); Text::made(format!("Syntax error at byte {offset}: {reason}")) }

/// action: Unfold fully
pub static UNFOLD_FULLY: Text = Text::fixed("Unfold fully");

/// label: record
pub static UNNUMBERED: Text = Text::fixed("record");

/// error: Zoom in to copy from this list
pub static ZOOM_TO_COPY: Text = Text::fixed("Zoom in to copy from this list");

/// action: Zoom in to see all
pub static ZOOM_TO_SEE_ALL: Text = Text::fixed("Zoom in to see all");
