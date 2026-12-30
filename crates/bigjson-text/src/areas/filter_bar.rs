// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// label: All records
pub static ALL_RECORDS: Text = Text::fixed("All records");

/// help: Arrays
pub static ARRAYS: Text = Text::fixed("Arrays");

/// error: {message} (line {line:plain}, column {column:plain})
pub fn at_line_column(column: u64, line: u64, message: impl Display) -> Text { Text::made(format!("{message} (line {line}, column {column})")) }

/// help: broken records
pub static BROKEN_LINES: Text = Text::fixed("broken records");

/// action: Clear history
pub static CLEAR_HISTORY: Text = Text::fixed("Clear history");

/// hint: Click to use it. Shift click to add it with "and".
pub static CLICK_TO_USE: Text = Text::fixed("Click to use it. Shift click to add it with \"and\".");

/// help: Compare
pub static COMPARE: Text = Text::fixed("Compare");

/// status: …
pub static COUNT_UNKNOWN: Text = Text::fixed("…");

/// status: Editing 
pub static EDITING: Text = Text::fixed("Editing ");

/// help: equals
pub static EQUALS: Text = Text::fixed("equals");

/// help: Formats
pub static FORMATS: Text = Text::fixed("Formats");

/// empty: Filters you use appear here
pub static HISTORY_EMPTY: Text = Text::fixed("Filters you use appear here");

/// help: how many items
pub static HOW_MANY_ELEMENTS: Text = Text::fixed("how many items");

/// hint: Keep at the top
pub static KEEP_AT_TOP: Text = Text::fixed("Keep at the top");

/// status: {count:match} · {share:percent2}
pub fn matches(count: u64, share: f64) -> Text { let count = format::counted(count, "match", "matches"); let share = format::percent2(share); Text::made(format!("{count} · {share}")) }

/// error: The filter was not applied: the connection to bigjson was lost
pub static NOT_APPLIED_LOST: Text = Text::fixed("The filter was not applied: the connection to bigjson was lost");

/// error: The filter was not applied, because the records were opened again. Press Enter to apply it.
pub static NOT_APPLIED_REOPENED: Text = Text::fixed("The filter was not applied, because the records were opened again. Press Enter to apply it.");

/// error: The filter was not removed: the connection to bigjson was lost
pub static NOT_REMOVED_LOST: Text = Text::fixed("The filter was not removed: the connection to bigjson was lost");

/// error: The filter was not removed, because the records were opened again. Press Enter to remove it.
pub static NOT_REMOVED_REOPENED: Text = Text::fixed("The filter was not removed, because the records were opened again. Press Enter to remove it.");

/// placeholder: Filter records, such as level == "error" and latency_ms > 500
pub static PLACEHOLDER: Text = Text::fixed("Filter records, such as level == \"error\" and latency_ms > 500");

/// label: Query
pub static QUERY_LABEL: Text = Text::fixed("Query");

/// placeholder: Optional: what to make of each record, such as $.filter(level == "error").map(r => r.id)
pub static QUERY_PLACEHOLDER: Text = Text::fixed("Optional: what to make of each record, such as $.filter(level == \"error\").map(r => r.id)");

/// help: the raw text
pub static RAW_TEXT: Text = Text::fixed("the raw text");

/// help: record number
pub static RECORD_NUMBER: Text = Text::fixed("record number");

/// help: regular expression
pub static REGULAR_EXPRESSION: Text = Text::fixed("regular expression");

/// action: Remove star
pub static REMOVE_STAR: Text = Text::fixed("Remove star");

/// hint: The rest of {filter}
pub fn rest_of(filter: impl Display) -> Text { Text::made(format!("The rest of {filter}")) }

/// help: size of the record
pub static SIZE_OF_RECORD: Text = Text::fixed("size of the record");

/// reader: Add star
pub static STAR: Text = Text::fixed("Add star");
