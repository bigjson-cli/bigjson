// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// label: All files
pub static ALL_FILES: Text = Text::fixed("All files");

/// reader: Files
pub static FILES: Text = Text::fixed("Files");

/// hint: Only the first {count:plain} entries are shown.
pub fn first_entries(count: u64) -> Text { Text::made(format!("Only the first {count} entries are shown.")) }

/// reader: Folder
pub static FOLDER: Text = Text::fixed("Folder");

/// label: JSON files
pub static JSON_FILES: Text = Text::fixed("JSON files");

/// action: Open {count:plain} files
pub fn open_count(count: u64) -> Text { Text::made(format!("Open {count} files")) }

/// action: Open file
pub static OPEN_FILE: Text = Text::fixed("Open file");

/// title: Open files
pub static OPEN_TITLE: Text = Text::fixed("Open files");

/// label: Recent
pub static RECENT: Text = Text::fixed("Recent");

/// error: bigjson is still opening this file. Try again in a moment.
pub static STILL_OPENING: Text = Text::fixed("bigjson is still opening this file. Try again in a moment.");

/// reader: Which files
pub static WHICH_FILES: Text = Text::fixed("Which files");
