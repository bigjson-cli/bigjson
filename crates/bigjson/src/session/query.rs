//! `query.analyze` and `export.preview`: what the export dialog asks while a query is
//! typed (design spec, section 11a).
//!
//! Both come with the key presses, and a text can be made to cost much. So a tab has one
//! of each at work at most, and a newer one ends the older ones.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Place, Record};
use bigjson_core::error::Error;
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::FileKind;
use bigjson_core::limits::{PREVIEW_OUTPUTS_MAX, PREVIEW_RECORDS_MAX, PREVIEW_TEXT_MAX_BYTES};
use bigjson_core::overlay::{Laid, Mark};
use bigjson_core::pass::Candidate;
use bigjson_core::query::{self, Analysis};
use bigjson_core::record::RecordNumber;
use bigjson_core::rows::{FoundRows, Row, RowOf, RowPlace, RowQuery, RowSearch, RowsInOrder};
use bigjson_core::save::{
    AsIs, First, Made, Maker, Matching, Preview, first_of_rows, first_outputs,
};
use bigjson_core::source::ReadAt;
use bigjson_core::span::Span;
use bigjson_core::table::{Form, Format, Frame, Missing};
use futures_util::FutureExt;
use tokio::time::{Instant, sleep_until};

use super::analyze::{completions, tokens, track, until_replaced};
use super::export::taken_of;
use super::requests::Context;
use super::tab::{Call, Holder, Kind as Doing, Tab};
use super::windows::rows_or_ahead;
use crate::export::{Plan, Settings, Taken, moved};
use crate::failure::Failure;
use crate::files::{Files, lock};
use crate::prefs::check_query_length;
use crate::protocol::{
    ExportFormat, ExportPreview, ExportPreviewAnswer, FilterError, MissingValue, PreviewEnd,
    QueryAnalyze, QueryAnalyzeAnswer,
};
use crate::server::testing::Clock;
use crate::server::work::{Kind, Typed, Work};

// --------------------------------------------------------------- query.analyze

pub(super) async fn analyze(context: &Context, request: QueryAnalyze) -> Result<(), Failure> {
    let app = &context.app;
    work_off(&app.files, &app.work, &context.tab, &context.call, request).await
}

async fn work_off(
    files: &Files,
    work: &Work,
    tab: &Tab,
    call: &Call,
    request: QueryAnalyze,
) -> Result<(), Failure> {
    let typed = work.typed(tab.id, Kind::Query, call.id());
    let answer = async {
        let answer = analysed(files, work, &typed, call, request).await?;
        // It can take many megabytes, and a tab may read nothing.
        let _turn = tab.turn(Doing::Record).await;
        tab.answer(call, &answer);
        Ok(())
    };
    until_replaced(&typed, call, answer).await
}

async fn analysed(
    files: &Files,
    work: &Work,
    typed: &Typed,
    call: &Call,
    request: QueryAnalyze,
) -> Result<QueryAnalyzeAnswer, Failure> {
    let track = track(files, work, call, request.file, &request.container).await?;
    if let Err(failure) = check_query_length(&request.text) {
        // Nobody looks at it, and it needs no thread.
        return Ok(QueryAnalyzeAnswer {
            tokens: Vec::new(),
            error: Some(FilterError {
                start: 0,
                end: 0,
                message: failure.message().to_owned(),
            }),
            completions: Vec::new(),
            columns: None,
            whole: false,
        });
    }
    let files = files.clone();
    typed
        .run(move || {
            let profile = files.latest_profile(&track);
            let cursor = usize::try_from(request.cursor).unwrap_or(usize::MAX);
            let is_table = matches!(request.format, Some(ExportFormat::Csv | ExportFormat::Tsv));
            let (text, kind) = (&request.text, track.kind());
            converted(query::analyze(
                text,
                cursor,
                kind,
                is_table,
                profile.as_deref(),
            ))
        })
        .await
}

