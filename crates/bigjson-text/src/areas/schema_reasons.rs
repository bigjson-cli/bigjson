// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// reason: more than {number}
pub fn above_maximum(number: impl Display) -> Text { Text::made(format!("more than {number}")) }

/// reason: not less than {number}
pub fn at_least_maximum(number: impl Display) -> Text { Text::made(format!("not less than {number}")) }

/// reason: not more than {number}
pub fn at_most_minimum(number: impl Display) -> Text { Text::made(format!("not more than {number}")) }

/// reason: less than {number}
pub fn below_minimum(number: impl Display) -> Text { Text::made(format!("less than {number}")) }

/// part: {one} or {other}
pub fn either(one: impl Display, other: impl Display) -> Text { Text::made(format!("{one} or {other}")) }

/// reason: fits none of the schemas in "anyOf"
pub static FITS_NONE_OF_ANY: Text = Text::fixed("fits none of the schemas in \"anyOf\"");

/// reason: fits none of the schemas in "oneOf"
pub static FITS_NONE_OF_ONE: Text = Text::fixed("fits none of the schemas in \"oneOf\"");

/// reason: fits the schema in "not"
pub static FITS_NOT: Text = Text::fixed("fits the schema in \"not\"");

/// reason: fits more than one of the schemas in "oneOf"
pub static FITS_SEVERAL: Text = Text::fixed("fits more than one of the schemas in \"oneOf\"");

/// reason: the key {key} is not allowed
pub fn key_not_allowed(key: impl Display) -> Text { Text::made(format!("the key {key} is not allowed")) }

/// reason: missing key {key}
pub fn missing_key(key: impl Display) -> Text { Text::made(format!("missing key {key}")) }

/// reason: missing key {key}, because there is the key {other}
pub fn missing_key_beside(key: impl Display, other: impl Display) -> Text { Text::made(format!("missing key {key}, because there is the key {other}")) }

/// reason: does not match the regular expression {expression}
pub fn no_match(expression: impl Display) -> Text { Text::made(format!("does not match the regular expression {expression}")) }

/// reason: not a multiple of {number}
pub fn no_multiple(number: impl Display) -> Text { Text::made(format!("not a multiple of {number}")) }

/// reason: not one of {values}
pub fn none_of(values: impl Display) -> Text { Text::made(format!("not one of {values}")) }

/// reason: nothing is allowed here
pub static NOTHING_ALLOWED: Text = Text::fixed("nothing is allowed here");

/// reason: expected {value}
pub fn other_value(value: impl Display) -> Text { Text::made(format!("expected {value}")) }

/// reason: two items are the same
pub static SAME_ITEMS: Text = Text::fixed("two items are the same");

/// reason: fewer than {count:item} fits "contains" | fewer than {count:item} fit "contains"
pub fn too_few_fit(count: u64) -> Text { let is_one = count == 1; let count = format::counted(count, "item", "items"); if is_one { Text::made(format!("fewer than {count} fits \"contains\"")) } else { Text::made(format!("fewer than {count} fit \"contains\"")) } }

/// reason: fewer than {count:item}
pub fn too_few_items(count: u64) -> Text { let count = format::counted(count, "item", "items"); Text::made(format!("fewer than {count}")) }

/// reason: fewer than {count:key}
pub fn too_few_keys(count: u64) -> Text { let count = format::counted(count, "key", "keys"); Text::made(format!("fewer than {count}")) }

/// reason: longer than {count:character}
pub fn too_long(count: u64) -> Text { let count = format::counted(count, "character", "characters"); Text::made(format!("longer than {count}")) }

/// reason: more than {count:item} fits "contains" | more than {count:item} fit "contains"
pub fn too_many_fit(count: u64) -> Text { let is_one = count == 1; let count = format::counted(count, "item", "items"); if is_one { Text::made(format!("more than {count} fits \"contains\"")) } else { Text::made(format!("more than {count} fit \"contains\"")) } }

/// reason: more than {count:item}
pub fn too_many_items(count: u64) -> Text { let count = format::counted(count, "item", "items"); Text::made(format!("more than {count}")) }

/// reason: more than {count:key}
pub fn too_many_keys(count: u64) -> Text { let count = format::counted(count, "key", "keys"); Text::made(format!("more than {count}")) }

/// reason: shorter than {count:character}
pub fn too_short(count: u64) -> Text { let count = format::counted(count, "character", "characters"); Text::made(format!("shorter than {count}")) }

/// reason: unexpected item
pub static UNEXPECTED_ITEM: Text = Text::fixed("unexpected item");

/// reason: unexpected key {key}
pub fn unexpected_key(key: impl Display) -> Text { Text::made(format!("unexpected key {key}")) }

/// reason: does not fit the format {name}
pub fn wrong_format(name: impl Display) -> Text { Text::made(format!("does not fit the format {name}")) }

/// reason: expected {types}, got {actual}
pub fn wrong_type(actual: impl Display, types: impl Display) -> Text { Text::made(format!("expected {types}, got {actual}")) }
