//! `bulk.preview` and `changes.export` (design spec, sections 10 and 12).

use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Place, Record};
use bigjson_core::error::Error;
use bigjson_core::limits::{BULK_PREVIEW_RECORDS, CHANGE_TEXT_MAX_CHARS, PREVIEW_RECORDS_MAX};
use bigjson_core::overlay::changes::{Action, Changes, Entry, Trial, Tried, What};
use bigjson_core::overlay::{Current, Laid, Look as How, Mark, Now};
use bigjson_core::pass::Filtered;
use bigjson_core::path::PathStep;
use bigjson_core::rows::{Row, RowOf, RowPlace, RowSearch};
use bigjson_core::source::Identity;
use bigjson_core::span::Span;
use bigjson_text::exporting;
use serde::Serialize;

use super::analyze::until_replaced;
use super::changes::shown;
use super::filter::{Held, action_of};
use super::message::bad_request;
use super::query::{Gone, LOOK_INTERVAL, Time, known};
use super::requests::Context;
use super::tab::Holder;
use crate::failure::Failure;
use crate::files::pending::{PendingNow, refused};
use crate::files::{File, Files, Moment, Track, View, lock};
use crate::protocol::{
    BulkAction, BulkPreview, BulkPreviewAnswer, BulkSample, ChangeEntry, ChangeSummary,
    ChangesExport, ChangesExportAnswer, RecordId,
};
use crate::server::work::{Kind, Typed, Work};

