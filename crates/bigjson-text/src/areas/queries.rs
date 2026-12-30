// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: Unexpected "{source}" after the end of the query
pub fn after_the_end(source: impl Display) -> Text { Text::made(format!("Unexpected \"{source}\" after the end of the query")) }

/// error: The names of these columns are too long
pub static COLUMN_NAMES_TOO_LONG: Text = Text::fixed("The names of these columns are too long");

/// error: Put ( ) around one of the comparisons
pub static COMPARISONS_NEED_PARENTHESES: Text = Text::fixed("Put ( ) around one of the comparisons");

/// error: "$" stands only at the start. Inside a function use its name, such as r.
pub static DOLLAR_ONLY_AT_START: Text = Text::fixed("\"$\" stands only at the start. Inside a function use its name, such as r.");

/// error: Put ( ) around "??" or around "{other}"
pub fn else_needs_parentheses(other: impl Display) -> Text { Text::made(format!("Put ( ) around \"??\" or around \"{other}\"")) }

/// error: Expected a function such as r => r.id
pub static EXPECTED_FUNCTION: Text = Text::fixed("Expected a function such as r => r.id");

/// error: Expected a name after "."
pub static EXPECTED_NAME: Text = Text::fixed("Expected a name after \".\"");

/// error: Expected a query such as $.map(r => r.id)
pub static EXPECTED_QUERY: Text = Text::fixed("Expected a query such as $.map(r => r.id)");

/// error: Expected .filter(…), .map(…) or .flatMap(…)
pub static EXPECTED_STEP: Text = Text::fixed("Expected .filter(…), .map(…) or .flatMap(…)");

/// error: Expected a value after "{before}"
pub fn expected_value_after(before: impl Display) -> Text { Text::made(format!("Expected a value after \"{before}\"")) }

/// error: The names of these fields are too long for one query. Write a query with those that you want.
pub static FIELD_NAMES_TOO_LONG: Text = Text::fixed("The names of these fields are too long for one query. Write a query with those that you want.");

/// error: The fields of these records are not known. Write a query that ends in {{…}} with fixed names.
pub static FIELDS_UNKNOWN: Text = Text::fixed("The fields of these records are not known. Write a query that ends in {…} with fixed names.");

/// error: The names in an object are fixed. Use Object.fromEntries for others.
pub static FIXED_NAMES: Text = Text::fixed("The names in an object are fixed. Use Object.fromEntries for others.");

/// error: A function can stand only in map, flatMap and reduce
pub static FUNCTION_ONLY_IN_SHAPING: Text = Text::fixed("A function can stand only in map, flatMap and reduce");

/// error: "{name}" is written {signature}
pub fn function_signature(name: impl Display, signature: impl Display) -> Text { Text::made(format!("\"{name}\" is written {signature}")) }

/// error: The query history is full. Remove a starred query first.
pub static HISTORY_FULL: Text = Text::fixed("The query history is full. Remove a starred query first.");

/// error: "is" needs a type in quotes, such as "string"
pub static IS_NEEDS_TYPE: Text = Text::fixed("\"is\" needs a type in quotes, such as \"string\"");

/// error: "{word}" cannot be a name
pub fn kept_name(word: impl Display) -> Text { Text::made(format!("\"{word}\" cannot be a name")) }

/// error: Missing "{sign}"
pub fn missing(sign: impl Display) -> Text { Text::made(format!("Missing \"{sign}\"")) }

/// error: Missing closing "`"
pub static MISSING_BACKQUOTE: Text = Text::fixed("Missing closing \"`\"");

/// error: Missing closing "* /"
pub static MISSING_COMMENT_END: Text = Text::fixed("Missing closing \"*/\"");

/// error: Missing closing quote
pub static MISSING_QUOTE: Text = Text::fixed("Missing closing quote");

/// error: Missing closing "/"
pub static MISSING_SLASH: Text = Text::fixed("Missing closing \"/\"");

