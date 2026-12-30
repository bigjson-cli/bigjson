// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// reader: Changed
pub static BAR_CHANGED: Text = Text::fixed("Changed");

/// reader: Deleted
pub static BAR_DELETED: Text = Text::fixed("Deleted");

/// reader: New record
pub static BAR_NEW: Text = Text::fixed("New record");

/// notification: Pending changes are lost
pub static CHANGES_LOST: Text = Text::fixed("Pending changes are lost");

/// action: Delete record
pub static DELETE_RECORD: Text = Text::fixed("Delete record");

/// error: A bulk change deletes this record. Revert it in Changes.
pub static DELETED_IN_BULK: Text = Text::fixed("A bulk change deletes this record. Revert it in Changes.");

/// question: {file} and {others:number} other file have pending changes. Discard them and switch? | {file} and {others:number} other files have pending changes. Discard them and switch?
pub fn discard_all_and_switch(file: impl Display, others: u64) -> Text { let is_one = others == 1; let others = format::number(others); if is_one { Text::made(format!("{file} and {others} other file have pending changes. Discard them and switch?")) } else { Text::made(format!("{file} and {others} other files have pending changes. Discard them and switch?")) } }

/// question: {file} has pending changes. Discard them and switch?
pub fn discard_and_switch(file: impl Display) -> Text { Text::made(format!("{file} has pending changes. Discard them and switch?")) }

/// notification: The record that you were editing is gone, and your text for it is lost
pub static DRAFT_GONE: Text = Text::fixed("The record that you were editing is gone, and your text for it is lost");

/// notification: Another list was opened, and your text for a record is lost
pub static DRAFT_LEFT: Text = Text::fixed("Another list was opened, and your text for a record is lost");

/// notification: The file was saved or read again, and your text for a record is lost
pub static DRAFT_LOST: Text = Text::fixed("The file was saved or read again, and your text for a record is lost");

/// action: Duplicate record
pub static DUPLICATE_RECORD: Text = Text::fixed("Duplicate record");

/// notification: Duplicated below
pub static DUPLICATED: Text = Text::fixed("Duplicated below");

/// action: Edit
pub static EDIT: Text = Text::fixed("Edit");

/// action: Edit record as JSON
pub static EDIT_RECORD: Text = Text::fixed("Edit record as JSON");

/// action: Insert record above
pub static INSERT_ABOVE: Text = Text::fixed("Insert record above");

/// action: Insert record below
pub static INSERT_BELOW: Text = Text::fixed("Insert record below");

/// action: Insert record
pub static INSERT_RECORD: Text = Text::fixed("Insert record");

/// error: This record is not valid JSON. Edit it as a whole.
pub static IS_BROKEN: Text = Text::fixed("This record is not valid JSON. Edit it as a whole.");

/// error: Restore the record before editing it
pub static IS_DELETED: Text = Text::fixed("Restore the record before editing it");

/// error: A new value in an object needs a key. Edit the record around it.
pub static IS_OBJECT: Text = Text::fixed("A new value in an object needs a key. Edit the record around it.");

/// error: This file holds one single value, so there is no place for another one
pub static IS_ONE_VALUE: Text = Text::fixed("This file holds one single value, so there is no place for another one");

/// notification: This menu is out of date. Open it again.
pub static MENU_OUTDATED: Text = Text::fixed("This menu is out of date. Open it again.");

/// error: This object has this key already
pub static NAME_TAKEN: Text = Text::fixed("This object has this key already");

/// part: new
pub static NEW_NUMBER: Text = Text::fixed("new");

/// reader: New value as JSON
pub static NEW_VALUE: Text = Text::fixed("New value as JSON");

/// part: no longer matches
pub static NO_LONGER_MATCHES: Text = Text::fixed("no longer matches");

/// error: There is no room for more pending changes. Save, or undo some.
pub static NO_ROOM: Text = Text::fixed("There is no room for more pending changes. Save, or undo some.");

/// error: This change is no longer pending
pub static NO_SUCH_CHANGE: Text = Text::fixed("This change is no longer pending");

/// error: Not valid JSON. Text needs double quotes, as in "warn".
pub static NO_VALUE: Text = Text::fixed("Not valid JSON. Text needs double quotes, as in \"warn\".");

/// error: This list is not in the file yet. Save to open it.
pub static NOT_IN_THE_FILE: Text = Text::fixed("This list is not in the file yet. Save to open it.");

/// error: Not valid JSON: {reason:text}
pub fn not_json(reason: &Text) -> Text { Text::made(format!("Not valid JSON: {reason}")) }

/// error: The file was saved or read again, so nothing was changed. Try again.
pub static NOTHING_CHANGED: Text = Text::fixed("The file was saved or read again, so nothing was changed. Try again.");

/// part: show one file first
pub static ONE_FILE_FIRST: Text = Text::fixed("show one file first");

/// error: Show one file to edit its records
pub static ONE_FILE_TO_EDIT: Text = Text::fixed("Show one file to edit its records");

/// error: These records are not open
pub static RECORDS_NOT_OPEN: Text = Text::fixed("These records are not open");

/// action: Rename key…
pub static RENAME_KEY: Text = Text::fixed("Rename key…");

/// action: Restore
pub static RESTORE: Text = Text::fixed("Restore");

/// action: Restore record
pub static RESTORE_RECORD: Text = Text::fixed("Restore record");

/// reader: {line:text}, changed
pub fn said_changed(line: &Text) -> Text { Text::made(format!("{line}, changed")) }

/// reader: {line:text}, deleted
pub fn said_deleted(line: &Text) -> Text { Text::made(format!("{line}, deleted")) }

/// reader: {line:text}, new record
pub fn said_new(line: &Text) -> Text { Text::made(format!("{line}, new record")) }

/// reader: {line:text}, no longer matches
pub fn said_no_match(line: &Text) -> Text { Text::made(format!("{line}, no longer matches")) }

/// hint: Stays listed until the filter is applied again
pub static STAYS_LISTED: Text = Text::fixed("Stays listed until the filter is applied again");

/// error: Still counting
pub static STILL_COUNTING: Text = Text::fixed("Still counting");

/// question: {file} is being saved. Stop the save, discard the changes and switch?
pub fn stop_save_and_switch(file: impl Display) -> Text { Text::made(format!("{file} is being saved. Stop the save, discard the changes and switch?")) }

/// error: There are too many bulk changes. Save, or discard some.
pub static TOO_MANY_BULK: Text = Text::fixed("There are too many bulk changes. Save, or discard some.");

/// error: This changes too many places at once. The limit is {limit:number}.
pub fn too_many_places(limit: u64) -> Text { let limit = format::number(limit); Text::made(format!("This changes too many places at once. The limit is {limit}.")) }

/// notification: The value that you were editing is gone. Your text for it is lost.
pub static VALUE_GONE: Text = Text::fixed("The value that you were editing is gone. Your text for it is lost.");

/// error: Wait until the save is done
pub static WAIT_FOR_SAVE: Text = Text::fixed("Wait until the save is done");

/// error: {file} has {count:change}, which would be lost
pub fn would_be_lost(count: u64, file: impl Display) -> Text { let count = format::counted(count, "pending change", "pending changes"); Text::made(format!("{file} has {count}, which would be lost")) }

/// error: Zoom in to edit this list
pub static ZOOM_TO_EDIT: Text = Text::fixed("Zoom in to edit this list");
