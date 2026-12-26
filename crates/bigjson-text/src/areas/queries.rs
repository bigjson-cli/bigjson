// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: Missing closing "`"
pub static MISSING_BACKQUOTE: Text = Text::fixed("Missing closing \"`\"");

/// error: Missing closing "* /"
pub static MISSING_COMMENT_END: Text = Text::fixed("Missing closing \"*/\"");

/// error: Missing closing quote
pub static MISSING_QUOTE: Text = Text::fixed("Missing closing quote");

/// error: Missing closing "/"
pub static MISSING_SLASH: Text = Text::fixed("Missing closing \"/\"");

/// error: "{run}" is not a number. Write it as JSON does: 1, 0.5, 1e3
pub fn not_a_number(run: impl Display) -> Text { Text::made(format!("\"{run}\" is not a number. Write it as JSON does: 1, 0.5, 1e3")) }

/// error: "{number}" is too large for a number
pub fn number_too_large(number: impl Display) -> Text { Text::made(format!("\"{number}\" is too large for a number")) }

/// error: This regular expression is too large
pub static PATTERN_TOO_LARGE: Text = Text::fixed("This regular expression is too large");

/// error: A text in quotes ends with its line. Write \n, or use backquotes
pub static TEXT_ENDS_WITH_LINE: Text = Text::fixed("A text in quotes ends with its line. Write \\n, or use backquotes");

/// error: This query has more than {max:plain} regular expressions
pub fn too_many_patterns(max: u64) -> Text { Text::made(format!("This query has more than {max} regular expressions")) }

/// error: Unexpected "{sign}"
pub fn unexpected(sign: impl Display) -> Text { Text::made(format!("Unexpected \"{sign}\"")) }

/// error: This text has an escape that is not known
pub static UNKNOWN_ESCAPE: Text = Text::fixed("This text has an escape that is not known");