fn converted(analysis: Analysis) -> QueryAnalyzeAnswer {
    QueryAnalyzeAnswer {
        tokens: tokens(&analysis.tokens),
        error: analysis.error.map(|error| {
            let (start, end) = error.span.map_or((0, 0), |span| (span.start, span.end));
            FilterError {
                start: start as u64,
                end: end as u64,
                message: error.message.into(),
            }
        }),
        completions: completions(analysis.completions),
        columns: analysis.columns,
        whole: analysis.whole,
    }
}

// -------------------------------------------------------------- export.preview

/// A preview answers after this time with what is there. It counts from the request on.
const TIME_MAX: Duration = Duration::from_secs(2);

/// Most records that are looked for at once. Most previews need no more than
/// [`PREVIEW_OUTPUTS_MAX`].
const RECORDS_AT_ONCE: usize = 32;

/// How often a preview that waits for a match, or for the index, looks again.
pub(super) const LOOK_INTERVAL: Duration = Duration::from_millis(5);

pub(super) async fn preview(context: &Context, request: ExportPreview) -> Result<(), Failure> {
    let app = &context.app;
    let time = Time::start(app.hooks.clock.clone());
    let typed = app
        .work
        .typed(context.tab.id, Kind::Preview, context.call.id());
    let answer = async {
        let answer = previewed(context, &typed, &time, request).await?;
        context.answer(&answer);
        Ok(())
    };
    until_replaced(&typed, &context.call, answer).await
}

async fn previewed(
    context: &Context,
    typed: &Typed,
    time: &Time,
    request: ExportPreview,
) -> Result<ExportPreviewAnswer, Failure> {
    let app = &context.app;
    let files = &app.files;
    let settings = Settings {
        format: request.format,
        query: request.query,
        missing: request.missing.unwrap_or(MissingValue::Omit),
        guard: request.guard.unwrap_or(true),
        // The mark cannot be seen.
        excel: false,
    };
    let view = {
        let hub = files.hub();
        let view = hub.view(&context.tab, request.view)?;
        context.call.end_with(Holder::View(view.id));
        view
    };
    check_query_length(settings.query.as_deref().unwrap_or_default())?;

    let ready = async {
        // The columns are those of the moment of the rows.
        let (taken, profile) = if settings.needs_fields() {
            settings.missing()?;
            let taken = taken_of(app, Arc::clone(&view), &context.call.cancel).await?;
            files.start_track(taken.track());
            let profile = files.profile_at(&view.track, taken.moment(), false);
            let profile = profile.await?;
            (Some(taken), Some(profile))
        } else {
            (None, None)
        };
        // Before the query is compiled: that can take much memory, and there can be many
        // tabs. The place goes with it, also when nobody waits for the two any more.
        let place = Work::place(&app.work.previews).await;
        let (plan, place) = if settings.is_made() {
            let read = move || (settings.plan(profile.as_deref()), place);
            typed.run(read).await?
        } else {
            (settings.plan(None), place)
        };
        Ok::<_, Failure>((taken, plan?, typed.turn().await, place))
    };
    let ready = tokio::select! {
        biased;
        () = time.is_over() => return Ok(nothing_yet()),
        ready = ready => ready,
    };
    // Asked again: others end at the same moment, and what came of their places is late.
    if time.is_over().now_or_never().is_some() {
        return Ok(nothing_yet());
    }
    let (taken, plan, turn, place) = ready?;

    let file = Arc::clone(&view.file);
    // The view may end. Then this request does too.
    let taken = match taken {
        Some(taken) => taken,
        None => tokio::select! {
            biased;
            taken = taken_of(app, view, &context.call.cancel) => taken?,
            () = time.is_over() => return Ok(nothing_yet()),
        },
    };
    files.start_track(taken.track());
    let is_gone = Gone::default();
    let kept = Arc::new(Kept::default());
    let look = Look::new(files, taken, plan, &is_gone.0, &kept);
    let frame = Arc::clone(&look.frame);
    // Whoever has a place for a preview finds one here.
    let read = Arc::clone(&file);
    let work = app.work.run(&app.work.looks, move || {
        // The next preview of the tab waits until this thread is free.
        let _held = (turn, place);
        let answer = look.run()?;
        // There would be no export of it either.
        if read.is_as_it_was_read() == Some(false) {
            return Err(Error::Changed.into());
        }
        Ok(answer)
    });
    tokio::select! {
        biased;
        answer = work => {
            let answer = answer?;
            context.note_change(&file, &answer);
            answer
        }
        // Nobody waits for the thread: it can have a record that costs much, or a drive that
        // hangs. It ends as soon as it hears that this is over.
        () = time.is_over() => kept.answer(&frame),
    }
}

