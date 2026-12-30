// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: Stages can be at most {max:number} deep
pub fn chain_too_deep(max: u64) -> Text { let max = format::number(max); Text::made(format!("Stages can be at most {max} deep")) }

/// notification: The stages of this list are gone: the file has changed
pub static FILE_CHANGED: Text = Text::fixed("The stages of this list are gone: the file has changed");

/// error: The filters of these stages are too long together. Delete some stages first.
pub static FILTERS_TOO_LONG: Text = Text::fixed("The filters of these stages are too long together. Delete some stages first.");

/// error: The filters of these stages are too long together
pub static FILTERS_TOO_LONG_TOGETHER: Text = Text::fixed("The filters of these stages are too long together");

/// error: This stage is no longer there
pub static GONE: Text = Text::fixed("This stage is no longer there");

/// error: A name has 1 to {max:character}
pub fn name_length(max: u64) -> Text { let max = format::counted(max, "character", "characters"); Text::made(format!("A name has 1 to {max}")) }

/// error: A stage needs a filter
pub static NEEDS_FILTER: Text = Text::fixed("A stage needs a filter");

/// error: This list cannot have more stages. Close the file and open it again.
pub static NO_MORE_IDS: Text = Text::fixed("This list cannot have more stages. Close the file and open it again.");

/// error: This file cannot have stages in more lists. Close it and open it again.
pub static NO_MORE_LISTS: Text = Text::fixed("This file cannot have stages in more lists. Close it and open it again.");

/// part: the rest of {other}
pub fn rest_of(other: impl Display) -> Text { Text::made(format!("the rest of {other}")) }

/// error: There is a stage with this filter already
pub static SAME_FILTER: Text = Text::fixed("There is a stage with this filter already");

/// error: These stages are too long for one filter
pub static TOO_LONG_FOR_ONE_FILTER: Text = Text::fixed("These stages are too long for one filter");

/// error: A file has at most {max:number} lists with stages. Delete the stages of some first.
pub fn too_many_lists(max: u64) -> Text { let max = format::number(max); Text::made(format!("A file has at most {max} lists with stages. Delete the stages of some first.")) }

/// error: A list has at most {max:number} stages. Delete some first.
pub fn too_many_stages(max: u64) -> Text { let max = format::number(max); Text::made(format!("A list has at most {max} stages. Delete some first.")) }
