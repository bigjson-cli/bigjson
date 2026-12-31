//! `change.*` and `container.find` (design spec, sections 10 and 12).
//!
//! A record is named by its place in the file, so a request that names one is right only for
//! the state of the file that its page has seen: see [`has_seen`].

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Place as At, Query};
use bigjson_core::error::Error;
use bigjson_core::limits::{CHANGE_LIST_MAX, CHANGE_TEXT_MAX_CHARS, MESSAGE_MAX_BYTES, MIB};
use bigjson_core::overlay::changes::{Action, Applied, Changes, Entry, NewChange, Step, What};
use bigjson_core::path;
use bigjson_core::record;
use serde::Serialize;

use super::filter::bulk_step;
use super::requests::Context;
use super::tab::{Call, Kind, Tab};
use super::windows::{bad_id, is_ahead};
use crate::failure::Failure;
use crate::files::convert::{first_that_fit, value_path};
use crate::files::pending::PendingNow;
use crate::files::{File, Files, NotOpen, Track, Waiter, not_open};
use crate::protocol::{
    BulkAction, BulkWhere, Change, ChangeAdd, ChangeAddAnswer, ChangeDiscard, ChangeEntry,
    ChangeList, ChangeListAnswer, ChangeRedo, ChangeRevert, ChangeSummary, ChangeUndo,
    ClientRequest, ContainerFind, ContainerFindAnswer, ContainerNamed, ContainerPath, Empty,
    FileId, PathStep, RecordId, SearchIn, ValuePath,
};

/// What the entries of a list may take of a message. The texts in them are cut, but not the
/// ways, which would lead to something else.
const LIST_MAX_BYTES: usize = (MESSAGE_MAX_BYTES - 2 * MIB) as usize;

/// How long a request waits for an index before it looks whether it was stopped.
const STOP_LOOK: Duration = Duration::from_millis(50);

/// `change.add`.
pub(super) async fn add(context: &Context, request: ChangeAdd) -> Result<(), Failure> {
    let ChangeAdd {
        file: id,
        change,
        rev,
    } = request;
    let _turn = context.tab.turn(Kind::Step).await;
    let app = Arc::clone(&context.app);
    // Asked now, before anything is read, and again when no other step can be made.
    let file = app.files.get(id)?;
    file.may_step()?;
    has_seen(&app.files, &context.call, &file, rev)?;
    // Held, so that it need not be opened again.
    let _track = match named(&change) {
        Some((container, record)) => {
            let record = record.map(record_id).transpose()?;
            Some(reached(context, id, container.clone(), record).await?)
        }
        None => None,
    };
    let (tab, call) = (Arc::clone(&context.tab), Arc::clone(&context.call));
    let make = move |file: &Arc<File>| {
        has_seen(&app.files, &call, file, rev)?;
        match change {
            Change::Bulk { view, action } => {
                let view = app.files.hub().view(&tab, view)?;
                if !Arc::ptr_eq(&view.file, file) {
                    return Err(not_open(NotOpen::List));
                }
                bulk_step(&view, &action, &call.cancel)
            }
            change => single_step(file, change, &call.cancel),
        }
    };
    step(context, id, make, |applied| ChangeAddAnswer {
        // Only the spacing would be another one. No change has this number.
        seq: applied.seq.unwrap_or(0),
        id: applied.id.map(|id| RecordId(id.to_string())),
    })
    .await
}

/// `change.undo`.
pub(super) async fn undo(context: &Context, request: ChangeUndo) -> Result<(), Failure> {
    let _turn = context.tab.turn(Kind::Step).await;
    let make = move |file: &Arc<File>| {
        // One of an older state becomes 0, which no change has.
        let first = file.pending_now().first_rev;
        Ok(match request.seq {
            Some(seq) => Step::UndoOf(seq.saturating_sub(first)),
            None => Step::Undo,
        })
    };
    step(context, request.file, make, |_| Empty {}).await
}