/// The time was up before the first record was looked at.
fn nothing_yet() -> ExportPreviewAnswer {
    ExportPreviewAnswer {
        text: String::new(),
        outputs: 0,
        looked: 0,
        skipped: 0,
        failed: 0,
        end: PreviewEnd::Time,
    }
}

/// The time of a preview.
pub(super) struct Time {
    clock: Option<Clock>,
    /// By the clock of a test.
    end_by_clock: Duration,
    end: Instant,
}

impl Time {
    pub(super) fn start(clock: Option<Clock>) -> Self {
        Self {
            end_by_clock: clock.as_ref().map_or(Duration::ZERO, Clock::now) + TIME_MAX,
            end: Instant::now() + TIME_MAX,
            clock,
        }
    }

    pub(super) async fn is_over(&self) {
        match &self.clock {
            Some(clock) => clock.until(self.end_by_clock).await,
            None => sleep_until(self.end).await,
        }
    }
}

/// Tells the thread of a preview, when it is dropped, that nobody wants its answer any
/// more: there is one, or the request has ended.
#[derive(Default)]
pub(super) struct Gone(pub(super) Cancel);

impl Drop for Gone {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

/// A preview that has its turn.
struct Look {
    beginning: Beginning,
    maker: Arc<dyn Maker>,
    frame: Arc<Frame>,
    is_gone: Cancel,
    kept: Arc<Kept>,
}

impl Look {
    fn new(files: &Files, taken: Taken, plan: Plan, is_gone: &Cancel, kept: &Arc<Kept>) -> Self {
        let (maker, frame): (Arc<dyn Maker>, _) = match plan {
            Plan::Made { maker, frame } => (maker, frame),
            Plan::AsTheyAre(kind) => {
                let format = match kind {
                    FileKind::Jsonl => Format::Jsonl,
                    FileKind::Json => Format::Json,
                };
                let form = Form::new(format, Missing::Omit, Vec::new());
                (Arc::new(AsIs(kind)), form.frame())
            }
        };
        let beginning = Beginning {
            files: files.clone(),
            source: Source::NotYet,
            taken,
            found: VecDeque::new(),
            is_last: false,
            needs_number: maker.needs_number(),
            given: 0,
            last: 0,
            end: None,
            failure: None,
        };
        Self {
            beginning,
            maker,
            frame: Arc::new(frame),
            is_gone: is_gone.clone(),
            kept: Arc::clone(kept),
        }
    }

