//! Conditions on the columns of a field index (design spec, section 8a, "How a filter
//! uses it"). So far no condition is answered from them.

use super::{Condition, ConditionError, TextSpan};
use crate::cancel::Cancel;
use crate::column::{Column, Records, Summary};
use crate::error::Error;
use crate::path::FieldPath;

/// Which of the indexed fields serve a condition.
pub struct Plan {
    fields: Vec<usize>,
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
    pub fn plan(&self, _fields: &[FieldPath]) -> Option<Plan> {
        None
    }

    /// What the columns of a chunk say about its records.
    ///
    /// # Errors
    ///
    /// Those of `columns`, and [`Error::Cancelled`] soon after `cancel` is set.
    pub fn on_columns(
        &self,
        _plan: &Plan,
        _columns: &dyn ChunkColumns,
        _cancel: &Cancel,
    ) -> Result<Decided, Error> {
        // There is no plan yet, so nobody can ask.
        Err(Error::Fault)
    }
}

/// Reads the path of a field as the field list writes it: `user.id`, `items[].price`,
/// `."user-agent"`. So far no path is read.
///
/// # Errors
///
/// As the Conditions reference, section 12.2, says for a lone path: "Expected a field
/// path such as user.email", for the whole text.
pub fn field_path(text: &str) -> Result<FieldPath, ConditionError> {
    Err(ConditionError::Syntax {
        message: "Expected a field path such as user.email".to_owned(),
        span: TextSpan {
            start: 0,
            end: text.encode_utf16().count(),
        },
    })
}
