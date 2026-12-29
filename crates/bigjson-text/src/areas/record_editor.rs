// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// action: Apply
pub static APPLY: Text = Text::fixed("Apply");

/// notification: This menu is out of date. Open it again to rename the key.
pub static MENU_OUTDATED: Text = Text::fixed("This menu is out of date. Open it again to rename the key.");

/// notification: The record may have changed, and your text for the new name is lost
pub static NAME_LOST: Text = Text::fixed("The record may have changed, and your text for the new name is lost");

/// reader: New key
pub static NEW_KEY: Text = Text::fixed("New key");

/// error: This change cannot be made. Your text stays here.
pub static NOT_MADE: Text = Text::fixed("This change cannot be made. Your text stays here.");

/// reader: Record as JSON
pub static RECORD_AS_JSON: Text = Text::fixed("Record as JSON");

/// title: Rename key
pub static RENAME_KEY: Text = Text::fixed("Rename key");

/// error: This record has {bytes:bytes}, and the limit is {limit:bytes}. Edit single values.
pub fn too_large_to_edit(bytes: u64, limit: u64) -> Text { let bytes = format::bytes(bytes); let limit = format::bytes(limit); Text::made(format!("This record has {bytes}, and the limit is {limit}. Edit single values.")) }

/// status: Valid JSON
pub static VALID_JSON: Text = Text::fixed("Valid JSON");
