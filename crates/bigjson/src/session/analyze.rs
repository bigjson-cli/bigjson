//! `analyze`: reads filter text for the editor. Its body comes in phase 2, package 2b-2.

use super::requests::{Context, not_yet};
use crate::failure::Failure;
use crate::protocol::Analyze;

pub(super) async fn answer(context: &Context, request: Analyze) -> Result<(), Failure> {
    let _ = (context, request);
    Err(not_yet())
}
