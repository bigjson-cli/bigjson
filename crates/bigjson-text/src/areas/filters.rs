// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: This text has an escape that JSON does not allow
pub static BAD_ESCAPE: Text = Text::fixed("This text has an escape that JSON does not allow");

/// error: Write ."{run}" for a field with a hyphen in its name, or put spaces around "-" to subtract
pub fn hyphen_in_name(run: impl Display) -> Text { Text::made(format!("Write .\"{run}\" for a field with a hyphen in its name, or put spaces around \"-\" to subtract")) }

/// error: Missing closing quote
pub static MISSING_QUOTE: Text = Text::fixed("Missing closing quote");

/// error: Missing closing "/"
pub static MISSING_SLASH: Text = Text::fixed("Missing closing \"/\"");

/// error: "{run}" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around "-" to subtract
pub fn not_a_date_or_number(run: impl Display) -> Text { Text::made(format!("\"{run}\" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around \"-\" to subtract")) }

/// error: This filter has more than {max:plain} regular expressions
pub fn too_many_patterns(max: u64) -> Text { Text::made(format!("This filter has more than {max} regular expressions")) }

/// error: Unexpected "{sign}"
pub fn unexpected(sign: impl Display) -> Text { Text::made(format!("Unexpected \"{sign}\"")) }
