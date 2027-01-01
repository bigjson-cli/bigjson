// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// status: {here:text} · {count:number} out of view
pub fn and_out_of_view(count: u64, here: &Text) -> Text { let count = format::number(count); Text::made(format!("{here} · {count} out of view")) }

/// reader: Pending changes
pub static BAR: Text = Text::fixed("Pending changes");

/// status: {count:change}
pub fn bar_count(count: u64) -> Text { let count = format::counted(count, "pending change", "pending changes"); Text::made(count) }

/// status: {file:data} · {state:text}
pub fn bar_of(file: impl Display, state: &Text) -> Text { Text::made(format!("{file} · {state}")) }

/// label: Delete {count:record} where
pub fn bulk_delete(count: u64) -> Text { let count = format::counted(count, "record", "records"); Text::made(format!("Delete {count} where")) }

/// label: Remove {path:apart} from {count:record} where
pub fn bulk_remove(count: u64, path: impl Display) -> Text { let count = format::counted(count, "record", "records"); let path = format!("\u{2068}{path}\u{2069}"); Text::made(format!("Remove {path} from {count} where")) }

/// label: Rename {path:apart} to {name:apart} in {count:record} where
pub fn bulk_rename(count: u64, name: impl Display, path: impl Display) -> Text { let count = format::counted(count, "record", "records"); let name = format!("\u{2068}{name}\u{2069}"); let path = format!("\u{2068}{path}\u{2069}"); Text::made(format!("Rename {path} to {name} in {count} where")) }

/// label: Set {path:apart} to {value:apart} in {count:record} where
pub fn bulk_set(count: u64, path: impl Display, value: impl Display) -> Text { let count = format::counted(count, "record", "records"); let path = format!("\u{2068}{path}\u{2069}"); let value = format!("\u{2068}{value}\u{2069}"); Text::made(format!("Set {path} to {value} in {count} where")) }

/// warning: This file changed on the disk. Its pending changes cannot be applied to it.
pub static CANNOT_BE_APPLIED: Text = Text::fixed("This file changed on the disk. Its pending changes cannot be applied to it.");

/// action: Changes
pub static CHANGES: Text = Text::fixed("Changes");

/// status: {count:number} change in {file:apart} | {count:number} changes in {file:apart}
pub fn changes_in_file(count: u64, file: impl Display) -> Text { let is_one = count == 1; let count = format::number(count); let file = format!("\u{2068}{file}\u{2069}"); if is_one { Text::made(format!("{count} change in {file}")) } else { Text::made(format!("{count} changes in {file}")) } }

/// status: {count:number} changes in {files:file}
pub fn changes_in_files(count: u64, files: u64) -> Text { let count = format::number(count); let files = format::counted(files, "file", "files"); Text::made(format!("{count} changes in {files}")) }

/// question: Close {file:apart}?
pub fn close_file(file: impl Display) -> Text { let file = format!("\u{2068}{file}\u{2069}"); Text::made(format!("Close {file}?")) }

/// question: Close {files:file}?
pub fn close_files(files: u64) -> Text { let files = format::counted(files, "file", "files"); Text::made(format!("Close {files}?")) }

/// action: Close without saving
pub static CLOSE_WITHOUT_SAVING: Text = Text::fixed("Close without saving");

/// notification: {file:apart} is no longer open. Check whether it was saved.
pub fn closed_while_saving(file: impl Display) -> Text { let file = format!("\u{2068}{file}\u{2069}"); Text::made(format!("{file} is no longer open. Check whether it was saved.")) }

/// warning: After the save, bigjson deletes its copy of the piped data
pub static DELETES_COPY: Text = Text::fixed("After the save, bigjson deletes its copy of the piped data");

/// notification: The file was saved or read again. Open the dialog again.
pub static DIALOG_CLOSED: Text = Text::fixed("The file was saved or read again. Open the dialog again.");

/// notification: The records were opened again. Open the dialog again.
pub static DIALOG_OUTDATED: Text = Text::fixed("The records were opened again. Open the dialog again.");

/// action: Discard all
pub static DISCARD_ALL: Text = Text::fixed("Discard all");

/// action: Discard changes and reload
pub static DISCARD_AND_RELOAD: Text = Text::fixed("Discard changes and reload");

/// action: Discard changes and switch
pub static DISCARD_AND_SWITCH: Text = Text::fixed("Discard changes and switch");

/// warning: This discards {count:change} in {files:file}. The files on the disk stay as they are.
pub fn discard_in_files(count: u64, files: u64) -> Text { let count = format::counted(count, "pending change", "pending changes"); let files = format::counted(files, "file", "files"); Text::made(format!("This discards {count} in {files}. The files on the disk stay as they are.")) }