/// `bulk.preview`: what is asked while the fields of a dialog are typed. A tab has one of
/// these or of `export.preview` at work at most, since a page has one dialog, and a newer one
/// ends the older ones.
pub(super) async fn preview(context: &Context, request: BulkPreview) -> Result<(), Failure> {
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

/// Most rows that are looked for at once. Most previews need no more than
/// [`BULK_PREVIEW_RECORDS`].
const ROWS_AT_ONCE: usize = 16;

async fn previewed(
    context: &Context,
    typed: &Typed,
    time: &Time,
    request: BulkPreview,
) -> Result<BulkPreviewAnswer, Failure> {
    let app = &context.app;
    let files = &app.files;
    let view = {
        let hub = files.hub();
        let view = hub.view(&context.tab, request.view)?;
        context.call.end_with(Holder::View(view.id));
        view
    };
    let Some(filter) = &view.filter else {
        // not a text: only a page with a fault asks for it
        return Err(bad_request("no filter"));
    };
    // The records and the count are of one state, as in a window.
    let (held, moment) = filter.newest(files, &view).await?;
    let pass = Arc::clone(&held.pass);
    let samples = Arc::new(Mutex::new(Vec::new()));
    let is_gone = Gone::default();
    let is_delete = matches!(request.action, BulkAction::Delete {});
    let answer = || {
        // Behind the search: it can have waited for the pass.
        let count = pass.count();
        BulkPreviewAnswer {
            count: count.matched,
            complete: count.done,
            too_large: (count.done && !is_delete).then_some(count.large),
            samples: std::mem::take(&mut *lock(&samples)),
        }
    };
    let look = async {
        // As a preview of an export: a tab has one at work, and few are at work at once.
        let place = Work::place(&app.work.previews).await;
        let turn = typed.turn().await;
        let look = Look {
            files: files.clone(),
            view: Arc::clone(&view),
            held,
            moment,
            samples: Arc::clone(&samples),
            is_gone: is_gone.0.clone(),
        };
        let work = app.work.run(&app.work.looks, move || {
            // The next preview of the tab waits until this thread is free.
            let _held = (turn, place);
            look.run(&request.action)
        });
        work.await?
    };
    tokio::select! {
        biased;
        looked = look => {
            context.note_change(&view.file, &looked);
            looked?;
            Ok(answer())
        }
        // Nobody waits for the thread: it can have a record that costs much, or a drive that
        // hangs. It ends as soon as it hears that this is over.
        () = time.is_over() => Ok(answer()),
    }
}

/// A preview of a bulk change that has its turn.
struct Look {
    files: Files,
    view: Arc<View>,
    held: Held<Arc<Filtered>>,
    moment: Moment,
    /// What it has found, also for the moment when the time is up.
    samples: Arc<Mutex<Vec<BulkSample>>>,
    is_gone: Cancel,
}

impl Look {
    /// Blocks.
    fn run(self, action: &BulkAction) -> Result<(), Failure> {
        let trial = Trial::new(action_of(action)?).map_err(refused)?;
        let looked = self.look(&trial);
        let file = &self.view.file;
        // The bulk change would be refused, too.
        if looked.is_ok() && file.is_as_it_was_read() == Some(false) {
            return Err(Error::Changed.into());
        }
        looked
    }

    /// The first records of the set, whether or not the change does something to them. Those
    /// that are marked deleted or only kept are not in it.
    fn look(&self, trial: &Trial) -> Result<(), Failure> {
        let failed = |error| match &self.view.filter {
            Some(filter) => filter.failure_of(&self.view.track, error),
            None => error.into(),
        };
        let from = RowPlace::File(Place::Offset(0));
        let search = RowSearch::new(
            &self.held.pass,
            from,
            Direction::Forward,
            true,
            &self.is_gone,
        );
        let mut search = search.map_err(failed)?;
        let mut looked = 0;
        loop {
            let found = search.next(ROWS_AT_ONCE, &self.is_gone).map_err(failed)?;
            let is_new = !found.rows.is_empty();
            for row in &found.rows {
                if lock(&self.samples).len() == BULK_PREVIEW_RECORDS
                    || looked == PREVIEW_RECORDS_MAX
                {
                    return Ok(());
                }
                looked += 1;
                if let Some(count) = &self.files.hooks().previewed {
                    count.fetch_add(1, Ordering::SeqCst);
                }
                if row.is_kept || row.mark == Some(Mark::Deleted) {
                    continue;
                }
                if let Some(gate) = &self.files.hooks().preview_gate {
                    // As a drive that hangs: nothing stops that.
                    gate.wait(&Cancel::new());
                }
                let sample = self.sample(row, trial).map_err(failed)?;
                lock(&self.samples).push(sample);
            }
            if found.end == End::End {
                return Ok(());
            }
            if !is_new {
                wait_for_more(&self.files, &self.view.track)?;
            }
        }
    }

    fn sample(&self, row: &Row, trial: &Trial) -> Result<BulkSample, Error> {
        let cancel = &self.is_gone;
        let (track, laid) = (&self.view.track, &*self.moment.laid);
        let (text, number) = match &row.of {
            RowOf::New(new) => {
                let bytes = Arc::new(new.text.to_vec());
                let span = Span::new(0, new.text.len() as u64);
                (Current::new(bytes, span, Arc::default()), None)
            }
            RowOf::File(record) => {
                let text = match as_it_looks(laid, record, cancel)? {
                    Some(now) => now.text,
                    None => {
                        // Whoever finds a record that matches has seen its end.
                        let span = record.text().ok_or(Error::Fault)?;
                        Current::new(track.bytes(), span, Arc::default())
                    }
                };
                (text, number_of((&**track, laid), record, cancel)?)
            }
        };
        let Tried { before, after } = trial.on(&text, cancel)?;
        Ok(BulkSample {
            id: RecordId(row.id().to_string()),
            number,
            before,
            after,
        })
    }
}

/// Before the pass is asked again. It can wait for the index, and in vain when that has ended.
fn wait_for_more(files: &Files, track: &Track) -> Result<(), Failure> {
    if let Some(failure) = files.index_failure(track) {
        return Err(failure);
    }
    std::thread::sleep(LOOK_INTERVAL);
    Ok(())
}

/// The number of a record, also when the index has come to know it only since the pass has
/// found the record.
fn number_of(
    of: (&dyn Container, &dyn Laid),
    record: &Record,
    cancel: &Cancel,
) -> Result<Option<u64>, Error> {
    if let Some(number) = record.number.exact() {
        return Ok(Some(number));
    }
    let from = RowPlace::File(Place::Record(record.start));
    let found = known(of, (from, true), 1, cancel)?;
    let row = found.and_then(|found| found.rows.into_iter().next());
    Ok(row.and_then(|row| match row.of {
        RowOf::File(record) => record.number.exact(),
        RowOf::New(_) => None,
    }))
}

/// A record with its pending changes. Of one with more of them than can be looked at only the
/// beginning is right: the bulk change leaves it as it is, and so does its preview.
fn as_it_looks(laid: &dyn Laid, record: &Record, cancel: &Cancel) -> Result<Option<Now>, Error> {
    match laid.now(record, How::Whole, cancel) {
        Err(Error::TooLarge { .. }) => laid.now(record, How::Beginning, cancel),
        now => now,
    }
}

// ------------------------------------------------------------------ changes.export

/// So many changes are asked at once whether they rest. Between two of these the export can be
/// stopped.
const ASKED_AT_ONCE: usize = 1_000;

/// `changes.export`: the list of changes as a file. It is offered when the file was changed on
/// the disk and the changes do not fit it any more, so it reads the file for nothing but what
/// rests, and goes on when the file is closed.
pub(super) async fn export(context: &Context, request: ChangesExport) -> Result<(), Failure> {
    let app = Arc::clone(&context.app);
    let file = app.files.get(request.file)?;
    // It writes as fast as the disk allows, as an export of records.
    let place = Work::place(&app.work.exports).await;
    let own = file.turn_of_steps().await;
    let cancel = context.call.cancel.clone();
    let work = context.app.work.clone();
    let written = work.run_at(place, move || {
        let read = |changes: &Changes, now: &PendingNow| (changes.copy(), now.first_rev);
        let (changes, first) = app.files.read_changes(request.file, read)?;
        drop(own);
        let about = About::of(&file);
        let path = app.downloads.place()?;
        let written = write_new(&path, |out| {
            write_changes(out, &about, (&changes, first), &cancel)
        });
        written.map_err(Failure::of_download)?;
        let name = exporting::name_changes(file.name());
        app.downloads.offer(path, name.into())
    });
    let download = written.await??;
    context.answer(&ChangesExportAnswer { download });
    Ok(())
}

/// The file to which the changes belong: as it was when they were made.
#[derive(Serialize)]
struct About {
    file: String,
    size: u64,
    /// In milliseconds since 1970, UTC.
    mtime: i64,
}

impl About {
    fn of(file: &File) -> Self {
        let Identity { size, modified, .. } = file.identity();
        let mtime = match modified.duration_since(UNIX_EPOCH) {
            Ok(after) => i64::try_from(after.as_millis()).unwrap_or(i64::MAX),
            Err(before) => {
                i64::try_from(before.duration().as_millis()).map_or(i64::MIN, |time| -time)
            }
        };
        Self {
            file: file.info().path,
            size,
            mtime,
        }
    }
}

/// Makes a file for a download. When that fails nothing is left of it: nobody will fetch it.
fn write_new(
    path: &Path,
    write: impl FnOnce(&mut dyn Write) -> Result<(), WriteError>,
) -> Result<(), Error> {
    let failed = |reason: io::Error| match reason.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Error::NoSpace {
            path: path.to_owned(),
        },
        _ => Error::Write {
            path: path.to_owned(),
            reason,
        },
    };
    let file = fs::File::create_new(path).map_err(failed)?;
    let mut out = BufWriter::new(file);
    let written = write(&mut out).and_then(|()| Ok(out.flush()?));
    if written.is_err() {
        // Windows deletes no open file.
        drop(out);
        let _ = fs::remove_file(path);
    }
    written.map_err(|error| match error {
        WriteError::Disk(reason) => failed(reason),
        WriteError::Stopped(error) => error,
    })
}

