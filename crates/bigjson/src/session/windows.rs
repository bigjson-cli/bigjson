//! `view.window`: runs of neighbouring records (design spec, section 12, "Rules
//! for windows").

use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Place, Query};
use bigjson_core::doc::draw;
use bigjson_core::error::{Error, ErrorCode as CoreCode};
use bigjson_core::limits::{WINDOW_MAX_RECORDS, WINDOW_MAX_TEXT_BYTES};
use tokio::sync::OwnedSemaphorePermit;

use super::requests::Context;
use super::tab::Kind;
use crate::failure::Failure;
use crate::files::Waiter;
use crate::files::convert::{document_error, record_offset, view_record};
use crate::protocol::{
    self, DocumentError, RecordId, ServerEvent, ViewRecord, ViewRecords, ViewWindow,
    ViewWindowAnswer, WindowEnd, WindowFrom,
};

/// What is still to be found for a window.
#[derive(Clone, Copy, Debug)]
struct Search {
    from: Place,
    direction: Direction,
    /// Records that may still be sent.
    left: usize,
    inclusive: bool,
    whole: bool,
}

/// What was found of it.
struct Part {
    /// In file order.
    records: Vec<ViewRecord>,
    end: Option<WindowEnd>,
    syntax_error: Option<DocumentError>,
    /// Where to go on when `end` is `pending`.
    rest: Search,
}

pub(super) async fn answer(
    context: &Context,
    request: ViewWindow,
    charge: Option<OwnedSemaphorePermit>,
) -> Result<(), Failure> {
    let view = {
        let hub = context.app.files.hub();
        let view = hub.view(&context.tab, request.view)?;
        context.call.end_with(view.id);
        view
    };
    let mut search = Search {
        from: place(&request.from, &*view.track)?,
        direction: match request.dir {
            protocol::Direction::Forward => Direction::Forward,
            protocol::Direction::Backward => Direction::Backward,
        },
        left: usize::try_from(request.count)
            .unwrap_or(usize::MAX)
            .min(WINDOW_MAX_RECORDS),
        inclusive: request.inclusive,
        whole: request.whole,
    };
    // It may wait for minutes from here on, and needs its message no longer.
    drop((request, charge));

    let rev = view.file.rev();
    let work = &context.app.work;
    let mut waiter = Waiter::new(&view.track);
    let mut is_first = true;
    loop {
        let part = {
            let _turn = context.tab.turn(Kind::Window).await;
            waiter.mark();
            let track = Arc::clone(&view.track);
            let cancel = context.call.cancel.clone();
            let part = work.run(&work.windows, move || find(&*track, search, &cancel));
            let part = part.await?.map_err(Failure::from);
            // The question can have shown that the index does not fit.
            view.track.job().keep_indexing(&context.app.files);
            context.note_change(&view.file, &part);
            let part = part?;
            let is_last = part.end != Some(WindowEnd::Pending);
            if is_first {
                let answer = ViewWindowAnswer {
                    rev,
                    records: part.records,
                    end: part.end,
                    checked: 0,
                    syntax_error: part.syntax_error,
                };
                if is_last {
                    context.answer(&answer);
                } else {
                    context.tab.answer_in_part(&context.call, &answer);
                }
            } else if is_last || !part.records.is_empty() {
                let event = ServerEvent::ViewRecords(ViewRecords {
                    view: view.id,
                    re: context.call.id(),
                    records: part.records,
                    end: part.end,
                    checked: 0,
                    rev,
                    syntax_error: part.syntax_error,
                });
                context.tab.event_of(&context.call, &event, is_last);
            }
            if is_last {
                return Ok(());
            }
            part.rest
        };
        is_first = false;
        search = part;
        waiter.wait(&context.app.files).await?;
    }
}

fn place(from: &WindowFrom, container: &dyn Container) -> Result<Place, Failure> {
    Ok(match from {
        WindowFrom::Id(id) => Place::Record(record_offset(id).ok_or_else(|| bad_id(id))?),
        WindowFrom::Fraction(fraction) => Place::Offset(container.extent().at(*fraction)),
        WindowFrom::Number(number) => Place::Number(*number),
    })
}

/// For an id that no record of the file has.
pub(super) fn bad_id(id: &RecordId) -> Failure {
    let mut place = id.0.clone();
    // The page can send megabytes.
    place.truncate(place.floor_char_boundary(100));
    Error::BadId { place }.into()
}

/// Whether the index has to go on before anybody can know this record. `reach`
/// and `done` are from before the question.
pub(super) fn is_ahead(
    error: &Error,
    offset: u64,
    before: bigjson_core::container::Progress,
    container: &dyn Container,
) -> bool {
    error.code() == CoreCode::BadId
        && !before.done
        && (before.reach..container.bytes().size()).contains(&offset)
}

