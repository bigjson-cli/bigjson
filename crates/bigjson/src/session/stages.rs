//! `stages.*`: the trees of stages (design spec, section 8b).

use super::requests::Context;
use crate::failure::Failure;
use crate::protocol::{StagesChange, StagesGet, StagesText};

/// `stages.get`.
pub(super) async fn get(_context: &Context, _request: StagesGet) -> Result<(), Failure> {
    Err(Failure::not_yet())
}

/// `stages.change`.
pub(super) async fn change(_context: &Context, _request: StagesChange) -> Result<(), Failure> {
    Err(Failure::not_yet())
}

/// `stages.text`.
pub(super) async fn text(_context: &Context, _request: StagesText) -> Result<(), Failure> {
    Err(Failure::not_yet())
}
