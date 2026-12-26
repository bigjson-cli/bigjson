// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: The path does not end with the name of a file
pub static NO_FILE_NAME: Text = Text::fixed("The path does not end with the name of a file");

/// error: {path} is outside the folders given with --root
pub fn outside_root(path: impl Display) -> Text { Text::made(format!("{path} is outside the folders given with --root")) }

/// error: The path is too long
pub static TOO_LONG: Text = Text::fixed("The path is too long");
