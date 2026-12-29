//! Checks a record. Package a2 of phase 4 writes it.

use super::{Checked, Schema};
use crate::cancel::Cancel;
use crate::error::Error;

impl Schema {
    /// Checks one record; no violation is described. Needs the stack of
    /// [`STACK_BYTES`](crate::cond::STACK_BYTES).
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`] soon after `cancel` is set.
    pub fn check(&self, _text: &[u8], _cancel: &Cancel) -> Result<Checked, Error> {
        Ok(Checked::Untested)
    }

    /// The same, with the first `most` violations. `steps` is what may still be done for
    /// several records together; it goes down by the work on this one. When it is not enough,
    /// the answer is [`Checked::Untested`].
    ///
    /// # Errors
    ///
    /// As [`check`](Self::check).
    pub fn explain(
        &self,
        _text: &[u8],
        _most: usize,
        _steps: &mut u64,
        _cancel: &Cancel,
    ) -> Result<Checked, Error> {
        Ok(Checked::Untested)
    }
}
