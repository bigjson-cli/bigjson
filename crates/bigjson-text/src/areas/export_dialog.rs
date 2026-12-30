// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// label: Write texts as they are
pub static AS_THEY_ARE: Text = Text::fixed("Write texts as they are");

/// part:  before it was stopped
pub static BEFORE_STOPPED: Text = Text::fixed(" before it was stopped");

/// warning: Broken records are left out
pub static BROKEN_ARE_LEFT_OUT: Text = Text::fixed("Broken records are left out");

/// warning: {count:number} broken record is left out | {count:number} broken records are left out
pub fn broken_left_out(count: u64) -> Text { let is_one = count == 1; let count = format::number(count); if is_one { Text::made(format!("{count} broken record is left out")) } else { Text::made(format!("{count} broken records are left out")) } }

/// hint: The columns are the fields of the records. Start from the fields to choose them.
pub static COLUMNS_NOTE: Text = Text::fixed("The columns are the fields of the records. Start from the fields to choose them.");

/// label: CSV, a table with commas
pub static CSV: Text = Text::fixed("CSV, a table with commas");

/// action: Export
pub static DO_EXPORT: Text = Text::fixed("Export");

/// question: {name} exists. Replace it?
pub fn exists(name: impl Display) -> Text { Text::made(format!("{name} exists. Replace it?")) }

/// notification: Exported {count:record}
pub fn exported(count: u64) -> Text { let count = format::counted(count, "record", "records"); Text::made(format!("Exported {count}")) }

/// part: , {count:number} broken record left out | , {count:number} broken records left out
pub fn exported_broken(count: u64) -> Text { let is_one = count == 1; let count = format::number(count); if is_one { Text::made(format!(", {count} broken record left out")) } else { Text::made(format!(", {count} broken records left out")) } }

/// part: , {count:number} not finished
pub fn exported_not_finished(count: u64) -> Text { let count = format::number(count); Text::made(format!(", {count} not finished")) }

/// part:  to {path}
pub fn exported_to(path: impl Display) -> Text { Text::made(format!(" to {path}")) }

/// status: Exporting…
pub static EXPORTING: Text = Text::fixed("Exporting…");

/// part: : the first is record {record:number}
pub fn first_not_finished(record: u64) -> Text { let record = format::number(record); Text::made(format!(": the first is record {record}")) }

/// label: For Excel
pub static FOR_EXCEL: Text = Text::fixed("For Excel");

/// label: Format
pub static FORMAT_LABEL: Text = Text::fixed("Format");

/// status: {count:record} goes into the query | {count:record} go into the query
pub fn goes_into_query(count: u64) -> Text { let is_one = count == 1; let count = format::counted(count, "record", "records"); if is_one { Text::made(format!("{count} goes into the query")) } else { Text::made(format!("{count} go into the query")) } }

/// warning: Texts that begin with = + - @ or a tab can run as formulas in a spreadsheet
pub static GUARD_NOTE: Text = Text::fixed("Texts that begin with = + - @ or a tab can run as formulas in a spreadsheet");

/// label: In 
pub static IN_STAGE: Text = Text::fixed("In ");

/// label: JSON array
pub static JSON: Text = Text::fixed("JSON array");

/// label: JSONL, one record per line
pub static JSONL: Text = Text::fixed("JSONL, one record per line");

/// action: Leave them out
pub static LEAVE_OUT: Text = Text::fixed("Leave them out");

/// label: Values that are not there
pub static MISSING: Text = Text::fixed("Values that are not there");

/// error: There is not enough space for the download
pub static NO_SPACE_DOWNLOAD: Text = Text::fixed("There is not enough space for the download");

/// error: These records have too many fields for this, or too long names. Write a query with those that you want.
pub static NO_START: Text = Text::fixed("These records have too many fields for this, or too long names. Write a query with those that you want.");

/// error: The value must be JSON: text needs double quotes
pub static NOT_JSON: Text = Text::fixed("The value must be JSON: text needs double quotes");

/// error: The download cannot be written
pub static NOT_WRITTEN: Text = Text::fixed("The download cannot be written");

/// label: Preview
pub static PREVIEW: Text = Text::fixed("Preview");

/// status: All {outputs:output} of {looked:record}
pub fn preview_all(looked: u64, outputs: u64) -> Text { let looked = format::counted(looked, "record", "records"); let outputs = format::counted(outputs, "output", "outputs"); Text::made(format!("All {outputs} of {looked}")) }

/// part:  · {count:number} broken left out
pub fn preview_broken(count: u64) -> Text { let count = format::number(count); Text::made(format!(" · {count} broken left out")) }

/// status: The first {outputs:output} of {looked:record}
pub fn preview_first(looked: u64, outputs: u64) -> Text { let looked = format::counted(looked, "record", "records"); let outputs = format::counted(outputs, "output", "outputs"); Text::made(format!("The first {outputs} of {looked}")) }

/// status: None of the first {looked:record} gives an output
pub fn preview_none(looked: u64) -> Text { let looked = format::counted(looked, "record", "records"); Text::made(format!("None of the first {looked} gives an output")) }

/// part:  · {count:number} not finished
pub fn preview_not_finished(count: u64) -> Text { let count = format::number(count); Text::made(format!(" · {count} not finished")) }

/// status: {outputs:output} so far, still looking for matching records
pub fn preview_so_far(outputs: u64) -> Text { let outputs = format::counted(outputs, "output", "outputs"); Text::made(format!("{outputs} so far, still looking for matching records")) }

/// empty: Queries you use appear here
pub static QUERIES_EMPTY: Text = Text::fixed("Queries you use appear here");

/// reader: Recent queries
pub static RECENT_QUERIES: Text = Text::fixed("Recent queries");

/// question: Replace {name:apart}?
pub fn replace_title(name: impl Display) -> Text { let name = format!("\u{2068}{name}\u{2069}"); Text::made(format!("Replace {name}?")) }

/// part:  so far
pub static SO_FAR: Text = Text::fixed(" so far");

/// hint:  They come from a sample. A field that only few records have can be missing.
pub static SOME_FIELDS_NOTE: Text = Text::fixed(" They come from a sample. A field that only few records have can be missing.");

/// status: Stopping…
pub static STOPPING: Text = Text::fixed("Stopping…");

/// title: Export records
pub static TITLE: Text = Text::fixed("Export records");

/// title: Export matching records
pub static TITLE_MATCHING: Text = Text::fixed("Export matching records");

/// status: {count:record} to export
pub fn to_export(count: u64) -> Text { let count = format::counted(count, "record", "records"); Text::made(format!("{count} to export")) }

/// label: TSV, a table with tabs
pub static TSV: Text = Text::fixed("TSV, a table with tabs");

/// reader: Value to write
pub static VALUE_TO_WRITE: Text = Text::fixed("Value to write");

/// label: Where 
pub static WHERE_FILTER: Text = Text::fixed("Where ");

/// hint: This query needs whole records and is slower
pub static WHOLE_NOTE: Text = Text::fixed("This query needs whole records and is slower");

/// action: Write null
pub static WRITE_NULL: Text = Text::fixed("Write null");

/// label: Write to
pub static WRITE_TO: Text = Text::fixed("Write to");

/// action: Write this value
pub static WRITE_VALUE: Text = Text::fixed("Write this value");
