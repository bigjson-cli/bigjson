// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// label: All records
pub static ALL_RECORDS: Text = Text::fixed("All records");

/// help: also >= < <=
pub static ALSO_COMPARISONS: Text = Text::fixed("also >= < <=");

/// help: also endswith
pub static ALSO_ENDSWITH: Text = Text::fixed("also endswith");

/// help: also exists(…)
pub static ALSO_EXISTS: Text = Text::fixed("also exists(…)");

/// help: also ipv4, json, int
pub static ALSO_IPV4: Text = Text::fixed("also ipv4, json, int");

/// help: also uuid, date-time, url
pub static ALSO_UUID: Text = Text::fixed("also uuid, date-time, url");

/// help: any item
pub static ANY_ELEMENT: Text = Text::fixed("any item");

/// help: anywhere in the record
pub static ANYWHERE: Text = Text::fixed("anywhere in the record");

/// status: Applying…
pub static APPLYING: Text = Text::fixed("Applying…");

/// help: Arrays
pub static ARRAYS: Text = Text::fixed("Arrays");

/// error: {message} (column {column:plain})
pub fn at_column(column: u64, message: impl Display) -> Text { Text::made(format!("{message} (column {column})")) }

/// error: {message} (line {line:plain}, column {column:plain})
pub fn at_line_column(column: u64, line: u64, message: impl Display) -> Text { Text::made(format!("{message} (line {line}, column {column})")) }

/// help: broken records
pub static BROKEN_LINES: Text = Text::fixed("broken records");

/// help: Calculate and names
pub static CALCULATE_AND_NAMES: Text = Text::fixed("Calculate and names");

/// action: Clear history
pub static CLEAR_HISTORY: Text = Text::fixed("Clear history");

/// hint: Click to use it. Shift click to add it with "and".
pub static CLICK_TO_USE: Text = Text::fixed("Click to use it. Shift click to add it with \"and\".");

/// help: Combine
pub static COMBINE: Text = Text::fixed("Combine");

/// help: Compare
pub static COMPARE: Text = Text::fixed("Compare");

/// status: …
pub static COUNT_UNKNOWN: Text = Text::fixed("…");

/// help: dates need no quotes
pub static DATES_NEED_NO_QUOTES: Text = Text::fixed("dates need no quotes");

/// status: Editing 
pub static EDITING: Text = Text::fixed("Editing ");

/// status:  · Enter changes it, Esc leaves it
pub static EDITING_KEYS: Text = Text::fixed(" · Enter changes it, Esc leaves it");

/// help: either
pub static EITHER: Text = Text::fixed("either");

/// hint: Enter to apply
pub static ENTER_TO_APPLY: Text = Text::fixed("Enter to apply");

/// help: equals
pub static EQUALS: Text = Text::fixed("equals");

/// help: Existence and types
pub static EXISTENCE_AND_TYPES: Text = Text::fixed("Existence and types");

/// help: Formats
pub static FORMATS: Text = Text::fixed("Formats");

/// help: group
pub static GROUPED: Text = Text::fixed("group");

/// empty: Filters you use appear here
pub static HISTORY_EMPTY: Text = Text::fixed("Filters you use appear here");

/// help: holds this value
pub static HOLDS_THIS_VALUE: Text = Text::fixed("holds this value");

/// help: how many items
pub static HOW_MANY_ELEMENTS: Text = Text::fixed("how many items");

/// help: icontains ignores case
pub static ICONTAINS_IGNORES_CASE: Text = Text::fixed("icontains ignores case");

/// help: is not, or is missing
pub static IS_NOT_OR_MISSING: Text = Text::fixed("is not, or is missing");

/// hint: Keep at the top
pub static KEEP_AT_TOP: Text = Text::fixed("Keep at the top");

/// hint: Make this filter a stage (N)
pub static MAKE_STAGE: Text = Text::fixed("Make this filter a stage (N)");

/// status: {count:match} · {share:percent2}
pub fn matches(count: u64, share: f64) -> Text { let count = format::counted(count, "match", "matches"); let share = format::percent2(share); Text::made(format!("{count} · {share}")) }

