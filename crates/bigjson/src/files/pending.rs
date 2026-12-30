//! The pending changes of an open file, shared by all tabs (design spec, section 10).
//!
//! A step reads the file, so it is prepared under [`FilePending::steps`] and without the
//! hub. What readers see changes under the hub, in one go with the count of each view and
//! with what the tabs are told. The order of the locks: `steps`, then the hub, then `now`.
//! A reader takes only `now`, so no step holds it up, however long it takes.

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::Container;
use bigjson_core::error::Error;
use bigjson_core::kind;
use bigjson_core::limits::{CURRENT_SPLICES_MAX, PENDING_MAX_BYTES, TOUCHED_IDS_MAX};
use bigjson_core::overlay::changes::{Applied, Changes, Overlay, Place, Refused, Step};
use bigjson_text::{Text, editing};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::{File, Files, Hub, NotOpen, Track, convert, lock, not_open};
use crate::failure::Failure;
use crate::protocol::{ChangesUpdated, ErrorCode, FileId, RecordId, ServerEvent};
use crate::server::work::Work;
use crate::session::tab::Event;

/// How long a close waits before it looks again whether the step has ended.
pub(super) const STEP_PAUSE: Duration = Duration::from_millis(2);

/// With more lists on the screens of all tabs, nobody looks which of their records a step has
/// touched: it takes time for each of them, and the next step waits.
const TOUCHED_LISTS_MAX: usize = 16;

/// What a file has of it.
pub(super) struct FilePending {
    /// Held while a step is prepared and taken in, and by a save while it begins. Never
    /// waited for under the hub.
    steps: Mutex<Changes>,
    /// One place, for whoever wants `steps` for a request. It is waited for without a thread:
    /// a page can send hundreds of requests behind a step that takes long.
    turn: Arc<Semaphore>,
    /// One place, for whoever looks which changes rest: that can take long, and holds up no step.
    looks: Arc<Semaphore>,
    /// The bytes that the changes take, those for undo and redo included. Changed only under
    /// the hub, so that the files together stay within their limit.
    bytes: AtomicU64,
    /// Stops the step that is being prepared.
    preparing: Mutex<Option<Cancel>>,
    /// Changed only under the hub, except for `saving`: that is set under `steps`.
    now: Mutex<PendingNow>,
}

/// What readers see at one moment.
#[derive(Clone)]
pub(crate) struct PendingNow {
    pub overlay: Arc<Overlay>,
    /// The number of the change state. It goes on when the file is read again.
    pub rev: u64,
    /// The `rev` with which this state of the file began. The list counts its changes from 1
    /// on in each state, and the pages see this number more: so none ever comes again, because
    /// each change has raised `rev`.
    pub first_rev: u64,
    pub count: u64,
    pub is_undoable: bool,
    pub is_redoable: bool,
    /// The `rev` of the last step with which a bulk change came or went. A profile of an older
    /// state is out of date: see [`Files::profile_again`].
    pub bulk_rev: u64,
    /// A save runs. This stops it.
    pub saving: Option<Cancel>,
}

impl FilePending {
    /// `rev` is that of the state of the file before, plus one.
    pub fn new(root: Arc<dyn Container>, kind: kind::FileKind, rev: u64) -> Self {
        let changes = Changes::new(root, kind);
        let overlay = changes.overlay();
        Self {
            steps: Mutex::new(changes),
            turn: Arc::new(Semaphore::new(1)),
            looks: Arc::new(Semaphore::new(1)),
            bytes: AtomicU64::new(0),
            preparing: Mutex::default(),
            now: Mutex::new(PendingNow {
                overlay,
                rev,
                first_rev: rev,
                count: 0,
                is_undoable: false,
                is_redoable: false,
                bulk_rev: 0,
                saving: None,
            }),
        }
    }
}

/// As long as it is there, no step of the file is made.
pub(crate) struct NoStep<'a>(
    #[expect(dead_code, reason = "it is only held")] MutexGuard<'a, Changes>,
);

/// A step is being prepared. Whoever has to end it finds its `cancel` until this is dropped.
struct Preparing<'a>(&'a File);

impl<'a> Preparing<'a> {
    fn new(file: &'a File, cancel: &Cancel) -> Self {
        *lock(&file.pending.preparing) = Some(cancel.clone());
        Self(file)
    }
}

impl Drop for Preparing<'_> {
    fn drop(&mut self) {
        *lock(&self.0.pending.preparing) = None;
    }
}

/// A save runs until this is dropped, in whatever way it ends.
pub(super) struct Saving<'a>(&'a File);

impl Drop for Saving<'_> {
    fn drop(&mut self) {
        lock(&self.0.pending.now).saving = None;
    }
}

impl File {
    pub(crate) fn pending_now(&self) -> PendingNow {
        lock(&self.pending.now).clone()
    }

    /// Waits until no other request makes a step of this file, or reads the list.
    pub(crate) async fn turn_of_steps(&self) -> Option<OwnedSemaphorePermit> {
        Work::place(&self.pending.turn).await
    }

    /// Waits until no other request looks which changes of this file rest.
    pub(crate) async fn turn_of_looks(&self) -> Option<OwnedSemaphorePermit> {
        Work::place(&self.pending.looks).await
    }

    /// Whether a step can be made now.
    ///
    /// # Errors
    ///
    /// `saving` while a save runs; `changed` when the file is another one on the disk.
    pub(crate) fn may_step(&self) -> Result<(), Failure> {
        if self.pending_now().saving.is_some() {
            return Err(saving());
        }
        if self.is_known_changed() {
            return Err(Error::Changed.into());
        }
        Ok(())
    }

    /// Stops the step that is being prepared, before the file goes. A step takes the lock first
    /// and says afterwards how it is stopped, so whoever waits for it calls this again and
    /// again.
    pub(super) fn stop_step(&self) {
        if let Some(step) = &*lock(&self.pending.preparing) {
            step.cancel();
        }
    }