    /// Blocks.
    fn run(self) -> Result<ExportPreviewAnswer, Failure> {
        let Self {
            mut beginning,
            maker,
            frame,
            is_gone,
            kept,
        } = self;
        let track = Arc::clone(beginning.taken.track());
        let laid = Arc::clone(beginning.taken.laid());
        let maker = Keeping {
            maker: &*maker,
            kept: &kept,
            begun: beginning.files.hooks().previewed.clone(),
        };
        let rows = &mut beginning;
        let made = first_of_rows(&*track, &*laid, rows, &maker, &frame, MOST, &is_gone);
        let counted = made.and_then(|preview| {
            // It wanted no more when there is no other reason.
            let end = beginning.end.unwrap_or(PreviewEnd::Limit);
            let until = (end != PreviewEnd::All).then_some(beginning.last);
            let untested = beginning.taken.untested_before(until, &is_gone)?;
            Ok((preview, end, untested))
        });
        let (preview, end, untested) = counted.map_err(|error| {
            let of_index = beginning.failure.take();
            of_index.unwrap_or_else(|| beginning.taken.failure_of(error))
        })?;
        let answer = answer_of(preview, &frame, end);
        Ok(ExportPreviewAnswer {
            // As an export counts them. They are no records of the view, so they are not
            // among those that were looked at.
            failed: answer.failed + untested,
            ..answer
        })
    }
}

/// How much a preview shows. Its records are counted by [`Beginning`], which knows why it
/// ends.
const MOST: First = First {
    records: u64::MAX,
    outputs: PREVIEW_OUTPUTS_MAX,
    bytes: PREVIEW_TEXT_MAX_BYTES,
};

fn answer_of(preview: Preview, frame: &Frame, end: PreviewEnd) -> ExportPreviewAnswer {
    let is_empty_file = preview.is_all && preview.outputs == 0;
    let text = if is_empty_file && end != PreviewEnd::All && frame.head != frame.empty {
        // Something can follow, so this is not the whole file.
        String::from_utf8_lossy(&frame.head).into_owned()
    } else {
        preview.text
    };
    ExportPreviewAnswer {
        text,
        outputs: preview.outputs,
        looked: preview.looked,
        skipped: preview.skipped,
        failed: preview.failed,
        end,
    }
}

/// What the thread of a preview has finished, for the moment when the time is up.
#[derive(Default)]
struct Kept(Mutex<VecDeque<(Made, Vec<u8>)>>);

/// More bytes of the outputs of a record are never shown, whatever stands before them.
const KEPT_BYTES: usize = PREVIEW_TEXT_MAX_BYTES as usize + 16;

impl Kept {
    fn add(&self, made: Made, out: &[u8]) {
        let out = out[..out.len().min(KEPT_BYTES)].to_vec();
        lock(&self.0).push_back((made, out));
    }

    /// The preview that these records give. The same code puts it together, from a record
    /// for each that is not looked at.
    fn answer(&self, frame: &Frame) -> Result<ExportPreviewAnswer, Failure> {
        let kept = std::mem::take(&mut *lock(&self.0));
        let looked = kept.len();
        let nothing = Lines::new(Arc::new(b"1\n".to_vec()), 0, None);
        let record = Record {
            start: 0,
            number: RecordNumber::Exact(1),
            key: None,
            text_start: 0,
            text_end: Some(1),
        };
        let mut records = Once((looked > 0).then(|| vec![record; looked]));
        let again = Self(Mutex::new(kept));
        let cancel = Cancel::new();
        let preview = first_outputs(&nothing, &mut records, &again, frame, MOST, &cancel)?;
        // Also when no more would be shown: its thread knows all numbers, and was not ready.
        Ok(answer_of(preview, frame, PreviewEnd::Time))
    }
}

/// Gives what was kept, one after the other.
impl Maker for Kept {
    fn needs_number(&self) -> bool {
        false
    }

    fn make(
        &self,
        _record: &Candidate<'_>,
        out: &mut Vec<u8>,
        _cancel: &Cancel,
    ) -> Result<Made, Error> {
        let (made, bytes) = lock(&self.0).pop_front().ok_or(Error::Fault)?;
        out.extend(bytes);
        Ok(made)
    }
}

struct Once(Option<Vec<Record>>);

impl Matching for Once {
    fn next(&mut self, _cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        Ok(self.0.take())
    }
}

/// A maker that keeps what it has made.
struct Keeping<'a> {
    maker: &'a dyn Maker,
    kept: &'a Kept,
    /// Where a test counts the records.
    begun: Option<Arc<AtomicUsize>>,
}

impl Keeping<'_> {
    fn keep(
        &self,
        out: &mut Vec<u8>,
        make: impl FnOnce(&mut Vec<u8>) -> Result<Made, Error>,
    ) -> Result<Made, Error> {
        if let Some(begun) = &self.begun {
            begun.fetch_add(1, Ordering::SeqCst);
        }
        let before = out.len();
        let made = make(out)?;
        self.kept.add(made, &out[before..]);
        Ok(made)
    }
}

