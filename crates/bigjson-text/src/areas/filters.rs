// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: Back-references such as \1 are not supported
pub static BACK_REFERENCES: Text = Text::fixed("Back-references such as \\1 are not supported");

/// error: This text has an escape that JSON does not allow
pub static BAD_ESCAPE: Text = Text::fixed("This text has an escape that JSON does not allow");

/// error: Expected "and" or "or" before {source}
pub fn expected_and_or_before(source: impl Display) -> Text { Text::made(format!("Expected \"and\" or \"or\" before {source}")) }

/// error: Expected "and" or "or" before "{source}"
pub fn expected_and_or_before_quoted(source: impl Display) -> Text { Text::made(format!("Expected \"and\" or \"or\" before \"{source}\"")) }

/// error: Expected a field name after "."
pub static EXPECTED_FIELD_NAME: Text = Text::fixed("Expected a field name after \".\"");

/// error: Expected a field or a value
pub static EXPECTED_FIELD_OR_VALUE: Text = Text::fixed("Expected a field or a value");

/// error: Expected a field path such as user.email
pub static EXPECTED_FIELD_PATH: Text = Text::fixed("Expected a field path such as user.email");

/// error: Expected a type or format after "{after}"
pub fn expected_kind_after(after: impl Display) -> Text { Text::made(format!("Expected a type or format after \"{after}\"")) }

/// error: Expected a list such as ["a", "b"] after "in"
pub static EXPECTED_LIST: Text = Text::fixed("Expected a list such as [\"a\", \"b\"] after \"in\"");

/// error: Expected a position such as [0], or [*]
pub static EXPECTED_POSITION: Text = Text::fixed("Expected a position such as [0], or [*]");

/// error: Expected a value after "{before}"
pub fn expected_value_after(before: impl Display) -> Text { Text::made(format!("Expected a value after \"{before}\"")) }

/// error: Expected a value in the list
pub static EXPECTED_VALUE_IN_LIST: Text = Text::fixed("Expected a value in the list");

/// error: The flag "{flag}" is not supported. Use i, m, s or x
pub fn flag_not_supported(flag: impl Display) -> Text { Text::made(format!("The flag \"{flag}\" is not supported. Use i, m, s or x")) }

/// error: "{name}" is written {signature}
pub fn function_signature(name: impl Display, signature: impl Display) -> Text { Text::made(format!("\"{name}\" is written {signature}")) }

/// error: The filter history is full. Remove a starred filter first.
pub static HISTORY_FULL: Text = Text::fixed("The filter history is full. Remove a starred filter first.");

/// error: Write ."{run}" for a field with a hyphen in its name, or put spaces around "-" to subtract
pub fn hyphen_in_name(run: impl Display) -> Text { Text::made(format!("Write .\"{run}\" for a field with a hyphen in its name, or put spaces around \"-\" to subtract")) }

/// error: Look-around such as (?=…) is not supported
pub static LOOK_AROUND: Text = Text::fixed("Look-around such as (?=…) is not supported");

/// error: "matches" needs a pattern such as /time ?out/i
pub static MATCHES_NEEDS_PATTERN: Text = Text::fixed("\"matches\" needs a pattern such as /time ?out/i");

/// error: Missing "{sign}"
pub fn missing(sign: impl Display) -> Text { Text::made(format!("Missing \"{sign}\"")) }

/// error: Missing closing quote
pub static MISSING_QUOTE: Text = Text::fixed("Missing closing quote");

/// error: Missing closing "/"
pub static MISSING_SLASH: Text = Text::fixed("Missing closing \"/\"");

/// error: "{name}" needs a field name
pub fn needs_field_name(name: impl Display) -> Text { Text::made(format!("\"{name}\" needs a field name")) }

/// error: "{name}" needs text, use "matches" for a pattern
pub fn needs_text_not_pattern(name: impl Display) -> Text { Text::made(format!("\"{name}\" needs text, use \"matches\" for a pattern")) }

/// error: This filter needs too much memory. Use fewer or simpler regular expressions.
pub static NEEDS_TOO_MUCH_MEMORY: Text = Text::fixed("This filter needs too much memory. Use fewer or simpler regular expressions.");

/// error: This condition is nested too deeply
pub static NESTED_TOO_DEEPLY: Text = Text::fixed("This condition is nested too deeply");

/// error: The open filters need too much memory. Clear one of them first.
pub static NO_ROOM: Text = Text::fixed("The open filters need too much memory. Clear one of them first.");

/// error: "{run}" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around "-" to subtract
pub fn not_a_date_or_number(run: impl Display) -> Text { Text::made(format!("\"{run}\" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around \"-\" to subtract")) }

/// error: "{source}" is not a real date
pub fn not_a_real_date(source: impl Display) -> Text { Text::made(format!("\"{source}\" is not a real date")) }

/// error: This regular expression is not valid
pub static PATTERN_NOT_VALID: Text = Text::fixed("This regular expression is not valid");

/// error: This regular expression is too large
pub static PATTERN_TOO_LARGE: Text = Text::fixed("This regular expression is too large");

/// error: This filter is too long
pub static TOO_LONG: Text = Text::fixed("This filter is too long");

/// error: This filter has more than {max:plain} regular expressions
pub fn too_many_patterns(max: u64) -> Text { Text::made(format!("This filter has more than {max} regular expressions")) }

/// error: These stages have more than {max:plain} regular expressions
pub fn too_many_stage_patterns(max: u64) -> Text { Text::made(format!("These stages have more than {max} regular expressions")) }

/// error: Unexpected "{sign}"
pub fn unexpected(sign: impl Display) -> Text { Text::made(format!("Unexpected \"{sign}\"")) }

/// error: Unknown field "{source}". Use {known}
pub fn unknown_field(known: impl Display, source: impl Display) -> Text { Text::made(format!("Unknown field \"{source}\". Use {known}")) }

/// error: Unknown function "{source}".
pub fn unknown_function(source: impl Display) -> Text { Text::made(format!("Unknown function \"{source}\".")) }

/// error: Unknown function "{source}". Did you mean "{meant}"?
pub fn unknown_function_meant(meant: impl Display, source: impl Display) -> Text { Text::made(format!("Unknown function \"{source}\". Did you mean \"{meant}\"?")) }

/// error: Unknown operator "{source}".
pub fn unknown_operator(source: impl Display) -> Text { Text::made(format!("Unknown operator \"{source}\".")) }

/// error: Unknown operator "{source}". Did you mean "{meant}"?
pub fn unknown_operator_meant(meant: impl Display, source: impl Display) -> Text { Text::made(format!("Unknown operator \"{source}\". Did you mean \"{meant}\"?")) }

/// error: Unknown type "{name}".
pub fn unknown_type(name: impl Display) -> Text { Text::made(format!("Unknown type \"{name}\".")) }

/// error: Unknown type "{name}". Did you mean "{meant}"?
pub fn unknown_type_meant(meant: impl Display, name: impl Display) -> Text { Text::made(format!("Unknown type \"{name}\". Did you mean \"{meant}\"?")) }

/// error: This ")" has no matching "("
pub static UNMATCHED_PARENTHESIS: Text = Text::fixed("This \")\" has no matching \"(\"");
