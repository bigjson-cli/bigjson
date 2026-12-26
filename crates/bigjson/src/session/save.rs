//! `save` (design spec, sections 11 and 12).

use super::requests::Context;
use crate::failure::Failure;
use crate::protocol::Save;

pub(super) async fn save(context: &Context, _request: Save) -> Result<(), Failure> {
    context.stub("save").await
}