/// Finds the next part of a window. Blocks.
fn find(container: &dyn Container, search: Search, cancel: &Cancel) -> Result<Part, Error> {
    let part = |records, end, rest| Part {
        records,
        end,
        syntax_error: None,
        rest,
    };
    if search.left == 0 {
        return Ok(part(Vec::new(), None, search));
    }
    if let Place::Offset(offset) | Place::Record(offset) = search.from {
        // A running index goes on where the user looks.
        container.focus(offset);
    }
    let before = container.progress();
    let query = Query {
        from: search.from,
        direction: search.direction,
        count: search.left,
        inclusive: search.inclusive,
    };
    let found = match (container.records(&query, cancel), search.from) {
        (Ok(found), _) => found,
        (Err(error), Place::Record(offset)) if is_ahead(&error, offset, before, container) => {
            return Ok(part(Vec::new(), Some(WindowEnd::Pending), search));
        }
        (Err(error), _) => return Err(error),
    };

    // From the place that was asked for outwards: what has no room is left out
    // at the far end.
    let is_forward = search.direction == Direction::Forward;
    let count = found.records.len();
    let mut records = Vec::with_capacity(count);
    let mut last = None;
    let mut bytes = 0;
    for at in 0..count {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let record = &found.records[if is_forward { at } else { count - 1 - at }];
        let drawn = draw(container, record, search.whole)?;
        bytes += drawn.line.text.len() as u64;
        if bytes > WINDOW_MAX_TEXT_BYTES && !records.is_empty() {
            break;
        }
        last = Some(record.start);
        records.push(view_record(record, drawn));
    }
    let is_cut = records.len() < count;
    if !is_forward {
        records.reverse();
    }

    let left = search.left - records.len();
    let end = match found.end {
        _ if is_cut => None,
        End::More => None,
        End::End => Some(WindowEnd::End),
        // All records that were asked for are there.
        End::Pending if left == 0 => None,
        End::Pending => Some(WindowEnd::Pending),
    };
    let syntax_error = if end == Some(WindowEnd::End) && is_forward {
        container.syntax_error().map(document_error)
    } else {
        None
    };
    let rest = last.map_or(search, |last| Search {
        from: Place::Record(last),
        left,
        inclusive: false,
        ..search
    });
    Ok(Part {
        records,
        end,
        syntax_error,
        rest,
    })
}

#[cfg(test)]
mod tests {
    use bigjson_core::container::{
        Chunk, Chunks, Extent, Found, Progress, Record, SyntaxError, Walk, Walked,
    };
    use bigjson_core::kind::ContainerKind;
    use bigjson_core::record::RecordNumber;
    use bigjson_core::source::ReadAt;
    use bigjson_core::span::Span;

    use super::*;

    /// `[1,2,3,…`, of which the index has reached the first items.
    struct HalfRead {
        items: u64,
    }

    const TEXT: &[u8] = b"[1,2,3,4,5,6,7,8,9]";

    impl Container for HalfRead {
        fn kind(&self) -> ContainerKind {
            ContainerKind::List
        }

        fn bytes(&self) -> Arc<dyn ReadAt> {
            Arc::new(TEXT.to_vec())
        }

        fn extent(&self) -> Extent {
            Extent {
                span: Span::new(0, TEXT.len() as u64),
                end_known: false,
            }
        }

        fn progress(&self) -> Progress {
            Progress {
                bytes: 2 * self.items,
                records: self.items,
                done: false,
                reach: 2 * self.items,
            }
        }

        fn syntax_error(&self) -> Option<SyntaxError> {
            None
        }

        fn focus(&self, _offset: u64) {}

        fn index(&self, _cancel: &Cancel) -> Result<(), Error> {
            Ok(())
        }

        fn records(&self, query: &Query, _cancel: &Cancel) -> Result<Found, Error> {
            let Place::Record(start) = query.from else {
                panic!("the tests ask for records");
            };
            if start >= 2 * self.items {
                return Err(Error::BadId {
                    place: start.to_string(),
                });
            }
            let first = start / 2 + u64::from(!query.inclusive);
            let records = (first..self.items).take(query.count).map(|at| Record {
                start: 2 * at + 1,
                number: RecordNumber::Exact(at + 1),
                key: None,
                text_start: 2 * at + 1,
                text_end: Some(2 * at + 2),
            });
            Ok(Found {
                records: records.collect(),
                end: End::Pending,
            })
        }

        // No window asks for chunks.
        fn chunks(&self) -> Chunks {
            Chunks {
                known: 0,
                complete: false,
            }
        }

        fn chunk(&self, _index: u64) -> Option<Chunk> {
            None
        }

        fn chunk_at(&self, _offset: u64) -> Option<u64> {
            None
        }

        fn walk(
            &self,
            _chunk: &Chunk,
            _how: Walk<'_>,
            _each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
        ) -> Result<u32, Error> {
            Ok(0)
        }

        fn pick(
            &self,
            _chunk: &Chunk,
            _positions: &[u32],
            _cancel: &Cancel,
        ) -> Result<Vec<Record>, Error> {
            Ok(Vec::new())
        }
    }

    fn search(from: u64, left: usize) -> Search {
        Search {
            from: Place::Record(from),
            direction: Direction::Forward,
            left,
            inclusive: true,
            whole: false,
        }
    }

    fn numbers(part: &Part) -> Vec<Option<u64>> {
        part.records.iter().map(|record| record.number).collect()
    }

    #[test]
    fn a_window_goes_on_where_it_stopped() {
        let part = find(&HalfRead { items: 2 }, search(0, 5), &Cancel::new());
        let part = part.expect("it reads");
        assert_eq!(numbers(&part), [Some(1), Some(2)]);
        assert_eq!((part.end, part.rest.left), (Some(WindowEnd::Pending), 3));

        // The index has moved to exactly the last record that was asked for.
        // Whether more follow is not known, but nothing more is to be sent.
        let part = find(&HalfRead { items: 5 }, part.rest, &Cancel::new());
        let part = part.expect("it reads");
        assert_eq!(numbers(&part), [Some(3), Some(4), Some(5)]);
        assert_eq!(part.end, None);
    }

    #[test]
    fn a_record_ahead_of_the_index_is_waited_for() {
        let part = find(&HalfRead { items: 2 }, search(9, 1), &Cancel::new());
        let part = part.expect("it is no error yet");
        assert_eq!(
            (numbers(&part), part.end),
            (vec![], Some(WindowEnd::Pending))
        );
        assert!(matches!(part.rest.from, Place::Record(9)) && part.rest.inclusive);
        // No index will ever reach a place behind the file.
        let behind = find(&HalfRead { items: 2 }, search(99, 1), &Cancel::new());
        assert!(behind.is_err());
    }
}
