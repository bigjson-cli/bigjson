//! `query.analyze` and `export.preview`: what the export dialog asks while a query is
//! typed (design spec, section 11a).
//!
//! Both come with the key presses, and a text can be made to cost much. So a tab has one
//! of each at work at most, and a newer one ends the older ones.

use std::collections::VecDeque;
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Found, Place, Query, Record};
use bigjson_core::error::{Error, ErrorCode as CoreCode};
use bigjson_core::limits::{PREVIEW_OUTPUTS_MAX, PREVIEW_RECORDS_MAX, PREVIEW_TEXT_MAX_BYTES};
use bigjson_core::pass::{Candidate, Filtered, Search};
use bigjson_core::query::{self, Analysis};
use bigjson_core::save::{AsIs, First, Made, Maker, Matching, first_outputs};
use bigjson_core::table::{Form, Format, Frame, Missing};
use tokio::time::{Instant, sleep_until};

use super::analyze::{completions, tokens, track, until_replaced};
use super::filter::Held;
use super::requests::Context;
use super::tab::{Call, Holder, Kind as Doing, Tab};
use crate::export::{Plan, Settings};
use crate::failure::Failure;
use crate::files::{Files, Track, View};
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
                message: failure.message,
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
                message: error.message,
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
const LOOK_INTERVAL: Duration = Duration::from_millis(5);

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
        let profile = if settings.needs_fields() {
            settings.missing()?;
            Some(files.some_profile(&view.track).await?)
        } else {
            None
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
        Ok::<_, Failure>((plan?, typed.turn().await, place))
    };
    let (plan, turn, place) = tokio::select! {
        biased;
        ready = ready => ready?,
        () = time.is_over() => return Ok(nothing_yet()),
    };

    let signals = Signals::default();
    let (file, track) = (Arc::clone(&view.file), Arc::clone(&view.track));
    let look = Look::new(files, &view, plan, &signals)?;
    files.start_track(&track);
    // The view may end. Then this request does too.
    drop(view);
    // Whoever has a place for a preview finds one here.
    let work = app.work.run(&app.work.looks, move || {
        // The next preview of the tab waits until this thread is free.
        let _kept = (turn, place);
        look.run()
    });
    let mut work = pin!(work);
    let answer = tokio::select! {
        biased;
        answer = &mut work => answer?,
        () = time.is_over() => {
            signals.is_over.cancel();
            work.await?
        }
    };
    context.note_change(&file, &answer);
    answer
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
struct Time {
    clock: Option<Clock>,
    /// By the clock of a test.
    end_by_clock: Duration,
    end: Instant,
}

impl Time {
    fn start(clock: Option<Clock>) -> Self {
        Self {
            end_by_clock: clock.as_ref().map_or(Duration::ZERO, Clock::now) + TIME_MAX,
            end: Instant::now() + TIME_MAX,
            clock,
        }
    }

    async fn is_over(&self) {
        match &self.clock {
            Some(clock) => clock.until(self.end_by_clock).await,
            None => sleep_until(self.end).await,
        }
    }
}

/// How the thread of a preview hears that it is to end. Whoever drops them wants no answer
/// any more.
#[derive(Default)]
struct Signals {
    /// Also when the time is up: what is there is the answer.
    is_over: Cancel,
    is_gone: Cancel,
}

impl Drop for Signals {
    fn drop(&mut self) {
        self.is_gone.cancel();
        self.is_over.cancel();
    }
}

/// A preview that has its turn.
struct Look {
    beginning: Beginning,
    maker: Arc<dyn Maker>,
    frame: Frame,
    is_gone: Cancel,
    /// Of the pass of the filter, if there is one: see [`Track::failure_of_pass`].
    failures_before: Option<u64>,
}

