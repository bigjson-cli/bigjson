// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// reason: {place} has back-references such as \1, which are not supported
pub fn back_references(place: impl Display) -> Text { Text::made(format!("{place} has back-references such as \\1, which are not supported")) }

/// reason: {place} leads back to itself
pub fn leads_back(place: impl Display) -> Text { Text::made(format!("{place} leads back to itself")) }

/// reason: {place} leads to nothing
pub fn leads_to_nothing(place: impl Display) -> Text { Text::made(format!("{place} leads to nothing")) }

/// reason: {place} has look-around such as (?=…), which is not supported
pub fn look_around(place: impl Display) -> Text { Text::made(format!("{place} has look-around such as (?=…), which is not supported")) }

/// reason: {place} must be a list
pub fn needs_list(place: impl Display) -> Text { Text::made(format!("{place} must be a list")) }

/// reason: {place} must be a list of schemas
pub fn needs_list_of_schemas(place: impl Display) -> Text { Text::made(format!("{place} must be a list of schemas")) }

/// reason: {place} must be a list of texts
pub fn needs_list_of_texts(place: impl Display) -> Text { Text::made(format!("{place} must be a list of texts")) }

/// reason: {place} must be a number
pub fn needs_number(place: impl Display) -> Text { Text::made(format!("{place} must be a number")) }

/// reason: {place} must be a number above 0
pub fn needs_number_above_zero(place: impl Display) -> Text { Text::made(format!("{place} must be a number above 0")) }

/// reason: {place} must be an object
pub fn needs_object(place: impl Display) -> Text { Text::made(format!("{place} must be an object")) }

/// reason: {place} must be an object of schemas
pub fn needs_object_of_schemas(place: impl Display) -> Text { Text::made(format!("{place} must be an object of schemas")) }

/// reason: {place} must be a schema
pub fn needs_schema(place: impl Display) -> Text { Text::made(format!("{place} must be a schema")) }

/// reason: {place} must be a text
pub fn needs_text(place: impl Display) -> Text { Text::made(format!("{place} must be a text")) }

/// reason: {place} must be {yes} or {no}
pub fn needs_true_or_false(no: impl Display, place: impl Display, yes: impl Display) -> Text { Text::made(format!("{place} must be {yes} or {no}")) }

/// reason: {place} must be the name of a type or a list of such names
pub fn needs_type(place: impl Display) -> Text { Text::made(format!("{place} must be the name of a type or a list of such names")) }

/// reason: {place} must be a whole number from 0
pub fn needs_whole_number(place: impl Display) -> Text { Text::made(format!("{place} must be a whole number from 0")) }

/// error: Not a valid schema: {reason:text}
pub fn not_a_schema(reason: &Text) -> Text { Text::made(format!("Not a valid schema: {reason}")) }

/// reason: a schema is a JSON object
pub static NOT_AN_OBJECT: Text = Text::fixed("a schema is a JSON object");

/// error: Not valid JSON: {reason:text} (line {line:plain}, column {column:plain})
pub fn not_json(column: u64, line: u64, reason: &Text) -> Text { Text::made(format!("Not valid JSON: {reason} (line {line}, column {column})")) }

/// error: References to other files or URLs are not followed: {reference}
pub fn outside(reference: impl Display) -> Text { Text::made(format!("References to other files or URLs are not followed: {reference}")) }

/// reason: {place} is not a valid regular expression
pub fn pattern_not_valid(place: impl Display) -> Text { Text::made(format!("{place} is not a valid regular expression")) }

/// reason: {place} is a regular expression that is too large
pub fn pattern_too_large(place: impl Display) -> Text { Text::made(format!("{place} is a regular expression that is too large")) }

/// reason: {place} is one regular expression too many: together they have at most {max:number} bytes
pub fn patterns_too_long(max: u64, place: impl Display) -> Text { let max = format::number(max); Text::made(format!("{place} is one regular expression too many: together they have at most {max} bytes")) }

/// reason: a schema has at most {max:number} bytes
pub fn too_long(max: u64) -> Text { let max = format::number(max); Text::made(format!("a schema has at most {max} bytes")) }

/// reason: {place} is one regular expression too many: a schema has at most {max:number}
pub fn too_many_patterns(max: u64, place: impl Display) -> Text { let max = format::number(max); Text::made(format!("{place} is one regular expression too many: a schema has at most {max}")) }

/// reason: {place} names the unknown type {name}
pub fn unknown_type(name: impl Display, place: impl Display) -> Text { Text::made(format!("{place} names the unknown type {name}")) }