enum WriteError {
    Disk(io::Error),
    Stopped(Error),
}

impl From<io::Error> for WriteError {
    fn from(error: io::Error) -> Self {
        Self::Disk(error)
    }
}

/// One change on each line, and nothing of them in memory but the one that is written.
fn write_changes(
    out: &mut dyn Write,
    about: &About,
    (changes, first): (&Changes, u64),
    cancel: &Cancel,
) -> Result<(), WriteError> {
    let head = serde_json::to_string(about).map_err(io::Error::from)?;
    // Behind the last field, in the same object.
    let head = head.strip_suffix('}').unwrap_or(&head);
    write!(out, "{head},\"changes\":[")?;
    let mut entries = changes.list();
    let mut lead = "\n";
    loop {
        let some: Vec<Entry<'_>> = entries.by_ref().take(ASKED_AT_ONCE).collect();
        if some.is_empty() {
            break;
        }
        let numbers: Vec<u64> = some.iter().map(|entry| entry.seq).collect();
        let resting = changes.resting(&numbers, cancel);
        let resting = resting.map_err(WriteError::Stopped)?;
        for entry in &some {
            if cancel.is_cancelled() {
                return Err(WriteError::Stopped(Error::Cancelled));
            }
            let mut change = whole(entry, first);
            change.rests = resting.contains(&entry.seq);
            let change = Listed {
                is_cut: has_cut_before(&change.what),
                change,
            };
            out.write_all(lead.as_bytes())?;
            serde_json::to_writer(&mut *out, &change).map_err(io::Error::from)?;
            lead = ",\n";
        }
    }
    out.write_all(b"\n]}\n")?;
    Ok(())
}

