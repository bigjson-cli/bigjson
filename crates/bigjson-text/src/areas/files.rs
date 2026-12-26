// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: There is no record or value at {place}
pub fn bad_id(place: impl Display) -> Text { Text::made(format!("There is no record or value at {place}")) }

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

/// error: {path} is a folder
pub fn is_folder(path: impl Display) -> Text { Text::made(format!("{path} is a folder")) }

/// error: This list is no longer there
pub static LIST_GONE: Text = Text::fixed("This list is no longer there");

/// error: This list is not open
pub static LIST_NOT_OPEN: Text = Text::fixed("This list is not open");

/// error: You may not read {path}
pub fn no_permission(path: impl Display) -> Text { Text::made(format!("You may not read {path}")) }

/// error: There is not enough space for {path}
pub fn no_space(path: impl Display) -> Text { Text::made(format!("There is not enough space for {path}")) }

/// error: No file at {path}
pub fn not_found(path: impl Display) -> Text { Text::made(format!("No file at {path}")) }

/// error: This {what} is not open
pub fn not_open(what: impl Display) -> Text { Text::made(format!("This {what} is not open")) }

/// reason: it has no key and value
pub static SETTING_NO_KEY: Text = Text::fixed("it has no key and value");

/// reason: it cannot be written as JSON
pub static SETTING_NOT_JSON: Text = Text::fixed("it cannot be written as JSON");

/// error: The setting could not be stored: {reason:text}
pub fn setting_not_stored(reason: &Text) -> Text { Text::made(format!("The setting could not be stored: {reason}")) }

/// warning: Your settings cannot be read, so the defaults are used: {reason:system}
pub fn settings_unreadable(reason: impl Display) -> Text { Text::made(format!("Your settings cannot be read, so the defaults are used: {reason}")) }

/// error: This was cancelled
pub static STOPPED: Text = Text::fixed("This was cancelled");

/// error: This tab is not open
pub static TAB_NOT_OPEN: Text = Text::fixed("This tab is not open");

/// error: This has {bytes:plain} bytes. The limit is {limit:plain} bytes.
pub fn too_large(bytes: u64, limit: u64) -> Text { Text::made(format!("This has {bytes} bytes. The limit is {limit} bytes.")) }