/// warning: This discards {count:change} to {file:apart}. The file on the disk stays as it is.
pub fn discard_text(count: u64, file: impl Display) -> Text { let count = format::counted(count, "pending change", "pending changes"); let file = format!("\u{2068}{file}\u{2069}"); Text::made(format!("This discards {count} to {file}. The file on the disk stays as it is.")) }

/// question: Discard all changes?
pub static DISCARD_TITLE: Text = Text::fixed("Discard all changes?");

/// notification: Nothing was saved. First apply the record that you are editing.
pub static DRAFT_NOT_SAVED: Text = Text::fixed("Nothing was saved. First apply the record that you are editing.");

/// warning: What is added while the file is saved, or after that, is lost. bigjson stops reading the piped data.
pub static ENDS_READING: Text = Text::fixed("What is added while the file is saved, or after that, is lost. bigjson stops reading the piped data.");

/// action: Export pending changes
pub static EXPORT_CHANGES: Text = Text::fixed("Export pending changes");

/// notification: The export was stopped. Start it again.
pub static EXPORT_STOPPED: Text = Text::fixed("The export was stopped. Start it again.");

/// hint: The files on the disk stay as they are
pub static FILES_STAY: Text = Text::fixed("The files on the disk stay as they are");

/// hint: Go to this record
pub static GO_TO_RECORD: Text = Text::fixed("Go to this record");

/// hint: Has pending changes
pub static HAS_CHANGES: Text = Text::fixed("Has pending changes");

/// part: {path:apart} renamed
pub fn key_renamed(path: impl Display) -> Text { let path = format!("\u{2068}{path}\u{2069}"); Text::made(format!("{path} renamed")) }

/// warning: Another program still writes to the old {file:apart}. What it writes is not in the saved file.
pub fn late_changes(file: impl Display) -> Text { let file = format!("\u{2068}{file}\u{2069}"); Text::made(format!("Another program still writes to the old {file}. What it writes is not in the saved file.")) }

/// warning: It has {count:change}. It will be lost. The file on the disk stays as it is. | It has {count:change}. They will be lost. The file on the disk stays as it is.
pub fn lost_but_not_the_file(count: u64) -> Text { let is_one = count == 1; let count = format::counted(count, "pending change", "pending changes"); if is_one { Text::made(format!("It has {count}. It will be lost. The file on the disk stays as it is.")) } else { Text::made(format!("It has {count}. They will be lost. The file on the disk stays as it is.")) } }

/// warning: {count:change} in {files:file} will be lost
pub fn lost_in_files(count: u64, files: u64) -> Text { let count = format::counted(count, "pending change", "pending changes"); let files = format::counted(files, "file", "files"); Text::made(format!("{count} in {files} will be lost")) }

/// part: and {count:number} more
pub fn more_files(count: u64) -> Text { let count = format::number(count); Text::made(format!("and {count} more")) }

/// status: {count:number} more change in a file out of view | {count:number} more changes in files out of view
pub fn more_out_of_view(count: u64) -> Text { let is_one = count == 1; let count = format::number(count); if is_one { Text::made(format!("{count} more change in a file out of view")) } else { Text::made(format!("{count} more changes in files out of view")) } }

/// label: New record
pub static NEW_RECORD: Text = Text::fixed("New record");

/// label: New record after {number:number}
pub fn new_record_after(number: u64) -> Text { let number = format::number(number); Text::made(format!("New record after {number}")) }

/// label: New record at the start
pub static NEW_RECORD_FIRST: Text = Text::fixed("New record at the start");

/// reader: {step:text}, nothing is pending
pub fn none_left(step: &Text) -> Text { Text::made(format!("{step}, nothing is pending")) }

/// title: {file:apart} was not saved
pub fn not_saved(file: impl Display) -> Text { let file = format!("\u{2068}{file}\u{2069}"); Text::made(format!("{file} was not saved")) }

/// empty: No pending changes. Double-click a value to edit it.
pub static NOTHING: Text = Text::fixed("No pending changes. Double-click a value to edit it.");

/// status: {count:number} change in a file out of view | {count:number} changes in files out of view
pub fn out_of_view(count: u64) -> Text { let is_one = count == 1; let count = format::number(count); if is_one { Text::made(format!("{count} change in a file out of view")) } else { Text::made(format!("{count} changes in files out of view")) } }

/// label: Path
pub static PATH: Text = Text::fixed("Path");

/// error: Type a path
pub static PATH_MISSING: Text = Text::fixed("Type a path");