    /// Before the file goes, if the changes that are there may be lost: lets no step in as
    /// long as the result is held. Taken before the hub. Never waits. `None`: a step is being
    /// made.
    ///
    /// # Errors
    ///
    /// Those of [`may_be_dropped`](Self::may_be_dropped).
    pub(crate) fn last_step_now(
        &self,
        dropped: Option<u64>,
    ) -> Result<Option<NoStep<'_>>, Failure> {
        self.may_be_dropped(dropped)?;
        let steps = match self.pending.steps.try_lock() {
            Ok(steps) => steps,
            Err(TryLockError::Poisoned(steps)) => steps.into_inner(),
            Err(TryLockError::WouldBlock) => return Ok(None),
        };
        self.may_be_dropped(dropped)?;
        Ok(Some(NoStep(steps)))
    }

    /// Notes that a save runs, after the step that is being made. From then on every step is
    /// refused. Blocks. `stop` ends the save.
    ///
    /// # Errors
    ///
    /// `saving`: another one runs.
    pub(super) fn begin_save(&self, stop: &Cancel) -> Result<(PendingNow, Saving<'_>), Failure> {
        let _steps = lock(&self.pending.steps);
        let mut now = lock(&self.pending.now);
        if now.saving.is_some() {
            return Err(saving());
        }
        let before = now.clone();
        now.saving = Some(stop.clone());
        Ok((before, Saving(self)))
    }

    /// For the last moment of a save, which refuses all steps itself.
    pub(super) fn steps_of_save(&self) -> NoStep<'_> {
        NoStep(lock(&self.pending.steps))
    }

    /// This is the new state of an open file, which is not in the hub yet: its `rev` is
    /// above any that the pages have heard of the old one.
    pub(crate) fn goes_on_after(&self, before: &Self) {
        let rev = before.rev() + 1;
        let mut now = lock(&self.pending.now);
        now.rev = now.rev.max(rev);
        now.first_rev = now.rev;
        let times = before.moved.load(Ordering::Acquire);
        self.moved.fetch_add(times, Ordering::AcqRel);
    }

    /// The container as the core names it.
    pub(crate) fn place(track: &Arc<Track>) -> Place {
        let path = convert::container_path(track.job().path());
        Place {
            // One that is open has a path that can be read.
            path: path.unwrap_or_default(),
            container: Arc::<Track>::clone(track),
        }
    }

    /// Whether the pending changes may be lost: there are none, or `rev` says that the user
    /// was asked about just these. [`last_step_now`](Self::last_step_now) asks it.
    ///
    /// # Errors
    ///
    /// `busy`; `saving` while a save runs.
    pub(crate) fn may_be_dropped(&self, rev: Option<u64>) -> Result<(), Failure> {
        let now = self.pending_now();
        if now.saving.is_some() {
            return Err(saving());
        }
        if now.count == 0 || rev == Some(now.rev) {
            return Ok(());
        }
        let text = editing::would_be_lost(now.count, self.name());
        Err(Failure::said(ErrorCode::Busy, text))
    }
}

impl Files {
    /// Makes a step of a file and brings all views on it up to date. `step` says which one,
    /// when no other can be made any more. `answer` is called in the same step, before the
    /// tabs are told. Blocks.
    ///
    /// # Errors
    ///
    /// Those of `step` and of [`refused`]; `not_open`; `saving`; `changed` when the file is
    /// another one on the disk; `cancelled`. Nothing has changed then.
    pub(crate) fn change(
        &self,
        id: FileId,
        step: impl FnOnce(&Arc<File>) -> Result<Step, Failure>,
        answer: impl FnOnce(&Applied),
        cancel: &Cancel,
    ) -> Result<(), Failure> {
        loop {
            let file = self.get(id)?;
            let steps = lock(&file.pending.steps);
            // Read again while this waited: nobody sees any more what is changed in this one.
            if !self.is_open_state(&file) {
                continue;
            }
            return self.change_open(&file, steps, step, answer, cancel);
        }
    }

    /// The same for the state that is open. As long as `steps` is held, it stays the one.
    fn change_open(
        &self,
        file: &Arc<File>,
        mut steps: MutexGuard<'_, Changes>,
        step: impl FnOnce(&Arc<File>) -> Result<Step, Failure>,
        answer: impl FnOnce(&Applied),
        cancel: &Cancel,
    ) -> Result<(), Failure> {
        if let Some(gate) = &self.hooks().step_gate {
            gate.wait(cancel);
        }
        let preparing = Preparing::new(file, cancel);
        // Before anything is read. A save begins only when it has the steps.
        file.may_step()?;
        if let Some(prepare) = &self.hooks().prepare {
            prepare(cancel);
        }
        let step = step(file)?;
        // The others take no new text in, and lead out of a place without room.
        let is_limited = matches!(step, Step::Add { .. } | Step::Bulk { .. } | Step::Revert(_));
        let before = steps.overlay();
        let prepared = steps.prepare(step, cancel).map_err(refused)?;
        self.take_room(file, prepared.bytes(), is_limited)?;
        // From here on it is made. No reader sees it yet.
        let mut applied = steps.apply(prepared);
        let first = file.pending_now().first_rev;
        applied.seq = applied.seq.map(|seq| first + seq);
        if !applied.is_changed {
            // `steps` was held all the time, so it was not prepared for an older moment.
            answer(&applied);
            return Ok(());
        }
        let touched = self.touched(file, &before, &steps.overlay(), cancel);
        let old = self.show(file, &steps, &applied, touched, answer)?;
        drop(preparing);
        drop(steps);
        // They can hold much, so they go without a lock.
        drop((before, old));
        if applied.is_bulk {
            self.profile_again(file);
        }
        Ok(())
    }

    /// The last look before a step is taken in, and its bytes are counted.
    fn take_room(&self, file: &Arc<File>, bytes: u64, is_limited: bool) -> Result<(), Failure> {
        let hub = self.hub();
        if file.is_known_changed() {
            return Err(Error::Changed.into());
        }
        if is_limited {
            let others = hub.files().iter().filter(|other| !Arc::ptr_eq(other, file));
            let others = others.map(|other| other.pending.bytes.load(Ordering::Relaxed));
            let most = self.hooks().pending_max.unwrap_or(PENDING_MAX_BYTES);
            if others.fold(bytes, u64::saturating_add) > most {
                return Err(refused(Refused::NoRoom));
            }
        }
        file.pending.bytes.store(bytes, Ordering::Relaxed);
        Ok(())
    }