impl Look {
    /// The caller then starts the index of the container.
    fn new(files: &Files, view: &View, plan: Plan, signals: &Signals) -> Result<Self, Failure> {
        let failures_before = view.track.index_failures();
        let (maker, frame): (Arc<dyn Maker>, _) = match plan {
            Plan::Made { maker, frame } => (maker, frame),
            Plan::AsTheyAre(kind) => {
                let format = match kind {
                    bigjson_core::kind::FileKind::Jsonl => Format::Jsonl,
                    bigjson_core::kind::FileKind::Json => Format::Json,
                };
                let form = Form::new(format, Missing::Omit, Vec::new());
                (Arc::new(AsIs(kind)), form.frame())
            }
        };
        let source = match &view.filter {
            Some(filter) => {
                // Of a pass of its own, as an export has it: that of the view can have failed.
                let (held, _) = filter.again(files, &view.track)?;
                let search = held.pass.search(0, Direction::Forward, true);
                Source::Matching {
                    search,
                    _held: held,
                }
            }
            None => Source::Every {
                from: Place::Offset(view.track.extent().span.start),
                inclusive: true,
            },
        };
        let beginning = Beginning {
            files: files.clone(),
            track: Arc::clone(&view.track),
            source,
            found: VecDeque::new(),
            is_last: false,
            needs_number: maker.needs_number(),
            given: 0,
            is_over: signals.is_over.clone(),
            end: None,
            failure: None,
        };
        Ok(Self {
            beginning,
            maker,
            frame,
            is_gone: signals.is_gone.clone(),
            failures_before: view.filter.is_some().then_some(failures_before),
        })
    }

    /// Blocks.
    fn run(self) -> Result<ExportPreviewAnswer, Failure> {
        let Self {
            mut beginning,
            maker,
            frame,
            is_gone,
            failures_before,
        } = self;
        let track = Arc::clone(&beginning.track);
        let maker = InTime {
            maker: &*maker,
            is_over: beginning.is_over.clone(),
            is_cut: AtomicBool::new(false),
            begun: beginning.files.hooks().previewed.clone(),
        };
        let most = First {
            // `beginning` ends before that, and knows why.
            records: u64::MAX,
            outputs: PREVIEW_OUTPUTS_MAX,
            bytes: PREVIEW_TEXT_MAX_BYTES,
        };
        let made = first_outputs(&*track, &mut beginning, &maker, &frame, most, &is_gone);
        let preview = made.map_err(|error| {
            let of_index = beginning.failure.take();
            of_index.unwrap_or_else(|| match failures_before {
                Some(before) => track.failure_of_pass(error, before),
                None => error.into(),
            })
        })?;
        let is_cut = maker.is_cut.load(Ordering::Acquire);
        let end = match beginning.end {
            _ if is_cut => PreviewEnd::Time,
            Some(end) => end,
            // It wanted no more.
            None => PreviewEnd::Limit,
        };
        let is_empty_file = preview.is_all && preview.outputs == 0;
        let text = if is_empty_file && end != PreviewEnd::All && frame.head != frame.empty {
            // Something can follow, so this is not the whole file.
            String::from_utf8_lossy(&frame.head).into_owned()
        } else {
            preview.text
        };
        Ok(ExportPreviewAnswer {
            text,
            outputs: preview.outputs,
            looked: preview.looked - u64::from(is_cut),
            skipped: preview.skipped,
            failed: preview.failed,
            end,
        })
    }
}

/// A maker that is stopped when the time is up, whatever one record costs. The preview has
/// what was made before then.
struct InTime<'a> {
    maker: &'a dyn Maker,
    is_over: Cancel,
    /// The last record was not finished.
    is_cut: AtomicBool,
    /// Where a test counts the records.
    begun: Option<Arc<AtomicUsize>>,
}

impl Maker for InTime<'_> {
    fn needs_number(&self) -> bool {
        self.maker.needs_number()
    }

    fn make(
        &self,
        record: &Candidate<'_>,
        out: &mut Vec<u8>,
        _cancel: &Cancel,
    ) -> Result<Made, Error> {
        if let Some(begun) = &self.begun {
            begun.fetch_add(1, Ordering::SeqCst);
        }
        let before = out.len();
        match self.maker.make(record, out, &self.is_over) {
            Err(Error::Cancelled) if self.is_over.is_cancelled() => {
                out.truncate(before);
                self.is_cut.store(true, Ordering::Release);
                Ok(Made::Outputs(0))
            }
            made => made,
        }
    }
}

/// Where the records of a preview come from.
enum Source {
    Every {
        from: Place,
        inclusive: bool,
    },
    Matching {
        search: Search,
        /// Keeps the pass and its condition.
        _held: Held<Filtered>,
    },
}

