// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// part: a link
pub static A_LINK: Text = Text::fixed("a link");

/// help: Open, filter, edit and export very large JSON and JSONL files in the browser
pub static ABOUT: Text = Text::fixed("Open, filter, edit and export very large JSON and JSONL files in the browser");

/// error: The address cannot be used: {error:system}. Choose another with --host or --port.
pub fn address_unusable(error: impl Display) -> Text { Text::made(format!("The address cannot be used: {error}. Choose another with --host or --port.")) }

/// help: bigjson export writes records to a file or to standard output. See bigjson export --help.
pub static AFTER_HELP: Text = Text::fixed("bigjson export writes records to a file or to standard output. See bigjson export --help.");

/// error: bigjson cannot clear the index cache and the copies: {error:system}
pub fn cache_not_emptied(error: impl Display) -> Text { Text::made(format!("bigjson cannot clear the index cache and the copies: {error}")) }

/// error: bigjson cannot start: {error:system}
pub fn cannot_start(error: impl Display) -> Text { Text::made(format!("bigjson cannot start: {error}")) }

/// help: Write the records of a file, or what a query makes of them, without the browser
pub static EXPORT_ABOUT: Text = Text::fixed("Write the records of a file, or what a query makes of them, without the browser");

/// error: Something went wrong inside bigjson, at {place:text}
pub fn fault_at(place: &Text) -> Text { Text::made(format!("Something went wrong inside bigjson, at {place}")) }

/// reason: {path} is not a folder but a link or a file, so it is left as it is
pub fn folder_left_as_is(path: impl Display) -> Text { Text::made(format!("{path} is not a folder but a link or a file, so it is left as it is")) }

/// help: Clear the index cache first, and delete the copies of dropped files and piped data, and old downloads
pub static HELP_CLEAR_CACHE: Text = Text::fixed("Clear the index cache first, and delete the copies of dropped files and piped data, and old downloads");

/// help: Begin a table with the mark that Excel needs to read UTF-8
pub static HELP_EXCEL: Text = Text::fixed("Begin a table with the mark that Excel needs to read UTF-8");

/// help: The file to read, or - for standard input. That is first copied to the disk, to its end, and the copy is deleted when the command ends. One line alone is read as a document: for a log, give --as jsonl
pub static HELP_FILE: Text = Text::fixed("The file to read, or - for standard input. That is first copied to the disk, to its end, and the copy is deleted when the command ends. One line alone is read as a document: for a log, give --as jsonl");

/// help: Files to open. For a folder, the file dialog opens there
pub static HELP_FILES: Text = Text::fixed("Files to open. For a folder, the file dialog opens there");

/// help: Only the records that match this filter, written as in the filter of the page. One that begins with - is given as --filter=TEXT
pub static HELP_FILTER: Text = Text::fixed("Only the records that match this filter, written as in the filter of the page. One that begins with - is given as --filter=TEXT");

/// help: Write this format. Without it, the ending of --out tells the format, and otherwise it is jsonl
pub static HELP_FORMAT: Text = Text::fixed("Write this format. Without it, the ending of --out tells the format, and otherwise it is jsonl");

/// help: Open the JSON and JSONL files in this folder. Can be given more than once
pub static HELP_FROM_DIR: Text = Text::fixed("Open the JSON and JSONL files in this folder. Can be given more than once");

/// help: Open the files that this JSON file names: ["a.json", "logs/b.jsonl"]. Relative paths count from its folder. An item can also be {{"path": "a.log", "as": "jsonl"}}. Can be given more than once
pub static HELP_FROM_FILE: Text = Text::fixed("Open the files that this JSON file names: [\"a.json\", \"logs/b.jsonl\"]. Relative paths count from its folder. An item can also be {\"path\": \"a.log\", \"as\": \"jsonl\"}. Can be given more than once");

/// help: Read piped data. It is shown while it arrives, from a copy that is deleted when bigjson ends, unless a session is open
pub static HELP_FROM_PIPE: Text = Text::fixed("Read piped data. It is shown while it arrives, from a copy that is deleted when bigjson ends, unless a session is open");

