// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: The folder of this file takes no new file. Use Save as.
pub static CLOSED_FOLDER: Text = Text::fixed("The folder of this file takes no new file. Use Save as.");

/// error: This file has {count:name}, and saving would change only one of them. Use Save as.
pub fn has_names(count: u64) -> Text { let count = format::counted(count, "name", "names"); Text::made(format!("This file has {count}, and saving would change only one of them. Use Save as.")) }

/// error: Another program has this file open
pub static LOCKED: Text = Text::fixed("Another program has this file open");

/// error: Saving in place was never tried on Windows. Use Save as.
pub static NEVER_TRIED: Text = Text::fixed("Saving in place was never tried on Windows. Use Save as.");

/// error: This is not a regular file. Use Save as.
pub static NOT_REGULAR: Text = Text::fixed("This is not a regular file. Use Save as.");

/// error: You are not allowed to write to this file. Use Save as.
pub static NOT_WRITABLE: Text = Text::fixed("You are not allowed to write to this file. Use Save as.");

/// error: This file can only be read. Use Save as.
pub static ONLY_READ: Text = Text::fixed("This file can only be read. Use Save as.");

/// error: This is the file that you are saving. Choose another name.
pub static OWN_NAME: Text = Text::fixed("This is the file that you are saving. Choose another name.");

/// error: {file} is still being written to. What is added after the save is lost if that program keeps the file open.
pub fn still_growing(file: impl Display) -> Text { Text::made(format!("{file} is still being written to. What is added after the save is lost if that program keeps the file open.")) }

/// error: bigjson keeps its own files in this folder and deletes some of them. Choose another folder.
pub static TARGET_IN_OWN_FOLDER: Text = Text::fixed("bigjson keeps its own files in this folder and deletes some of them. Choose another folder.");

/// error: {file} is open here. Choose another name.
pub fn target_is_open(file: impl Display) -> Text { Text::made(format!("{file} is open here. Choose another name.")) }

/// error: Saving needs about {needed:bytes}, and {free:bytes} are free
pub fn too_little_space(free: u64, needed: u64) -> Text { let free = format::bytes(free); let needed = format::bytes(needed); Text::made(format!("Saving needs about {needed}, and {free} are free")) }
