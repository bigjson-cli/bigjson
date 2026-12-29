// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// reader: About {field}
pub fn about(field: impl Display) -> Text { Text::made(format!("About {field}")) }

/// label: All files
pub static ALL_FILES: Text = Text::fixed("All files");

/// label: arr
pub static BADGE_ARRAY: Text = Text::fixed("arr");

/// label: bool
pub static BADGE_BOOLEAN: Text = Text::fixed("bool");

/// label: int
pub static BADGE_INTEGER: Text = Text::fixed("int");

/// label: mix
pub static BADGE_MIX: Text = Text::fixed("mix");

/// label: null
pub static BADGE_NULL: Text = Text::fixed("null");

/// label: num
pub static BADGE_NUMBER: Text = Text::fixed("num");

/// label: obj
pub static BADGE_OBJECT: Text = Text::fixed("obj");

/// label: str
pub static BADGE_STRING: Text = Text::fixed("str");

/// status: {count:plain} billion
pub fn billion(count: u64) -> Text { Text::made(format!("{count} billion")) }

/// action: Close and delete
pub static CLOSE_AND_DELETE: Text = Text::fixed("Close and delete");

/// question: Close {name}?
pub fn close_file(name: impl Display) -> Text { Text::made(format!("Close {name}?")) }

/// question: Close {name} and {count:number} other file? | Close {name} and {count:number} other files?
pub fn close_file_and_others(count: u64, name: impl Display) -> Text { let is_one = count == 1; let count = format::number(count); if is_one { Text::made(format!("Close {name} and {count} other file?")) } else { Text::made(format!("Close {name} and {count} other files?")) } }

/// action: Close {count:file}
pub fn close_files(count: u64) -> Text { let count = format::counted(count, "file", "files"); Text::made(format!("Close {count}")) }

/// reader: Close {name}
pub fn close_named(name: impl Display) -> Text { Text::made(format!("Close {name}")) }

/// action: Close the others
pub static CLOSE_OTHERS: Text = Text::fixed("Close the others");

/// question: Close {count:number} files that were piped in?
pub fn close_piped(count: u64) -> Text { let count = format::number(count); Text::made(format!("Close {count} files that were piped in?")) }

/// question: Close {count:number} files that were piped in and {others:number} other file? | Close {count:number} files that were piped in and {others:number} other files?
pub fn close_piped_and_others(count: u64, others: u64) -> Text { let is_one = others == 1; let count = format::number(count); let others = format::number(others); if is_one { Text::made(format!("Close {count} files that were piped in and {others} other file?")) } else { Text::made(format!("Close {count} files that were piped in and {others} other files?")) } }

/// label: Conditions
pub static CONDITIONS: Text = Text::fixed("Conditions");

/// warning: Their copies are deleted. What was piped in cannot be opened again.
pub static COPIES_GONE: Text = Text::fixed("Their copies are deleted. What was piped in cannot be opened again.");

/// warning: The copy is deleted too. The file that you dropped stays as it is.
pub static COPY_DELETED_TOO: Text = Text::fixed("The copy is deleted too. The file that you dropped stays as it is.");

/// warning: The copy of {name} is deleted. What was piped in cannot be opened again.
pub fn copy_gone(name: impl Display) -> Text { Text::made(format!("The copy of {name} is deleted. What was piped in cannot be opened again.")) }

/// warning: Its {count:number} indexes ({size:bytes}) are deleted. {after:text}
pub fn count_indexes_and_after(after: &Text, count: u64, size: u64) -> Text { let count = format::number(count); let size = format::bytes(size); Text::made(format!("Its {count} indexes ({size}) are deleted. {after}")) }

/// hint: The file stays as it is.
pub static FILE_STAYS: Text = Text::fixed("The file stays as it is.");

/// reader: Files
pub static FILES: Text = Text::fixed("Files");

/// warning: {sentence:text} The files stay as they are.
pub fn files_stay(sentence: &Text) -> Text { Text::made(format!("{sentence} The files stay as they are.")) }

/// action: Find it…
pub static FIND_IT: Text = Text::fixed("Find it…");

/// hint: Only the first {count:plain} entries are shown.
pub fn first_entries(count: u64) -> Text { Text::made(format!("Only the first {count} entries are shown.")) }

/// reader: Folder
pub static FOLDER: Text = Text::fixed("Folder");

/// label: In numbers
pub static IN_NUMBERS: Text = Text::fixed("In numbers");

/// warning: Its index ({size:bytes}) is deleted. {after:text}
pub fn index_and_after(after: &Text, size: u64) -> Text { let size = format::bytes(size); Text::made(format!("Its index ({size}) is deleted. {after}")) }

/// action: Indexes…
pub static INDEXES: Text = Text::fixed("Indexes…");