impl Maker for Keeping<'_> {
    fn needs_number(&self) -> bool {
        self.maker.needs_number()
    }

    fn make(
        &self,
        record: &Candidate<'_>,
        out: &mut Vec<u8>,
        cancel: &Cancel,
    ) -> Result<Made, Error> {
        self.keep(out, |out| self.maker.make(record, out, cancel))
    }

    fn make_beginning(
        &self,
        record: &Candidate<'_>,
        text: (&dyn ReadAt, Span),
        most: u64,
        out: &mut Vec<u8>,
        cancel: &Cancel,
    ) -> Result<Made, Error> {
        self.keep(out, |out| {
            self.maker.make_beginning(record, text, most, out, cancel)
        })
    }
}

/// Where the records of a preview come from.
enum Source {
    /// Nobody has asked for one.
    NotYet,
    Every {
        from: RowPlace,
        inclusive: bool,
    },
    Matching(Box<RowSearch>),
}

/// The first records of a view, one after the other.
struct Beginning {
    files: Files,
    /// Dropped after what is asked of its pass.
    source: Source,
    taken: Taken,
    found: VecDeque<Row>,
    /// Nothing follows behind `found`.
    is_last: bool,
    needs_number: bool,
    /// How many it has handed out.
    given: u64,
    /// Where the last one of them starts that is in the file.
    last: u64,
    /// Why it has no more.
    end: Option<PreviewEnd>,
    /// Why the index has ended early, if that is the reason of an error.
    failure: Option<Failure>,
}

impl RowsInOrder for Beginning {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Row>>, Error> {
        loop {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if let Some(row) = self.found.front() {
                // It is only asked whether there is one more.
                if self.given >= PREVIEW_RECORDS_MAX {
                    self.end = Some(PreviewEnd::Limit);
                    return Ok(None);
                }
                if let Some(row) = self.finished(row, cancel)? {
                    self.found.pop_front();
                    self.given += 1;
                    if let RowOf::File(record) = &row.of {
                        self.last = record.start;
                    }
                    if let Some(gate) = &self.files.hooks().preview_gate {
                        // As a drive that hangs: nothing stops that.
                        gate.wait(&Cancel::new());
                    }
                    return Ok(Some(vec![row]));
                }
            } else if self.is_last {
                self.end = Some(PreviewEnd::All);
                return Ok(None);
            } else if self.look(cancel)? {
                continue;
            }
            if let Some(failure) = self.files.index_failure(self.taken.track()) {
                self.failure = Some(failure);
                return Err(Error::Changed);
            }
            std::thread::sleep(LOOK_INTERVAL);
        }
    }
}

impl Beginning {
    /// Looks for the next records. Returns whether anything is new.
    fn look(&mut self, cancel: &Cancel) -> Result<bool, Error> {
        if let Source::NotYet = self.source {
            // Here, and not before: it can test the new records, which takes this thread.
            self.source = match self.taken.search(cancel)? {
                Some(search) => Source::Matching(Box::new(search)),
                None => Source::Every {
                    from: RowPlace::File(Place::Offset(self.taken.track().extent().span.start)),
                    inclusive: true,
                },
            };
        }
        let found = match &mut self.source {
            Source::NotYet => None,
            Source::Matching(search) => Some(search.next(RECORDS_AT_ONCE, cancel)?),
            Source::Every { from, inclusive } => {
                let of = (&**self.taken.track() as _, &**self.taken.laid());
                let found = known(of, (*from, *inclusive), RECORDS_AT_ONCE, cancel)?;
                if let Some(last) = found.as_ref().and_then(|found| found.rows.last()) {
                    (*from, *inclusive) = (place_of(last), false);
                }
                found
            }
        };
        let Some(FoundRows { rows, end }) = found else {
            return Ok(false);
        };
        self.is_last = end == End::End;
        let is_new = !rows.is_empty();
        // An export has nothing to do with the others.
        let counts = |row: &Row| !row.is_kept && row.mark != Some(Mark::Deleted);
        self.found.extend(rows.into_iter().filter(counts));
        Ok(self.is_last || is_new)
    }

