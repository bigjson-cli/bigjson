//! Files and the open session (design spec, section 14a, "Opening a session"): each
//! file is compared with the state for which its indexes were saved, lists in a
//! document are found again by their names, and missing files are mended.
//!
//! What a session says can come from somebody else. Nothing is opened before it was
//! looked at.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, SystemTime};

use bigjson_core::cancel::Cancel;
use bigjson_core::doc::detect_kind;
use bigjson_core::error::{Error, ErrorCode as CoreCode};
use bigjson_core::jsonl::Kept;
use bigjson_core::limits::{
    ENCODING_PROBE_BYTES, KIND_PROBE_BYTES, SESSION_FILES_MAX, SESSION_WRITE_DELAY,
};
use bigjson_core::path;
use bigjson_core::saved::IndexFolder;
use bigjson_core::source::{DiskState, Identity, ReadAt, SourceFile, compare, first_record_offset};
use bigjson_core::span::Span;
use bigjson_text::{files, indexes, sessions};

use super::indexes::{Home, is_container, is_given_up};
use super::pending::saving;
use super::track::Track;
use super::{File, Files, Given, Hub, ReadAgain, Reading, convert, lock};
use crate::browse::shown_path;
use crate::failure::Failure;
use crate::folders::{canonical, is_real_folder};
use crate::protocol::{
    ContainerPath, ErrorCode, FileKind, Held, OpenSession, PathStep, RecordId, ServerEvent,
    SessionUpdated,
};
use crate::saved_sessions::{FileKey, FilePlace, Locked, Origin, SavedFile, State};
use crate::server::SpareHandles;
use crate::session::saved::{Current, drop_unused_names, no_session};
use crate::session::tab::Event;

/// How long the lists of changed documents are looked for, all together. Those that are
/// not found until then are left out: the user waits for the files.
const FIND_TIME_MAX: Duration = Duration::from_secs(10);

/// The containers of a file that are held until its state is on the disk. Each can still take a
/// place among the indexes that run, although nobody shows it, so this is well below the number
/// of those.
const HELD_MAX: usize = 8;

/// Files that are opened at the same time.
const OPENERS: usize = 16;

/// How many links are followed on the way to one file. Linux gives up after 40, too.
const LINKS_MAX: usize = 40;

/// The place of an open file in the session. It stays when the file is read again.
pub(super) struct Seat {
    pub key: FileKey,
    /// Data of a pipe.
    pub is_piped: bool,
    /// The file was taken out of the session.
    has_left: AtomicBool,
}

impl Seat {
    pub fn new(key: FileKey, is_piped: bool) -> Arc<Self> {
        Arc::new(Self {
            key,
            is_piped,
            has_left: AtomicBool::new(false),
        })
    }

    /// Whether the file was closed.
    pub fn has_left(&self) -> bool {
        self.has_left.load(Ordering::Acquire)
    }
}

/// What binds a file to the session.
#[derive(Clone)]
pub(super) struct InSession {
    pub seat: Arc<Seat>,
    /// Where its indexes are kept. `None` when old ones there cannot be deleted.
    pub folder: Option<IndexFolder>,
    /// The copy in the session, when another one is open.
    pub stand_in: Option<StandIn>,
}

/// A copy that was made for a session from one that is open. The open one is read until
/// the user reloads it.
#[derive(Clone)]
pub(super) struct StandIn {
    pub path: PathBuf,
    /// Its own: a file system can round the time of the other one.
    pub identity: Identity,
}

/// What the session knows of a file, against what is on the disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Since {
    /// The same, or it has only grown: every place is where it was.
    Same,
    /// No state of it was saved, so nobody can tell.
    Unknown,
    Changed,
}

/// Where the containers of a file are now.
pub(crate) struct Moved {
    since: Since,
    /// Those that were looked for by their names. `None`: gone.
    found: Vec<(ContainerPath, Option<ContainerPath>)>,
    /// The names of those that could not be looked for to the end. Their places go.
    lost: Vec<String>,
    /// Some may be in another place, and were left where they are.
    is_unsure: bool,
}

/// Looking for lists by their names. It has to end when this signal is set.
struct Search {
    /// Also set when it has taken too long. The search goes on without the rest then.
    signal: Cancel,
    /// Set when nobody needs the files any more. Nothing may be concluded then.
    ends: Vec<Cancel>,
}

impl Search {
    fn has_ended(&self) -> bool {
        self.ends.iter().any(Cancel::is_cancelled)
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        self.signal.cancel();
    }
}

/// Where a file that is being opened belongs in the session.
pub(super) struct Place {
    pub seat: Arc<Seat>,
    /// What the session knows of it, if it does.
    pub known: Option<SavedFile>,
}

impl Moved {
    /// Everything is where it was.
    pub(super) fn nothing() -> Self {
        Self {
            since: Since::Same,
            found: Vec::new(),
            lost: Vec::new(),
            is_unsure: false,
        }
    }

    /// The file is another one, and these are its lists. All others are gone.
    pub(super) fn to(found: Vec<(ContainerPath, Option<ContainerPath>)>) -> Self {
        Self {
            found,
            ..Self::as_a_whole(Since::Changed)
        }
    }

    /// Only for the file as a whole it is known what has become of it.
    pub(super) fn as_a_whole(since: Since) -> Self {
        Self {
            since,
            ..Self::nothing()
        }
    }

    pub(super) fn of(&self, container: &ContainerPath) -> Option<ContainerPath> {
        if container.0.is_empty() {
            return Some(container.clone());
        }
        let found = self.found.iter().find(|(old, _)| old == container);
        match (found, self.since) {
            (Some((_, new)), _) => new.clone(),
            // A record that starts there now is another one.
            (None, Since::Changed) => None,
            (None, Since::Same | Since::Unknown) => Some(container.clone()),
        }
    }
}

/// A file that was read and is not in the hub yet.
struct Arrival {
    file: Arc<File>,
    moved: Moved,
}

/// What became of a file of the session.
enum Outcome {
    Read(Arrival),
    /// It is open already, under this path.
    IsOpen(PathBuf),
    /// The user has to allow it first.
    Held(Held),
    Failed(Failure),
    /// The session was let go meanwhile.
    Stopped,
}

/// What became of a file that was to be put into the session.
pub(crate) enum Added {
    New,
    /// It was there already.
    Known,
    /// The session has no room for it, or cannot name it.
    NotRemembered,
}

/// A file of the session that is to be opened.
struct Wanted {
    file: SavedFile,
    /// Where it is now, if not where the state says.
    to: Option<PathBuf>,
    /// The user has just said that it may be opened.
    is_asked: bool,
}

impl Files {
    /// The session that is open.
    pub(crate) fn saved(&self) -> Option<Arc<Locked>> {
        self.current().map(|current| Arc::clone(current.locked()))
    }

    /// The same, with what is known of its files.
    pub(crate) fn current(&self) -> Option<Arc<Current>> {
        lock(&self.shared.session).clone()
    }

    /// The open session as the pages know it. None during a switch, as there is no file.
    pub(crate) fn session_in(&self, hub: &Hub) -> Option<OpenSession> {
        let current = self.current().filter(|_| !hub.is_switching())?;
        Some(current.session_to_send(&hub.list()))
    }

    /// `session.updated`, for all tabs. The caller has just told them the files.
    pub(crate) fn tell_session(&self, hub: &Hub) {
        if hub.is_switching() {
            // The switch tells it at its end, after the files.
            return;
        }
        let session = self.session_in(hub);
        hub.tell_all(&Event::new(ServerEvent::SessionUpdated(SessionUpdated {
            session,
        })));
    }

    /// The same, if other files are missing than the tabs know.
    pub(crate) fn tell_missing(&self, hub: &Hub) {
        if self.current().is_some_and(|current| current.is_untold()) {
            self.tell_session(hub);
        }
    }

    /// Puts the files that the user has named on the command line into the session as
    /// far as they are known there: they may be opened, as this kind.
    pub(crate) fn allow(&self, current: &Current, path: &Path, kind: Option<FileKind>) {
        let Ok(real) = self.shared.access.resolve(path) else {
            return;
        };
        current.knows_fields(self.fields());
        let place = current.place_of(&real);
        let state = current.locked().state();
        for file in state.files.iter().filter(|file| file.place == place) {
            let is_other_kind = kind.is_some() && kind != file.kind;
            if is_other_kind {
                // They were made from another way to read it.
                current.new_folder_of(&file.key);
            }
            current.locked().change(|state| {
                for known in state.files.iter_mut().filter(|it| it.key == file.key) {
                    (known.is_held, known.is_link) = (false, false);
                    known.kind = kind.or(known.kind);
                }
            });
        }
    }

    /// Opens the files of a session at the start, before anything else is opened. Blocks
    /// until all are open or missing.
    pub(crate) fn restore(&self, current: &Arc<Current>) {
        for file in self.open_files_of(current) {
            self.start(&file);
        }
    }

    /// The session is the open one from now on, and its files are opened. Nobody is told,
    /// and the files are not [started](Self::start). Blocks until all are open or missing.
    pub(super) fn open_files_of(&self, current: &Arc<Current>) -> Vec<Arc<File>> {
        current.remove_unnamed_copies();
        self.make_current(current, &self.hub());
        let files = current.locked().state().files.into_iter();
        let wanted = files.map(|file| Wanted {
            file,
            to: None,
            is_asked: false,
        });
        self.open_wanted(current, wanted.collect())
    }

    /// The session is the open one from now on, and is written when that is due.
    pub(super) fn make_current(&self, current: &Arc<Current>, hub: &Hub) {
        if hub.is_stopped() {
            // The end has looked for the open session already.
            current.stopping().cancel();
        }
        current.knows_fields(self.fields());
        let copies = current.copies().map(Path::to_path_buf);
        self.shared.access.open_copies(copies);
        *lock(&self.shared.session) = Some(Arc::clone(current));
        let write = Current::write_when_due(self.clone(), Arc::downgrade(current));
        self.shared.runtime.spawn(write);
    }

    /// Opens missing files again, or one from another place. Blocks. The new files are
    /// open, and nobody was told: the caller does that, and then calls
    /// [`start`](Self::start). What could not be opened is still missing.
    pub(crate) fn mend(
        &self,
        current: &Arc<Current>,
        keys: &[FileKey],
        to: Option<&Path>,
    ) -> Vec<Arc<File>> {
        let state = current.locked().state();
        let files = state.files.into_iter();
        let wanted = files.filter(|file| keys.contains(&file.key)).map(|file| {
            Wanted {
                file,
                // From the same folder as in `file.open`.
                to: to.map(|to| self.shared.folders.start.join(to)),
                is_asked: true,
            }
        });
        self.open_wanted(current, wanted.collect())
    }

