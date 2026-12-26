//! `bulk.preview` and `changes.export` (design spec, sections 10 and 12).

use super::requests::Context;
use crate::failure::Failure;
use crate::protocol::{BulkPreview, ChangesExport};

/// `bulk.preview`.
pub(super) async fn preview(_context: &Context, _request: BulkPreview) -> Result<(), Failure> {
    Err(Failure::not_yet())
}

/// `changes.export`.
pub(super) async fn export(_context: &Context, _request: ChangesExport) -> Result<(), Failure> {
    Err(Failure::not_yet())
}