    /// The records that may look different after a step, in the lists on the screens. `None`
    /// for "any record": there are many, or it cannot be found out.
    fn touched(
        &self,
        file: &Arc<File>,
        before: &Arc<Overlay>,
        now: &Arc<Overlay>,
        cancel: &Cancel,
    ) -> Option<Touched> {
        let lists: Vec<Arc<Track>> = {
            let hub = self.hub();
            let shown = hub.views_of(file).map(|view| &view.track);
            let mut seen = HashSet::new();
            std::iter::once(&file.root)
                .chain(shown)
                .filter(|track| seen.insert(Arc::as_ptr(track)))
                .take(TOUCHED_LISTS_MAX + 1)
                .cloned()
                .collect()
        };
        if lists.len() > TOUCHED_LISTS_MAX {
            return None;
        }
        let mut ids = Vec::new();
        let mut known = HashSet::new();
        for list in &lists {
            // Lines are found without their index. A record that any other index has not come
            // to is not named.
            let is_of_lines = file.lines.is_some() && Arc::ptr_eq(list, &file.root);
            if !is_of_lines && !list.progress().done {
                return None;
            }
            let place = File::place(list);
            let touched = now.touched_since(before, &place, TOUCHED_IDS_MAX, cancel);
            // The step is made, so an error of reading is no reason to refuse it.
            for id in touched.ok().flatten()? {
                if known.insert(id) {
                    ids.push(RecordId(id.to_string()));
                }
            }
            if ids.len() > TOUCHED_IDS_MAX {
                return None;
            }
        }
        Some(Touched { ids, lists })
    }

    /// Shows a step that was taken in: the new state, the views, the answer and what the tabs
    /// are told, in one go. Gives what the readers had before.
    ///
    /// # Errors
    ///
    /// `not_open`: the files were closed for another session, and the changes are lost.
    fn show(
        &self,
        file: &Arc<File>,
        steps: &Changes,
        applied: &Applied,
        touched: Option<Touched>,
        answer: impl FnOnce(&Applied),
    ) -> Result<(PendingNow, Option<Touched>), Failure> {
        let mut hub = self.hub();
        is_open(&hub, file)?;
        // A list that came on a screen meanwhile shows what was there before.
        let is_all = touched.as_ref().is_some_and(|touched| {
            let is_known = |track: &Arc<Track>| {
                let mut lists = touched.lists.iter();
                lists.any(|list| Arc::ptr_eq(list, track))
            };
            hub.views_of(file).all(|view| is_known(&view.track))
        });
        let (before, now) = {
            let mut now = lock(&file.pending.now);
            let rev = now.rev + 1;
            let next = PendingNow {
                overlay: steps.overlay(),
                rev,
                first_rev: now.first_rev,
                count: steps.count() as u64,
                is_undoable: steps.can_undo(),
                is_redoable: steps.can_redo(),
                bulk_rev: if applied.is_bulk { rev } else { now.bulk_rev },
                saving: None,
            };
            (std::mem::replace(&mut *now, next.clone()), next)
        };
        hub.follow_change(file, applied);
        answer(applied);
        let ids = touched.as_ref().filter(|_| is_all);
        hub.tell_all(&Event::new(ServerEvent::ChangesUpdated(ChangesUpdated {
            file: file.id(),
            count: now.count,
            rev: now.rev,
            touched: ids.map(|touched| touched.ids.clone()),
            undoable: now.is_undoable,
            redoable: now.is_redoable,
        })));
        if (before.count == 0) != (now.count == 0) {
            hub.tell_files();
        }
        Ok((before, touched))
    }

    /// Reads the list of changes of a file, with the state that belongs to it. Waits for the
    /// step that is being made. Blocks.
    ///
    /// # Errors
    ///
    /// `not_open`.
    pub(crate) fn read_changes<T>(
        &self,
        id: FileId,
        read: impl FnOnce(&Changes, &PendingNow) -> T,
    ) -> Result<T, Failure> {
        loop {
            let file = self.get(id)?;
            let steps = lock(&file.pending.steps);
            if self.is_open_state(&file) {
                return Ok(read(&steps, &file.pending_now()));
            }
        }
    }
}

/// What a step has touched.
struct Touched {
    ids: Vec<RecordId>,
    /// Where somebody has looked for them.
    lists: Vec<Arc<Track>>,
}

/// # Errors
///
/// `not_open`: this state of the file is not the open one any more.
fn is_open(hub: &Hub, file: &Arc<File>) -> Result<(), Failure> {
    let is_open = Arc::ptr_eq(&hub.file(file.id())?, file);
    is_open.then_some(()).ok_or_else(|| not_open(NotOpen::File))
}

pub(super) fn unsaved_in(hub: &Hub) -> Vec<String> {
    let files = hub.files().iter();
    let unsaved = files.filter(|file| file.pending_now().count > 0);
    unsaved.map(|file| file.name().to_owned()).collect()
}

/// What to ask before all files are closed. `None`: nothing would be lost.
pub(super) fn question_for(hub: &Hub) -> Option<Text> {
    let names = unsaved_in(hub);
    let (first, others) = names.split_first()?;
    Some(match others.len() {
        0 => editing::discard_and_switch(first),
        others => editing::discard_all_and_switch(first, others as u64),
    })
}

/// While a save runs, no step is made.
pub(crate) fn saving() -> Failure {
    Failure::said(ErrorCode::Saving, editing::WAIT_FOR_SAVE.clone())
}

