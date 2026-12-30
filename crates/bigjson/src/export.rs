//! What the page and the command line share of an export (design spec, section 11a): from
//! its settings to the bytes. So both write the same.
//!
//! [`Settings`] say how to write, and a [`Plan`] is made of them once. [`Taken`] has the
//! records and writes them.

pub(crate) mod command;

use std::num::NonZeroUsize;
use std::ops::ControlFlow;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Chunk, Container, Direction, End, Place, Query, Record};
use bigjson_core::error::Error;
use bigjson_core::kind::{self, ContainerKind};
use bigjson_core::limits::{CURRENT_SPLICES_MAX, QUERY_MAX_BYTES, TESTED_RECORD_MAX_BYTES};
use bigjson_core::overlay::{Laid, Look, Mark, Marks};
use bigjson_core::pass::{Candidate, Filtered, InOrder, RecordTest};
use bigjson_core::profile::Profile;
use bigjson_core::query::{self, Outputs};
use bigjson_core::rows::{Row, RowPlace, RowSearch, RowsInOrder, every_row, matching_rows};
use bigjson_core::save::{
    Choice, Counted, Exported, Matching, Ordered, To, export_made, export_rows, export_to,
};
use bigjson_core::source::ReadAt;
use bigjson_core::span::Span;
use bigjson_core::table::{Form, Format, Frame, Missing};
use bigjson_core::truth::Truth;
use bigjson_text::{Text, export_dialog, exporting};

use crate::failure::Failure;
use crate::files::{Files, Moment, Track, Waiter, threads};
use crate::protocol::{ErrorCode, ExportFormat, MissingValue};
use crate::session::filter::{Again, Filter, Held};