/// The first records of a view, one after the other, as long as there is time.
struct Beginning {
    files: Files,
    track: Arc<Track>,
    source: Source,
    found: VecDeque<Record>,
    /// Nothing follows behind `found`.
    is_last: bool,
    needs_number: bool,
    /// How many it has handed out.
    given: u64,
    is_over: Cancel,
    /// Why it has no more.
    end: Option<PreviewEnd>,
    /// Why the index has ended early, if that is the reason of an error.
    failure: Option<Failure>,
}

impl Matching for Beginning {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        let next = loop {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let is_enough = self.given >= PREVIEW_RECORDS_MAX;
            if self.is_over.is_cancelled() {
                break Err(if is_enough {
                    PreviewEnd::Limit
                } else {
                    PreviewEnd::Time
                });
            }
            if let Some(&record) = self.found.front() {
                // It is only asked whether there is one more.
                if is_enough {
                    break Err(PreviewEnd::Limit);
                }
                if let Some(record) = self.finished(record)? {
                    self.found.pop_front();
                    break Ok(record);
                }
            } else if self.is_last {
                break Err(PreviewEnd::All);
            } else if self.look()? {
                continue;
            }
            if let Some(failure) = self.files.index_failure(&self.track) {
                self.failure = Some(failure);
                return Err(Error::Changed);
            }
            std::thread::sleep(LOOK_INTERVAL);
        };
        Ok(match next {
            Ok(record) => {
                self.given += 1;
                Some(vec![record])
            }
            Err(end) => {
                self.end = Some(end);
                None
            }
        })
    }
}

impl Beginning {
    /// Looks for the next records. Returns whether anything is new.
    fn look(&mut self) -> Result<bool, Error> {
        let found = match &mut self.source {
            Source::Matching { search, .. } => search.next(RECORDS_AT_ONCE, &self.is_over),
            Source::Every { from, inclusive } => {
                let query = Query {
                    from: *from,
                    direction: Direction::Forward,
                    count: RECORDS_AT_ONCE,
                    inclusive: *inclusive,
                };
                let found = self.track.records(&query, &self.is_over);
                if let Some(last) = found.as_ref().ok().and_then(|found| found.records.last()) {
                    (*from, *inclusive) = (Place::Record(last.start), false);
                }
                found
            }
        };
        let Found { records, end } = match found {
            Ok(found) => found,
            // Whoever asked sees that the time is up.
            Err(Error::Cancelled) if self.is_over.is_cancelled() => return Ok(true),
            Err(error) => return Err(error),
        };
        self.is_last = end == End::End;
        self.found.extend(records);
        Ok(self.is_last || !self.found.is_empty())
    }

    /// The record with all that has to be known of it: its end, and its number if the
    /// query reads that. `None` when the index has to go on first.
    fn finished(&self, record: Record) -> Result<Option<Record>, Error> {
        let is_finished = |record: &Record| {
            record.text_end.is_some() && (!self.needs_number || record.number.exact().is_some())
        };
        if is_finished(&record) {
            return Ok(Some(record));
        }
        let query = Query {
            from: Place::Record(record.start),
            direction: Direction::Forward,
            count: 1,
            inclusive: true,
        };
        match self.track.records(&query, &self.is_over) {
            Ok(found) => Ok(found.records.into_iter().find(is_finished)),
            Err(Error::Cancelled) if self.is_over.is_cancelled() => Ok(None),
            // An index from the cache was thrown away, and the new one is not there yet.
            Err(error) if error.code() == CoreCode::BadId => Ok(None),
            Err(error) => Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use bigjson_core::kind::ContainerKind;
    use bigjson_core::limits::{MESSAGE_MAX_BYTES, QUERY_MAX_BYTES};
    use bigjson_core::path::{FieldPath, FieldStep};
    use bigjson_core::profile::{Field, Profile, SeenType};

    use futures_util::FutureExt;
    use tokio::time::timeout;

    use super::super::analyze;
    use super::*;
    use crate::browse::Access;
    use crate::folders::Folders;
    use crate::protocol::{Analyze, ContainerPath, ErrorCode, FileId};
    use crate::server::testing::{Hooks, runtime};

    const PATIENCE: Duration = Duration::from_secs(20);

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
            let call = self.tab.begin(id, false).expect("there is room");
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
            let call = opened.tab.begin(1, false).expect("there is room");
            let request = Analyze {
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
            let filler = Failure::new(ErrorCode::Internal, "x".repeat(8 << 20));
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