    /// Opens files of the session, those on the screen first, and puts them into the
    /// hub. Gives those that are new there, in the order of the session.
    fn open_wanted(&self, current: &Arc<Current>, wanted: Vec<Wanted>) -> Vec<Arc<File>> {
        if wanted.is_empty() {
            return Vec::new();
        }
        let state = current.locked().state();
        let mut order: HashMap<String, usize> = HashMap::new();
        let active = state.view.active.iter();
        for path in active.chain(state.view.places.iter().map(|place| &place.file)) {
            let next = order.len();
            order.entry(path.clone()).or_insert(next);
        }
        let place_of = |&at: &usize| order.get(&current.shown(&wanted[at].file)).copied();
        let mut line: Vec<usize> = (0..wanted.len()).collect();
        // Stable, so the others keep their order.
        line.sort_by_key(|at| place_of(at).unwrap_or(usize::MAX));
        let seen = line.iter().filter(|at| place_of(at).is_some()).count();

        let search = self.search(current, None);
        let outcomes: Vec<OnceLock<Outcome>> = wanted.iter().map(|_| OnceLock::new()).collect();
        let is_full = AtomicBool::new(false);
        let spare = SpareHandles::take(&self.shared.hooks);
        let open_next = |line: &[usize], next: &AtomicUsize| {
            while let Some(&at) = line.get(next.fetch_add(1, Ordering::SeqCst)) {
                if let Some(called) = &self.shared.hooks.before_opening {
                    called(place_of(&at).is_some());
                }
                let outcome = if is_full.load(Ordering::SeqCst) {
                    Outcome::Failed(no_handles())
                } else {
                    self.open_one(current, &state, &wanted[at], &search)
                };
                let outcome = match outcome {
                    Outcome::Failed(_) if spare.are_needed() => {
                        is_full.store(true, Ordering::SeqCst);
                        Outcome::Failed(no_handles())
                    }
                    outcome => outcome,
                };
                let _ = outcomes[at].set(outcome);
            }
        };
        // One after the other: else a file that nobody has seen could take the last handle.
        let (seen, others) = line.split_at(seen);
        for line in [seen, others] {
            let next = AtomicUsize::new(0);
            let open_next = || open_next(line, &next);
            std::thread::scope(|scope| {
                for _ in 1..OPENERS.min(line.len()) {
                    // Without a further thread, this one opens all.
                    let _ = std::thread::Builder::new().spawn_scoped(scope, open_next);
                }
                open_next();
            });
        }
        drop(search);
        drop(spare);
        let outcomes = outcomes.into_iter().map(OnceLock::into_inner);
        let outcomes = outcomes.map(|outcome| outcome.unwrap_or(Outcome::Stopped));
        self.take_in(current, wanted.into_iter().zip(outcomes).collect())
    }

    /// Begins to look for lists. It ends with the session, and with the request.
    fn search(&self, current: &Current, request: Option<&Cancel>) -> Search {
        let ends = [Some(current.stopping()), request];
        let search = Search {
            signal: Cancel::new(),
            ends: ends.into_iter().flatten().cloned().collect(),
        };
        let (at_end, ends) = (search.signal.clone(), search.ends.clone());
        let most = self.shared.hooks.find_time_max.unwrap_or(FIND_TIME_MAX);
        self.shared.runtime.spawn(async move {
            const STEP: Duration = Duration::from_millis(100);
            let until = tokio::time::Instant::now() + most;
            while tokio::time::Instant::now() < until
                && !ends.iter().any(Cancel::is_cancelled)
                && !at_end.is_cancelled()
            {
                tokio::time::sleep(STEP).await;
            }
            at_end.cancel();
        });
        search
    }

    /// Where the containers of a file are now that the session knows. Blocks.
    ///
    /// # Errors
    ///
    /// `cancelled`: the session was let go, or the request has ended. Then nothing is
    /// known, and nothing may be changed.
    pub(super) fn moved(
        &self,
        current: &Current,
        file: &File,
        since: Since,
        request: Option<&Cancel>,
    ) -> Result<Moved, Failure> {
        let state = current.locked().state();
        self.look_for(file, &state, since, &self.search(current, request))
    }

    fn look_for(
        &self,
        file: &File,
        state: &State,
        since: Since,
        search: &Search,
    ) -> Result<Moved, Failure> {
        let mut moved = Moved {
            since,
            ..Moved::nothing()
        };
        let key = file.key();
        let root = file.root.job().container();
        for named in &state.named {
            if since == Since::Same || !file.has_names() || Some(&named.file) != key.as_ref() {
                continue;
            }
            if let Some(gate) = &self.shared.hooks.find_gate {
                gate.wait(&search.signal);
            }
            let found = file.containers.find(root, &named.names, &search.signal);
            let new = match found {
                Ok(path) => Some(shown_container(path)),
                Err(_) if search.has_ended() => break,
                Err(error) if error.code() == CoreCode::ContainerGone => None,
                Err(_) if since == Since::Changed => {
                    moved.lost.push(named.names.join("."));
                    None
                }
                // It may still be where it was.
                Err(_) => {
                    moved.is_unsure = true;
                    Some(named.container.clone())
                }
            };
            moved.found.push((named.container.clone(), new));
        }
        if search.has_ended() {
            return Err(Error::Cancelled.into());
        }
        Ok(moved)
    }

    /// The state has the places of a file that was accepted. What is kept of the file
    /// follows when that is on the disk.
    fn keep_later(current: &Current, file: &Arc<File>, moved: &Moved) {
        for name in &moved.lost {
            current.say(sessions::list_not_found(&file.name, name));
        }
        if moved.since == Since::Changed
            && let Some(key) = file.key()
        {
            current.has_changed(&key);
        }
        if moved.is_unsure {
            current.say(sessions::lists_unsure(&file.name));
        }
        // Without its state on the disk, the next start looks for the lists again.
        if file.is_unkept() {
            if moved.is_unsure {
                file.has_no_home();
            } else {
                current.is_to_be_kept(file);
            }
        }
    }

    fn open_one(
        &self,
        current: &Arc<Current>,
        state: &State,
        wanted: &Wanted,
        search: &Search,
    ) -> Outcome {
        let Wanted { file, to, is_asked } = wanted;
        // Not even looked at. A path alone can make Windows log in to another computer.
        if file.is_held && !is_asked {
            return Outcome::Held(if file.is_link { Held::Link } else { Held::Held });
        }
        let place = current.path_of(&file.place);
        let path = to.as_ref().unwrap_or(&place);
        // A session can be shared between two systems. `C:\x` would be a name in the
        // folder of the start.
        let nowhere = || {
            let path = PathBuf::from(shown_path(path));
            Outcome::Failed(Error::NotFound { path }.into())
        };
        if !path.is_absolute() {
            return nowhere();
        }
        let is_copy = to.is_none() && matches!(file.place, FilePlace::Copy(_));
        if is_copy {
            // bigjson makes no links there, so it would lead to what somebody else chose.
            if fs::symlink_metadata(path).is_ok_and(|facts| facts.is_symlink()) {
                return nowhere();
            }
        } else if !is_asked
            && let Some(project) = current.project()
            && leads_out(project, path)
        {
            // In a session of somebody else it is one more of the files that they named.
            let is_own = current.locked().is_own();
            return Outcome::Held(if is_own { Held::Link } else { Held::Held });
        }
        let real = match self.shared.access.resolve(path) {
            Ok(real) => real,
            Err(failure) => return Outcome::Failed(failure),
        };
        if is_copy && real != *path {
            return nowhere();
        }
        let id = {
            let mut hub = self.hub();
            if hub.file_at(&real).is_some() {
                return Outcome::IsOpen(real);
            }
            hub.new_file_id()
        };
        let reading = Reading {
            id,
            path: &real,
            real: &real,
            kind: file.kind,
            given: Given {
                kind: file.kind,
                origin: file.origin.clone(),
            },
            session: Some((
                Arc::clone(current),
                Seat::new(file.key.clone(), file.origin == Origin::Pipe),
            )),
            is_anew: false,
            rev: 0,
            handle: None,
        };
        match self.read(reading, current.stopping()) {
            Ok((file, since)) => match self.look_for(&file, state, since, search) {
                Ok(moved) => Outcome::Read(Arrival { file, moved }),
                Err(_) => Outcome::Stopped,
            },
            Err(_) if current.stopping().is_cancelled() => Outcome::Stopped,
            Err(failure) => Outcome::Failed(failure),
        }
    }

    /// Puts the files that were read into the hub, and what is known of all into the
    /// session.
    fn take_in(&self, current: &Current, outcomes: Vec<(Wanted, Outcome)>) -> Vec<Arc<File>> {
        let mut arrivals: Vec<(SavedFile, Arrival)> = Vec::new();
        // Two entries can lead to one file: through a link, or in a state that somebody
        // else wrote. The first one stays.
        let mut twice: Vec<(SavedFile, PathBuf)> = Vec::new();
        let mut held: HashMap<FileKey, Held> = HashMap::new();
        let mut allowed: Vec<FileKey> = Vec::new();
        for (wanted, outcome) in outcomes {
            let Wanted { file, to, is_asked } = wanted;
            match outcome {
                Outcome::Read(arrival) => {
                    let path = &arrival.file.path;
                    if arrivals.iter().any(|(_, other)| other.file.path == *path) {
                        twice.push((file, path.clone()));
                    } else {
                        arrivals.push((file, arrival));
                    }
                }
                Outcome::IsOpen(path) => {
                    let open = self.hub().file_at(&path);
                    // Another request has just opened this very entry.
                    let is_this = open.and_then(|open| open.key()) == Some(file.key.clone());
                    if !is_this {
                        twice.push((file, path));
                    }
                }
                Outcome::Held(why) => {
                    held.insert(file.key.clone(), why);
                    current.is_held(&file, why);
                }
                Outcome::Failed(why) => {
                    // The user has allowed this file, and not another one.
                    if is_asked && to.is_none() {
                        allowed.push(file.key.clone());
                    }
                    current.is_missing(&file, why);
                }
                Outcome::Stopped => {}
            }
        }
        // One that is missing can have the path to which this one was moved.
        let open: HashSet<&Path> = arrivals
            .iter()
            .map(|(_, arrival)| arrival.file.path())
            .collect();
        let own: HashSet<&FileKey> = arrivals.iter().map(|(file, _)| &file.key).collect();
        for file in current.locked().state().files {
            let path = current.path_of(&file.place);
            if open.contains(&*path)
                && !own.contains(&file.key)
                && !twice.iter().any(|(other, _)| other.key == file.key)
            {
                twice.push((file, path));
            }
        }

        current.locked().change(|state| {
            for (file, arrival) in &arrivals {
                settle(state, current, file, arrival);
            }
            for (file, path) in &twice {
                hand_over(state, current, file, path);
            }
            for file in &mut state.files {
                if let Some(why) = held.get(&file.key) {
                    (file.is_held, file.is_link) = (true, *why == Held::Link);
                }
                if allowed.contains(&file.key) {
                    (file.is_held, file.is_link) = (false, false);
                }
            }
            tidy_names(state, current);
        });
        let opened: Vec<FileKey> = own.into_iter().cloned().collect();
        current.are_not_missing(&opened);
        let twice: Vec<FileKey> = twice.into_iter().map(|(file, _)| file.key).collect();
        if !twice.is_empty() {
            current.take_out(&twice);
        }

        let (mut new, mut late) = (Vec::new(), Vec::new());
        let mut hub = self.hub();
        // Another tab can have opened one of them meanwhile, and closed it again. It
        // leaves the state before it leaves the hub.
        let state = current.locked().state();
        let known: HashSet<&FileKey> = state.files.iter().map(|file| &file.key).collect();
        for (saved, Arrival { file, moved }) in arrivals {
            if hub.is_taken(&file.path) {
                // What was read is gone in a moment. The file that comes there takes its place
                // in the session, too, unless that save fails.
                current.is_missing(&saved, saving());
                continue;
            }
            // Opened by another request meanwhile, mostly with the same key.
            if let Some(open) = hub.file_at(&file.path) {
                late.extend(file.key().filter(|key| open.key().as_ref() != Some(key)));
            } else if file.key().is_some_and(|key| known.contains(&key))
                && hub.add_file(Arc::clone(&file)).is_ok()
            {
                self.shared.watcher.watch(&file.path);
                Self::keep_later(current, &file, &moved);
                let wanted = state
                    .files
                    .iter()
                    .find(|it| Some(&it.key) == file.key().as_ref());
                if let Some(wanted) = wanted {
                    // It has none yet, so nothing is taken back.
                    drop(file.want_indexes(&wanted.indexed));
                }
                new.push(file);
            }
        }
        drop(hub);
        if !late.is_empty() {
            current.take_out(&late);
        }
        current.is_due_in(SESSION_WRITE_DELAY);
        for file in &new {
            tracing::info!("Opened {:?}", file.path);
        }
        new
    }