/// `change.redo`.
pub(super) async fn redo(context: &Context, request: ChangeRedo) -> Result<(), Failure> {
    plain_step(context, request.file, Step::Redo).await
}

/// `change.discard`.
pub(super) async fn discard(context: &Context, request: ChangeDiscard) -> Result<(), Failure> {
    plain_step(context, request.file, Step::Discard).await
}

/// `change.revert`.
pub(super) async fn revert(context: &Context, request: ChangeRevert) -> Result<(), Failure> {
    let _turn = context.tab.turn(Kind::Step).await;
    let app = Arc::clone(&context.app);
    let call = Arc::clone(&context.call);
    let make = move |file: &Arc<File>| {
        has_seen(&app.files, &call, file, request.rev)?;
        // One of an older state becomes 0, which no change has.
        let first = file.pending_now().first_rev;
        Ok(Step::Revert(request.seq.saturating_sub(first)))
    };
    step(context, request.file, make, |_| Empty {}).await
}

async fn plain_step(context: &Context, file: FileId, what: Step) -> Result<(), Failure> {
    let _turn = context.tab.turn(Kind::Step).await;
    step(context, file, move |_| Ok(what), |_| Empty {}).await
}

/// Makes a step, one after the other for each file, and answers in the moment in which the
/// step is seen.
async fn step<T: Serialize>(
    context: &Context,
    id: FileId,
    make: impl FnOnce(&Arc<File>) -> Result<Step, Failure> + Send + 'static,
    answer: impl FnOnce(&Applied) -> T + Send + 'static,
) -> Result<(), Failure> {
    let file = context.app.files.get(id)?;
    let own = file.turn_of_steps().await;
    let app = Arc::clone(&context.app);
    let (tab, call) = (Arc::clone(&context.tab), Arc::clone(&context.call));
    let work = &context.app.work;
    let made = work.run(&work.records, move || {
        let _own = own;
        let answer = |applied: &Applied| {
            tab.answer(&call, &answer(applied));
        };
        app.files.change(id, make, answer, &call.cancel)
    });
    let made = made.await?;
    context.note_change(&file, &made);
    made
}

/// The file of a request that names records, or changes of them, by what the page has seen.
pub(super) fn file_of_records(request: &ClientRequest) -> Option<FileId> {
    match request {
        ClientRequest::ChangeAdd(request) => Some(request.file),
        ClientRequest::ChangeRevert(request) => Some(request.file),
        ClientRequest::ContainerFind(request) => Some(request.file),
        _ => None,
    }
}

/// Notes which state of a file the page can know: the tab has a view on it. A view is there
/// only from the moment on in which its `view.open` was answered. Asked once, as soon as the
/// request has come: a page sends a change and closes the view behind it.
pub(super) fn note_seen(files: &Files, tab: &Tab, call: &Call, file: FileId) {
    let hub = files.hub();
    let Ok(file) = hub.file(file) else { return };
    let mut views = hub.views_of(&file).filter(|view| view.tab == tab.id);
    if views.next().is_some() {
        call.note_seen(&file);
    }
}

/// Whether the request is about this state of a file, and the state is still open. All others
/// name records of an older state, or of none, and the same id can be another record by now.
///
/// A view tells only what the page can know by now: its user may have chosen the record before the
/// file was read again. So `rev` counts, too, when the page sends it: that of the answer in which it
/// has seen the record. Each state begins above every number of the one before it, and the steps
/// that were made since do not matter.
///
/// # Errors
///
/// `not_open`.
fn has_seen(files: &Files, call: &Call, file: &Arc<File>, rev: Option<u64>) -> Result<(), Failure> {
    let is_open = files
        .get(file.id())
        .is_ok_and(|open| Arc::ptr_eq(&open, file));
    let is_of_this = rev.is_none_or(|rev| rev >= file.pending_now().first_rev);
    let has_seen = is_open && is_of_this && call.has_seen(file);
    has_seen
        .then_some(())
        .ok_or_else(|| not_open(NotOpen::List))
}