/// question: Read {file:apart} again?
pub fn read_again(file: impl Display) -> Text { let file = format!("\u{2068}{file}\u{2069}"); Text::made(format!("Read {file} again?")) }

/// part: deleted
pub static RECORD_DELETED: Text = Text::fixed("deleted");

/// notification: This record is gone, or it does not match the filter
pub static RECORD_NOT_SHOWN: Text = Text::fixed("This record is gone, or it does not match the filter");

/// part: renamed
pub static RECORD_RENAMED: Text = Text::fixed("renamed");

/// action: Redo
pub static REDO: Text = Text::fixed("Redo");

/// reader: Redo is done
pub static REDO_DONE: Text = Text::fixed("Redo is done");

/// action: Replace
pub static REPLACE: Text = Text::fixed("Replace");

/// question: {file:apart} exists. Replace it?
pub fn replace_file(file: impl Display) -> Text { let file = format!("\u{2068}{file}\u{2069}"); Text::made(format!("{file} exists. Replace it?")) }

/// hint: Its value or record is gone. Save leaves this change out.
pub static RESTS: Text = Text::fixed("Its value or record is gone. Save leaves this change out.");

/// action: Revert
pub static REVERT: Text = Text::fixed("Revert");

/// reader: Revert this change
pub static REVERT_CHANGE: Text = Text::fixed("Revert this change");

/// action: Save anyway
pub static SAVE_ANYWAY: Text = Text::fixed("Save anyway");

/// question: Save {file:apart} anyway?
pub fn save_anyway_title(file: impl Display) -> Text { let file = format!("\u{2068}{file}\u{2069}"); Text::made(format!("Save {file} anyway?")) }

/// action: Save as…
pub static SAVE_AS: Text = Text::fixed("Save as…");

/// title: Save as
pub static SAVE_AS_TITLE: Text = Text::fixed("Save as");

/// notification: Saved
pub static SAVED: Text = Text::fixed("Saved");

/// notification: Saved as {file:apart}
pub fn saved_as(file: impl Display) -> Text { let file = format!("\u{2068}{file}\u{2069}"); Text::made(format!("Saved as {file}")) }

/// notification: Saved {files:file}
pub fn saved_files(files: u64) -> Text { let files = format::counted(files, "file", "files"); Text::made(format!("Saved {files}")) }

/// notification: Saved {files:file}, but not the record that you are editing. Apply it and save again.
pub fn saved_files_without_draft(files: u64) -> Text { let files = format::counted(files, "file", "files"); Text::made(format!("Saved {files}, but not the record that you are editing. Apply it and save again.")) }

/// notification: Saved, but not the record that you are editing. Apply it and save again.
pub static SAVED_WITHOUT_DRAFT: Text = Text::fixed("Saved, but not the record that you are editing. Apply it and save again.");

/// action: Show older
pub static SHOW_OLDER: Text = Text::fixed("Show older");

/// hint: Your file is unchanged and your changes are still pending
pub static STILL_PENDING: Text = Text::fixed("Your file is unchanged and your changes are still pending");

/// action: Stop the save and switch
pub static STOP_AND_SWITCH: Text = Text::fixed("Stop the save and switch");

/// action: Switch anyway
pub static SWITCH_ANYWAY: Text = Text::fixed("Switch anyway");

/// question: Switch anyway?
pub static SWITCH_ANYWAY_TITLE: Text = Text::fixed("Switch anyway?");

/// question: Stop the save and switch?
pub static SWITCH_WHILE_SAVING: Text = Text::fixed("Stop the save and switch?");

/// question: Discard the changes and switch?
pub static SWITCH_WITH_CHANGES: Text = Text::fixed("Discard the changes and switch?");

/// action: Undo
pub static UNDO: Text = Text::fixed("Undo");

/// reader: Undo is done
pub static UNDO_DONE: Text = Text::fixed("Undo is done");

/// label: {record:text} · {what:text}
pub fn what_changed(record: &Text, what: &Text) -> Text { Text::made(format!("{record} · {what}")) }

/// part: whole record
pub static WHOLE_RECORD: Text = Text::fixed("whole record");

/// warning: It has {count:change}. It will be lost. | It has {count:change}. They will be lost.
pub fn will_be_lost(count: u64) -> Text { let is_one = count == 1; let count = format::counted(count, "pending change", "pending changes"); if is_one { Text::made(format!("It has {count}. It will be lost.")) } else { Text::made(format!("It has {count}. They will be lost.")) } }

/// status: Writing a new copy… {share:percent0}
pub fn writing(share: f64) -> Text { let share = format::percent0(share); Text::made(format!("Writing a new copy… {share}")) }
