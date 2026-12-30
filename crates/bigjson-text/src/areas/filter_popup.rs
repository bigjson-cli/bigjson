// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// action: + Filter
pub static ADD_FILTER: Text = Text::fixed("+ Filter");

/// action: + and/or level
pub static ADD_LEVEL: Text = Text::fixed("+ and/or level");

/// action: Add to the filter
pub static ADD_TO_FILTER: Text = Text::fixed("Add to the filter");

/// part: all must pass
pub static ALL_MUST_PASS: Text = Text::fixed("all must pass");

/// status: Applied
pub static APPLIED: Text = Text::fixed("Applied");

/// action: Apply
pub static APPLY: Text = Text::fixed("Apply");

/// reader: Filter as code
pub static AS_CODE: Text = Text::fixed("Filter as code");

/// error: Choose a field for this value
pub static CHOOSE_FIELD: Text = Text::fixed("Choose a field for this value");

/// error: Choose a field to compare with {field:data}
pub fn choose_other(field: impl Display) -> Text { Text::made(format!("Choose a field to compare with {field}")) }

/// error: Choose a value for {field:data}
pub fn choose_value(field: impl Display) -> Text { Text::made(format!("Choose a value for {field}")) }

/// action: Clear
pub static CLEAR: Text = Text::fixed("Clear");

/// hint: Click to add it to your filter
pub static CLICK_TO_ADD: Text = Text::fixed("Click to add it to your filter");

/// action: Code
pub static CODE: Text = Text::fixed("Code");

/// reader: Comparison
pub static COMPARISON: Text = Text::fixed("Comparison");

/// placeholder: Field
pub static FIELD: Text = Text::fixed("Field");

/// reader: Field to compare with
pub static FIELD_TO_COMPARE: Text = Text::fixed("Field to compare with");

/// action: Go to the code
pub static GO_TO_CODE: Text = Text::fixed("Go to the code");

/// empty: The tree can show the filter once its text has no error
pub static HAS_ERROR: Text = Text::fixed("The tree can show the filter once its text has no error");

/// hint: Put into a new level
pub static INTO_LEVEL: Text = Text::fixed("Put into a new level");

/// part: field
pub static IS_FIELD: Text = Text::fixed("field");

/// part: f
pub static IS_FIELD_SHORT: Text = Text::fixed("f");

/// part: value
pub static IS_VALUE: Text = Text::fixed("value");

/// part: v
pub static IS_VALUE_SHORT: Text = Text::fixed("v");

/// reader: How these filters join
pub static JOIN: Text = Text::fixed("How these filters join");

/// hint: The filter has an error
pub static MEND_FIRST: Text = Text::fixed("The filter has an error");

/// error: This is not a field name
pub static NO_FIELD_NAME: Text = Text::fixed("This is not a field name");

/// status: No filter
pub static NO_FILTER: Text = Text::fixed("No filter");

/// part: none passes
pub static NO_ONE_MAY_PASS: Text = Text::fixed("none passes");

/// part: not all pass
pub static NONE_MAY_PASS: Text = Text::fixed("not all pass");

/// status: Not applied yet
pub static NOT_APPLIED_YET: Text = Text::fixed("Not applied yet");

/// part: one is enough
pub static ONE_IS_ENOUGH: Text = Text::fixed("one is enough");

/// status: Reading the filter…
pub static READING: Text = Text::fixed("Reading the filter…");

/// action: Recent
pub static RECENT: Text = Text::fixed("Recent");

/// reader: Remove this empty filter
pub static REMOVE_EMPTY: Text = Text::fixed("Remove this empty filter");

/// action: Remove this level
pub static REMOVE_LEVEL: Text = Text::fixed("Remove this level");

/// reader: Remove the filter on {field:data}
pub fn remove_row(field: impl Display) -> Text { Text::made(format!("Remove the filter on {field}")) }

/// hint: This filter has no single field and value, so it stays text
pub static STAYS_TEXT: Text = Text::fixed("This filter has no single field and value, so it stays text");

/// action: Suggested
pub static SUGGESTED: Text = Text::fixed("Suggested");

/// action: Syntax
pub static SYNTAX: Text = Text::fixed("Syntax");

/// hint: Lay the text out again
pub static TIDY_HINT: Text = Text::fixed("Lay the text out again");

/// action: Tidy up
pub static TIDY_UP: Text = Text::fixed("Tidy up");

/// hint: Compares with a value. Click for another field.
pub static TO_FIELD: Text = Text::fixed("Compares with a value. Click for another field.");

/// hint: Compares with another field. Click for a value.
pub static TO_VALUE: Text = Text::fixed("Compares with another field. Click for a value.");

/// empty: This filter is too long for the tree
pub static TOO_LONG: Text = Text::fixed("This filter is too long for the tree");

/// action: Tree
pub static TREE: Text = Text::fixed("Tree");

/// hint: Turn the result of this level around
pub static TURN_LEVEL: Text = Text::fixed("Turn the result of this level around");

/// placeholder: Value
pub static VALUE: Text = Text::fixed("Value");

/// placeholder: Values, with commas
pub static VALUES: Text = Text::fixed("Values, with commas");

/// reader: How the filter is shown
pub static VIEW: Text = Text::fixed("How the filter is shown");