/// warning: Its indexes ({size:bytes}) are deleted. {after:text}
pub fn indexes_and_after(after: &Text, size: u64) -> Text { let size = format::bytes(size); Text::made(format!("Its indexes ({size}) are deleted. {after}")) }

/// warning: Its indexes ({size:bytes}) are deleted.
pub fn indexes_of_file(size: u64) -> Text { let size = format::bytes(size); Text::made(format!("Its indexes ({size}) are deleted.")) }

/// warning: The indexes of {count:number} of them ({size:bytes}) are deleted.
pub fn indexes_of_some(count: u64, size: u64) -> Text { let count = format::number(count); let size = format::bytes(size); Text::made(format!("The indexes of {count} of them ({size}) are deleted.")) }

/// label: JSON files
pub static JSON_FILES: Text = Text::fixed("JSON files");

/// hint: {share} look like {kind}
pub fn look_like(kind: impl Display, share: impl Display) -> Text { Text::made(format!("{share} look like {kind}")) }

/// label: maximum
pub static MAXIMUM: Text = Text::fixed("maximum");

/// label: median
pub static MEDIAN: Text = Text::fixed("median");

/// label: minimum
pub static MINIMUM: Text = Text::fixed("minimum");

/// empty: No matching field
pub static NO_FIELD: Text = Text::fixed("No matching field");

/// empty: No matching file
pub static NO_FILE: Text = Text::fixed("No matching file");

/// status: may not be read
pub static NO_PERMISSION: Text = Text::fixed("may not be read");

/// status: not found
pub static NOT_FOUND: Text = Text::fixed("not found");

/// status: not opened: somebody else made this session
pub static NOT_OPENED: Text = Text::fixed("not opened: somebody else made this session");

/// action: Open {count:plain} files
pub fn open_count(count: u64) -> Text { Text::made(format!("Open {count} files")) }

/// action: Open file
pub static OPEN_FILE: Text = Text::fixed("Open file");

/// title: Open files
pub static OPEN_TITLE: Text = Text::fixed("Open files");

/// hint: The other file stays on the disk as it is.
pub static OTHER_STAYS: Text = Text::fixed("The other file stays on the disk as it is.");

/// hint: The other files stay on the disk as they are.
pub static OTHERS_STAY: Text = Text::fixed("The other files stay on the disk as they are.");

/// status: outside the folders of --root
pub static OUTSIDE_ROOT: Text = Text::fixed("outside the folders of --root");

/// label: p95
pub static P95: Text = Text::fixed("p95");

/// hint: Only a part of the fields is listed.
pub static PARTLY: Text = Text::fixed("Only a part of the fields is listed.");

/// label: Recent
pub static RECENT: Text = Text::fixed("Recent");

/// status: {count:text} records · {size:bytes}
pub fn records_and_size(count: &Text, size: u64) -> Text { let size = format::bytes(size); Text::made(format!("{count} records · {size}")) }

/// action: Reopen as JSON
pub static REOPEN_JSON: Text = Text::fixed("Reopen as JSON");

/// action: Reopen as JSONL
pub static REOPEN_JSONL: Text = Text::fixed("Reopen as JSONL");

/// error: bigjson is still opening this file. Try again in a moment.
pub static STILL_OPENING: Text = Text::fixed("bigjson is still opening this file. Try again in a moment.");

/// warning: bigjson stops reading standard input. The copy of {name} is deleted. What was piped in cannot be opened again.
pub fn stops_and_copy_gone(name: impl Display) -> Text { Text::made(format!("bigjson stops reading standard input. The copy of {name} is deleted. What was piped in cannot be opened again.")) }

/// warning: bigjson stops reading standard input.
pub static STOPS_READING: Text = Text::fixed("bigjson stops reading standard input.");

/// hint: {share} of the strings look like {kind}
pub fn strings_look_like(kind: impl Display, share: impl Display) -> Text { Text::made(format!("{share} of the strings look like {kind}")) }

/// action: Take out
pub static TAKE_OUT: Text = Text::fixed("Take out");

/// question: Take {name} out of the session?
pub fn take_out_file(name: impl Display) -> Text { Text::made(format!("Take {name} out of the session?")) }

/// question: Take {count:file} out of the session?
pub fn take_out_files(count: u64) -> Text { let count = format::counted(count, "file", "files"); Text::made(format!("Take {count} out of the session?")) }

/// action: Take out of the session
pub static TAKE_OUT_OF_SESSION: Text = Text::fixed("Take out of the session");

/// label: Top values
pub static TOP_VALUES: Text = Text::fixed("Top values");

/// label: Types seen
pub static TYPES_SEEN: Text = Text::fixed("Types seen");

/// reader: Which files
pub static WHICH_FILES: Text = Text::fixed("Which files");