    /// The record with all that has to be known of it: its end, and its number if the
    /// query reads that. `None` when the index has to go on first.
    fn finished(&self, row: &Row, cancel: &Cancel) -> Result<Option<Row>, Error> {
        let is_finished = |row: &Row| match &row.of {
            RowOf::File(record) => {
                record.text_end.is_some() && (!self.needs_number || record.number.exact().is_some())
            }
            RowOf::New(_) => true,
        };
        if is_finished(row) {
            return Ok(Some(row.clone()));
        }
        let of = (&**self.taken.track() as _, &**self.taken.laid());
        let found = known(of, (place_of(row), true), 1, cancel)?;
        Ok(found.and_then(|found| found.rows.into_iter().find(is_finished)))
    }
}

/// Where a row stands.
fn place_of(row: &Row) -> RowPlace {
    match &row.of {
        RowOf::File(record) => RowPlace::File(Place::Record(record.start)),
        RowOf::New(new) => RowPlace::New(new.id),
    }
}

/// Asks for records from one on that was there. `None` when the index has to go on first: one
/// from the cache was thrown away, and the new one has not come so far.
pub(super) fn known(
    (container, laid): (&dyn Container, &dyn Laid),
    (from, inclusive): (RowPlace, bool),
    count: usize,
    cancel: &Cancel,
) -> Result<Option<FoundRows>, Error> {
    let query = RowQuery {
        from,
        direction: Direction::Forward,
        count,
        inclusive,
    };
    rows_or_ahead(container, laid, &query, cancel).map_err(moved)
}

#[cfg(test)]
mod tests {
    use std::pin::pin;

    use bigjson_core::doc::Containers;
    use bigjson_core::kind::ContainerKind;
    use bigjson_core::limits::{MESSAGE_MAX_BYTES, QUERY_MAX_BYTES};
    use bigjson_core::overlay::Untouched;
    use bigjson_core::path::{FieldPath, FieldStep};
    use bigjson_core::profile::{Field, Profile, SeenType};

    use tokio::time::timeout;

    use super::super::analyze;
    use bigjson_text::Text;

    use super::*;
    use crate::browse::Access;
    use crate::folders::Folders;
    use crate::protocol::{Analyze, ContainerPath, ErrorCode, FileId};
    use crate::server::testing::{Hooks, runtime};
    use crate::session::tab::Stops;

    const PATIENCE: Duration = Duration::from_secs(20);

    /// A document whose index from the cache was thrown away knows its records again only when
    /// the new one has come there. In a file of lines such a record is gone.
    #[test]
    fn a_record_that_is_gone_or_not_there_yet() {
        let ask = |container: &dyn Container| {
            let from = RowPlace::File(Place::Record(2));
            known((container, &Untouched), (from, true), 1, &Cancel::new())
        };
        let text = b"[ 1, 2]".to_vec();
        let source: Arc<dyn ReadAt> = Arc::new(text.clone());
        let document = Containers::new().document(source, 0).expect("it opens");
        assert!(matches!(ask(&*document), Ok(None)));
        document.index(&Cancel::new()).expect("it is JSON");
        let found = ask(&*document).expect("it is there").expect("it is known");
        assert_eq!(found.rows.len(), 1);
        let lines = Lines::new(Arc::new(text), 0, None);
        assert!(matches!(ask(&lines), Err(Error::Changed)));
    }

