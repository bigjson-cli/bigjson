//! `bulk.preview` and `changes.export` (design spec, sections 10 and 12).

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Place};
use bigjson_core::error::Error;
use bigjson_core::limits::{BULK_PREVIEW_RECORDS, PREVIEW_RECORDS_MAX};
use bigjson_core::overlay::changes::{Trial, Tried};
use bigjson_core::overlay::{Current, Look as How, Mark};
use bigjson_core::pass::Filtered;
use bigjson_core::rows::{Row, RowOf, RowPlace, RowSearch};
use bigjson_core::span::Span;

use super::analyze::until_replaced;
use super::filter::{Held, action_of};
use super::message::bad_request;
use super::query::{Gone, LOOK_INTERVAL, Time, known, place_of};
use super::requests::Context;
use super::tab::Holder;
use crate::failure::Failure;
use crate::files::pending::refused;
use crate::files::{Files, Moment, View, lock};
use crate::protocol::{
    BulkAction, BulkPreview, BulkPreviewAnswer, BulkSample, ChangesExport, RecordId,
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
    let answer = || {
        // Behind the search: it can have waited for the pass.
        let count = pass.count();
        BulkPreviewAnswer {
            count: count.matched,
            complete: count.done,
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
        let search = RowSearch::new(&self.held.pass, from, Direction::Forward, true);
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
                if let Some(failure) = self.files.index_failure(&self.view.track) {
                    return Err(failure);
                }
                std::thread::sleep(LOOK_INTERVAL);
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
                let now = match laid.now(record, How::Whole, cancel) {
                    // The change leaves it as it is, and so does this.
                    Err(Error::TooLarge { .. }) => laid.now(record, How::Beginning, cancel)?,
                    now => now?,
                };
                let text = match now {
                    Some(now) => now.text,
                    None => {
                        // Whoever finds a record that matches has seen its end.
                        let span = record.text().ok_or(Error::Fault)?;
                        Current::new(track.bytes(), span, Arc::default())
                    }
                };
                let number = match record.number.exact() {
                    Some(number) => Some(number),
                    None => self.number_of(row)?,
                };
                (text, number)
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

    /// The number that the index has come to know since the pass has found the record.
    fn number_of(&self, row: &Row) -> Result<Option<u64>, Error> {
        let of = (&*self.view.track as &dyn Container, &*self.moment.laid);
        let found = known(of, (place_of(row), true), 1, &self.is_gone)?;
        let row = found.and_then(|found| found.rows.into_iter().next());
        Ok(row.and_then(|row| match row.of {
            RowOf::File(record) => record.number.exact(),
            RowOf::New(_) => None,
        }))
    }
}

/// `changes.export`.
pub(super) async fn export(_context: &Context, _request: ChangesExport) -> Result<(), Failure> {
    Err(Failure::not_yet())
}
