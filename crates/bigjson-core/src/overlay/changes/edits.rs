//! All changes of a file in its order, for the writer. Package b2 builds it.

use std::num::NonZeroUsize;
use std::sync::Arc;

use crate::cancel::Cancel;
use crate::error::Error;
use crate::overlay::changes::Overlay;
use crate::overlay::{Edit, Edits};

/// See [`Overlay::edits`].
pub(super) fn edits(_overlay: &Arc<Overlay>, _threads: NonZeroUsize) -> Box<dyn Edits> {
    Box::new(NoEdits)
}

/// See [`Overlay::size_after`].
pub(super) fn size_after(_overlay: &Overlay, size: u64) -> u64 {
    size
}

struct NoEdits;

impl Edits for NoEdits {
    fn next(&mut self, _cancel: &Cancel) -> Result<Option<Edit>, Error> {
        Ok(None)
    }
}
