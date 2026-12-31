//! The open files, shared by all tabs.
//!
//! One lock, the [`Hub`], holds the files, the tabs and the views. It is held
//! for a few assignments and for putting messages in line, never while a file
//! is read. What has to arrive in a fixed order, such as an answer before the
//! events that follow from it, is put in line under one hold of it.

use std::collections::{HashMap, VecDeque};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, RwLock, Weak};
use std::thread;
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::Container;
use bigjson_core::doc::{Containers, detect_kind};
use bigjson_core::error::{Error, ErrorCode as CoreCode};
use bigjson_core::jsonl::{CacheEntry, Counted, Kept, Lines};
use bigjson_core::kind;
use bigjson_core::source::{
    DiskState, FirstBytes, ReadAt, SourceFile, compare, first_record_offset,
};
use bigjson_text::{files as texts, sessions};
use same_file::is_same_file;
use tokio::runtime::Handle;

pub(crate) mod conditions;
pub(crate) mod convert;
pub(crate) mod guess;
mod hub;
pub(crate) mod indexes;
mod passes;
pub(crate) mod pending;
mod profiles;
mod restore;
pub(crate) mod save;
pub(crate) mod save_as;
mod switch;
mod track;
mod watch;

pub(crate) use hub::{Ended, Hub, View};
#[allow(unused_imports, reason = "the threads of an export with a query")]
pub(crate) use passes::threads;
pub(crate) use passes::{Between, InUse, Moment, PassThreads, between};
pub(crate) use restore::{Added, Moved, no_handles};
pub(crate) use switch::{Changed, Histories, Loss, NotLeft};
pub(crate) use track::{Track, Waiter, is_walking};
pub(crate) use watch::COLLECT_TIME;

use crate::browse::{Access, CopyFor, copy_into, remove_copy, shown_name, shown_path};
use crate::failure::Failure;
use crate::folders::Folders;
use crate::pipe::Place;
use crate::protocol::{self, ContainerPath, ErrorCode, FileId, FileKind, InputState, OpenFile};
use crate::saved_sessions::{FilePlace, Origin};
use crate::server::testing::{Handle as FileHandle, Hooks};
use crate::server::work::Work;
use crate::session::saved::{Current, name_beside};
use conditions::Conditions;
use indexes::{FieldFolders, FileIndexes};
use passes::PassLinks;
use pending::{NoStep, STEP_PAUSE};
use restore::{InSession, Matched, Seat, Since, can_be_rebuilt, match_with_folder, not_cleared};
use track::Pools;
use watch::{Disk, Watcher};

/// A lock is held only for a few assignments, so a panic of another thread
/// leaves nothing half done behind it.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How long closed files are collected before the pages are told.
const LIST_PAUSE: Duration = Duration::from_millis(20);

/// All open files. Clones share them.
#[derive(Clone)]
pub struct Files {
    shared: Arc<Shared>,
}

struct Shared {
    hub: Mutex<Hub>,
    folders: Folders,
    access: Access,
    /// Whether indexes are kept between runs.
    caches: bool,
    /// The open indexes on fields.
    fields: Arc<FieldFolders>,
    pools: Pools,
    passes: PassThreads,
    conditions: Conditions,
    /// The profiles of several files.
    common: profiles::common::Commons,
    links: PassLinks,
    pub work: Work,
    hooks: Hooks,
    /// The threads of the core start tasks here.
    runtime: Handle,
    watcher: Watcher,
    /// Those files that were saved a moment ago.
    lates: Mutex<Vec<Weak<save::Late>>>,
    own_copy: OwnCopy,
    /// A task is about to tell the list of files.
    is_list_due: AtomicBool,
    /// The named session that is open.
    session: Mutex<Option<Arc<Current>>>,
    /// How many views were sent for it.
    views_sent: AtomicU64,
    /// Held while another session is opened.
    changing: Mutex<()>,
    /// See [`Files::in_one_step`].
    steps: RwLock<()>,
    /// The end has begun.
    is_ending: AtomicBool,
}

/// The one file that bigjson itself writes while it is open: the copy of
/// standard input.
#[derive(Default)]
struct OwnCopy {
    path: OnceLock<PathBuf>,
    /// Its end is the end of the reading, and the copy is deleted.
    place: OnceLock<Place>,
    is_complete: AtomicBool,
    /// Held while a part is written, and while the file is compared. The system
    /// changes size and time one after the other, and between the two the file
    /// looks as if it had changed in another way than by growing.
    turn: Mutex<()>,
}

impl OwnCopy {
    fn is_at(&self, path: &Path) -> bool {
        self.path.get().is_some_and(|own| own == path)
    }

    /// Keeps the file at `path` as it is, if it is this one.
    fn hold(&self, path: &Path) -> Option<MutexGuard<'_, ()>> {
        self.is_at(path).then(|| lock(&self.turn))
    }

    /// Its path, as long as somebody here needs it.
    fn needed(&self) -> Option<&PathBuf> {
        let is_there = self.place.get().is_some_and(Place::is_there);
        self.path.get().filter(|_| is_there)
    }

    /// Ends the reading. Blocks: a copy that no session names is deleted.
    fn end(&self) {
        if let Some(place) = self.place.get() {
            place.end();
        }
    }

    fn state(&self, path: &Path) -> Option<InputState> {
        self.is_at(path).then(|| {
            // Also when the reading was ended for another session.
            if self.is_complete.load(Ordering::Acquire) || self.needed().is_none() {
                InputState::Ended
            } else {
                InputState::Arriving
            }
        })
    }
}

/// An open file, as it was when it was opened or read again. After a reload
/// there is another one with the same id.
pub struct File {
    id: FileId,
    /// Canonical.
    path: PathBuf,
    name: String,
    kind: FileKind,
    given: Given,
    /// `None` for a document.
    lines: Option<Arc<Lines>>,
    containers: Containers,
    /// The container of the file itself.
    root: Arc<Track>,
    /// The containers inside it that somebody holds, by the text of their path.
    inside: Mutex<HashMap<String, Weak<Track>>>,
    disk: Mutex<Disk>,
    /// How often the file has grown.
    grown: AtomicU64,
    /// How often it was read again and was another one. The pages find their lists by name then.
    moved: AtomicU64,
    /// A task waits until its grown index can be saved.
    is_save_due: AtomicBool,
    /// What the pages were told. Changed only under the hub.
    shown: Mutex<Shown>,
    /// Whether the pages may hear about it.
    is_started: AtomicBool,
    is_closed: AtomicBool,
    /// What binds it to the open session. `None` without one.
    session: Mutex<Option<InSession>>,
    /// See [`File::is_unkept`].
    is_unkept: AtomicBool,
    /// The containers inside it that were opened since then: see [`File::hold_until_kept`].
    held_until_kept: Mutex<VecDeque<Arc<Track>>>,
    indexes: FileIndexes,
    pending: pending::FilePending,
    /// Of a dropped copy that is open without a session: see [`Folders::hold_copy`].
    held_copy: Mutex<Option<std::fs::File>>,
    /// Only in a test that counts them.
    _handle: Option<FileHandle>,
    files: Weak<Shared>,
}

