//! Another session takes the place of the one that is open (design spec, section 14a,
//! "Switching").
//!
//! A switch runs on a thread that may block, and one at a time: see
//! [`Files::one_change`]. The hub changes in two steps. First all files go, and from
//! then on it says that nothing is open and tells no list. Then the files of the other
//! session are opened, and one step tells them together with their session.
//!
//! A session that is made from the open files closes none ("A session from open files").
//! What takes time comes first: its folder, and the copies. Then one step hands the files
//! over, and their indexes follow.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{
    Arc, Mutex, MutexGuard, PoisonError, RwLockReadGuard, RwLockWriteGuard, TryLockError,
};
use std::time::{Duration, Instant};

use bigjson_core::cancel::Cancel;
use bigjson_core::error::Error;
use bigjson_core::source::SourceFile;
use bigjson_text::{Text, sessions};

use super::pending::STEP_PAUSE;
use super::restore::{InSession, Seat, StandIn};
use super::{File, Files, Hub, Track, lock};
use crate::browse::{CopyFor, copy_into, shown_path};
use crate::failure::Failure;
use crate::pipe::Place;
use crate::protocol::{
    ErrorCode, HistoryEntry, MissingFile, OpenSession, SessionPlace, SessionView,
};
use crate::saved_sessions::{FileKey, FilePlace, NamedContainer, Origin, SavedFile, State};
use crate::session::saved::Current;

/// How long the threads that index closed files may take to end. They stop as soon as
/// they look at their signal, unless the disk does not answer.
const INDEX_END_MAX: Duration = Duration::from_secs(2);

/// Files whose indexes are handed over at the same time.
const KEEPERS: usize = 8;

/// What a new session starts with.
#[derive(Clone, Debug, Default)]
pub(crate) struct Histories {
    pub filters: Vec<HistoryEntry>,
    pub queries: Vec<HistoryEntry>,
}

/// A set of the reasons to ask before the open files are closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Reasons(u8);

impl Reasons {
    const NONE: Self = Self(0);
    const CHANGES: Self = Self(1);
    const PIPED: Self = Self(2);
    const UNSAVED: Self = Self(4);
    const EXPORT: Self = Self(8);
    const READING: Self = Self(16);
    const ALL: Self = Self(31);
    /// With these something is lost.
    const LOSING: Self = Self(1 | 2);

    fn has(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

/// What a tab was asked last before the open files were to be closed. `force` says yes to
/// that.
#[derive(Debug, Default)]
pub(crate) struct Asked(Mutex<Option<Reasons>>);

impl Asked {
    /// What a request says yes to. One of a tab that was not asked says it to all.
    fn yes(&self, force: bool) -> Reasons {
        if force {
            lock(&self.0).unwrap_or(Reasons::ALL)
        } else {
            Reasons::NONE
        }
    }

    /// Asks, unless `yes` covers every reason. The question names all of them, in the order
    /// of `reasons`, with `unsaved` behind those with which something is lost.
    fn ask(
        &self,
        yes: Reasons,
        reasons: Vec<(Reasons, Text)>,
        unsaved: Option<&str>,
    ) -> Result<(), Failure> {
        let held = unsaved.map_or(Reasons::NONE, |_| Reasons::UNSAVED);
        let held = (reasons.iter()).fold(held, |all, (reason, _)| Reasons(all.0 | reason.0));
        if yes.has(held) {
            return Ok(());
        }
        *lock(&self.0) = Some(held);
        let mut texts: Vec<Text> = match unsaved {
            // One sentence about both.
            Some(unsaved) if reasons.len() == 1 => {
                let both = reasons.into_iter();
                both.map(|(_, reason)| and_unsaved(&reason, &sessions::LOSE_BOTH, unsaved))
                    .collect()
            }
            _ => {
                let losing = reasons.iter();
                let losing = losing.filter(|(reason, _)| Reasons::LOSING.has(*reason));
                let losing = losing.count();
                let mut texts: Vec<Text> = reasons.into_iter().map(|(_, text)| text).collect();
                if let Some(unsaved) = unsaved {
                    texts.insert(losing, sessions::unsaved_switch(unsaved));
                }
                texts
            }
        };
        let mut question = Failure::said(ErrorCode::Busy, texts.remove(0));
        // A line for each, and none is changed.
        for text in texts {
            question.message.push('\n');
            question.message.push_str(text.as_str());
        }
        Err(question)
    }
}

/// The question about `reason` and about a session that cannot be written.
fn and_unsaved(reason: &Text, question: &Text, unsaved: &str) -> Text {
    // Without its own question.
    let first = reason.as_str().split_once(". ");
    let first = first.map_or(reason.as_str(), |(first, _)| first);
    sessions::and_unsaved(first, question, unsaved)
}

/// The files of one session are closed, and those of the next are not open yet. Dropped,
/// also after a panic, it ends that.
struct Between<'a>(&'a Files);

impl Drop for Between<'_> {
    fn drop(&mut self) {
        let mut hub = self.0.hub();
        if hub.end_switch() {
            hub.tell_files();
            self.0.tell_session(&hub);
        }
    }
}

