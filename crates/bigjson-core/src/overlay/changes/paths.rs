//! The ways to containers before and after a save. A container path has the names and
//! positions of the file, so it is another one when the changes are in the file.

use std::sync::Arc;

use crate::cancel::Cancel;
use crate::container::{Direction, Place as At, Query};
use crate::doc::Containers;
use crate::error::Error;
use crate::overlay::Current;
use crate::overlay::changes::bulk::{Bulk, count_before};
use crate::overlay::changes::join::{Group, Mapped, State};
use crate::overlay::changes::read::{Level, Search, find, next_byte, read, way_to};
use crate::overlay::changes::settle::{Around, Of, Settling};
use crate::overlay::changes::single::list_of;
use crate::overlay::changes::{Overlay, Place};
use crate::path::{ContainerPath, PathStep};
use crate::record::RecordId;
use crate::scan::decode_string;
use crate::source::ReadAt;
use crate::span::Span;

/// What is pending around a container.
struct Looked {
    around: Around,
    /// What lies in [`Around::unit`].
    unit: Option<State>,
}

impl Looked {
    fn at(overlay: &Overlay, start: u64, cancel: &Cancel) -> Result<Self, Error> {
        let settling = Settling::to_look(cancel);
        let around = settling.around(&overlay.state, Span::new(start, start), None)?;
        let unit = match &around.unit {
            None => None,
            Some(of) => settling.record(&overlay.state, of, None, u64::MAX)?,
        };
        Ok(Self { around, unit })
    }

    /// The state that knows of a place of the file, and whether all bulk changes are worked
    /// out in it.
    fn state<'l>(&'l self, overlay: &'l Overlay, place: u64) -> (&'l State, bool) {
        match (&self.around.unit, &self.unit) {
            (Some(of), Some(state)) if of.text.contains(place) => (state, true),
            _ => (&overlay.state, false),
        }
    }

    /// Whether a container is not there any more.
    fn is_gone(&self, overlay: &Overlay, start: u64) -> bool {
        let list = Some(start);
        self.around.is_deleted
            || overlay.state.fate_of_list(list).is_some()
            || self
                .unit
                .as_ref()
                .is_some_and(|unit| unit.fate_of_list(list).is_some())
    }
}

/// See [`Overlay::path_after`].
pub(super) fn path_after(
    overlay: &Overlay,
    path: &ContainerPath,
    first: Option<u64>,
    cancel: &Cancel,
) -> Result<Option<ContainerPath>, Error> {
    let ContainerPath::Inside { record, .. } = path else {
        return Ok(Some(ContainerPath::File));
    };
    let container = Containers::new().open(&*overlay.file, path, cancel)?;
    let start = container.extent().span.start;
    let looked = Looked::at(overlay, start, cancel)?;
    if looked.is_gone(overlay, start) {
        return Ok(None);
    }
    let bytes = overlay.file.bytes();
    let text_start = text_start(overlay, *record, cancel)?;
    let way = way_to(&*bytes, text_start, start, cancel)?.ok_or(Error::Changed)?;
    let mut steps = Vec::with_capacity(way.len());
    for level in &way {
        let (state, is_settled) = looked.state(overlay, level.list);
        steps.push(match level.key {
            Some(key) => {
                let name = match state.puts.get((key.start, key.end)) {
                    Some(put) => put.text.to_vec(),
                    None => read(&*bytes, key, cancel)?,
                };
                PathStep::Key(decode_string(&name).into_owned())
            }
            None => PathStep::Position(position_after(state, level, is_settled)),
        });
    }
    Ok(Some(ContainerPath::Inside {
        record: first.unwrap_or(*record),
        steps,
    }))
}

fn text_start(overlay: &Overlay, record: u64, cancel: &Cancel) -> Result<u64, Error> {
    let query = Query {
        from: At::Record(record),
        direction: Direction::Forward,
        count: 1,
        inclusive: true,
    };
    let found = overlay.file.records(&query, cancel)?;
    found
        .records
        .first()
        .map(|record| record.text_start)
        .ok_or_else(|| Error::BadId {
            place: record.to_string(),
        })
}

/// The place of an item among those that are there.
fn position_after(state: &State, level: &Level, is_settled: bool) -> u64 {
    let list = Some(level.list);
    let gone = state
        .gone
        .from(level.list)
        .take_while(|gone| gone.span.start < level.child)
        .filter(|gone| gone.list == list);
    let mut gone = gone.count() as u64;
    if !is_settled {
        let deletes = state.bulks.iter().filter(|bulk| {
            bulk.list == list && bulk.is_delete() && !state.is_fixed(level.list, bulk.seq)
        });
        gone += deletes.map(|bulk| deleted_before(bulk, level)).sum::<u64>();
    }
    let new = state.groups.iter();
    // Those at the start of the list stand at the first byte of its first record.
    let is_before = |group: &&Arc<Group>| group.gap.after.is_none_or(|after| after < level.child);
    let new = new.filter(|group| group.gap.list == list).filter(is_before);
    let new = new.map(|group| group.shown().count() as u64).sum::<u64>();
    (level.index + new).saturating_sub(gone)
}