/// How the user named a file, for a session that is made later.
#[derive(Clone)]
struct Given {
    kind: Option<FileKind>,
    origin: Origin,
}

/// What [`Files::read`] needs to know.
struct Reading<'a> {
    id: FileId,
    /// Where the user sees the file.
    path: &'a Path,
    /// Where it is.
    real: &'a Path,
    kind: Option<FileKind>,
    given: Given,
    /// The open session, and its place there.
    session: Option<(Arc<Current>, Arc<Seat>)>,
    /// What is kept of it is of no use: it is read in another way now.
    is_anew: bool,
    /// Its first change state.
    rev: u64,
    /// One of the handles that a test counts. [`Files::read`] takes it.
    handle: Option<FileHandle>,
}

/// A file that was read again, and is not in the hub yet.
pub(crate) struct ReadAgain {
    pub file: Arc<File>,
    /// Where the containers are now that the session knows.
    pub moved: Moved,
    /// The session that was open then.
    pub session: Option<Arc<Current>>,
    /// It was lines and is a document now, or the other way round.
    pub is_other_kind: bool,
}

/// What has become of a try to do something while no step of a file is made. Without success
/// it is given back.
enum AtRest<T, F> {
    Done(T),
    /// A step is being made.
    StepRuns(F),
    /// The file was read again just now: another state of it is open.
    OtherState(F),
}

/// A copy that was made for a file that is being opened. Deleted when it does not open.
struct NewCopy {
    path: PathBuf,
    is_needed: bool,
}

impl NewCopy {
    fn stays(mut self) {
        self.is_needed = true;
    }
}

impl Drop for NewCopy {
    fn drop(&mut self) {
        if !self.is_needed {
            remove_copy(&self.path);
        }
    }
}

/// All open files, for a task that must not keep them.
pub(crate) struct WeakFiles(Weak<Shared>);

impl WeakFiles {
    pub fn upgrade(&self) -> Option<Files> {
        self.0.upgrade().map(|shared| Files { shared })
    }
}

/// The facts of a file that change together with an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shown {
    size: u64,
    records: Option<u64>,
}

impl Drop for Shared {
    fn drop(&mut self) {
        // Nobody upgrades it any more, so the task ends.
        self.links.container_is_closed();
    }
}

impl Files {
    /// Has to be called inside a tokio runtime.
    pub(crate) fn new(
        folders: Folders,
        access: Access,
        caches: bool,
        work: Work,
        hooks: Hooks,
    ) -> Self {
        let runtime = Handle::current();
        let links = PassLinks::new(&hooks);
        let shared = Arc::new_cyclic(|shared| Shared {
            hub: Mutex::default(),
            folders,
            access,
            caches,
            fields: FieldFolders::new(&hooks),
            pools: Pools::default(),
            passes: PassThreads::new(work.clone()),
            conditions: Conditions::default(),
            common: profiles::common::Commons::default(),
            links: links.clone(),
            work,
            watcher: Watcher::start(shared.clone(), &runtime, !hooks.no_watcher),
            hooks,
            runtime,
            lates: Mutex::default(),
            own_copy: OwnCopy::default(),
            is_list_due: AtomicBool::new(false),
            session: Mutex::default(),
            views_sent: AtomicU64::new(0),
            changing: Mutex::default(),
            steps: RwLock::default(),
            is_ending: AtomicBool::new(false),
        });
        let files = Arc::downgrade(&shared);
        shared.runtime.spawn(passes::tidy(files, links));
        Self { shared }
    }