/// A change in the file.
#[derive(Serialize)]
struct Listed {
    #[serde(flatten)]
    change: ChangeEntry,
    /// `before` is only the beginning of the text that was there, and `…`. A text can also end
    /// with `…` itself, so it is said here.
    #[serde(rename = "beforeIsCut", skip_serializing_if = "std::ops::Not::not")]
    is_cut: bool,
}

/// Whether the text before a change is not all there. A text that was cut has one character
/// more than any other, and an old name was made whole.
fn has_cut_before(change: &ChangeSummary) -> bool {
    match change {
        ChangeSummary::Set { before, .. } | ChangeSummary::Replace { before, .. } => {
            before.chars().count() > CHANGE_TEXT_MAX_CHARS
        }
        _ => false,
    }
}

/// A change as in the list, with all of its texts. Only of the text before it nothing more is
/// kept than the list shows.
fn whole(entry: &Entry<'_>, first: u64) -> ChangeEntry {
    let mut shown = shown(entry, first);
    let text = || String::from_utf8_lossy(entry.text).into_owned();
    match (&mut shown.what, &entry.what) {
        (
            ChangeSummary::Set { after, .. }
            | ChangeSummary::Replace { after, .. }
            | ChangeSummary::Insert { after, .. }
            | ChangeSummary::Duplicate { after, .. },
            _,
        ) => *after = text(),
        (ChangeSummary::Rename { before, after, .. }, What::Rename { path, .. }) => {
            *after = text();
            // The way to a member ends with the name that it had.
            if let Some(PathStep::Key(name)) = path.last() {
                before.clone_from(name);
            }
        }
        (
            ChangeSummary::Bulk { action, scope, .. },
            What::Bulk {
                action: own, label, ..
            },
        ) => {
            *action = whole_action(own);
            // It was written by `bulk_step`.
            if let Ok(all) = serde_json::from_str(label) {
                *scope = all;
            }
        }
        _ => {}
    }
    shown
}

fn whole_action(action: &Action) -> BulkAction {
    match action {
        Action::Set { path, text } => BulkAction::Set {
            path: path.to_string(),
            text: text.clone(),
        },
        Action::Remove { path } => BulkAction::Remove {
            path: path.to_string(),
        },
        Action::Rename { path, to } => BulkAction::Rename {
            path: path.to_string(),
            to: to.clone(),
        },
        Action::Delete => BulkAction::Delete {},
    }
}

