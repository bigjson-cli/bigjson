// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// warning: {name:apart} changed on the disk. Reload it to see the new content.
pub fn changed(name: impl Display) -> Text { let name = format!("\u{2068}{name}\u{2069}"); Text::made(format!("{name} changed on the disk. Reload it to see the new content.")) }

/// action: Close
pub static CLOSE: Text = Text::fixed("Close");

/// status: Connecting again…
pub static CONNECTING: Text = Text::fixed("Connecting again…");

/// warning: {name:apart} was deleted. bigjson still shows what it had open.
pub fn deleted(name: impl Display) -> Text { let name = format!("\u{2068}{name}\u{2069}"); Text::made(format!("{name} was deleted. bigjson still shows what it had open.")) }

/// empty: This file has no records
pub static FILE_EMPTY: Text = Text::fixed("This file has no records");

/// warning: {count:file} was not opened: a link leads out of the project now | {count:file} were not opened: each has a link that leads out of the project now
pub fn links_lead_out(count: u64) -> Text { let is_one = count == 1; let count = format::counted(count, "file", "files"); if is_one { Text::made(format!("{count} was not opened: a link leads out of the project now")) } else { Text::made(format!("{count} were not opened: each has a link that leads out of the project now")) } }

/// empty: This list is empty
pub static LIST_EMPTY: Text = Text::fixed("This list is empty");

/// warning: This session was made by somebody else. {count:file} was not opened. | This session was made by somebody else. {count:file} were not opened.
pub fn made_by_another(count: u64) -> Text { let is_one = count == 1; let count = format::counted(count, "file", "files"); if is_one { Text::made(format!("This session was made by somebody else. {count} was not opened.")) } else { Text::made(format!("This session was made by somebody else. {count} were not opened.")) } }

/// title: Files that were not opened
pub static NOT_OPENED_TITLE: Text = Text::fixed("Files that were not opened");

/// empty: This object has no keys
pub static OBJECT_EMPTY: Text = Text::fixed("This object has no keys");

/// notification: {file}: {notification:text}
pub fn of_file(file: impl Display, notification: &Text) -> Text { Text::made(format!("{file}: {notification}")) }

/// action: Open them all
pub static OPEN_ALL: Text = Text::fixed("Open them all");

/// notification: {count:record} was added | {count:record} were added
pub fn records_added(count: u64) -> Text { let is_one = count == 1; let count = format::counted(count, "record", "records"); if is_one { Text::made(format!("{count} was added")) } else { Text::made(format!("{count} were added")) } }

/// notification: Records were added
pub static RECORDS_ADDED_UNKNOWN: Text = Text::fixed("Records were added");

/// action: Reload
pub static RELOAD: Text = Text::fixed("Reload");

/// action: Show them
pub static SHOW_THEM: Text = Text::fixed("Show them");

/// hint: This file changed since the session was used. The place can differ.
pub static SINCE_SESSION: Text = Text::fixed("This file changed since the session was used. The place can differ.");

/// hint: Start it again: 
pub static START_AGAIN: Text = Text::fixed("Start it again: ");

/// hint: Start it again with this session
pub static START_WITH_SESSION: Text = Text::fixed("Start it again with this session");

/// error: bigjson has stopped
pub static STOPPED: Text = Text::fixed("bigjson has stopped");
