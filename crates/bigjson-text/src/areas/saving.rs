// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: Another program has this file open
pub static LOCKED: Text = Text::fixed("Another program has this file open");

/// error: Saving needs about {needed:bytes}, and {free:bytes} are free
pub fn too_little_space(free: u64, needed: u64) -> Text { let free = format::bytes(free); let needed = format::bytes(needed); Text::made(format!("Saving needs about {needed}, and {free} are free")) }
