// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: No file is open.
pub static NO_FILE_OPEN: Text = Text::fixed("No file is open.");

/// error: These records are not open.
pub static NOT_OPEN: Text = Text::fixed("These records are not open.");

/// label: record {number:number}
pub fn numbered(number: u64) -> Text { let number = format::number(number); Text::made(format!("record {number}")) }

/// action: Unfold fully
pub static UNFOLD_FULLY: Text = Text::fixed("Unfold fully");

/// label: record
pub static UNNUMBERED: Text = Text::fixed("record");
