//! Files and the open session (design spec, section 14a, "Opening a session"): each
//! file is compared with the state for which its indexes were saved, lists in a
//! document are found again by their names, and missing files are mended.
//!
//! What a session says can come from somebody else. Nothing is opened before it was
//! looked at.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::error::{Error, ErrorCode as CoreCode};
use bigjson_core::jsonl::Kept;
use bigjson_core::limits::{SESSION_FILES_MAX, SESSION_WRITE_DELAY};
use bigjson_core::path;
use bigjson_core::saved::IndexFolder;
use bigjson_core::source::{DiskState, Identity, SourceFile, compare};

use super::{File, Files, Hub, Reading, convert, lock};
use crate::browse::shown_path;
use crate::failure::Failure;
use crate::folders::canonical;
use crate::protocol::{
    ContainerPath, ErrorCode, FileKind, PathStep, RecordId, ServerEvent, SessionUpdated,
};
use crate::saved_sessions::{FileKey, FilePlace, Locked, Origin, SavedFile, State};
use crate::server::SpareHandles;
use crate::session::saved::{Current, drop_unused_names};
use crate::session::tab::Event;

/// How long the lists of changed documents are looked for, all together. Those that are
/// not found until then are left out: the user waits for the files.
const FIND_TIME_MAX: Duration = Duration::from_secs(10);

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
    fn new(key: FileKey, is_piped: bool) -> Arc<Self> {
        Arc::new(Self {
            key,
            is_piped,
            has_left: AtomicBool::new(false),
        })
    }
}

/// What binds a file to the session.
#[derive(Clone)]
pub(super) struct InSession {
    pub seat: Arc<Seat>,
    /// Where its indexes are kept. `None` when old ones there cannot be deleted.
    pub folder: Option<IndexFolder>,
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
}

