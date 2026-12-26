// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// reader: Pending changes
pub static BAR: Text = Text::fixed("Pending changes");

/// action: Changes
pub static CHANGES: Text = Text::fixed("Changes");

/// action: Discard all
pub static DISCARD_ALL: Text = Text::fixed("Discard all");

/// action: Redo
pub static REDO: Text = Text::fixed("Redo");

/// action: Save
pub static SAVE: Text = Text::fixed("Save");

/// action: Stop
pub static STOP_SAVING: Text = Text::fixed("Stop");

/// action: Undo
pub static UNDO: Text = Text::fixed("Undo");
