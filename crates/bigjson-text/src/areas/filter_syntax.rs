// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// reader: {count:number} found
pub fn found(count: u64) -> Text { let count = format::number(count); Text::made(format!("{count} found")) }

/// reader: Go to
pub static GO_TO: Text = Text::fixed("Go to");

/// title: Calculate
pub static GROUP_CALCULATE: Text = Text::fixed("Calculate");

/// title: Combine
pub static GROUP_COMBINE: Text = Text::fixed("Combine");

/// title: Compare
pub static GROUP_COMPARE: Text = Text::fixed("Compare");

/// title: Dates
pub static GROUP_DATES: Text = Text::fixed("Dates");

/// title: Lists
pub static GROUP_LISTS: Text = Text::fixed("Lists");

/// title: Missing and types
pub static GROUP_MISSING_AND_TYPES: Text = Text::fixed("Missing and types");

/// title: Text
pub static GROUP_TEXT: Text = Text::fixed("Text");

/// title: The record
pub static GROUP_THE_RECORD: Text = Text::fixed("The record");

/// empty: Nothing found for “{typed:data}”
pub fn nothing(typed: impl Display) -> Text { Text::made(format!("Nothing found for “{typed}”")) }

/// placeholder: Search, e.g. date, list, missing
pub static SEARCH: Text = Text::fixed("Search, e.g. date, list, missing");

/// reader: Search the syntax
pub static SEARCH_NAME: Text = Text::fixed("Search the syntax");

/// label: Does not match
pub static THIS_DOES_NOT: Text = Text::fixed("Does not match");

/// label: Matches
pub static THIS_MATCHES: Text = Text::fixed("Matches");

/// help: a day, without quotes
pub static WORD_A_DAY: Text = Text::fixed("a day, without quotes");

/// help: This finds everything on that day.
pub static WORD_A_DAY_NOTE: Text = Text::fixed("This finds everything on that day.");

/// help: a time on a day
pub static WORD_A_TIME: Text = Text::fixed("a time on a day");

/// help: Without a zone at the end it is UTC.
pub static WORD_A_TIME_NOTE: Text = Text::fixed("Without a zone at the end it is UTC.");

/// help: every item passes
pub static WORD_ALL: Text = Text::fixed("every item passes");

/// help: An empty list passes, too.
pub static WORD_ALL_NOTE: Text = Text::fixed("An empty list passes, too.");

/// help: one item passes all of this
pub static WORD_ANY: Text = Text::fixed("one item passes all of this");

/// help: is anywhere in the record
pub static WORD_ANYWHERE: Text = Text::fixed("is anywhere in the record");

/// help: both must pass
pub static WORD_BOTH: Text = Text::fixed("both must pass");

/// help: its size in bytes
pub static WORD_BYTES: Text = Text::fixed("its size in bytes");

/// help: Shows the records that take more than 900 bytes in the file.
pub static WORD_BYTES_NOTE: Text = Text::fixed("Shows the records that take more than 900 bytes in the file.");

/// help: calculate with numbers
pub static WORD_CALCULATE: Text = Text::fixed("calculate with numbers");

/// help: Put a space before and after the minus. % gives the rest.
pub static WORD_CALCULATE_NOTE: Text = Text::fixed("Put a space before and after the minus. % gives the rest.");

/// help: has this text in it
pub static WORD_CONTAINS: Text = Text::fixed("has this text in it");

/// help: has this value
pub static WORD_CONTAINS_ITEM: Text = Text::fixed("has this value");

/// help: Upper and lower case count.
pub static WORD_CONTAINS_NOTE: Text = Text::fixed("Upper and lower case count.");

/// help: how many items pass
pub static WORD_COUNT: Text = Text::fixed("how many items pass");

/// help: at least one item
pub static WORD_EACH_ITEM: Text = Text::fixed("at least one item");

/// help: one is enough
pub static WORD_EITHER: Text = Text::fixed("one is enough");

/// help: and goes before or.
pub static WORD_EITHER_NOTE: Text = Text::fixed("and goes before or.");

/// help: ends with
pub static WORD_ENDSWITH: Text = Text::fixed("ends with");

/// help: equals
pub static WORD_EQUAL: Text = Text::fixed("equals");

