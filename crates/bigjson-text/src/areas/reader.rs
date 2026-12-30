// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// reader: About record {number:number}
pub fn about_record(number: u64) -> Text { let number = format::number(number); Text::made(format!("About record {number}")) }

/// reader: {name:text}, end
pub fn end(name: &Text) -> Text { Text::made(format!("{name}, end")) }

/// reader: {name:text}, collapsed
pub fn folded(name: &Text) -> Text { Text::made(format!("{name}, collapsed")) }

/// reader: {name:text}, collapsed, {count:item}
pub fn folded_items(count: u64, name: &Text) -> Text { let count = format::counted(count, "item", "items"); Text::made(format!("{name}, collapsed, {count}")) }

/// reader: {name:text}, collapsed, {count:key}
pub fn folded_keys(count: u64, name: &Text) -> Text { let count = format::counted(count, "key", "keys"); Text::made(format!("{name}, collapsed, {count}")) }

/// reader: {file:data}, {line:text}
pub fn in_file(file: impl Display, line: &Text) -> Text { Text::made(format!("{file}, {line}")) }

/// reader: {name:text}, a text of {size:bytes}
pub fn long_text(name: &Text, size: u64) -> Text { let size = format::bytes(size); Text::made(format!("{name}, a text of {size}")) }

/// reader: {record:text}, not valid JSON
pub fn not_json(record: &Text) -> Text { Text::made(format!("{record}, not valid JSON")) }

/// reader: {record:text}, not valid JSON: {reason:text}
pub fn not_json_because(reason: &Text, record: &Text) -> Text { Text::made(format!("{record}, not valid JSON: {reason}")) }

/// reader: Record {number:number}
pub fn record(number: u64) -> Text { let number = format::number(number); Text::made(format!("Record {number}")) }

/// reader: {record:text}, {key}
pub fn record_with_key(key: impl Display, record: &Text) -> Text { Text::made(format!("{record}, {key}")) }

/// reader: Record
pub static RECORD_WITHOUT_NUMBER: Text = Text::fixed("Record");

/// reader: {name:text}, expanded
pub fn unfolded(name: &Text) -> Text { Text::made(format!("{name}, expanded")) }

/// reader: {name:text}, expanded, {count:item}
pub fn unfolded_items(count: u64, name: &Text) -> Text { let count = format::counted(count, "item", "items"); Text::made(format!("{name}, expanded, {count}")) }

/// reader: {name:text}, expanded, {count:key}
pub fn unfolded_keys(count: u64, name: &Text) -> Text { let count = format::counted(count, "key", "keys"); Text::made(format!("{name}, expanded, {count}")) }

/// reader: {name:text}: {value}
pub fn value(name: &Text, value: impl Display) -> Text { Text::made(format!("{name}: {value}")) }