    /// The seat for a file that is being opened: that of the entry at its path, or a new
    /// one. `None` when the session cannot remember the file.
    pub(super) fn place_at(current: &Current, path: &Path, origin: &Origin) -> Option<Place> {
        let place = current.place_of(path);
        let files = current.locked().state().files;
        let count = files.len();
        if let Some(file) = files.into_iter().find(|file| file.place == place) {
            return Some(Place {
                seat: Seat::new(file.key.clone(), file.origin == Origin::Pipe),
                known: Some(file),
            });
        }
        if path.to_str().is_none() || count >= SESSION_FILES_MAX {
            return None;
        }
        let key = FileKey::random().ok()?;
        Some(Place {
            seat: Seat::new(key, *origin == Origin::Pipe),
            known: None,
        })
    }

    /// Puts a file that was just opened into the session. The user is told when the
    /// session cannot remember it. `moved` is about a file that it knows.
    pub(super) fn remember(
        &self,
        current: &Current,
        file: &Arc<File>,
        kind: Option<FileKind>,
        origin: Origin,
        moved: Moved,
    ) {
        let seat = file.seat();
        let key = match &seat {
            Some(seat) => seat.key.clone(),
            // It is refused, and the reason is that of the session.
            None => match FileKey::random() {
                Ok(key) => key,
                Err(failure) => return current.tell(self, &[failure]),
            },
        };
        let is_piped = origin == Origin::Pipe;
        let new = SavedFile {
            key: key.clone(),
            place: current.place_of(&file.path),
            // The copy of a pipe does not tell it.
            kind: if is_piped { Some(file.kind) } else { kind },
            origin,
            is_held: false,
            is_link: false,
            indexed: Vec::new(),
        };
        let has_left = || {
            let seat = seat.as_ref();
            seat.is_some_and(|seat| seat.has_left.load(Ordering::Acquire))
        };
        let arrival = Arrival {
            file: Arc::clone(file),
            moved,
        };
        current.locked().change(|state| {
            // Another tab can have closed it already.
            if has_left() {
                return;
            }
            if state.files.iter().any(|known| known.key == key) {
                settle(state, current, &new, &arrival);
                for known in state.files.iter_mut().filter(|known| known.key == key) {
                    known.kind = new.kind.or(known.kind);
                }
                tidy_names(state, current);
            } else {
                state.files.push(new);
            }
        });
        current.are_not_missing(std::slice::from_ref(&key));
        let state = current.locked().state();
        if !state.files.iter().any(|known| known.key == key) {
            *lock(&file.session) = None;
            file.hold_no_longer();
        }
        Self::keep_later(current, file, &arrival.moved);
        current.is_due_in(SESSION_WRITE_DELAY);
        current.tell_refused(self);
    }

    /// A file of the session was read again: where its containers are now, and the kind
    /// if the user gave one.
    pub(crate) fn remember_again(read: &ReadAgain, kind: Option<FileKind>) {
        let ReadAgain {
            file,
            moved,
            session,
            is_other_kind,
        } = read;
        let (Some(current), Some(seat)) = (session, file.seat()) else {
            return;
        };
        current.locked().change(|state| {
            let path = shown_path(&file.path);
            move_places(state, &path, &path, &seat.key, moved);
            if *is_other_kind {
                // The stages and the schema are about the records of before.
                let places = state.view.places.iter_mut();
                for place in places.filter(|place| place.file == path) {
                    place.stages.clear();
                    place.stage = None;
                    place.check = None;
                }
            }
            for known in state.files.iter_mut().filter(|it| it.key == seat.key) {
                known.kind = kind.or(known.kind);
                if *is_other_kind {
                    // They are about the records of before.
                    known.indexed.clear();
                }
            }
            tidy_names(state, current);
        });
        Self::keep_later(current, file, moved);
        current.is_read_again(&seat.key);
        current.is_due_in(SESSION_WRITE_DELAY);
    }

    /// The place in the session for a file that a save is about to write to `path`. It has a
    /// key of its own: what is kept of the old file stays as it is until the state without that
    /// one is on the disk. So a crash until then leaves the session as it was. `None` when the
    /// session cannot remember it.
    pub(super) fn seat_for_new(current: &Current, old: &File, path: &Path) -> Option<Arc<Seat>> {
        path.to_str()?;
        if old.seat().is_none() && current.locked().state().files.len() >= SESSION_FILES_MAX {
            return None;
        }
        Some(Seat::new(FileKey::random().ok()?, false))
    }

    /// The content of an open file is at another path now, and the file there took its place
    /// here: so it does in the session, with its places, stages and indexes on fields. `new` is
    /// the entry for it, and `moved` says where its lists are. The caller holds
    /// [`Current::trees_turn`], and tells the pages which files are missing afterwards.
    ///
    /// `seat` is that of the new file. When that was closed already, it does not come into the
    /// session: a page can close it as soon as it has the answer. Without one it stays outside,
    /// and the session says why.
    pub(super) fn moves_to(
        current: &Current,
        old: &File,
        (new, new_seat): (&SavedFile, Option<&Seat>),
        moved: &Moved,
    ) {
        let seat = old.seat();
        if let Some(seat) = &seat {
            // Nothing more is kept of it. It can also be on its way into the state just now.
            seat.has_left.store(true, Ordering::Release);
            old.hold_no_longer();
        }
        let before = seat.map(|seat| seat.key.clone());
        let mut gone: Vec<FileKey> = Vec::new();
        current.locked().change(|state| {
            // In here: who closes it notes that first, and then takes it out of the state.
            if new_seat.is_some_and(Seat::has_left) {
                return;
            }
            let is_before = |file: &SavedFile| Some(&file.key) == before.as_ref();
            let at = state.files.iter().position(is_before);
            let known = at.map(|at| state.files[at].clone());
            // One that was missing at this path was replaced by the new file.
            let replaced = state.files.iter().filter(|file| file.place == new.place);
            gone.extend(replaced.map(|file| file.key.clone()));
            gone.retain(|key| Some(key) != before.as_ref());
            let after = current.shown(new);
            let path = known.as_ref().map(|known| current.shown(known));
            if path.as_ref() != Some(&after) {
                state.view.places.retain(|place| place.file != after);
            }
            let mut new = new.clone();
            let key = new.key.clone();
            match (at, known) {
                (Some(at), Some(known)) => {
                    new.indexed.clone_from(&known.indexed);
                    for named in state.named.iter_mut().filter(|it| it.file == known.key) {
                        named.file.clone_from(&key);
                    }
                    if state.files.len() < SESSION_FILES_MAX {
                        // The old entry goes below, and with it what is kept of the old file.
                        state.files.insert(at, new);
                    } else {
                        // Without room for both, that goes when the session is opened again.
                        state.files[at] = new;
                    }
                }
                _ => state.files.push(new),
            }
            if let Some(path) = &path {
                move_places(state, path, &after, &key, moved);
            }
            tidy_names(state, current);
        });
        gone.extend(before);
        if new_seat.is_none() {
            // There can be room by now.
            gone.push(new.key.clone());
        }
        current.locked().change(|state| {
            // The session may have no room for it, or no name.
            if !state.files.iter().any(|file| file.key == new.key) {
                let after = current.shown(new);
                let is_other = |path: &str| path != after;
                state.view.places.retain(|place| is_other(&place.file));
                state.view.active = state.view.active.take().filter(|path| is_other(path));
                state.view.chosen.retain(|path| is_other(path));
                tidy_names(state, current);
            }
        });
        // Also writes the state soon. What it has refused is told then.
        current.take_out(&gone);
    }

    /// The file is new here: its indexes are those that the session names. They are begun
    /// by [`start`](Self::start).
    pub(super) fn take_wanted(current: &Current, file: &File) {
        let Some(key) = file.key() else { return };
        let files = current.locked().state().files;
        if let Some(known) = files.into_iter().find(|known| known.key == key) {
            drop(file.want_indexes(&known.indexed));
        }
    }

    /// A file could not be read again and stays open as it was. When its indexes went on
    /// the way, they are kept anew.
    pub(super) fn is_still_open(current: &Current, file: &Arc<File>) {
        let Some(key) = file.key() else { return };
        let folder = current.folder_of(&key);
        if folder.identity().is_none() {
            if let Some(session) = &mut *lock(&file.session) {
                session.folder = Some(folder);
            }
            file.is_unkept.store(true, Ordering::Release);
            current.is_to_be_kept(file);
            current.is_due_in(SESSION_WRITE_DELAY);
        }
    }

    /// The path of a file when it is open here.
    pub(crate) fn open_at(&self, path: &Path) -> Option<PathBuf> {
        let real = self.shared.access.resolve(path).ok()?;
        self.hub().file_at(&real).map(|_| real)
    }

    /// Takes a file out of the session, because it is being closed. Its indexes, and its
    /// copy, go when that is on the disk.
    pub(crate) fn forget(&self, file: &File) {
        if let (Some(current), Some(seat)) = (self.current(), file.seat()) {
            // First: it can still be on its way into the state.
            seat.has_left.store(true, Ordering::Release);
            file.hold_no_longer();
            current.take_out(std::slice::from_ref(&seat.key));
        }
    }

