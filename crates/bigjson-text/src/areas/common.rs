// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// action: Cancel
pub static CANCEL: Text = Text::fixed("Cancel");

/// action: Close
pub static CLOSE: Text = Text::fixed("Close");

/// error: The connection to bigjson was lost
pub static CONNECTION_LOST: Text = Text::fixed("The connection to bigjson was lost");

/// action: Create
pub static CREATE: Text = Text::fixed("Create");

/// action: Delete
pub static DO_DELETE: Text = Text::fixed("Delete");

/// action: Download
pub static DOWNLOAD: Text = Text::fixed("Download");

/// action: Duplicate
pub static DUPLICATE: Text = Text::fixed("Duplicate");

/// action: Continue
pub static GO_AHEAD: Text = Text::fixed("Continue");

/// label: More
pub static MORE: Text = Text::fixed("More");

/// label: Name
pub static NAME: Text = Text::fixed("Name");

/// action: Open
pub static OPEN: Text = Text::fixed("Open");

/// status: Opening {name}…
pub fn opening(name: impl Display) -> Text { Text::made(format!("Opening {name}…")) }

/// action: Rename
pub static RENAME: Text = Text::fixed("Rename");

/// action: Save
pub static SAVE: Text = Text::fixed("Save");

/// action: Stop
pub static STOP: Text = Text::fixed("Stop");

/// action: Try again
pub static TRY_AGAIN: Text = Text::fixed("Try again");
