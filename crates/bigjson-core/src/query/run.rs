//! Runs a query on one record.

use super::{Query, Value};
use crate::cancel::Cancel;
use crate::error::Error;
use crate::pass::Candidate;

/// How the run on a record has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ran {
    /// To its end.
    Done,
    /// The record is not one valid JSON value. `each` was not called.
    Broken,
    /// It was not read for its size, or a limit was reached. `each` may have been called.
    Failed,
}

impl Query {
    /// Runs the query on one record and gives each output to `each`, also one that is
    /// not there. Needs the stack of [`STACK_BYTES`](crate::cond::STACK_BYTES).
    ///
    /// # Errors
    ///
    /// Those of `each`, and [`Error::Cancelled`] soon after `cancel` is set.
    pub fn run(
        &self,
        _record: &Candidate<'_>,
        _each: &mut dyn FnMut(&Value<'_>) -> Result<(), Error>,
        _cancel: &Cancel,
    ) -> Result<Ran, Error> {
        Err(Error::Fault)
    }
}
