//! `view.window`: runs of neighbouring records (design spec, section 12, "Rules
//! for windows").
//!
//! All parts of a window are made of one [`Moment`]: the one that is the newest when the work
//! on it begins. It stays so when a step comes before the last part, and the page sees by the
//! `rev` that the window is older than the step.

use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Place};
use bigjson_core::error::{Error, ErrorCode as CoreCode};
use bigjson_core::limits::{WINDOW_MAX_RECORDS, WINDOW_MAX_TEXT_BYTES};
use bigjson_core::overlay::Laid;
use bigjson_core::pass::Filtered;
use bigjson_core::record;
use bigjson_core::rows::{FoundRows, RowPlace, RowQuery, draw_row, rows};
use tokio::sync::OwnedSemaphorePermit;
use tokio::time::{Instant, sleep_until};

use super::filter::{Filter, Held, Looks, Pace, Rows};
use super::requests::Context;
use super::tab::{Holder, Kind};
use crate::failure::Failure;
use crate::files::convert::{document_error, message_bytes, place_of, row_place, view_record};
use crate::files::{File, Moment, NotOpen, Track, View, Waiter, not_open};
use crate::protocol::{
    self, DocumentError, RecordId, ServerEvent, ViewId, ViewRecord, ViewRecords, ViewWindow,
    ViewWindowAnswer, WindowEnd, WindowFrom,
};

/// What is still to be found for a window.
#[derive(Clone, Copy, Debug)]
struct Search {
    from: RowPlace,
    /// The place of the thumb from which `from` was made, until something was found.
    fraction: Option<f64>,
    direction: Direction,
    /// Records that may still be sent.
    left: usize,
    inclusive: bool,
    whole: bool,
}

/// What was found of it.
struct Part {
    /// In the order on the screen.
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
        fraction: match request.from {
            WindowFrom::Fraction(fraction) => Some(fraction),
            WindowFrom::Id(_) | WindowFrom::Number(_) => None,
        },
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

