// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// label: record ≈{number:number}
pub fn about(number: u64) -> Text { let number = format::number(number); Text::made(format!("record ≈{number}")) }

/// error: The browser did not allow copying
pub static COPY_REFUSED: Text = Text::fixed("The browser did not allow copying");

/// error: No file is open.
pub static NO_FILE_OPEN: Text = Text::fixed("No file is open.");

/// error: These records are not open.
pub static NOT_OPEN: Text = Text::fixed("These records are not open.");

/// notification: This part is shown as soon as the file has been read so far.
pub static NOT_READ_YET: Text = Text::fixed("This part is shown as soon as the file has been read so far.");

/// error: This can be opened as soon as the number of the record is known.
pub static NUMBER_UNKNOWN: Text = Text::fixed("This can be opened as soon as the number of the record is known.");

/// label: record {number:number}
pub fn numbered(number: u64) -> Text { let number = format::number(number); Text::made(format!("record {number}")) }

/// error: Only an array or an object can be opened on its own.
pub static ONLY_CONTAINER: Text = Text::fixed("Only an array or an object can be opened on its own.");

/// error: This part of the file is gone.
pub static PART_GONE: Text = Text::fixed("This part of the file is gone.");

/// action: Unfold fully
pub static UNFOLD_FULLY: Text = Text::fixed("Unfold fully");

/// label: record
pub static UNNUMBERED: Text = Text::fixed("record");