    pub(crate) fn hub(&self) -> MutexGuard<'_, Hub> {
        lock(&self.shared.hub)
    }

    pub(crate) fn downgrade(&self) -> WeakFiles {
        WeakFiles(Arc::downgrade(&self.shared))
    }

    pub(crate) fn folders(&self) -> &Folders {
        &self.shared.folders
    }

    /// The copy of standard input, as long as it is needed here.
    pub(crate) fn own_copy(&self) -> Option<PathBuf> {
        self.shared.own_copy.needed().cloned()
    }

    pub(crate) fn hooks(&self) -> &Hooks {
        &self.shared.hooks
    }

    pub(crate) fn work(&self) -> &Work {
        &self.shared.work
    }

    /// The number of a view that a page has just sent. A higher one is newer.
    pub(crate) fn number_of_view(&self) -> u64 {
        self.shared.views_sent.fetch_add(1, Ordering::Relaxed) + 1
    }

    pub(crate) fn passes(&self) -> &PassThreads {
        &self.shared.passes
    }

    pub(crate) fn conditions(&self) -> &Conditions {
        &self.shared.conditions
    }

    /// Opens a file, or returns the open one and ignores `kind`. Blocks.
    ///
    /// # Errors
    ///
    /// `not_found`, `no_permission`, `is_folder`, `encoding`, `read_failed`,
    /// `changed`.
    pub fn open(&self, path: &Path, kind: Option<FileKind>) -> Result<Arc<File>, Failure> {
        self.open_from(path, kind, Origin::Named, &Cancel::new())
    }

    /// [`open`](Self::open), and the session is told where the file came from.
    pub(crate) fn open_from(
        &self,
        path: &Path,
        kind: Option<FileKind>,
        origin: Origin,
        cancel: &Cancel,
    ) -> Result<Arc<File>, Failure> {
        let (file, is_new) = self.add(path, kind, origin, cancel)?;
        if is_new {
            let hub = self.hub();
            hub.tell_files();
            self.tell_missing(&hub);
            drop(hub);
            self.start(&file);
        }
        Ok(file)
    }

    /// [`open`](Self::open) without its events and without starting the work on
    /// the file: the caller answers its page first, and then calls
    /// [`start`](Self::start) if the file is new. It ends soon after `cancel` is
    /// set, with `cancelled`.
    ///
    /// With a session, the file is in it when this returns. The caller tells the
    /// pages which files are missing then, with [`tell_missing`](Self::tell_missing).
    pub(crate) fn add(
        &self,
        path: &Path,
        kind: Option<FileKind>,
        origin: Origin,
        cancel: &Cancel,
    ) -> Result<(Arc<File>, bool), Failure> {
        loop {
            // Each time: the path can lead elsewhere by now.
            let path = self.shared.access.resolve(path)?;
            let origin = origin.clone();
            if let Some(added) = self.try_to_add(&path, kind, origin, cancel)? {
                return Ok(added);
            }
            if cancel.is_cancelled() {
                return Err(Error::Cancelled.into());
            }
            // A save can be giving this path a new file, on a disk that takes long.
            thread::sleep(STEP_PAUSE);
        }
    }

    /// `None`: it has to be opened anew. A session was made from the open files meanwhile, and
    /// this one belongs to it, too. Or a save is just giving the path a new file.
    fn try_to_add(
        &self,
        path: &Path,
        kind: Option<FileKind>,
        origin: Origin,
        cancel: &Cancel,
    ) -> Result<Option<(Arc<File>, bool)>, Failure> {
        let (id, switches, session) = {
            let mut hub = self.hub();
            if hub.is_switching() {
                return Err(another_session());
            }
            if let Some(file) = hub.file_at(path) {
                return Ok(Some((file, false)));
            }
            if hub.is_taken(path) {
                return Ok(None);
            }
            // Once for all steps: they are about one session.
            (hub.new_file_id(), hub.switches(), self.current())
        };
        // What bigjson has stored elsewhere can be cleared there, so the session gets a
        // copy of its own.
        let made = match &session {
            Some(current) if origin == Origin::Named => {
                match self.copy_of_copy(current, path, cancel) {
                    Ok(made) => made,
                    Err(failure) => {
                        return self.given_up(failure, session.as_ref(), switches, cancel);
                    }
                }
            }
            _ => None,
        };
        let path = made.as_ref().map_or(path, |made| &made.path);
        // Data of a pipe that lies elsewhere came before the session, and is not in it.
        let current = session.as_ref().filter(|current| {
            origin != Origin::Pipe || matches!(current.place_of(path), FilePlace::Copy(_))
        });
        let is_dropped = |current: &&Arc<Current>| {
            origin == Origin::Named && matches!(current.place_of(path), FilePlace::Copy(_))
        };
        let origin = if current.as_ref().is_some_and(is_dropped) {
            Origin::Dropped
        } else {
            origin
        };
        let place = current.and_then(|current| Self::place_at(current, path, &origin));
        let known = place.as_ref().and_then(|place| place.known.as_ref());
        let is_known = known.is_some();
        let known_kind = known.and_then(|known| known.kind);
        let reading = Reading {
            id,
            path,
            real: path,
            kind: kind.or(known_kind),
            given: Given {
                kind,
                origin: origin.clone(),
            },
            session: current.cloned().zip(place.map(|place| place.seat)),
            is_anew: is_known && kind.is_some() && kind != known_kind,
            rev: 0,
            handle: None,
        };
        // Before it is open: when this is stopped, nothing has changed.
        let read = self.read(reading, cancel).and_then(|(file, since)| {
            let moved = match current {
                Some(current) if is_known => self.moved(current, &file, since, Some(cancel))?,
                _ => Moved::nothing(),
            };
            Ok((file, moved))
        });
        let _step = self.in_one_step();
        let (file, moved) = match read {
            Ok(read) => read,
            Err(failure) => {
                return self.given_up(failure, session.as_ref(), switches, cancel);
            }
        };
        let mut hub = self.hub();
        if hub.switches() != switches {
            // The user has asked for it in another session.
            return Err(another_session());
        }
        if !self.is_open_session(session.as_ref()) {
            return Ok(None);
        }
        // Another tab can have opened it meanwhile.
        if let Some(file) = hub.file_at(path) {
            return Ok(Some((file, false)));
        }
        if hub.is_taken(path) {
            return Ok(None);
        }
        hub.add_file(Arc::clone(&file))?;
        // Only a message to the watcher. Under the lock, so that it comes before
        // the one of `close`.
        self.shared.watcher.watch(&file.path);
        drop(hub);
        tracing::info!("Opened {:?}", file.path);
        if let Some(current) = current {
            self.remember(current, &file, kind, origin, moved);
            if is_known {
                Self::take_wanted(current, &file);
            }
        }
        if let Some(made) = made {
            made.stays();
        }
        // In this step: later, the file can be in another session, and this one still has
        // the copy. It can also have no room for it.
        if self.shared.own_copy.is_at(&file.path)
            && let Some(place) = self.shared.own_copy.place.get()
        {
            place.keep(file.key().is_some());
        }
        Ok(Some((file, true)))
    }

    /// The opening of a file has failed. That the session is gone can be the reason: then
    /// the user hears that, or it is opened anew for the one that was made from the open
    /// files.
    fn given_up<T>(
        &self,
        failure: Failure,
        session: Option<&Arc<Current>>,
        switches: u64,
        cancel: &Cancel,
    ) -> Result<Option<T>, Failure> {
        if cancel.is_cancelled() {
            return Err(failure);
        }
        if self.hub().switches() != switches {
            let is_cut_off = failure.code() == ErrorCode::Cancelled;
            return Err(if is_cut_off {
                another_session()
            } else {
                failure
            });
        }
        if self.is_open_session(session) {
            Err(failure)
        } else {
            Ok(None)
        }
    }

    /// Copies a file into the session when it is a copy that bigjson has stored in the
    /// cache, or for another session.
    fn copy_of_copy(
        &self,
        current: &Current,
        path: &Path,
        cancel: &Cancel,
    ) -> Result<Option<NewCopy>, Failure> {
        let is_elsewhere = self.is_copy(path)
            && matches!(current.place_of(path), FilePlace::Path(_))
            // It goes with the reading.
            && !self.shared.own_copy.is_at(path);
        // Without a folder for copies it can only stay where it is.
        let Some(copies) = current.copies().filter(|_| is_elsewhere) else {
            return Ok(None);
        };
        // Who has left the session does not wait for a long copying when it is opened again.
        let is_over = || cancel.is_cancelled() || current.stopping().is_cancelled();
        if let Some(gate) = &self.shared.hooks.copy_gate {
            gate.wait_unless(&is_over);
        }
        let path = copy_into(path, copies, CopyFor::OpenFile, &is_over)?;
        Ok(Some(NewCopy {
            path,
            is_needed: false,
        }))
    }

    /// Whether this is what is open now. `None`: no session.
    fn is_open_session(&self, session: Option<&Arc<Current>>) -> bool {
        match (session, self.current()) {
            (None, None) => true,
            (Some(one), Some(other)) => Arc::ptr_eq(one, &other),
            _ => false,
        }
    }

    /// Starts what runs beside an open file: its index and its profile. From now
    /// on events about it are sent, also about changes on disk.
    pub(crate) fn start(&self, file: &Arc<File>) {
        file.is_started.store(true, Ordering::Release);
        self.start_track(&file.root);
        self.follow_indexes(file);
    }

    /// Starts the index and the profile of a container.
    pub(crate) fn start_track(&self, track: &Track) {
        track.job().start_index(self);
        self.start_profile(track.job());
    }

    /// The open file with this id.
    ///
    /// # Errors
    ///
    /// `not_open`.
    pub fn get(&self, id: FileId) -> Result<Arc<File>, Failure> {
        self.hub().file(id)
    }

    /// Closes a file and ends all its views, in all tabs.
    ///
    /// # Errors
    ///
    /// `not_open`.
    pub fn close(&self, id: FileId) -> Result<(), Failure> {
        let dropped = Some(self.get(id)?.rev());
        let gone = self.take_out(id, dropped, || ())?;
        self.hub().tell_files();
        self.closed(gone);
        Ok(())
    }

    /// Takes a file out of the session and out of the hub. `answer` is called in the step
    /// that ends its views. [`closed`](Self::closed) follows, and the pages are not told
    /// here.
    ///
    /// # Errors
    ///
    /// `not_open`, and those of [`File::may_be_dropped`]. Nothing has changed then.
    pub(crate) fn take_out(
        &self,
        id: FileId,
        dropped: Option<u64>,
        answer: impl FnOnce(),
    ) -> Result<hub::Gone, Failure> {
        self.at_rest(id, dropped, |file, no_step| {
            self.take_out_now(file, no_step, answer)
        })
    }

    /// The same on a thread that must not wait. `None`: a step of the file is being made, or it
    /// was saved a moment ago and the disk is asked first. Nothing has changed then.
    ///
    /// # Errors
    ///
    /// Those of [`take_out`](Self::take_out).
    pub(crate) fn try_to_take_out(
        &self,
        id: FileId,
        dropped: Option<u64>,
        answer: impl FnOnce(),
    ) -> Result<Option<hub::Gone>, Failure> {
        let _step = self.in_one_step();
        if self.was_just_saved(id) {
            return Ok(None);
        }
        let mut act = |file: &File, no_step: &NoStep<'_>| self.take_out_now(file, no_step, answer);
        loop {
            match self.if_at_rest(&*self.get(id)?, dropped, act)? {
                AtRest::Done(gone) => return Ok(Some(gone)),
                AtRest::StepRuns(_) => return Ok(None),
                AtRest::OtherState(again) => act = again,
            }
        }
    }

    /// Does something with an open file while no step of it is made, and stops the one that
    /// is being made. `act` is called in one step with the session.
    ///
    /// Blocks, but holds nothing while it waits: whoever wants to change the session would
    /// wait for the step, too, and everybody else for them.
    fn at_rest<T>(
        &self,
        id: FileId,
        dropped: Option<u64>,
        mut act: impl FnOnce(&File, &NoStep<'_>) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        loop {
            {
                let _step = self.in_one_step();
                let file = self.get(id)?;
                match self.if_at_rest(&file, dropped, act)? {
                    AtRest::Done(done) => return Ok(done),
                    AtRest::OtherState(again) => {
                        act = again;
                        continue;
                    }
                    AtRest::StepRuns(again) => act = again,
                }
                file.stop_step();
            }
            thread::sleep(STEP_PAUSE);
        }
    }

    /// One try of [`at_rest`](Self::at_rest) with the state that was open a moment ago. Never
    /// waits for a step.
    fn if_at_rest<T, F>(
        &self,
        file: &File,
        dropped: Option<u64>,
        act: F,
    ) -> Result<AtRest<T, F>, Failure>
    where
        F: FnOnce(&File, &NoStep<'_>) -> Result<T, Failure>,
    {
        let Some(no_step) = file.last_step_now(dropped)? else {
            return Ok(AtRest::StepRuns(act));
        };
        if !self.is_open_state(file) {
            return Ok(AtRest::OtherState(act));
        }
        act(file, &no_step).map(AtRest::Done)
    }

    /// Whether this state of a file is the one that is open. Another tab can have had it read
    /// again while somebody waited for its steps, and the new state has changes of its own.
    /// As long as its steps are held, it stays the one.
    fn is_open_state(&self, file: &File) -> bool {
        let now = self.get(file.id());
        now.is_ok_and(|now| std::ptr::eq(&*now, file))
    }

    /// Until the file is gone, no step comes between the question and its loss.
    fn take_out_now(
        &self,
        file: &File,
        _no_step: &NoStep<'_>,
        answer: impl FnOnce(),
    ) -> Result<hub::Gone, Failure> {
        let id = file.id();
        let late = self.look_before_the_end(Some(id));
        // Before the answer: whoever hears it can rely on it.
        self.forget(file);
        let mut hub = self.hub();
        Self::tell_late(&hub, &late);
        let gone = hub.remove_file(id)?;
        self.forget_copies_of_others(&hub);
        answer();
        Ok(gone)
    }

    /// To be called after a file was [taken out](Self::take_out), without a lock.
    pub(crate) fn closed(&self, gone: hub::Gone) {
        self.shared.watcher.unwatch(&gone.file.path);
        tracing::info!("Closed {:?}", gone.file.path);
        let own = &self.shared.own_copy;
        if own.is_at(&gone.file.path)
            && let Some(place) = own.place.get().cloned()
        {
            // Deleting a large file can take a while. In a session the reading ends, and
            // the copy goes when the state without it is on the disk.
            self.shared.runtime.spawn_blocking(move || place.end());
        }
        self.let_go_for_good(gone);
    }

    /// The same for a file that was closed or read again. Its passes are ended by
    /// hand: a task that is at its end can hold it for a moment longer. Its indexes on
    /// fields wait in [`File::save_ended_indexes`].
    pub(crate) fn let_go_of_file(&self, gone: hub::Gone) {
        // First: a build has nothing to say of this.
        gone.file.end_indexes();
        for track in gone.file.tracks() {
            self.passes().forget(&track);
        }
        drop(gone);
    }

    /// [`let_go_of_file`](Self::let_go_of_file), and nobody needs its indexes on fields.
    fn let_go_for_good(&self, gone: hub::Gone) {
        let file = Arc::clone(&gone.file);
        self.let_go_of_file(gone);
        file.drop_ended_indexes();
    }

    /// Reads the file again under the same id and ends all its views. Blocks.
    ///
    /// # Errors
    ///
    /// `not_open` and those of [`open`](Self::open). The old file then stays
    /// open.
    pub fn reload(&self, id: FileId, kind: Option<FileKind>) -> Result<Arc<File>, Failure> {
        loop {
            let read = self.read_again(id, kind, &Cancel::new())?;
            let dropped = Some(self.get(id)?.rev());
            if self.put_back(&read, kind, dropped, |_| ())? {
                return Ok(read.file);
            }
        }
    }

    /// Puts the new state of a file into the place of the old one, and ends the views of
    /// that. `answer` is called before the pages are told. `false`: a session was made
    /// from the open files meanwhile, so the file has to be read again for it.
    ///
    /// # Errors
    ///
    /// `not_open`, and those of [`File::may_be_dropped`]. Nothing has changed then.
    pub(crate) fn put_back(
        &self,
        read: &ReadAgain,
        kind: Option<FileKind>,
        dropped: Option<u64>,
        answer: impl FnOnce(&File),
    ) -> Result<bool, Failure> {
        let gone = self.at_rest(read.file.id, dropped, |before, no_step| {
            self.replace(read, kind, (before, no_step), answer)
        })?;
        let Some(gone) = gone else {
            return Ok(false);
        };
        let file = &read.file;
        if gone.file.path == file.path {
            self.let_go_for_good(gone);
        } else {
            self.closed(gone);
        }
        self.start_again(file);
        Ok(true)
    }

    /// The part of [`put_back`](Self::put_back) that nobody may come between. `None`: a
    /// session was made meanwhile.
    fn replace(
        &self,
        read: &ReadAgain,
        kind: Option<FileKind>,
        (before, _no_step): (&File, &NoStep<'_>),
        answer: impl FnOnce(&File),
    ) -> Result<Option<hub::Gone>, Failure> {
        let file = &read.file;
        let session = read.session.as_ref();
        // Until the state has the lists where they are now, too.
        let _turn = session.map(|it| it.trees_turn());
        // The state can be large: not under the hub. It has the path of the old state
        // of the file.
        let old = shown_path(&before.path);
        let known = session.map(|it| it.trees_of(&old)).unwrap_or_default();
        let mut hub = self.hub();
        if !self.is_open_session(read.session.as_ref()) {
            return Ok(None);
        }
        if before.pending_now().first_rev >= file.rev() {
            // It was compared with a state that another reload has replaced meanwhile.
            file.has_moved();
        }
        file.goes_on_after(before);
        let gone = hub.replace_file(Arc::clone(file))?;
        if read.is_other_kind {
            hub.trees.clear(file.id);
        } else {
            for (list, tree) in known {
                // One that no page has asked for yet moves, too.
                hub.trees.begin(file.id, &list, tree);
            }
            hub.trees.follow(file.id, |path| read.moved.of(path));
            hub.trees.is_all_known(file.id);
        }
        self.forget_copies_of_others(&hub);
        answer(file);
        hub.tell_files();
        if gone.file.path != file.path {
            // The copy of the session took the place of the one that was open.
            self.shared.watcher.watch(&file.path);
        }
        drop(hub);
        #[cfg(test)]
        if let Some(current) = session {
            current.has_moved_in_the_hub();
        }
        Self::remember_again(read, kind);
        read.session
            .iter()
            .for_each(|it| Self::take_wanted(it, file));
        Ok(Some(gone))
    }

    /// The new state of an open file, which is not in the hub yet. Blocks. It ends
    /// as [`add`](Self::add) does.
    pub(crate) fn read_again(
        &self,
        id: FileId,
        kind: Option<FileKind>,
        cancel: &Cancel,
    ) -> Result<ReadAgain, Failure> {
        self.read_again_with(id, kind, false, cancel)
    }

    /// The same, and all indexes of the file are deleted before.
    ///
    /// # Errors
    ///
    /// `no_session`, `write_failed`, and those of [`read_again`](Self::read_again).
    pub(crate) fn read_anew(&self, id: FileId, cancel: &Cancel) -> Result<ReadAgain, Failure> {
        self.read_again_with(id, None, true, cancel)
    }

    fn read_again_with(
        &self,
        id: FileId,
        kind: Option<FileKind>,
        is_rebuild: bool,
        cancel: &Cancel,
    ) -> Result<ReadAgain, Failure> {
        loop {
            let (old, session, seat, path) = {
                // All of one session: the file can be handed over to another one.
                let _step = self.in_one_step();
                let old = self.get(id)?;
                // Of an open copy, the session has one of its own.
                let (path, seat) = (old.path_in_session(), old.seat());
                (old, self.current(), seat, path)
            };
            let session = session.as_ref();
            if is_rebuild {
                can_be_rebuilt(session, seat.as_ref())?;
            }
            let how = (kind, is_rebuild);
            let failure = match self.read_for((session, seat), &old, &path, how, cancel) {
                // The old indexes are of no use any more, and are still there.
                Ok(read) if is_rebuild && read.file.index_folder().is_none() => not_cleared(),
                Ok(read) => return Ok(read),
                Err(failure) => failure,
            };
            let _step = self.in_one_step();
            if self.is_open_session(session) {
                if let Some(current) = session {
                    Self::is_still_open(current, &old);
                }
                return Err(failure);
            }
            // The session it was read for is gone, and that can be the reason. This one
            // has nothing to do with the old folder any more.
            if cancel.is_cancelled() {
                return Err(failure);
            }
        }
    }

    /// The state of an open file that is at `path` now, for this session and its place
    /// there.
    fn read_for(
        &self,
        (session, seat): (Option<&Arc<Current>>, Option<Arc<Seat>>),
        old: &File,
        path: &Path,
        (kind, is_rebuild): (Option<FileKind>, bool),
        cancel: &Cancel,
    ) -> Result<ReadAgain, Failure> {
        // A link can lie there now, so where it leads is checked again.
        let real = self.shared.access.resolve(path)?;
        let given = Given {
            kind: kind.or(old.given.kind),
            ..old.given.clone()
        };
        let kind = kind.unwrap_or(old.kind);
        let reading = Reading {
            id: old.id,
            path,
            real: &real,
            kind: Some(kind),
            given,
            session: session.cloned().zip(seat),
            is_anew: is_rebuild || kind != old.kind,
            // Until it is put back, the old state can go on.
            rev: old.rev() + 1,
            handle: None,
        };
        let (file, since) = self.read(reading, cancel)?;
        // The pages know the open state, and the session maybe an older one.
        let since_open = self.since(old, &file, &real);
        if since_open == Since::Changed {
            file.has_moved();
        }
        let moved = match session {
            Some(current) if file.seat().is_some() => {
                // A reload of just before can still be bringing its places to the state, and
                // from these this one starts.
                drop(current.trees_turn());
                self.moved(current, &file, since, Some(cancel))?
            }
            // Only a session keeps a state of the file to compare it with.
            _ => Moved::as_a_whole(since_open),
        };
        Ok(ReadAgain {
            file,
            moved,
            session: session.cloned(),
            is_other_kind: kind != old.kind,
        })
    }

    /// What has become of an open file that was read again. When that
    /// cannot be found out it counts as changed: the new state was read already.
    fn since(&self, old: &File, new: &File, real: &Path) -> Since {
        let before = old.identity();
        if new.identity() == before {
            return Since::Same;
        }
        let _still = self.shared.own_copy.hold(&new.path);
        match compare(real, &before, to_core(new.kind)) {
            Ok(DiskState::Same | DiskState::Grown(_)) => Since::Same,
            Ok(DiskState::Changed | DiskState::Gone) | Err(_) => Since::Changed,
        }
    }

    /// As [`start`](Self::start), for a file whose folder is watched already.
    pub(crate) fn start_again(&self, file: &Arc<File>) {
        tracing::info!("Read {:?} again", file.path);
        self.start(file);
        // It can have changed since it was read.
        self.check(file);
    }

    /// In the order in which they were opened.
    #[must_use]
    pub fn list(&self) -> Vec<OpenFile> {
        self.hub().list()
    }

    /// Whether a path leads to a file that is open here, under whatever name. The
    /// system is asked, not the names: a hard link has a name of its own. Blocks.
    ///
    /// An open file that is gone from its path is no such file. A path to which a save is just
    /// giving a new file counts.
    pub(crate) fn is_open_at(&self, path: &Path) -> bool {
        // Opening a pipe would wait for the one who writes to it.
        let is_file = |path: &Path| std::fs::metadata(path).is_ok_and(|facts| facts.is_file());
        if self.hub().is_taken(path) {
            return true;
        }
        is_file(path)
            && self.paths().iter().any(|open| {
                // The system may refuse to open one that it has under this name.
                open == path || (is_file(open) && is_same_file(path, open).unwrap_or(false))
            })
    }

    pub(crate) fn paths(&self) -> Vec<PathBuf> {
        let hub = self.hub();
        hub.files().iter().map(|file| file.path.clone()).collect()
    }

    /// Names the file that bigjson itself is going to write. There is one at
    /// most, and it is not open yet. When it is closed, `place` ends.
    pub(crate) fn set_own_copy(&self, path: &Path, place: Place) {
        let own = &self.shared.own_copy;
        let is_first = own.place.set(place).is_ok() && own.path.set(path.to_owned()).is_ok();
        debug_assert!(is_first, "standard input is read once");
    }

    /// Its path, when it is open.
    pub(crate) fn own_copy_if_open(&self) -> Option<PathBuf> {
        let path = self.shared.own_copy.path.get()?;
        self.hub().file_at(path)?;
        Some(path.clone())
    }

    /// Nothing more is written into it.
    pub(crate) fn own_copy_is_complete(&self) {
        let own = &self.shared.own_copy;
        let hub = self.hub();
        own.is_complete.store(true, Ordering::Release);
        if own
            .path
            .get()
            .is_some_and(|path| hub.file_at(path).is_some())
        {
            hub.tell_files();
        }
    }

    /// Writes a part of the file that was named with
    /// [`set_own_copy`](Self::set_own_copy), and has the open file looked at.
    /// The system may report the writes to an open file late or not at all.
    pub(crate) fn write_own_copy<T>(&self, path: &Path, write: impl FnOnce() -> T) -> T {
        let written = {
            let _turn = self.shared.own_copy.hold(path);
            write()
        };
        let file = self.hub().file_at(path);
        if let Some(file) = file {
            self.shared.watcher.mark(&file);
        }
        written
    }

    /// Tells all pages which files are open, a moment later and once for all calls
    /// that come until then. When many files are closed, the whole list would
    /// otherwise go out for each of them. Whether this call is the first of them.
    pub(crate) fn tell_files_soon(&self) -> bool {
        if self.shared.is_list_due.swap(true, Ordering::AcqRel) {
            return false;
        }
        let shared = Arc::downgrade(&self.shared);
        let gate = self.shared.hooks.list_gate.clone();
        self.shared.runtime.spawn(async move {
            tokio::time::sleep(LIST_PAUSE).await;
            if let Some(gate) = gate {
                let _ = tokio::task::spawn_blocking(move || gate.wait(&Cancel::new())).await;
            }
            if let Some(shared) = shared.upgrade() {
                let hub = lock(&shared.hub);
                // A file that is closed after this is told by the next task.
                shared.is_list_due.store(false, Ordering::Release);
                hub.tell_files();
            }
        });
        true
    }

    /// Tells the pages of a failure that no request has caused. Without a page
    /// the next one learns of it.
    pub(crate) fn report(&self, failure: Failure) {
        self.hub().tell_failure(failure);
    }

    /// Failures of the start, for the first tab.
    pub(crate) fn report_to_first_tab(&self, failures: impl Iterator<Item = Failure>) {
        self.hub().startup.extend(failures);
    }

    /// Closes all files and ends all tabs. Nothing can be opened after it. The session
    /// is written and let go. Gives what the user has to hear of that.
    pub(crate) fn stop(&self) -> Vec<Failure> {
        let gone = {
            let mut hub = self.hub();
            // What is being opened for it is not needed any more.
            if let Some(current) = self.current() {
                current.stopping().cancel();
            }
            hub.stop()
        };
        self.shared.passes.stop();
        self.shared.watcher.stop();
        gone.files().iter().for_each(|file| file.end_indexes());
        if self.shared.is_ending.swap(true, Ordering::AcqRel) {
            // The first call does the rest. It can hang with the disk.
            return Vec::new();
        }
        // A switch that runs lets go of the session before, which has to be written.
        let _one = self.one_change();
        let told = self.let_go(gone.files());
        // Dropped without the lock: this can close files.
        drop(gone);
        told
    }

    /// The name on the page. That of a copy is in its name file.
    fn name_of(&self, path: &Path) -> String {
        let copy = self.shared.access.is_copy_of_session(path);
        let name = copy.then(|| name_beside(path)).flatten();
        name.unwrap_or_else(|| shown_name(&self.shared.folders, path))
    }

    /// Reads what has to be known before a file can be shown. Also says what the
    /// session knew of it.
    fn read(
        &self,
        mut reading: Reading<'_>,
        cancel: &Cancel,
    ) -> Result<(Arc<File>, Since), Failure> {
        if let Some(handles) = &self.shared.hooks.handles {
            reading.handle = Some(handles.take().ok_or_else(no_handles)?);
        }
        if let Some(gate) = &self.shared.hooks.open_gate {
            gate.wait(cancel);
        }
        let source = {
            let _still = self.shared.own_copy.hold(reading.path);
            SourceFile::open(reading.real).map_err(failure_of_file)?
        };
        self.file_of(reading, source, None, cancel)
    }

    /// The second half of [`read`](Self::read), for a file that is open already. `counted` is
    /// the index of its lines, when they were counted while they were written.
    fn file_of(
        &self,
        reading: Reading<'_>,
        source: SourceFile,
        counted: Option<Counted>,
        cancel: &Cancel,
    ) -> Result<(Arc<File>, Since), Failure> {
        let Reading {
            id,
            path,
            real,
            kind,
            given,
            session,
            is_anew,
            rev,
            handle,
        } = reading;
        let is_detected = kind.is_none();
        let start = first_record_offset(&source)?;
        let kind = detect_kind(&source, start, path, kind.map(to_core))?;
        if cancel.is_cancelled() {
            return Err(Error::Cancelled.into());
        }
        // Everything that fails early has done so: from here on, old indexes can go.
        let mut is_unkept = false;
        let (source, before, session, since) = match session {
            None => (source, None, None, Since::Same),
            Some((current, seat)) => {
                let _still = self.shared.own_copy.hold(path);
                let found =
                    match_with_folder(&current, &seat, source, kind, real, is_anew, is_detected)?;
                is_unkept = found.is_unkept;
                let Matched {
                    source,
                    before,
                    folder,
                    since,
                    ..
                } = found;
                let session = InSession {
                    seat,
                    folder,
                    stand_in: None,
                };
                (source, before, Some(session), since)
            }
        };
        let identity = source.identity().clone();
        let size = identity.size;
        let source = Arc::new(source);
        let folder = session.as_ref().filter(|_| !is_unkept);
        let folder = folder.and_then(|it| it.folder.clone());
        let containers = match &folder {
            Some(folder) if kind == kind::FileKind::Json => {
                Containers::saved_in(folder.clone(), identity.clone())
            }
            _ => Containers::new(),
        };
        let mut lines = None;
        let container: Arc<dyn Container> = match kind {
            kind::FileKind::Jsonl => {
                // Without a session, the copy goes when bigjson ends.
                let is_cached =
                    session.is_none() && self.shared.caches && !self.shared.own_copy.is_at(path);
                let kept = if let Some(folder) = folder {
                    // The state that its indexes describe.
                    let identity = before.clone().unwrap_or_else(|| identity.clone());
                    Some(Kept::Session { folder, identity })
                } else {
                    is_cached.then(|| {
                        Kept::Cache(CacheEntry {
                            folder: self.shared.folders.index.clone(),
                            file: path.to_owned(),
                            identity: identity.clone(),
                        })
                    })
                };
                let container = match (before, counted) {
                    (None, None) => Arc::new(self.timed(Lines::new(source.clone(), start, kept))),
                    (None, Some(counted)) => {
                        let lines = Lines::counted(source.clone(), start, kept, counted);
                        Arc::new(self.timed(lines))
                    }
                    // It has grown since: the index goes on where it ended.
                    (Some(before), _) => {
                        let old: Arc<dyn ReadAt> =
                            Arc::new(FirstBytes::new(source.clone(), before.size));
                        let lines = self.timed(Lines::new(old, start, kept));
                        lines.grow(source.clone(), identity);
                        Arc::new(lines)
                    }
                };
                lines = Some(Arc::clone(&container));
                container
            }
            // It can begin with any amount of white space.
            kind::FileKind::Json => containers.document_until(source.clone(), start, cancel)?,
        };
        let progress = container.progress();
        let root = Arc::clone(&container);
        let file = Arc::new_cyclic(|file| File {
            id,
            path: path.to_owned(),
            name: self.name_of(path),
            kind: match kind {
                kind::FileKind::Jsonl => FileKind::Jsonl,
                kind::FileKind::Json => FileKind::Json,
            },
            given,
            lines,
            containers,
            root: Track::root(file.clone(), id, container, self.shared.links.clone()),
            inside: Mutex::default(),
            disk: Mutex::new(Disk::new(source)),
            grown: AtomicU64::new(0),
            moved: AtomicU64::new(0),
            is_save_due: AtomicBool::new(false),
            shown: Mutex::new(Shown {
                size,
                // From the cache.
                records: progress.done.then_some(progress.records),
            }),
            is_started: AtomicBool::new(false),
            is_closed: AtomicBool::new(false),
            session: Mutex::new(session),
            is_unkept: AtomicBool::new(is_unkept),
            held_until_kept: Mutex::default(),
            indexes: FileIndexes::default(),
            pending: pending::FilePending::new(root, kind, rev),
            held_copy: Mutex::new(self.shared.folders.hold_copy(real)),
            _handle: handle,
            files: Arc::downgrade(&self.shared),
        });
        file.measure_indexes();
        Ok((file, since))
    }
}

impl File {
    /// As the pages show it.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn id(&self) -> FileId {
        self.id
    }

    /// Canonical.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The container at a path. Its index is running or done. The same one for
    /// all tabs, as long as someone holds it. Blocks.
    ///
    /// # Errors
    ///
    /// `container_gone` for every path that cannot be opened; `read_failed`,
    /// `changed`, `cancelled`.
    pub fn container(
        &self,
        path: &protocol::ContainerPath,
        cancel: &Cancel,
    ) -> Result<Arc<dyn Container>, Failure> {
        Ok(self.track(path, cancel)?)
    }

    pub(crate) fn track(
        &self,
        path: &protocol::ContainerPath,
        cancel: &Cancel,
    ) -> Result<Arc<Track>, Failure> {
        if path.0.is_empty() {
            return Ok(Arc::clone(&self.root));
        }
        let gone = || Failure::from(Error::ContainerGone);
        let core_path = convert::container_path(path).ok_or_else(gone)?;
        let key = track::key(path);
        let grown = self.grown.load(Ordering::Acquire);
        if let Some(track) = self.held(&key)
            && track.is_checked_at(grown)
        {
            return Ok(track);
        }
        // Without a lock: this reads the file.
        let root = self.root.job().container();
        let container =
            self.containers
                .open(root, &core_path, cancel)
                .map_err(|error| match error.code() {
                    CoreCode::BadId => gone(),
                    _ => error.into(),
                })?;
        Ok(self.track_of(path, container, grown))
    }

    /// The list or the object that these names lead to, also one that breaks off with the
    /// document. Its index need not have come there. Blocks.
    ///
    /// # Errors
    ///
    /// Those of [`Containers::open_by_names`].
    pub(crate) fn track_by_names(
        &self,
        names: &[String],
        cancel: &Cancel,
    ) -> Result<Arc<Track>, Error> {
        let grown = self.grown.load(Ordering::Acquire);
        let root = self.root.job().container();
        let (path, container) = self.containers.open_by_names(root, names, cancel)?;
        Ok(self.track_of(&restore::shown_container(path), container, grown))
    }

    /// The one that somebody holds, or a new one.
    fn track_of(
        &self,
        path: &protocol::ContainerPath,
        container: Arc<dyn Container>,
        grown: u64,
    ) -> Arc<Track> {
        let key = track::key(path);
        let mut inside = lock(&self.inside);
        if let Some(track) = inside.get(&key).and_then(Weak::upgrade)
            && track.is_for(&container)
        {
            // The line that holds it did not go on when the file grew.
            track.set_checked_at(grown);
            return track;
        }
        inside.retain(|_, track| track.strong_count() > 0);
        let track = Track::inside(
            self.root.job().owner(),
            self.id,
            path.clone(),
            container,
            grown,
            self.root.links().clone(),
        );
        inside.insert(key, Arc::downgrade(&track));
        drop(inside);
        // Closed meanwhile: `close` can have missed the new one.
        if self.is_closed() {
            track.job().cancel();
        }
        self.hold_until_kept(&track);
        if let Some(shared) = self.files.upgrade() {
            track.job().start_index(&Files { shared });
        }
        track
    }

    /// All its containers that somebody holds.
    fn tracks(&self) -> Vec<Arc<Track>> {
        let inside = lock(&self.inside);
        let inside = inside.values().filter_map(Weak::upgrade);
        inside.chain([Arc::clone(&self.root)]).collect()
    }

    fn held(&self, key: &str) -> Option<Arc<Track>> {
        lock(&self.inside).get(key).and_then(Weak::upgrade)
    }

    /// The container at a path, if somebody holds it.
    fn held_track(&self, path: &protocol::ContainerPath) -> Option<Arc<Track>> {
        if path.0.is_empty() {
            Some(Arc::clone(&self.root))
        } else {
            self.held(&track::key(path))
        }
    }

    /// The number of the latest change state. It never goes down for one [`FileId`].
    #[must_use]
    pub fn rev(&self) -> u64 {
        self.pending_now().rev
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.is_closed.load(Ordering::Acquire)
    }

    /// Whether a thread indexes something in it, or may still save the index.
    fn is_being_indexed(&self) -> bool {
        self.tracks()
            .iter()
            .any(|track| track.job().is_being_indexed())
    }

    /// Ends the work on the file. What reads it at this moment stops soon.
    fn close(&self) {
        self.is_closed.store(true, Ordering::Release);
        // At once, and not when the last thread lets go of the file.
        drop(lock(&self.held_copy).take());
        self.root.job().cancel();
        for track in lock(&self.inside).values().filter_map(Weak::upgrade) {
            track.job().cancel();
        }
    }

    /// It was read again and is another file than the open one.
    fn has_moved(&self) {
        self.moved.store(1, Ordering::Release);
    }

    /// Where the list or object with this name is in the object that a document is. Blocks.
    ///
    /// # Errors
    ///
    /// `container_gone`, also when the file is no such object; those of
    /// [`Containers::find`](bigjson_core::container::Containers::find).
    pub(crate) fn named(&self, name: String, cancel: &Cancel) -> Result<ContainerPath, Failure> {
        let root = self.root.job().container();
        let path = self.containers.find(root, &[name], cancel)?;
        Ok(restore::shown_container(path))
    }

    /// The caller holds the hub, so that no event comes in between.
    pub(crate) fn info(&self) -> OpenFile {
        let Shown { size, records } = *lock(&self.shown);
        OpenFile {
            id: self.id,
            path: shown_path(&self.path),
            name: self.name.clone(),
            kind: self.kind,
            holds: convert::view_kind(self.root.kind()),
            size,
            pending: self.pending_now().count,
            records,
            input: self
                .files
                .upgrade()
                .and_then(|files| files.own_copy.state(&self.path))
                // It came through a pipe of an earlier run.
                .or_else(|| {
                    let seat = self.seat()?;
                    seat.is_piped.then_some(InputState::Ended)
                }),
            indexes: self.index_bytes(),
            moved: Some(self.moved.load(Ordering::Acquire)).filter(|times| *times > 0),
        }
    }
}