/// The container of a change, and the record in it that has to be there.
fn named(change: &Change) -> Option<(&ContainerPath, Option<&RecordId>)> {
    match change {
        Change::Set { container, id, .. }
        | Change::Rename { container, id, .. }
        | Change::Replace { container, id, .. }
        | Change::Duplicate { container, id }
        | Change::Delete { container, id } => Some((container, Some(id))),
        Change::Insert {
            container, after, ..
        } => Some((container, after.as_ref())),
        Change::Bulk { .. } => None,
    }
}

fn record_id(id: &RecordId) -> Result<record::RecordId, Failure> {
    id.0.parse().map_err(|_| bad_id(id))
}

/// Opens a container, and waits until its index knows whether the file has this record, and
/// without one until it knows the first: a new record at the start takes over what stands there.
/// Just after a save or a reload, or without a view of the container, it can be behind.
async fn reached(
    context: &Context,
    file: FileId,
    container: ContainerPath,
    record: Option<record::RecordId>,
) -> Result<Arc<Track>, Failure> {
    let (_, track) = context.track(file, container).await?;
    let from = match record.map(record::RecordId::file_offset) {
        Some(Some(offset)) => At::Record(offset),
        // It is behind no record of the file.
        Some(None) => return Ok(track),
        None => At::Offset(track.extent().span.start),
    };
    let (files, work) = (&context.app.files, &context.app.work);
    let mut waiter = Waiter::new(&track);
    let mut waits = files.hooks().index_waits.as_ref();
    loop {
        waiter.mark();
        let (container, cancel) = (Arc::clone(&track), context.call.cancel.clone());
        let ask = move || is_behind(&*container, from, &cancel);
        if !work.run(&work.records, ask).await? {
            return Ok(track);
        }
        if let Some(count) = waits.take() {
            count.fetch_add(1, Ordering::Relaxed);
        }
        let mut wait = std::pin::pin!(waiter.wait(files));
        loop {
            match tokio::time::timeout(STOP_LOOK, &mut wait).await {
                Ok(waited) => break waited?,
                Err(_) if context.call.cancel.is_cancelled() => {
                    return Err(Error::Cancelled.into());
                }
                Err(_) => {}
            }
        }
    }
}

/// Whether the index has to go on. Every other fault is told by the step itself. Blocks.
fn is_behind(container: &dyn Container, from: At, cancel: &Cancel) -> bool {
    let before = container.progress();
    let query = Query {
        from,
        direction: Direction::Forward,
        count: 1,
        inclusive: true,
    };
    match (container.records(&query, cancel), from) {
        (Err(error), At::Record(offset)) => is_ahead(&error, offset, before, container),
        (Ok(found), At::Offset(_)) => found.records.is_empty() && found.end == End::Pending,
        _ => false,
    }
}

/// The change of one record as the core takes it. Blocks.
fn single_step(file: &File, change: Change, cancel: &Cancel) -> Result<Step, Failure> {
    let (container, record, change) = match change {
        Change::Set {
            container,
            id,
            path,
            text,
        } => {
            let path = value_path(&path);
            // An empty way is the whole record.
            let change = if path.is_empty() {
                NewChange::Replace { text }
            } else {
                NewChange::Set { path, text }
            };
            (container, Some(id), change)
        }
        Change::Rename {
            container,
            id,
            path,
            to,
            nth,
        } => {
            let path = value_path(&path);
            (container, Some(id), NewChange::Rename { path, to, nth })
        }
        Change::Replace {
            container,
            id,
            text,
        } => (container, Some(id), NewChange::Replace { text }),
        Change::Insert {
            container,
            after,
            text,
        } => (container, after, NewChange::Insert { text }),
        Change::Duplicate { container, id } => (container, Some(id), NewChange::Duplicate),
        Change::Delete { container, id } => (container, Some(id), NewChange::Delete),
        Change::Bulk { .. } => return Err(Error::Fault.into()),
    };
    let record = record.as_ref().map(record_id).transpose()?;
    let track = file.track(&container, cancel)?;
    Ok(Step::Add {
        at: File::place(&track),
        record,
        change,
    })
}

