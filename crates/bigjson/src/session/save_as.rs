//! `save.as` (design spec, sections 11 and 12).

use super::requests::Context;
use crate::failure::Failure;
use crate::protocol::SaveAs;

pub(super) async fn save_as(context: &Context, _request: SaveAs) -> Result<(), Failure> {
    context.stub("save.as").await
}
