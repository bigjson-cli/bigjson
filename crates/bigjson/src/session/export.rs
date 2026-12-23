//! `export`: writes the records that match the spec of a view. Its body comes in phase 2, package 2b-3.

use super::requests::{Context, not_yet};
use crate::failure::Failure;
use crate::protocol::Export;

pub(super) async fn answer(context: &Context, request: Export) -> Result<(), Failure> {
    let _ = (context, request);
    Err(not_yet())
}
