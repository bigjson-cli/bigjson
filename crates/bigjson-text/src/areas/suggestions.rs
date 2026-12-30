// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// reader: All suggestions
pub static ALL_SUGGESTIONS: Text = Text::fixed("All suggestions");

/// label: Broken records
pub static BROKEN_LINES: Text = Text::fixed("Broken records");

/// label: Format outliers
pub static FORMAT_OUTLIERS: Text = Text::fixed("Format outliers");

/// hint: Hide suggestions
pub static HIDE_SUGGESTIONS: Text = Text::fixed("Hide suggestions");

/// action: {count:item} · Zoom in
pub fn items_zoom_in(count: u64) -> Text { let count = format::counted(count, "item", "items"); Text::made(format!("{count} · Zoom in")) }

/// label: Large records
pub static LARGE_RECORDS: Text = Text::fixed("Large records");

/// label: Missing fields
pub static MISSING_FIELDS: Text = Text::fixed("Missing fields");

/// action: More…
pub static MORE_SUGGESTIONS: Text = Text::fixed("More…");

/// hint: {count:number} more are not listed
pub fn not_listed(count: u64) -> Text { let count = format::number(count); Text::made(format!("{count} more are not listed")) }

/// label: Nulls and empties
pub static NULLS_AND_EMPTIES: Text = Text::fixed("Nulls and empties");

/// label: Numbers
pub static NUMBERS: Text = Text::fixed("Numbers");

/// status: Reading a sample…
pub static READING_SAMPLE: Text = Text::fixed("Reading a sample…");

/// hint: Show suggestions
pub static SHOW_SUGGESTIONS: Text = Text::fixed("Show suggestions");

/// label: Type outliers
pub static TYPE_OUTLIERS: Text = Text::fixed("Type outliers");

/// label: Values
pub static VALUES: Text = Text::fixed("Values");

/// action: Zoom in
pub static ZOOM_IN: Text = Text::fixed("Zoom in");
