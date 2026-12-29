//! `view.window`: runs of neighbouring records (design spec, section 12, "Rules
//! for windows").

use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Found, Place, Query};
use bigjson_core::doc::draw;
use bigjson_core::error::{Error, ErrorCode as CoreCode};
use bigjson_core::limits::{WINDOW_MAX_RECORDS, WINDOW_MAX_TEXT_BYTES};
use tokio::sync::OwnedSemaphorePermit;
use tokio::time::{Instant, sleep_until};

use super::filter::{Filter, Looks, Pace};
use super::requests::Context;
use super::tab::{Holder, Kind};
use crate::failure::Failure;
use crate::files::convert::{document_error, record_offset, view_record};
use crate::files::{NotOpen, Track, View, Waiter, not_open};
use crate::protocol::{
    self, DocumentError, RecordId, ServerEvent, ViewId, ViewRecord, ViewRecords, ViewWindow,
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

impl Part {
    fn empty(end: Option<WindowEnd>, rest: Search) -> Self {
        Self {
            records: Vec::new(),
            end,
            syntax_error: None,
            rest,
        }
    }
}

pub(super) async fn answer(
    context: &Context,
    request: ViewWindow,
    charge: Option<OwnedSemaphorePermit>,
) -> Result<(), Failure> {
    let view = {
        let hub = context.app.files.hub();
        let view = hub.view(&context.tab, request.view)?;
        context.call.end_with(Holder::View(view.id));
        view
    };
    let search = Search {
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

    let mut parts = Parts {
        context,
        view: view.id,
        rev: view.file.rev(),
        is_first: true,
    };
    match &view.filter {
        None => every_record(context, &view, search, &mut parts).await,
        Some(filter) => matching_records(context, &view, filter, search, &mut parts).await,
    }
}

/// Sends what is found of a window: the first part as the answer, the others as
/// `view.records`.
struct Parts<'a> {
    context: &'a Context,
    view: ViewId,
    rev: u64,
    is_first: bool,
}

impl Parts<'_> {
    /// Returns whether this was the last part.
    fn send(&mut self, part: Part, checked: u64) -> bool {
        let Self {
            context, view, rev, ..
        } = *self;
        let is_last = part.end != Some(WindowEnd::Pending);
        if std::mem::take(&mut self.is_first) {
            let answer = ViewWindowAnswer {
                rev,
                records: part.records,
                end: part.end,
                checked,
                syntax_error: part.syntax_error,
            };
            if is_last {
                context.answer(&answer);
            } else {
                context.tab.answer_in_part(&context.call, &answer);
            }
        } else {
            let event = ServerEvent::ViewRecords(ViewRecords {
                view,
                re: context.call.id(),
                records: part.records,
                end: part.end,
                checked,
                rev,
                syntax_error: part.syntax_error,
            });
            context.tab.event_of(&context.call, &event, is_last);
        }
        is_last
    }
}

/// A window of a view without a filter.
async fn every_record(
    context: &Context,
    view: &View,
    mut search: Search,
    parts: &mut Parts<'_>,
) -> Result<(), Failure> {
    let mut waiter = Waiter::new(&view.track);
    loop {
        {
            let _turn = context.tab.turn(Kind::Window).await;
            waiter.mark();
            let cancel = context.call.cancel.clone();
            let part = ask(context, view, move |track| find(track, search, &cancel));
            let part = part.await?;
            search = part.rest;
            let says_nothing = part.end == Some(WindowEnd::Pending) && part.records.is_empty();
            if (parts.is_first || !says_nothing) && parts.send(part, 0) {
                return Ok(());
            }
        }
        waiter.wait(&context.app.files).await?;
    }
}

/// Puts a question to the container of a view, on a thread that may block.
async fn ask<T: Send + 'static>(
    context: &Context,
    view: &View,
    question: impl FnOnce(&Track) -> Result<T, Error> + Send + 'static,
) -> Result<T, Failure> {
    let track = Arc::clone(&view.track);
    let work = &context.app.work;
    let answer = work.run(&work.windows, move || question(&track)).await?;
    // The question can have shown that the index does not fit.
    view.track.job().keep_indexing(&context.app.files);
    answer.map_err(|error| {
        if matches!(error, Error::Changed) {
            context.app.files.check(&view.file);
        }
        match &view.filter {
            Some(filter) => filter.failure_of(&view.track, error),
            None => error.into(),
        }
    })
}

