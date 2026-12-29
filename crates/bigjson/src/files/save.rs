//! Save of an open file (design spec, section 11).
//!
//! The core writes the new file and gives it its name. This is what is around it: who may
//! save when, what the tabs are told, and how the new file takes the place of the old one here.
//!
//! # What is held when
//!
//! | Until | Held |
//! |---|---|
//! | the save is noted | the steps of the file: the step that is being made ends first |
//! | the last moment | nothing. [`Saving`] refuses all steps, closes and reloads |
//! | the new file is in the hub | `in_one_step` and the steps: the session stays the one it is |
//!
//! The hub is taken only when the file has its name. So a disk that hangs there holds up no
//! window and no other file.
//!
//! # After the rename
//!
//! From then on the changes are in the file, whatever happens. So nothing that goes wrong is a
//! failure of the save, and the old state never comes back with its changes. When the new file
//! cannot be taken in, it is read from its path; when that fails, too, it is closed.
//!
//! Save as goes the same way with another [`Goal`]: see [`save_as`](super::save_as).

use std::cell::Cell;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLockReadGuard, Weak, mpsc};
use std::time::{Duration, Instant};

use bigjson_core::cancel::Cancel;
use bigjson_core::error::Error;
use bigjson_core::limits::PROGRESS_EVENTS_PER_SECOND;
use bigjson_core::overlay::changes::Overlay;
use bigjson_core::save::{
    LastLook, NewContent, SaveHow, SaveStep, SaveWatch, Unwatched, Written, save, save_as,
};
use bigjson_core::source::SourceFile;
use bigjson_text::saving as texts;

use super::hub::Gone;
use super::pending::{NoStep, PendingNow, Saving, saving};
use super::restore::{Moved, no_handles};
use super::save_as::{Taken, Target, kind_to_name};
use super::{File, FileHandle, Files, ReadAgain, Reading, lock, not_open, threads};
use crate::browse::shown_path;
use crate::failure::Failure;
use crate::protocol::{Anchor, ErrorCode, FileId, RecordId, SaveLate, SaveProgress, ServerEvent};
use crate::server::testing::Clock;
use crate::server::work::internal;
use crate::session::saved::Current;
use crate::session::tab::Event;

mod moves;
mod places;
#[cfg(test)]
mod tests;

use moves::Moves;
use places::{Noted, Places};

/// Whether somebody has run the tests of Save on this system. Without that, the user is led to
/// Save as.
const IS_SAVE_TRIED: bool = !cfg!(windows);

/// The time between two events about the progress of a save. A fifth longer than the limit
/// asks, because the network can bring two events closer together.
const EVENT_INTERVAL: Duration = Duration::from_millis(1_200 / PROGRESS_EVENTS_PER_SECOND as u64);

/// So long after a save the old file is looked at once more: another program can still write
/// to it, and nobody would see that.
const LATE_LOOK_AFTER: Duration = Duration::from_secs(10);

/// So long the end of a file waits for that look when the file ends earlier. A look takes no
/// time, but for a disk that does not answer.
const LATE_WAIT: Duration = Duration::from_millis(50);

/// Views and stages can change while it is worked out where they lead. After so many rounds
/// what is still not known stays so: nothing is worked out under the hub.
const ROUNDS_MAX: usize = 8;

/// So many times a file is read again for a session that is another one each time.
const SESSIONS_MAX: usize = 8;

/// What a view wants to have translated: the last `view.hint`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Hinted {
    pub anchor: Option<RecordId>,
    pub keep: Vec<RecordId>,
}

/// A file that was saved, with the anchors of each tab.
pub(crate) struct Saved {
    pub file: Arc<File>,
    /// By the number of the tab.
    pub anchors: Vec<(u64, Vec<Anchor>)>,
}

impl Saved {
    /// One for each view of a tab on the file.
    pub fn anchors_of(&self, tab: u64) -> Vec<Anchor> {
        let mut all = self.anchors.iter();
        let own = all.find(|(of, _)| *of == tab);
        own.map(|(_, anchors)| anchors.clone()).unwrap_or_default()
    }
}

/// What the tabs have heard of a save.
#[derive(Default)]
struct Told {
    /// That it runs.
    begin: Cell<bool>,
    /// How it has ended.
    end: Cell<bool>,
}

/// Where a save writes to.
pub(super) enum Goal {
    /// `force`: also when the file has grown since it was opened.
    InPlace {
        force: bool,
    },
    As(Target),
}