    /// A file of the command line that cannot be opened belongs to the session all the
    /// same, and is missing.
    pub(crate) fn add_missing(
        &self,
        current: &Current,
        path: &Path,
        kind: Option<FileKind>,
        origin: Origin,
        why: Failure,
    ) -> Added {
        let full = self.shared.folders.start.join(path);
        let real = self.shared.access.resolve(path);
        let path = real.unwrap_or_else(|_| canonical(&full));
        // It is open all the same, whatever has failed.
        if self.hub().file_at(&path).is_some() {
            return Added::Known;
        }
        let place = current.place_of(&path);
        let known = current.locked().state().files;
        if let Some(file) = known.into_iter().find(|file| file.place == place) {
            current.is_missing(&file, why);
            return Added::Known;
        }
        let Ok(key) = FileKey::random() else {
            return Added::NotRemembered;
        };
        let file = SavedFile {
            key,
            place,
            kind,
            origin,
            is_held: false,
            is_link: false,
            indexed: Vec::new(),
        };
        current
            .locked()
            .change(|state| state.files.push(file.clone()));
        let state = current.locked().state();
        if !state.files.iter().any(|known| known.key == file.key) {
            return Added::NotRemembered;
        }
        current.is_missing(&file, why);
        Added::New
    }

    /// This file is on the screen of the next page, and no other one is in view with it.
    pub(crate) fn show_first(&self, current: &Current, path: &Path) {
        current.locked().change(|state| {
            state.view.active = Some(shown_path(path));
            state.view.chosen = vec![shown_path(path)];
        });
    }

    /// The end of the open session, if there is one. Blocks. Gives what the user has to
    /// hear of.
    pub(super) fn let_go(&self, files: &[Arc<File>]) -> Vec<Failure> {
        let current = lock(&self.shared.session).take();
        self.shared.access.open_copies(None);
        current.map_or_else(Vec::new, |current| {
            let told = self.leave(&current, files);
            // Only for the builds: a thread that indexes can hang with the disk.
            self.wait_until_written(&current, Vec::new());
            told
        })
    }
}

impl File {
    /// Its key in the session. Its path there can be another one than the shown one:
    /// that of a copy which was made for the session.
    pub(crate) fn key(&self) -> Option<FileKey> {
        self.seat().map(|seat| seat.key.clone())
    }

    pub(super) fn seat(&self) -> Option<Arc<Seat>> {
        let session = lock(&self.session);
        session.as_ref().map(|session| Arc::clone(&session.seat))
    }

    /// Where the indexes of this file lie. `None` without a session, and when old ones
    /// there cannot be deleted.
    pub(crate) fn index_folder(&self) -> Option<IndexFolder> {
        lock(&self.session).as_ref()?.folder.clone()
    }

    /// Whether indexes on its fields have a place.
    pub(super) fn home(&self) -> Home {
        let session = lock(&self.session).clone();
        let Some(InSession {
            folder, stand_in, ..
        }) = session
        else {
            return Home::Nowhere;
        };
        let Some(folder) = folder.filter(|folder| !is_given_up(folder)) else {
            return Home::Never(&indexes::OLD_NOT_DELETED);
        };
        if let Some(stand_in) = stand_in
            && !is_same_content(&stand_in.identity, &self.identity())
        {
            return Home::Never(&indexes::OTHER_COPY);
        }
        if folder.identity().is_some() {
            Home::Folder(folder)
        } else if self.indexes_are_homeless() {
            Home::Never(&indexes::SESSION_NOT_WRITTEN)
        } else if self.is_unkept() {
            Home::Later
        } else {
            // The build says what is wrong.
            Home::Folder(folder)
        }
    }

    /// The saved index of the records of a container: its bytes, and when it was saved.
    pub(super) fn record_index(&self, path: &ContainerPath) -> Option<(u64, SystemTime)> {
        let path = convert::container_path(path)?;
        self.index_folder()?.record_index(&path)
    }

    /// Where the session has it: the open one, or a copy that was made for the session.
    pub(super) fn path_in_session(&self) -> PathBuf {
        let session = lock(&self.session);
        let stand_in = session
            .as_ref()
            .and_then(|session| session.stand_in.as_ref());
        stand_in.map_or_else(|| self.path.clone(), |stand_in| stand_in.path.clone())
    }

    /// The state for which its indexes are kept in the session.
    fn kept_identity(&self) -> Identity {
        let session = lock(&self.session).clone();
        let stand_in = session.and_then(|session| session.stand_in);
        stand_in.map_or_else(|| self.identity(), |stand_in| stand_in.identity)
    }

    /// The state of the file that its record index describes now.
    pub(crate) fn identity(&self) -> Identity {
        lock(&self.disk).source.identity().clone()
    }

    /// Whether its containers can be reached by names: it is a document.
    pub(crate) fn has_names(&self) -> bool {
        self.lines.is_none()
    }

    /// The names that lead to a container. `None` when a step is a position, or when
    /// they cannot be read. Blocks.
    pub(crate) fn names_of(&self, path: &ContainerPath, cancel: &Cancel) -> Option<Vec<String>> {
        let is_position = |step: &PathStep| matches!(step, PathStep::Position(_));
        if path.0.iter().any(is_position) {
            return None;
        }
        let path = convert::container_path(path)?;
        let root = self.root.job().container();
        self.containers.names_of(root, &path, cancel).ok()?
    }

    /// Whether nothing is kept of it yet, because its places in the state are older than
    /// the file.
    pub(super) fn is_unkept(&self) -> bool {
        self.is_unkept.load(Ordering::Acquire)
    }

    /// The places in the state on the disk are those of this file. From now on its state
    /// and its indexes are kept. Blocks.
    ///
    /// They go into the folder that this file got when it was read. When it was read again
    /// since then, that one was cleared if another state is in it now, and takes nothing.
    pub(crate) fn keep_from_now(&self) {
        let session = lock(&self.session).clone();
        let session = session.filter(|session| !session.seat.has_left());
        let Some(InSession {
            folder: Some(folder),
            stand_in,
            ..
        }) = session
        else {
            // It can have had a place in the session of before.
            self.hold_no_longer();
            return;
        };
        loop {
            let identity = self.kept_identity();
            if let Err(error) = folder.set_identity(&identity) {
                tracing::warn!("The state of a file is not kept in its session: {error}");
                self.has_no_home();
                return;
            }
            if stand_in.is_some() && has_other_content(&identity, &self.identity()) {
                // The copy was changed after it was opened, so its index is another one.
                break;
            }
            let (folder, kept) = (folder.clone(), identity.clone());
            match &self.lines {
                Some(lines) => lines.keep_in(Kept::Session {
                    folder,
                    identity: kept,
                }),
                None => self.containers.keep_in(folder, kept),
            }
            // It can have grown meanwhile.
            if self.kept_identity() == identity {
                break;
            }
        }
        // Dropped at the end: their indexes are saved, or it is up to whoever else holds them.
        let _held = {
            let mut held = lock(&self.held_until_kept);
            self.is_unkept.store(false, Ordering::Release);
            std::mem::take(&mut *held)
        };
        self.wake_indexes();
        if let Some(shared) = self.files.upgrade() {
            let files = Files { shared };
            for track in self.tracks() {
                files.records_are_kept(track);
            }
        }
    }

    /// A container that is opened before the state is on the disk can be closed before that,
    /// too. Its index would go with it, and nobody could save it. Of many, the newest ones are
    /// held: an index that is not saved is only built again.
    pub(super) fn hold_until_kept(&self, track: &Arc<Track>) {
        let mut held = lock(&self.held_until_kept);
        // Asked under the lock: whoever changes the answer takes them all out after that.
        if !self.is_to_be_kept() {
            return;
        }
        held.push_back(Arc::clone(track));
        let oldest = if held.len() > HELD_MAX {
            held.pop_front()
        } else {
            None
        };
        // The last one to hold it does more than this lock is for.
        drop(held);
        drop(oldest);
    }

    /// Whether [`keep_from_now`](Self::keep_from_now) will save the indexes of its containers.
    fn is_to_be_kept(&self) -> bool {
        // Of a container inside a line nothing is saved.
        if !self.is_unkept() || !self.has_names() || self.indexes_are_homeless() {
            return false;
        }
        let session = lock(&self.session);
        let session = session.as_ref();
        session.is_some_and(|session| session.folder.is_some() && !session.seat.has_left())
    }

    /// How many of its lists somebody holds beside the file itself.
    pub(crate) fn lists_in_use(&self) -> usize {
        let held = lock(&self.held_until_kept);
        let by_file = |list: &Weak<Track>| {
            let is_it = |held: &&Arc<Track>| std::ptr::eq(Arc::as_ptr(held), list.as_ptr());
            held.iter().filter(is_it).count()
        };
        let inside = lock(&self.inside);
        let in_use = |list: &&Weak<Track>| list.strong_count() > by_file(list);
        inside.values().filter(in_use).count()
    }

    /// How many of its lists a thread still works on. Its job has the index, also when the list
    /// itself is gone.
    pub(crate) fn lists_at_work(&self) -> usize {
        let inside = lock(&self.inside);
        let inside = inside.values().filter_map(Weak::upgrade);
        inside
            .filter(|list| Arc::strong_count(list.job()) > 1)
            .count()
    }

    /// Nothing of the file is kept, so nobody waits for that. To be called after each change
    /// that makes it so.
    pub(super) fn hold_no_longer(&self) {
        let held = std::mem::take(&mut *lock(&self.held_until_kept));
        drop(held);
    }

    /// Its folder takes another state soon: that of another session.
    pub(super) fn is_kept_later(&self) {
        self.is_unkept.store(true, Ordering::Release);
        self.has_no_indexes();
    }

    /// Saves the index of a file that has grown: while it grows, that is done only from
    /// time to time. With the same folder as before, so that the numbers of the runs in
    /// it stay.
    pub(super) fn save_growth(&self) {
        // A copy for which the session has one of its own does not grow any more.
        let is_elsewhere = self.path_in_session() != self.path;
        if self.grown.load(Ordering::Acquire) == 0 || self.is_unkept() || is_elsewhere {
            return;
        }
        if let (Some(lines), Some(folder)) = (&self.lines, self.index_folder()) {
            let identity = self.identity();
            lines.keep_in(Kept::Session { folder, identity });
        }
    }
}

/// Whether a copy cannot have the index of the file that it was made from. Its time can
/// be another one. When the size is, the last growth of the open file is still to come,
/// and its index is kept after that.
fn has_other_content(copy: &Identity, open: &Identity) -> bool {
    copy.size == open.size && (copy.head, copy.tail) != (open.head, open.tail)
}

/// Whether an index of the values in the open file is one of its copy, too. Another size is
/// enough to say no: that the copy only has more at its end cannot be told from here, and
/// the index would be believed.
fn is_same_content(copy: &Identity, open: &Identity) -> bool {
    copy.size == open.size && !has_other_content(copy, open)
}