/// part: item
pub static NAME_ITEM: Text = Text::fixed("item");

/// part: position
pub static NAME_POSITION: Text = Text::fixed("position");

/// part: record
pub static NAME_RECORD: Text = Text::fixed("record");

/// part: result so far
pub static NAME_RESULT: Text = Text::fixed("result so far");

/// error: This function has the name "{word}" twice
pub fn name_twice(word: impl Display) -> Text { Text::made(format!("This function has the name \"{word}\" twice")) }

/// error: This query is nested too deeply
pub static NESTED_TOO_DEEPLY: Text = Text::fixed("This query is nested too deeply");

/// error: "{name}" is no step. The steps are filter, map and flatMap, and each works on one record by itself.
pub fn no_step(name: impl Display) -> Text { Text::made(format!("\"{name}\" is no step. The steps are filter, map and flatMap, and each works on one record by itself.")) }

/// error: "{run}" is not a number. Write it as JSON does: 1, 0.5 or 1e3.
pub fn not_a_number(run: impl Display) -> Text { Text::made(format!("\"{run}\" is not a number. Write it as JSON does: 1, 0.5 or 1e3.")) }

/// error: Nothing can be set in a query. Use == to compare.
pub static NOTHING_IS_SET: Text = Text::fixed("Nothing can be set in a query. Use == to compare.");

/// error: "{number}" is too large for a number
pub fn number_too_large(number: impl Display) -> Text { Text::made(format!("\"{number}\" is too large for a number")) }

/// error: Put ( ) around the object: r => ({{ … }})
pub static OBJECT_NEEDS_PARENTHESES: Text = Text::fixed("Put ( ) around the object: r => ({ … })");

/// error: A regular expression can stand only in /…/.test(text)
pub static PATTERN_ONLY_IN_TEST: Text = Text::fixed("A regular expression can stand only in /…/.test(text)");

/// error: This regular expression is too large
pub static PATTERN_TOO_LARGE: Text = Text::fixed("This regular expression is too large");

/// error: A function takes plain names, such as r => r.id
pub static PLAIN_NAMES: Text = Text::fixed("A function takes plain names, such as r => r.id");

/// error: "{word}" needs a name here, such as {{{short}: {word}}}
pub fn short_member_needs_name(short: impl Display, word: impl Display) -> Text { Text::made(format!("\"{word}\" needs a name here, such as {{{short}: {word}}}")) }

/// label: Start from the fields
pub static START_FROM_FIELDS: Text = Text::fixed("Start from the fields");

/// error: "{word}" is not part of this language: a query has no statements
pub fn statement(word: impl Display) -> Text { Text::made(format!("\"{word}\" is not part of this language: a query has no statements")) }

/// error: A table needs a query that ends in {{…}} with fixed names
pub static TABLE_NEEDS_OBJECT: Text = Text::fixed("A table needs a query that ends in {…} with fixed names");

/// error: This function takes one or two names: the item and its position
pub static TAKES_ITEM_NAMES: Text = Text::fixed("This function takes one or two names: the item and its position");

/// error: This function takes one name
pub static TAKES_ONE_NAME: Text = Text::fixed("This function takes one name");

/// error: This function takes two or three names: the result so far, the item and its position
pub static TAKES_RESULT_NAMES: Text = Text::fixed("This function takes two or three names: the result so far, the item and its position");

/// error: "test" is written /…/.test(s)
pub static TEST_IS_WRITTEN: Text = Text::fixed("\"test\" is written /…/.test(s)");

/// error: A text in quotes ends with its line. Write \n, or use backquotes.
pub static TEXT_ENDS_WITH_LINE: Text = Text::fixed("A text in quotes ends with its line. Write \\n, or use backquotes.");

/// error: This query is too long
pub static TOO_LONG: Text = Text::fixed("This query is too long");