/// `change.list`. Steps are held up only while the list is copied.
pub(super) async fn list(context: &Context, request: ChangeList) -> Result<(), Failure> {
    let _turn = context.tab.turn(Kind::Step).await;
    let file = context.app.files.get(request.file)?;
    let look = file.turn_of_looks().await;
    let own = file.turn_of_steps().await;
    let app = Arc::clone(&context.app);
    let (work, cancel) = (&context.app.work, context.call.cancel.clone());
    let answer = work.run(&work.records, move || {
        let _look = look;
        let read = |changes: &Changes, now: &PendingNow| (changes.copy(), now.clone());
        let (changes, now) = app.files.read_changes(request.file, read)?;
        drop(own);
        if let Some(gate) = &app.files.hooks().rests_gate {
            gate.wait(&cancel);
        }
        listed(&changes, &now, request.before, &cancel)
    });
    context.answer(&answer.await??);
    Ok(())
}

/// The newest changes below `before` that fit into an answer. Blocks: which of them rest, the
/// file can have to tell.
fn listed(
    changes: &Changes,
    now: &PendingNow,
    before: Option<u64>,
    cancel: &Cancel,
) -> Result<ChangeListAnswer, Failure> {
    let first = now.first_rev;
    let is_wanted = |entry: &Entry<'_>| before.is_none_or(|before| first + entry.seq < before);
    let all = changes.list().take_while(is_wanted).count();
    let newest = changes.list().rev().filter(is_wanted);
    let newest = newest
        .map(|entry| shown(&entry, first))
        .take(CHANGE_LIST_MAX);
    let mut entries = first_and_all_that_fit(newest, LIST_MAX_BYTES);
    let older = (all - entries.len()) as u64;
    entries.reverse();
    let numbers: Vec<u64> = entries.iter().map(|entry| entry.seq - first).collect();
    let resting = changes.resting(&numbers, cancel)?;
    for (entry, number) in entries.iter_mut().zip(numbers) {
        entry.rests = resting.contains(&number);
    }
    Ok(ChangeListAnswer {
        changes: entries,
        older: (older > 0).then_some(older),
        rev: now.rev,
        undoable: now.is_undoable,
        redoable: now.is_redoable,
    })
}

/// The first of these whatever it takes, and those behind it as long as all of them take at
/// most so many bytes. A change fitted into the message in which it came, so an answer is
/// never empty while there are some, and a page that asks for older ones comes to an end.
fn first_and_all_that_fit<T: Serialize>(
    mut entries: impl Iterator<Item = T>,
    most_bytes: usize,
) -> Vec<T> {
    let Some(first) = entries.next() else {
        return Vec::new();
    };
    let taken = serde_json::to_string(&first).map_or(0, |text| text.len());
    let (mut rest, _) = first_that_fit(entries, most_bytes.saturating_sub(taken));
    rest.insert(0, first);
    rest
}

