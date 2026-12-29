//! `record.get`: the text of a record, or of a value inside it.

use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction};
use bigjson_core::doc::Opened;
use bigjson_core::error::Error;
use bigjson_core::overlay::Laid;
use bigjson_core::path::PathStep;
use bigjson_core::rows::{RowPlace, RowQuery, read_row};

use super::requests::Context;
use super::tab::Kind;
use super::windows::{bad_id, or_changed, rows_or_ahead};
use crate::failure::Failure;
use crate::files::Waiter;
use crate::files::convert::{opened, row_place, value_path};
use crate::protocol::RecordGet;

pub(super) async fn answer(context: &Context, request: RecordGet) -> Result<(), Failure> {
    let from = row_place(&request.record).ok_or_else(|| bad_id(&request.record))?;
    let steps: Arc<[PathStep]> = request.path.iter().flat_map(value_path).collect();
    let full = request.full;
    let (file, track) = context.track(request.file, request.container).await?;
    let work = &context.app.work;
    // The text and the `rev` in the answer are of one state.
    let moment = context.app.files.moment(&file, &track);
    // A container on which no tab has a view is indexed for this request only.
    let mut waiter = Waiter::new(&track);
    loop {
        {
            let _turn = context.tab.turn(Kind::Record).await;
            waiter.mark();
            let (container, steps) = (Arc::clone(&track), Arc::clone(&steps));
            let cancel = context.call.cancel.clone();
            let (laid, of) = (Arc::clone(&moment.laid), Arc::clone(&file));
            let read = work.run(&work.records, move || {
                let value = read((&*container, &*laid), from, &steps, full, &cancel);
                value.map_err(|error| or_changed(error, &of))
            });
            let read = read.await?.map_err(Failure::from);
            // The question can have shown that the index does not fit.
            track.job().keep_indexing(&context.app.files);
            context.note_change(&file, &read);
            if let Some(value) = read? {
                context.answer(&opened(value, moment.rev));
                return Ok(());
            }
        }
        waiter.wait(&context.app.files).await?;
    }
}

/// `None` when the index has not reached the record. Blocks.
fn read(
    (container, laid): (&dyn Container, &dyn Laid),
    from: RowPlace,
    steps: &[PathStep],
    full: bool,
    cancel: &Cancel,
) -> Result<Option<Opened>, Error> {
    let query = RowQuery {
        from,
        direction: Direction::Forward,
        count: 1,
        inclusive: true,
    };
    let Some(found) = rows_or_ahead(container, laid, &query, cancel)? else {
        return Ok(None);
    };
    // A record that is named is there, or it is an error.
    let row = found.rows.first().ok_or(Error::Fault)?;
    read_row(container, laid, row, steps, full, cancel).map(Some)
}
