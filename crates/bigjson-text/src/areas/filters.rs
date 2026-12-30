// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// part: a value of each item, added
pub static ADDS_UP: Text = Text::fixed("a value of each item, added");

/// error: Back-references such as \1 are not supported
pub static BACK_REFERENCES: Text = Text::fixed("Back-references such as \\1 are not supported");

/// error: This text has an escape that JSON does not allow
pub static BAD_ESCAPE: Text = Text::fixed("This text has an escape that JSON does not allow");

/// part: both must pass
pub static BOTH_MUST_PASS: Text = Text::fixed("both must pass");

/// part: either may pass
pub static EITHER_MAY_PASS: Text = Text::fixed("either may pass");

/// part: every item passes
pub static EVERY_ELEMENT: Text = Text::fixed("every item passes");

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

/// part: false for broken records
pub static FALSE_FOR_BROKEN: Text = Text::fixed("false for broken records");

/// part: the field is absent
pub static FIELD_ABSENT: Text = Text::fixed("the field is absent");

/// part: the field is present
pub static FIELD_PRESENT: Text = Text::fixed("the field is present");

/// error: The flag "{flag}" is not supported. Use i, m, s or x.
pub fn flag_not_supported(flag: impl Display) -> Text { Text::made(format!("The flag \"{flag}\" is not supported. Use i, m, s or x.")) }

/// error: "{name}" is written {signature}
pub fn function_signature(name: impl Display, signature: impl Display) -> Text { Text::made(format!("\"{name}\" is written {signature}")) }

/// error: The filter history is full. Remove a starred filter first.
pub static HISTORY_FULL: Text = Text::fixed("The filter history is full. Remove a starred filter first.");

/// part: how many items pass
pub static HOW_MANY_ELEMENTS: Text = Text::fixed("how many items pass");

/// error: Write ."{run}" for a field with a hyphen in its name, or put spaces around "-" to subtract
pub fn hyphen_in_name(run: impl Display) -> Text { Text::made(format!("Write .\"{run}\" for a field with a hyphen in its name, or put spaces around \"-\" to subtract")) }

/// part: the JSON inside a text
pub static JSON_IN_TEXT: Text = Text::fixed("the JSON inside a text");

/// part: JSON type name
pub static JSON_TYPE_NAME: Text = Text::fixed("JSON type name");

/// part: length of text, array, object
pub static LENGTH_OF: Text = Text::fixed("length of text, array, object");

/// error: Look-around such as (?=…) is not supported
pub static LOOK_AROUND: Text = Text::fixed("Look-around such as (?=…) is not supported");

/// part: text in lower case
pub static LOWER_CASE: Text = Text::fixed("text in lower case");

/// error: "matches" needs a regular expression such as /time ?out/i
pub static MATCHES_NEEDS_PATTERN: Text = Text::fixed("\"matches\" needs a regular expression such as /time ?out/i");

/// part: maximum
pub static MAXIMUM: Text = Text::fixed("maximum");

/// part: median
pub static MEDIAN: Text = Text::fixed("median");

/// part: the key, in an object
pub static MEMBER_NAME: Text = Text::fixed("the key, in an object");

/// part: minimum
pub static MINIMUM: Text = Text::fixed("minimum");

/// error: Missing "{sign}"
pub fn missing(sign: impl Display) -> Text { Text::made(format!("Missing \"{sign}\"")) }

/// error: Missing closing quote
pub static MISSING_QUOTE: Text = Text::fixed("Missing closing quote");

/// error: Missing closing "/"
pub static MISSING_SLASH: Text = Text::fixed("Missing closing \"/\"");

/// error: "{name}" needs a field name
pub fn needs_field_name(name: impl Display) -> Text { Text::made(format!("\"{name}\" needs a field name")) }

/// error: "{name}" needs a text. Use "matches" for a regular expression.
pub fn needs_text_not_pattern(name: impl Display) -> Text { Text::made(format!("\"{name}\" needs a text. Use \"matches\" for a regular expression.")) }

/// error: This filter needs too much memory. Use fewer or simpler regular expressions.
pub static NEEDS_TOO_MUCH_MEMORY: Text = Text::fixed("This filter needs too much memory. Use fewer or simpler regular expressions.");

/// error: This filter has too many levels
pub static NESTED_TOO_DEEPLY: Text = Text::fixed("This filter has too many levels");

/// error: The open filters need too much memory. Clear one of them first.
pub static NO_ROOM: Text = Text::fixed("The open filters need too much memory. Clear one of them first.");

/// error: "{run}" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around "-" to subtract.
pub fn not_a_date_or_number(run: impl Display) -> Text { Text::made(format!("\"{run}\" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around \"-\" to subtract.")) }

/// error: "{source}" is not a real date
pub fn not_a_real_date(source: impl Display) -> Text { Text::made(format!("\"{source}\" is not a real date")) }

/// error: "{name}" stands only inside {functions} and {last}
pub fn only_in_items(functions: impl Display, last: impl Display, name: impl Display) -> Text { Text::made(format!("\"{name}\" stands only inside {functions} and {last}")) }