pub(crate) fn to_core(kind: FileKind) -> kind::FileKind {
    match kind {
        FileKind::Jsonl => kind::FileKind::Jsonl,
        FileKind::Json => kind::FileKind::Json,
    }
}

/// The message names the path, and it is written as the user knows it. That there is no handle
/// says nothing about the file.
fn failure_of_file(error: Error) -> Failure {
    if matches!(&error, Error::Read(reason) if is_out_of_handles(reason)) {
        return no_handles();
    }
    let shown = |path: PathBuf| PathBuf::from(shown_path(&path));
    match error {
        Error::NotFound { path } => Error::NotFound { path: shown(path) },
        Error::NoPermission { path } => Error::NoPermission { path: shown(path) },
        Error::IsFolder { path } => Error::IsFolder { path: shown(path) },
        error => error,
    }
    .into()
}

/// Whether this program may not open more files: `EMFILE`, which is 24 on Linux and on macOS.
#[cfg(unix)]
fn is_out_of_handles(error: &io::Error) -> bool {
    error.raw_os_error() == Some(24)
}

/// Windows has no such limit for files that are opened as here.
#[cfg(not(unix))]
fn is_out_of_handles(_error: &io::Error) -> bool {
    false
}

/// For a file that was being opened while the session changed.
fn another_session() -> Failure {
    Failure::said(ErrorCode::Cancelled, sessions::OPENED_MEANWHILE.clone())
}