/// Held from the last moment of a save until the new file is in the hub.
struct Held<'a> {
    _step: RwLockReadGuard<'a, ()>,
    _steps: NoStep<'a>,
}

/// What a save goes on with when the file has its name.
struct Named<'a> {
    old: &'a Arc<File>,
    /// The bytes that were saved over.
    source: Arc<SourceFile>,
    overlay: Arc<Overlay>,
    /// `None`: a fault of ours came behind the rename.
    written: Option<Written>,
    places: Places,
    handle: Option<FileHandle>,
    /// Its new path, when it has another one.
    taken: Option<Taken<'a>>,
}

/// Tells who watches a save, and knows whether the file has its name.
struct Watched<'a> {
    watch: &'a dyn SaveWatch,
    has_name: AtomicBool,
}

impl SaveWatch for Watched<'_> {
    fn before(&self, step: SaveStep) -> io::Result<()> {
        if matches!(step, SaveStep::SyncFolder | SaveStep::LookBack) {
            self.has_name.store(true, Ordering::Release);
        }
        self.watch.before(step)
    }

    fn wait(&self, time: Duration) {
        self.watch.wait(time);
    }

    fn free_space(&self) -> Option<u64> {
        self.watch.free_space()
    }
}

/// When the tabs are told how far a save is.
struct Pace {
    clock: Option<Clock>,
    begun: Instant,
    told: Duration,
}

impl Pace {
    fn new(clock: Option<Clock>) -> Self {
        let mut pace = Self {
            clock,
            begun: Instant::now(),
            told: Duration::ZERO,
        };
        pace.told = pace.now();
        pace
    }

    fn now(&self) -> Duration {
        let clock = self.clock.as_ref();
        clock.map_or_else(|| self.begun.elapsed(), Clock::now)
    }

    fn is_due(&mut self) -> bool {
        let now = self.now();
        let is_due = now.saturating_sub(self.told) >= EVENT_INTERVAL;
        if is_due {
            self.told = now;
        }
        is_due
    }
}

fn progress(file: FileId, (written, total): (u64, u64)) -> SaveProgress {
    SaveProgress {
        file,
        written,
        total,
        done: false,
        failed: false,
        anchors: None,
    }
}

impl File {
    /// Whether a save of it runs.
    pub(crate) fn is_saving(&self) -> bool {
        self.pending_now().saving.is_some()
    }

    /// Whether a save can begin. Asked before anything is waited for.
    ///
    /// # Errors
    ///
    /// `saving`.
    pub(crate) fn may_begin_to_save(&self) -> Result<(), Failure> {
        if self.is_saving() {
            Err(saving())
        } else {
            Ok(())
        }
    }
}

impl Files {
    /// Writes the file and puts the new one into its place. `force`: also when it has grown
    /// since it was opened. `noted` is called when no step can come any more that is not
    /// refused. `answer` is called once, however it ends: with the new file in one step with
    /// the events, or with the reason why it was not saved. Then nothing has changed.
    /// Blocks for as long as it takes to write the file.
    ///
    /// The reasons: `not_open`, `saving`, `busy`, and those of [`bigjson_core::save::save`].
    pub(crate) fn save_file(
        &self,
        id: FileId,
        force: bool,
        noted: impl FnOnce(),
        answer: impl FnOnce(Result<&Saved, &Failure>),
        cancel: &Cancel,
    ) {
        self.save_to(id, &Goal::InPlace { force }, noted, answer, cancel);
    }

