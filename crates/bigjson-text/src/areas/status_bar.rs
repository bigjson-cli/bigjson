// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// notification: Copied
pub static COPIED: Text = Text::fixed("Copied");

/// part: counted in {elapsed:seconds}
pub fn counted_in(elapsed: u64) -> Text { let elapsed = format::seconds(elapsed); Text::made(format!("counted in {elapsed}")) }

/// status: Counting… {percent:plain}%
pub fn counting(percent: u64) -> Text { Text::made(format!("Counting… {percent}%")) }

/// hint: Answered from the index on {fields}
pub fn from_index_on(fields: impl Display) -> Text { Text::made(format!("Answered from the index on {fields}")) }

/// hint: Answered from indexes
pub static FROM_INDEXES: Text = Text::fixed("Answered from indexes");

/// hint: Answered from the indexes on {fields}
pub fn from_indexes_on(fields: impl Display) -> Text { Text::made(format!("Answered from the indexes on {fields}")) }

/// error: Enter a number, a percentage, first or last
pub static GO_BAD: Text = Text::fixed("Enter a number, a percentage, first or last");

/// hint: A record number, a percentage, first or last
pub static GO_HINT: Text = Text::fixed("A record number, a percentage, first or last");

/// hint: A record number up to {count:number} in {file:data}, or a percentage, first or last of these {files:number} files
pub fn go_hint_in_files(count: u64, file: impl Display, files: u64) -> Text { let count = format::number(count); let files = format::number(files); Text::made(format!("A record number up to {count} in {file}, or a percentage, first or last of these {files} files")) }

/// hint: A record number in {file:data}, or a percentage, first or last of these {files:number} files
pub fn go_hint_in_files_unread(file: impl Display, files: u64) -> Text { let files = format::number(files); Text::made(format!("A record number in {file}, or a percentage, first or last of these {files} files")) }

/// hint: A record number up to {count:number}, a percentage, first or last
pub fn go_hint_up_to(count: u64) -> Text { let count = format::number(count); Text::made(format!("A record number up to {count}, a percentage, first or last")) }

/// placeholder: 1204331, 60%, first or last
pub static GO_PLACEHOLDER: Text = Text::fixed("1204331, 60%, first or last");

/// reader: Go to
pub static GO_TO: Text = Text::fixed("Go to");

/// reader: Go to record
pub static GO_TO_RECORD: Text = Text::fixed("Go to record");

/// action: Index {field}
pub fn index_field(field: impl Display) -> Text { Text::made(format!("Index {field}")) }

/// action: Index {count:number} fields
pub fn index_fields(count: u64) -> Text { let count = format::number(count); Text::made(format!("Index {count} fields")) }

/// status: · index
pub static INDEX_MARK: Text = Text::fixed("· index");

/// part: indexed
pub static INDEXED: Text = Text::fixed("indexed");

/// part: indexing
pub static INDEXING: Text = Text::fixed("indexing");

/// part: indexing {percent:plain}%
pub fn indexing_percent(percent: u64) -> Text { Text::made(format!("indexing {percent}%")) }

/// status: Looking for record {number:number}…
pub fn looking_for(number: u64) -> Text { let number = format::number(number); Text::made(format!("Looking for record {number}…")) }

/// status: {count:match}
pub fn matches(count: u64) -> Text { let count = format::counted(count, "match", "matches"); Text::made(count) }

/// status: Key number ≈{number:number} · {share:percent}
pub fn member_about(number: u64, share: f64) -> Text { let number = format::number(number); let share = format::percent(share); Text::made(format!("Key number ≈{number} · {share}")) }

/// status: Key number {number:number} · {share:percent}
pub fn member_at(number: u64, share: f64) -> Text { let number = format::number(number); let share = format::percent(share); Text::made(format!("Key number {number} · {share}")) }

/// status: {count:key}
pub fn members(count: u64) -> Text { let count = format::counted(count, "key", "keys"); Text::made(count) }

/// status: Record ≈{number:number} · {share:percent}
pub fn record_about(number: u64, share: f64) -> Text { let number = format::number(number); let share = format::percent(share); Text::made(format!("Record ≈{number} · {share}")) }

/// status: Record {number:number} · {share:percent}
pub fn record_at(number: u64, share: f64) -> Text { let number = format::number(number); let share = format::percent(share); Text::made(format!("Record {number} · {share}")) }

/// status: {count:record}
pub fn records(count: u64) -> Text { let count = format::counted(count, "record", "records"); Text::made(count) }

/// notification: Session {name} was opened in another tab
pub fn session_elsewhere(name: impl Display) -> Text { Text::made(format!("Session {name} was opened in another tab")) }

/// status: Counting stopped at {share:percent0}
pub fn stopped_at(share: f64) -> Text { let share = format::percent0(share); Text::made(format!("Counting stopped at {share}")) }

/// status: {count:record} untested
pub fn too_large(count: u64) -> Text { let count = format::counted(count, "record", "records"); Text::made(format!("{count} untested")) }

/// status: Some matches are not marked
pub static UNMARKED: Text = Text::fixed("Some matches are not marked");
