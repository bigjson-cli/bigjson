//! What the page and the command line share of an export (design spec, section 11a): from
//! its settings to the bytes. So both write the same.
//!
//! [`Settings`] say how to write, and a [`Plan`] is made of them once. [`Taken`] has the
//! records and writes them.

use std::num::NonZeroUsize;
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Place, Query, Record, Walk};
use bigjson_core::error::Error;
use bigjson_core::kind;
use bigjson_core::limits::QUERY_MAX_BYTES;
use bigjson_core::pass::{Candidate, Filtered, InOrder, RecordTest};
use bigjson_core::profile::Profile;
use bigjson_core::query::{self, Outputs};
use bigjson_core::save::{
    Choice, Counted, Exported, Matching, Ordered, To, export_made, export_to,
};
use bigjson_core::span::Span;
use bigjson_core::table::{Form, Format, Frame, Missing};
use bigjson_core::truth::Truth;

use crate::failure::Failure;
use crate::files::{Files, Track, Waiter, threads};
use crate::protocol::{ErrorCode, ExportFormat, MissingValue};
use crate::session::filter::{Filter, Held};

/// Most records that are asked for at once in an export without a filter and without a
/// query.
const RECORDS_AT_ONCE: usize = 1_024;

/// Longest JSON for what is not there, as long as a query may be. It only protects the
/// program: every export that waits has it.
const MISSING_MAX_BYTES: usize = QUERY_MAX_BYTES as usize;

/// How often an export that waits for its index looks, and how often somebody looks whether
/// a complete index was thrown away.
const INDEX_LOOK_INTERVAL: Duration = Duration::from_millis(20);

/// How to write, as the user has chosen it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Settings {
    pub format: ExportFormat,
    /// Blank and `$` are as `None`.
    pub query: Option<String>,
    pub missing: MissingValue,
    pub guard: bool,
    pub excel: bool,
}

/// What is to be made of each record.
pub(crate) enum Plan {
    /// Nothing: an export without a query, by section 11 of the spec.
    AsTheyAre(kind::FileKind),
    Made {
        maker: Arc<Outputs>,
        frame: Frame,
    },
}

impl Settings {
    /// Whether [`plan`](Self::plan) needs the field profile: a table without a query.
    pub fn needs_fields(&self) -> bool {
        to_core(self.format).is_table() && self.own_query().is_none()
    }

    /// Whether [`plan`](Self::plan) reads a query, that of the user or one of the fields.
    /// Such a plan can take much memory.
    pub fn is_made(&self) -> bool {
        to_core(self.format).is_table() || self.own_query().is_some()
    }

    /// The query, if the text has one.
    fn own_query(&self) -> Option<&str> {
        self.query.as_deref().filter(|text| !query::is_all(text))
    }

    /// Reads the query. On a thread with the stack of conditions.
    ///
    /// # Errors
    ///
    /// `query` with its span; `bad_request` when `missing` is no JSON.
    pub fn plan(&self, profile: Option<&Profile>) -> Result<Plan, Failure> {
        let format = to_core(self.format);
        let of_fields;
        let text = match (self.own_query(), self.format) {
            (Some(text), _) => text,
            (None, ExportFormat::Jsonl) => return self.as_they_are(kind::FileKind::Jsonl),
            (None, ExportFormat::Json) => return self.as_they_are(kind::FileKind::Json),
            (None, ExportFormat::Csv | ExportFormat::Tsv) => {
                // Without a profile no field is known, which it says.
                let none = Profile::default();
                of_fields = query::from_fields(profile.unwrap_or(&none))?;
                &of_fields
            }
        };
        let query = query::compile(text)?;
        let columns = if format.is_table() {
            query.columns()?
        } else {
            Vec::new()
        };
        let form = Form::new(format, self.missing()?, columns)
            .with_guard(self.guard)
            .for_excel(self.excel);
        let frame = form.frame();
        let maker = Arc::new(Outputs::new(Arc::new(query), form));
        Ok(Plan::Made { maker, frame })
    }

    fn as_they_are(&self, kind: kind::FileKind) -> Result<Plan, Failure> {
        // It says nothing here, but a wrong one is refused all the same.
        self.missing()?;
        Ok(Plan::AsTheyAre(kind))
    }

    /// What stands for a value that is not there.
    ///
    /// # Errors
    ///
    /// `bad_request` when it is no JSON.
    pub fn missing(&self) -> Result<Missing, Failure> {
        let refused = |message: &str| Err(Failure::new(ErrorCode::BadRequest, message));
        match &self.missing {
            MissingValue::Omit => Ok(Missing::Omit),
            MissingValue::Value(json) if json.len() > MISSING_MAX_BYTES => {
                refused("This value is too long")
            }
            MissingValue::Value(json) => match Missing::write(json) {
                Some(missing) => Ok(missing),
                None => refused("The value must be JSON: text needs double quotes"),
            },
        }
    }
}

