// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: {sentence}. Add --overwrite to replace it.
pub fn add_overwrite(sentence: impl Display) -> Text { Text::made(format!("{sentence}. Add --overwrite to replace it.")) }

/// error: {message} (line {line:plain}, column {column:plain})
pub fn at_place(column: u64, line: u64, message: impl Display) -> Text { Text::made(format!("{message} (line {line}, column {column})")) }

/// hint: The columns are the fields of a sample. Name them with --query to be sure.
pub static COLUMNS_SAMPLED: Text = Text::fixed("The columns are the fields of a sample. Name them with --query to be sure.");

/// warning: The document is broken at offset {offset:number}: {reason:text}. What follows there is missing.
pub fn document_broken(offset: u64, reason: &Text) -> Text { let offset = format::number(offset); Text::made(format!("The document is broken at offset {offset}: {reason}. What follows there is missing.")) }

/// error: The download cannot be offered: {reason:system}
pub fn download_not_offered(reason: impl Display) -> Text { Text::made(format!("The download cannot be offered: {reason}")) }

/// error: The download cannot be written: {error:system}
pub fn download_not_written(error: impl Display) -> Text { Text::made(format!("The download cannot be written: {error}")) }

/// part: download
pub static FILE_NAME: Text = Text::fixed("download");

/// reason: its folder is a link
pub static FOLDER_IS_LINK: Text = Text::fixed("its folder is a link");

/// error: --in: {name} has a record on each line. Only a JSON document has lists inside.
pub fn in_lines(name: impl Display) -> Text { Text::made(format!("--in: {name} has a record on each line. Only a JSON document has lists inside.")) }

/// error: --in: name the list by the way to it, such as orders, data.orders or ."odd name"
pub static IN_NAME: Text = Text::fixed("--in: name the list by the way to it, such as orders, data.orders or .\"odd name\"");

/// error: --in: {given} leads to no list and no object in {name}
pub fn in_nothing(given: impl Display, name: impl Display) -> Text { Text::made(format!("--in: {given} leads to no list and no object in {name}")) }

/// part: {count:number} broken record | {count:number} broken records
pub fn left_broken(count: u64) -> Text { let is_one = count == 1; let count = format::number(count); if is_one { Text::made(format!("{count} broken record")) } else { Text::made(format!("{count} broken records")) } }

/// part: {count:record} that is too large or took too much work | {count:record} that are too large or took too much work
pub fn left_large(count: u64) -> Text { let is_one = count == 1; let count = format::counted(count, "record", "records"); if is_one { Text::made(format!("{count} that is too large or took too much work")) } else { Text::made(format!("{count} that are too large or took too much work")) } }

/// part: {count:record} that is too large or took too much work: it is record {first:number} | {count:record} that are too large or took too much work: the first is record {first:number}
pub fn left_large_from(count: u64, first: u64) -> Text { let is_one = count == 1; let count = format::counted(count, "record", "records"); let first = format::number(first); if is_one { Text::made(format!("{count} that is too large or took too much work: it is record {first}")) } else { Text::made(format!("{count} that are too large or took too much work: the first is record {first}")) } }

/// label: {name}.changes.json
pub fn name_changes(name: impl Display) -> Text { Text::made(format!("{name}.changes.json")) }

/// label: {stem}.export.{extension}
pub fn name_export(extension: impl Display, stem: impl Display) -> Text { Text::made(format!("{stem}.export.{extension}")) }

/// label: {stem}.filtered.{extension}
pub fn name_filtered(extension: impl Display, stem: impl Display) -> Text { Text::made(format!("{stem}.filtered.{extension}")) }

/// reason: its name is taken
pub static NAME_TAKEN: Text = Text::fixed("its name is taken");

/// error: There is not enough space for the download
pub static NO_SPACE_FOR_DOWNLOAD: Text = Text::fixed("There is not enough space for the download");

/// reason: the file is not in its folder
pub static NOT_IN_FOLDER: Text = Text::fixed("the file is not in its folder");

/// error: {option}: {name} is not UTF-8 text
pub fn not_utf8_file(name: impl Display, option: impl Display) -> Text { Text::made(format!("{option}: {name} is not UTF-8 text")) }

