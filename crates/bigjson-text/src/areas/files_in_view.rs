// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// hint: Add to the view
pub static ADD_TO_VIEW: Text = Text::fixed("Add to the view");

/// action: All files
pub static ALL_FILES: Text = Text::fixed("All files");

/// reader: All files in view
pub static ALL_IN_VIEW: Text = Text::fixed("All files in view");

/// title: All {files:number} files
pub fn all_title(files: u64) -> Text { let files = format::number(files); Text::made(format!("All {files} files")) }

/// status: {here:text} · {count:number} out of view
pub fn and_out_of_view(count: u64, here: &Text) -> Text { let count = format::number(count); Text::made(format!("{here} · {count} out of view")) }

/// hint: Back to the files before
pub static BACK: Text = Text::fixed("Back to the files before");

/// title: Fields of {files:number} files
pub fn fields_of(files: u64) -> Text { let files = format::number(files); Text::made(format!("Fields of {files} files")) }

/// error: {file:data} cannot be shown: {reason:text}
pub fn file_failed(file: impl Display, reason: &Text) -> Text { Text::made(format!("{file} cannot be shown: {reason}")) }

/// title: File
pub static FILE_HEADING: Text = Text::fixed("File");

/// title: {files:number} files
pub fn files_title(files: u64) -> Text { let files = format::number(files); Text::made(format!("{files} files")) }

/// reader: {file:data} in view
pub fn in_view_name(file: impl Display) -> Text { Text::made(format!("{file} in view")) }

/// hint: In view
pub static IS_IN_VIEW: Text = Text::fixed("In view");

/// status: {file:data} · key number {number:number}
pub fn key_of(file: impl Display, number: u64) -> Text { let number = format::number(number); Text::made(format!("{file} · key number {number}")) }

/// part: {count:number} match
pub fn matched(count: u64) -> Text { let count = format::number(count); Text::made(format!("{count} match")) }

/// part: {count:number} match · {size:bytes}
pub fn matches_with_size(count: u64, size: u64) -> Text { let count = format::number(count); let size = format::bytes(size); Text::made(format!("{count} match · {size}")) }

/// status: {count:number} more change in a file out of view | {count:number} more changes in files out of view
pub fn more_out_of_view(count: u64) -> Text { let is_one = count == 1; let count = format::number(count); if is_one { Text::made(format!("{count} more change in a file out of view")) } else { Text::made(format!("{count} more changes in files out of view")) } }

/// part: cannot be counted
pub static NOT_COUNTED: Text = Text::fixed("cannot be counted");

/// status: One file always stays in view
pub static ONE_STAYS: Text = Text::fixed("One file always stays in view");

/// status: {count:number} change in a file out of view | {count:number} changes in files out of view
pub fn out_of_view(count: u64) -> Text { let is_one = count == 1; let count = format::number(count); if is_one { Text::made(format!("{count} change in a file out of view")) } else { Text::made(format!("{count} changes in files out of view")) } }

/// status: {file:data} · record {number:number}
pub fn record_of(file: impl Display, number: u64) -> Text { let number = format::number(number); Text::made(format!("{file} · record {number}")) }

/// hint: Remove from the view
pub static REMOVE_FROM_VIEW: Text = Text::fixed("Remove from the view");

/// hint: View all files
pub static VIEW_ALL: Text = Text::fixed("View all files");

/// hint: View only this file
pub static VIEW_ONLY: Text = Text::fixed("View only this file");