/// A window of a view with a filter: first the record at which the search starts,
/// as in a view without one, and then the matches from there.
async fn matching_records(
    context: &Context,
    view: &View,
    filter: &Filter,
    mut search: Search,
    parts: &mut Parts<'_>,
) -> Result<(), Failure> {
    if search.left == 0 {
        parts.send(Part::empty(None, search), 0);
        return Ok(());
    }
    let mut waiter = Waiter::new(&view.track);
    let start = loop {
        {
            let _turn = context.tab.turn(Kind::Window).await;
            waiter.mark();
            let cancel = context.call.cancel.clone();
            let start = ask(context, view, move |track| start_of(track, search, &cancel));
            match start.await? {
                Start::At(offset) => break offset,
                Start::Nowhere(part) => {
                    parts.send(part, 0);
                    return Ok(());
                }
                Start::Ahead if parts.is_first => {
                    parts.send(Part::empty(Some(WindowEnd::Pending), search), 0);
                }
                Start::Ahead => {}
            }
        }
        waiter.wait(&context.app.files).await?;
    };

    let mut news = filter.news();
    let mut matches = filter.search(start, search.direction, search.inclusive)?;
    let (mut looks, mut pace) = (Looks::new(), Pace::new());
    let mut told = 0;
    loop {
        looks.next().await;
        // Until when the tab is not told that more records were checked.
        let mut later = None;
        {
            let _turn = context.tab.turn(Kind::Window).await;
            news.mark_unchanged();
            let cancel = context.call.cancel.clone();
            let asked = ask(context, view, move |track| {
                let found = matches.pass.next(search.left, &cancel)?;
                let part = drawn(track, search, found, &cancel)?;
                Ok((part, matches))
            });
            let part: Part;
            (part, matches) = asked.await?;
            search = part.rest;
            let checked = matches.pass.checked();
            let now = Instant::now();
            let says_nothing = part.end == Some(WindowEnd::Pending) && part.records.is_empty();
            if parts.is_first || !says_nothing {
                if parts.send(part, checked) {
                    return Ok(());
                }
                pace.told(now);
                told = checked;
            } else if checked != told {
                later = pace.due(now, false);
                if later.is_none() {
                    parts.send(part, checked);
                    pace.told(now);
                    told = checked;
                }
            }
        }
        let changed = async {
            match later {
                Some(due) => tokio::select! {
                    changed = news.changed() => changed,
                    () = sleep_until(due) => Ok(()),
                },
                None => news.changed().await,
            }
        };
        // Its view has ended, and with it this request.
        changed.await.map_err(|_| not_open(NotOpen::List))?;
    }
}

/// Where the search of a window starts.
enum Start {
    At(u64),
    /// There is no record at all. This is the whole answer.
    Nowhere(Part),
    /// The index has to go on first.
    Ahead,
}

/// Finds the record that a window names. Blocks.
fn start_of(container: &dyn Container, search: Search, cancel: &Cancel) -> Result<Start, Error> {
    let one = Search {
        left: 1,
        direction: Direction::Forward,
        inclusive: true,
        ..search
    };
    let Some(found) = records(container, one, cancel)? else {
        return Ok(Start::Ahead);
    };
    match (found.records.first(), found.end) {
        (Some(record), _) => Ok(Start::At(record.start)),
        (None, End::End) => Ok(Start::Nowhere(drawn(container, search, found, cancel)?)),
        (None, _) => Ok(Start::Ahead),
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
    if search.left == 0 {
        return Ok(Part::empty(None, search));
    }
    match records(container, search, cancel)? {
        Some(found) => drawn(container, search, found, cancel),
        None => Ok(Part::empty(Some(WindowEnd::Pending), search)),
    }
}

/// Asks the container. `None` when its index has to go on before anybody knows
/// the record that is named.
fn records(
    container: &dyn Container,
    search: Search,
    cancel: &Cancel,
) -> Result<Option<Found>, Error> {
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
    match (container.records(&query, cancel), search.from) {
        (Ok(found), _) => Ok(Some(found)),
        (Err(error), Place::Record(offset)) if is_ahead(&error, offset, before, container) => {
            Ok(None)
        }
        (Err(error), _) => Err(error),
    }
}

/// Makes the rows of what was found for a window. Blocks.
fn drawn(
    container: &dyn Container,
    search: Search,
    found: Found,
    cancel: &Cancel,
) -> Result<Part, Error> {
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
        Chunk, Chunks, Extent, Progress, Record, SyntaxError, Walk, Walked,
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
