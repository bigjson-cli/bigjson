// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: This bigjson was built without its page. Run "npm ci" and "npm run build" in web/, then build again.
pub static NO_PAGE: Text = Text::fixed("This bigjson was built without its page. Run \"npm ci\" and \"npm run build\" in web/, then build again.");

/// error: Open the link that bigjson printed in the terminal.
pub static NO_TOKEN: Text = Text::fixed("Open the link that bigjson printed in the terminal.");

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

/// error: bigjson has stopped.
pub static SERVER_STOPPED: Text = Text::fixed("bigjson has stopped.");