#[cfg(test)]
mod tests {
    use bigjson_core::container::{Chunk, Query};
    use bigjson_core::jsonl::Lines;
    use bigjson_core::kind::FileKind;
    use bigjson_core::overlay::changes::{NewChange, Place as At, Step};
    use bigjson_core::overlay::{Inserted, Marks, Untouched};
    use bigjson_core::path::ContainerPath;
    use bigjson_core::record::{RecordId as CoreId, RecordNumber};
    use bigjson_core::source::ReadAt as _;
    use serde_json::Value;

    use super::*;
    use crate::browse::Access;
    use crate::folders::Folders;
    use crate::server::testing::{Hooks, runtime};

    /// Stands in for a million places in one record, which take half a minute to make.
    struct TooMany(Error);

    impl Laid for TooMany {
        fn is_empty(&self) -> bool {
            false
        }

        fn marks(&self, _: &Chunk, _: &Cancel) -> Result<Option<Arc<Marks>>, Error> {
            Ok(None)
        }

        fn now(&self, record: &Record, look: How, _: &Cancel) -> Result<Option<Now>, Error> {
            match (look, &self.0) {
                (How::Whole, &Error::TooLarge { bytes, limit }) => {
                    Err(Error::TooLarge { bytes, limit })
                }
                (How::Whole, _) => Err(Error::Fault),
                _ => Ok(Some(Now {
                    mark: Mark::Edited,
                    text: Current::new(
                        Arc::new(b"1\n2\n3\n".to_vec()),
                        record.text().expect("it has an end"),
                        Arc::default(),
                    ),
                    key: None,
                    changed: Vec::new(),
                })),
            }
        }

        fn inserted(&self, _: &Cancel) -> Result<&[Inserted], Error> {
            Ok(&[])
        }

        fn deleted(&self) -> u64 {
            0
        }
    }

    /// The last of three lines.
    fn last_record() -> (Lines, Record) {
        let lines = Lines::new(Arc::new(b"1\n2\n3\n".to_vec()), 0, None);
        lines.index(&Cancel::new()).expect("it reads");
        let query = Query {
            from: Place::Offset(4),
            direction: Direction::Forward,
            count: 1,
            inclusive: true,
        };
        let found = lines.records(&query, &Cancel::new()).expect("it reads");
        (lines, found.records[0])
    }

    #[test]
    fn a_number_that_is_known_late() {
        let (lines, record) = last_record();
        let early = Record {
            number: RecordNumber::Unknown,
            ..record
        };
        for one in [record, early] {
            let number = number_of((&lines, &Untouched), &one, &Cancel::new());
            assert_eq!(number.expect("it reads"), Some(3));
        }
    }