/// Most records that are asked for at once: in an export without a filter and without a query,
/// and to find those of a chunk that the filter could not test.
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
        let refused = |text: &Text| Err(Failure::said(ErrorCode::BadRequest, text.clone()));
        match &self.missing {
            MissingValue::Omit => Ok(Missing::Omit),
            MissingValue::Value(json) if json.len() > MISSING_MAX_BYTES => {
                refused(&exporting::VALUE_TOO_LONG)
            }
            MissingValue::Value(json) => match Missing::write(json) {
                Some(missing) => Ok(missing),
                None => refused(&export_dialog::NOT_JSON),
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

/// The records that an export takes, as they look at one moment. It needs neither the view nor
/// its tab any more, and no later step reaches it.
pub(crate) struct Taken {
    files: Files,
    track: Arc<Track>,
    /// The choice, the texts and what is counted are of this state.
    moment: Moment,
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
    pub fn every(files: &Files, track: Arc<Track>, moment: Moment) -> Self {
        Self {
            files: files.clone(),
            track,
            moment,
            matches: None,
        }
    }

    /// Those that match, at the newest state that the filter follows. What the pass of the
    /// filter has tested is not tested again. The caller then starts the index of the
    /// container: one that fails later ends the pass. Blocks.
    ///
    /// # Errors
    ///
    /// Those of [`Filter::again_at`].
    pub fn matching(files: &Files, track: Arc<Track>, filter: &Filter) -> Result<Self, Failure> {
        let failures_before = track.index_failures();
        let Again { held, test, moment } = filter.again_at(files, &track)?;
        let matches = Matches {
            held,
            test,
            failures_before,
        };
        Ok(Self {
            files: files.clone(),
            track,
            moment,
            matches: Some(matches),
        })
    }

    /// Whether [`write`](Self::write) would only wait for the index at first. Whoever can
    /// wait without a thread does it before.
    pub fn waits_for_index(&self, plan: &Plan) -> bool {
        matches!(plan, Plan::AsTheyAre(_)) && self.matches.is_none() && !self.is_all_known()
    }

    /// Whether every record can be asked for. Lines are found without an index. A document
    /// without a value begins at its end, and only its index says that nothing is there.
    fn is_all_known(&self) -> bool {
        let (progress, size) = (self.track.progress(), self.track.bytes().size());
        progress.done || (progress.reach >= size && self.track.extent().span.start < size)
    }

    /// Writes the export. Blocks, on a thread with the stack of conditions. The index of the
    /// container runs or is done; when it fails, the caller sets `cancel`: see
    /// [`beside_index`].
    /// `before_finish` as in [`Ordered`](bigjson_core::save::Ordered), also for an export
    /// without a query.
    ///
    /// # Errors
    ///
    /// Those of [`export_made`](bigjson_core::save::export_made) and
    /// [`export_rows`](bigjson_core::save::export_rows).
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
                self.wait_until_known(cancel)?;
                let mut end = AtEnd {
                    taken: self,
                    untested: Untested::default(),
                    before_finish: matches!(to, To::File { .. }).then_some(before_finish),
                };
                let container: &dyn Container = &*self.track;
                let laid = &*self.moment.laid;
                let done = if laid.is_empty() {
                    // Short records take a sixth longer as rows.
                    let records = &mut self.records();
                    let mut records = AsTheyAre {
                        records,
                        end: &mut end,
                    };
                    export_to(container, &mut records, *kind, to, progress, cancel)?
                } else {
                    let rows = &mut *self.rows();
                    let mut rows = AsTheyAre {
                        records: rows,
                        end: &mut end,
                    };
                    export_rows(container, laid, &mut rows, *kind, to, progress, cancel)?
                };
                let Exported {
                    records: outputs,
                    skipped,
                } = done;
                let Untested { count, first } = end.untested;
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
                let wished = self.files.hooks().export_threads;
                let threads = wished.or_else(|| NonZeroUsize::new(threads()));
                let work = Ordered {
                    container: &container,
                    laid: &self.moment.laid,
                    choice,
                    maker: &**maker,
                    frame,
                    threads: threads.unwrap_or(NonZeroUsize::MIN),
                    progress,
                    before_finish,
                };
                export_made(work, to, cancel)
            }
        }
    }

    /// Without a filter: until every record can be asked for.
    fn wait_until_known(&self, cancel: &Cancel) -> Result<(), Error> {
        while self.matches.is_none() && !self.is_all_known() {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            std::thread::sleep(INDEX_LOOK_INTERVAL);
        }
        Ok(())
    }

    /// The records in the order of the file, when nothing is touched.
    fn records(&self) -> Records {
        match &self.matches {
            Some(matches) => Records::Matching(matches.held.pass.in_order()),
            None => Records::Every(EveryRecord::new(&self.track)),
        }
    }

    /// The records in the order on the screen. On the thread that writes them.
    fn rows(&self) -> Box<dyn RowsInOrder> {
        if let Some(matches) = &self.matches {
            return matching_rows(&matches.held.pass);
        }
        let container: Arc<dyn Container> = Arc::<Track>::clone(&self.track);
        every_row(container, Arc::clone(&self.moment.laid))
    }

    /// The records that the filter could not test for their size, when its pass has tested
    /// all of them.
    fn untested(&self, cancel: &Cancel) -> Result<Untested, Error> {
        let count = self.untested_count();
        let mut first = None;
        self.each_untested(u64::MAX, cancel, &mut |record| {
            first.get_or_insert(*record);
            ControlFlow::Break(())
        })?;
        let first = first
            .map(|first| self.number_of(first, cancel))
            .transpose()?;
        Ok(Untested { count, first })
    }

    /// The number of a record of a pass. The index can still be on its way there.
    fn number_of(&self, mut record: Record, cancel: &Cancel) -> Result<u64, Error> {
        loop {
            if let Some(number) = record.number.exact() {
                return Ok(number);
            }
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            // That of the index, if it has failed.
            let matches = self.matches.as_ref();
            if let Some(error) = matches.and_then(|matches| matches.held.pass.failure()) {
                return Err(error);
            }
            std::thread::sleep(INDEX_LOOK_INTERVAL);
            let query = Query {
                from: Place::Record(record.start),
                direction: Direction::Forward,
                count: 1,
                inclusive: true,
            };
            let found = self.track.records(&query, cancel).map_err(moved)?;
            record = *found.records.first().ok_or(Error::Changed)?;
        }
    }

    /// How many records the filter could not test, of those that its pass has come to.
    fn untested_count(&self) -> u64 {
        let matches = self.matches.as_ref();
        matches.map_or(0, |matches| matches.held.pass.count().too_large)
    }

    /// The same for a preview: of those before the offset `end`, or of all when there is none.
    /// The pass has tested every record there. Blocks, as [`write`](Self::write).
    pub fn untested_before(&self, end: Option<u64>, cancel: &Cancel) -> Result<u64, Error> {
        let Some(end) = end else {
            return Ok(self.untested_count());
        };
        let mut count = 0;
        self.each_untested(end, cancel, &mut |_| {
            count += 1;
            ControlFlow::Continue(())
        })?;
        Ok(count)
    }

    /// Gives these records before the offset `end`, in their order, until `each` wants no
    /// more.
    fn each_untested(
        &self,
        end: u64,
        cancel: &Cancel,
        each: &mut dyn FnMut(&Record) -> ControlFlow<()>,
    ) -> Result<(), Error> {
        let Some(Matches { held, .. }) = &self.matches else {
            return Ok(());
        };
        if self.untested_count() == 0 {
            return Ok(());
        }
        // The pass knows how many there are and not which. It tells the matches of every
        // chunk but those that have one, so only these are looked at again.
        for index in 0..self.track.chunks().known {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let chunk = self.track.chunk(index).ok_or(Error::Changed)?;
            if chunk.span.start >= end {
                break;
            }
            if held.pass.tested(&chunk).is_some() {
                continue;
            }
            let next = match self.track.kind() {
                ContainerKind::List => self.untested_items(&chunk, end, cancel, each)?,
                // The name of a member is only known to a walk.
                ContainerKind::Object => self.untested_members(&chunk, end, cancel, each)?,
            };
            if next.is_break() {
                break;
            }
        }
        Ok(())
    }

    /// Those of a chunk. The index tells where records begin and end, so none is read but for
    /// its changes: they are large, and a preview has no time for that.
    fn untested_items(
        &self,
        chunk: &Chunk,
        end: u64,
        cancel: &Cancel,
        each: &mut dyn FnMut(&Record) -> ControlFlow<()>,
    ) -> Result<ControlFlow<()>, Error> {
        let marks = self.moment.laid.marks(chunk, cancel)?;
        let end = end.min(chunk.span.end);
        let mut position = 0;
        let mut query = Query {
            from: Place::Offset(chunk.span.start),
            direction: Direction::Forward,
            count: RECORDS_AT_ONCE,
            inclusive: true,
        };
        loop {
            let found = self.track.records(&query, cancel).map_err(moved)?;
            for record in &found.records {
                if record.start >= end {
                    return Ok(ControlFlow::Continue(()));
                }
                let touched = Touched::of(marks.as_deref(), position);
                position += 1;
                if self.is_untested(record, None, touched, cancel)? && each(record).is_break() {
                    return Ok(ControlFlow::Break(()));
                }
            }
            let Some(last) = found.records.last() else {
                return Ok(ControlFlow::Continue(()));
            };
            query.from = Place::Record(last.start);
            query.inclusive = false;
        }
    }

    fn untested_members(
        &self,
        chunk: &Chunk,
        end: u64,
        cancel: &Cancel,
        each: &mut dyn FnMut(&Record) -> ControlFlow<()>,
    ) -> Result<ControlFlow<()>, Error> {
        let marks = self.moment.laid.marks(chunk, cancel)?;
        let mut next = ControlFlow::Continue(());
        // The names are asked for behind the walk: how a member looks now can take reading it
        // with a place in memory, and the walk can have one.
        let mut asked = Vec::new();
        // In the room of the filters, or each export would have one more long record in memory.
        let how = self.files.passes().walk(cancel);
        self.track.walk(chunk, how, &mut |walked| {
            let touched = Touched::of(marks.as_deref(), walked.position);
            let may_be = walked.text.is_none() || touched == Touched::Edited;
            if may_be && touched != Touched::Deleted && walked.record.start < end {
                let key = walked.key.as_deref().map(str::to_owned);
                asked.push((walked.record, key, touched));
            }
            Ok(())
        })?;
        for (record, key, touched) in &asked {
            if self.is_untested(record, key.as_deref(), *touched, cancel)? {
                next = each(record);
                if next.is_break() {
                    break;
                }
            }
        }
        Ok(next)
    }

    /// Whether the filter says nothing about a record that is not read for its size, or for
    /// the number of its changes.
    fn is_untested(
        &self,
        record: &Record,
        key: Option<&str>,
        touched: Touched,
        cancel: &Cancel,
    ) -> Result<bool, Error> {
        let Some(Matches { test, .. }) = &self.matches else {
            return Ok(false);
        };
        let mut bytes = record.text().map_or(0, Span::len);
        let mut new_key = None;
        let mut can_be_read = bytes <= TESTED_RECORD_MAX_BYTES;
        match touched {
            Touched::Deleted => return Ok(false),
            Touched::No => {}
            Touched::Edited => match self.moment.laid.now(record, Look::Whole, cancel) {
                Ok(Some(now)) if now.mark == Mark::Deleted => return Ok(false),
                Ok(Some(now)) => {
                    bytes = now.text.size();
                    can_be_read = bytes <= TESTED_RECORD_MAX_BYTES;
                    new_key = now.key;
                }
                Ok(None) => {}
                Err(Error::TooLarge { .. }) => can_be_read = false,
                Err(error) => return Err(error),
            },
        }
        if can_be_read {
            return Ok(false);
        }
        let record = Candidate {
            text: None,
            bytes,
            number: record.number.exact(),
            key: new_key.as_deref().or(key),
        };
        Ok(test.test(&record, cancel)?.truth == Truth::Unknown)
    }

    /// Looks for the matches from the first one on. `None` when every record is taken. On a
    /// thread with the stack of conditions: it can test the new records, until `cancel` is set.
    ///
    /// # Errors
    ///
    /// Those of [`RowSearch::new`].
    pub fn search(&self, cancel: &Cancel) -> Result<Option<RowSearch>, Error> {
        let Some(matches) = &self.matches else {
            return Ok(None);
        };
        let from = RowPlace::File(Place::Offset(0));
        RowSearch::new(&matches.held.pass, from, Direction::Forward, true, cancel).map(Some)
    }

    /// The changes of its moment.
    pub fn laid(&self) -> &Arc<dyn Laid> {
        &self.moment.laid
    }

    /// The state that the records are taken from.
    pub fn moment(&self) -> &Moment {
        &self.moment
    }

    pub fn track(&self) -> &Arc<Track> {
        &self.track
    }

    /// What to tell of an error of [`write`](Self::write).
    pub fn failure_of(&self, error: Error) -> Failure {
        // It counts places in a record and no bytes.
        if let Error::TooLarge { limit, .. } = error
            && limit == CURRENT_SPLICES_MAX as u64
        {
            let text = exporting::too_many_changes(limit);
            return Failure::said(ErrorCode::TooLarge, text);
        }
        match &self.matches {
            Some(matches) => self.track.failure_of_pass(error, matches.failures_before),
            None => error.into(),
        }
    }

    /// The same for a download, whose path is ours and says nothing to anybody.
    pub fn failure_of_download(&self, error: Error) -> Failure {
        match error {
            Error::Changed | Error::TooLarge { .. } => self.failure_of(error),
            error => Failure::of_download(error),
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
        Err(error) if error.code() == ErrorCode::Cancelled && !was_stopped => Err(failure),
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

/// What the changes have done to a record, by the marks of its chunk.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Touched {
    No,
    Edited,
    Deleted,
}

impl Touched {
    fn of(marks: Option<&Marks>, position: u32) -> Self {
        let has = |words: &[u64]| {
            let word = usize::try_from(position / 64).ok();
            let word = word.and_then(|word| words.get(word));
            word.is_some_and(|word| word >> (position % 64) & 1 == 1)
        };
        match marks {
            Some(marks) if has(&marks.deleted) => Self::Deleted,
            Some(marks) if has(&marks.touched) => Self::Edited,
            _ => Self::No,
        }
    }
}

/// Records that a filter could not test for their size.
#[derive(Default)]
struct Untested {
    count: u64,
    /// The number of the first one.
    first: Option<u64>,
}

enum Records {
    Every(EveryRecord),
    Matching(InOrder),
}

impl Matching for Records {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        match self {
            Self::Every(records) => records.next(cancel),
            Self::Matching(matches) => matches.next(cancel),
        }
    }
}

