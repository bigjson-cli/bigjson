// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// action: Add to pending changes
pub static ADD: Text = Text::fixed("Add to pending changes");

/// notification: Added to pending changes
pub static ADDED: Text = Text::fixed("Added to pending changes");

/// status: {count:record} affected
pub fn affected(count: u64) -> Text { let count = format::counted(count, "record", "records"); Text::made(format!("{count} affected")) }

/// status: {count:record} affected, still counting
pub fn affected_so_far(count: u64) -> Text { let count = format::counted(count, "record", "records"); Text::made(format!("{count} affected, still counting")) }

/// hint: Apply a filter first
pub static APPLY_FIRST: Text = Text::fixed("Apply a filter first");

/// status: {count:number} broken record stays as it is | {count:number} broken records stay as they are
pub fn broken_stay(count: u64) -> Text { let is_one = count == 1; let count = format::number(count); if is_one { Text::made(format!("{count} broken record stays as it is")) } else { Text::made(format!("{count} broken records stay as they are")) } }

/// action: Bulk edit
pub static BULK_EDIT: Text = Text::fixed("Bulk edit");

/// error: The count was stopped. Apply the filter again.
pub static COUNT_STOPPED: Text = Text::fixed("The count was stopped. Apply the filter again.");

/// action: Delete matching records…
pub static DELETE_MATCHES: Text = Text::fixed("Delete matching records…");

/// title: Delete matching records
pub static DELETE_TITLE: Text = Text::fixed("Delete matching records");

/// action: Export matching records…
pub static EXPORT_MATCHES: Text = Text::fixed("Export matching records…");

/// label: Field
pub static FIELD: Text = Text::fixed("Field");

/// title: First {count:record}
pub fn first_samples(count: u64) -> Text { let count = format::counted(count, "record", "records"); Text::made(format!("First {count}")) }

/// part: (missing)
pub static MISSING: Text = Text::fixed("(missing)");

/// label: New name
pub static NEW_NAME: Text = Text::fixed("New name");

/// error: The value must be JSON: text needs double quotes
pub static NOT_JSON_VALUE: Text = Text::fixed("The value must be JSON: text needs double quotes");

/// title: The record
pub static ONE_SAMPLE: Text = Text::fixed("The record");

/// error: The new name is one word, without dots or brackets
pub static ONE_WORD: Text = Text::fixed("The new name is one word, without dots or brackets");

/// action: Remove a field…
pub static REMOVE_FIELD: Text = Text::fixed("Remove a field…");

/// title: Remove a field
pub static REMOVE_TITLE: Text = Text::fixed("Remove a field");

/// action: Rename a field…
pub static RENAME_FIELD: Text = Text::fixed("Rename a field…");

/// title: Rename a field
pub static RENAME_TITLE: Text = Text::fixed("Rename a field");

/// status: Where a record has both fields, the one that had the new name before is removed
pub static SAME_NAME_GOES: Text = Text::fixed("Where a record has both fields, the one that had the new name before is removed");

/// label: New record
pub static SAMPLE_NEW: Text = Text::fixed("New record");

/// label: Record {number:number}
pub fn sample_number(number: u64) -> Text { let number = format::number(number); Text::made(format!("Record {number}")) }

/// action: Set a field…
pub static SET_FIELD: Text = Text::fixed("Set a field…");

/// title: Set a field
pub static SET_TITLE: Text = Text::fixed("Set a field");

/// status: {count:number} record above {limit:bytes} stays as it is | {count:number} records above {limit:bytes} stay as they are
pub fn too_large_stay(count: u64, limit: u64) -> Text { let is_one = count == 1; let count = format::number(count); let limit = format::bytes(limit); if is_one { Text::made(format!("{count} record above {limit} stays as it is")) } else { Text::made(format!("{count} records above {limit} stay as they are")) } }

/// label: Value as JSON
pub static VALUE_AS_JSON: Text = Text::fixed("Value as JSON");