    /// Of most passes that wait for the index each hears of its end. One that is opened at that
    /// moment does not.
    #[test]
    fn nobody_waits_for_an_index_that_has_ended() {
        let runtime = runtime().expect("a runtime");
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.jsonl");
        fs::write(&path, "1\n").expect("it is written");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&[], &folders).expect("no roots");
        let hooks = Hooks {
            no_watcher: true,
            index_failure: Some(io::ErrorKind::TimedOut),
            ..Hooks::default()
        };
        let files =
            runtime.block_on(async { Files::new(folders, access, false, Work::new(), hooks) });
        let file = runtime.block_on(async { files.open(&path, None).expect("it opens") });
        let track = file.track(&crate::protocol::ContainerPath(Vec::new()), &Cancel::new());
        let track = track.expect("a container");
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let failure = loop {
            match wait_for_more(&files, &track) {
                Err(failure) => break failure,
                Ok(()) => assert!(std::time::Instant::now() < until, "it waits for ever"),
            }
        };
        let code = serde_json::to_value(failure.code()).expect("a code");
        assert_eq!(code, "read_failed");
        runtime.block_on(async { files.stop() });
    }

    #[test]
    fn a_record_with_too_many_changes_is_shown_by_its_beginning() {
        let (_, record) = last_record();
        let look = |error| as_it_looks(&TooMany(error), &record, &Cancel::new());
        let now = look(Error::TooLarge { bytes: 2, limit: 1 });
        assert_eq!(now.expect("it is shown").expect("a look").text.size(), 1);
        assert!(look(Error::Fault).is_err(), "no other error is passed over");
    }

    /// More than are asked at once whether they rest, by far.
    const COUNT: u64 = 10_000;

    fn about() -> About {
        About {
            file: "/a}\"\u{202e}.jsonl".to_owned(),
            size: 2,
            mtime: -5,
        }
    }

    /// Each of a record of its own.
    fn many() -> Changes {
        let file = b"1\n".repeat(COUNT as usize);
        let container: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(file), 0, None));
        container.index(&Cancel::new()).expect("it reads");
        let mut changes = Changes::new(Arc::clone(&container), FileKind::Jsonl);
        for n in 0..COUNT {
            let step = Step::Add {
                at: At {
                    path: ContainerPath::File,
                    container: Arc::clone(&container),
                },
                record: Some(CoreId::File(2 * n)),
                change: NewChange::Replace {
                    text: format!("[{n},\"{}\"]", "x".repeat(500)),
                },
            };
            let prepared = changes.prepare(step, &Cancel::new()).expect("it is right");
            changes.apply(prepared);
        }
        changes
    }

    /// Counts the bytes, and how many come at once at most.
    #[derive(Default)]
    struct Counts {
        bytes: Vec<u8>,
        most: usize,
        stops: Option<(usize, Cancel)>,
    }

    impl Write for Counts {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.most = self.most.max(bytes.len());
            self.bytes.extend(bytes);
            if let Some((most, cancel)) = &self.stops
                && self.bytes.len() > *most
            {
                cancel.cancel();
            }
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn many_changes_leave_one_by_one() {
        let changes = many();
        let mut out = Counts::default();
        let written = write_changes(&mut out, &about(), (&changes, 7), &Cancel::new());
        assert!(written.is_ok());
        // Never the text of a second one.
        assert!(out.most < 600, "{}", out.most);
        let all: Value = serde_json::from_slice(&out.bytes).expect("valid JSON");
        assert_eq!(all["file"], about().file);
        assert_eq!((&all["size"], &all["mtime"]), (&2.into(), &(-5).into()));
        let list = all["changes"].as_array().expect("a list");
        let seqs = list
            .iter()
            .map(|one| one["seq"].as_u64().expect("a number"));
        assert!(seqs.eq((1..=COUNT).map(|n| n + 7)));
        let text = list[COUNT as usize - 1]["after"].as_str().expect("a text");
        assert_eq!(text, format!("[{},\"{}\"]", COUNT - 1, "x".repeat(500)));

        // It hears between two of them that it is stopped.
        let cancel = Cancel::new();
        let mut out = Counts {
            stops: Some((10_000, cancel.clone())),
            ..Counts::default()
        };
        let stopped = write_changes(&mut out, &about(), (&changes, 7), &cancel);
        assert!(matches!(
            stopped,
            Err(WriteError::Stopped(Error::Cancelled))
        ));
        assert!(out.bytes.len() < 12_000, "{}", out.bytes.len());
    }

    #[test]
    fn a_full_disk_is_told_in_words() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        for (kind, code) in [
            (io::ErrorKind::StorageFull, "no_space"),
            (io::ErrorKind::QuotaExceeded, "no_space"),
            (io::ErrorKind::BrokenPipe, "write_failed"),
        ] {
            let path = folder.path().join(format!("{kind:?}"));
            let written = write_new(&path, |out| {
                // More than is kept in memory before it is written.
                out.write_all(&[b' '; 1 << 16])?;
                assert!(path.exists());
                Err(WriteError::Disk(kind.into()))
            });
            assert!(!path.exists(), "a part of it is left");
            let failure = Failure::of_download(written.expect_err("it fails"));
            assert_eq!(serde_json::to_value(failure.code()).expect("a code"), code);
            // The path is ours.
            let name = path.to_string_lossy();
            assert!(!failure.message().contains(&*name), "{failure}");
        }
    }
}