/// The code of each reason.
pub(crate) fn refused(refused: Refused) -> Failure {
    let code = match refused {
        // It counts places, and says so in no other way.
        Refused::File(Error::TooLarge { limit, .. }) if limit == CURRENT_SPLICES_MAX as u64 => {
            return Failure::said(ErrorCode::TooLarge, editing::too_many_places(limit));
        }
        Refused::File(error) => return error.into(),
        Refused::NameTaken => ErrorCode::Exists,
        Refused::NotJson(_)
        | Refused::IsDeleted
        | Refused::IsBroken
        | Refused::IsObject
        | Refused::IsOneValue
        | Refused::NoSuchChange
        | Refused::TooManyBulk
        | Refused::NoRoom => ErrorCode::ChangeRefused,
    };
    Failure::said(code, refused.text())
}

/// Stands in for steps: so many changes, and this `rev`.
#[cfg(test)]
pub(crate) fn pretend(file: &File, count: u64, rev: u64) {
    let mut now = lock(&file.pending.now);
    (now.count, now.rev) = (count, rev);
}

/// Stands in for a bulk change, with this `rev`.
#[cfg(test)]
pub(super) fn pretend_bulk(file: &File, rev: u64) {
    lock(&file.pending.now).bulk_rev = rev;
}

/// As a save that runs until the result is dropped.
#[cfg(test)]
pub(crate) fn pretend_save(file: &File) -> impl Drop + '_ {
    file.begin_save(&Cancel::new()).expect("none runs").1
}

/// As a step that is being made.
#[cfg(test)]
pub(crate) fn hold_steps(file: &File) -> NoStep<'_> {
    file.steps_of_save()
}

