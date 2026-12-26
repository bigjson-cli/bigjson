// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: Another program has this file open
pub static LOCKED: Text = Text::fixed("Another program has this file open");

/// error: This file has more than one name on the disk, so it cannot be saved in its place. Use Save as.
pub static MORE_THAN_ONE_NAME: Text = Text::fixed("This file has more than one name on the disk, so it cannot be saved in its place. Use Save as.");

/// error: This is the path of the file itself. Use Save.
pub static OWN_PATH: Text = Text::fixed("This is the path of the file itself. Use Save.");

/// error: {file} is still being written to. What is added after the save is lost if that program keeps the file open.
pub fn still_growing(file: impl Display) -> Text { Text::made(format!("{file} is still being written to. What is added after the save is lost if that program keeps the file open.")) }

/// error: {file} is open in bigjson. Choose another name.
pub fn target_is_open(file: impl Display) -> Text { Text::made(format!("{file} is open in bigjson. Choose another name.")) }

/// error: Saving needs about {needed:bytes}, and {free:bytes} are free
pub fn too_little_space(free: u64, needed: u64) -> Text { let free = format::bytes(free); let needed = format::bytes(needed); Text::made(format!("Saving needs about {needed}, and {free} are free")) }
