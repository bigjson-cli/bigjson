// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: The download cannot be offered: {reason:system}
pub fn download_not_offered(reason: impl Display) -> Text { Text::made(format!("The download cannot be offered: {reason}")) }

/// error: The download cannot be written: {error:system}
pub fn download_not_written(error: impl Display) -> Text { Text::made(format!("The download cannot be written: {error}")) }

/// label: download
pub static FILE_NAME: Text = Text::fixed("download");

/// reason: its folder is a link
pub static FOLDER_IS_LINK: Text = Text::fixed("its folder is a link");

/// reason: its name is taken
pub static NAME_TAKEN: Text = Text::fixed("its name is taken");

/// error: There is not enough space for the download
pub static NO_SPACE_FOR_DOWNLOAD: Text = Text::fixed("There is not enough space for the download");

/// reason: the file is not in its folder
pub static NOT_IN_FOLDER: Text = Text::fixed("the file is not in its folder");

/// reason: bigjson has stopped
pub static STOPPED: Text = Text::fixed("bigjson has stopped");

/// error: {max:plain} downloads are waiting already. Try again in a minute.
pub fn too_many_downloads(max: u64) -> Text { Text::made(format!("{max} downloads are waiting already. Try again in a minute.")) }