/// The records of an export without a query, and what is asked after the last one.
struct AsTheyAre<'a, 'e, R: ?Sized> {
    records: &'a mut R,
    end: &'a mut AtEnd<'e>,
}

/// Asked after the last record: which ones the filter could not test, and whether the export
/// may finish. [`export_to`] and [`export_rows`] have no other place for that, and an error
/// still leaves no file there.
struct AtEnd<'a> {
    taken: &'a Taken,
    /// Known after the last record.
    untested: Untested,
    /// `None` for a stream, and when it was asked.
    before_finish: Option<&'a mut dyn FnMut() -> Result<(), Error>>,
}

impl AtEnd<'_> {
    fn ask(&mut self, cancel: &Cancel) -> Result<(), Error> {
        self.untested = self.taken.untested(cancel)?;
        match self.before_finish.take() {
            Some(before_finish) => before_finish(),
            None => Ok(()),
        }
    }
}

impl Matching for AsTheyAre<'_, '_, Records> {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        let next = self.records.next(cancel)?;
        if next.is_none() {
            self.end.ask(cancel)?;
        }
        Ok(next)
    }
}

impl RowsInOrder for AsTheyAre<'_, '_, dyn RowsInOrder> {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Row>>, Error> {
        let next = self.records.next(cancel)?;
        if next.is_none() {
            self.end.ask(cancel)?;
        }
        Ok(next)
    }
}