/// How many records of a set stand before an item.
fn deleted_before(bulk: &Bulk, level: &Level) -> u64 {
    let chunks = bulk.set.chunks.iter();
    let before = chunks.take_while(|(chunk, _)| chunk.span.start <= level.child);
    let of_chunk = before.map(|(chunk, matches)| {
        if chunk.span.end <= level.child {
            return count_before(matches, u32::MAX);
        }
        let known = bulk.at.container.chunk(chunk.index);
        let first = chunk.first.or(known.and_then(|known| known.first));
        // Records are counted from 1, and items here from 0.
        let position = first.map_or(0, |first| (level.index + 1).saturating_sub(first));
        count_before(matches, u32::try_from(position).unwrap_or(u32::MAX))
    });
    of_chunk.sum()
}

/// See [`Overlay::path_in_file`].
pub(super) fn path_in_file(
    overlay: &Overlay,
    at: &Place,
    record: RecordId,
    steps: &[PathStep],
    cancel: &Cancel,
) -> Result<Option<ContainerPath>, Error> {
    let RecordId::File(offset) = record else {
        return Ok(None);
    };
    let query = Query {
        from: At::Record(offset),
        direction: Direction::Forward,
        count: 1,
        inclusive: true,
    };
    let found = at.container.records(&query, cancel)?;
    let list = list_of(at);
    let of = found
        .records
        .first()
        .and_then(|record| Of::record(list, record));
    let Some(of) = of else {
        return Err(Error::BadId {
            place: offset.to_string(),
        });
    };
    let mut state = None;
    if let Some(start) = list {
        let looked = Looked::at(overlay, start, cancel)?;
        if looked.is_gone(overlay, start) {
            return Ok(None);
        }
        state = looked.unit;
    }
    if state.is_none() {
        state = Settling::to_look(cancel).record(&overlay.state, &of, None, u64::MAX)?;
    }
    let state = state.as_ref().unwrap_or(&overlay.state);
    if state.is_deleted(of.start) {
        return Ok(None);
    }
    let Some(place) = place_in_file(state, at, &of, steps, cancel)? else {
        return Ok(None);
    };
    let bytes = overlay.file.bytes();
    // The way goes on from that of the container, through the names of the file.
    let (first, mut way, from) = match &at.path {
        ContainerPath::File => (of.start, Vec::new(), of.text.start),
        ContainerPath::Inside { record, steps } => {
            (*record, steps.clone(), at.container.extent().span.start)
        }
    };
    let Some(levels) = way_to(&*bytes, from, place, cancel)? else {
        return Ok(None);
    };
    for level in levels {
        way.push(match level.key {
            Some(key) => {
                let name = read(&*bytes, key, cancel)?;
                PathStep::Key(decode_string(&name).into_owned())
            }
            None => PathStep::Position(level.index),
        });
    }
    let path = ContainerPath::Inside {
        record: first,
        steps: way,
    };
    // Of doubled names a way leads to one, and it can be another one than is meant.
    match Containers::new().open(&*overlay.file, &path, cancel) {
        Ok(container) if container.extent().span.start == place => Ok(Some(path)),
        Ok(_) | Err(Error::ContainerGone) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Where the list or object starts in the file to which a way leads in a record as it looks
/// now. `None`: it is not in the file, or it is none.
fn place_in_file(
    state: &State,
    at: &Place,
    of: &Of,
    steps: &[PathStep],
    cancel: &Cancel,
) -> Result<Option<u64>, Error> {
    let pieces = state.pieces(of.text, u64::MAX);
    let splices = pieces.iter().map(|piece| piece.splice.clone()).collect();
    let bytes: Arc<dyn ReadAt> = at.container.bytes();
    let now = Current::new(Arc::clone(&bytes), of.text, splices);
    let start = if steps.is_empty() {
        next_byte(&now, 0, cancel)?.map(|(start, _)| start)
    } else {
        match find(&now, steps, cancel)? {
            Search::Found(found) => Some(found.value.start),
            Search::Nothing | Search::Broken => None,
        }
    };
    let Some(start) = start else {
        return Ok(None);
    };
    let Ok(place) = Mapped::new(of.text, &pieces).place(start) else {
        return Ok(None);
    };
    let is_list = matches!(next_byte(&*bytes, place, cancel)?, Some((_, b'[' | b'{')));
    Ok(is_list.then_some(place))
}