fn to_core(format: ExportFormat) -> Format {
    match format {
        ExportFormat::Jsonl => Format::Jsonl,
        ExportFormat::Json => Format::Json,
        ExportFormat::Csv => Format::Csv,
        ExportFormat::Tsv => Format::Tsv,
    }
}

/// The records that an export takes. It needs neither the view nor its tab any more.
pub(crate) struct Taken {
    track: Arc<Track>,
    /// `None`: every record.
    matches: Option<Matches>,
}

struct Matches {
    held: Held<Filtered>,
    test: Arc<dyn RecordTest>,
    /// How often the index had failed before the pass was opened.
    failures_before: u64,
}

impl Taken {
    pub fn every(track: Arc<Track>) -> Self {
        Self {
            track,
            matches: None,
        }
    }

    /// Those that match. What the pass of the filter has tested is not tested again. The
    /// caller then starts the index of the container: one that fails later ends the pass.
    ///
    /// # Errors
    ///
    /// `not_open` when the view has ended; those of
    /// [`PassThreads::open`](crate::files::PassThreads::open).
    pub fn matching(files: &Files, track: Arc<Track>, filter: &Filter) -> Result<Self, Failure> {
        let failures_before = track.index_failures();
        let (held, test) = filter.again(files, &track)?;
        let matches = Matches {
            held,
            test,
            failures_before,
        };
        Ok(Self {
            track,
            matches: Some(matches),
        })
    }

    /// Whether [`write`](Self::write) would only wait for the index at first. Whoever can
    /// wait without a thread does it before.
    pub fn waits_for_index(&self, plan: &Plan) -> bool {
        matches!(plan, Plan::AsTheyAre(_)) && self.matches.is_none() && !self.is_all_known()
    }

    /// Whether every record can be asked for. Lines are found without an index.
    fn is_all_known(&self) -> bool {
        let progress = self.track.progress();
        progress.done || progress.reach >= self.track.bytes().size()
    }

    /// Writes the export. Blocks, on a thread with the stack of conditions. The index of the container runs or is done; when it
    /// fails, the caller sets `cancel`: see [`beside_index`].
    /// `before_finish` as in [`Ordered`](bigjson_core::save::Ordered), also for an export
    /// without a query.
    ///
    /// # Errors
    ///
    /// Those of [`export_made`](bigjson_core::save::export_made) and
    /// [`export_to`](bigjson_core::save::export_to).
    pub fn write(
        &mut self,
        plan: &Plan,
        to: To<'_>,
        progress: &mut dyn FnMut(f64),
        before_finish: &mut dyn FnMut() -> Result<(), Error>,
        cancel: &Cancel,
    ) -> Result<Counted, Error> {
        match plan {
            Plan::AsTheyAre(kind) => {
                let mut records = AsTheyAre {
                    records: self.records(cancel)?,
                    taken: self,
                    untested: Untested::default(),
                    before_finish: matches!(to, To::File { .. }).then_some(before_finish),
                };
                let done = export_to(&*self.track, &mut records, *kind, to, progress, cancel)?;
                let Exported {
                    records: outputs,
                    skipped,
                } = done;
                let Untested { count, first } = records.untested;
                Ok(Counted {
                    outputs,
                    skipped,
                    failed: count,
                    first_failed: first,
                })
            }
            Plan::Made { maker, frame } => {
                let container: Arc<dyn Container> = Arc::<Track>::clone(&self.track);
                let choice = match &self.matches {
                    None => Choice::Every,
                    Some(matches) => Choice::Matching {
                        test: &*matches.test,
                        known: Some(&matches.held.pass),
                    },
                };
                let work = Ordered {
                    container: &container,
                    choice,
                    maker: &**maker,
                    frame,
                    threads: NonZeroUsize::new(threads()).unwrap_or(NonZeroUsize::MIN),
                    progress,
                    before_finish,
                };
                export_made(work, to, cancel)
            }
        }
    }

    /// The records in the order of the file.
    fn records(&self, cancel: &Cancel) -> Result<Records, Error> {
        if let Some(matches) = &self.matches {
            return Ok(Records::Matching(matches.held.pass.in_order()));
        }
        while !self.is_all_known() {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            std::thread::sleep(INDEX_LOOK_INTERVAL);
        }
        Ok(Records::Every(EveryRecord::new(&self.track)))
    }