/// part: at least
pub static OP_AT_LEAST: Text = Text::fixed("at least");

/// part: at most
pub static OP_AT_MOST: Text = Text::fixed("at most");

/// part: begins with
pub static OP_BEGINS_WITH: Text = Text::fixed("begins with");

/// part: ends with
pub static OP_ENDS_WITH: Text = Text::fixed("ends with");

/// part: greater than
pub static OP_GREATER: Text = Text::fixed("greater than");

/// part: holds
pub static OP_HOLDS: Text = Text::fixed("holds");

/// part: is not
pub static OP_IS_NOT: Text = Text::fixed("is not");

/// part: is null
pub static OP_IS_NULL: Text = Text::fixed("is null");

/// part: is one of
pub static OP_IS_ONE_OF: Text = Text::fixed("is one of");

/// part: less than
pub static OP_LESS: Text = Text::fixed("less than");

/// part: type or format
pub static OP_TYPE_OR_FORMAT: Text = Text::fixed("type or format");

/// part: p95
pub static P95: Text = Text::fixed("p95");

/// error: This regular expression is not valid
pub static PATTERN_NOT_VALID: Text = Text::fixed("This regular expression is not valid");

/// error: This regular expression is too large
pub static PATTERN_TOO_LARGE: Text = Text::fixed("This regular expression is too large");

/// part: position, from 0
pub static POSITION_FROM_0: Text = Text::fixed("position, from 0");

/// part: readable records
pub static READABLE_RECORDS: Text = Text::fixed("readable records");

/// part: some item passes
pub static SOME_ELEMENT: Text = Text::fixed("some item passes");

/// part: a text as a number
pub static TEXT_AS_NUMBER: Text = Text::fixed("a text as a number");

/// error: This filter is too long
pub static TOO_LONG: Text = Text::fixed("This filter is too long");

/// error: This filter has more than {max:number} regular expressions
pub fn too_many_patterns(max: u64) -> Text { let max = format::number(max); Text::made(format!("This filter has more than {max} regular expressions")) }

/// error: These stages have more than {max:number} regular expressions
pub fn too_many_stage_patterns(max: u64) -> Text { let max = format::number(max); Text::made(format!("These stages have more than {max} regular expressions")) }

/// part: arr
pub static TYPE_ARR: Text = Text::fixed("arr");

/// part: bool
pub static TYPE_BOOL: Text = Text::fixed("bool");

/// part: int
pub static TYPE_INT: Text = Text::fixed("int");

/// part: mix
pub static TYPE_MIX: Text = Text::fixed("mix");

/// part: null
pub static TYPE_NULL: Text = Text::fixed("null");

/// part: num
pub static TYPE_NUM: Text = Text::fixed("num");

/// part: obj
pub static TYPE_OBJ: Text = Text::fixed("obj");

/// part: str
pub static TYPE_STR: Text = Text::fixed("str");

/// error: Unexpected "{sign}"
pub fn unexpected(sign: impl Display) -> Text { Text::made(format!("Unexpected \"{sign}\"")) }

/// error: Unknown field "{source}". Use {known}.
pub fn unknown_field(known: impl Display, source: impl Display) -> Text { Text::made(format!("Unknown field \"{source}\". Use {known}.")) }

/// error: Unknown function "{source}"
pub fn unknown_function(source: impl Display) -> Text { Text::made(format!("Unknown function \"{source}\"")) }

/// error: Unknown function "{source}". Did you mean "{meant}"?
pub fn unknown_function_meant(meant: impl Display, source: impl Display) -> Text { Text::made(format!("Unknown function \"{source}\". Did you mean \"{meant}\"?")) }

/// error: Unknown operator "{source}"
pub fn unknown_operator(source: impl Display) -> Text { Text::made(format!("Unknown operator \"{source}\"")) }

/// error: Unknown operator "{source}". Did you mean "{meant}"?
pub fn unknown_operator_meant(meant: impl Display, source: impl Display) -> Text { Text::made(format!("Unknown operator \"{source}\". Did you mean \"{meant}\"?")) }

/// error: Unknown type "{name}"
pub fn unknown_type(name: impl Display) -> Text { Text::made(format!("Unknown type \"{name}\"")) }

/// error: Unknown type "{name}". Did you mean "{meant}"?
pub fn unknown_type_meant(meant: impl Display, name: impl Display) -> Text { Text::made(format!("Unknown type \"{name}\". Did you mean \"{meant}\"?")) }

/// error: This ")" has no matching "("
pub static UNMATCHED_PARENTHESIS: Text = Text::fixed("This \")\" has no matching \"(\"");

/// part: text in upper case
pub static UPPER_CASE: Text = Text::fixed("text in upper case");

/// part: a value as text
pub static VALUE_AS_TEXT: Text = Text::fixed("a value as text");

/// part: the whole record
pub static WHOLE_RECORD: Text = Text::fixed("the whole record");
