// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// part: a link
pub static A_LINK: Text = Text::fixed("a link");

/// error: The cache cannot be emptied: {error:system}
pub fn cache_not_emptied(error: impl Display) -> Text { Text::made(format!("The cache cannot be emptied: {error}")) }

/// reason: {path} is not a folder but a link or a file, so it is left as it is
pub fn folder_left_as_is(path: impl Display) -> Text { Text::made(format!("{path} is not a folder but a link or a file, so it is left as it is")) }

/// warning: {path} is {kind:text}, so {effect:text}.
pub fn left_alone(effect: &Text, kind: &Text, path: impl Display) -> Text { Text::made(format!("{path} is {kind}, so {effect}.")) }

/// part: nothing in it is used or deleted, and dropped files cannot be copied
pub static NO_COPIES: Text = Text::fixed("nothing in it is used or deleted, and dropped files cannot be copied");

/// error: The current folder cannot be used: {error:system}
pub fn no_current_folder(error: impl Display) -> Text { Text::made(format!("The current folder cannot be used: {error}")) }

/// part: nothing in it is used or deleted, and exports cannot be downloaded
pub static NO_DOWNLOADS: Text = Text::fixed("nothing in it is used or deleted, and exports cannot be downloaded");

/// error: Your home folder cannot be found
pub static NO_HOME_FOLDER: Text = Text::fixed("Your home folder cannot be found");

/// error: This bigjson was built without its page. Run "npm ci" and "npm run build" in web/, then build again.
pub static NO_PAGE: Text = Text::fixed("This bigjson was built without its page. Run \"npm ci\" and \"npm run build\" in web/, then build again.");

/// error: Open the link that bigjson printed in the terminal.
pub static NO_TOKEN: Text = Text::fixed("Open the link that bigjson printed in the terminal.");

/// part: not a folder
pub static NOT_A_FOLDER: Text = Text::fixed("not a folder");

/// part: --clear-cache does not empty it
pub static NOT_EMPTIED: Text = Text::fixed("--clear-cache does not empty it");

/// error: This request does not come from the page of bigjson, so it is refused.
pub static NOT_FROM_PAGE: Text = Text::fixed("This request does not come from the page of bigjson, so it is refused.");

/// error: This is not possible here.
pub static NOT_POSSIBLE: Text = Text::fixed("This is not possible here.");

/// error: There is nothing here.
pub static NOTHING_HERE: Text = Text::fixed("There is nothing here.");

/// error: Nothing is piped into bigjson. For example: kubectl logs my-pod | bigjson --from-pipe
pub static NOTHING_PIPED: Text = Text::fixed("Nothing is piped into bigjson. For example: kubectl logs my-pod | bigjson --from-pipe");

/// help: Use this port
pub static PORT: Text = Text::fixed("Use this port");

/// error: Port {port:plain} is in use. Choose another with --port.
pub fn port_in_use(port: u64) -> Text { Text::made(format!("Port {port} is in use. Choose another with --port.")) }

/// reason: it is damaged. If you delete it, bigjson makes a new one, and your sessions count as made by somebody else.
pub static SECRET_DAMAGED: Text = Text::fixed("it is damaged. If you delete it, bigjson makes a new one, and your sessions count as made by somebody else.");

/// error: The secret for your sessions, {path}, cannot be used: {reason:system}
pub fn secret_unusable(path: impl Display, reason: impl Display) -> Text { Text::made(format!("The secret for your sessions, {path}, cannot be used: {reason}")) }

/// error: bigjson has stopped.
pub static SERVER_STOPPED: Text = Text::fixed("bigjson has stopped.");
