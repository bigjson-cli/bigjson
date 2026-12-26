//! Changes of all records in a set. Package b2 builds them.

use std::sync::Arc;

use crate::cancel::Cancel;
use crate::error::Error;
use crate::overlay::Frozen;
use crate::overlay::changes::steps::{Ready, Steps};
use crate::overlay::changes::{Action, Place, Refused};

/// A step that adds a bulk change.
pub(super) fn prepare(
    _steps: &Steps,
    _at: &Place,
    _set: Frozen,
    _action: Action,
    _label: Arc<str>,
    _cancel: &Cancel,
) -> Result<Ready, Refused> {
    Err(Error::Fault.into())
}