/// Compares a file that was just opened with what its folder of indexes was made from.
/// Gives the source to go on with, the state from which it has grown, and the folder,
/// which is a new and empty one when nothing in it fits. `true` at the end: its state is
/// not written down yet. The state of the session names places in the file as it was, so
/// after a crash the next start must not take them for places in this one.
pub(super) fn match_with_folder(
    current: &Current,
    seat: &Seat,
    source: SourceFile,
    kind: bigjson_core::kind::FileKind,
    path: &Path,
    is_anew: bool,
    is_detected: bool,
) -> Result<Matched, Failure> {
    let folder = current.folder_of(&seat.key);
    current.delete_unnamed_indexes(&seat.key, &folder);
    let known = folder.identity().filter(|_| !is_anew);
    let since = match &known {
        // The file that is open here, and not one that was compared before.
        Some(known) if known == source.identity() => {
            return Ok(Matched {
                source,
                before: None,
                folder: Some(folder),
                since: Since::Same,
                is_unkept: false,
            });
        }
        Some(known) => {
            match compare(path, known, kind)? {
                // A document of one line can become lines.
                DiskState::Grown(now)
                    if !is_detected || kind_before(&now, known, path)? == kind =>
                {
                    return Ok(Matched {
                        source: now,
                        before: Some(known.clone()),
                        folder: Some(folder),
                        since: Since::Same,
                        is_unkept: false,
                    });
                }
                _ => Since::Changed,
            }
        }
        None => Since::Unknown,
    };
    let folder = current.new_folder_of(&seat.key);
    // So that the next start can tell whether the file is the same, also when it is too
    // small for an index.
    let state = current.locked().state();
    let is_unkept = state.files.iter().any(|file| file.key == seat.key);
    if !is_unkept
        && let Some(folder) = &folder
        && let Err(error) = folder.set_identity(source.identity())
    {
        tracing::warn!("The state of a file is not kept in its session: {error}");
    }
    Ok(Matched {
        source,
        before: None,
        folder,
        since,
        is_unkept,
    })
}

/// Whether the indexes of a file can be deleted and built again. Asked before anything is
/// deleted: a folder is given up by the attempt, whatever becomes of it.
///
/// # Errors
///
/// `no_session`; `index_refused`: the file is not in the session; `write_failed`. Nothing has
/// changed.
pub(super) fn can_be_rebuilt(
    session: Option<&Arc<Current>>,
    seat: Option<&Arc<Seat>>,
) -> Result<(), Failure> {
    let current = session.ok_or_else(no_session)?;
    let Some(seat) = seat else {
        return Err(Failure::said(
            ErrorCode::IndexRefused,
            indexes::FILE_NOT_IN_SESSION.clone(),
        ));
    };
    let folder = current.folder_of(&seat.key);
    if !is_real_folder(folder.path()) {
        // Nothing of ours is there.
        return Ok(());
    }
    let entries = fs::read_dir(folder.path()).into_iter().flatten().flatten();
    let inner = entries.filter(|entry| entry.file_name().to_str().is_some_and(is_container));
    let inner = inner.map(|entry| entry.path());
    let inner = inner.filter(|path| is_real_folder(path));
    // Whoever can make a file in a folder can delete one there. After a crash, files of these
    // names are deleted with the others.
    let own = folder.path().join("identity.0000000000000000.tmp");
    let probes = inner.map(|folder| folder.join("records.probe.tmp"));
    for probe in [own].into_iter().chain(probes) {
        let try_out = || {
            match fs::remove_file(&probe) {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
                _ => {}
            }
            // Never through a link.
            let made = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&probe);
            made.map(drop)?;
            fs::remove_file(&probe)
        };
        if let Err(error) = try_out() {
            tracing::warn!("The indexes of a file cannot be deleted: {error}");
            return Err(not_cleared());
        }
    }
    Ok(())
}

pub(super) fn not_cleared() -> Failure {
    Failure::said(ErrorCode::WriteFailed, indexes::NOT_BUILT_AGAIN.clone())
}

/// What [`match_with_folder`] has found.
pub(super) struct Matched {
    pub source: SourceFile,
    pub before: Option<Identity>,
    pub folder: Option<IndexFolder>,
    pub since: Since,
    pub is_unkept: bool,
}

/// The kind that a file had before it grew.
fn kind_before(
    now: &SourceFile,
    known: &Identity,
    path: &Path,
) -> Result<bigjson_core::kind::FileKind, Failure> {
    let part = known.size.min(KIND_PROBE_BYTES + ENCODING_PROBE_BYTES);
    let head = now.read_span(Span::new(0, part))?;
    let start = first_record_offset(&head)?;
    Ok(detect_kind(&head, start, path, None)?)
}

/// Notes that an entry of the state is open now, and where.
fn settle(state: &mut State, current: &Current, file: &SavedFile, arrival: &Arrival) {
    let Some(entry) = state.files.iter_mut().find(|entry| entry.key == file.key) else {
        return;
    };
    let old = current.shown(entry);
    entry.place = current.place_of(&arrival.file.path);
    (entry.is_held, entry.is_link) = (false, false);
    let new = current.shown(entry);
    move_places(state, &old, &new, &file.key, &arrival.moved);
}

/// Gives the places of a file its path of now, and puts them where their containers are.
fn move_places(state: &mut State, old: &str, new: &str, key: &FileKey, moved: &Moved) {
    if state.view.active.as_deref() == Some(old) {
        state.view.active = Some(new.to_owned());
    }
    follow_choice(state, old, new);
    let mut seen: HashSet<ContainerPath> = HashSet::new();
    state.view.places.retain_mut(|place| {
        if place.file != old {
            return true;
        }
        let Some(container) = moved.of(&place.container) else {
            return false;
        };
        if moved.since == Since::Changed {
            // The record that starts there now is another one. The share of the bytes
            // stays.
            place.anchor = None;
            for stage in &mut place.stages {
                stage.anchor = None;
            }
        }
        new.clone_into(&mut place.file);
        place.container = container;
        seen.insert(place.container.clone())
    });
    state.named.retain_mut(|named| {
        if named.file != *key {
            return true;
        }
        match moved.of(&named.container) {
            Some(container) => named.container = container,
            None => return false,
        }
        true
    });
    for entry in state.files.iter_mut().filter(|entry| entry.key == *key) {
        entry.indexed.retain_mut(|indexed| {
            let container = moved.of(&indexed.container);
            let is_there = container.is_some();
            if let Some(container) = container {
                indexed.container = container;
            }
            is_there
        });
    }
}

/// Gives the places of an entry that is about to go to the file at `path`, unless that
/// has places of its own.
fn hand_over(state: &mut State, current: &Current, file: &SavedFile, path: &Path) {
    let (old, new) = (current.shown(file), shown_path(path));
    if old == new {
        return;
    }
    if state.view.active.as_ref() == Some(&old) {
        state.view.active = Some(new.clone());
    }
    follow_choice(state, &old, &new);
    if state.view.places.iter().any(|place| place.file == new) {
        return;
    }
    let to = current.place_of(path);
    let to = state.files.iter().find(|entry| entry.place == to);
    let Some(to) = to.map(|entry| entry.key.clone()) else {
        return;
    };
    for place in &mut state.view.places {
        if place.file == old {
            place.file.clone_from(&new);
        }
    }
    for named in &mut state.named {
        if named.file == file.key {
            named.file = to.clone();
        }
    }
}

/// Gives a file in view its path of now. One that is in view already stays there once.
fn follow_choice(state: &mut State, old: &str, new: &str) {
    if old == new {
        return;
    }
    let chosen = &mut state.view.chosen;
    let is_there = chosen.iter().any(|file| file == new);
    chosen.retain_mut(|file| {
        if file != old {
            return true;
        }
        new.clone_into(file);
        !is_there
    });
}

fn tidy_names(state: &mut State, current: &Current) {
    let files = state.files.iter();
    let files = files.map(|file| (current.shown(file), file.key.clone()));
    let files = files.collect();
    drop_unused_names(state, &files);
}

/// Whether a path below the project leads out of it through a link. The files of a
/// session are stored under their canonical paths, so such a link was made later. The
/// links are read here one by one, and none is followed outside.
fn leads_out(project: &Path, path: &Path) -> bool {
    // On Windows both can be written in two ways.
    let below = |path: &Path| {
        let (project, path) = (shown_path(project), shown_path(path));
        let rest = Path::new(&path).strip_prefix(&project);
        rest.ok().map(Path::to_path_buf)
    };
    let Some(relative) = below(path) else {
        // It was outside from the start.
        return false;
    };
    let mut waiting: VecDeque<OsString> = VecDeque::new();
    let put_first = |waiting: &mut VecDeque<OsString>, path: &Path| {
        for part in path.components().rev() {
            match part {
                Component::Normal(part) => waiting.push_front(part.to_owned()),
                Component::ParentDir => waiting.push_front("..".into()),
                Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
            }
        }
    };
    put_first(&mut waiting, &relative);
    let mut reached = project.to_path_buf();
    let mut links = 0;
    while let Some(part) = waiting.pop_front() {
        if part == ".." {
            if reached == project || !reached.pop() {
                return true;
            }
            continue;
        }
        let next = reached.join(&part);
        match fs::symlink_metadata(&next) {
            Ok(facts) if facts.is_symlink() => {
                links += 1;
                let Some(end) = fs::read_link(&next).ok().filter(|_| links <= LINKS_MAX) else {
                    return true;
                };
                if end.has_root() || end.is_absolute() {
                    let Some(end) = below(&end) else { return true };
                    reached = project.to_path_buf();
                    put_first(&mut waiting, &end);
                } else if matches!(end.components().next(), Some(Component::Prefix(_))) {
                    // `C:x` of Windows.
                    return true;
                } else {
                    put_first(&mut waiting, &end);
                }
            }
            Ok(_) => reached = next,
            // Nothing is there, so nothing is opened.
            Err(_) => return false,
        }
    }
    false
}

pub(super) fn shown_container(path: path::ContainerPath) -> ContainerPath {
    let path::ContainerPath::Inside { record, steps } = path else {
        return ContainerPath(Vec::new());
    };
    let first = PathStep::Key(RecordId(record.to_string()).0);
    let steps = steps.into_iter().map(|step| match step {
        path::PathStep::Key(key) => PathStep::Key(key),
        path::PathStep::Position(position) => PathStep::Position(position),
    });
    ContainerPath([first].into_iter().chain(steps).collect())
}