impl Moved {
    fn of(&self, container: &ContainerPath) -> Option<ContainerPath> {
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
    /// Somebody else named it.
    Held(Failure),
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

    /// Takes the open files over into this session, or into none, without closing one:
    /// their indexes are kept there from now on.
    #[expect(dead_code, reason = "package e2 writes the body and calls it")]
    pub(crate) fn keep_in(&self, _session: Option<Arc<Locked>>) {
        unimplemented!("a session from open files")
    }

    /// `session.updated`, for all tabs. The caller has just told them the files.
    pub(crate) fn tell_session(&self, hub: &Hub) {
        let session = self.current().map(|current| current.open_session());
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
                    known.is_held = false;
                    known.kind = kind.or(known.kind);
                }
            });
        }
    }

    /// Opens the files of a session at the start, before anything else is opened. Blocks
    /// until all are open or missing.
    pub(crate) fn restore(&self, current: &Arc<Current>) {
        current.remove_unnamed_copies();
        if let Some(copies) = current.copies() {
            self.shared.access.allow_copies(copies.to_owned());
        }
        *lock(&self.shared.session) = Some(Arc::clone(current));
        let files = current.locked().state().files.into_iter();
        let wanted = files.map(|file| Wanted {
            file,
            to: None,
            is_asked: false,
        });
        for file in self.open_wanted(current, wanted.collect()) {
            self.start(&file);
        }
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
        let mut line: Vec<usize> = (0..wanted.len()).collect();
        // Stable, so the others keep their order.
        line.sort_by_key(|&at| {
            let place = order.get(&current.shown(&wanted[at].file));
            place.copied().unwrap_or(usize::MAX)
        });

        let too_late = self.after_a_while(current);
        let outcomes: Vec<OnceLock<Outcome>> = wanted.iter().map(|_| OnceLock::new()).collect();
        let (next, is_full) = (AtomicUsize::new(0), AtomicBool::new(false));
        let spare = SpareHandles::take(&self.shared.hooks);
        let open_next = || {
            while let Some(&at) = line.get(next.fetch_add(1, Ordering::SeqCst)) {
                let outcome = if is_full.load(Ordering::SeqCst) {
                    Outcome::Failed(no_handles())
                } else {
                    self.open_one(current, &state, &wanted[at], &too_late)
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
        std::thread::scope(|scope| {
            for _ in 1..OPENERS.min(wanted.len()) {
                // Without a further thread, this one opens all.
                let _ = std::thread::Builder::new().spawn_scoped(scope, open_next);
            }
            open_next();
        });
        too_late.cancel();
        drop(spare);
        let outcomes = outcomes.into_iter().map(OnceLock::into_inner);
        let outcomes = outcomes.map(|outcome| outcome.unwrap_or(Outcome::Stopped));
        self.take_in(current, wanted.into_iter().zip(outcomes).collect())
    }

    /// A signal that is set when looking for lists has taken too long, or when the
    /// session is let go. The caller sets it when it is done.
    fn after_a_while(&self, current: &Current) -> Cancel {
        let signal = Cancel::new();
        let (at_end, stopping) = (signal.clone(), current.stopping().clone());
        self.shared.runtime.spawn(async move {
            const STEP: Duration = Duration::from_millis(100);
            let until = tokio::time::Instant::now() + FIND_TIME_MAX;
            while tokio::time::Instant::now() < until
                && !stopping.is_cancelled()
                && !at_end.is_cancelled()
            {
                tokio::time::sleep(STEP).await;
            }
            at_end.cancel();
        });
        signal
    }

    fn open_one(
        &self,
        current: &Current,
        state: &State,
        wanted: &Wanted,
        too_late: &Cancel,
    ) -> Outcome {
        let Wanted { file, to, is_asked } = wanted;
        // Not even looked at. A path alone can make Windows log in to another computer.
        if file.is_held && !is_asked {
            return Outcome::Held(held());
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
            return Outcome::Held(Failure::new(
                ErrorCode::OutsideRoot,
                "Not opened: a link leads out of the project now",
            ));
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
            seat: Some(Seat::new(file.key.clone(), file.origin == Origin::Pipe)),
            is_anew: false,
        };
        match self.read(reading, current.stopping()) {
            Ok((file, since)) => {
                let moved = file.moved(state, since, too_late);
                Outcome::Read(Arrival { file, moved })
            }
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
        let mut held: Vec<FileKey> = Vec::new();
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
                    held.push(file.key.clone());
                    current.is_missing(&file, why, true);
                }
                Outcome::Failed(why) => {
                    // The user has allowed this file, and not another one.
                    if is_asked && to.is_none() {
                        allowed.push(file.key.clone());
                    }
                    current.is_missing(&file, why, false);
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
                file.is_held |= held.contains(&file.key);
                file.is_held &= !allowed.contains(&file.key);
            }
            tidy_names(state, current);
        });
        let opened: Vec<FileKey> = own.into_iter().cloned().collect();
        current.are_not_missing(&opened);
        let twice: Vec<FileKey> = twice.into_iter().map(|(file, _)| file.key).collect();
        if !twice.is_empty() {
            current.take_out(&twice);
        }
        current.is_due_in(SESSION_WRITE_DELAY);

        let (mut new, mut late) = (Vec::new(), Vec::new());
        let mut hub = self.hub();
        for (_, Arrival { file, .. }) in arrivals {
            // Opened by another request meanwhile, mostly with the same key.
            if let Some(open) = hub.file_at(&file.path) {
                late.extend(file.key().filter(|key| open.key().as_ref() != Some(key)));
            } else if hub.add_file(Arc::clone(&file)).is_ok() {
                self.shared.watcher.watch(&file.path);
                new.push(file);
            }
        }
        drop(hub);
        if !late.is_empty() {
            current.take_out(&late);
        }
        for file in &new {
            tracing::info!("Opened {:?}", file.path);
        }
        new
    }

    /// The seat for a file that is being opened: that of the entry at its path, or a new
    /// one. Also the kind that the session knows. `None` without a session, and when it
    /// cannot remember the file.
    pub(super) fn seat_at(
        &self,
        path: &Path,
        origin: &Origin,
    ) -> Option<(Arc<Seat>, Option<FileKind>)> {
        let current = self.current()?;
        let place = current.place_of(path);
        let files = current.locked().state().files;
        if let Some(file) = files.iter().find(|file| file.place == place) {
            let is_piped = file.origin == Origin::Pipe;
            return Some((Seat::new(file.key.clone(), is_piped), file.kind));
        }
        if path.to_str().is_none() || files.len() >= SESSION_FILES_MAX {
            return None;
        }
        let key = FileKey::random().ok()?;
        Some((Seat::new(key, *origin == Origin::Pipe), None))
    }

    /// Puts a file that was just opened into the session. The user is told when the
    /// session cannot remember it. Blocks.
    pub(super) fn remember(
        &self,
        file: &Arc<File>,
        kind: Option<FileKind>,
        origin: Origin,
        since: Since,
    ) {
        let Some(current) = self.current() else {
            return;
        };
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
            indexed: Vec::new(),
        };
        let has_left = || {
            let seat = seat.as_ref();
            seat.is_some_and(|seat| seat.has_left.load(Ordering::Acquire))
        };
        let state = current.locked().state();
        let is_known = state.files.iter().any(|known| known.key == key);
        let moved = if is_known {
            let too_late = self.after_a_while(&current);
            let moved = file.moved(&state, since, &too_late);
            too_late.cancel();
            moved
        } else {
            file.moved(&state, Since::Same, &Cancel::new())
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
                settle(state, &current, &new, &arrival);
                for known in state.files.iter_mut().filter(|known| known.key == key) {
                    known.kind = new.kind.or(known.kind);
                }
                tidy_names(state, &current);
            } else {
                state.files.push(new);
            }
        });
        current.are_not_missing(std::slice::from_ref(&key));
        let state = current.locked().state();
        if !state.files.iter().any(|known| known.key == key) {
            *lock(&file.session) = None;
        }
        current.is_due_in(SESSION_WRITE_DELAY);
        current.tell_refused(self);
    }

    /// A file of the session was read again: where its containers are now, and the kind
    /// if the user gave one. `since` is what [`read`](Self::read) said. Blocks.
    pub(crate) fn remember_again(&self, file: &File, kind: Option<FileKind>, moved: &Moved) {
        let (Some(current), Some(seat)) = (self.current(), file.seat()) else {
            return;
        };
        current.locked().change(|state| {
            let path = shown_path(&file.path);
            move_places(state, &path, &path, &seat.key, moved);
            for known in state.files.iter_mut().filter(|it| it.key == seat.key) {
                known.kind = kind.or(known.kind);
            }
            tidy_names(state, &current);
        });
        current.is_due_in(SESSION_WRITE_DELAY);
    }

    /// Takes a file out of the session, because it is being closed. Its indexes, and its
    /// copy, go when that is on the disk.
    pub(crate) fn forget(&self, file: &File) {
        if let (Some(current), Some(seat)) = (self.current(), file.seat()) {
            // First: it can still be on its way into the state.
            seat.has_left.store(true, Ordering::Release);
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
        let path = match self.shared.access.resolve(path) {
            Ok(real) => real,
            // Its links would tell what is there.
            Err(failure) if failure.code == ErrorCode::OutsideRoot => full,
            Err(_) => canonical(&full),
        };
        let place = current.place_of(&path);
        let known = current.locked().state().files;
        if let Some(file) = known.into_iter().find(|file| file.place == place) {
            current.is_missing(&file, why, false);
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
            indexed: Vec::new(),
        };
        current
            .locked()
            .change(|state| state.files.push(file.clone()));
        let state = current.locked().state();
        if !state.files.iter().any(|known| known.key == file.key) {
            return Added::NotRemembered;
        }
        current.is_missing(&file, why, false);
        Added::New
    }

    /// This file is on the screen of the next page.
    pub(crate) fn show_first(&self, current: &Current, path: &Path) {
        current
            .locked()
            .change(|state| state.view.active = Some(shown_path(path)));
    }

    /// The last of the session: what has grown is saved, the state is written, and the
    /// lock is given back. Blocks. Gives what the user has to hear of.
    pub(super) fn let_go(&self, files: &[Arc<File>]) -> Vec<Failure> {
        let Some(current) = lock(&self.shared.session).take() else {
            return Vec::new();
        };
        current.stopping().cancel();
        for file in files {
            file.save_growth();
        }
        let told = current.write();
        if let Some(copies) = current.copies() {
            self.shared.access.forget_copies(copies);
        }
        told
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

    /// Where the containers are now that the session knows. Blocks.
    pub(super) fn moved(&self, state: &State, since: Since, cancel: &Cancel) -> Moved {
        let key = self.key();
        let named = state.named.iter();
        let named = named.filter(|named| {
            since != Since::Same && self.has_names() && Some(&named.file) == key.as_ref()
        });
        let root = self.root.job().container();
        let found = named.map(|named| {
            let found = self.containers.find(root, &named.names, cancel);
            let new = match found {
                Ok(path) => Some(shown_container(path)),
                Err(error)
                    if since == Since::Changed || error.code() == CoreCode::ContainerGone =>
                {
                    None
                }
                // It may still be where it was.
                Err(_) => Some(named.container.clone()),
            };
            (named.container.clone(), new)
        });
        Moved {
            since,
            found: found.collect(),
        }
    }

    /// Saves the index of a file that has grown: while it grows, that is done only from
    /// time to time. With the same folder as before, so that the numbers of the runs in
    /// it stay.
    fn save_growth(&self) {
        if self.grown.load(Ordering::Acquire) == 0 {
            return;
        }
        if let (Some(lines), Some(folder)) = (&self.lines, self.index_folder()) {
            let identity = self.identity();
            lines.keep_in(Kept::Session { folder, identity });
        }
    }
}

/// Compares a file that was just opened with what its folder of indexes was made from.
/// Gives the source to go on with, the state from which it has grown, and the folder,
/// which is a new and empty one when nothing in it fits.
pub(super) fn match_with_folder(
    current: &Current,
    seat: &Seat,
    source: SourceFile,
    kind: bigjson_core::kind::FileKind,
    path: &Path,
    is_anew: bool,
) -> Result<(SourceFile, Option<Identity>, Option<IndexFolder>, Since), Failure> {
    let folder = current.folder_of(&seat.key);
    let known = folder.identity().filter(|_| !is_anew);
    let since = match &known {
        // The file that is open here, and not one that was compared before.
        Some(known) if known == source.identity() => {
            return Ok((source, None, Some(folder), Since::Same));
        }
        Some(known) => {
            if let DiskState::Grown(now) = compare(path, known, kind)? {
                return Ok((now, Some(known.clone()), Some(folder), Since::Same));
            }
            Since::Changed
        }
        None => Since::Unknown,
    };
    let folder = current.new_folder_of(&seat.key);
    // So that the next start can tell whether the file is the same, also when it is too
    // small for an index.
    if let Some(folder) = &folder
        && let Err(error) = folder.set_identity(source.identity())
    {
        tracing::warn!("The state of a file is not kept in its session: {error}");
    }
    Ok((source, None, folder, since))
}

/// Notes that an entry of the state is open now, and where.
fn settle(state: &mut State, current: &Current, file: &SavedFile, arrival: &Arrival) {
    let Some(entry) = state.files.iter_mut().find(|entry| entry.key == file.key) else {
        return;
    };
    let old = current.shown(entry);
    entry.place = current.place_of(&arrival.file.path);
    entry.is_held = false;
    let new = current.shown(entry);
    move_places(state, &old, &new, &file.key, &arrival.moved);
}

/// Gives the places of a file its path of now, and puts them where their containers are.
fn move_places(state: &mut State, old: &str, new: &str, key: &FileKey, moved: &Moved) {
    if state.view.active.as_deref() == Some(old) {
        state.view.active = Some(new.to_owned());
    }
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

fn shown_container(path: path::ContainerPath) -> ContainerPath {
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

fn held() -> Failure {
    Failure::new(
        ErrorCode::OutsideRoot,
        "Not opened: somebody else made this session",
    )
}

pub(crate) fn no_handles() -> Failure {
    Failure::new(
        ErrorCode::ReadFailed,
        "The system lets bigjson open no more files",
    )
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use tempfile::TempDir;

    use super::*;
    use crate::browse::Access;
    use crate::folders::Folders;
    use crate::saved_sessions::SavedSessions;
    use crate::server::testing::{Hooks, runtime};
    use crate::server::work::Work;

    const PATIENCE: Duration = Duration::from_secs(20);

    /// The open files of nobody but this test, with a session.
    fn with_session(folder: &TempDir) -> Files {
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&[], &folders).expect("no roots");
        let sessions = SavedSessions::new(&folders, None).expect("a folder");
        let locked = match sessions.find("a").expect("it can be read") {
            Some(id) => sessions.open(&id),
            None => sessions.create("a", State::default()),
        };
        let hooks = Hooks {
            no_watcher: true,
            ..Hooks::default()
        };
        let (notices, _) = tokio::sync::mpsc::unbounded_channel();
        let locked = locked.expect("a session");
        let current = Arc::new(Current::new(locked, None, &hooks, notices));
        let files = Files::new(folders, access, true, Work::new(), hooks);
        files.restore(&current);
        files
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
        let files = with_session(&folder);
        let file = files.open(&path, None).expect("it opens");
        wait_indexed(&file);
        let old = file.index_folder().expect("a folder");
        let run = old.stamp().expect("the state is saved");
        // Another content of the same size: the old folder is given up.
        std::fs::write(&path, "1234567\n\n".repeat(200_000)).expect("a file");
        let new = files.reload(file.id(), None).expect("it is read again");
        wait_indexed(&new);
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
        files.remember(&file, None, Origin::Named, Since::Same);
        assert_eq!(entries(&files), 0);
        files.close(file.id()).expect("it is open");
        // A look at the disk that was begun before finds that it has grown.
        append(&path);
        let size = file.identity().size;
        let now = SourceFile::open(&path).expect("the file");
        files.grow(&file, now);
        assert_eq!(file.identity().size, size);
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
