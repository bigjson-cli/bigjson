//! Conditions on the columns of a field index (design spec, section 8a, "How a filter
//! uses it").
//!
//! There is no second implementation of any operator: a test runs on the values that
//! a column holds, as it runs on those of a record. What is added here is which
//! records it need not run for.

#[cfg(test)]
pub(super) mod chunks;
mod decide;
mod known;
mod plan;
#[cfg(test)]
pub(super) mod property_tests;
mod sets;
#[cfg(test)]
mod tests;

use bigjson_text::filters;

use super::lexer::{Lexical, tokens};
use super::outside::Core;
use super::tree::{Origin, Tree};
use super::{Condition, ConditionError, TextSpan, parse};
use crate::cancel::Cancel;
use crate::column::{Column, Records, Summary};
use crate::error::Error;
use crate::path::FieldPath;
use plan::{Part, Served};

/// Which of the indexed fields serve a condition.
pub struct Plan {
    fields: Vec<usize>,
    /// What serves each path of the program. `None`: no field does.
    paths: Vec<Option<Served>>,
    logic: Part,
}

impl Plan {
    /// The places in the list of fields that [`Condition::plan`] was given, going up.
    #[must_use]
    pub fn fields(&self) -> &[usize] {
        &self.fields
    }
}

/// The columns of one chunk. Each is asked for only when it is needed.
pub trait ChunkColumns {
    /// What the records of the chunk are.
    fn records(&self) -> &Records;

    /// The number of the first record, when it is known.
    fn first(&self) -> Option<u64>;

    /// `None`: the index of this field does not have the chunk. Every test that reads
    /// the field is then as if it had no index.
    ///
    /// It must be the summary of [`column`](Self::column), and both must describe the
    /// chunk of [`records`](Self::records). It is asked first, and often the column is
    /// not asked for at all. Here only the number of records is compared: a summary of
    /// another chunk with as many records is believed, and gives wrong results.
    ///
    /// # Errors
    ///
    /// Any error ends [`Condition::on_columns`] with it.
    fn summary(&self, field: usize) -> Result<Option<&Summary>, Error>;

    /// The same.
    ///
    /// # Errors
    ///
    /// As [`summary`](Self::summary).
    fn column(&self, field: usize) -> Result<Option<&Column>, Error>;
}

/// What the columns say about the records of a chunk, in the form of
/// [`Answered`](crate::pass::Answered).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decided {
    /// The condition is surely true.
    pub matches: Vec<u64>,
    /// It may be true: only the record itself can tell.
    pub open: Vec<u64>,
}

impl Condition {
    /// `None` when these fields do not help: no test of the condition can be
    /// answered from them.
    #[must_use]
    pub fn plan(&self, fields: &[FieldPath]) -> Option<Plan> {
        plan::plan(&self.program, fields)
    }

    /// What the columns of a chunk say about its records. `plan` must be that of
    /// this condition. One of another condition of the same form is not noticed and
    /// gives wrong results: that of `a == 1` used for `b == 1` looks at `a`.
    ///
    /// # Errors
    ///
    /// Those of `columns`, and [`Error::Cancelled`] soon after `cancel` is set.
    /// [`Error::Fault`] when the plan was made for a condition of another form.
    pub fn on_columns(
        &self,
        plan: &Plan,
        columns: &dyn ChunkColumns,
        cancel: &Cancel,
    ) -> Result<Decided, Error> {
        decide::decide(&self.program, plan, columns, cancel)
    }
}

/// Reads the path of a field as the field list writes it: `user.id`, `items[].price`,
/// `."user-agent"`.
///
/// # Errors
///
/// As the Conditions reference, section 12.2, says for a lone path: "Expected a field
/// path such as user.email", for the whole text. That is also so for `$record.user`: it is
/// a path of a condition, and no field list writes it.
pub fn field_path(text: &str) -> Result<FieldPath, ConditionError> {
    let is_dollar = |text| {
        let first = tokens(text).into_iter().next();
        first.is_some_and(|first| matches!(first.kind, Lexical::Meta(_)))
    };
    match parse::<Core>(text) {
        Ok(Tree::Path(Origin::Item, steps)) if !is_dollar(text) => Ok(FieldPath(steps)),
        _ => Err(ConditionError::Syntax {
            message: filters::EXPECTED_FIELD_PATH.clone(),
            span: TextSpan {
                start: 0,
                end: text.encode_utf16().count(),
            },
        }),
    }
}