/// error: {option}: {problem:text}
pub fn of_option(option: impl Display, problem: &Text) -> Text { Text::made(format!("{option}: {problem}")) }

/// error: --out does not take -. Leave out --out to write to standard output, or give ./- for a file with the name -.
pub static OUT_DASH: Text = Text::fixed("--out does not take -. Leave out --out to write to standard output, or give ./- for a file with the name -.");

/// error: {name} is the file that is read. Choose another name.
pub fn out_is_input(name: impl Display) -> Text { Text::made(format!("{name} is the file that is read. Choose another name.")) }

/// error: {name} leads to a file that has no name any more, so it cannot be replaced
pub fn out_nameless(name: impl Display) -> Text { Text::made(format!("{name} leads to a file that has no name any more, so it cannot be replaced")) }

/// error: {name} leads to a file that has no name any more, so it cannot be replaced. To write to standard output, leave --out away.
pub fn out_nameless_stdout(name: impl Display) -> Text { Text::made(format!("{name} leads to a file that has no name any more, so it cannot be replaced. To write to standard output, leave --out away.")) }

/// error: {name} is not a regular file, so it cannot be replaced
pub fn out_not_regular(name: impl Display) -> Text { Text::made(format!("{name} is not a regular file, so it cannot be replaced")) }

/// error: {name} is not a regular file, so it cannot be replaced. To write to standard output, leave --out away.
pub fn out_not_regular_stdout(name: impl Display) -> Text { Text::made(format!("{name} is not a regular file, so it cannot be replaced. To write to standard output, leave --out away.")) }

/// status: Exporting {percent:plain}%
pub fn progress(percent: u64) -> Text { Text::made(format!("Exporting {percent}%")) }

/// part: standard output
pub static STANDARD_OUTPUT: Text = Text::fixed("standard output");

/// error: Standard output goes to {name}, which is the file that is read. Choose another one.
pub fn stdout_is_input(name: impl Display) -> Text { Text::made(format!("Standard output goes to {name}, which is the file that is read. Choose another one.")) }

/// reason: bigjson has stopped
pub static STOPPED: Text = Text::fixed("bigjson has stopped");

/// status: Stopped, but the new file is complete
pub static STOPPED_COMPLETE: Text = Text::fixed("Stopped, but the new file is complete");

/// status: Stopped. Nothing was written.
pub static STOPPED_NOTHING: Text = Text::fixed("Stopped. Nothing was written.");

/// status: Stopped
pub static STOPPED_UNSAID: Text = Text::fixed("Stopped");

/// error: {option}: This query is too long
pub fn too_long_query(option: impl Display) -> Text { Text::made(format!("{option}: This query is too long")) }

/// error: A record has changes at more than {limit:number} places, so it cannot be exported. Save the changes, then export.
pub fn too_many_changes(limit: u64) -> Text { let limit = format::number(limit); Text::made(format!("A record has changes at more than {limit} places, so it cannot be exported. Save the changes, then export.")) }

/// error: {max:number} downloads are waiting already. Try again in a minute.
pub fn too_many_downloads(max: u64) -> Text { let max = format::number(max); Text::made(format!("{max} downloads are waiting already. Try again in a minute.")) }

/// error: {option}: {name} cannot be read: {error:system}
pub fn unreadable_file(error: impl Display, name: impl Display, option: impl Display) -> Text { Text::made(format!("{option}: {name} cannot be read: {error}")) }

/// error: This value is too long
pub static VALUE_TOO_LONG: Text = Text::fixed("This value is too long");

/// notification: Exported {count:record}
pub fn wrote(count: u64) -> Text { let count = format::counted(count, "record", "records"); Text::made(format!("Exported {count}")) }

/// notification: Exported {count:record}. Left out {left:text}.
pub fn wrote_left_out(count: u64, left: &Text) -> Text { let count = format::counted(count, "record", "records"); Text::made(format!("Exported {count}. Left out {left}.")) }

/// notification: Exported {count:record}. Left out {broken:text} and {large:text}.
pub fn wrote_left_out_both(broken: &Text, count: u64, large: &Text) -> Text { let count = format::counted(count, "record", "records"); Text::made(format!("Exported {count}. Left out {broken} and {large}.")) }