    /// The records that the filter could not test for their size, when its pass has tested
    /// all of them.
    fn untested(&self, cancel: &Cancel) -> Result<Untested, Error> {
        let Some(Matches { held, test, .. }) = &self.matches else {
            return Ok(Untested::default());
        };
        let count = held.pass.count().too_large;
        if count == 0 {
            return Ok(Untested::default());
        }
        // The pass knows how many there are and not which. It tells the matches of every
        // chunk but those that have one, so only the first of these is read again.
        let mut before = 0;
        for index in 0..self.track.chunks().known {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let chunk = self.track.chunk(index).ok_or(Error::Changed)?;
            if let Some(tested) = held.pass.tested(&chunk) {
                before += u64::from(tested.records);
                continue;
            }
            let mut first = None;
            let alone = Mutex::new(());
            let how = Walk {
                cancel,
                alone: &alone,
            };
            let records = self.track.walk(&chunk, how, &mut |walked| {
                if first.is_some() || walked.text.is_some() {
                    return Ok(());
                }
                let record = Candidate {
                    text: None,
                    bytes: walked.record.text().map_or(0, Span::len),
                    number: walked.record.number.exact(),
                    key: walked.key.as_deref(),
                };
                if test.test(&record, cancel)?.truth == Truth::Unknown {
                    first = Some(before + u64::from(walked.position) + 1);
                }
                Ok(())
            })?;
            if first.is_some() {
                return Ok(Untested { count, first });
            }
            // The file has grown since the chunk was tested.
            before += u64::from(records);
        }
        Ok(Untested { count, first: None })
    }

    /// What to tell of an error of [`write`](Self::write).
    pub fn failure_of(&self, error: Error) -> Failure {
        match &self.matches {
            Some(matches) => self.track.failure_of_pass(error, matches.failures_before),
            None => error.into(),
        }
    }
}

/// Waits for the end of an export that runs beside the index of its container. When the
/// index fails, the export could wait for records that never come: then `cancel` is set,
/// which is the signal of the export, and the reason of the index is what to tell.
///
/// # Errors
///
/// Those of `export`, and why the index has ended early. `not_open` when the file is closed.
pub(crate) async fn beside_index<T>(
    files: &Files,
    track: &Track,
    cancel: &Cancel,
    export: impl Future<Output = Result<T, Failure>>,
) -> Result<T, Failure> {
    let mut export = pin!(export);
    let failure = tokio::select! {
        biased;
        done = &mut export => return done,
        failure = index_failure(files, track) => failure,
    };
    let was_stopped = cancel.is_cancelled();
    cancel.cancel();
    match export.await {
        Err(error) if error.code == ErrorCode::Cancelled && !was_stopped => Err(failure),
        done => done,
    }
}

/// Keeps the index of a container running, and returns when that has ended early.
async fn index_failure(files: &Files, track: &Track) -> Failure {
    let mut waiter = Waiter::new(track);
    loop {
        waiter.mark();
        if track.progress().done {
            // One that comes from the cache is thrown away when it turns out not to fit,
            // and a file can grow.
            tokio::time::sleep(INDEX_LOOK_INTERVAL).await;
        } else if let Err(failure) = waiter.wait(files).await {
            return failure;
        }
    }
}

enum Records {
    Every(EveryRecord),
    Matching(InOrder),
}

/// Records that a filter could not test for their size.
#[derive(Default)]
struct Untested {
    count: u64,
    /// The number of the first one.
    first: Option<u64>,
}

/// The records of an export without a query. After the last one it asks which ones the
/// filter could not test, and whether the export may finish: [`export_to`] has no other
/// place for that, and an error still leaves no file there.
struct AsTheyAre<'a> {
    records: Records,
    taken: &'a Taken,
    /// Known after the last record.
    untested: Untested,
    /// `None` for a stream, and when it was asked.
    before_finish: Option<&'a mut dyn FnMut() -> Result<(), Error>>,
}

impl Matching for AsTheyAre<'_> {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        let next = match &mut self.records {
            Records::Every(records) => records.next(cancel)?,
            Records::Matching(matches) => matches.next(cancel)?,
        };
        if next.is_none() {
            self.untested = self.taken.untested(cancel)?;
        }
        if next.is_none()
            && let Some(before_finish) = self.before_finish.take()
        {
            before_finish()?;
        }
        Ok(next)
    }
}

/// All records of a container whose records are all known.
struct EveryRecord {
    track: Arc<Track>,
    from: Place,
    inclusive: bool,
}

impl EveryRecord {
    fn new(track: &Arc<Track>) -> Self {
        Self {
            track: Arc::clone(track),
            from: Place::Offset(track.extent().span.start),
            inclusive: true,
        }
    }
}

impl Matching for EveryRecord {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        let query = Query {
            from: self.from,
            direction: Direction::Forward,
            count: RECORDS_AT_ONCE,
            inclusive: self.inclusive,
        };
        let found = self.track.records(&query, cancel)?;
        let Some(last) = found.records.last() else {
            return match found.end {
                End::End => Ok(None),
                // Its index was complete, so this is not the same file.
                End::More | End::Pending => Err(Error::Changed),
            };
        };
        self.from = Place::Record(last.start);
        self.inclusive = false;
        Ok(Some(found.records))
    }
}