/// What a request names and is not there.
#[derive(Clone, Copy, Debug)]
pub(crate) enum NotOpen {
    File,
    List,
    Tab,
}

/// For a request that names a file or a view that is not there.
pub(crate) fn not_open(what: NotOpen) -> Failure {
    let text = match what {
        NotOpen::File => &texts::FILE_NOT_OPEN,
        NotOpen::List => &texts::LIST_NOT_OPEN,
        NotOpen::Tab => &texts::TAB_NOT_OPEN,
    };
    Failure::said(ErrorCode::NotOpen, text.clone())
}

#[cfg(test)]
mod tests {
    use bigjson_core::container::{self, Direction, Query};
    use bigjson_core::jsonl::Counter;
    use bigjson_core::limits::MIB;

    use super::*;
    use crate::server::testing::runtime;

    #[cfg(unix)]
    #[test]
    fn a_file_without_a_handle_says_so() {
        let of_system = |code| failure_of_file(io::Error::from_raw_os_error(code).into());
        assert_eq!(of_system(24), no_handles());
        // Any other error is one of the file.
        assert_ne!(of_system(5), no_handles());
    }

    #[test]
    fn the_list_is_told_once_for_many_closes() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let folders = Folders::under(folder.path(), folder.path());
        let access = Access::new(&folders);
        let files = Files::new(folders, access, false, Work::new(), Hooks::default());
        let hub = files.hub();
        // Nothing is told as long as the hub is held.
        let first = [(); 3].map(|()| files.tell_files_soon());
        assert_eq!(first, [true, false, false]);
        drop(hub);
        let tab = files.hub().add_tab().expect("it runs");
        tab.is_greeted.store(true, Ordering::Release);
        files.tell_files_soon();
        let told = async { tokio::time::timeout(Duration::from_secs(20), tab.next()).await };
        let told = runtime.block_on(told).expect("no list came");
        assert!(told.expect("the tab is open").contains("files.updated"));
        // The next close is told again.
        let until = std::time::Instant::now() + Duration::from_secs(20);
        while !files.tell_files_soon() {
            assert!(
                std::time::Instant::now() < until,
                "no list is told any more"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        files.stop();
    }

    /// A file that was just written is open already.
    #[test]
    fn an_open_file_is_made_of_a_source() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&folders);
        let hooks = Hooks {
            no_watcher: true,
            ..Hooks::default()
        };
        let files = Files::new(folders, access, false, Work::new(), hooks);
        let lines = &b"\xef\xbb\xbf{\"a\":1}\n[2]\n\n3"[..];
        for (name, text) in [("a.jsonl", lines), ("b.json", b" [1, 2, 3]")] {
            let path = folder.path().join(name);
            std::fs::write(&path, text).expect("it is written");
            let opened = files.open(&path, None).expect("it opens");
            let mut counter = Counter::new(3);
            counter.add(&text[3..]);
            for counted in [None, Some(counter.finish())] {
                let reading = Reading {
                    id: opened.id(),
                    path: &opened.path,
                    real: &opened.path,
                    kind: None,
                    given: opened.given.clone(),
                    session: None,
                    is_anew: false,
                    rev: 5,
                    handle: None,
                };
                let source = SourceFile::open(&opened.path).expect("it opens");
                let made = files.file_of(reading, source, counted, &Cancel::new());
                let (made, since) = made.expect("it is made");
                assert!(matches!(since, Since::Same));
                assert_eq!((made.rev(), made.pending_now().count), (5, 0));
                assert_eq!(made.identity(), opened.identity());
                let looks = [&opened, &made].map(|file| {
                    let root = &file.root;
                    root.index(&Cancel::new()).expect("it is indexed");
                    let query = Query {
                        from: container::Place::Offset(0),
                        direction: Direction::Forward,
                        count: 9,
                        inclusive: true,
                    };
                    let found = root.records(&query, &Cancel::new()).expect("it reads");
                    let OpenFile {
                        path, name, kind, ..
                    } = file.info();
                    (path, name, kind, file.info().size, found, root.progress())
                });
                assert_eq!(looks[0], looks[1], "{name}");
            }
        }
        files.stop();
    }

    #[test]
    fn opening_a_document_can_be_stopped() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.json");
        let blanks = vec![b' '; 16 * MIB as usize];
        std::fs::write(&path, [&blanks[..], b"[1]"].concat()).expect("it is written");
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&folders);
        let hooks = Hooks {
            no_watcher: true,
            ..Hooks::default()
        };
        let files = Files::new(folders, access, false, Work::new(), hooks);

        let stopped = Cancel::new();
        stopped.cancel();
        let code = |result: Result<_, Failure>| result.err().map(|failure| failure.code());
        let opened = files.add(&path, None, Origin::Named, &stopped).map(drop);
        assert_eq!(code(opened), Some(ErrorCode::Cancelled));
        assert!(files.list().is_empty());

        let file = files.open(&path, None).expect("it opens");
        let read = files.read_again(file.id(), None, &stopped).map(drop);
        assert_eq!(code(read), Some(ErrorCode::Cancelled));
        let read = files.read_again(file.id(), None, &Cancel::new()).map(drop);
        assert_eq!(code(read), None);
        files.stop();
    }
}