/// Until it is stopped, as whoever waits for a step does.
#[cfg(test)]
pub(crate) fn note_step(file: &File) -> Cancel {
    let cancel = Cancel::new();
    *lock(&file.pending.preparing) = Some(cancel.clone());
    cancel
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread;
    use std::time::Instant;

    use bigjson_core::overlay::changes::NewChange;
    use bigjson_core::path::ContainerPath;
    use bigjson_core::record::RecordId as CoreId;
    use futures_util::FutureExt;
    use tokio::runtime::Runtime;

    use super::*;
    use crate::browse::Access;
    use crate::files::{AtRest, View};
    use crate::folders::Folders;
    use crate::protocol::PathStep;
    use crate::server::testing::{Gate, Hooks, Prepare, runtime};
    use crate::server::work::Work;

    /// After this time a test ends, whatever it waits for.
    const PATIENCE: Duration = Duration::from_secs(20);

    /// Long enough for something that should not come.
    const QUIET: Duration = Duration::from_millis(200);

    struct Place {
        files: Files,
        runtime: Runtime,
        folder: tempfile::TempDir,
    }

    impl Place {
        fn new(hooks: Hooks) -> Self {
            let folder = tempfile::tempdir().expect("a temporary folder");
            let runtime = runtime().expect("a runtime");
            let folders = Folders::under(&folder.path().join("data"), folder.path());
            let access = Access::new(&folders);
            let hooks = Hooks {
                no_watcher: true,
                ..hooks
            };
            let files = {
                let _entered = runtime.enter();
                Files::new(folders, access, false, Work::new(), hooks)
            };
            Self {
                files,
                runtime,
                folder,
            }
        }

        fn open(&self, name: &str) -> Arc<File> {
            let _entered = self.runtime.enter();
            let path = self.folder.path().join(name);
            std::fs::write(&path, "1\n2\n").expect("it is written");
            self.files.open(&path, None).expect("it opens")
        }

        /// A step on a thread of its own, and how it ends.
        fn step(&self, file: &File) -> mpsc::Receiver<Ended> {
            let (sender, receiver) = mpsc::channel();
            let (files, id) = (self.files.clone(), file.id());
            thread::spawn(move || {
                let ended = files.change(id, delete_first, |_| (), &Cancel::new());
                let _ = sender.send(ended);
            });
            receiver
        }

        fn insert(&self, file: &File, text: &str) -> Ended {
            let insert = |file: &Arc<File>| {
                Ok(Step::Add {
                    at: File::place(&file.root),
                    record: None,
                    change: NewChange::Insert {
                        text: text.to_owned(),
                    },
                })
            };
            self.files.change(file.id(), insert, |_| (), &Cancel::new())
        }

        /// What takes a file away, on a thread of its own.
        fn end(&self, file: &File, how: End, dropped: Option<u64>) -> mpsc::Receiver<Ended> {
            let (sender, receiver) = mpsc::channel();
            let (files, id, runtime) = (self.files.clone(), file.id(), self.runtime.handle());
            let runtime = runtime.clone();
            thread::spawn(move || {
                let _entered = runtime.enter();
                let ended = match how {
                    End::Close => files.take_out(id, dropped, || ()).map(|gone| {
                        files.closed(gone);
                    }),
                    End::Reload => files.read_again(id, None, &Cancel::new()).and_then(|read| {
                        let is_put_back = files.put_back(&read, None, dropped, |_| ())?;
                        assert!(is_put_back, "no session was made");
                        Ok(())
                    }),
                };
                let _ = sender.send(ended);
            });
            receiver
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            self.files.stop();
        }
    }

    type Ended = Result<(), Failure>;

    fn delete_first(file: &Arc<File>) -> Result<Step, Failure> {
        Ok(Step::Add {
            at: File::place(&file.root),
            record: Some(CoreId::File(0)),
            change: NewChange::Delete,
        })
    }

    #[derive(Clone, Copy, Debug)]
    enum End {
        Close,
        Reload,
    }

    fn code(ended: &Ended) -> Option<ErrorCode> {
        ended.as_ref().err().map(|failure| failure.code())
    }

    fn soon<T>(receiver: &mpsc::Receiver<T>, what: &str) -> T {
        let got = receiver.recv_timeout(PATIENCE);
        got.unwrap_or_else(|_| panic!("{what}: not in time"))
    }

    fn wait_until(what: &str, is_so: impl Fn() -> bool) {
        let until = Instant::now() + PATIENCE;
        while !is_so() {
            assert!(Instant::now() < until, "{what}: not in time");
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// Tells the `cancel` of each step, and returns when that is set.
    fn until_stopped() -> (Arc<Prepare>, mpsc::Receiver<Cancel>) {
        let (sender, receiver) = mpsc::channel();
        let sender = Mutex::new(sender);
        let prepare = move |cancel: &Cancel| {
            let _ = lock(&sender).send(cancel.clone());
            let until = Instant::now() + PATIENCE;
            while !cancel.is_cancelled() && Instant::now() < until {
                thread::sleep(Duration::from_millis(1));
            }
        };
        (Arc::new(prepare), receiver)
    }

    #[test]
    fn a_new_file_has_no_changes() {
        let place = Place::new(Hooks::default());
        let file = place.open("a.jsonl");
        let now = file.pending_now();
        assert_eq!((now.count, now.rev), (0, 0));
        assert!(!now.is_undoable && !now.is_redoable && now.saving.is_none());
        let moment = place.files.moment(&file, &file.root);
        assert!(moment.laid.is_empty());
        assert_eq!(moment.rev, 0);
    }

    /// The old state goes on while the file is read again.
    #[test]
    fn a_step_between_the_halves_of_a_reload_counts() {
        let place = Place::new(Hooks::default());
        let _entered = place.runtime.enter();
        let old = place.open("a.jsonl");
        let read = place.files.read_again(old.id(), None, &Cancel::new());
        let read = read.expect("it is read");
        assert_eq!(read.file.rev(), 1);
        pretend(&old, 1, 7);
        let is_put_back = place.files.put_back(&read, None, Some(7), |_| ());
        assert!(is_put_back.expect("the user knows of the change"));
        let new = place.files.get(old.id()).expect("it is open");
        assert_eq!((new.rev(), new.pending_now().count), (8, 0));
        // Or the numbers of its changes would come a second time.
        assert_eq!(new.pending_now().first_rev, 8);
    }

    /// Both were compared with the first state, and the pages know the one between them.
    #[test]
    fn a_reload_after_another_one_says_that_the_lists_moved() {
        let place = Place::new(Hooks::default());
        let _entered = place.runtime.enter();
        let old = place.open("a.jsonl");
        let read = || place.files.read_again(old.id(), None, &Cancel::new());
        let [one, two] = [read(), read()].map(|read| read.expect("it is read"));
        for (read, moved) in [(one, None), (two, Some(1))] {
            let is_put_back = place.files.put_back(&read, None, None, |_| ());
            assert!(is_put_back.expect("nothing is pending"));
            let new = place.files.get(old.id()).expect("it is open");
            assert_eq!(new.info().moved, moved);
        }
    }

    #[test]
    fn pending_changes_are_not_lost_without_a_word() {
        for end in [End::Close, End::Reload] {
            let place = Place::new(Hooks::default());
            let file = place.open("a.jsonl");
            for (count, sentence) in [
                (1, "a.jsonl has 1 pending change, which would be lost"),
                (2, "a.jsonl has 2 pending changes, which would be lost"),
            ] {
                pretend(&file, count, 4);
                for dropped in [None, Some(3), Some(5)] {
                    let refused = soon(&place.end(&file, end, dropped), "the end");
                    let refused = refused.expect_err("they would be lost");
                    assert_eq!(
                        refused,
                        Failure::said(ErrorCode::Busy, Text::data(sentence)),
                        "{end:?}"
                    );
                    let still = place.files.get(file.id()).expect("it is open");
                    assert!(Arc::ptr_eq(&still, &file) && !file.is_closed());
                }
            }
            let ended = soon(&place.end(&file, end, Some(4)), "the end");
            assert_eq!(code(&ended), None, "{end:?}");
            assert!(file.is_closed());
        }
    }

    #[test]
    fn a_question_names_the_files() {
        let place = Place::new(Hooks::default());
        let files = ["a.jsonl", "b.jsonl", "c.jsonl", "d.jsonl"].map(|name| place.open(name));
        assert_eq!(question_for(&place.files.hub()), None);
        for (file, question) in files[1..].iter().zip([
            "b.jsonl has pending changes. Discard them and switch?",
            "b.jsonl and 1 other file have pending changes. Discard them and switch?",
            "b.jsonl and 2 other files have pending changes. Discard them and switch?",
        ]) {
            pretend(file, 1, 1);
            let asked = question_for(&place.files.hub());
            assert_eq!(asked.as_ref().map(Text::as_str), Some(question));
        }
    }

    #[test]
    fn a_close_stops_the_step() {
        for end in [End::Close, End::Reload] {
            let (prepare, prepared) = until_stopped();
            let place = Place::new(Hooks {
                prepare: Some(prepare),
                ..Hooks::default()
            });
            let file = place.open("a.jsonl");
            pretend(&file, 1, 3);
            let step = place.step(&file);
            let cancel = soon(&prepared, "the step");
            // Somebody who has not heard of the change does not stop the next one.
            for dropped in [None, Some(2)] {
                let refused = soon(&place.end(&file, end, dropped), "the end");
                assert_eq!(code(&refused), Some(ErrorCode::Busy), "{end:?}");
            }
            assert!(!cancel.is_cancelled() && step.try_recv().is_err());
            let ended = soon(&place.end(&file, end, Some(3)), "the end");
            assert_eq!(code(&ended), None, "{end:?}");
            let step = soon(&step, "the step");
            assert_eq!(code(&step), Some(ErrorCode::Cancelled));
            assert!(file.is_closed());
        }
    }

    /// Two tabs have the same file read again. The second one waits for the steps of a state
    /// that is gone by then, and the new one has changes of its own.
    #[test]
    fn a_state_that_came_meanwhile_is_not_lost() {
        for end in [End::Close, End::Reload] {
            let place = Place::new(Hooks::default());
            let old = place.open("a.jsonl");
            let read = place.files.read_again(old.id(), None, &Cancel::new());
            let new = read.expect("it is read").file;
            let steps = lock(&old.pending.steps);
            // As a step would say how it is stopped: whoever waits for it tells that so.
            let waits = Cancel::new();
            let preparing = Preparing::new(&old, &waits);
            let ended = place.end(&old, end, None);
            wait_until("the end", || waits.is_cancelled());
            let gone = place.files.hub().replace_file(Arc::clone(&new));
            drop(gone.expect("it is open"));
            pretend(&new, 1, 9);
            drop(preparing);
            drop(steps);
            let refused = soon(&ended, "the end");
            assert_eq!(code(&refused), Some(ErrorCode::Busy), "{end:?}");
            let open = place.files.get(old.id()).expect("it is open");
            assert!(Arc::ptr_eq(&open, &new));
        }
    }

    /// The same in the short time between the look at the open state and the lock.
    #[test]
    fn a_state_that_is_gone_is_left_alone() {
        let place = Place::new(Hooks::default());
        let old = place.open("a.jsonl");
        let read = place.files.read_again(old.id(), None, &Cancel::new());
        let new = read.expect("it is read").file;
        let gone = place.files.hub().replace_file(Arc::clone(&new));
        drop(gone.expect("it is open"));
        let tried = place.files.if_at_rest(&old, None, |_, _| Ok(()));
        assert!(matches!(tried, Ok(AtRest::OtherState(_))));
        let tried = place.files.if_at_rest(&new, None, |_, _| Ok(()));
        assert!(matches!(tried, Ok(AtRest::Done(()))));
        let _steps = lock(&new.pending.steps);
        let tried = place.files.if_at_rest(&new, None, |_, _| Ok(()));
        assert!(matches!(tried, Ok(AtRest::StepRuns(_))));
    }

    /// A step on bytes that are no longer there would change something else. When the file is
    /// gone or another one has its name, the open handle still has the bytes.
    #[test]
    fn a_step_needs_the_bytes_that_were_opened() {
        for (is_in_place, how) in [(true, Some(ErrorCode::Changed)), (false, None)] {
            let place = Place::new(Hooks::default());
            let file = place.open("a.jsonl");
            let path = file.path().to_owned();
            if is_in_place {
                std::fs::write(&path, "3\n").expect("it is written");
            } else {
                let other = path.with_extension("other");
                std::fs::write(&other, "3\n").expect("it is written");
                std::fs::rename(&other, &path).expect("it takes the name");
            }
            place.files.check(&file);
            wait_until("the look at the disk", || file.disk_event().is_some());
            assert_eq!(code(&soon(&place.step(&file), "the step")), how);
            assert_eq!(file.pending_now().count, u64::from(!is_in_place));
        }
    }

    /// Or a close that comes later would stop a step that is over, and keep what it holds.
    #[test]
    fn a_step_that_is_over_is_not_stopped() {
        let place = Place::new(Hooks::default());
        let file = place.open("a.jsonl");
        assert_eq!(code(&soon(&place.step(&file), "the step")), None);
        assert!(lock(&file.pending.preparing).is_none());
    }

    #[test]
    fn the_pages_are_told_how_many_changes_there_are() {
        let place = Place::new(Hooks::default());
        let file = place.open("a.jsonl");
        assert_eq!(file.info().pending, 0);
        pretend(&file, 2, 1);
        assert_eq!(file.info().pending, 2);
    }

    /// A step can end just between the question whether something would be lost and the lock.
    #[test]
    fn a_step_that_has_just_ended_counts() {
        let place = Place::new(Hooks::default());
        let file = place.open("a.jsonl");
        let is_over = Cancel::new();
        thread::scope(|scope| {
            scope.spawn(|| {
                while !is_over.is_cancelled() {
                    for count in [1, 0] {
                        let _steps = lock(&file.pending.steps);
                        pretend(&file, count, 1);
                    }
                }
            });
            let mut lost = 0;
            for _ in 0..200_000 {
                if let Ok(Some(_no_step)) = file.last_step_now(None) {
                    lost += file.pending_now().count;
                }
            }
            // Before the assertion, or the other thread would go on for ever.
            is_over.cancel();
            assert_eq!(lost, 0);
        });
    }

    /// It has the lock, and says only later how it is stopped.
    #[test]
    fn a_close_stops_a_step_that_has_just_begun() {
        let (prepare, _prepared) = until_stopped();
        let gate = Gate::new();
        let place = Place::new(Hooks {
            step_gate: Some(gate.clone()),
            prepare: Some(prepare),
            ..Hooks::default()
        });
        let file = place.open("a.jsonl");
        let step = place.step(&file);
        wait_until("the step", || gate.waiting() == 1);
        let now = file.last_step_now(None).expect("nothing is lost");
        assert!(now.is_none(), "the step has the lock");
        let ended = place.end(&file, End::Close, None);
        // Whoever waits for the step stops what is noted here: so the close has come.
        let waits = note_step(&file);
        wait_until("the close", || waits.is_cancelled());
        gate.open();
        let step = soon(&step, "the step");
        assert_eq!(code(&step), Some(ErrorCode::Cancelled));
        assert_eq!(code(&soon(&ended, "the close")), None);
        assert!(file.is_closed());
    }

    #[test]
    fn a_save_is_noted_until_it_ends() {
        let place = Place::new(Hooks::default());
        let file = place.open("a.jsonl");
        pretend(&file, 1, 3);
        let stop = Cancel::new();
        let (before, saving) = file.begin_save(&stop).expect("none runs");
        assert_eq!((before.count, before.rev), (1, 3));
        assert!(before.saving.is_none());
        let refused = Some(ErrorCode::Saving);
        assert_eq!(code(&file.begin_save(&stop).map(drop)), refused);
        assert_eq!(code(&soon(&place.step(&file), "the step")), refused);
        for end in [End::Close, End::Reload] {
            let ended = soon(&place.end(&file, end, Some(3)), "the end");
            assert_eq!(code(&ended), refused, "{end:?}");
        }
        drop(file.steps_of_save());
        assert!(file.is_saving());
        assert!(!stop.is_cancelled());
        place.files.stop_saves();
        assert!(stop.is_cancelled());
        drop(saving);
        assert!(!file.is_saving());
        drop(file.begin_save(&Cancel::new()).expect("none runs"));
        let ended = soon(&place.end(&file, End::Close, Some(3)), "the end");
        assert_eq!(code(&ended), None);
    }

    /// A save waits for the step before it, and a step that comes then is refused before it
    /// reads anything.
    #[test]
    fn a_save_waits_for_the_step() {
        let gate = Gate::new();
        let place = Place::new(Hooks {
            step_gate: Some(gate.clone()),
            ..Hooks::default()
        });
        let file = place.open("a.jsonl");
        let step = place.step(&file);
        wait_until("the step", || gate.waiting() == 1);
        let (sender, begun) = mpsc::channel();
        thread::scope(|scope| {
            scope.spawn(|| {
                let (_, saving) = file.begin_save(&Cancel::new()).expect("none runs");
                let _ = sender.send(());
                drop(saving);
            });
            // Long enough for one that does not wait.
            assert!(begun.recv_timeout(QUIET).is_err());
            assert!(file.pending_now().saving.is_none());
            gate.open();
            assert_eq!(code(&soon(&step, "the step")), None);
            soon(&begun, "the save");
        });
    }

    /// Each reason has a code for the page, and its own sentence.
    #[test]
    fn a_refused_change_says_why() {
        let not_json = bigjson_core::scan::validate(b"{").expect_err("it has no end");
        assert_eq!(
            Refused::NotJson(not_json).to_string(),
            "Not valid JSON: the value is not complete"
        );
        let cases = [
            (Refused::NameTaken, ErrorCode::Exists),
            (Refused::NotJson(not_json), ErrorCode::ChangeRefused),
            (Refused::IsDeleted, ErrorCode::ChangeRefused),
            (Refused::IsBroken, ErrorCode::ChangeRefused),
            (Refused::IsObject, ErrorCode::ChangeRefused),
            (Refused::IsOneValue, ErrorCode::ChangeRefused),
            (Refused::NoSuchChange, ErrorCode::ChangeRefused),
            (Refused::TooManyBulk, ErrorCode::ChangeRefused),
            (Refused::NoRoom, ErrorCode::ChangeRefused),
            (Refused::File(Error::Changed), ErrorCode::Changed),
        ];
        for (reason, code) in cases {
            let sentence = reason.to_string();
            let failure = refused(reason);
            assert_eq!(
                (failure.code(), failure.message()),
                (code, sentence.as_str())
            );
            assert!(!sentence.is_empty());
        }
    }

    /// So many bytes a step needs that inserts a text.
    fn needed() -> u64 {
        let place = Place::new(Hooks::default());
        let file = place.open("a.jsonl");
        assert_eq!(place.insert(&file, "7"), Ok(()));
        file.pending.bytes.load(Ordering::Relaxed)
    }

    /// A text takes its room of all files together, and the limit is that of the core when no
    /// test has set another one.
    #[test]
    fn the_limit_holds_for_all_files_together() {
        let needed = needed();
        assert!(needed > 0);
        for limit in [None, Some(4 * needed)] {
            let place = Place::new(Hooks {
                pending_max: limit,
                ..Hooks::default()
            });
            let most = limit.unwrap_or(PENDING_MAX_BYTES);
            let [file, other, third] = ["a.jsonl", "b.jsonl", "c.jsonl"].map(|n| place.open(n));
            let takes = |file: &File, bytes| file.pending.bytes.store(bytes, Ordering::Relaxed);
            takes(&other, most - 2 * needed);
            takes(&third, needed + 1);
            let refused = refused(Refused::NoRoom);
            assert_eq!(place.insert(&file, "7"), Err(refused.clone()));
            // What is refused takes no room.
            assert_eq!(file.pending.bytes.load(Ordering::Relaxed), 0);
            assert_eq!((file.rev(), file.pending_now().count), (0, 0));
            takes(&third, needed);
            assert_eq!(place.insert(&file, "7"), Ok(()));
            assert_eq!(file.pending.bytes.load(Ordering::Relaxed), needed);
            // Without any room, what was made can be given up. A revert keeps texts.
            takes(&other, most);
            let step = |step: Step| {
                let make = move |_: &Arc<File>| Ok(step);
                place.files.change(file.id(), make, |_| (), &Cancel::new())
            };
            assert_eq!(step(Step::Revert(1)), Err(refused));
            for (what, count) in [
                (Step::Undo, 0),
                (Step::Redo, 1),
                (Step::Discard, 0),
                (Step::Undo, 1),
            ] {
                assert_eq!(step(what), Ok(()));
                assert_eq!(file.pending_now().count, count);
            }
        }
    }

    /// Another tab has the file read again while a step waits for the steps of the state that
    /// goes. The answer would say that the change was made, and nobody would ever see it.
    #[test]
    fn a_step_never_goes_to_a_state_that_is_gone() {
        let place = Place::new(Hooks::default());
        let old = place.open("a.jsonl");
        let read = place.files.read_again(old.id(), None, &Cancel::new());
        let new = read.expect("it is read").file;
        let steps = lock(&old.pending.steps);
        let step = place.step(&old);
        let list = {
            let (sender, receiver) = mpsc::channel();
            let (files, id) = (place.files.clone(), old.id());
            thread::spawn(move || {
                let _ = sender.send(files.read_changes(id, |_, now| now.rev));
            });
            receiver
        };
        // Long enough to come to the lock. When one is slower it finds the new state at once.
        assert!(step.recv_timeout(QUIET).is_err());
        assert!(list.try_recv().is_err());
        pretend(&new, 0, 7);
        let gone = place.files.hub().replace_file(Arc::clone(&new));
        drop(gone.expect("it is open"));
        drop(steps);
        assert_eq!(code(&soon(&step, "the step")), None);
        assert_eq!((new.rev(), new.pending_now().count), (8, 1));
        assert_eq!(old.pending_now().count, 0);
        assert!(soon(&list, "the list").is_ok_and(|rev| rev >= 7));
    }

    /// It can have read bytes of both, those that were there and those that are now.
    #[test]
    fn a_file_that_changes_during_a_step_takes_none() {
        let changing = Arc::new(Mutex::new(None::<(Files, Arc<File>)>));
        let change = Arc::clone(&changing);
        let place = Place::new(Hooks {
            prepare: Some(Arc::new(move |_| {
                if let Some((files, file)) = &*lock(&change) {
                    std::fs::write(file.path(), "3\n").expect("it is written");
                    files.check(file);
                    wait_until("the look at the disk", || file.is_known_changed());
                }
            })),
            ..Hooks::default()
        });
        let file = place.open("a.jsonl");
        assert_eq!(place.insert(&file, "7"), Ok(()));
        *lock(&changing) = Some((place.files.clone(), Arc::clone(&file)));
        // This one reads nothing, so nobody else would notice it.
        let discard = |_: &Arc<File>| Ok(Step::Discard);
        let ended = place
            .files
            .change(file.id(), discard, |_| (), &Cancel::new());
        *lock(&changing) = None;
        assert_eq!(code(&ended), Some(ErrorCode::Changed));
        assert_eq!((file.rev(), file.pending_now().count), (1, 1));
    }

    /// A switch to another session closes all files and waits for no step.
    #[test]
    fn a_step_of_a_file_that_was_closed_is_not_made() {
        let files = Arc::new(Mutex::new(None::<Files>));
        let closing = Arc::clone(&files);
        let place = Place::new(Hooks {
            prepare: Some(Arc::new(move |_| {
                if let Some(files) = &*lock(&closing) {
                    let gone = files.hub().begin_switch();
                    drop(gone.expect("the server runs"));
                }
            })),
            ..Hooks::default()
        });
        let file = place.open("a.jsonl");
        *lock(&files) = Some(place.files.clone());
        let ended = place.files.change(
            file.id(),
            delete_first,
            |_| panic!("it is not made"),
            &Cancel::new(),
        );
        assert_eq!(code(&ended), Some(ErrorCode::NotOpen));
        assert_eq!((file.rev(), file.pending_now().count), (0, 0));
        *lock(&files) = None;
    }

    /// The same when it was taken in already, and in the last moment before it is shown.
    #[test]
    fn a_step_is_shown_only_in_the_open_state() {
        let place = Place::new(Hooks::default());
        let file = place.open("a.jsonl");
        let gone = place.files.hub().remove_file(file.id());
        drop(gone.expect("it is open"));
        let steps = lock(&file.pending.steps);
        let applied = applied();
        let answer = |_: &Applied| panic!("the change is lost");
        let shown = place.files.show(&file, &steps, &applied, None, answer);
        assert_eq!(code(&shown.map(drop)), Some(ErrorCode::NotOpen));
        assert_eq!(file.rev(), 0);
    }

    fn applied() -> Applied {
        Applied {
            seq: Some(1),
            id: None,
            is_changed: true,
            is_bulk: false,
            bytes: 0,
        }
    }

    /// Nobody has looked for the touched records of a list that came on a screen meanwhile.
    #[test]
    fn a_list_that_is_opened_during_a_step_shows_any_record() {
        let place = Place::new(Hooks::default());
        let path = place.folder.path().join("a.jsonl");
        std::fs::write(&path, "[1]\n[2]\n").expect("it is written");
        let file = {
            let _entered = place.runtime.enter();
            place.files.open(&path, None).expect("it opens")
        };
        let _entered = place.runtime.enter();
        let tab = place.files.hub().add_tab().expect("it runs");
        tab.is_greeted.store(true, Ordering::Release);
        let show = |lists: Vec<Arc<Track>>| {
            let steps = lock(&file.pending.steps);
            let ids = vec![RecordId("0".to_owned())];
            let touched = Some(Touched { ids, lists });
            let shown = place.files.show(&file, &steps, &applied(), touched, |_| ());
            shown.expect("it is open");
            // What the index has to say can be in line, too.
            loop {
                let event = tab.next().now_or_never().flatten().expect("an event");
                let event: serde_json::Value = serde_json::from_str(&event).expect("JSON");
                if event["ev"] == "changes.updated" {
                    return event["touched"].clone();
                }
            }
        };
        let known = vec![Arc::clone(&file.root)];
        assert_eq!(show(known.clone()), serde_json::json!(["0"]));
        let list = crate::protocol::ContainerPath(vec![PathStep::Key("4".to_owned())]);
        let track = file.track(&list, &Cancel::new()).expect("a list");
        {
            let mut hub = place.files.hub();
            let id = hub.new_view(&tab, &file).expect("there is room");
            hub.add_view(Arc::new(View {
                id,
                tab: tab.id,
                opened_by: 1,
                file: Arc::clone(&file),
                track: Arc::clone(&track),
                filter: None,
                hinted: Mutex::default(),
            }));
        }
        assert_eq!(show(known), serde_json::Value::Null);
        let both = vec![Arc::clone(&file.root), track];
        assert_eq!(show(both), serde_json::json!(["0"]));
    }

    /// Before anything is read, and before it is asked what to do.
    #[test]
    fn a_step_never_begins_while_saving() {
        let place = Place::new(Hooks {
            prepare: Some(Arc::new(|_| panic!("it is prepared"))),
            ..Hooks::default()
        });
        let file = place.open("a.jsonl");
        let (_, saving) = file.begin_save(&Cancel::new()).expect("none runs");
        let reads = |_: &Arc<File>| -> Result<Step, Failure> { panic!("the file is read") };
        let refused = place.files.change(file.id(), reads, |_| (), &Cancel::new());
        assert_eq!(code(&refused), Some(ErrorCode::Saving));
        drop(saving);
        assert_eq!(file.may_step(), Ok(()));
    }

    /// Who holds the changes of a file holds neither its indexes nor its state.
    #[test]
    fn a_place_does_not_keep_the_file() {
        let place = Place::new(Hooks::default());
        let file = place.open("a.jsonl");
        let held = File::place(&file.root);
        let weak = Arc::downgrade(&file);
        let ended = soon(&place.end(&file, End::Close, None), "the close");
        assert_eq!(code(&ended), None);
        drop(file);
        wait_until("the end of the file", || weak.upgrade().is_none());
        assert_eq!(held.path, ContainerPath::File);
        assert_eq!(held.container.bytes().size(), 4);
    }
}