    /// What is cut before it is kept cannot be seen.
    #[test]
    fn long_outputs_are_kept_in_part() {
        let form = |format| Form::new(format, Missing::Omit, Vec::new()).frame();
        for (format, lead, end) in [(Format::Jsonl, "", "\n"), (Format::Json, ",\n", "")] {
            for before in 0..3 {
                let small = format!("{lead}{}{end}", "1".repeat(before + 1));
                let long = format!("{lead}\"{}\"{end}", "é".repeat(200_000));
                let (kept, whole) = (Kept::default(), Kept::default());
                for out in [&small, &long] {
                    kept.add(Made::Outputs(1), out.as_bytes());
                    let out = out.clone().into_bytes();
                    lock(&whole.0).push_back((Made::Outputs(1), out));
                }
                let bytes: usize = lock(&kept.0).iter().map(|(_, out)| out.len()).sum();
                assert!(bytes < 2 * PREVIEW_TEXT_MAX_BYTES as usize, "{bytes}");
                let frame = form(format);
                let answer = kept.answer(&frame).expect("a preview");
                assert!(answer.text.ends_with("é…"), "{format:?} {before}");
                assert_eq!((answer.outputs, answer.looked), (2, 2));
                assert_eq!(answer, whole.answer(&frame).expect("a preview"));
            }
        }
    }

    /// Neither the tokens, nor the offers, nor the columns can take more than a message may.
    #[test]
    fn a_long_analysis_is_cut() {
        let long = usize::try_from(QUERY_MAX_BYTES).expect("it fits");
        let analysed = |text: &str, profile: Option<&Profile>| {
            let answer = query::analyze(text, 0, ContainerKind::List, true, profile);
            let answer = converted(answer);
            let bytes = serde_json::to_vec(&answer).expect("JSON").len() as u64;
            assert!(bytes < MESSAGE_MAX_BYTES, "{bytes}");
            answer
        };
        let answer = analysed(&"(".repeat(long), None);
        assert_eq!(answer.tokens.len(), 100_000);
        assert!(answer.error.is_some());

        let field = |number: usize| Field {
            path: FieldPath(vec![FieldStep::Key(format!(
                "{number}{}",
                "\u{1}".repeat(40_000)
            ))]),
            presence: 1.0,
            types: vec![(SeenType::Null, 1.0)],
            values: Vec::new(),
            numbers: None,
            format: None,
        };
        let profile = Profile {
            fields: (0..100).map(field).collect(),
            ..Profile::default()
        };
        let text = "$.map(r => r.)";
        let answer = query::analyze(text, 13, ContainerKind::List, true, Some(&profile));
        assert!(answer.completions.len() > 30);
        let answer = converted(answer);
        assert!((1..30).contains(&answer.completions.len()));

        // Names of columns up to their limit, of characters that need the most in JSON.
        let outer = "\\u0001".repeat(500);
        let members: Vec<_> = (0..8_000).map(|n| format!("a{n}:1")).collect();
        let text = format!("$.map(r => ({{\"{outer}\": {{{}}}}}))", members.join(","));
        let answer = analysed(&text, None);
        assert_eq!(answer.columns.expect("columns").len(), 8_000);
    }

    /// An open file with one line and a tab, without a server.
    struct Opened {
        files: Files,
        work: Work,
        tab: Tab,
        file: FileId,
        _folder: tempfile::TempDir,
    }

    impl Opened {
        /// Inside a runtime.
        fn new() -> Self {
            let folder = tempfile::tempdir().expect("a temporary folder");
            let path = folder.path().join("a.jsonl");
            std::fs::write(&path, "1\n").expect("it is written");
            let folders = Folders::under(&folder.path().join("data"), folder.path());
            let access = Access::new(&[], &folders).expect("no roots");
            let hooks = Hooks {
                no_watcher: true,
                ..Hooks::default()
            };
            let work = Work::new();
            let files = Files::new(folders, access, false, work.clone(), hooks);
            let file = files.open(&path, None).expect("it opens").id();
            Self {
                files,
                work,
                tab: Tab::new(1),
                file,
                _folder: folder,
            }
        }

        async fn analyze(&self, id: u64, text: String) -> Result<(), Failure> {
            let call = self.tab.begin(id, Stops::Never).expect("there is room");
            let request = QueryAnalyze {
                file: self.file,
                container: ContainerPath(Vec::new()),
                text,
                cursor: 0,
                format: None,
            };
            work_off(&self.files, &self.work, &self.tab, &call, request).await
        }

