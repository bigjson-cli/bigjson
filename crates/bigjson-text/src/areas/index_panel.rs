// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// action: Add
pub static ADD: Text = Text::fixed("Add");

/// part: building {percent:plain}%
pub fn building(percent: u64) -> Text { Text::made(format!("building {percent}%")) }

/// status: {state:text}. The built part is used.
pub fn built_part_used(state: &Text) -> Text { Text::made(format!("{state}. The built part is used.")) }

/// status: {count:plain} of {max:plain}
pub fn count(count: u64, max: u64) -> Text { Text::made(format!("{count} of {max}")) }

/// hint: An index makes filters on its field fast, also when the file is larger than your memory. Filters that search the whole record do not use it.
pub static EXPLANATION: Text = Text::fixed("An index makes filters on its field fast, also when the file is larger than your memory. Filters that search the whole record do not use it.");

/// label: Field to index
pub static FIELD_TO_INDEX: Text = Text::fixed("Field to index");

/// label: Fields
pub static FIELDS: Text = Text::fixed("Fields");

/// action: Continue
pub static GO_ON: Text = Text::fixed("Continue");

/// action: Index this field
pub static INDEX_THIS_FIELD: Text = Text::fixed("Index this field");

/// status: Indexed
pub static INDEXED: Text = Text::fixed("Indexed");

/// status: Indexing {percent:plain}%
pub fn indexing_field(percent: u64) -> Text { Text::made(format!("Indexing {percent}%")) }

/// part: indexing {path} {percent:plain}%
pub fn indexing_path(path: impl Display, percent: u64) -> Text { Text::made(format!("indexing {path} {percent}%")) }

/// notification: {path} is indexed
pub fn is_indexed(path: impl Display) -> Text { Text::made(format!("{path} is indexed")) }

/// hint: {list} is indexed: {field} is a part of it
pub fn list_is_indexed(field: impl Display, list: impl Display) -> Text { Text::made(format!("{list} is indexed: {field} is a part of it")) }

/// reader: More for {path}
pub fn more_for(path: impl Display) -> Text { Text::made(format!("More for {path}")) }

/// error: The index was not built
pub static NOT_BUILT: Text = Text::fixed("The index was not built");

/// part: ready
pub static READY: Text = Text::fixed("ready");

/// action: Rebuild
pub static REBUILD: Text = Text::fixed("Rebuild");

/// action: Rebuild all…
pub static REBUILD_ALL: Text = Text::fixed("Rebuild all…");

/// warning: bigjson reads the whole file again. Do this when the file was changed and its records or counts look wrong.
pub static REBUILD_TEXT: Text = Text::fixed("bigjson reads the whole file again. Do this when the file was changed and its records or counts look wrong.");

/// question: Rebuild the indexes of {name}?
pub fn rebuild_title(name: impl Display) -> Text { Text::made(format!("Rebuild the indexes of {name}?")) }

/// label: Where each record starts
pub static RECORD_STARTS: Text = Text::fixed("Where each record starts");

/// label: Records
pub static RECORDS: Text = Text::fixed("Records");

/// action: Stop
pub static STOP: Text = Text::fixed("Stop");

/// part: stopped at {percent:plain}%
pub fn stopped_at(percent: u64) -> Text { Text::made(format!("stopped at {percent}%")) }

/// title: Indexes
pub static TITLE: Text = Text::fixed("Indexes");

/// part: today, {time}
pub fn today_at(time: impl Display) -> Text { Text::made(format!("today, {time}")) }

/// empty: Nothing is known about the indexes yet
pub static UNKNOWN: Text = Text::fixed("Nothing is known about the indexes yet");

/// status: {used:bytes} of {max:bytes} used
pub fn used(max: u64, used: u64) -> Text { let max = format::bytes(max); let used = format::bytes(used); Text::made(format!("{used} of {max} used")) }

/// part: yesterday, {time}
pub fn yesterday_at(time: impl Display) -> Text { Text::made(format!("yesterday, {time}")) }
