//! Where new records stand, and to which row a place leads.
//!
//! On the screen each record of the file is followed by the new ones that name it, and those
//! that name none stand before all.

use std::ops::Range;

use crate::cancel::Cancel;
use crate::container::{Container, Direction, End, Place, Query};
use crate::error::Error;
use crate::overlay::Inserted;
use crate::record::RecordId;
use crate::rows::RowPlace;

/// Where the new records directly behind a record of the file stand. `None`: those before
/// all.
pub(super) fn behind(inserted: &[Inserted], after: Option<u64>) -> Range<usize> {
    let start = inserted.partition_point(|new| look(new).after < after);
    let end = inserted.partition_point(|new| look(new).after <= after);
    start..end
}

/// Where a new record stands.
pub(super) fn index_of(inserted: &[Inserted], id: RecordId) -> Result<usize, Error> {
    let gone = || Error::BadId {
        place: id.to_string(),
    };
    let RecordId::Inserted { after, sequence } = id else {
        return Err(gone());
    };
    let near = behind(inserted, after);
    let all = &inserted[near.clone()];
    let number = |new: &Inserted| match look(new).id {
        RecordId::Inserted { sequence, .. } => sequence,
        RecordId::File(_) => u64::MAX,
    };
    // Whoever puts in many at one place puts each before or behind the last one. So their
    // numbers go down or up, and nobody has to look at all of them for each window.
    let down = all.partition_point(|new| number(new) > sequence);
    let is_it = |at: &usize| all.get(*at).is_some_and(|new| number(new) == sequence);
    let at = Some(down).filter(is_it).or_else(|| {
        let up = all.partition_point(|new| number(new) < sequence);
        Some(up).filter(is_it)
    });
    let at = at.or_else(|| all.iter().position(|new| number(new) == sequence));
    at.map(|at| near.start + at).ok_or_else(gone)
}

/// All looks at a new record on the way to a place go through here, so that a test can count
/// them.
fn look(new: &Inserted) -> &Inserted {
    #[cfg(test)]
    LOOKED_AT.with(|count| count.set(count.get() + 1));
    new
}

#[cfg(test)]
thread_local! {
    /// How many new records this thread has looked at.
    pub(super) static LOOKED_AT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A row that a question starts from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lead {
    /// The record of the file that starts here.
    File(u64),
    /// The new record at this place among them.
    New(usize),
}

/// The row to which a place leads, in a container that has new records. `None`: the index has
/// to go on before anybody knows. Whether a record starts at [`Place::Record`] is not looked
/// at.
pub(super) fn lead(
    container: &dyn Container,
    inserted: &[Inserted],
    from: RowPlace,
    cancel: &Cancel,
) -> Result<Option<Lead>, Error> {
    let from = match from {
        RowPlace::New(id) => return index_of(inserted, id).map(|at| Some(Lead::New(at))),
        RowPlace::File(Place::Record(start)) => return Ok(Some(Lead::File(start))),
        RowPlace::File(from) => from,
    };
    let is_at_start =
        matches!(from, Place::Offset(offset) if offset <= container.extent().span.start);
    if is_at_start && !behind(inserted, None).is_empty() {
        return Ok(Some(Lead::New(0)));
    }
    let query = Query {
        from,
        direction: Direction::Forward,
        count: 1,
        inclusive: true,
    };
    let found = container.records(&query, cancel)?;
    let Some(record) = found.records.first() else {
        // Without a record of the file each place leads to the first new one.
        return Ok((found.end == End::End).then_some(Lead::New(0)));
    };
    let is_past_the_last = matches!(from, Place::Offset(offset) if offset > record.start);
    let last = behind(inserted, Some(record.start)).last();
    let last = last.filter(|_| is_past_the_last);
    Ok(Some(last.map_or(Lead::File(record.start), Lead::New)))
}
