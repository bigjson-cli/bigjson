//! The outputs of a query in the bytes of a form.

use std::sync::Arc;

use super::Query;
use crate::cancel::Cancel;
use crate::error::Error;
use crate::pass::Candidate;
use crate::save::{Made, Maker};
use crate::table::Form;

/// Makes the outputs of a query, in a form. It is a [`Maker`].
pub struct Outputs {
    query: Arc<Query>,
    #[expect(dead_code, reason = "nothing is written yet")]
    form: Form,
}

impl Outputs {
    /// `form` was made with the columns of this query.
    #[must_use]
    pub fn new(query: Arc<Query>, form: Form) -> Self {
        Self { query, form }
    }
}

impl Maker for Outputs {
    fn needs_number(&self) -> bool {
        self.query.needs_number()
    }

    fn make(
        &self,
        _record: &Candidate<'_>,
        _out: &mut Vec<u8>,
        _cancel: &Cancel,
    ) -> Result<Made, Error> {
        Err(Error::Fault)
    }
}