/// help: Bind this address instead of 127.0.0.1. Anyone on the network who has the link can then reach the files
pub static HELP_HOST: Text = Text::fixed("Bind this address instead of 127.0.0.1. Anyone on the network who has the link can then reach the files");

/// help: Export this list inside a JSON document, not its top, such as data.orders
pub static HELP_IN: Text = Text::fixed("Export this list inside a JSON document, not its top, such as data.orders");

/// help: JSON or JSONL to show
pub static HELP_INPUT_DATA: Text = Text::fixed("JSON or JSONL to show");

/// help: A list of files to open, one path on each line
pub static HELP_INPUT_PATHS: Text = Text::fixed("A list of files to open, one path on each line");

/// help: The same with a zero byte after each path, as from find -print0
pub static HELP_INPUT_PATHS0: Text = Text::fixed("The same with a zero byte after each path, as from find -print0");

/// help: Read the file as this format
pub static HELP_KIND_OF_FILE: Text = Text::fixed("Read the file as this format");

/// help: Read the given files as this format
pub static HELP_KIND_OF_FILES: Text = Text::fixed("Read the given files as this format");

/// help: What stands for a value that is not there: omit leaves it out, and any JSON is written in its place, such as null or '"-"'
pub static HELP_MISSING: Text = Text::fixed("What stands for a value that is not there: omit leaves it out, and any JSON is written in its place, such as null or '\"-\"'");

/// help: Do not read or write the index cache
pub static HELP_NO_CACHE: Text = Text::fixed("Do not read or write the index cache");

/// help: Do not put a ' before texts that begin with =, +, -, @ or a tab. Spreadsheets run such cells of a table as formulas
pub static HELP_NO_GUARD: Text = Text::fixed("Do not put a ' before texts that begin with =, +, -, @ or a tab. Spreadsheets run such cells of a table as formulas");

/// help: Do not open the browser
pub static HELP_NO_OPEN: Text = Text::fixed("Do not open the browser");

/// help: Write to this file instead of standard output
pub static HELP_OUT: Text = Text::fixed("Write to this file instead of standard output");

/// help: Replace the file of --out if it exists
pub static HELP_OVERWRITE: Text = Text::fixed("Replace the file of --out if it exists");

/// help: Write what this query makes of the records, such as '$.filter(level == "error").map(r => r.id)'. Without a query they are written as they are
pub static HELP_QUERY: Text = Text::fixed("Write what this query makes of the records, such as '$.filter(level == \"error\").map(r => r.id)'. Without a query they are written as they are");

/// help: Read the query from this file
pub static HELP_QUERY_FILE: Text = Text::fixed("Read the query from this file");

/// help: Never write to your files. An export can only be downloaded
pub static HELP_READ_ONLY: Text = Text::fixed("Never write to your files. An export can only be downloaded");

/// help: With --from-dir: also the files in its subfolders, but not in hidden ones, in node_modules or behind links
pub static HELP_RECURSIVE: Text = Text::fixed("With --from-dir: also the files in its subfolders, but not in hidden ones, in node_modules or behind links");

/// help: Limit file access to this folder. Can be given more than once
pub static HELP_ROOT: Text = Text::fixed("Limit file access to this folder. Can be given more than once");

/// help: Open this session, or make it. It remembers the files, their filters, places and indexes. Files that are given too are added to it
pub static HELP_SESSION: Text = Text::fixed("Open this session, or make it. It remembers the files, their filters, places and indexes. Files that are given too are added to it");

/// help: Keep the sessions in this folder instead of your data folder
pub static HELP_SESSION_DIR: Text = Text::fixed("Keep the sessions in this folder instead of your data folder");

/// help: List the sessions and exit
pub static HELP_SESSIONS: Text = Text::fixed("List the sessions and exit");

