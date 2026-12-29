// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

#![allow(unused_imports, reason = "an area can do without")]
#![allow(clippy::must_use_candidate, clippy::too_many_arguments, reason = "generated")]

use std::fmt::Display;

use crate::{Text, format};

/// error: A chain has at most {max:plain} stages
pub fn chain_too_deep(max: u64) -> Text { Text::made(format!("A chain has at most {max} stages")) }

/// notification: The stage {label:apart} was deleted in another tab
pub fn deleted_elsewhere(label: impl Display) -> Text { let label = format!("\u{2068}{label}\u{2069}"); Text::made(format!("The stage {label} was deleted in another tab")) }

/// notification: The filter of this stage was changed in another tab
pub static EDITED_ELSEWHERE: Text = Text::fixed("The filter of this stage was changed in another tab");

/// notification: The stages of this list are gone: the file has changed.
pub static FILE_CHANGED: Text = Text::fixed("The stages of this list are gone: the file has changed.");

/// error: The filters of these stages are too long together. Delete some stages first.
pub static FILTERS_TOO_LONG: Text = Text::fixed("The filters of these stages are too long together. Delete some stages first.");

/// error: The filters of these stages are too long together
pub static FILTERS_TOO_LONG_TOGETHER: Text = Text::fixed("The filters of these stages are too long together");

/// error: This stage is no longer there
pub static GONE: Text = Text::fixed("This stage is no longer there");

/// error: A name has 1 to {max:plain} characters
pub fn name_length(max: u64) -> Text { Text::made(format!("A name has 1 to {max} characters")) }

/// error: A stage needs a filter
pub static NEEDS_FILTER: Text = Text::fixed("A stage needs a filter");

/// error: This list cannot have more stages. Close the file and open it again.
pub static NO_MORE_IDS: Text = Text::fixed("This list cannot have more stages. Close the file and open it again.");

/// error: This file cannot have stages in more lists. Close it and open it again.
pub static NO_MORE_LISTS: Text = Text::fixed("This file cannot have stages in more lists. Close it and open it again.");

/// label: the rest of {other}
pub fn rest_of(other: impl Display) -> Text { Text::made(format!("the rest of {other}")) }

/// error: There is a stage with this filter already
pub static SAME_FILTER: Text = Text::fixed("There is a stage with this filter already");

/// notification: The stage that was shown here was deleted in another tab
pub static SHOWN_GONE: Text = Text::fixed("The stage that was shown here was deleted in another tab");

/// label: the rest
pub static THE_REST: Text = Text::fixed("the rest");

/// error: This chain is too long for one filter
pub static TOO_LONG_FOR_ONE_FILTER: Text = Text::fixed("This chain is too long for one filter");

/// error: A file has at most {max:plain} lists with stages. Delete the stages of some first.
pub fn too_many_lists(max: u64) -> Text { Text::made(format!("A file has at most {max} lists with stages. Delete the stages of some first.")) }

/// error: A list has at most {max:plain} stages. Delete some first.
pub fn too_many_stages(max: u64) -> Text { Text::made(format!("A list has at most {max} stages. Delete some first.")) }
