// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// reason: control character in a string
pub static CONTROL: Text = Text::fixed("control character in a string");

/// reason: empty line
pub static EMPTY: Text = Text::fixed("empty line");

/// reason: escape that JSON does not allow
pub static ESCAPE: Text = Text::fixed("escape that JSON does not allow");

/// reason: the value is not complete
pub static INCOMPLETE: Text = Text::fixed("the value is not complete");

/// reason: not valid UTF-8
pub static NOT_UTF8: Text = Text::fixed("not valid UTF-8");

/// reason: text after the end of the value
pub static TRAILING: Text = Text::fixed("text after the end of the value");

/// reason: unexpected character
pub static UNEXPECTED: Text = Text::fixed("unexpected character");