/// error: A table can have at most 10,000 columns
pub static TOO_MANY_COLUMNS: Text = Text::fixed("A table can have at most 10,000 columns");

/// error: These records have more than 1,000 fields. Write a query with those that you want.
pub static TOO_MANY_FIELDS: Text = Text::fixed("These records have more than 1,000 fields. Write a query with those that you want.");

/// error: This query has more than {max:number} regular expressions
pub fn too_many_patterns(max: u64) -> Text { let max = format::number(max); Text::made(format!("This query has more than {max} regular expressions")) }

/// error: Two columns have the name "{name}"
pub fn two_columns(name: impl Display) -> Text { Text::made(format!("Two columns have the name \"{name}\"")) }

/// error: Unexpected "{sign}"
pub fn unexpected(sign: impl Display) -> Text { Text::made(format!("Unexpected \"{sign}\"")) }

/// error: This text has an escape that is not known
pub static UNKNOWN_ESCAPE: Text = Text::fixed("This text has an escape that is not known");

/// error: Unknown field "{word}". Use {known}.
pub fn unknown_field(known: impl Display, word: impl Display) -> Text { Text::made(format!("Unknown field \"{word}\". Use {known}.")) }

/// error: Unknown function "{name}"
pub fn unknown_function(name: impl Display) -> Text { Text::made(format!("Unknown function \"{name}\"")) }

/// error: Unknown function "{name}". Did you mean "{meant}"?
pub fn unknown_function_meant(meant: impl Display, name: impl Display) -> Text { Text::made(format!("Unknown function \"{name}\". Did you mean \"{meant}\"?")) }

/// error: Unknown method "{name}"
pub fn unknown_method(name: impl Display) -> Text { Text::made(format!("Unknown method \"{name}\"")) }

/// error: Unknown method "{name}". Did you mean "{meant}"?
pub fn unknown_method_meant(meant: impl Display, name: impl Display) -> Text { Text::made(format!("Unknown method \"{name}\". Did you mean \"{meant}\"?")) }

/// error: Unknown name "{word}"
pub fn unknown_name(word: impl Display) -> Text { Text::made(format!("Unknown name \"{word}\"")) }

/// error: Unknown name "{word}". Write {value}["{name}"] for a name with a hyphen.
pub fn unknown_name_hyphen(name: impl Display, value: impl Display, word: impl Display) -> Text { Text::made(format!("Unknown name \"{word}\". Write {value}[\"{name}\"] for a name with a hyphen.")) }

/// error: Unknown name "{word}". Did you mean "{meant}"?
pub fn unknown_name_meant(meant: impl Display, word: impl Display) -> Text { Text::made(format!("Unknown name \"{word}\". Did you mean \"{meant}\"?")) }

/// error: Unknown type "{name}"
pub fn unknown_type(name: impl Display) -> Text { Text::made(format!("Unknown type \"{name}\"")) }

/// error: Unknown type "{name}". Did you mean "{meant}"?
pub fn unknown_type_meant(meant: impl Display, name: impl Display) -> Text { Text::made(format!("Unknown type \"{name}\". Did you mean \"{meant}\"?")) }

/// error: Use is(x, "string") in place of typeof
pub static USE_IS_NOT_TYPEOF: Text = Text::fixed("Use is(x, \"string\") in place of typeof");

/// error: Write a function here, such as x => Number(x)
pub static WRITE_A_FUNCTION: Text = Text::fixed("Write a function here, such as x => Number(x)");

/// error: Write only the filter, such as .{method}(level == "error")
pub fn write_only_condition(method: impl Display) -> Text { Text::made(format!("Write only the filter, such as .{method}(level == \"error\")")) }

/// error: Write only the filter, without {name} =>: level for {name}.level, and . for {name}
pub fn write_only_condition_without(name: impl Display) -> Text { Text::made(format!("Write only the filter, without {name} =>: level for {name}.level, and . for {name}")) }