pub(crate) fn no_handles() -> Failure {
    Failure::said(ErrorCode::ReadFailed, files::NO_HANDLES.clone())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use tempfile::TempDir;

    use bigjson_text::Text;

    use super::*;
    use crate::browse::Access;
    use crate::files::Histories;
    use crate::folders::Folders;
    use crate::protocol::{SessionAnchor, SessionPlace, SessionStage, Stage, StageId};
    use crate::saved_sessions::SavedSessions;
    use crate::server::testing::{Clock, Gate, Hooks, runtime};
    use crate::server::work::Work;

    const PATIENCE: Duration = Duration::from_secs(20);

    /// The open files of nobody but this test, with a session.
    fn with_session(folder: &TempDir) -> Files {
        let hooks = Hooks {
            no_watcher: true,
            ..Hooks::default()
        };
        with_hooks(folder, hooks)
    }

    fn with_hooks(folder: &TempDir, hooks: Hooks) -> Files {
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&folders);
        let sessions = SavedSessions::new(&folders, None).expect("a folder");
        let locked = match sessions.find("a").expect("it can be read") {
            Some(id) => sessions.open(&id),
            None => sessions.create("a", State::default()),
        };
        let (notices, _) = tokio::sync::mpsc::unbounded_channel();
        let locked = locked.expect("a session");
        let current = Arc::new(Current::new(locked, None, None, &hooks, notices));
        let files = Files::new(folders, access, true, Work::new(), hooks);
        files.restore(&current);
        files
    }

    /// A link that comes while the session is being opened. In a session of somebody else it is
    /// one more of the files that they named, whatever the link says.
    #[cfg(unix)]
    #[test]
    fn a_link_that_comes_meanwhile_is_told_as_the_session_is() {
        for is_own in [true, false] {
            let folder = tempfile::tempdir().expect("a folder");
            let runtime = runtime().expect("a runtime");
            let _entered = runtime.enter();
            let root = fs::canonicalize(folder.path()).expect("a path");
            let (inside, outside) = (root.join("p/a.json"), root.join("x.json"));
            fs::create_dir(root.join("p")).expect("a folder");
            for path in [&inside, &outside] {
                fs::write(path, "[1]").expect("it is written");
            }
            let folders = Folders::under(&root.join("data"), &root);
            let access = Access::new(&folders);
            let given = root.join("p/sessions");
            let sessions = SavedSessions::new(&folders, Some(&given)).expect("a folder");
            let locked = sessions.create("a", State::default()).expect("a session");
            let id = locked.id().clone();
            locked.change(|state| {
                state.files.push(SavedFile {
                    key: FileKey::random().expect("a key"),
                    place: FilePlace::Path(inside.clone()),
                    kind: None,
                    origin: Origin::Named,
                    is_held: false,
                    is_link: false,
                    indexed: Vec::new(),
                });
            });
            locked.write().expect("it is written");
            drop(locked);
            if !is_own {
                let path = given.join(&id.0).join("session.jsonl");
                let text = fs::read_to_string(&path).expect("a state");
                let line = text.lines().next().expect("a line");
                let seal = "0".repeat(64);
                fs::write(&path, format!("{line}\n{{\"seal\":\"{seal}\"}}\n")).expect("written");
            }
            let locked = sessions.open(&id).expect("it opens");
            assert_eq!(locked.is_own(), is_own);
            assert!(!locked.state().files[0].is_held);
            fs::remove_file(&inside).expect("it goes");
            std::os::unix::fs::symlink(&outside, &inside).expect("a link");
            let hooks = Hooks {
                no_watcher: true,
                ..Hooks::default()
            };
            let (notices, _) = tokio::sync::mpsc::unbounded_channel();
            let project = sessions.project().map(Path::to_path_buf);
            let current = Arc::new(Current::new(locked, None, project, &hooks, notices));
            let files = Files::new(folders, access, true, Work::new(), hooks);
            files.restore(&current);
            assert!(files.hub().files().is_empty());
            let rows = current.rows();
            let (why, message) = if is_own {
                (Held::Link, &files::LINK_LEADS_OUT)
            } else {
                (Held::Held, &files::MADE_BY_ANOTHER)
            };
            assert_eq!(rows[0].1.why, crate::protocol::MissingWhy::Held(why));
            assert_eq!(rows[0].1.message, *message);
            let file = &current.locked().state().files[0];
            assert_eq!((file.is_held, file.is_link), (true, is_own));
            files.stop();
        }
    }

    /// A session is full, and a file of it moves to another path: no other one goes for it.
    #[test]
    fn a_full_session_keeps_all_when_a_file_moves() {
        let folder = tempfile::tempdir().expect("a folder");
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let files = with_session(&folder);
        let path = folder.path().join("a.jsonl");
        fs::write(&path, "1\n").expect("it is written");
        let file = files.open(&path, None).expect("it opens");
        let current = files.current().expect("a session");
        let new_at = |name: &str| SavedFile {
            key: FileKey::random().expect("a key"),
            place: FilePlace::Path(folder.path().join(name)),
            kind: None,
            origin: Origin::Named,
            is_held: false,
            is_link: false,
            indexed: Vec::new(),
        };
        for count in [SESSION_FILES_MAX - 1, SESSION_FILES_MAX] {
            current.locked().change(|state| {
                while state.files.len() < count {
                    state.files.push(new_at(&state.files.len().to_string()));
                }
            });
            let before = current.locked().state().files;
            assert_eq!(before.len(), count);
            let at = before
                .iter()
                .position(|it| Some(&it.key) == file.key().as_ref());
            let new = new_at(&format!("new{count}.jsonl"));
            let seat = Seat::new(new.key.clone(), false);
            Files::moves_to(&current, &file, (&new, Some(&seat)), &Moved::nothing());
            let after = current.locked().state().files;
            assert!(current.locked().refused().is_empty());
            // The first time the file has left the session, and the second one is one more.
            let mut expected = before;
            match at {
                Some(at) => expected[at] = new,
                None => expected.push(new),
            }
            expected.truncate(SESSION_FILES_MAX);
            assert_eq!(after, expected, "{count}");
            // Again as if it were this file.
            *lock(&file.session) = Some(InSession {
                seat: Seat::new(after[0].key.clone(), false),
                folder: None,
                stand_in: None,
            });
        }
        files.stop();
    }

    /// The index folder of a file that has moved goes with the next state, and stays away.
    #[test]
    fn nothing_more_is_kept_of_a_file_that_has_moved() {
        let folder = tempfile::tempdir().expect("a folder");
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let files = with_session(&folder);
        let path = folder.path().join("a.jsonl");
        fs::write(&path, "1\n").expect("it is written");
        let file = files.open(&path, None).expect("it opens");
        let current = files.current().expect("a session");
        let kept = file.index_folder().expect("a session has one");
        assert!(kept.path().exists());
        let new_path = folder.path().join("b.jsonl");
        let seat = Files::seat_for_new(&current, &file, &new_path).expect("there is room");
        let new = SavedFile {
            key: seat.key.clone(),
            place: FilePlace::Path(new_path.clone()),
            kind: None,
            origin: Origin::Named,
            is_held: false,
            is_link: false,
            indexed: Vec::new(),
        };
        Files::moves_to(&current, &file, (&new, Some(&seat)), &Moved::nothing());
        current.write();
        assert!(!kept.path().exists());
        // Whoever has opened it comes to the state only now, and a writing of it, too.
        files.remember(&current, &file, None, Origin::Named, Moved::nothing());
        file.keep_from_now();
        assert!(!kept.path().exists());
        let state = current.locked().state();
        assert_eq!(
            state.files.iter().map(|it| &it.key).collect::<Vec<_>>(),
            [&seat.key]
        );

        // A file outside of a session that is full has no place there either.
        *lock(&file.session) = None;
        let has_seat = || Files::seat_for_new(&current, &file, &new_path).is_some();
        assert!(has_seat());
        current.locked().change(|state| {
            while state.files.len() < SESSION_FILES_MAX {
                state.files.push(SavedFile {
                    key: FileKey::random().expect("a key"),
                    place: FilePlace::Path(folder.path().join(state.files.len().to_string())),
                    ..new.clone()
                });
            }
        });
        assert!(!has_seat());
        // And when there is room again before it comes: it has no seat, so nobody would take
        // it out when it is closed.
        current.locked().change(|state| drop(state.files.pop()));
        let before = current.locked().state().files;
        let late = SavedFile {
            key: FileKey::random().expect("a key"),
            ..new
        };
        Files::moves_to(&current, &file, (&late, None), &Moved::nothing());
        let left = current.locked().state().files;
        assert!(!left.iter().any(|it| it.key == late.key));
        assert!(
            before.len() - left.len() <= 1,
            "only what was at its path goes"
        );

        // It was closed before it came, and a missing file at its path was on the screen.
        let shown = shown_path(&new_path);
        current.locked().change(|state| {
            state.files.truncate(1);
            state.files[0].place = FilePlace::Path(new_path.clone());
            state.view.active = Some(shown.clone());
            state.view.chosen = vec![shown];
        });
        let seat = Seat::new(late.key.clone(), false);
        seat.has_left.store(true, Ordering::Release);
        Files::moves_to(&current, &file, (&late, Some(&seat)), &Moved::nothing());
        let state = current.locked().state();
        assert_eq!(state.files.len(), 1);
        assert_eq!((state.view.active, state.view.chosen), (None, Vec::new()));
        files.stop();
    }

    /// The last look of a Save as for a file that it has replaced can come when bigjson has ended
    /// and no file is open any more. One that was open until then stays in the session.
    #[test]
    fn a_file_that_was_open_at_the_end_was_not_replaced() {
        for is_missing in [false, true] {
            let folder = tempfile::tempdir().expect("a folder");
            let runtime = runtime().expect("a runtime");
            let _entered = runtime.enter();
            let files = with_session(&folder);
            let path = folder.path().join("b.jsonl");
            fs::write(&path, "1\n").expect("it is written");
            files.open(&path, None).expect("it opens");
            let current = files.current().expect("a session");
            let new = current.locked().state().files[0].clone();
            if is_missing {
                let why = Error::NotFound { path };
                current.is_missing(&new, why.into());
            }
            files.stop();
            files.forget_replaced(&current, &new);
            let left = current.locked().state().files;
            assert_eq!(left.is_empty(), is_missing);
        }
    }

    /// Opens a gate at the end, also after a failure: a thread would wait for ever.
    struct OpenAtEnd(Gate);

    impl Drop for OpenAtEnd {
        fn drop(&mut self) {
            self.0.open();
        }
    }

    fn wait_until(what: &str, is_so: impl Fn() -> bool) {
        let until = std::time::Instant::now() + PATIENCE;
        while !is_so() {
            assert!(std::time::Instant::now() < until, "{what}: not in time");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn wait_indexed(file: &File) {
        let until = std::time::Instant::now() + PATIENCE;
        while !file.root.job().container().progress().done {
            assert!(std::time::Instant::now() < until, "the index does not end");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn write_lines(folder: &TempDir) -> PathBuf {
        let path = folder.path().join("a.jsonl");
        std::fs::write(&path, "12345678\n".repeat(200_000)).expect("a file");
        path
    }

    fn append(path: &Path) {
        let file = std::fs::OpenOptions::new().append(true).open(path);
        let mut file = file.expect("the file is there");
        file.write_all(b"new\n").expect("it grows");
    }

    fn entries(files: &Files) -> usize {
        let session = files.saved().expect("a session");
        session.state().files.len()
    }

    /// The numbers in the folder tie field indexes to the run that wrote them. They are
    /// lost when the grown file is saved in another way than with the same folder.
    #[test]
    fn the_numbers_of_the_runs_stay_when_a_file_has_grown() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = write_lines(&folder);
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let files = with_session(&folder);
        let file = files.open(&path, None).expect("it opens");
        wait_indexed(&file);
        let old = file.identity();
        let run = file.index_folder().expect("a folder");
        let run = run.stamp().expect("the state is saved");
        append(&path);
        files.check(&file);
        let until = std::time::Instant::now() + PATIENCE;
        while file.identity() == old {
            assert!(std::time::Instant::now() < until, "it does not grow");
            std::thread::sleep(Duration::from_millis(1));
        }
        wait_indexed(&file);
        // Too soon after the last time.
        let folder_of_file = file.index_folder().expect("a folder");
        assert_eq!(folder_of_file.identity(), Some(old));
        let size = file.identity().size;
        drop(file);
        files.stop();

        let files = with_session(&folder);
        let file = files.open(&path, None).expect("it is open");
        let folder = file.index_folder().expect("a folder");
        assert_eq!(folder.identity(), Some(file.identity()));
        assert!(
            folder.believes(run, size),
            "the run does not count any more"
        );
        assert!(file.root.job().container().progress().done);
        files.stop();
    }

    /// Whoever asks for the folder of a file gets the one that its index uses.
    #[test]
    fn a_file_has_one_folder_of_indexes() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = write_lines(&folder);
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let hooks = Hooks {
            no_watcher: true,
            // Nothing is written by itself, however long the steps here take.
            clock: Some(Clock::new()),
            ..Hooks::default()
        };
        let files = with_hooks(&folder, hooks);
        let file = files.open(&path, None).expect("it opens");
        wait_indexed(&file);
        let old = file.index_folder().expect("a folder");
        let run = old.stamp().expect("the state is saved");
        // Another content of the same size: the old folder is given up.
        std::fs::write(&path, "1234567\n\n".repeat(200_000)).expect("a file");
        let new = files.reload(file.id(), None).expect("it is read again");
        wait_indexed(&new);
        // Its state follows that of the session.
        assert_eq!(new.index_folder().expect("a folder").identity(), None);
        files.current().expect("a session").write();
        let now = new.index_folder().expect("a folder");
        assert_eq!(now.identity(), Some(new.identity()));
        assert_eq!((old.identity(), old.believes(run, 1)), (None, false));
        // The same one also for who comes later.
        now.stamp().expect("the state is saved");
        let current = files.current().expect("a session");
        let key = new.key().expect("a key");
        let again = current.folder_of(&key).stamp();
        assert_eq!(again.expect("a number"), now.stamp().expect("a number"));
        // An index that was made for lines says nothing about a document.
        let json = files.reload(file.id(), Some(FileKind::Json));
        let json = json.expect("it is read again");
        assert_eq!(now.identity(), None);
        assert_eq!(entries(&files), 1);
        drop(json);
        files.stop();
    }

    /// The writing of the session has taken a file, and it is read again before its state
    /// is kept.
    #[test]
    fn a_late_state_does_not_reach_a_newer_file() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = write_lines(&folder);
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let hooks = Hooks {
            no_watcher: true,
            // Nothing is written by itself, however long the steps here take.
            clock: Some(Clock::new()),
            ..Hooks::default()
        };
        let files = with_hooks(&folder, hooks);
        let file = files.open(&path, None).expect("it opens");
        let change = |line: &str| {
            std::fs::write(&path, line.repeat(200_000)).expect("a file");
            files.reload(file.id(), None).expect("it is read again")
        };
        let old = change("1234567\n\n");
        let new = change("123456\n\n\n");
        old.keep_from_now();
        let now = new.index_folder().expect("a folder");
        assert_eq!(now.identity(), None, "it has the state of the old one");
        files.current().expect("a session").write();
        assert_eq!(now.identity(), Some(new.identity()));
        files.stop();
    }

    /// The indexes can be built again, and what the user did cannot.
    #[test]
    fn the_state_is_written_before_the_indexes() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = write_lines(&folder);
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let gate = Gate::new();
        gate.open();
        let hooks = Hooks {
            no_watcher: true,
            disk_gate: Some(gate.clone()),
            ..Hooks::default()
        };
        let files = with_hooks(&folder, hooks);
        let file = files.open(&path, None).expect("it opens");
        wait_indexed(&file);
        let old = file.identity();
        append(&path);
        files.check(&file);
        wait_until("the growth", || file.identity() != old);
        wait_indexed(&file);
        // Any write that was due is over.
        files.current().expect("a session").write();
        gate.close();
        let kept = file.index_folder().expect("a folder");
        std::thread::scope(|scope| {
            let _open = OpenAtEnd(gate.clone());
            let end = scope.spawn(|| files.stop());
            wait_until("the end", || gate.waiting() > 0);
            let before = kept.identity();
            gate.open();
            end.join().expect("it ends");
            assert_eq!(before, Some(old));
        });
        assert_eq!(kept.identity(), Some(file.identity()));
    }

    /// The state of the session that is being left is on its way to the disk.
    #[test]
    fn the_end_waits_for_a_switch() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = write_lines(&folder);
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let gate = Gate::new();
        let hooks = Hooks {
            no_watcher: true,
            disk_gate: Some(gate.clone()),
            // Nothing is written by itself.
            clock: Some(Clock::new()),
            ..Hooks::default()
        };
        let files = with_hooks(&folder, hooks);
        files.open(&path, None).expect("it opens");
        let session = files.saved().expect("a session").id().0.clone();
        std::thread::scope(|scope| {
            let _open = OpenAtEnd(gate.clone());
            scope.spawn(|| files.switch_to(None, false, |_| ()));
            wait_until("the writing", || gate.waiting() == 1);
            scope.spawn(|| {
                let _open = OpenAtEnd(gate.clone());
                wait_until("the end", || files.hub().is_stopped());
            });
            files.stop();
            let state = folder.path().join("data/sessions").join(session);
            let state = std::fs::read_to_string(state.join("session.jsonl"));
            assert!(state.expect("a state").contains("a.jsonl"));
        });
    }

    /// A late writing of the session before would take the indexes back into its folder.
    #[test]
    fn nothing_is_written_while_the_files_are_handed_over() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = write_lines(&folder);
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let files = with_session(&folder);
        let file = files.open(&path, None).expect("it opens");
        wait_indexed(&file);
        let before = files.current().expect("a session");
        let gate = Gate::new();
        let hooks = Hooks {
            disk_gate: Some(gate.clone()),
            ..Hooks::default()
        };
        let next = second_session(&folder, &hooks);
        std::thread::scope(|scope| {
            let _open = OpenAtEnd(gate.clone());
            let making = scope.spawn(|| {
                files.make_from_open(&next, Histories::default(), false, &Cancel::new(), |_| ())
            });
            // The files are handed over, and their indexes are not.
            wait_until("the new session", || gate.waiting() == 1);
            assert!(
                files
                    .saved()
                    .is_some_and(|open| open.id() == next.locked().id())
            );
            assert!(!before.may_write());
            gate.open();
            making.join().expect("no panic").expect("it is made");
        });
        assert!(before.may_write());
        // From now on it does no harm.
        before.is_to_be_kept(&file);
        before.write();
        let key = file.key().expect("a key");
        assert_eq!(next.folder_of(&key).identity(), Some(file.identity()));
        files.stop();
    }

    /// The list `name` of a document, opened and closed at once.
    fn look_at(file: &File, name: &str) -> std::sync::Weak<Track> {
        let text = fs::read_to_string(&file.path).expect("it is there");
        let at = text.find(&format!("\"{name}\"")).expect("it has the list");
        let list = ContainerPath(vec![PathStep::Key(at.to_string())]);
        Arc::downgrade(&file.track(&list, &Cancel::new()).expect("a list"))
    }

    /// Its index can end a moment later than nobody holds the list any more.
    fn is_let_go(what: &str, list: &std::sync::Weak<Track>) {
        wait_until(what, || list.strong_count() == 0);
    }

    /// After the end of its index only the file is left.
    fn is_held(what: &str, list: &std::sync::Weak<Track>) {
        let has_ended = |list: Arc<Track>| !list.job().is_being_indexed();
        wait_until(what, || {
            list.upgrade().is_some_and(has_ended) && list.strong_count() == 1
        });
    }

    /// A document with the lists `l0`, `l1` and so on, whose index is done.
    fn with_lists(folder: &TempDir, files: &Files, count: usize) -> Arc<File> {
        let path = folder.path().join("lists.json");
        let lists: Vec<_> = (0..count).map(|n| format!("\"l{n}\":[1]")).collect();
        fs::write(&path, format!("{{{}}}", lists.join(","))).expect("it is written");
        let file = files.open(&path, None).expect("it opens");
        wait_indexed(&file);
        file
    }

    /// A list that nobody shows any more is held as long as its index can still be saved, and
    /// no longer.
    #[test]
    fn a_list_is_held_until_its_file_is_kept() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let files = with_session(&folder);
        let file = with_lists(&folder, &files, 1);
        is_let_go("a file that is kept", &look_at(&file, "l0"));
        file.is_kept_later();
        let list = look_at(&file, "l0");
        is_held("the end of its index", &list);
        file.keep_from_now();
        is_let_go("kept", &list);
        is_let_go("a file that is kept again", &look_at(&file, "l0"));
        files.stop();
    }

    /// Each way in which a file loses what its lists were held for, and a list that is opened
    /// after that.
    #[test]
    fn no_list_is_held_for_a_file_that_is_never_kept() {
        type Change = fn(&Files, &Arc<File>);
        let changes: [(&str, Change); 6] = [
            ("no home", |_, file| file.has_no_home()),
            // As in a new session that has no name for it, or no room.
            ("no place in the next session", |_, file| {
                *lock(&file.session) = None;
                file.is_kept_later();
                file.keep_from_now();
            }),
            // Old indexes that cannot be deleted.
            ("no folder", |_, file| {
                let mut session = lock(&file.session);
                session.as_mut().expect("it has a place").folder = None;
                drop(session);
                file.keep_from_now();
            }),
            ("closed", |files, file| files.forget(file)),
            ("another path", |files, file| {
                let current = files.current().expect("a session");
                let mut new = current.locked().state().files[0].clone();
                new.key = FileKey::random().expect("a key");
                Files::moves_to(&current, file, (&new, None), &Moved::nothing());
            }),
            ("no room", |files, file| {
                let current = files.current().expect("a session");
                current.locked().change(|state| {
                    let known = state.files.remove(0);
                    while state.files.len() < SESSION_FILES_MAX {
                        state.files.push(SavedFile {
                            key: FileKey::random().expect("a key"),
                            place: FilePlace::Path(
                                file.path.with_file_name(state.files.len().to_string()),
                            ),
                            ..known.clone()
                        });
                    }
                });
                files.remember(&current, file, None, Origin::Named, Moved::nothing());
                assert!(file.seat().is_none());
            }),
        ];
        for (what, change) in changes {
            let folder = tempfile::tempdir().expect("a temporary folder");
            let runtime = runtime().expect("a runtime");
            let _entered = runtime.enter();
            let files = with_session(&folder);
            let file = with_lists(&folder, &files, 2);
            file.is_kept_later();
            let list = look_at(&file, "l0");
            is_held(what, &list);
            change(&files, &file);
            is_let_go(what, &list);
            is_let_go(what, &look_at(&file, "l1"));
            files.stop();
        }
    }

    #[test]
    fn a_list_inside_a_line_is_not_held() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.jsonl");
        fs::write(&path, "[1]\n").expect("it is written");
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let files = with_session(&folder);
        let file = files.open(&path, None).expect("it opens");
        wait_indexed(&file);
        file.is_kept_later();
        let list = ContainerPath(vec![PathStep::Key("0".to_owned())]);
        let list = Arc::downgrade(&file.track(&list, &Cancel::new()).expect("a list"));
        is_let_go("a list inside a line", &list);
        files.stop();
    }

    #[test]
    fn only_the_newest_lists_are_held() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let files = with_session(&folder);
        let file = with_lists(&folder, &files, HELD_MAX + 2);
        file.is_kept_later();
        let lists: Vec<_> = (0..HELD_MAX + 2)
            .map(|n| look_at(&file, &format!("l{n}")))
            .collect();
        for (n, list) in lists.iter().enumerate() {
            if n < 2 {
                is_let_go("an old one", list);
            } else {
                is_held("a new one", list);
            }
        }
        files.stop();
    }

    fn second_session(folder: &TempDir, hooks: &Hooks) -> Arc<Current> {
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let sessions = SavedSessions::new(&folders, None).expect("a folder");
        let locked = sessions.create("b", State::default()).expect("a session");
        let (notices, _) = tokio::sync::mpsc::unbounded_channel();
        Arc::new(Current::new(locked, None, None, hooks, notices))
    }

    /// Between the two steps of opening, another tab can close the file.
    #[test]
    fn a_file_that_was_closed_at_once_is_not_remembered() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = write_lines(&folder);
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let files = with_session(&folder);
        let file = files.open(&path, None).expect("it opens");
        assert_eq!(entries(&files), 1);
        files.forget(&file);
        let current = files.current().expect("a session");
        files.remember(&current, &file, None, Origin::Named, Moved::nothing());
        assert_eq!(entries(&files), 0);
        files.close(file.id()).expect("it is open");
        // A look at the disk that was begun before finds that it has grown.
        append(&path);
        let size = file.identity().size;
        let now = SourceFile::open(&path).expect("the file");
        files.grow(&file, now, None);
        assert_eq!(file.identity().size, size);
        files.stop();
    }

    /// While a missing file is mended, another tab opens it and closes it again.
    #[test]
    fn a_file_that_has_left_the_session_is_not_mended() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = write_lines(&folder);
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let files = with_session(&folder);
        let current = files.current().expect("a session");
        let why = Failure::said(ErrorCode::NotFound, Text::data("It is gone"));
        files.add_missing(&current, &path, None, Origin::Named, why);
        let state = current.locked().state();
        let wanted = Wanted {
            file: state.files[0].clone(),
            to: None,
            is_asked: true,
        };
        let search = files.search(&current, None);
        let outcome = files.open_one(&current, &state, &wanted, &search);
        assert!(matches!(outcome, Outcome::Read(_)));
        let file = files.open(&path, None).expect("it opens");
        files.close(file.id()).expect("it is open");
        let new = files.take_in(&current, vec![(wanted, outcome)]);
        assert_eq!((new.len(), files.list().len(), entries(&files)), (0, 0, 0));
        // One that is open is not missing, whatever is said of it.
        files.open(&path, None).expect("it opens");
        let why = Failure::said(ErrorCode::ReadFailed, Text::data("There is no handle"));
        files.add_missing(&current, &path, None, Origin::Named, why);
        assert_eq!(current.open_session().missing, []);
        files.stop();
    }

    /// A document of one line that gets a second one is a file of lines.
    #[test]
    fn a_document_that_became_lines_has_changed() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.json");
        std::fs::write(&path, "{\"a\":1}\n").expect("a file");
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let files = with_session(&folder);
        let file = files.open(&path, None).expect("it opens");
        let run = file.index_folder().expect("a folder");
        let run = run.stamp().expect("the state is saved");
        drop(file);
        files.stop();
        let text = std::fs::read_to_string(&path).expect("a file");
        std::fs::write(&path, format!("{text}{text}")).expect("a file");
        let files = with_session(&folder);
        let file = files.open(&path, None).expect("it is open");
        assert_eq!(file.info().kind, FileKind::Jsonl);
        files.current().expect("a session").write();
        let folder = file.index_folder().expect("a folder");
        assert_eq!(folder.identity(), Some(file.identity()));
        assert!(!folder.believes(run, 1), "the old numbers still count");
        files.stop();
    }

    // ------------------------------------------------------------- stages

    fn stage(id: u32) -> SessionStage {
        SessionStage {
            id: StageId(id),
            parent: None,
            name: None,
            text: format!("a == {id}"),
            rest: false,
            anchor: Some(anchor()),
            fraction: 0.25 * f64::from(id),
        }
    }

    fn anchor() -> SessionAnchor {
        SessionAnchor {
            id: RecordId("8".to_owned()),
            line: 0,
            px: 0.0,
        }
    }

    /// A place with two stages, the second one on the screen.
    fn place_with_stages(file: &str, container: ContainerPath) -> SessionPlace {
        SessionPlace {
            file: file.to_owned(),
            container,
            filter: Some("b == 1".to_owned()),
            query: None,
            anchor: Some(anchor()),
            fraction: 0.5,
            stages: vec![stage(1), stage(2)],
            stage: Some(StageId(2)),
            check: None,
            search: None,
            search_in: None,
        }
    }

    #[test]
    fn a_changed_file_drops_the_records_of_stages() {
        let itself = ContainerPath(Vec::new());
        let old = place_with_stages("/data/a.jsonl", itself);
        let other = SessionPlace {
            file: "/data/b.jsonl".to_owned(),
            ..old.clone()
        };
        let moved_since = |since| {
            let mut state = State::default();
            state.view.places = vec![old.clone(), other.clone()];
            let (path, key) = ("/data/a.jsonl", FileKey("0".repeat(16)));
            move_places(&mut state, path, path, &key, &Moved::as_a_whole(since));
            state.view.places
        };
        // It has only grown.
        assert_eq!(moved_since(Since::Same), [old.clone(), other.clone()]);
        let mut expected = old.clone();
        expected.anchor = None;
        for stage in &mut expected.stages {
            stage.anchor = None;
        }
        assert_eq!(moved_since(Since::Changed), [expected, other.clone()]);
    }

    #[test]
    fn the_other_kind_takes_the_stages_out_of_the_state() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.json");
        std::fs::write(&path, "{\"a\":1}\n").expect("a file");
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let files = with_session(&folder);
        let file = files.open(&path, None).expect("it opens");
        let shown = shown_path(file.path());
        let itself = ContainerPath(Vec::new());
        let place = place_with_stages(&shown, itself.clone());
        let session = files.saved().expect("a session");
        session.change(|state| state.view.places = vec![place.clone()]);
        let place_of = || session.state().view.places[0].clone();

        // The same kind keeps them, and the hub learns of them from the state.
        files.reload(file.id(), None).expect("it is read again");
        assert_eq!(place_of().stages, place.stages);
        let known = |list: &ContainerPath| {
            let hub = files.hub();
            hub.trees.get(file.id(), list).map(<[_]>::len)
        };
        assert_eq!(known(&ContainerPath(vec![PathStep::Position(0)])), Some(0));

        let other = Some(FileKind::Jsonl);
        files.reload(file.id(), other).expect("it is read again");
        let now = place_of();
        assert_eq!((now.stages, now.stage), (Vec::new(), None));
        assert_eq!((now.file, now.container), (shown, itself.clone()));
        assert_eq!(known(&itself), Some(0));
        files.stop();
    }

    /// The new state was read already, so the reload goes on. What is not known to have
    /// stayed counts as another file.
    #[test]
    fn a_file_that_cannot_be_compared_has_changed() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = write_lines(&folder);
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let files = with_session(&folder);
        let old = files.open(&path, None).expect("it opens");
        assert_eq!(files.since(&old, &old, &path), Since::Same);
        append(&path);
        let new = files.reload(old.id(), None).expect("it is read again");
        assert_eq!(files.since(&old, &new, &path), Since::Same);
        // No system has such a name, so the question itself fails.
        let too_long = folder.path().join("a".repeat(5_000));
        let kind = bigjson_core::kind::FileKind::Jsonl;
        assert!(compare(&too_long, &old.identity(), kind).is_err());
        assert_eq!(files.since(&old, &new, &too_long), Since::Changed);
        files.stop();
    }

    /// Nothing names a list then, and at its old place there can be another one.
    #[test]
    fn lists_inside_are_not_followed_without_a_session() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&folders);
        let hooks = Hooks {
            no_watcher: true,
            ..Hooks::default()
        };
        let files = Files::new(folders, access, true, Work::new(), hooks);
        let itself = ContainerPath(Vec::new());
        let inside = ContainerPath(vec![
            PathStep::Key("0".to_owned()),
            PathStep::Key("a".to_owned()),
        ]);
        // The new text of the file, and whether its lists are the same.
        let document = "{\"a\":[1,2]}";
        for (name, old, new, stays) in [
            ("same.json", document, document.to_owned(), true),
            (
                "changed.json",
                document,
                "{\"b\":[],\"a\":[]}".to_owned(),
                false,
            ),
            (
                "grown.jsonl",
                document,
                format!("{document}\n{document}\n"),
                true,
            ),
            (
                "replaced.jsonl",
                document,
                format!("[]\n{document}\n"),
                false,
            ),
        ] {
            let path = folder.path().join(name);
            std::fs::write(&path, format!("{old}\n")).expect("a file");
            let kind = Some(if name.ends_with('l') {
                FileKind::Jsonl
            } else {
                FileKind::Json
            });
            let file = files.open(&path, kind).expect("it opens");
            let tree = vec![Stage::from(stage(1))];
            for list in [&itself, &inside] {
                files.hub().trees.put(file.id(), list, tree.clone());
            }
            if new != old {
                std::fs::write(&path, new).expect("a file");
            }
            files.reload(file.id(), None).expect("it is read again");
            let hub = files.hub();
            assert_eq!(hub.trees.get(file.id(), &itself), Some(&tree[..]), "{name}");
            let expected = if stays { &tree[..] } else { &[] };
            assert_eq!(hub.trees.get(file.id(), &inside), Some(expected), "{name}");
        }
        files.stop();
    }

    #[cfg(unix)]
    #[test]
    fn a_way_out_of_the_project_is_found() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let root = std::fs::canonicalize(folder.path()).expect("the folder");
        let project = root.join("p");
        std::fs::create_dir_all(project.join("d")).expect("a folder");
        for (to, name) in [
            ("d/a", "inside"),
            ("../p/d", "back"),
            ("../q", "out"),
            ("out", "through"),
            ("circle", "circle"),
            ("/etc", "far"),
        ] {
            std::os::unix::fs::symlink(to, project.join(name)).expect("a link");
        }
        let full = project.join("d/a");
        std::os::unix::fs::symlink(&full, project.join("full")).expect("a link");
        let leads = |path: &str| leads_out(&project, &project.join(path));
        for path in ["d/a", "inside", "full", "none", "d/none/x", "."] {
            assert!(!leads(path), "{path}");
        }
        for path in [
            "back/a",
            "out",
            "through/a",
            "circle",
            "far/passwd",
            "d/../out",
        ] {
            assert!(leads(path), "{path}");
        }
        // What was outside from the start is none of its business.
        assert!(!leads_out(&project, &root.join("q")));
    }
}