/// action: …
pub static MIDDLE_STAGES: Text = Text::fixed("…");

/// reader: {count:number} more stages
pub fn more_stages(count: u64) -> Text { let count = format::number(count); Text::made(format!("{count} more stages")) }

/// help: the key, in an object
pub static NAME_IN_OBJECT: Text = Text::fixed("the key, in an object");

/// help: none of these
pub static NONE_OF_THESE: Text = Text::fixed("none of these");

/// error: The filter was not applied: the connection to bigjson was lost
pub static NOT_APPLIED_LOST: Text = Text::fixed("The filter was not applied: the connection to bigjson was lost");

/// error: The filter was not applied, because the records were opened again. Press Enter to apply it.
pub static NOT_APPLIED_REOPENED: Text = Text::fixed("The filter was not applied, because the records were opened again. Press Enter to apply it.");

/// error: The filter was not removed: the connection to bigjson was lost
pub static NOT_REMOVED_LOST: Text = Text::fixed("The filter was not removed: the connection to bigjson was lost");

/// error: The filter was not removed, because the records were opened again. Press Enter to remove it.
pub static NOT_REMOVED_REOPENED: Text = Text::fixed("The filter was not removed, because the records were opened again. Press Enter to remove it.");

/// help: numbers, with spaces around the minus
pub static NUMBERS_WITH_MINUS: Text = Text::fixed("numbers, with spaces around the minus");

/// help: one item, both
pub static ONE_ELEMENT_BOTH: Text = Text::fixed("one item, both");

/// help: one of these
pub static ONE_OF_THESE: Text = Text::fixed("one of these");

/// help: opposite
pub static OPPOSITE: Text = Text::fixed("opposite");

/// placeholder: Filter records, such as level == "error" and latency_ms > 500
pub static PLACEHOLDER: Text = Text::fixed("Filter records, such as level == \"error\" and latency_ms > 500");

/// help: present, but null
pub static PRESENT_BUT_NULL: Text = Text::fixed("present, but null");

/// label: Query
pub static QUERY_LABEL: Text = Text::fixed("Query");

/// placeholder: Optional: what to make of each record, such as $.filter(level == "error").map(r => r.id)
pub static QUERY_PLACEHOLDER: Text = Text::fixed("Optional: what to make of each record, such as $.filter(level == \"error\").map(r => r.id)");

/// help: the raw text
pub static RAW_TEXT: Text = Text::fixed("the raw text");

/// reader: Recent filters
pub static RECENT_FILTERS: Text = Text::fixed("Recent filters");

/// help: Record info
pub static RECORD_INFO: Text = Text::fixed("Record info");

/// help: record number
pub static RECORD_NUMBER: Text = Text::fixed("record number");

/// help: regular expression
pub static REGULAR_EXPRESSION: Text = Text::fixed("regular expression");

/// action: Remove star
pub static REMOVE_STAR: Text = Text::fixed("Remove star");

/// hint: The rest of {filter}
pub fn rest_of(filter: impl Display) -> Text { Text::made(format!("The rest of {filter}")) }

/// help: Sets
pub static SETS: Text = Text::fixed("Sets");

/// help: size of the record
pub static SIZE_OF_RECORD: Text = Text::fixed("size of the record");

/// status: {count:number} so far
pub fn so_far(count: u64) -> Text { let count = format::number(count); Text::made(format!("{count} so far")) }

/// reader: Stages between
pub static STAGES_BETWEEN: Text = Text::fixed("Stages between");

/// reader: Add star
pub static STAR: Text = Text::fixed("Add star");

/// reader: Filter syntax
pub static SYNTAX: Text = Text::fixed("Filter syntax");

/// help: Text
pub static TEXT_GROUP: Text = Text::fixed("Text");

/// help: type as text
pub static TYPE_AS_TEXT: Text = Text::fixed("type as text");

/// help: type of the value
pub static TYPE_OF_VALUE: Text = Text::fixed("type of the value");

/// help: length
pub static VALUE_LENGTH: Text = Text::fixed("length");
