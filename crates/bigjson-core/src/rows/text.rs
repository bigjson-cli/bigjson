//! The texts of rows.

use crate::container::Record;
use crate::doc::{self, Drawn, Opened, Text, cut_name, draw_text, read_text, shown_name};
use crate::error::Error;
use crate::limits::{DRAW_CHECK_MAX_BYTES, TESTED_RECORD_MAX_BYTES};
use crate::overlay::{Current, Look, Now};
use crate::path::PathStep;
use crate::rows::mark::Over;
use crate::rows::{DrawnRow, Row, RowOf};
use crate::source::ReadAt;
use crate::span::Span;

/// The text of a new record.
struct InMemory<'a>(&'a [u8]);

impl ReadAt for InMemory<'_> {
    fn size(&self) -> u64 {
        self.0.len() as u64
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let start = usize::try_from(offset).unwrap_or(usize::MAX);
        let rest = self.0.get(start..).unwrap_or_default();
        let count = rest.len().min(buffer.len());
        buffer[..count].copy_from_slice(&rest[..count]);
        Ok(count)
    }
}

pub(super) fn draw(over: Over<'_>, row: &Row, whole: bool) -> Result<DrawnRow, Error> {
    let as_it_is = |drawn| DrawnRow {
        drawn,
        changed: Vec::new(),
    };
    match &row.of {
        RowOf::New(new) => {
            let text = InMemory(&new.text);
            let drawn = draw_text(&Text::whole(&text, new.id), None, whole)?;
            Ok(as_it_is(drawn))
        }
        RowOf::File(record) => {
            // Whoever made the row has looked already.
            let now = match row.mark {
                Some(_) => over.now(record, Look::Beginning)?,
                None => None,
            };
            match now {
                Some(now) => draw_now(over, record, now, whole),
                None => Ok(as_it_is(doc::draw(over.container, record, whole)?)),
            }
        }
    }
}

fn draw_now(over: Over<'_>, record: &Record, mut now: Now, whole: bool) -> Result<DrawnRow, Error> {
    let in_file = record.text().map(Span::len);
    let mut known = known_until(&now.text, record.text_start);
    if in_file.is_some_and(|bytes| bytes <= TESTED_RECORD_MAX_BYTES) {
        // All changes of such a record are here, except when there are too many of them: then
        // none is that starts behind its beginning.
        let beginning = record.text_start.saturating_add(DRAW_CHECK_MAX_BYTES);
        let last = now.text.splices().last();
        let is_all = in_file.is_some_and(|bytes| bytes <= DRAW_CHECK_MAX_BYTES)
            || last.is_some_and(|last| last.span.start > beginning);
        let whole = if is_all {
            Ok(None)
        } else {
            over.now(record, Look::Whole)
        };
        match whole {
            Ok(whole) => {
                now = whole.unwrap_or(now);
                known = u64::MAX;
            }
            Err(Error::TooLarge { .. }) => {}
            Err(error) => return Err(error),
        }
    }
    let key = match (now.key.take(), record.key) {
        (Some(name), _) => Some(cut_name(name)),
        (None, Some(name)) => Some(shown_name(&*over.container.bytes(), name)?),
        (None, None) => None,
    };
    let text = Text {
        known,
        end: in_file.map(|_| now.text.size()),
        ..Text::whole(&now.text, record.id())
    };
    let mut drawn: Drawn = draw_text(&text, key, whole)?;
    if known < now.text.size() {
        // The other changes would make another size of it.
        drawn.bytes = in_file;
    }
    Ok(DrawnRow {
        drawn,
        changed: now.changed,
    })
}

/// How far in a text all changes are known that start in the first [`DRAW_CHECK_MAX_BYTES`]
/// of the record in the file.
fn known_until(text: &Current, start: u64) -> u64 {
    let (mut now, mut at) = (0, start);
    for splice in text.splices() {
        now += splice.span.start - at + splice.text.len() as u64;
        at = splice.span.end;
    }
    let limit = start.saturating_add(DRAW_CHECK_MAX_BYTES);
    now + limit.saturating_sub(at)
}

pub(super) fn read(
    over: Over<'_>,
    row: &Row,
    path: &[PathStep],
    full: bool,
) -> Result<Opened, Error> {
    match &row.of {
        RowOf::New(new) => {
            let text = InMemory(&new.text);
            read_text(&Text::whole(&text, new.id), path, full, over.cancel)
        }
        RowOf::File(record) => {
            let now = if over.laid.is_empty() {
                None
            } else {
                over.now(record, Look::Whole)?
            };
            match now {
                Some(now) => {
                    let text = Text::whole(&now.text, record.id());
                    read_text(&text, path, full, over.cancel)
                }
                None => doc::read_value(over.container, record, path, full, over.cancel),
            }
        }
    }
}