/// `first`: see [`PendingNow::first_rev`].
pub(super) fn shown(entry: &Entry<'_>, first: u64) -> ChangeEntry {
    let container = shown_container(entry.container);
    // Only a bulk change has none.
    let id = RecordId(entry.record.map(|id| id.to_string()).unwrap_or_default());
    let number = entry.number;
    let what = match entry.what {
        What::Set {
            path,
            before,
            after,
        } => ChangeSummary::Set {
            container,
            id,
            number,
            path: shown_path(path),
            before: before.to_owned(),
            after: after.to_owned(),
        },
        What::Rename {
            path,
            before,
            after,
        } => ChangeSummary::Rename {
            container,
            id,
            number,
            path: shown_path(path),
            before: before.to_owned(),
            after: after.to_owned(),
        },
        What::Replace { before, after } => ChangeSummary::Replace {
            container,
            id,
            number,
            before: before.to_owned(),
            after: after.to_owned(),
        },
        What::Insert {
            after,
            is_copy: false,
        } => ChangeSummary::Insert {
            container,
            id,
            number,
            after: after.to_owned(),
        },
        What::Insert {
            after,
            is_copy: true,
        } => ChangeSummary::Duplicate {
            container,
            id,
            number,
            after: after.to_owned(),
        },
        What::Delete => ChangeSummary::Delete {
            container,
            id,
            number,
        },
        What::Bulk {
            action,
            label,
            count,
        } => ChangeSummary::Bulk {
            container,
            action: shown_action(action),
            scope: shown_scope(label),
            count,
        },
    };
    ChangeEntry {
        seq: first + entry.seq,
        rests: false,
        what,
    }
}

fn shown_step(step: &path::PathStep) -> PathStep {
    match step {
        path::PathStep::Position(position) => PathStep::Position(*position),
        path::PathStep::Key(key) => PathStep::Key(key.clone()),
    }
}

fn shown_path(path: &[path::PathStep]) -> ValuePath {
    ValuePath(path.iter().map(shown_step).collect())
}

fn shown_container(path: &path::ContainerPath) -> ContainerPath {
    ContainerPath(match path {
        path::ContainerPath::File => Vec::new(),
        path::ContainerPath::Inside { record, steps } => {
            let first = PathStep::Key(record.to_string());
            let steps = steps.iter().map(shown_step);
            std::iter::once(first).chain(steps).collect()
        }
    })
}

/// The texts are cut as those of all other changes.
fn shown_action(action: &Action) -> BulkAction {
    match action {
        Action::Set { path, text } => BulkAction::Set {
            path: cut(&path.to_string()),
            text: cut(text),
        },
        Action::Remove { path } => BulkAction::Remove {
            path: cut(&path.to_string()),
        },
        Action::Rename { path, to } => BulkAction::Rename {
            path: cut(&path.to_string()),
            to: cut(to),
        },
        Action::Delete => BulkAction::Delete {},
    }
}

/// The label is the `where` as [`bulk_step`] has written it.
fn shown_scope(label: &str) -> BulkWhere {
    let scope = serde_json::from_str(label).unwrap_or_else(|_| BulkWhere::Filter {
        text: label.to_owned(),
        within: Vec::new(),
    });
    match scope {
        BulkWhere::Filter { text, mut within } => {
            for link in &mut within {
                link.text = cut(&link.text);
                if let Some(SearchIn::Path(text) | SearchIn::Key(text)) = &mut link.search_in {
                    *text = cut(text);
                }
            }
            BulkWhere::Filter {
                text: cut(&text),
                within,
            }
        }
        scope @ BulkWhere::Schema { .. } => scope,
    }
}

