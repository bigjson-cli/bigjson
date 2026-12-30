// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// reason: item {number:plain} must be a path, or an object with "path" and, if wanted, "as": "json" or "jsonl"
pub fn bad_entry(number: u64) -> Text { Text::made(format!("item {number} must be a path, or an object with \"path\" and, if wanted, \"as\": \"json\" or \"jsonl\"")) }

/// reason: it is larger than {limit:bytes}
pub fn list_too_large(limit: u64) -> Text { let limit = format::bytes(limit); Text::made(format!("it is larger than {limit}")) }

/// reason: it names no files
pub static NAMES_NO_FILES: Text = Text::fixed("it names no files");

/// error: The path does not end with the name of a file
pub static NO_FILE_NAME: Text = Text::fixed("The path does not end with the name of a file");

/// error: No JSON or JSONL files in {path}
pub fn no_json_files(path: impl Display) -> Text { Text::made(format!("No JSON or JSONL files in {path}")) }

/// reason: it is not a file
pub static NOT_A_FILE: Text = Text::fixed("it is not a file");

/// error: {path} is not a folder
pub fn not_a_folder(path: impl Display) -> Text { Text::made(format!("{path} is not a folder")) }

/// error: The piped data is not a list of paths: {reason:system}
pub fn not_a_list(reason: impl Display) -> Text { Text::made(format!("The piped data is not a list of paths: {reason}")) }

/// error: {path} is not a manifest: {reason:system}
pub fn not_a_manifest(path: impl Display, reason: impl Display) -> Text { Text::made(format!("{path} is not a manifest: {reason}")) }

/// reason: it is not an array
pub static NOT_AN_ARRAY: Text = Text::fixed("it is not an array");

/// reason: it is not JSON ({error:system})
pub fn not_json(error: impl Display) -> Text { Text::made(format!("it is not JSON ({error})")) }

/// reason: it is not UTF-8
pub static NOT_UTF8: Text = Text::fixed("it is not UTF-8");

/// error: {path} is outside the folders given with --root
pub fn outside_root(path: impl Display) -> Text { Text::made(format!("{path} is outside the folders given with --root")) }

/// error: The path is too long
pub static TOO_LONG: Text = Text::fixed("The path is too long");
