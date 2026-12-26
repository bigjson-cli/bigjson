//! `change.*` and `container.find` (design spec, sections 10 and 12).

use super::requests::Context;
use crate::failure::Failure;
use crate::protocol::{
    ChangeAdd, ChangeDiscard, ChangeList, ChangeRedo, ChangeRevert, ChangeUndo, ContainerFind,
};

/// `change.add`.
pub(super) async fn add(context: &Context, _request: ChangeAdd) -> Result<(), Failure> {
    context.stub("change.add").await
}

/// `change.undo`.
pub(super) async fn undo(context: &Context, _request: ChangeUndo) -> Result<(), Failure> {
    context.stub("change.undo").await
}

/// `change.redo`.
pub(super) async fn redo(context: &Context, _request: ChangeRedo) -> Result<(), Failure> {
    context.stub("change.redo").await
}

/// `change.discard`.
pub(super) async fn discard(context: &Context, _request: ChangeDiscard) -> Result<(), Failure> {
    context.stub("change.discard").await
}

/// `change.revert`.
pub(super) async fn revert(context: &Context, _request: ChangeRevert) -> Result<(), Failure> {
    context.stub("change.revert").await
}

/// `change.list`.
pub(super) async fn list(_context: &Context, _request: ChangeList) -> Result<(), Failure> {
    Err(Failure::not_yet())
}

/// `container.find`.
pub(super) async fn find(_context: &Context, _request: ContainerFind) -> Result<(), Failure> {
    Err(Failure::not_yet())
}