fn cut(text: &str) -> String {
    match text.char_indices().nth(CHANGE_TEXT_MAX_CHARS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// `container.find`.
pub(super) async fn find(context: &Context, request: ContainerFind) -> Result<(), Failure> {
    let record = record_id(&request.record)?;
    let steps = value_path(&request.path);
    let Context { app, tab, call, .. } = context;
    let file = app.files.get(request.file)?;
    has_seen(&app.files, call, &file, request.rev)?;
    let track = reached(context, request.file, request.container, Some(record)).await?;
    let _turn = tab.turn(Kind::Record).await;
    let work = &app.work;
    let (of, cancel) = (Arc::clone(&file), call.cancel.clone());
    let found = work.run(&work.records, move || {
        let place = File::place(&track);
        let overlay = of.pending_now().overlay;
        overlay.path_in_file(&place, record, &steps, &cancel)
    });
    let found = found.await?.map_err(Failure::from);
    context.note_change(&file, &found);
    // The way leads to another list when the file was read again meanwhile.
    has_seen(&app.files, call, &file, request.rev)?;
    let found = found?.ok_or(Error::ContainerGone)?;
    context.answer(&ContainerFindAnswer {
        container: shown_container(&found),
    });
    Ok(())
}

/// `container.named`.
pub(super) async fn find_named(context: &Context, request: ContainerNamed) -> Result<(), Failure> {
    let ContainerNamed { file, name } = request;
    let Context { app, tab, call, .. } = context;
    let file = app.files.get(file)?;
    let _turn = tab.turn(Kind::Record).await;
    let work = &app.work;
    let (of, cancel) = (Arc::clone(&file), call.cancel.clone());
    let found = work.run(&work.records, move || of.named(name, &cancel));
    let found = found.await?;
    context.note_change(&file, &found);
    context.answer(&ContainerFindAnswer { container: found? });
    Ok(())
}

#[cfg(test)]
mod tests {
    use clap::Parser;
    use futures_util::FutureExt;
    use serde_json::{Value, json};

    use super::*;
    use crate::cli::Options;
    use crate::files::pending::{hold_steps, pretend_save};
    use crate::folders::Folders;
    use crate::server::App;
    use crate::server::testing::{Hooks, app, runtime, start_with};
    use crate::session::requests::Reader;

    /// After this time a test ends, whatever it waits for.
    const PATIENCE: Duration = Duration::from_secs(20);

    /// A page with a view on a file of one line, whose requests come from here.
    struct Page {
        reader: Reader,
        app: Arc<App>,
        tab: Arc<Tab>,
        file: Arc<File>,
        last_id: u64,
    }

    impl Page {
        async fn send(&mut self, op: &str, mut fields: Value) -> u64 {
            self.last_id += 1;
            (fields["id"], fields["op"]) = (self.last_id.into(), op.into());
            self.reader.receive(fields.to_string().into()).await;
            self.last_id
        }

        /// The answer to a request, which may be an error.
        async fn answer(&self, id: u64) -> Value {
            let answer = async {
                loop {
                    let text = self.tab.next().await.expect("the tab is open");
                    let message: Value = serde_json::from_str(&text).expect("JSON");
                    if message["re"] == id {
                        return message;
                    }
                }
            };
            let answer = tokio::time::timeout(PATIENCE, answer).await;
            answer.unwrap_or_else(|_| panic!("no answer to {id}"))
        }

        async fn ask(&mut self, op: &str, fields: Value) -> Value {
            let id = self.send(op, fields).await;
            self.answer(id).await
        }

        /// As if another tab had the file read again and nobody had looked for its steps.
        fn read_again(&self) -> Arc<File> {
            let files = &self.app.files;
            let read = files.read_again(self.file.id(), None, &Cancel::new());
            let new = read.expect("it is read").file;
            let gone = files.hub().replace_file(Arc::clone(&new));
            drop(gone.expect("it is open"));
            new
        }
    }

    fn with_page(test: impl AsyncFnOnce(&mut Page)) {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.jsonl");
        std::fs::write(&path, "1\n").expect("it is written");
        let options = Options::try_parse_from(["bigjson", "--port", "0"]);
        let options = options.expect("the options are right");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let runtime = runtime().expect("a runtime");
        runtime.block_on(async {
            let server = start_with(options, folders, Hooks::default()).await;
            let server = server.expect("it starts");
            let app = app(&server);
            let tab = app.files.hub().add_tab().expect("it runs");
            let file = app.files.open(&path, None).expect("it opens");
            let mut page = Page {
                reader: Reader::new(Arc::clone(&app), Arc::clone(&tab)),
                last_id: 0,
                app,
                tab,
                file,
            };
            let view = json!({ "file": page.file.id(), "container": [], "spec": null });
            page.ask("view.open", view).await;
            test(&mut page).await;
            drop(page);
            server.stop().await;
        });
    }

    async fn wait_until(what: &str, is_so: impl Fn() -> bool) {
        let wait = async {
            while !is_so() {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        let waited = tokio::time::timeout(PATIENCE, wait).await;
        waited.unwrap_or_else(|_| panic!("{what}: not in time"));
    }

    /// Whoever has to wait has asked before whether the page knows the records. Meanwhile
    /// another tab has the file read again.
    #[test]
    fn a_request_that_waits_is_asked_again_what_it_has_seen() {
        let delete = json!({ "kind": "delete", "container": [], "id": "0" });
        for (op, fields) in [
            ("change.add", json!({ "change": delete })),
            ("change.revert", json!({ "seq": 1 })),
        ] {
            with_page(async |page: &mut Page| {
                let mut fields = fields.clone();
                fields["file"] = json!(page.file.id());
                let old = Arc::clone(&page.file);
                let id = {
                    let _steps = hold_steps(&old);
                    let id = page.send(op, fields).await;
                    let turn = || old.turn_of_steps().now_or_never().is_none();
                    wait_until("the step", turn).await;
                    page.read_again();
                    id
                };
                assert_eq!(page.answer(id).await["code"], "not_open", "{op}");
                let new = page.app.files.get(old.id()).expect("it is open");
                assert_eq!(new.pending_now().count, 0, "{op}");
            });
        }
        with_page(async |page: &mut Page| {
            let work = Arc::clone(&page.app.work.records);
            let count = u32::try_from(work.available_permits()).expect("a few");
            let all = work.acquire_many(count).await.expect("they are there");
            let find = json!({ "file": page.file.id(), "container": [], "record": "0",
                "path": [] });
            let id = page.send("container.find", find).await;
            wait_until("the question", || page.tab.load().working == 1).await;
            page.read_again();
            drop(all);
            assert_eq!(page.answer(id).await["code"], "not_open");
        });
    }

    #[test]
    fn the_first_one_is_always_there() {
        let texts = ["\"\"", "a", "b", "c"].map(str::to_owned);
        // With their quotes 6, 3, 3 and 3 bytes, and a comma behind the later ones.
        for (most, count) in [(0, 1), (9, 1), (10, 2), (13, 2), (14, 3), (18, 4)] {
            let fit = first_and_all_that_fit(texts.iter().cloned(), most);
            assert_eq!(fit, texts[..count], "{most}");
        }
        assert!(first_and_all_that_fit(std::iter::empty::<String>(), 9).is_empty());
    }

    /// The container is not there. Whoever looked at the file would say so.
    #[test]
    fn a_change_while_saving_reads_nothing() {
        with_page(async |page: &mut Page| {
            let text = format!("\"{}\"", "x".repeat(MIB as usize - 2));
            let change = json!({ "kind": "replace", "container": ["0", "a"], "id": "0",
                "text": text });
            let change = json!({ "file": page.file.id(), "change": change });
            let file = Arc::clone(&page.file);
            {
                let _saving = pretend_save(&file);
                let refused = page.ask("change.add", change.clone()).await;
                assert_eq!(refused["code"], "saving");
            }
            let refused = page.ask("change.add", change).await;
            assert_eq!(refused["code"], "container_gone");
        });
    }

    #[test]
    fn a_label_that_cannot_be_read_is_shown() {
        let long = "x".repeat(CHANGE_TEXT_MAX_CHARS + 1);
        let shown = format!("{}…", "x".repeat(CHANGE_TEXT_MAX_CHARS));
        let filter = |text: &str| BulkWhere::Filter {
            text: text.to_owned(),
            within: Vec::new(),
        };
        let label = serde_json::to_string(&filter(&long)).expect("it can be written");
        assert_eq!(shown_scope(&label), filter(&shown));
        assert_eq!(shown_scope(&long), filter(&shown));
        assert_eq!(cut(&long[1..]), long[1..]);
    }
}
