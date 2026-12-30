// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// help: Accept a completion
pub static ACCEPT_COMPLETION: Text = Text::fixed("Accept a completion");

/// help: Add a filter with "and"
pub static ADD_CONDITION_WITH_AND: Text = Text::fixed("Add a filter with \"and\"");

/// help: Add a filter with "and"
pub static ADD_WITH_AND: Text = Text::fixed("Add a filter with \"and\"");

/// help: All sessions
pub static ALL_SESSIONS: Text = Text::fixed("All sessions");

/// label: Alt click
pub static ALT_CLICK: Text = Text::fixed("Alt click");

/// help: Apply and make it a stage
pub static APPLY_AND_STAGE: Text = Text::fixed("Apply and make it a stage");

/// help: Apply the filter
pub static APPLY_FILTER: Text = Text::fixed("Apply the filter");

/// help: Apply the new JSON of a record
pub static APPLY_RECORD: Text = Text::fixed("Apply the new JSON of a record");

/// help: Apply the new value
pub static APPLY_VALUE: Text = Text::fixed("Apply the new value");

/// help: Back to the applied filter
pub static BACK_TO_APPLIED: Text = Text::fixed("Back to the applied filter");

/// help: Back to the parent list
pub static BACK_TO_PARENT: Text = Text::fixed("Back to the parent list");

/// help: Close a menu, dialog or card
pub static CLOSE_MENU: Text = Text::fixed("Close a menu, dialog or card");

/// label: Double-click
pub static DOUBLE_CLICK: Text = Text::fixed("Double-click");

/// title: Edit
pub static EDIT: Text = Text::fixed("Edit");

/// help: Edit the current value
pub static EDIT_CURRENT: Text = Text::fixed("Edit the current value");

/// help: Edit a value
pub static EDIT_VALUE: Text = Text::fixed("Edit a value");

/// help: Export, in the export dialog
pub static EXPORT_KEYS: Text = Text::fixed("Export, in the export dialog");

/// help: First, last record
pub static FIRST_LAST: Text = Text::fixed("First, last record");

/// help: Focus the filter
pub static FOCUS_FILTER: Text = Text::fixed("Focus the filter");

/// help: Go to a record or percentage
pub static GO_TO: Text = Text::fixed("Go to a record or percentage");

/// help: Go to the search
pub static GO_TO_SEARCH: Text = Text::fixed("Go to the search");

/// title: Filter
pub static GROUP_FILTER: Text = Text::fixed("Filter");

/// title: Collapse and expand
pub static GROUP_FOLD: Text = Text::fixed("Collapse and expand");

/// title: General
pub static GROUP_GENERAL: Text = Text::fixed("General");

/// title: Move
pub static GROUP_MOVE: Text = Text::fixed("Move");

/// help: Indexes of the list on screen
pub static INDEXES: Text = Text::fixed("Indexes of the list on screen");

/// help: Into the card of a field and back
pub static INTO_CARD: Text = Text::fixed("Into the card of a field and back");

/// help: Leave the record as it is
pub static LEAVE_RECORD: Text = Text::fixed("Leave the record as it is");

/// help: Leave the value as it is
pub static LEAVE_VALUE: Text = Text::fixed("Leave the value as it is");

/// help: Make the filter a stage
pub static MAKE_STAGE: Text = Text::fixed("Make the filter a stage");

/// help: Move in the completion list, accept
pub static MOVE_IN_COMPLETIONS: Text = Text::fixed("Move in the completion list, accept");

/// help: Move in a menu or the file list
pub static MOVE_IN_MENU: Text = Text::fixed("Move in a menu or the file list");

/// help: Next, previous value of a record
pub static NEXT_VALUE: Text = Text::fixed("Next, previous value of a record");

/// help: Open completion
pub static OPEN_COMPLETION: Text = Text::fixed("Open completion");

/// help: Open files
pub static OPEN_FILES: Text = Text::fixed("Open files");

/// help: Open the filter
pub static OPEN_FILTER: Text = Text::fixed("Open the filter");

/// label: ⌥ click
pub static OPTION_CLICK: Text = Text::fixed("⌥ click");

/// help: Page down (Shift: up)
pub static PAGE_DOWN: Text = Text::fixed("Page down (Shift: up)");

/// help: Page up, down
pub static PAGE_UP_DOWN: Text = Text::fixed("Page up, down");

/// help: Previous, next line
pub static PREVIOUS_NEXT_LINE: Text = Text::fixed("Previous, next line");

/// help: Write .filter(.), not ".filter(Boolean)", to keep the values that are there and not null or false
pub static QUERY_FILTER_ALONE: Text = Text::fixed("Write .filter(.), not \".filter(Boolean)\", to keep the values that are there and not null or false");

/// help: Write $.filter(level == "error"): "r.level" there looks for a field with the name "r"
pub static QUERY_FILTER_NAME: Text = Text::fixed("Write $.filter(level == \"error\"): \"r.level\" there looks for a field with the name \"r\"");

/// help: Write exists(x), not "x != undefined", and len(tags), not "tags.length"
pub static QUERY_FUNCTIONS: Text = Text::fixed("Write exists(x), not \"x != undefined\", and len(tags), not \"tags.length\"");

/// help: In a method the item is ".": write r.tags.some(. == "beta"), not "t == 'beta'"
pub static QUERY_ITEM_ITSELF: Text = Text::fixed("In a method the item is \".\": write r.tags.some(. == \"beta\"), not \"t == 'beta'\"");

/// help: Go to the records
pub static SEARCH_TO_RECORDS: Text = Text::fixed("Go to the records");

/// label: Shift click
pub static SHIFT_CLICK: Text = Text::fixed("Shift click");

/// help: This list
pub static THIS_LIST: Text = Text::fixed("This list");

/// title: Keyboard shortcuts
pub static TITLE: Text = Text::fixed("Keyboard shortcuts");

/// help: All stages
pub static TREE_OF_STAGES: Text = Text::fixed("All stages");

/// help: Expand, collapse
pub static UNFOLD_FOLD: Text = Text::fixed("Expand, collapse");

/// help: Expand a record fully
pub static UNFOLD_RECORD: Text = Text::fixed("Expand a record fully");
