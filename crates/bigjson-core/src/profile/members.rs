//! The members of an object container (design spec, section 8, "Object
//! containers").

use super::number::Number;
use super::{Member, SeenType, look, read_text};
use crate::cancel::Cancel;
use crate::container::{Container, Direction, End, Place, Query, Record, Walk};
use crate::doc;
use crate::error::Error;
use crate::limits::{KIB, LISTED_MEMBERS_MAX, ONE_LINE_MAX_BYTES, TESTED_RECORD_MAX_BYTES};
use crate::overlay::{Laid, Mark};
use crate::scan::decode_string;
use crate::scan::machine::{Machine, Step};
use crate::source::ReadAt;
use crate::span::Span;

/// How much of a value is read at once to count what is in it.
const PIECE_BYTES: u64 = 256 * KIB;

/// The members of an object as they look now, in the order of the file, as far as the index
/// found them. `None` when there are more than [`LISTED_MEMBERS_MAX`] that are not marked
/// deleted.
pub(super) fn members(
    container: &dyn Container,
    laid: &dyn Laid,
    how: Walk<'_>,
) -> Result<Option<Vec<Member>>, Error> {
    let cancel = how.cancel;
    let deleted = laid.deleted();
    if container.progress().records.saturating_sub(deleted) > LISTED_MEMBERS_MAX as u64 {
        return Ok(None);
    }
    let mut members = Vec::new();
    let mut query = Query {
        from: Place::Offset(container.extent().span.start),
        direction: Direction::Forward,
        count: LISTED_MEMBERS_MAX + 1,
        inclusive: true,
    };
    loop {
        let found = container.records(&query, cancel)?;
        if deleted == 0 && members.len() + found.records.len() > LISTED_MEMBERS_MAX {
            return Ok(None);
        }
        for record in &found.records {
            let Some(member) = member((container, laid), record, how)? else {
                continue;
            };
            if members.len() == LISTED_MEMBERS_MAX {
                return Ok(None);
            }
            members.push(member);
        }
        let Some(last) = found.records.last().filter(|_| found.end == End::More) else {
            return Ok(Some(members));
        };
        query.from = Place::Record(last.start);
        query.inclusive = false;
    }
}

/// `None`: it is marked deleted.
fn member(
    (container, laid): (&dyn Container, &dyn Laid),
    record: &Record,
    how: Walk<'_>,
) -> Result<Option<Member>, Error> {
    let (now, can_be_read) = {
        // A bulk change reads all of it to tell how it looks, into memory of its own. The place
        // goes back before the type of a number asks for one.
        let bytes = record.text().map_or(0, Span::len);
        let is_looked_at = !laid.is_empty() && bytes <= TESTED_RECORD_MAX_BYTES;
        let _held = how.hold_for(if is_looked_at { bytes } else { 0 })?;
        look(laid, record, how.cancel)?
    };
    if now.as_ref().is_some_and(|now| now.mark == Mark::Deleted) {
        return Ok(None);
    }
    let bytes = container.bytes();
    let new_name = now.as_ref().and_then(|now| now.key.clone());
    let name = match (new_name, record.key) {
        (Some(name), _) => cut_as_in_a_row(name),
        // A very long name is cut, as in the row of the record.
        (None, Some(key)) if key.len() > ONE_LINE_MAX_BYTES + 2 => {
            doc::draw(container, record, false)?.key.unwrap_or_default()
        }
        (None, Some(key)) => decode_string(&bytes.read_span(key)?).into_owned(),
        (None, None) => String::new(),
    };
    let (source, start, text): (&dyn ReadAt, u64, Option<Span>) = match &now {
        Some(now) => (&now.text, 0, Some(Span::new(0, now.text.size()))),
        None => (&*bytes, record.text_start, record.text()),
    };
    // Only the beginning is known of one with too many changes.
    let text = text.filter(|_| can_be_read);
    let mut first = [0];
    source.read_at(start, &mut first)?;
    let seen = match first[0] {
        b'"' => SeenType::String,
        b'{' => SeenType::Object,
        b'[' => SeenType::Array,
        b't' | b'f' => SeenType::Boolean,
        b'n' => SeenType::Null,
        _ => number_type(source, text, how)?,
    };
    let children = match (seen, text) {
        (SeenType::Object | SeenType::Array, Some(text)) => {
            Some(count_children(source, text, how.cancel)?)
        }
        _ => None,
    };
    Ok(Some(Member {
        start: record.start,
        name,
        seen,
        children,
    }))
}

/// A new name is in memory, and no row was drawn for it.
fn cut_as_in_a_row(mut name: String) -> String {
    if name.len() as u64 > ONE_LINE_MAX_BYTES {
        let most = Span::new(0, ONE_LINE_MAX_BYTES).range().len();
        name.truncate(name.floor_char_boundary(most));
        name.push('…');
    }
    name
}

/// `Number` also for a number whose end is not known, or that is too long to
/// be read.
fn number_type(bytes: &dyn ReadAt, text: Option<Span>, how: Walk<'_>) -> Result<SeenType, Error> {
    let Some(text) = text.filter(|text| text.len() <= TESTED_RECORD_MAX_BYTES) else {
        return Ok(SeenType::Number);
    };
    let (mut own, mut held) = (Vec::new(), how.hold_for(text.len())?);
    let memory = held.memory(&mut own, text.range().len());
    read_text(bytes, text, memory, how.cancel)?;
    let whole = std::str::from_utf8(memory).is_ok_and(|text| Number::written(text.trim()).whole);
    Ok(if whole {
        SeenType::Integer
    } else {
        SeenType::Number
    })
}

/// The number of items or members of the value in `text`, which can be larger
/// than memory.
fn count_children(bytes: &dyn ReadAt, text: Span, cancel: &Cancel) -> Result<u64, Error> {
    let mut machine = Machine::lenient(text.start);
    let mut count = 0;
    loop {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let base = machine.at();
        let end = text.end.min(base.saturating_add(PIECE_BYTES));
        let piece = bytes.read_span(Span::new(base.min(end), end))?;
        loop {
            match machine.next(&piece, base, end == text.end) {
                Step::Start { depth: 1, .. } => count += 1,
                Step::More => break,
                Step::Done | Step::Fault(_) => return Ok(count),
                _ => {}
            }
        }
    }
}