/// help: Upper and lower case count.
pub static WORD_EQUAL_NOTE: Text = Text::fixed("Upper and lower case count.");

/// help: the field is there
pub static WORD_EXISTS: Text = Text::fixed("the field is there");

/// help: is larger
pub static WORD_GREATER: Text = Text::fixed("is larger");

/// help: Compares two numbers, two texts, or dates.
pub static WORD_GREATER_NOTE: Text = Text::fixed("Compares two numbers, two texts, or dates.");

/// help: is larger or equal
pub static WORD_GREATER_OR_EQUAL: Text = Text::fixed("is larger or equal");

/// help: this goes first
pub static WORD_GROUPED: Text = Text::fixed("this goes first");

/// help: has another one, or is missing
pub static WORD_HAS_OTHER_TYPE: Text = Text::fixed("has another one, or is missing");

/// help: has this type or format
pub static WORD_HAS_TYPE: Text = Text::fixed("has this type or format");

/// help: the same, in any case
pub static WORD_ICONTAINS: Text = Text::fixed("the same, in any case");

/// help: the value is null
pub static WORD_IS_NULL: Text = Text::fixed("the value is null");

/// help: the item at this place
pub static WORD_ITEM_AT: Text = Text::fixed("the item at this place");

/// help: [0] is the first, [1] the second, [-1] the last.
pub static WORD_ITEM_AT_NOTE: Text = Text::fixed("[0] is the first, [1] the second, [-1] the last.");

/// help: the JSON inside a text
pub static WORD_JSON: Text = Text::fixed("the JSON inside a text");

/// help: how long the list is
pub static WORD_LEN: Text = Text::fixed("how long the list is");

/// help: For a text it is the number of characters, for an object the number of fields.
pub static WORD_LEN_NOTE: Text = Text::fixed("For a text it is the number of characters, for an object the number of fields.");

/// help: is smaller
pub static WORD_LESS: Text = Text::fixed("is smaller");

/// help: is smaller or equal
pub static WORD_LESS_OR_EQUAL: Text = Text::fixed("is smaller or equal");

/// help: its number in the file
pub static WORD_LINE: Text = Text::fixed("its number in the file");

/// help: Shows every record after number 1,000.
pub static WORD_LINE_NOTE: Text = Text::fixed("Shows every record after number 1,000.");

/// help: the text in lower case
pub static WORD_LOWER: Text = Text::fixed("the text in lower case");

/// help: fits a regular expression
pub static WORD_MATCHES: Text = Text::fixed("fits a regular expression");

/// help: A regular expression. The i at the end means any case.
pub static WORD_MATCHES_NOTE: Text = Text::fixed("A regular expression. The i at the end means any case.");

/// help: the field is not there
pub static WORD_MISSING: Text = Text::fixed("the field is not there");

/// help: is none of these, or missing
pub static WORD_NONE_OF: Text = Text::fixed("is none of these, or missing");

/// help: is not equal, or missing
pub static WORD_NOT_EQUAL: Text = Text::fixed("is not equal, or missing");

/// help: a text as a number
pub static WORD_NUMBER: Text = Text::fixed("a text as a number");

/// help: is one of these
pub static WORD_ONE_OF: Text = Text::fixed("is one of these");

/// help: the opposite
pub static WORD_OPPOSITE: Text = Text::fixed("the opposite");

/// help: its text as it is in the file
pub static WORD_RAW: Text = Text::fixed("its text as it is in the file");

/// help: the whole record, inside any() and so on
pub static WORD_RECORD: Text = Text::fixed("the whole record, inside any() and so on");

/// help: begins with
pub static WORD_STARTSWITH: Text = Text::fixed("begins with");

/// help: adds up all items
pub static WORD_SUM: Text = Text::fixed("adds up all items");

/// help: a value as text
pub static WORD_TEXT: Text = Text::fixed("a value as text");

/// help: the type as text
pub static WORD_TYPE_OF: Text = Text::fixed("the type as text");

/// help: the text in upper case
pub static WORD_UPPER: Text = Text::fixed("the text in upper case");

/// help: whether it is valid JSON
pub static WORD_VALID: Text = Text::fixed("whether it is valid JSON");
