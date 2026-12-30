// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: The connection to bigjson was lost during the copy
pub static CONNECTION_LOST: Text = Text::fixed("The connection to bigjson was lost during the copy");

/// hint: Changes go to the copy, not to your file
pub static COPY_NOTE: Text = Text::fixed("Changes go to the copy, not to your file");

/// error: The copy was stopped
pub static COPY_STOPPED: Text = Text::fixed("The copy was stopped");

/// status: Copying…
pub static COPYING: Text = Text::fixed("Copying…");

/// action: Done
pub static DONE: Text = Text::fixed("Done");

/// status: Found: 
pub static FOUND: Text = Text::fixed("Found: ");

/// reader: Full path
pub static FULL_PATH: Text = Text::fixed("Full path");

/// status: Locating {name} on the disk…
pub fn locating(name: impl Display) -> Text { Text::made(format!("Locating {name} on the disk…")) }

/// action: None of these
pub static NONE_OF_THESE: Text = Text::fixed("None of these");

/// error: This file cannot be found. Browsers do not reveal where a dropped file lives.
pub static NOT_FOUND: Text = Text::fixed("This file cannot be found. Browsers do not reveal where a dropped file lives.");

/// action: Not this file
pub static NOT_THIS_FILE: Text = Text::fixed("Not this file");

/// action: Open a copy (needs {size:bytes} free)
pub fn open_copy(size: u64) -> Text { let size = format::bytes(size); Text::made(format!("Open a copy (needs {size} free)")) }

/// action: Open
pub static OPEN_FILE: Text = Text::fixed("Open");

/// title: Opening the dropped file
pub static OPENING_DROPPED_FILE: Text = Text::fixed("Opening the dropped file");

/// title: Opening {count:number} dropped files
pub fn opening_dropped_files(count: u64) -> Text { let count = format::number(count); Text::made(format!("Opening {count} dropped files")) }

/// status: Opening {path}…
pub fn opening_path(path: impl Display) -> Text { Text::made(format!("Opening {path}…")) }

/// placeholder: Paste its full path
pub static PATH_PLACEHOLDER: Text = Text::fixed("Paste its full path");

/// error: bigjson refused the copy (status {status:plain})
pub fn refused(status: u64) -> Text { Text::made(format!("bigjson refused the copy (status {status})")) }

/// question: Several files fit. Which one is it?
pub static SEVERAL_FIT: Text = Text::fixed("Several files fit. Which one is it?");