    match &view.filter {
        None => every_record(context, &view, search).await,
        Some(filter) => matching_records(context, &view, filter, search).await,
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

impl<'a> Parts<'a> {
    fn new(context: &'a Context, view: &View, moment: &Moment) -> Self {
        Self {
            context,
            view: view.id,
            rev: moment.rev,
            is_first: true,
        }
    }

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
async fn every_record(context: &Context, view: &View, mut search: Search) -> Result<(), Failure> {
    let moment = context.app.files.moment(&view.file, &view.track);
    let mut parts = Parts::new(context, view, &moment);
    let mut waiter = Waiter::new(&view.track);
    loop {
        {
            let _turn = context.tab.turn(Kind::Window).await;
            waiter.mark();
            let cancel = context.call.cancel.clone();
            let laid = Arc::clone(&moment.laid);
            let part = ask(context, view, move |track| {
                find((track, &*laid), search, &cancel)
            });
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
    let (file, track) = (Arc::clone(&view.file), Arc::clone(&view.track));
    let work = &context.app.work;
    let answer = move || question(&track).map_err(|error| or_changed(error, &file));
    let answer = work.run(&work.windows, answer).await?;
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

/// A record is not where it was. When the file was changed in its place, that is why, and the
/// watcher can still be on its way to it. Blocks.
pub(super) fn or_changed(error: Error, file: &File) -> Error {
    if error.code() == CoreCode::BadId && file.is_as_it_was_read() == Some(false) {
        return Error::Changed;
    }
    error
}

/// A window of a view with a filter: first the row at which the search starts,
/// as in a view without one, and then the matches from there.
async fn matching_records(
    context: &Context,
    view: &View,
    filter: &Filter,
    mut search: Search,
) -> Result<(), Failure> {
    // Before the pass is asked for: what it says from then on is news.
    let mut news = filter.news();
    let (mut held, moment) = filter.newest(&context.app.files, view).await?;
    let mut parts = Parts::new(context, view, &moment);
    if search.left == 0 {
        parts.send(Part::empty(None, search), 0);
        return Ok(());
    }
    let mut waiter = Waiter::new(&view.track);
    let mut matches = loop {
        {
            let _turn = context.tab.turn(Kind::Window).await;
            waiter.mark();
            let cancel = context.call.cancel.clone();
            let laid = Arc::clone(&moment.laid);
            let begun = ask(context, view, move |track| {
                Ok(match start_of((track, &*laid), search, &cancel)? {
                    // It tests the new records if nobody has, so it belongs on this thread.
                    Start::At(Search {
                        from,
                        direction,
                        inclusive,
                        ..
                    }) => Begun::Rows(held.rows(from, direction, inclusive, &cancel)?),
                    Start::Nowhere(part) => Begun::Nowhere(part),
                    Start::Ahead => Begun::Ahead(held),
                })
            });
            match begun.await? {
                Begun::Rows(rows) => break rows,
                Begun::Nowhere(part) => {
                    parts.send(part, 0);
                    return Ok(());
                }
                Begun::Ahead(again) => held = again,
            }
            if parts.is_first {
                parts.send(Part::empty(Some(WindowEnd::Pending), search), 0);
            }
        }
        waiter.wait(&context.app.files).await?;
    };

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
            let laid = Arc::clone(&moment.laid);
            let asked = ask(context, view, move |track| {
                let found = matches.pass.search.next(search.left, &cancel)?;
                let part = drawn((track, &*laid), search, found, &cancel)?;
                Ok((part, matches))
            });
            let part: Part;
            (part, matches) = asked.await?;
            search = part.rest;
            let checked = matches.pass.search.checked();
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

/// How the search of a window has begun.
enum Begun {
    Rows(Held<Rows>),
    /// See [`Start`].
    Nowhere(Part),
    Ahead(Held<Arc<Filtered>>),
}

/// Where the search of a window starts.
enum Start {
    /// At the row that this names.
    At(Search),
    /// There is no row at all. This is the whole answer.
    Nowhere(Part),
    /// The index has to go on first.
    Ahead,
}

/// A container, and the changes that lie over it.
type Over<'a> = (&'a dyn Container, &'a dyn Laid);

/// Finds the row that a window names. Blocks.
fn start_of(over: Over<'_>, search: Search, cancel: &Cancel) -> Result<Start, Error> {
    let one = |search: Search| Search {
        left: 1,
        direction: Direction::Forward,
        inclusive: true,
        ..search
    };
    let search = among_new(over, search, cancel)?;
    let (search, found) = match rows_from(over, one(search), cancel) {
        Err(error) => {
            let search = beside_gone(over, search, error)?;
            (search, rows_from(over, one(search), cancel)?)
        }
        found => (search, found?),
    };
    let Some(found) = found else {
        return Ok(Start::Ahead);
    };
    match (found.rows.first(), found.end) {
        (Some(row), _) => Ok(Start::At(Search {
            from: place_of(row),
            ..search
        })),
        (None, End::End) => Ok(Start::Nowhere(drawn(over, search, found, cancel)?)),
        (None, _) => Ok(Start::Ahead),
    }
}

/// In a container without records of the file each place in it leads to the first new record,
/// also the end. There the thumb goes through the new ones. Blocks.
fn among_new(
    (container, laid): Over<'_>,
    search: Search,
    cancel: &Cancel,
) -> Result<Search, Error> {
    let progress = container.progress();
    let Some(fraction) = search.fraction else {
        return Ok(search);
    };
    if !progress.done || progress.records > 0 {
        return Ok(search);
    }
    let inserted = laid.inserted(cancel)?;
    let at = (fraction * inserted.len() as f64) as usize;
    Ok(match inserted.get(at).or(inserted.last()) {
        Some(new) => Search {
            from: RowPlace::New(new.id),
            fraction: None,
            ..search
        },
        None => search,
    })
}

/// A new record is not there any more: a step took it away while the page asked from it. Then
/// the search starts at the record that its id names, which stood right before it and the
/// other new ones there, or at the start of the container. For every other error this gives
/// that.
fn beside_gone((container, _): Over<'_>, search: Search, error: Error) -> Result<Search, Error> {
    let RowPlace::New(record::RecordId::Inserted { after, .. }) = search.from else {
        return Err(error);
    };
    if error.code() != CoreCode::BadId {
        return Err(error);
    }
    let is_forward = search.direction == Direction::Forward;
    let (from, inclusive) = match after {
        Some(after) => (Place::Record(after), !is_forward),
        // Nothing stands before it but what is new, too, and nobody knows on which side.
        None => (Place::Offset(container.extent().span.start), is_forward),
    };
    Ok(Search {
        from: RowPlace::File(from),
        inclusive,
        ..search
    })
}

fn place(from: &WindowFrom, container: &dyn Container) -> Result<RowPlace, Failure> {
    Ok(match from {
        WindowFrom::Id(id) => row_place(id).ok_or_else(|| bad_id(id))?,
        WindowFrom::Fraction(fraction) => {
            RowPlace::File(Place::Offset(container.extent().at(*fraction)))
        }
        WindowFrom::Number(number) => RowPlace::File(Place::Number(*number)),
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
fn find(over: Over<'_>, mut search: Search, cancel: &Cancel) -> Result<Part, Error> {
    if search.left == 0 {
        return Ok(Part::empty(None, search));
    }
    search = among_new(over, search, cancel)?;
    let found = match rows_from(over, search, cancel) {
        Err(error) => {
            search = beside_gone(over, search, error)?;
            rows_from(over, search, cancel)?
        }
        found => found?,
    };
    match found {
        Some(found) => drawn(over, search, found, cancel),
        None => Ok(Part::empty(Some(WindowEnd::Pending), search)),
    }
}

/// Asks for rows. `None` when the index has to go on before anybody knows the record that is
/// named. Blocks.
fn rows_from(
    (container, laid): Over<'_>,
    search: Search,
    cancel: &Cancel,
) -> Result<Option<FoundRows>, Error> {
    let offset = match search.from {
        RowPlace::File(Place::Offset(offset) | Place::Record(offset)) => Some(offset),
        RowPlace::New(record::RecordId::Inserted { after, .. }) => after,
        RowPlace::File(Place::Number(_)) | RowPlace::New(_) => None,
    };
    if let Some(offset) = offset {
        // A running index goes on where the user looks.
        container.focus(offset);
    }
    let query = RowQuery {
        from: search.from,
        direction: search.direction,
        count: search.left,
        inclusive: search.inclusive,
    };
    rows_or_ahead(container, laid, &query, cancel)
}

/// [`rows`]. `None` when it starts at a record that the index has not reached. A container that a
/// change has taken away closes (design spec, section 10). Blocks.
pub(super) fn rows_or_ahead(
    container: &dyn Container,
    laid: &dyn Laid,
    query: &RowQuery,
    cancel: &Cancel,
) -> Result<Option<FoundRows>, Error> {
    if laid.is_gone(cancel)? {
        return Err(Error::ContainerGone);
    }
    let before = container.progress();
    // Next to a new record stands the one that it follows.
    let named = match query.from {
        RowPlace::File(Place::Record(offset)) => Some(offset),
        RowPlace::New(record::RecordId::Inserted { after, .. }) => after,
        RowPlace::File(_) | RowPlace::New(_) => None,
    };
    match (rows(container, laid, query, cancel), named) {
        (Err(error), Some(offset)) if is_ahead(&error, offset, before, container) => Ok(None),
        (found, _) => found.map(Some),
    }
}

/// Makes the texts of what was found for a window. Blocks.
fn drawn(
    (container, laid): Over<'_>,
    search: Search,
    found: FoundRows,
    cancel: &Cancel,
) -> Result<Part, Error> {
    // From the place that was asked for outwards: what has no room is left out
    // at the far end.
    let is_forward = search.direction == Direction::Forward;
    let count = found.rows.len();
    let mut records = Vec::with_capacity(count);
    let mut last = None;
    let mut bytes = 0;
    for at in 0..count {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let row = &found.rows[if is_forward { at } else { count - 1 - at }];
        let drawn = draw_row(container, laid, row, search.whole, cancel)?;
        let record = view_record(row, drawn);
        bytes += record.text.len() as u64;
        // The ways to what was changed can be as long as names are.
        if !record.changed.is_empty() {
            bytes += message_bytes(&record.changed) as u64;
        }
        if bytes > WINDOW_MAX_TEXT_BYTES && !records.is_empty() {
            break;
        }
        last = Some(place_of(row));
        records.push(record);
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
        from: last,
        fraction: None,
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
        Chunk, Chunks, Extent, Found, Progress, Query, Record, SyntaxError, Walk, Walked,
    };
    use bigjson_core::kind::ContainerKind;
    use bigjson_core::overlay::{Inserted, Look, Marks, Now, Untouched};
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
            let record = |at| Record {
                start: 2 * at + 1,
                number: RecordNumber::Exact(at + 1),
                key: None,
                text_start: 2 * at + 1,
                text_end: Some(2 * at + 2),
            };
            let (at, beside) = (start / 2, u64::from(!query.inclusive));
            let count = query.count as u64;
            let records = match query.direction {
                Direction::Forward => at + beside..self.items.min(at + beside + count),
                Direction::Backward => {
                    let end = (at + 1).saturating_sub(beside);
                    end.saturating_sub(count)..end
                }
            };
            Ok(Found {
                records: records.map(record).collect(),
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
            from: RowPlace::File(Place::Record(from)),
            fraction: None,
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
        let part = find(
            (&HalfRead { items: 2 }, &Untouched),
            search(0, 5),
            &Cancel::new(),
        );
        let part = part.expect("it reads");
        assert_eq!(numbers(&part), [Some(1), Some(2)]);
        assert_eq!((part.end, part.rest.left), (Some(WindowEnd::Pending), 3));

        // The index has moved to exactly the last record that was asked for.
        // Whether more follow is not known, but nothing more is to be sent.
        let part = find(
            (&HalfRead { items: 5 }, &Untouched),
            part.rest,
            &Cancel::new(),
        );
        let part = part.expect("it reads");
        assert_eq!(numbers(&part), [Some(3), Some(4), Some(5)]);
        assert_eq!(part.end, None);
    }

    #[test]
    fn a_record_ahead_of_the_index_is_waited_for() {
        let part = find(
            (&HalfRead { items: 2 }, &Untouched),
            search(9, 1),
            &Cancel::new(),
        );
        let part = part.expect("it is no error yet");
        assert_eq!(
            (numbers(&part), part.end),
            (vec![], Some(WindowEnd::Pending))
        );
        assert!(matches!(part.rest.from, RowPlace::File(Place::Record(9))) && part.rest.inclusive);
        // No index will ever reach a place behind the file.
        let behind = find(
            (&HalfRead { items: 2 }, &Untouched),
            search(99, 1),
            &Cancel::new(),
        );
        assert!(behind.is_err());
    }

    /// Only new records.
    struct New(Vec<Inserted>);

    impl Laid for New {
        fn is_empty(&self) -> bool {
            false
        }

        fn marks(&self, _: &Chunk, _: &Cancel) -> Result<Option<Arc<Marks>>, Error> {
            Ok(None)
        }

        fn now(&self, _: &Record, _: Look, _: &Cancel) -> Result<Option<Now>, Error> {
            Ok(None)
        }

        fn inserted(&self, _: &Cancel) -> Result<&[Inserted], Error> {
            Ok(&self.0)
        }

        fn deleted(&self) -> u64 {
            0
        }
    }

    /// A list is opened again, and the index has not come to the record that a new one follows.
    /// The new one is there all the same, and nothing goes on beside it.
    #[test]
    fn a_new_record_ahead_of_the_index_is_not_gone() {
        let new = |sequence| Inserted {
            id: record::RecordId::Inserted {
                after: Some(9),
                sequence,
            },
            after: Some(9),
            text: Arc::from(&b"0"[..]),
        };
        let laid = New(vec![new(3), new(2), new(1)]);
        for (direction, expected) in [
            (Direction::Forward, &["9+2", "9+1", "11"][..]),
            (Direction::Backward, &["7", "9", "9+3", "9+2"]),
        ] {
            let search = Search {
                from: RowPlace::New(laid.0[1].id),
                direction,
                ..search(0, expected.len())
            };
            let ahead = (&HalfRead { items: 2 } as &dyn Container, &laid as &dyn Laid);
            let part = find(ahead, search, &Cancel::new()).expect("it is no error yet");
            assert_eq!(part.end, Some(WindowEnd::Pending));
            assert!(matches!(
                start_of(ahead, search, &Cancel::new()),
                Ok(Start::Ahead)
            ));
            let there = (&HalfRead { items: 9 } as &dyn Container, &laid as &dyn Laid);
            let part = find(there, part.rest, &Cancel::new()).expect("it reads");
            let ids: Vec<&str> = part.records.iter().map(|one| &*one.id.0).collect();
            assert_eq!(ids, expected);
        }
    }
}
