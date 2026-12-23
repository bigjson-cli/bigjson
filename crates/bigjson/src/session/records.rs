//! `record.get`: the text of a record, or of a value inside it.

use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, Place, Query};
use bigjson_core::doc::{Opened, read_value};
use bigjson_core::error::Error;
use bigjson_core::path::PathStep;

use super::requests::Context;
use super::tab::Kind;
use super::windows::{bad_id, is_ahead};
use crate::failure::Failure;
use crate::files::Waiter;
use crate::files::convert::{opened, record_offset, value_path};
use crate::protocol::RecordGet;

pub(super) async fn answer(context: &Context, request: RecordGet) -> Result<(), Failure> {
    let offset = record_offset(&request.record).ok_or_else(|| bad_id(&request.record))?;
    let steps: Arc<[PathStep]> = request.path.iter().flat_map(value_path).collect();
    let full = request.full;
    let (file, track) = context.track(request.file, request.container).await?;
    let work = &context.app.work;
    // A container on which no tab has a view is indexed for this request only.
    let mut waiter = Waiter::new(&track);
    loop {
        {
            let _turn = context.tab.turn(Kind::Record).await;
            waiter.mark();
            let (container, steps) = (Arc::clone(&track), Arc::clone(&steps));
            let cancel = context.call.cancel.clone();
            let read = work.run(&work.records, move || {
                read(&*container, offset, &steps, full, &cancel)
            });
            let read = read.await?.map_err(Failure::from);
            // The question can have shown that the index does not fit.
            track.job().keep_indexing(&context.app.files);
            context.note_change(&file, &read);
            if let Some(value) = read? {
                context.answer(&opened(value, file.rev()));
                return Ok(());
            }
        }
        waiter.wait(&context.app.files).await?;
    }
}

/// `None` when the index has not reached the record. Blocks.
fn read(
    container: &dyn Container,
    offset: u64,
    steps: &[PathStep],
    full: bool,
    cancel: &Cancel,
) -> Result<Option<Opened>, Error> {
    let before = container.progress();
    let query = Query {
        from: Place::Record(offset),
        direction: Direction::Forward,
        count: 1,
        inclusive: true,
    };
    let found = match container.records(&query, cancel) {
        Err(error) if is_ahead(&error, offset, before, container) => return Ok(None),
        found => found?,
    };
    let record = found.records.first().ok_or_else(|| Error::BadId {
        place: offset.to_string(),
    })?;
    read_value(container, record, steps, full, cancel).map(Some)
}