        /// Takes the places of all threads that read texts.
        async fn no_reader(&self) -> tokio::sync::SemaphorePermit<'_> {
            let all = self.work.conditions.available_permits();
            let all = self.work.conditions.acquire_many(all as u32).await;
            all.expect("nobody closes it")
        }

        async fn message(&self) -> String {
            let message = timeout(PATIENCE, self.tab.next()).await;
            let message = message.expect("no message came");
            message.expect("the tab is open").to_string()
        }
    }

    impl Drop for Opened {
        fn drop(&mut self) {
            self.files.stop();
        }
    }

    #[test]
    fn a_text_that_is_too_long_takes_no_place() {
        runtime().expect("a runtime").block_on(async {
            let opened = Opened::new();
            let _held = opened.no_reader().await;
            let long = " ".repeat(QUERY_MAX_BYTES as usize + 1);
            let done = timeout(PATIENCE, opened.analyze(1, long)).await;
            assert_eq!(done.expect("it waits for a place"), Ok(()));
            let message = opened.message().await;
            assert!(message.contains("This query is too long"), "{message}");
        });
    }

    /// Both wait for a thread at the same time, and neither ends the other one. A newer
    /// query ends the older one.
    #[test]
    fn a_query_and_a_filter_are_typed_apart() {
        runtime().expect("a runtime").block_on(async {
            let opened = Opened::new();
            let held = opened.no_reader().await;
            let call = opened.tab.begin(1, Stops::Never).expect("there is room");
            let request = Analyze {
                more: Vec::new(),
                tree: false,
                file: opened.file,
                container: ContainerPath(Vec::new()),
                text: "a".to_owned(),
                cursor: 0,
            };
            let (files, work, tab) = (&opened.files, &opened.work, &opened.tab);
            let filter = analyze::work_off(files, work, tab, &call, request);
            let older = opened.analyze(2, "$".to_owned());
            let newer = opened.analyze(3, "$".to_owned());
            let (mut filter, mut older, mut newer) = (pin!(filter), pin!(older), pin!(newer));
            assert!((&mut filter).now_or_never().is_none());
            assert!((&mut older).now_or_never().is_none());
            assert!((&mut newer).now_or_never().is_none());
            assert!((&mut filter).now_or_never().is_none());
            let ended = older.now_or_never().expect("it is replaced");
            assert_eq!(ended, Err(Error::Cancelled.into()));
            drop(held);
            let both = timeout(PATIENCE, async { (filter.await, newer.await) }).await;
            assert_eq!(both.expect("in time"), (Ok(()), Ok(())));
        });
    }

    /// A tab that has not read its answers gets no other long one.
    #[test]
    fn an_analysis_waits_for_room_in_the_tab() {
        runtime().expect("a runtime").block_on(async {
            let opened = Opened::new();
            let filler = Failure::said(ErrorCode::Internal, Text::data("x".repeat(8 << 20)));
            opened.tab.push_failure(None, &filler);
            let mut analysis = pin!(opened.analyze(1, "$".to_owned()));
            assert!((&mut analysis).now_or_never().is_none());
            // Its thread has worked, and so there is an answer, when both threads have come
            // to later jobs.
            let both = Arc::new(std::sync::Barrier::new(2));
            let later = || {
                let both = Arc::clone(&both);
                opened.work.read(move || {
                    both.wait();
                })
            };
            let ended = timeout(PATIENCE, async { tokio::join!(later(), later()) }).await;
            assert_eq!(ended.expect("in time"), (Ok(()), Ok(())));
            assert!((&mut analysis).now_or_never().is_none());
            assert!(opened.tab.load().unsent_bytes < (8 << 20) + 1_000);
            let bytes = opened.message().await.len();
            opened.tab.sent(bytes);
            let done = timeout(PATIENCE, analysis).await;
            assert_eq!(done.expect("there is room"), Ok(()));
        });
    }
}