    /// [`save_file`](Self::save_file) with any goal.
    pub(super) fn save_to(
        &self,
        id: FileId,
        goal: &Goal,
        noted: impl FnOnce(),
        answer: impl FnOnce(Result<&Saved, &Failure>),
        cancel: &Cancel,
    ) {
        let told = Told::default();
        let mut answer = Some(answer);
        let work = || self.save_noted(id, goal, noted, &told, &mut answer, cancel);
        let ended = catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err(internal()));
        if let Err(failure) = ended {
            tracing::debug!("A file was not saved: {:?}", failure.code);
            // First, so that the tab that asked hears the reason.
            if let Some(answer) = answer.take() {
                answer(Err(&failure));
            }
            self.tell_not_saved(id, &told);
        }
    }

    /// `save.progress` for a save that has failed, if the tabs know of it.
    fn tell_not_saved(&self, id: FileId, told: &Told) {
        if told.begin.get() && !told.end.replace(true) {
            self.hub()
                .tell_all(&Event::new(ServerEvent::SaveProgress(SaveProgress {
                    done: true,
                    failed: true,
                    ..progress(id, (0, 0))
                })));
        }
    }

    fn save_noted(
        &self,
        id: FileId,
        goal: &Goal,
        noted: impl FnOnce(),
        told: &Told,
        answer: &mut Option<impl FnOnce(Result<&Saved, &Failure>)>,
        cancel: &Cancel,
    ) -> Result<(), Failure> {
        loop {
            let file = self.get(id)?;
            let (now, saving) = file.begin_save(cancel)?;
            // Read again while this waited for a step: nobody sees that state any more.
            if !self.is_open_state(&file) {
                continue;
            }
            noted();
            // Under another name the user wants a copy.
            if now.count == 0 && matches!(goal, Goal::InPlace { .. }) {
                return self.save_nothing(&file, saving, told, answer);
            }
            let named = self.write(&file, &now, goal, told, cancel);
            // Not as long as `write` runs: the reason is told when the next save can begin.
            let (named, held) = named?;
            return self.take_saved_in(named, held, saving, told, answer);
        }
    }

    /// Nothing is pending: the file stays as it is. For the pages it ends as every save.
    fn save_nothing(
        &self,
        file: &Arc<File>,
        saving: Saving<'_>,
        told: &Told,
        answer: &mut Option<impl FnOnce(Result<&Saved, &Failure>)>,
    ) -> Result<(), Failure> {
        let gone = {
            let mut hub = self.hub();
            hub.file(file.id())?;
            // Under the hub, where a step would be shown.
            drop(saving);
            let views = hub.views_of(file);
            let anchors = moves::by_tab(views.map(|view| (view.tab, moves::as_it_is(view))));
            let gone = hub.end_views_of(file);
            let saved = Saved {
                file: Arc::clone(file),
                anchors,
            };
            self.tell_saved(&hub, &saved, told, answer);
            gone
        };
        drop(gone);
        Ok(())
    }

    /// The answer, and the end of the save for each tab. The caller holds the hub.
    fn tell_saved(
        &self,
        hub: &super::Hub,
        saved: &Saved,
        told: &Told,
        answer: &mut Option<impl FnOnce(Result<&Saved, &Failure>)>,
    ) {
        if let Some(answer) = answer.take() {
            answer(Ok(saved));
        }
        told.end.set(true);
        let (id, size) = (saved.file.id(), lock(&saved.file.shown).size);
        hub.tell_each(|tab| {
            Event::new(ServerEvent::SaveProgress(SaveProgress {
                done: true,
                anchors: Some(saved.anchors_of(tab)),
                ..progress(id, (size, size))
            }))
        });
    }

    /// Why a file cannot be saved in its place now. Looks at the disk, and tells the tabs what
    /// it finds. Blocks.
    fn may_be_saved(&self, file: &Arc<File>, force: bool) -> Result<(), Failure> {
        if !self.hooks().save_is_tried.unwrap_or(IS_SAVE_TRIED) {
            let text = texts::NEVER_TRIED.clone();
            return Err(Failure::said(ErrorCode::CannotReplace, text));
        }
        {
            let _step = self.in_one_step();
            if let Some(why) = self.no_place_to_save(file) {
                return Err(why);
            }
        }
        self.look_now(file);
        self.has_not_changed(file, force)
    }

    /// The same for what the last look at the disk has found.
    fn has_not_changed(&self, file: &File, force: bool) -> Result<(), Failure> {
        if file.is_known_lost() {
            return Err(Error::Changed.into());
        }
        if !force && file.grown.load(Ordering::Acquire) > 0 {
            let text = texts::still_growing(file.name());
            return Err(Failure::said(ErrorCode::Busy, text));
        }
        Ok(())
    }

    /// Writes the new file and gives it the name. After an error nothing has changed.
    fn write<'a>(
        &'a self,
        file: &'a Arc<File>,
        now: &PendingNow,
        goal: &Goal,
        told: &Told,
        cancel: &Cancel,
    ) -> Result<(Named<'a>, Held<'a>), Failure> {
        match goal {
            Goal::InPlace { force } => self.may_be_saved(file, *force)?,
            Goal::As(target) => self.may_be_saved_as(file, &target.path)?,
        }
        let handles = self.hooks().handles.as_ref();
        let handle = handles.map(|handles| handles.take().ok_or_else(no_handles));
        let handle = handle.transpose()?;
        let grown = file.grown.load(Ordering::Acquire);
        let source = Arc::clone(&lock(&file.disk).source);
        let overlay = Arc::clone(&now.overlay);
        let size = overlay.size_after(source.identity().size);

        // The other tabs say on this where they are.
        let id = file.id();
        let tell = |of: (u64, u64)| {
            self.hub()
                .tell_all(&Event::new(ServerEvent::SaveProgress(progress(id, of))));
        };
        told.begin.set(true);
        tell((0, size));
        let mut pace = Pace::new(self.hooks().clock.clone());
        let mut progress = |written, total| {
            if pace.is_due() {
                tell((written, total));
            }
        };

        let places = Mutex::new(Places::default());
        let mut held = None;
        let mut taken = None;
        let mut refusal = None;
        let mut last_moment = || {
            let step = self.in_one_step();
            let steps = file.steps_of_save();
            // Whether somebody has stopped it, the writer asks itself after this.
            let refused = match goal {
                _ if !self.is_open_state(file) => Some(not_open(super::NotOpen::File)),
                Goal::InPlace { .. } => self.no_place_to_save(file),
                Goal::As(target) => {
                    let looked = self.may_take(file, &target.path);
                    let took = looked.and_then(|()| self.take(&target.path, file));
                    took.map(|it| taken = Some(it)).err()
                }
            };
            if refused.is_some() {
                refusal = refused;
                return Err(Error::Cancelled);
            }
            held = Some(Held {
                _step: step,
                _steps: steps,
            });
            Ok(())
        };
        let watch = Watched {
            watch: self.hooks().save_watch.as_deref().unwrap_or(&Unwatched),
            has_name: AtomicBool::new(false),
        };
        let threads = std::num::NonZeroUsize::new(threads()).unwrap_or(std::num::NonZeroUsize::MIN);
        let new = NewContent {
            source: &source,
            kind: super::to_core(file.kind),
            edits: Box::new(Noted {
                edits: overlay.edits(threads),
                places: &places,
            }),
            size,
            may_grow: matches!(goal, Goal::InPlace { force: true })
                && file.lines.is_some()
                && !overlay.needs_last_record(),
            wanted: &[],
        };
        let how = SaveHow {
            progress: &mut progress,
            last_moment: &mut last_moment,
            watch: &watch,
            cancel,
        };
        let ended = catch_unwind(AssertUnwindSafe(|| match goal {
            Goal::InPlace { .. } => save(&file.path, new, how),
            Goal::As(Target { path, overwrite }) => {
                // The path of the file itself is a target only when nothing is there.
                let overwrite = *overwrite && *path != file.path;
                save_as(path, overwrite, new, how)
            }
        }));
        let written = match ended {
            Ok(Ok(written)) => Ok(Some(written)),
            Ok(Err(error)) => Err(refusal.unwrap_or_else(|| error.into())),
            // The changes are in the file, so this is no failure any more.
            Err(_) if watch.has_name.load(Ordering::Acquire) => Ok(None),
            Err(_) => Err(internal()),
        };
        let places = places
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match (written, held) {
            (Ok(written), Some(held)) => Ok((
                Named {
                    old: file,
                    source,
                    overlay,
                    written,
                    places,
                    handle,
                    taken,
                },
                held,
            )),
            // The writer asks for the last moment before it gives the file its name.
            (Ok(_), None) => Err(internal()),
            (Err(failure), held) => {
                drop(held);
                Err(self.why_not_saved(file, goal, grown, failure))
            }
        }
    }

    /// What the writer has found is looked at again, and told to the tabs before the reason:
    /// the file can have grown, or it is another one. `grown`: how often it had grown before.
    fn why_not_saved(
        &self,
        file: &Arc<File>,
        goal: &Goal,
        grown: u64,
        failure: Failure,
    ) -> Failure {
        match failure.code {
            ErrorCode::Changed => {
                self.look_now(file);
                if let Goal::InPlace { force } = goal
                    && let Err(failure) = self.has_not_changed(file, *force)
                {
                    return failure;
                }
                // Something in it is not as it was when the changes were made, and neither its
                // size nor its time tells it. With growth it can also be that the writer took
                // the time of new lines for that of another change: the next save tries again.
                if file.grown.load(Ordering::Acquire) == grown {
                    self.has_changed(file);
                }
            }
            ErrorCode::Cancelled | ErrorCode::NotOpen | ErrorCode::CannotReplace => {}
            // Another file can have the name now.
            _ => self.check(file),
        }
        failure
    }

    /// The file has its name: the new one takes the place of the old one here, and the tabs
    /// are told. The only error is that it was closed meanwhile.
    fn take_saved_in(
        &self,
        mut named: Named<'_>,
        held: Held<'_>,
        saving: Saving<'_>,
        told: &Told,
        answer: &mut Option<impl FnOnce(Result<&Saved, &Failure>)>,
    ) -> Result<(), Failure> {
        let old = named.old;
        // Nobody else opens the new path until the new file is in the hub.
        let taken = named.taken.take();
        let to = taken.as_ref().map(|taken| &*taken.path);
        let saving = Cell::new(Some(saving));
        let work = || self.try_to_take_saved_in((named, to), held, &saving, told, answer);
        match catch_unwind(AssertUnwindSafe(work)) {
            Ok(ended) => ended,
            // A fault of ours. The changes are in the file, so this must not end as a save that
            // has failed.
            Err(_) if told.end.get() => Ok(()),
            Err(_) if self.is_open_state(old) => {
                self.close_saved((old, to), internal(), &saving, told, answer)
            }
            Err(_) => {
                let hub = self.hub();
                let saved = Saved {
                    file: hub.file(old.id)?,
                    anchors: Vec::new(),
                };
                self.tell_saved(&hub, &saved, told, answer);
                hub.tell_files();
                Ok(())
            }
        }
    }

    fn try_to_take_saved_in(
        &self,
        (named, to): (Named<'_>, Option<&Path>),
        held: Held<'_>,
        saving: &Cell<Option<Saving<'_>>>,
        told: &Told,
        answer: &mut Option<impl FnOnce(Result<&Saved, &Failure>)>,
    ) -> Result<(), Failure> {
        let Named {
            old,
            source,
            overlay,
            written,
            places,
            handle,
            ..
        } = named;
        let clock = self.hooks().clock.clone();
        // Under another name nothing is lost: what comes late is in the old file.
        let late = to
            .is_none()
            .then(|| Late::of(old, &source, written.as_ref(), clock));
        let late = late.flatten().map(|late| self.note_late(late));
        // Piped data is another thing: its reading ends with this, and its copy goes.
        let is_cut_off = || to.is_some() && self.is_cut_off(old, &source);
        let mut moves = Moves::new(old, &overlay, places);
        let made = written.map(|written| self.file_of_written((old, to), written, handle));
        let made = made.unwrap_or_else(|| Err(internal()));
        let mut held = Some(held);
        let mut read = match made {
            Ok(read) => read,
            Err(failure) => {
                tracing::warn!("A saved file is read again: {failure}");
                // This looks for the session itself. No step, close or reload can come: the
                // save still runs.
                held = None;
                match self.read_saved(old, to) {
                    Ok(read) => read,
                    Err(failure) => {
                        return self.close_saved((old, to), failure, saving, told, answer);
                    }
                }
            }
        };
        for _ in 0..SESSIONS_MAX {
            let now = held.take().unwrap_or_else(|| Held {
                _step: self.in_one_step(),
                _steps: old.steps_of_save(),
            });
            let mut swap = |hub: &super::Hub, saved: &Saved| {
                self.tell_saved(hub, saved, told, answer);
            };
            let session = read.session.clone();
            // Until the state has the lists where they are now, too.
            let turn = session.as_ref().map(|it| it.trees_turn());
            let ended = self.put_in_place(&mut moves, &read, (saving, is_cut_off()), &mut swap)?;
            let Some(gone) = ended else {
                // A session was made from the open files while this one was read.
                drop(turn);
                drop(now);
                read = match self.read_saved(old, to) {
                    Ok(read) => read,
                    Err(failure) => {
                        return self.close_saved((old, to), failure, saving, told, answer);
                    }
                };
                continue;
            };
            // Of those that nobody has looked for, nobody knows where they are.
            read.moved = Moved::to(moves.into_lists());
            if to.is_some() {
                self.remember_new(old, &read);
            } else {
                Self::remember_again(&read, None);
            }
            if let Some(current) = &read.session {
                Self::take_wanted(current, &read.file);
            }
            drop(turn);
            if to.is_some() {
                self.tell_missing(&self.hub());
            }
            drop(now);
            if to.is_some() {
                self.leave_old_path(old);
            }
            self.let_go_of_saved(gone);
            self.start_again(&read.file);
            self.look_for_what_is_late(late);
            return Ok(());
        }
        self.close_saved((old, to), internal(), saving, told, answer)
    }

    /// The new state of a file that the writer has left open. Blocks.
    fn file_of_written(
        &self,
        (old, to): (&Arc<File>, Option<&Path>),
        written: Written,
        handle: Option<FileHandle>,
    ) -> Result<ReadAgain, Failure> {
        let session = self.current();
        let make = || {
            self.saved_fault()?;
            if let Some(path) = to {
                let kind = kind_to_name(&written.source, path, old);
                let reading = Reading {
                    handle,
                    ..Self::reading_of_new(old, path, kind, session.as_ref())
                };
                return self.file_of(reading, written.source, written.lines, &Cancel::new());
            }
            let reading = Reading {
                id: old.id,
                path: &old.path,
                real: &old.path,
                kind: Some(old.kind),
                given: old.given.clone(),
                session: session.clone().zip(old.seat()),
                // What is kept is about the old bytes. The identity does not always say so: a
                // save can change neither size nor time nor the ends, or look like growth.
                is_anew: true,
                // It goes on after the old one when it takes its place.
                rev: 0,
                handle,
            };
            self.file_of(reading, written.source, written.lines, &Cancel::new())
        };
        let (file, _) = catch_unwind(AssertUnwindSafe(make)).unwrap_or_else(|_| Err(internal()))?;
        Ok(ReadAgain {
            file,
            moved: Moved::nothing(),
            session,
            is_other_kind: false,
        })
    }

    /// The same by its path, as a reload does it. Blocks.
    fn read_saved(&self, old: &Arc<File>, to: Option<&Path>) -> Result<ReadAgain, Failure> {
        let read = || {
            self.saved_fault()?;
            match to {
                Some(path) => self.read_new(old, path),
                None => self.read_again(old.id, None, &Cancel::new()),
            }
        };
        catch_unwind(AssertUnwindSafe(read)).unwrap_or_else(|_| Err(internal()))
    }

    /// Where a test lets the look at a saved file fail.
    fn saved_fault(&self) -> Result<(), Failure> {
        let faults = self.hooks().saved_faults.as_ref();
        let is_one = faults.is_some_and(|left| {
            let take = |left: usize| left.checked_sub(1);
            left.fetch_update(Ordering::SeqCst, Ordering::SeqCst, take)
                .is_ok()
        });
        if is_one { Err(internal()) } else { Ok(()) }
    }

    /// The new state takes the place of the old one in the hub, and `tell` tells it, in one
    /// step. The caller holds [`Held`] and the turn for the trees of the session, and calls
    /// [`Files::let_go_of_saved`] with what this gives. `None`: another session is open than the
    /// one for which the file was read.
    ///
    /// # Errors
    ///
    /// `not_open`.
    fn put_in_place(
        &self,
        moves: &mut Moves<'_>,
        read: &ReadAgain,
        (saving, is_cut_off): (&Cell<Option<Saving<'_>>>, bool),
        tell: &mut dyn FnMut(&super::Hub, &Saved),
    ) -> Result<Option<Gone>, Failure> {
        let (old, file) = (moves.old, &read.file);
        if !self.is_open_session(read.session.as_ref()) {
            return Ok(None);
        }
        let session = read.session.as_ref();
        let known = session.map(|it| it.trees_of(&shown_path(&old.path)));
        let known = known.unwrap_or_default();
        for list in lists_of(session, old)
            .iter()
            .chain(known.iter().map(|(list, _)| list))
        {
            moves.look_for(list);
        }
        let mut rounds = 0;
        let mut hub = loop {
            if let Some(called) = &self.hooks().swap {
                called(false);
            }
            let hub = self.hub();
            let missing = moves.missing(&hub);
            if missing.is_empty() || rounds == ROUNDS_MAX {
                break hub;
            }
            drop(hub);
            missing.look_for(moves);
            rounds += 1;
        };
        let is_open = Arc::ptr_eq(&hub.file(old.id)?, old);
        if !is_open {
            return Err(not_open(super::NotOpen::File));
        }
        let anchors = moves.anchors(&hub);
        file.goes_on_after(old);
        // The old state refuses nothing any more: nobody can ask it.
        drop(saving.take());
        let gone = hub.replace_saved(Arc::clone(file))?;
        hub.give_path_back(old.id);
        for (list, tree) in known {
            hub.trees.begin(file.id, &list, tree);
        }
        hub.trees.follow(file.id, |list| moves.list(list));
        hub.trees.is_all_known(file.id);
        self.forget_copies_of_others(&hub);
        if file.path != old.path {
            self.shared.watcher.watch(&file.path);
        }
        let saved = Saved {
            file: Arc::clone(file),
            anchors,
        };
        tell(&hub, &saved);
        hub.tell_files();
        if is_cut_off {
            // In this step: a file that is closed right after it would never hear of it.
            let file = file.id;
            hub.tell_all(&Event::new(ServerEvent::SaveLate(SaveLate { file })));
        }
        drop(hub);
        if let Some(called) = &self.hooks().swap {
            called(true);
        }
        Ok(Some(gone))
    }

    /// The last way out: the file was saved, and nobody can read it now. Its old state must
    /// not come back, because its changes are in the file already.
    fn close_saved(
        &self,
        (old, to): (&Arc<File>, Option<&Path>),
        why: Failure,
        saving: &Cell<Option<Saving<'_>>>,
        told: &Told,
        answer: &mut Option<impl FnOnce(Result<&Saved, &Failure>)>,
    ) -> Result<(), Failure> {
        tracing::warn!("A saved file is closed: {why}");
        // It stays in the session, from where it can be opened again.
        let known = self.current().zip(old.key()).and_then(|(current, key)| {
            if let Some(path) = to {
                let new = self.miss_new(&current, old, path)?;
                return Some((current, new));
            }
            let files = current.locked().state().files;
            let known = files.into_iter().find(|file| file.key == key)?;
            Some((current, known))
        });
        let late = self.look_before_the_end(Some(old.id));
        let gone = {
            let mut hub = self.hub();
            drop(saving.take());
            Self::tell_late(&hub, &late);
            let gone = hub.remove_file(old.id)?;
            hub.give_path_back(old.id);
            if let Some(answer) = answer.take() {
                answer(Err(&why));
            }
            told.end.set(true);
            hub.tell_all(&Event::new(ServerEvent::SaveProgress(SaveProgress {
                done: true,
                anchors: Some(Vec::new()),
                ..progress(old.id, (0, 0))
            })));
            match &known {
                Some((current, file)) => current.is_missing(file, why, false),
                None => hub.tell_failure(why),
            }
            hub.tell_files();
            self.tell_missing(&hub);
            gone
        };
        if let Some(called) = &self.hooks().swap {
            called(true);
        }
        self.closed(gone);
        Ok(())
    }

    /// Looks at the old file once more, a while after the save, and lets go of it.
    fn look_for_what_is_late(&self, late: Option<Arc<Late>>) {
        let Some(late) = late else { return };
        if late.is_known {
            return Self::tell_late(&self.hub(), &[late]);
        }
        let files = self.downgrade();
        self.shared.runtime.spawn(async move {
            match &late.clock {
                Some(clock) => clock.until(late.until).await,
                None => tokio::time::sleep(LATE_LOOK_AFTER).await,
            }
            let look = tokio::task::spawn_blocking(move || late.has_come().then_some(late));
            if let Ok(Some(late)) = look.await
                && let Some(files) = files.upgrade()
            {
                Self::tell_late(&files.hub(), &[late]);
            }
        });
    }

    /// Those who end a file find it until somebody has looked.
    fn note_late(&self, late: Late) -> Arc<Late> {
        let late = Arc::new(late);
        let mut lates = lock(&self.shared.lates);
        lates.retain(|late| late.strong_count() > 0);
        lates.push(Arc::downgrade(&late));
        late
    }

    /// The saves of a file, or of all, whose old file nobody has looked at since.
    fn just_saved(&self, file: Option<FileId>) -> Vec<Arc<Late>> {
        let lates = lock(&self.shared.lates);
        let lates = lates.iter().filter_map(Weak::upgrade);
        let is_meant = |late: &Arc<Late>| file.is_none_or(|file| file == late.file.id);
        lates
            .filter(|late| is_meant(late) && !late.is_told.load(Ordering::Acquire))
            .collect()
    }

    /// Whether [`look_before_the_end`](Self::look_before_the_end) would ask the disk.
    pub(super) fn was_just_saved(&self, file: FileId) -> bool {
        !self.just_saved(Some(file)).is_empty()
    }

    /// Looks at the old files at once, because this file, or all of them, will be closed in this
    /// step: the tabs forget a file then. The caller gives what this finds to
    /// [`tell_late`](Self::tell_late), under the hub and before the file goes.
    ///
    /// Waits for the disk only for a moment. What it says later, and what comes later, can be
    /// told to no tab: it goes to the log.
    pub(super) fn look_before_the_end(&self, file: Option<FileId>) -> Vec<Arc<Late>> {
        let lates = self.just_saved(file);
        if lates.is_empty() {
            return lates;
        }
        let (found, finds) = mpsc::channel();
        for late in lates {
            let (found, gate) = (found.clone(), self.hooks().late_gate.clone());
            // Each has its own thread, for they can lie on different disks. When none can be had,
            // it is as with a disk that does not answer.
            let _ = std::thread::Builder::new().spawn(move || {
                if let Some(gate) = gate {
                    gate.wait(&Cancel::new());
                }
                if late.has_come() {
                    // Nobody may wait for it any more.
                    let _ = found.send(late);
                }
            });
        }
        drop(found);
        let until = Instant::now() + self.hooks().late_wait.unwrap_or(LATE_WAIT);
        let next = || {
            let left = until.saturating_duration_since(Instant::now());
            finds.recv_timeout(left).ok()
        };
        std::iter::from_fn(next).collect()
    }

    /// Tells `save.late`, once for each save.
    pub(super) fn tell_late(hub: &super::Hub, lates: &[Arc<Late>]) {
        for late in lates {
            let file = late.file.id;
            if late.is_told.swap(true, Ordering::AcqRel) {
                continue;
            }
            if hub.file(file).is_ok() {
                hub.tell_all(&Event::new(ServerEvent::SaveLate(SaveLate { file })));
            } else {
                let path = &late.file.path;
                tracing::warn!(
                    "Another program wrote to the old {path:?} after it was saved. That is not in \
                     the new file, and the tabs do not have it open any more"
                );
            }
        }
    }

    /// Names of the files that are being saved now.
    #[allow(dead_code, reason = "package q calls it")]
    pub(crate) fn saving_names(&self) -> Vec<String> {
        let hub = self.hub();
        let files = hub.files().iter();
        let saving = files.filter(|file| file.is_saving());
        saving.map(|file| file.name().to_owned()).collect()
    }

    /// Stops all saves that can still be stopped. Their temporary files are gone when
    /// [`Work::saves_ended`](crate::server::work::Work) returns.
    #[allow(dead_code, reason = "package q calls it")]
    pub(crate) fn stop_saves(&self) {
        let hub = self.hub();
        for file in hub.files() {
            if let Some(cancel) = file.pending_now().saving {
                cancel.cancel();
            }
        }
    }
}

/// The lists of a file that the state of the session names.
fn lists_of(session: Option<&Arc<Current>>, file: &File) -> Vec<crate::protocol::ContainerPath> {
    let Some((session, key)) = session.zip(file.key()) else {
        return Vec::new();
    };
    let state = session.locked().state();
    let path = shown_path(&file.path);
    let places = state.view.places.into_iter();
    let places = places.filter(|place| place.file == path);
    let named = state.named.into_iter().filter(|named| named.file == key);
    let files = state.files.into_iter().filter(|file| file.key == key);
    let indexed = files.flat_map(|file| file.indexed);
    places
        .map(|place| place.container)
        .chain(named.map(|named| named.container))
        .chain(indexed.map(|indexed| indexed.container))
        .collect()
}

/// The old file after a save. Whoever reads it goes on; this keeps it only for the last look.
pub(super) struct Late {
    file: Arc<File>,
    source: Arc<SourceFile>,
    /// How it was when the new file got its name.
    last: LastLook,
    /// Somebody has written to it already.
    is_known: bool,
    /// The tabs have heard of it, or nobody can tell them.
    is_told: AtomicBool,
    clock: Option<Clock>,
    until: Duration,
}

impl Late {
    /// Whether somebody has written to it. Looks at the disk.
    fn has_come(&self) -> bool {
        self.is_known || LastLook::at(&self.source).is_ok_and(|now| now != self.last)
    }

    /// `None` when the old file cannot be looked at.
    fn of(
        file: &Arc<File>,
        source: &Arc<SourceFile>,
        written: Option<&Written>,
        clock: Option<Clock>,
    ) -> Option<Self> {
        let last = match written {
            Some(written) => written.last_look,
            None => LastLook::at(source).ok()?,
        };
        let now = clock.as_ref().map_or(Duration::ZERO, Clock::now);
        Some(Self {
            file: Arc::clone(file),
            source: Arc::clone(source),
            last,
            is_known: written.is_some_and(|written| written.is_late),
            is_told: AtomicBool::new(false),
            until: now + LATE_LOOK_AFTER,
            clock,
        })
    }
}