impl Files {
    /// Held while the session changes, so that the end of bigjson waits for that.
    pub(super) fn one_change(&self) -> MutexGuard<'_, ()> {
        lock(&self.shared.changing)
    }

    /// Held by what puts a file into the hub and into the session, or takes it out of
    /// both: a change of the session sees both or none.
    pub(crate) fn in_one_step(&self) -> RwLockReadGuard<'_, ()> {
        let steps = self.shared.steps.read();
        steps.unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits without a place in the line. A save holds a step while its file gets its name, and
    /// on a disk that hangs that can take for ever: behind somebody who stands in line, every
    /// close and every opening of a file would wait, too.
    pub(super) fn alone(&self) -> RwLockWriteGuard<'_, ()> {
        loop {
            match self.shared.steps.try_write() {
                Ok(steps) => return steps,
                Err(TryLockError::Poisoned(steps)) => return steps.into_inner(),
                Err(TryLockError::WouldBlock) => std::thread::sleep(STEP_PAUSE),
            }
        }
    }

    /// Whether the open files may be closed for another session. `force` says yes to what
    /// `asked` says the tab was asked, and to nothing that has come up since then. Gives why
    /// the open session cannot be written, when that was looked at. Blocks.
    ///
    /// # Errors
    ///
    /// `busy`, with every reason to ask, one in a line.
    pub(crate) fn may_switch(&self, force: bool, asked: &Asked) -> Result<Option<String>, Failure> {
        let yes = asked.yes(force);
        if yes == Reasons::ALL {
            return Ok(None);
        }
        // First, because it can wait for the disk.
        let unsaved = self.unsaved();
        let reasons = self.reasons_in(&self.hub());
        asked.ask(yes, reasons, unsaved.as_deref())?;
        Ok(unsaved)
    }

    /// What would be lost or cut off, apart from what cannot be written. Those with which
    /// something is lost come first.
    fn reasons_in(&self, hub: &Hub) -> Vec<(Reasons, Text)> {
        let changes = super::pending::question_for(hub);
        let export = hub.has_export().then(|| sessions::EXPORT_RUNNING.clone());
        let reading = self.is_arriving(hub).then(|| sessions::INPUT_OPEN.clone());
        let lost = self.is_piped_lost(hub);
        let lost = lost.then(|| sessions::PIPED_IN_NO_SESSION.clone());
        [
            (Reasons::CHANGES, changes),
            (Reasons::PIPED, lost),
            (Reasons::EXPORT, export),
            (Reasons::READING, reading),
        ]
        .into_iter()
        .filter_map(|(reason, text)| Some((reason, text?)))
        .collect()
    }

    /// Whether the end of the reading deletes what was piped in: no session has it.
    fn is_piped_lost(&self, hub: &Hub) -> bool {
        let own = &self.shared.own_copy;
        let Some(path) = own.needed() else {
            return false;
        };
        let is_here = hub.file_at(path).is_some_and(|file| file.key().is_some());
        // It can also lie in the session that was open before.
        !(is_here || own.place.get().is_some_and(Place::is_kept))
    }

    /// Whether standard input still comes, or cannot be shown yet.
    fn is_arriving(&self, hub: &Hub) -> bool {
        let own = &self.shared.own_copy;
        own.needed().is_some_and(|path| {
            !own.is_complete.load(Ordering::Acquire) || hub.file_at(path).is_none()
        })
    }

    /// Closes all files, lets the open session go, and opens the files of `next`, or
    /// none. `force` and `asked` as in [`may_switch`](Self::may_switch). `answer` is called
    /// when they are open or missing, before the pages are told. Blocks.
    ///
    /// # Errors
    ///
    /// `busy`: something would be cut off or lost, also because the open session cannot be
    /// written, and no yes was said to it. Nothing has changed then.
    pub(crate) fn switch_to(
        &self,
        next: Option<&Arc<Current>>,
        force: bool,
        asked: &Asked,
        answer: impl FnOnce(Option<OpenSession>),
    ) -> Result<(), Failure> {
        let _one = self.one_change();
        let unsaved = self.may_switch(force, asked)?;
        if !force {
            // Once more: it can have become so meanwhile.
            asked.ask(Reasons::NONE, Vec::new(), self.unsaved().as_deref())?;
        }
        let yes = asked.yes(force);
        let (left, gone) = {
            let _alone = self.alone();
            let late = self.look_before_the_end(None);
            let mut hub = self.hub();
            asked.ask(yes, self.reasons_in(&hub), unsaved.as_deref())?;
            Self::tell_late(&hub, &late);
            let gone = hub.begin_switch()?;
            self.shared.access.open_copies(None);
            (lock(&self.shared.session).take(), gone)
        };
        let between = Between(self);
        // The reading ends. A copy that a session names stays.
        self.shared.own_copy.end();
        let mut files = Vec::with_capacity(gone.len());
        for gone in gone {
            self.shared.watcher.unwatch(&gone.file.path);
            files.push(Arc::clone(&gone.file));
            self.let_go_of_file(gone);
        }
        let told = left.map(|left| {
            let told = self.leave(&left, &files);
            self.wait_until_written(&left, files);
            (left, told)
        });
        let opened = next.map(|next| self.open_files_of(next));
        {
            let mut hub = self.hub();
            hub.end_switch();
            self.forget_copies_of_others(&hub);
            answer(self.session_in(&hub));
            hub.tell_files();
            self.tell_session(&hub);
        }
        drop(between);
        for file in opened.iter().flatten() {
            self.start(file);
        }
        if let Some(next) = next {
            next.begins(self);
        }
        if let Some((left, told)) = told {
            left.tell(self, &told);
        }
        Ok(())
    }

    /// Writes the open session, as long as it is still open and the user can say no.
    ///
    /// # Errors
    ///
    /// `busy`: what has changed since it was written last would be lost.
    fn save_to_leave(&self) -> Result<(), Failure> {
        self.unsaved().map_or(Ok(()), |unsaved| {
            let question = sessions::unsaved_switch(unsaved);
            Err(Failure::said(ErrorCode::Busy, question))
        })
    }

    /// Writes the open session, and says why that fails: "session a cannot be saved: …".
    /// The page knows the question by " cannot be saved: ".
    fn unsaved(&self) -> Option<String> {
        let current = self.current()?;
        let failure = current.write_to_leave(self).err()?;
        let this = sessions::the_session_named(&current.locked().state().name);
        let begins = sessions::THE_SESSION.as_str();
        Some(failure.message.replacen(begins, this.as_str(), 1))
    }

    /// The last of a session: its state is written, and then what has grown is saved. Its
    /// lock is given back when the last one drops it. Blocks. Gives what the user has to
    /// hear of.
    pub(super) fn leave(&self, current: &Current, files: &[Arc<File>]) -> Vec<Failure> {
        current.stopping().cancel();
        // First: the indexes can be built again.
        let told = current.write();
        for file in files {
            file.save_growth();
            file.save_ended_indexes();
        }
        told
    }

    /// One that saves an index of these files must not meet whoever opens the session
    /// next. When the disk does not answer, the lock is given back later.
    pub(super) fn wait_until_written(&self, left: &Arc<Current>, files: Vec<Arc<File>>) {
        let (fields, indexes) = (Arc::clone(self.fields()), left.indexes());
        let is_written = move || {
            !files.iter().any(|file| file.is_being_indexed()) && !fields.are_open_below(&indexes)
        };
        let until = Instant::now() + INDEX_END_MAX;
        while !is_written() {
            if Instant::now() >= until {
                return hold_until(left, is_written);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Of the copies of earlier sessions, only those that are open may be used. To be
    /// called in the step that closes a file, before anybody hears of it.
    pub(super) fn forget_copies_of_others(&self, hub: &Hub) {
        let open = hub.files().iter().map(|file| &file.path);
        // Standard input can still open.
        let open: Vec<&PathBuf> = open.chain(self.shared.own_copy.needed()).collect();
        self.shared
            .access
            .keep_copies(|folder| open.iter().any(|path| path.parent() == Some(folder)));
    }

    /// Makes `next`, which is new and empty, from the open files, and from those that the
    /// open session misses. No file is closed. `histories` are the filters and the
    /// queries that it starts with, and `answer` is called when it is open, before the
    /// pages are told. Blocks.
    ///
    /// # Errors
    ///
    /// `busy` while standard input arrives, unless `force` is set: then that file is not
    /// in the session. Also when the open session cannot be written: with `force`, what
    /// has changed in it is lost. `cancelled`, `no_space`, `write_failed`, `read_failed`. Then
    /// nothing has changed, and `next` is of no use.
    pub(crate) fn make_from_open(
        &self,
        next: &Arc<Current>,
        histories: Histories,
        force: bool,
        cancel: &Cancel,
        answer: impl FnOnce(Option<OpenSession>),
    ) -> Result<(), Failure> {
        let _one = self.one_change();
        if !force && self.is_arriving(&self.hub()) {
            let coming = &sessions::DATA_STILL_COMING;
            let question = self.unsaved().map_or_else(
                || coming.clone(),
                |unsaved| and_unsaved(coming, &sessions::GO_ON_AND_LOSE, &unsaved),
            );
            return Err(Failure::said(ErrorCode::Busy, question));
        }
        if !force {
            self.save_to_leave()?;
        }
        let mut making = Making::new(histories);
        let mut answer = Some(answer);
        loop {
            let plan = making.plan(self, next, &self.hub())?;
            if !plan.to_copy.is_empty() {
                for (path, is_open) in &plan.to_copy {
                    making.copy(self, next, path, *is_open, cancel)?;
                }
                continue;
            }
            // On the disk before the one of before is let go.
            making.fill(next, &plan);
            next.locked().write()?;
            // What has no room is told when it is the last word.
            next.locked().refused();
            if let Some(left) = self.current() {
                // As long as it is the one of these files.
                left.tell(self, &left.write());
                for file in self.files() {
                    file.save_growth();
                }
            }
            if cancel.is_cancelled() {
                return Err(Error::Cancelled.into());
            }
            // A writing of the session before that has begun would put an index back into
            // its folder.
            let left = self.current();
            let no_writing = left.as_ref().map(|left| left.no_writing());
            // `None`: another tab has opened a copy meanwhile.
            if let Some(taken) = self.keep_in(next, &mut making, &mut answer)? {
                // What came and went since then. The states of the files follow it.
                next.tell(self, &next.write());
                self.keep_indexes(&taken.files);
                drop(taken.held);
                drop(no_writing);
                next.begins(self);
                for file in &taken.files {
                    self.follow_indexes(file);
                    // Those of the session before.
                    file.save_ended_indexes();
                }
                if let Some(left) = taken.left {
                    left.tell(self, &self.leave(&left, &[]));
                    self.wait_until_written(&left, Vec::new());
                }
                return Ok(());
            }
        }
    }

    /// Takes the open files over into this session, without closing one: their indexes
    /// are kept there from now on. `None` when something has to be copied first.
    fn keep_in(
        &self,
        next: &Arc<Current>,
        making: &mut Making,
        answer: &mut Option<impl FnOnce(Option<OpenSession>)>,
    ) -> Result<Option<Taken>, Failure> {
        // Dropped after the locks.
        let mut taken_back = Vec::new();
        let _alone = self.alone();
        let hub = self.hub();
        if hub.is_stopped() {
            return Err(Error::Cancelled.into());
        }
        // Files can have come and gone since the state was written.
        let plan = making.plan(self, next, &hub)?;
        if !plan.to_copy.is_empty() {
            return Ok(None);
        }
        making.fill(next, &plan);
        let state = next.locked().state();
        for (key, row) in plan.missing {
            next.is_missing_as(key, row);
        }
        for file in hub.files() {
            let open = plan.open.iter().find(|open| Arc::ptr_eq(&open.file, file));
            // Not one for which the session has no room, or no name.
            let is_known = |open: &&Open| state.files.iter().any(|known| known.key == open.key);
            let session = open.filter(is_known).map(|open| {
                if open.stand_in.is_some() {
                    next.is_open_at(&open.key, &file.path);
                }
                InSession {
                    seat: Seat::new(open.key.clone(), open.is_piped),
                    folder: Some(next.folder_of(&open.key)),
                    stand_in: open.stand_in.clone(),
                }
            });
            let key = session.as_ref().map(|session| &session.seat.key);
            let wanted = state.files.iter().find(|known| Some(&known.key) == key);
            let wanted = wanted.map_or(&[][..], |known| &known.indexed);
            *lock(&file.session) = session;
            file.is_kept_later();
            // The builds of the session before end here. The filters go on without.
            taken_back.push(file.want_indexes(wanted));
        }
        let left = self.current();
        self.make_current(next, &hub);
        self.forget_copies_of_others(&hub);
        if let Some(answer) = answer.take() {
            answer(self.session_in(&hub));
        }
        hub.tell_files();
        next.is_untold();
        self.tell_session(&hub);
        let files = hub.files().to_vec();
        let held = files.iter().flat_map(|file| file.tracks()).collect();
        Ok(Some(Taken { files, left, held }))
    }

    /// The states and the indexes of the files go into the folders of their session. An
    /// index that is not complete follows when it is.
    fn keep_indexes(&self, files: &[Arc<File>]) {
        let next = AtomicUsize::new(0);
        let keep_next = || {
            while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                file.keep_from_now();
            }
        };
        std::thread::scope(|scope| {
            for _ in 1..KEEPERS.min(files.len()) {
                // Without a further thread, this one does all.
                let _ = std::thread::Builder::new().spawn_scoped(scope, keep_next);
            }
            keep_next();
        });
    }

    /// Whether bigjson has made the file: a dropped one, or data of a pipe.
    pub(super) fn is_copy(&self, path: &Path) -> bool {
        path.parent() == Some(&self.shared.folders.copies)
            || self.shared.access.is_copy_of_session(path)
    }

    fn files(&self) -> Vec<Arc<File>> {
        self.hub().files().to_vec()
    }
}

/// Keeps the lock of a session that was left as long as a thread can still save an index
/// there. Else another bigjson could open it, and get files that it does not expect.
fn hold_until(left: &Arc<Current>, is_written: impl Fn() -> bool + Send + 'static) {
    tracing::warn!("The disk does not answer: a session is given back later");
    let left = Arc::clone(left);
    let wait = move || {
        while !is_written() {
            std::thread::sleep(Duration::from_millis(10));
        }
        drop(is_written);
        drop(left);
    };
    let thread = std::thread::Builder::new().name("let go".to_owned()); // not a text: the name of a thread
    if let Err(error) = thread.spawn(wait) {
        tracing::warn!("A session is given back too early: {error}");
    }
}

/// What [`Files::keep_in`] has changed.
struct Taken {
    files: Vec<Arc<File>>,
    /// The session that was open until then.
    left: Option<Arc<Current>>,
    /// The containers that are open. Without them the index of a list would be gone when
    /// its view is closed before it was saved.
    held: Vec<Arc<Track>>,
}

/// A session that is being made from the open files.
struct Making {
    histories: Histories,
    /// The keys of its files, by where they are open, or in the session before.
    keys: HashMap<PathBuf, FileKey>,
    /// The copies in it, by what they were made from.
    copies: HashMap<PathBuf, Copied>,
}

struct Copied {
    /// Its name in the new session.
    name: String,
    /// `None` when nothing was there to be copied.
    stand_in: Option<StandIn>,
}

/// An open file, as the new session has it.
struct Open {
    file: Arc<File>,
    key: FileKey,
    is_piped: bool,
    stand_in: Option<StandIn>,
}

/// What the new session has, as things are now.
#[derive(Default)]
struct Plan {
    files: Vec<SavedFile>,
    open: Vec<Open>,
    missing: Vec<(FileKey, MissingFile)>,
    /// What was on the screen in the session before.
    view: SessionView,
    named: Vec<NamedContainer>,
    /// What has to be copied before anything of this counts, and whether it is open.
    to_copy: Vec<(PathBuf, bool)>,
}

impl Making {
    fn new(histories: Histories) -> Self {
        Self {
            histories,
            keys: HashMap::new(),
            copies: HashMap::new(),
        }
    }

    /// Puts what is planned into the state in memory.
    fn fill(&self, next: &Current, plan: &Plan) {
        next.locked().change(|state| {
            *state = State {
                name: state.name.clone(),
                files: plan.files.clone(),
                view: plan.view.clone(),
                history: self.histories.filters.clone(),
                queries: self.histories.queries.clone(),
                named: plan.named.clone(),
            };
        });
    }

    fn key_of(&mut self, path: &Path) -> Result<FileKey, Failure> {
        if let Some(key) = self.keys.get(path) {
            return Ok(key.clone());
        }
        let key = FileKey::random()?;
        self.keys.insert(path.to_owned(), key.clone());
        Ok(key)
    }

    /// The caller holds the hub, so nothing is read here.
    fn plan(&mut self, files: &Files, next: &Current, hub: &Hub) -> Result<Plan, Failure> {
        let mut plan = Plan::default();
        let arriving = files.shared.own_copy.needed();
        let arriving = arriving.filter(|_| files.is_arriving(hub));
        // The files of the session before, also those that are not open.
        if let Some(before) = files.current() {
            let state = before.locked().state();
            let missing = before.rows();
            let mut paths: HashMap<String, String> = HashMap::new();
            for mut entry in state.files {
                let path = before.path_of(&entry.place);
                if matches!(entry.place, FilePlace::Path(_)) && files.is_copy(&path) {
                    // It would go with the others in the cache.
                    entry.place = FilePlace::Copy(String::new());
                    if entry.origin == Origin::Named {
                        entry.origin = Origin::Dropped;
                    }
                }
                let open = hub.files().iter();
                let open = open
                    .clone()
                    .find(|file| file.key().as_ref() == Some(&entry.key));
                let old = entry.key.clone();
                if open.map(|file| &file.path) == arriving && arriving.is_some() {
                    continue;
                }
                let Some(new) = self.add(&mut plan, &path, entry, open)? else {
                    continue;
                };
                let new_path = shown_path(&next.path_of(&new.place));
                if let Some((_, row)) = missing.iter().find(|(key, _)| *key == old) {
                    let row = MissingFile {
                        path: new_path.clone(),
                        ..row.clone()
                    };
                    plan.missing.push((new.key.clone(), row));
                }
                let named = state.named.iter().filter(|named| named.file == old);
                plan.named.extend(named.cloned().map(|mut named| {
                    named.file.clone_from(&new.key);
                    named
                }));
                paths.insert(shown_path(&path), new_path);
            }
            let renamed = |path: &String| paths.get(path).cloned();
            plan.view = SessionView {
                active: state.view.active.as_ref().and_then(renamed),
                places: (state.view.places.iter())
                    .filter_map(|place| {
                        let file = renamed(&place.file)?;
                        Some(SessionPlace {
                            file,
                            ..place.clone()
                        })
                    })
                    .collect(),
            };
        }
        for file in hub.files() {
            let is_planned = plan.open.iter().any(|open| Arc::ptr_eq(&open.file, file))
                || plan.to_copy.iter().any(|(path, _)| *path == file.path);
            if is_planned || Some(&file.path) == arriving {
                continue;
            }
            let is_piped = files.shared.own_copy.is_at(&file.path);
            let is_copy = files.is_copy(&file.path);
            let entry = SavedFile {
                key: FileKey(String::new()),
                place: if is_copy {
                    FilePlace::Copy(String::new())
                } else {
                    FilePlace::Path(file.path.clone())
                },
                // The copy alone does not tell the kind of what came through a pipe.
                kind: if is_piped {
                    Some(file.kind)
                } else {
                    file.given.kind
                },
                origin: match &file.given.origin {
                    _ if is_piped => Origin::Pipe,
                    Origin::Named if is_copy => Origin::Dropped,
                    origin => origin.clone(),
                },
                is_held: false,
                indexed: Vec::new(),
            };
            let path = file.path.clone();
            self.add(&mut plan, &path, entry, Some(file))?;
        }
        Ok(plan)
    }

    /// Adds a file that is at `path` now. `None` when it has to be copied first.
    fn add(
        &mut self,
        plan: &mut Plan,
        path: &Path,
        entry: SavedFile,
        open: Option<&Arc<File>>,
    ) -> Result<Option<SavedFile>, Failure> {
        let key = self.key_of(path)?;
        let (place, stand_in) = match entry.place {
            FilePlace::Path(path) => (FilePlace::Path(path), None),
            FilePlace::Copy(_) => match self.copies.get(path) {
                Some(copied) => (
                    FilePlace::Copy(copied.name.clone()),
                    copied.stand_in.clone(),
                ),
                None => {
                    plan.to_copy.push((path.to_owned(), open.is_some()));
                    return Ok(None);
                }
            },
        };
        let is_piped = entry.origin == Origin::Pipe;
        let new = SavedFile {
            key: key.clone(),
            place,
            ..entry
        };
        if let Some(file) = open {
            plan.open.push(Open {
                file: Arc::clone(file),
                key,
                is_piped,
                stand_in,
            });
        }
        plan.files.push(new.clone());
        Ok(Some(new))
    }

    /// Copies a copy into the new session, with its name and the time of its change. One
    /// that is not there is missing there, too, unless it is open.
    fn copy(
        &mut self,
        files: &Files,
        next: &Current,
        path: &Path,
        is_open: bool,
        cancel: &Cancel,
    ) -> Result<(), Failure> {
        let is_there = std::fs::symlink_metadata(path).is_ok_and(|facts| facts.is_file());
        let copied = if is_there || is_open {
            let copies = next.copies().ok_or_else(|| {
                Failure::said(
                    ErrorCode::WriteFailed,
                    sessions::NO_FOLDER_FOR_COPIES.clone(),
                )
            })?;
            if let Some(gate) = &files.shared.hooks.copy_gate {
                gate.wait(cancel);
            }
            let new = copy_into(path, copies, CopyFor::NewSession, &|| cancel.is_cancelled())?;
            let identity = SourceFile::open(&new)?.identity().clone();
            let name = new.file_name().unwrap_or_default().to_string_lossy();
            Copied {
                name: name.into_owned(),
                stand_in: Some(StandIn {
                    path: new,
                    identity,
                }),
            }
        } else {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            Copied {
                name: name.into_owned(),
                stand_in: None,
            }
        };
        self.copies.insert(path.to_owned(), copied);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::browse::Access;
    use crate::folders::Folders;
    use crate::saved_sessions::SavedSessions;
    use crate::server::testing::{Hooks, runtime};
    use crate::server::work::Work;

    #[test]
    fn a_new_session_can_start_with_queries() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&[], &folders).expect("no roots");
        let sessions = SavedSessions::new(&folders, None).expect("a folder");
        let hooks = Hooks {
            no_watcher: true,
            ..Hooks::default()
        };
        let next = {
            let locked = sessions.create("b", State::default());
            let (notices, _) = tokio::sync::mpsc::unbounded_channel();
            let locked = locked.expect("a session");
            Arc::new(Current::new(locked, None, None, &hooks, notices))
        };
        let path = folder.path().join("a.jsonl");
        std::fs::write(&path, "1\n").expect("a file");
        let files = Files::new(folders, access, true, Work::new(), hooks);
        files.open(&path, None).expect("it opens");

        let entry = |text: &str| HistoryEntry {
            text: text.to_owned(),
            starred: true,
        };
        let histories = Histories {
            filters: vec![entry("a == 1")],
            queries: vec![entry("$.map(r => r.a)"), entry("$.map(r => r.b)")],
        };
        let made = files.make_from_open(&next, histories, false, &Cancel::new(), |_| ());
        made.expect("it is made");
        let state = next.locked().state();
        assert_eq!(state.history, [entry("a == 1")]);
        assert_eq!(
            state.queries,
            [entry("$.map(r => r.a)"), entry("$.map(r => r.b)")]
        );
        let folder = sessions.folder().join(&next.locked().id().0);
        let written = std::fs::read_to_string(folder.join("session.jsonl")).expect("the state");
        let line = written.lines().next().expect("a line");
        let written: serde_json::Value = serde_json::from_str(line).expect("JSON");
        assert_eq!(
            (&written["history"], &written["queries"]),
            (&json!(state.history), &json!(state.queries))
        );
        assert_eq!(written["files"].as_array().map(Vec::len), Some(1));
        files.stop();
    }
}