/// help: Log to the terminal what bigjson does, never the content of records
pub static HELP_VERBOSE: Text = Text::fixed("Log to the terminal what bigjson does, never the content of records");

/// help: Open more than 100 files from --from-file, --from-dir and --from-pipe
pub static HELP_YES: Text = Text::fixed("Open more than 100 files from --from-file, --from-dir and --from-pipe");

/// status: Standard input is not open yet. It opens on the page by itself: lines as soon as they are known to be lines, a JSON document when all of it is here.
pub static INPUT_NOT_OPEN_YET: Text = Text::fixed("Standard input is not open yet. It opens on the page by itself: lines as soon as they are known to be lines, a JSON document when all of it is here.");

/// error: Something went wrong inside bigjson. Try again.
pub static INSIDE_FAULT: Text = Text::fixed("Something went wrong inside bigjson. Try again.");

/// reason: a text that begins with - is joined to its option: {option}='…'
pub fn joined_to_option(option: impl Display) -> Text { Text::made(format!("a text that begins with - is joined to its option: {option}='…'")) }

/// warning: {path} is {kind:text}, so {effect:text}
pub fn left_alone(effect: &Text, kind: &Text, path: impl Display) -> Text { Text::made(format!("{path} is {kind}, so {effect}")) }

/// reason: it is not text
pub static MESSAGE_NOT_TEXT: Text = Text::fixed("it is not text");

/// error: The message cannot be read: {reason:system}
pub fn message_unreadable(reason: impl Display) -> Text { Text::made(format!("The message cannot be read: {reason}")) }

/// reason: a value is required for '--missing <omit|JSON>' but none was supplied
pub static MISSING_NONE: Text = Text::fixed("a value is required for '--missing <omit|JSON>' but none was supplied");

/// reason: give omit or JSON, such as null
pub static MISSING_WANTS: Text = Text::fixed("give omit or JSON, such as null");

/// status: {count:number} more problem. The terminal names them all. | {count:number} more problems. The terminal names them all.
pub fn more_problems(count: u64) -> Text { let is_one = count == 1; let count = format::number(count); if is_one { Text::made(format!("{count} more problem. The terminal names them all.")) } else { Text::made(format!("{count} more problems. The terminal names them all.")) } }

/// status: {count:number} more problem at the start. The terminal names them all. | {count:number} more problems at the start. The terminal names them all.
pub fn more_problems_at_start(count: u64) -> Text { let is_one = count == 1; let count = format::number(count); if is_one { Text::made(format!("{count} more problem at the start. The terminal names them all.")) } else { Text::made(format!("{count} more problems at the start. The terminal names them all.")) } }

/// error: These are {count:file}. Add --yes to open more than {max:number} at once.
pub fn needs_yes(count: u64, max: u64) -> Text { let count = format::counted(count, "file", "files"); let max = format::number(max); Text::made(format!("These are {count}. Add --yes to open more than {max} at once.")) }

/// part: nothing in it is used or deleted, and dropped files cannot be copied
pub static NO_COPIES: Text = Text::fixed("nothing in it is used or deleted, and dropped files cannot be copied");

/// error: The current folder cannot be used: {error:system}
pub fn no_current_folder(error: impl Display) -> Text { Text::made(format!("The current folder cannot be used: {error}")) }

/// part: nothing in it is used or deleted, and exports cannot be downloaded
pub static NO_DOWNLOADS: Text = Text::fixed("nothing in it is used or deleted, and exports cannot be downloaded");

/// error: None of the files can be opened
pub static NO_FILE_OPENED: Text = Text::fixed("None of the files can be opened");

/// error: No port from {first:plain} to {last:plain} is free. Choose another with --port.
pub fn no_free_port(first: u64, last: u64) -> Text { Text::made(format!("No port from {first} to {last} is free. Choose another with --port.")) }

/// error: Your home folder cannot be found
pub static NO_HOME_FOLDER: Text = Text::fixed("Your home folder cannot be found");

