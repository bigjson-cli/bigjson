//! The outputs of a query in the bytes of a form.

use std::sync::Arc;

use super::Query;
use super::run::{LIMITS, Limits, Ran, Stop, parts_of};
use crate::cancel::Cancel;
use crate::error::Error;
use crate::limits::QUERY_OUTPUT_MAX_BYTES;
use crate::pass::Candidate;
use crate::save::{Made, Maker};
use crate::table::{Form, Written};

/// Makes the outputs of a query, in a form. It is a [`Maker`].
pub struct Outputs {
    query: Arc<Query>,
    form: Form,
    /// The bytes that stand before an output and behind it, which do not count.
    around: usize,
    /// Whether each item and each member of an output takes at least two bytes.
    counts_parts: bool,
}

impl Outputs {
    /// `form` was made with the columns of this query.
    #[must_use]
    pub fn new(query: Arc<Query>, form: Form) -> Self {
        let frame = form.frame();
        let is_table = frame.lead.is_empty() && !frame.head.is_empty();
        // The line of names in a table ends as all others. In a cell a line end stands in
        // quotes or is escaped.
        let end = if !frame.lead.is_empty() {
            0
        } else if frame.head.ends_with(b"\r\n") {
            2
        } else {
            1
        };
        Self {
            query,
            counts_parts: !is_table,
            around: frame.lead.len() + end,
            form,
        }
    }

    /// Makes the outputs of a record within these limits.
    pub(super) fn make_within(
        &self,
        limits: &Limits,
        record: &Candidate<'_>,
        out: &mut Vec<u8>,
        cancel: &Cancel,
    ) -> Result<Made, Error> {
        let start = out.len();
        let mut left = usize::try_from(QUERY_OUTPUT_MAX_BYTES).unwrap_or(usize::MAX);
        let mut count = 0;
        let ran = self
            .query
            .run_with(limits, record, cancel, &mut |output, work| {
                // Writing has no signal of its own.
                work.check()?;
                // What cannot fit is not begun: it can take seconds to find that out. A cell can
                // be empty, so this says nothing about a row.
                if self.counts_parts && parts_of(output).saturating_mul(2) > left as u64 {
                    return Err(Stop::Failed);
                }
                let before = out.len();
                match work.with_idle(|idle| self.form.write_within(output, out, left, idle)) {
                    Written::Yes => {
                        left -= out.len() - before - self.around;
                        count += 1;
                        Ok(())
                    }
                    Written::LeftOut => Ok(()),
                    Written::TooLarge => Err(Stop::Failed),
                }
            });
        let made = match ran {
            Ok(Ran::Done) => return Ok(Made::Outputs(count)),
            Ok(Ran::Broken) => Ok(Made::Broken),
            Ok(Ran::Failed) => Ok(Made::Failed),
            Err(error) => Err(error),
        };
        out.truncate(start);
        made
    }
}

impl Maker for Outputs {
    fn needs_number(&self) -> bool {
        self.query.needs_number()
    }

    fn make(
        &self,
        record: &Candidate<'_>,
        out: &mut Vec<u8>,
        cancel: &Cancel,
    ) -> Result<Made, Error> {
        self.make_within(&LIMITS, record, out, cancel)
    }
}
