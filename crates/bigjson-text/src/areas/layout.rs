// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// action: All
pub static ALL_LEVELS: Text = Text::fixed("All");

/// part: field
pub static BADGE_FIELD: Text = Text::fixed("field");

/// part: fn
pub static BADGE_FUNCTION: Text = Text::fixed("fn");

/// part: method
pub static BADGE_METHOD: Text = Text::fixed("method");

/// part: op
pub static BADGE_OPERATOR: Text = Text::fixed("op");

/// part: query
pub static BADGE_QUERY: Text = Text::fixed("query");

/// part: type
pub static BADGE_TYPE: Text = Text::fixed("type");

/// part: val
pub static BADGE_VALUE: Text = Text::fixed("val");

/// hint: Clear
pub static CLEAR: Text = Text::fixed("Clear");

/// action: Clear the filter
pub static CLEAR_FILTER: Text = Text::fixed("Clear the filter");

/// action: Collapse all
pub static COLLAPSE_ALL: Text = Text::fixed("Collapse all");

/// action: Colours
pub static COLOURS: Text = Text::fixed("Colours");

/// reader: Completions
pub static COMPLETIONS: Text = Text::fixed("Completions");

/// reader: How deep records open
pub static DEPTH: Text = Text::fixed("How deep records open");

/// status: JSON, JSONL, NDJSON · any size
pub static DROP_FORMATS: Text = Text::fixed("JSON, JSONL, NDJSON · any size");

/// empty: Drop JSON or JSONL files here
pub static DROP_HERE: Text = Text::fixed("Drop JSON or JSONL files here");

/// hint: Drop files anywhere to open
pub static DROP_HINT: Text = Text::fixed("Drop files anywhere to open");

/// status: Drop to open
pub static DROP_TO_OPEN: Text = Text::fixed("Drop to open");

/// action: Expand all
pub static EXPAND_ALL: Text = Text::fixed("Expand all");

/// action: Export…
pub static EXPORT_BUTTON: Text = Text::fixed("Export…");

/// title: Fields
pub static FIELDS: Text = Text::fixed("Fields");

/// title: Files
pub static FILES: Text = Text::fixed("Files");

/// reader: Filter
pub static FILTER: Text = Text::fixed("Filter");

/// placeholder: Find a field
pub static FIND_FIELD: Text = Text::fixed("Find a field");

/// placeholder: Find a file
pub static FIND_FILE: Text = Text::fixed("Find a file");

/// hint: Go to a record
pub static GO_TO_RECORD: Text = Text::fixed("Go to a record");

/// reader: Keyboard shortcuts
pub static KEYBOARD_SHORTCUTS: Text = Text::fixed("Keyboard shortcuts");

/// action: Next stage
pub static NEXT_STAGE: Text = Text::fixed("Next stage");

/// reader: No open files
pub static NO_OPEN_FILES: Text = Text::fixed("No open files");

/// action: Open…
pub static OPEN_BUTTON: Text = Text::fixed("Open…");

/// reader: Open files
pub static OPEN_FILES: Text = Text::fixed("Open files");

/// action: Open files…
pub static OPEN_FILES_BUTTON: Text = Text::fixed("Open files…");

/// empty: or run:
pub static OR_RUN: Text = Text::fixed("or run:");

/// reader: Place in the file
pub static PLACE_IN_FILE: Text = Text::fixed("Place in the file");

/// reader: Records
pub static RECORDS: Text = Text::fixed("Records");

/// reader: Files and fields
pub static SIDEBAR: Text = Text::fixed("Files and fields");

/// title: Stages
pub static STAGES: Text = Text::fixed("Stages");

/// label: Suggested
pub static SUGGESTED: Text = Text::fixed("Suggested");

/// reader: Switch theme
pub static SWITCH_THEME: Text = Text::fixed("Switch theme");

/// reader: Toggle sidebar
pub static TOGGLE_SIDEBAR: Text = Text::fixed("Toggle sidebar");

/// reader: Show or hide suggestions
pub static TOGGLE_SUGGESTIONS: Text = Text::fixed("Show or hide suggestions");

/// action: Wrap
pub static WRAP: Text = Text::fixed("Wrap");