/// error: This bigjson was built without its page. Run "npm ci" and "npm run build" in web/, then build again.
pub static NO_PAGE: Text = Text::fixed("This bigjson was built without its page. Run \"npm ci\" and \"npm run build\" in web/, then build again.");

/// error: The system gives no random numbers: {error:system}
pub fn no_random(error: impl Display) -> Text { Text::made(format!("The system gives no random numbers: {error}")) }

/// error: Open the link that bigjson printed in the terminal
pub static NO_TOKEN: Text = Text::fixed("Open the link that bigjson printed in the terminal");

/// part: not a folder
pub static NOT_A_FOLDER: Text = Text::fixed("not a folder");

/// part: --clear-cache does not clear it
pub static NOT_EMPTIED: Text = Text::fixed("--clear-cache does not clear it");

/// error: This request does not come from the page of bigjson, so it is refused
pub static NOT_FROM_PAGE: Text = Text::fixed("This request does not come from the page of bigjson, so it is refused");

/// error: This is not possible here
pub static NOT_POSSIBLE: Text = Text::fixed("This is not possible here");

/// error: This version of bigjson cannot do this yet
pub static NOT_YET: Text = Text::fixed("This version of bigjson cannot do this yet");

/// error: There is nothing here
pub static NOTHING_HERE: Text = Text::fixed("There is nothing here");

/// error: --from-pipe needs piped data, for example: kubectl logs web | bigjson --from-pipe
pub static NOTHING_PIPED: Text = Text::fixed("--from-pipe needs piped data, for example: kubectl logs web | bigjson --from-pipe");

/// error: bigjson export - needs piped data, for example: kubectl logs web | bigjson export - --query '…'
pub static NOTHING_PIPED_EXPORT: Text = Text::fixed("bigjson export - needs piped data, for example: kubectl logs web | bigjson export - --query '…'");

/// hint: Open this link in your browser: {url}
pub fn open_the_link(url: impl Display) -> Text { Text::made(format!("Open this link in your browser: {url}")) }

/// warning: Warning: anyone on the network who has the link can reach the files, and the connection is not encrypted
pub static OPEN_TO_NETWORK: Text = Text::fixed("Warning: anyone on the network who has the link can reach the files, and the connection is not encrypted");

/// help: Use this port
pub static PORT: Text = Text::fixed("Use this port");

/// error: Port {port:plain} is in use. Choose another with --port.
pub fn port_in_use(port: u64) -> Text { Text::made(format!("Port {port} is in use. Choose another with --port.")) }

/// hint: Press Ctrl+C to stop bigjson
pub static PRESS_TO_STOP: Text = Text::fixed("Press Ctrl+C to stop bigjson");

/// error: bigjson was started with --read-only, so your files cannot be changed
pub static READ_ONLY: Text = Text::fixed("bigjson was started with --read-only, so your files cannot be changed");

/// reason: it is damaged; if you delete it, bigjson makes a new one, and your sessions count as made by somebody else
pub static SECRET_DAMAGED: Text = Text::fixed("it is damaged; if you delete it, bigjson makes a new one, and your sessions count as made by somebody else");

/// error: The secret for your sessions, {path}, cannot be used: {reason:system}
pub fn secret_unusable(path: impl Display, reason: impl Display) -> Text { Text::made(format!("The secret for your sessions, {path}, cannot be used: {reason}")) }

/// error: bigjson has stopped
pub static SERVER_STOPPED: Text = Text::fixed("bigjson has stopped");

/// error: These are more than {max:file}. That is the most that bigjson opens at once from a manifest, a folder or a list.
pub fn too_many_files(max: u64) -> Text { let max = format::counted(max, "file", "files"); Text::made(format!("These are more than {max}. That is the most that bigjson opens at once from a manifest, a folder or a list.")) }

/// reason: "keep" has too many items
pub static TOO_MANY_KEPT_IDS: Text = Text::fixed("\"keep\" has too many items");

/// part: an unknown place
pub static UNKNOWN_PLACE: Text = Text::fixed("an unknown place");