/// A record from which somebody goes on was there. When it is not any more, the file was
/// changed in place, and the user has never named it.
pub(crate) fn moved(error: Error) -> Error {
    match error {
        Error::BadId { .. } => Error::Changed,
        error => error,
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
        let found = self.track.records(&query, cancel).map_err(moved)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browse::Access;
    use crate::folders::Folders;
    use crate::server::testing::{Hooks, runtime};
    use crate::server::work::Work;

    /// The record that it goes on from is gone. Nobody has asked for that one.
    #[test]
    fn records_that_have_moved_are_a_change() {
        runtime().expect("a runtime").block_on(async {
            let folder = tempfile::tempdir().expect("a temporary folder");
            let path = folder.path().join("a.jsonl");
            let content = "1\n".repeat(2 * RECORDS_AT_ONCE);
            std::fs::write(&path, &content).expect("it is written");
            let folders = Folders::under(&folder.path().join("data"), folder.path());
            let access = Access::new(&[], &folders).expect("no roots");
            let hooks = Hooks {
                no_watcher: true,
                ..Hooks::default()
            };
            let files = Files::new(folders, access, false, Work::new(), hooks);
            let file = files.open(&path, None).expect("it opens");
            let all = crate::protocol::ContainerPath(Vec::new());
            let track = file.track(&all, &Cancel::new()).expect("a container");
            let mut records = EveryRecord::new(&track);
            let first = records.next(&Cancel::new()).expect("it is as before");
            assert_eq!(first.expect("records").len(), RECORDS_AT_ONCE);
            // Of the same size.
            std::fs::write(&path, "1".repeat(content.len())).expect("it is written");
            let next = records.next(&Cancel::new());
            assert!(matches!(next, Err(Error::Changed)), "{next:?}");
            files.stop();
        });
    }

    /// Whoever stopped an export before its index failed hears that, and not the other.
    #[test]
    fn the_first_reason_is_told() {
        runtime().expect("a runtime").block_on(async {
            let folder = tempfile::tempdir().expect("a temporary folder");
            let path = folder.path().join("a.json");
            std::fs::write(&path, "[1]").expect("it is written");
            let folders = Folders::under(&folder.path().join("data"), folder.path());
            let access = Access::new(&[], &folders).expect("no roots");
            let hooks = Hooks {
                no_watcher: true,
                index_failure: Some(std::io::ErrorKind::TimedOut),
                ..Hooks::default()
            };
            let files = Files::new(folders, access, false, Work::new(), hooks);
            let file = files.open(&path, None).expect("it opens");
            let all = crate::protocol::ContainerPath(Vec::new());
            let track = file.track(&all, &Cancel::new()).expect("a container");
            for (is_stopped, code) in [(true, ErrorCode::Cancelled), (false, ErrorCode::ReadFailed)]
            {
                let cancel = Cancel::new();
                if is_stopped {
                    cancel.cancel();
                }
                // It ends only when the index has failed: that sets the signal.
                let (index, ended) = tokio::sync::oneshot::channel::<()>();
                let export = async {
                    if is_stopped {
                        let _ = ended.await;
                        // The other side hears of the index at about the same time. This
                        // decides nothing: without it a wrong answer could be missed.
                        tokio::time::sleep(Duration::from_millis(200)).await;
                    }
                    while !cancel.is_cancelled() {
                        tokio::task::yield_now().await;
                    }
                    Err::<(), _>(Failure::from(Error::Cancelled))
                };
                let fails = async {
                    if is_stopped {
                        index_failure(&files, &track).await;
                    }
                    drop(index);
                };
                let both =
                    async { tokio::join!(beside_index(&files, &track, &cancel, export), fails) };
                let both = tokio::time::timeout(Duration::from_secs(20), both).await;
                let (told, ()) = both.expect("in time");
                assert_eq!(told.expect_err("it has failed").code(), code);
            }
            files.stop();
        });
    }
}
