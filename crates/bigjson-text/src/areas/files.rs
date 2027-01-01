// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// reason: it is a folder
pub static A_FOLDER: Text = Text::fixed("it is a folder");

/// error: This record is no longer there
pub static BAD_ID: Text = Text::fixed("This record is no longer there");

/// error: The file cannot be read: {reason:system}
pub fn cannot_be_read(reason: impl Display) -> Text { Text::made(format!("The file cannot be read: {reason}")) }

/// error: {path} cannot be written: {reason:system}
pub fn cannot_be_written(path: impl Display, reason: impl Display) -> Text { Text::made(format!("{path} cannot be written: {reason}")) }

/// error: The file changed since it was opened
pub static CHANGED: Text = Text::fixed("The file changed since it was opened");

/// error: This file is {found}. bigjson reads UTF-8 only.
pub fn encoding(found: impl Display) -> Text { Text::made(format!("This file is {found}. bigjson reads UTF-8 only.")) }

/// error: {path} exists
pub fn exists(path: impl Display) -> Text { Text::made(format!("{path} exists")) }

/// error: Something went wrong while filtering
pub static FAULT: Text = Text::fixed("Something went wrong while filtering");

/// error: This file is not open
pub static FILE_NOT_OPEN: Text = Text::fixed("This file is not open");

/// error: This page is on another system than bigjson, so the folder cannot be shown here
pub static FOLDER_ELSEWHERE: Text = Text::fixed("This page is on another system than bigjson, so the folder cannot be shown here");

/// error: The system cannot open the folder {path}
pub fn folder_not_opened(path: impl Display) -> Text { Text::made(format!("The system cannot open the folder {path}")) }

/// error: This file is a copy that bigjson keeps in a folder of its own
pub static FOLDER_OF_COPIES: Text = Text::fixed("This file is a copy that bigjson keeps in a folder of its own");

/// error: The folder does not answer. Is its disk still connected?
pub static FOLDER_SILENT: Text = Text::fixed("The folder does not answer. Is its disk still connected?");

/// error: {path} is a folder
pub fn is_folder(path: impl Display) -> Text { Text::made(format!("{path} is a folder")) }

/// reason: it leads to something that has no name
pub static LEADS_TO_NO_NAME: Text = Text::fixed("it leads to something that has no name");

/// error: The system lets bigjson open no more files, so {count:number} of them was left out. On macOS and Linux, "ulimit -n" with a higher number before the start allows more. | The system lets bigjson open no more files, so {count:number} of them were left out. On macOS and Linux, "ulimit -n" with a higher number before the start allows more.
pub fn left_out(count: u64) -> Text { let is_one = count == 1; let count = format::number(count); if is_one { Text::made(format!("The system lets bigjson open no more files, so {count} of them was left out. On macOS and Linux, \"ulimit -n\" with a higher number before the start allows more.")) } else { Text::made(format!("The system lets bigjson open no more files, so {count} of them were left out. On macOS and Linux, \"ulimit -n\" with a higher number before the start allows more.")) } }

/// error: Not opened: a link leads out of the project now
pub static LINK_LEADS_OUT: Text = Text::fixed("Not opened: a link leads out of the project now");

/// error: This list is no longer there
pub static LIST_GONE: Text = Text::fixed("This list is no longer there");

/// error: This list is not open
pub static LIST_NOT_OPEN: Text = Text::fixed("This list is not open");

/// error: Not opened: somebody else made this session
pub static MADE_BY_ANOTHER: Text = Text::fixed("Not opened: somebody else made this session");

/// reason: another file took the place of the new one
pub static NEW_FILE_DISPLACED: Text = Text::fixed("another file took the place of the new one");

/// error: This system has no program that opens a folder
pub static NO_FOLDER_PROGRAM: Text = Text::fixed("This system has no program that opens a folder");

/// error: The system lets bigjson open no more files
pub static NO_HANDLES: Text = Text::fixed("The system lets bigjson open no more files");

/// error: {path} is no longer there
pub fn no_longer_there(path: impl Display) -> Text { Text::made(format!("{path} is no longer there")) }

/// error: You are not allowed to read {path}
pub fn no_permission(path: impl Display) -> Text { Text::made(format!("You are not allowed to read {path}")) }

/// error: There is not enough space for {path}
pub fn no_space(path: impl Display) -> Text { Text::made(format!("There is not enough space for {path}")) }

/// error: No file at {path}
pub fn not_found(path: impl Display) -> Text { Text::made(format!("No file at {path}")) }

/// reason: it is not a regular file
pub static NOT_REGULAR: Text = Text::fixed("it is not a regular file");

/// part: not text
pub static NOT_TEXT: Text = Text::fixed("not text");

/// error: bigjson opens only the first {max:number} files. The others were left out.
pub fn only_first(max: u64) -> Text { let max = format::number(max); Text::made(format!("bigjson opens only the first {max} files. The others were left out.")) }

/// reason: it has no key and value
pub static SETTING_NO_KEY: Text = Text::fixed("it has no key and value");

/// reason: it cannot be written as JSON
pub static SETTING_NOT_JSON: Text = Text::fixed("it cannot be written as JSON");

/// error: The setting cannot be saved: {reason:text}
pub fn setting_not_stored(reason: &Text) -> Text { Text::made(format!("The setting cannot be saved: {reason}")) }

/// warning: Your settings cannot be read, so the defaults are used: {reason:system}
pub fn settings_unreadable(reason: impl Display) -> Text { Text::made(format!("Your settings cannot be read, so the defaults are used: {reason}")) }

/// error: The request was stopped
pub static STOPPED: Text = Text::fixed("The request was stopped");

/// error: This tab is not open
pub static TAB_NOT_OPEN: Text = Text::fixed("This tab is not open");

/// error: This is too large: {bytes:text}. The limit is {limit:text}.
pub fn too_large(bytes: &Text, limit: &Text) -> Text { Text::made(format!("This is too large: {bytes}. The limit is {limit}.")) }

/// error: Too many lists are open in this tab. Close some files.
pub static TOO_MANY_VIEWS: Text = Text::fixed("Too many lists are open in this tab. Close some files.");
