//! `change.*` and `container.find` (design spec, sections 10 and 12).
//!
//! A record is named by its place in the file, so a request that names one is right only for
//! the state of the file that its page has seen: see [`has_seen`].

use std::sync::Arc;
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, Place as At, Query};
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
use crate::files::{File, Files, Track, Waiter, not_open};
use crate::protocol::{
    BulkAction, BulkWhere, Change, ChangeAdd, ChangeAddAnswer, ChangeDiscard, ChangeEntry,
    ChangeList, ChangeListAnswer, ChangeRedo, ChangeRevert, ChangeSummary, ChangeUndo,
    ContainerFind, ContainerFindAnswer, ContainerPath, Empty, FileId, PathStep, RecordId,
    ValuePath,
};

/// What the entries of a list may take of a message. The texts in them are cut, but not the
/// ways, which would lead to something else.
const LIST_MAX_BYTES: usize = (MESSAGE_MAX_BYTES - 2 * MIB) as usize;

/// How long a request waits for an index before it looks whether it was stopped.
const STOP_LOOK: Duration = Duration::from_millis(50);

/// `change.add`.
pub(super) async fn add(context: &Context, request: ChangeAdd) -> Result<(), Failure> {
    let ChangeAdd { file: id, change } = request;
    let _turn = context.tab.turn(Kind::Step).await;
    let app = Arc::clone(&context.app);
    // Asked now, before anything is read, and again when no other step can be made.
    let file = app.files.get(id)?;
    file.may_step()?;
    has_seen(&app.files, &context.tab, &context.call, &file)?;
    // Held, so that it need not be opened again.
    let _track = match named(&change) {
        Some((container, record)) => {
            let offset = match record {
                Some(record) => record_id(record)?.file_offset(),
                None => None,
            };
            Some(reached(context, id, container.clone(), offset).await?)
        }
        None => None,
    };
    let (tab, call) = (Arc::clone(&context.tab), Arc::clone(&context.call));
    let make = move |file: &Arc<File>| {
        has_seen(&app.files, &tab, &call, file)?;
        match change {
            Change::Bulk { view, action } => {
                let view = app.files.hub().view(&tab, view)?;
                if !Arc::ptr_eq(&view.file, file) {
                    return Err(not_open("list"));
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
    plain_step(context, request.file, Step::Undo).await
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
    let (tab, call) = (Arc::clone(&context.tab), Arc::clone(&context.call));
    // The numbers begin again with each state of the file.
    let make = move |file: &Arc<File>| {
        has_seen(&app.files, &tab, &call, file)?;
        Ok(Step::Revert(request.seq))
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

/// Whether the page can know the records of this state of a file: the tab has a view on it, and
/// had the answer to its `view.open` before it sent the request. All others name records of an
/// older state, or of none, and the same id can be another record by now.
///
/// # Errors
///
/// `not_open`.
fn has_seen(files: &Files, tab: &Tab, call: &Call, file: &File) -> Result<(), Failure> {
    let hub = files.hub();
    let mut views = hub.views_of(file).filter(|view| view.tab == tab.id);
    let has_seen = views.any(|view| call.came_after_answer_to(view.opened_by));
    has_seen.then_some(()).ok_or_else(|| not_open("list"))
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

/// Opens a container, and waits until its index knows whether a record starts at `offset`:
/// just after a save or a reload it can be behind.
async fn reached(
    context: &Context,
    file: FileId,
    container: ContainerPath,
    offset: Option<u64>,
) -> Result<Arc<Track>, Failure> {
    let (_, track) = context.track(file, container).await?;
    let Some(offset) = offset else {
        return Ok(track);
    };
    let (files, work) = (&context.app.files, &context.app.work);
    let mut waiter = Waiter::new(&track);
    loop {
        waiter.mark();
        let (container, cancel) = (Arc::clone(&track), context.call.cancel.clone());
        let ask = move || is_behind(&*container, offset, &cancel);
        if !work.run(&work.records, ask).await? {
            return Ok(track);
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
fn is_behind(container: &dyn Container, offset: u64, cancel: &Cancel) -> bool {
    let before = container.progress();
    let query = Query {
        from: At::Record(offset),
        direction: Direction::Forward,
        count: 1,
        inclusive: true,
    };
    let found = container.records(&query, cancel);
    found.is_err_and(|error| is_ahead(&error, offset, before, container))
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
        } => {
            let path = value_path(&path);
            (container, Some(id), NewChange::Rename { path, to })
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

/// `change.list`.
pub(super) async fn list(context: &Context, request: ChangeList) -> Result<(), Failure> {
    let _turn = context.tab.turn(Kind::Step).await;
    let file = context.app.files.get(request.file)?;
    let own = file.turn_of_steps().await;
    let app = Arc::clone(&context.app);
    let work = &context.app.work;
    let answer = work.run(&work.records, move || {
        let _own = own;
        app.files.read_changes(request.file, |changes, now| {
            listed(changes, now, request.before)
        })
    });
    context.answer(&answer.await??);
    Ok(())
}

/// The newest changes below `before` that fit into an answer.
fn listed(changes: &Changes, now: &PendingNow, before: Option<u64>) -> ChangeListAnswer {
    let is_wanted = |entry: &Entry<'_>| before.is_none_or(|before| entry.seq < before);
    let all = changes.list().take_while(is_wanted).count();
    let newest = || {
        let entries = changes.list().rev().filter(is_wanted);
        entries.map(|entry| shown(&entry)).take(CHANGE_LIST_MAX)
    };
    let (mut entries, _) = first_that_fit(newest(), LIST_MAX_BYTES);
    if entries.is_empty() {
        // It fitted into the message in which it came.
        entries.extend(newest().next());
    }
    let older = (all - entries.len()) as u64;
    entries.reverse();
    ChangeListAnswer {
        changes: entries,
        older: (older > 0).then_some(older),
        rev: now.rev,
        undoable: now.is_undoable,
        redoable: now.is_redoable,
    }
}

fn shown(entry: &Entry<'_>) -> ChangeEntry {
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
        seq: entry.seq,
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
    let app = &context.app;
    has_seen(
        &app.files,
        &context.tab,
        &context.call,
        &*app.files.get(request.file)?,
    )?;
    let (file, track) = context.track(request.file, request.container).await?;
    let steps = value_path(&request.path);
    let cancel = context.call.cancel.clone();
    let _turn = context.tab.turn(Kind::Record).await;
    // Once more: this is the state that is asked.
    has_seen(&app.files, &context.tab, &context.call, &file)?;
    let work = &app.work;
    let of = Arc::clone(&file);
    let found = work.run(&work.records, move || {
        let place = File::place(&track);
        let overlay = of.pending_now().overlay;
        overlay.path_in_file(&place, record, &steps, &cancel)
    });
    let found = found.await?.map_err(Failure::from);
    context.note_change(&file, &found);
    let found = found?.ok_or(Error::ContainerGone)?;
    context.answer(&ContainerFindAnswer {
        container: shown_container(&found),
    });
    Ok(())
}
