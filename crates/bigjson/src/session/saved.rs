//! The named session that is open (design spec, section 14a): which of its files are
//! missing, when its state is written, and what is deleted after that. Also
//! `session.save` and `session.mend`.
//!
//! The state itself is in [`Locked`]. A change is made there at once, and then
//! [`Current::is_due_in`] says how long the writing may take.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::error::Error;
use bigjson_core::limits::{MESSAGE_MAX_BYTES, MIB, SESSION_VIEW_INTERVAL, SESSION_WRITE_DELAY};
use bigjson_core::saved::IndexFolder;
use bigjson_text::{Text, files, sessions};
use tokio::sync::watch;
use tokio::time::Instant;

use super::message::bad_request;
use super::requests::Context;
use super::stages;
use super::tab::{Kind, Tab};
use crate::browse::{remove_copy, shown_path};
use crate::failure::Failure;
use crate::files::indexes::FieldFolders;
use crate::files::{File, Files, Histories, lock};
use crate::folders::{is_real_folder, name_file};
use crate::pipe::Notices;
use crate::prefs;
use crate::protocol::{
    ContainerPath, Empty, ErrorCode, FileId, Held, MendHow, MissingFile, MissingWhy, OpenFile,
    OpenSession, PrefsSet, SessionMend, SessionPlace, SessionSave, SessionStage, SessionView,
    Stage, StageId,
};
use crate::saved_sessions::{
    FileKey, FilePlace, Locked, NamedContainer, NotSaved, SavedFile, State, check_with_room,
    hold_view, length_of, search_in_with_room, search_with_room, wanted_with_room,
};
use crate::server::in_short;
use crate::server::testing::{Clock, Gate, Hooks};
use crate::server::work::Work;
use crate::stages::KnownTrees;

/// Room in a message for what stands beside the files and the session: the limits, and
/// the message itself.
const REST_MAX_BYTES: u64 = MIB;

/// The session that is open.
pub(crate) struct Current {
    locked: Arc<Locked>,
    /// The folder of sessions, when it was given with `--session-dir`.
    given: Option<PathBuf>,
    project: Option<PathBuf>,
    /// Its folder for copies. `None` when there can be none.
    copies: Option<PathBuf>,
    /// The files that are not open, and why.
    missing: Mutex<Vec<(FileKey, MissingRow)>>,
    /// Where files are open that lie elsewhere in the session: copies of which it has one
    /// of its own. As the pages know them.
    open_at: Mutex<HashMap<FileKey, String>>,
    /// The open files that were another file than the session knew when it opened them.
    changed: Mutex<HashSet<FileKey>>,
    /// The pages were not told of a change of `missing`.
    is_untold: AtomicBool,
    /// The folders of indexes. One for each file, because two that are not clones of
    /// each other know nothing of each other.
    folders: Mutex<HashMap<FileKey, IndexFolder>>,
    /// The open indexes on fields. Nobody has any before the session is open.
    fields: OnceLock<Arc<FieldFolders>>,
    /// Held while trees of stages and the state are brought together, so that no file is
    /// read again in between. Taken after `Files::in_one_step` and before the hub, never
    /// the other way round.
    trees_turn: Mutex<()>,
    /// Places for which a message to the pages had no room, by the paths that the pages know,
    /// until one names them. A page that does not name these says nothing about them.
    untold: Mutex<HashSet<(String, ContainerPath)>>,
    /// The number of the newest view.
    newest_view: Mutex<u64>,
    /// Set when the session is let go.
    stopping: Cancel,
    /// When the state has to be written.
    due: watch::Sender<Option<Duration>>,
    timer: Timer,
    /// Held while the state is written, and what is not in it any more is deleted.
    /// Whether the last writing has failed.
    writing: Mutex<bool>,
    writes: AtomicU64,
    /// What a state on the disk may still name.
    doomed: Mutex<Vec<Doomed>>,
    /// Files whose places are newer than the state on the disk.
    unkept: Mutex<HashMap<FileKey, Weak<File>>>,
    written_gate: Option<Gate>,
    disk_gate: Option<Gate>,
    no_deleting: bool,
    has_started: AtomicBool,
    notices: Notices,
    #[cfg(test)]
    held: AtMoves,
}

/// What a test sees of a save and a reload that meet.
#[cfg(test)]
#[derive(Default)]
struct AtMoves {
    gates: Mutex<Gates>,
    /// How often somebody had to wait for [`Current::trees_turn`].
    waits: std::sync::atomic::AtomicUsize,
}

/// Where a test holds a save or a reload.
#[cfg(test)]
#[derive(Clone, Default)]
pub(crate) struct Gates {
    /// A `session.save` has seen the files and their trees, and goes on to the names of the
    /// lists only when this gate is open.
    pub save: Option<Gate>,
    /// The hub has the new places of a file that was read again, and the state does not get
    /// them before this gate is open.
    pub reload: Option<Gate>,
}

/// What a file that was taken out of the session leaves behind.
struct Doomed {
    key: FileKey,
    /// Its name in the folder of copies.
    copy: Option<String>,
}

/// The time since the session was opened.
#[derive(Clone)]
struct Timer {
    begun: Instant,
    hook: Option<Clock>,
}

impl Timer {
    fn now(&self) -> Duration {
        match &self.hook {
            Some(clock) => clock.now(),
            None => self.begun.elapsed(),
        }
    }

    async fn until(&self, time: Duration) {
        match &self.hook {
            Some(clock) => clock.until(time).await,
            None => tokio::time::sleep_until(self.begun + time).await,
        }
    }
}

impl Current {
    /// `given` is the folder of `--session-dir`, canonical, and `project` the folder
    /// around it, when it is one.
    pub fn new(
        locked: Locked,
        given: Option<PathBuf>,
        project: Option<PathBuf>,
        hooks: &Hooks,
        notices: Notices,
    ) -> Self {
        let copies = locked.copies().inspect_err(|failure| {
            tracing::warn!("There is no place for copies: {failure}");
        });
        Self {
            locked: Arc::new(locked),
            given,
            project,
            copies: copies.ok(),
            missing: Mutex::default(),
            open_at: Mutex::default(),
            changed: Mutex::default(),
            is_untold: AtomicBool::new(false),
            folders: Mutex::default(),
            fields: OnceLock::new(),
            trees_turn: Mutex::default(),
            untold: Mutex::default(),
            newest_view: Mutex::new(0),
            stopping: Cancel::new(),
            due: watch::Sender::new(None),
            timer: Timer {
                begun: Instant::now(),
                hook: hooks.clock.clone(),
            },
            writing: Mutex::new(false),
            writes: AtomicU64::new(0),
            doomed: Mutex::default(),
            unkept: Mutex::default(),
            disk_gate: hooks.disk_gate.clone(),
            written_gate: hooks.written_gate.clone(),
            no_deleting: hooks.no_deleting,
            has_started: AtomicBool::new(false),
            notices,
            #[cfg(test)]
            held: AtMoves::default(),
        }
    }

    pub fn locked(&self) -> &Arc<Locked> {
        &self.locked
    }

    /// Set when the session is let go.
    pub fn stopping(&self) -> &Cancel {
        &self.stopping
    }

    pub fn copies(&self) -> Option<&Path> {
        self.copies.as_deref()
    }

    /// The folder around the one of `--session-dir`, when it is a project.
    pub fn project(&self) -> Option<&Path> {
        self.project.as_deref()
    }

    /// The places of this file are in the state now. As soon as that is on the disk, the
    /// file's own state and its indexes are kept.
    pub fn is_to_be_kept(&self, file: &Arc<File>) {
        if let Some(key) = file.key() {
            lock(&self.unkept).insert(key, Arc::downgrade(file));
        }
    }

    /// Says something in the terminal.
    pub fn say(&self, text: Text) {
        // Nobody listens when the program ends.
        let _ = self.notices.send(text);
    }

    // --------------------------------------------------------------- its files

    /// Where the indexes of a file lie. Always the same folder for a file.
    pub fn folder_of(&self, key: &FileKey) -> IndexFolder {
        let mut folders = lock(&self.folders);
        let folder = folders.entry(key.clone());
        folder
            .or_insert_with(|| self.locked.indexes_of(key))
            .clone()
    }

    /// Whether the indexes of a file may still be used: it is in the state, is being
    /// opened, or was closed a moment ago.
    pub fn needs_folder(&self, key: &FileKey) -> bool {
        lock(&self.folders).contains_key(key)
            || self
                .locked
                .state()
                .files
                .iter()
                .any(|file| file.key == *key)
    }

    /// Drops the indexes of a file, and gives its folder anew. `None` when they cannot
    /// be deleted: then nothing is kept for this file, because what is left there is
    /// about another state of it.
    pub fn new_folder_of(&self, key: &FileKey) -> Option<IndexFolder> {
        let old = self.folder_of(key);
        let new = self.clear(&old).inspect_err(|error| {
            tracing::warn!("Old indexes cannot be deleted: {error}");
        });
        let new = new.ok()?;
        lock(&self.folders).insert(key.clone(), new.clone());
        Some(new)
    }

    /// Drops all indexes in a folder of this session.
    fn clear(&self, folder: &IndexFolder) -> Result<IndexFolder, Error> {
        match self.fields.get() {
            Some(fields) => fields.clear(folder),
            // After an error, the next call goes on with what is left.
            None => folder.clear().or_else(|_| folder.clear()),
        }
    }

    /// Deletes the indexes on fields of a file when the session names none of them. Blocks.
    pub fn delete_unnamed_indexes(&self, key: &FileKey, folder: &IndexFolder) {
        let state = self.locked.state();
        let known = state.files.iter().find(|file| file.key == *key);
        if let (Some(file), Some(fields)) = (known, self.fields.get())
            && file.indexed.is_empty()
        {
            fields.delete_unnamed(folder);
        }
    }

    /// Who has indexes on fields open, and gives back their room.
    pub fn knows_fields(&self, fields: &Arc<FieldFolders>) {
        let _ = self.fields.set(Arc::clone(fields));
    }

    /// The folder with the indexes of all files.
    pub fn indexes(&self) -> PathBuf {
        // That of a file has the key as its name.
        let all = self.locked.indexes_of(&FileKey(String::new()));
        all.path().components().collect()
    }

    /// The path of a file of the state. A copy lies nowhere when there is no folder for
    /// copies.
    pub fn path_of(&self, place: &FilePlace) -> PathBuf {
        match place {
            FilePlace::Path(path) => path.clone(),
            FilePlace::Copy(name) => match &self.copies {
                Some(copies) => copies.join(name),
                None => name.into(),
            },
        }
    }

    /// How the state names a file at a canonical path.
    pub fn place_of(&self, path: &Path) -> FilePlace {
        let name = path.file_name().and_then(|name| name.to_str());
        match name {
            Some(name) if self.copies.is_some() && path.parent() == self.copies() => {
                FilePlace::Copy(name.to_owned())
            }
            _ => FilePlace::Path(path.to_owned()),
        }
    }

    /// The name of a file for the user. That of a copy is in its name file.
    pub fn name_of(&self, place: &FilePlace) -> String {
        let path = self.path_of(place);
        let dropped_as = match place {
            FilePlace::Path(_) => None,
            FilePlace::Copy(_) => name_beside(&path),
        };
        dropped_as.unwrap_or_else(|| {
            let name = path.file_name().unwrap_or(path.as_os_str());
            name.to_string_lossy().into_owned()
        })
    }

    /// Says that a file is not open, and why. A new reason takes the place of the old
    /// one.
    pub fn is_missing(&self, file: &SavedFile, why: Failure) {
        self.is_not_open(file, MissingWhy::Failed(why.code()), why.text().clone());
    }

    /// The same for one that waits for a word of the user.
    pub fn is_held(&self, file: &SavedFile, why: Held) {
        let message = match why {
            Held::Held => &files::MADE_BY_ANOTHER,
            Held::Link => &files::LINK_LEADS_OUT,
        };
        self.is_not_open(file, MissingWhy::Held(why), message.clone());
    }

    fn is_not_open(&self, file: &SavedFile, why: MissingWhy, message: Text) {
        let row = MissingRow {
            path: shown_path(&self.path_of(&file.place)),
            name: self.name_of(&file.place),
            why,
            message,
        };
        let mut missing = lock(&self.missing);
        match missing.iter_mut().find(|(key, _)| *key == file.key) {
            Some(old) => old.1 = row,
            None => missing.push((file.key.clone(), row)),
        }
        self.is_untold.store(true, Ordering::Release);
    }

    /// The files that are not open, and why.
    pub fn rows(&self) -> Vec<(FileKey, MissingRow)> {
        lock(&self.missing).clone()
    }

    /// A file that was missing in the session before is missing in this one, too.
    pub fn is_missing_as(&self, key: FileKey, row: MissingRow) {
        lock(&self.missing).push((key, row));
    }

    /// The copy at `path` is open, and the session has one of its own.
    pub fn is_open_at(&self, key: &FileKey, path: &Path) {
        lock(&self.open_at).insert(key.clone(), shown_path(path));
    }

    /// The reasons, but for the files that wait for a word of the user.
    pub fn why_missing(&self) -> Vec<Failure> {
        let missing = lock(&self.missing);
        let failed = missing.iter().filter_map(|(_, row)| match row.why {
            MissingWhy::Failed(code) => Some(Failure::said(code, row.message.clone())),
            MissingWhy::Held(_) => None,
        });
        failed.collect()
    }

    /// The files are open now, or out of the session.
    pub fn are_not_missing(&self, keys: &[FileKey]) {
        let mut missing = lock(&self.missing);
        let before = missing.len();
        missing.retain(|(key, _)| !keys.contains(key));
        if missing.len() < before {
            self.is_untold.store(true, Ordering::Release);
        }
    }

    /// The missing files with these paths.
    ///
    /// # Errors
    ///
    /// `not_found`: one of them is not the path of a missing file.
    fn missing_at(&self, paths: &[String]) -> Result<Vec<FileKey>, Failure> {
        let missing = lock(&self.missing);
        let mut keys: HashMap<&str, Vec<&FileKey>> = HashMap::new();
        for (key, row) in &*missing {
            keys.entry(&row.path).or_default().push(key);
        }
        let mut seen = HashSet::new();
        let mut found = Vec::new();
        for path in paths {
            let Some(keys) = keys.get(path.as_str()) else {
                return Err(Failure::said(
                    ErrorCode::NotFound,
                    sessions::NOT_MISSING.clone(),
                ));
            };
            if seen.insert(path) {
                found.extend(keys.iter().copied().cloned());
            }
        }
        Ok(found)
    }

    /// Takes files out of the state. Their indexes and copies are deleted when that is
    /// on the disk.
    pub fn take_out(&self, keys: &[FileKey]) {
        let mut taken = Vec::new();
        self.locked.change(|state| {
            let gone = state.files.extract_if(.., |file| keys.contains(&file.key));
            taken = gone.collect();
            // Two entries can have one path, in a state that somebody else wrote.
            let stays: HashSet<String> = state.files.iter().map(|file| self.shown(file)).collect();
            let gone = |path: &str| {
                let is_of = |file: &SavedFile| self.shown(file) == path;
                !stays.contains(path) && taken.iter().any(is_of)
            };
            let view = &mut state.view;
            view.places.retain(|place| !gone(&place.file));
            view.active = view.active.take().filter(|active| !gone(active));
            view.chosen.retain(|file| !gone(file));
            state.named.retain(|named| !keys.contains(&named.file));
        });
        let doomed = taken.into_iter().map(|file| Doomed {
            key: file.key,
            copy: match file.place {
                FilePlace::Copy(name) => Some(name),
                FilePlace::Path(_) => None,
            },
        });
        lock(&self.doomed).extend(doomed);
        lock(&self.open_at).retain(|key, _| !keys.contains(key));
        lock(&self.changed).retain(|key| !keys.contains(key));
        self.are_not_missing(keys);
        self.is_due_in(SESSION_WRITE_DELAY);
    }

    /// A file is another one than the session knew, so the places in it can differ.
    pub fn has_changed(&self, key: &FileKey) {
        lock(&self.changed).insert(key.clone());
    }

    /// The user has read the file again, and knows it. It is open where the session has
    /// it.
    pub fn is_read_again(&self, key: &FileKey) {
        lock(&self.open_at).remove(key);
        lock(&self.changed).remove(key);
    }

    /// The path of a file in the session, as the state in memory has it.
    pub fn shown(&self, file: &SavedFile) -> String {
        shown_path(&self.path_of(&file.place))
    }

    /// Deletes the files in the folder of copies that the state does not name: input
    /// that never opened, and what a crash has left. To be called before a new copy is
    /// begun.
    pub fn remove_unnamed_copies(&self) {
        let Some(copies) = self
            .copies
            .as_deref()
            .filter(|copies| is_real_folder(copies))
        else {
            return;
        };
        let mut named = HashSet::new();
        for file in self.locked.state().files {
            if let FilePlace::Copy(name) = file.place {
                named.insert(name_file(Path::new(&name)).into_os_string());
                named.insert(name.into());
            }
        }
        for entry in fs::read_dir(copies).into_iter().flatten().flatten() {
            // The entry itself: a link is deleted, and not followed.
            let is_file = entry.file_type().is_ok_and(|kind| !kind.is_dir());
            if is_file
                && !named.contains(&entry.file_name())
                && let Err(error) = fs::remove_file(entry.path())
            {
                tracing::warn!("A copy that nobody names cannot be deleted: {error}");
            }
        }
    }

    // ------------------------------------------------------------ for the pages

    /// The session for the pages: with these files it has room in one message. The state can
    /// have more. What is left out here stays there and in the hub: see [`hold_view`].
    pub fn session_to_send(&self, files: &[OpenFile]) -> OpenSession {
        let mut session = self.open_session();
        let mut view = std::mem::take(&mut session.view);
        let beside = length_of(&files) + length_of(&session);
        let room = usize::try_from(MESSAGE_MAX_BYTES - REST_MAX_BYTES).unwrap_or(usize::MAX);
        let gone = hold_view(&mut view, room.saturating_sub(beside));
        if !gone.is_empty() {
            lock(&self.untold).extend(gone);
        }
        session.view = view;
        session
    }

    /// The newest state, also when it is not written yet. It can be larger than a message.
    pub fn open_session(&self) -> OpenSession {
        let state = self.locked.state();
        let order: HashMap<&FileKey, usize> = state
            .files
            .iter()
            .enumerate()
            .map(|(at, file)| (&file.key, at))
            .collect();
        let mut missing = lock(&self.missing).clone();
        missing.sort_by_key(|(key, _)| order.get(key).copied());
        let open_at = lock(&self.open_at).clone();
        let opened_as = |file: &SavedFile| {
            let elsewhere = open_at.get(&file.key).cloned();
            elsewhere.unwrap_or_else(|| self.shown(file))
        };
        let changed = {
            let changed = lock(&self.changed);
            let files = state.files.iter();
            let files = files.filter(|file| changed.contains(&file.key));
            files.map(opened_as).collect()
        };
        let mut view = state.view.clone();
        if !open_at.is_empty() {
            let files = state.files.iter();
            rename(
                &mut view,
                &files
                    .map(|file| (self.shown(file), opened_as(file)))
                    .collect(),
            );
        }
        OpenSession {
            id: self.locked.id().clone(),
            name: state.name.clone(),
            folder: self.given.as_deref().map(shown_path),
            view,
            missing: missing.into_iter().map(|(_, row)| row.into()).collect(),
            changed,
        }
    }

    /// Whether the pages have to hear of a change of the missing files. Asked once for
    /// each.
    pub fn is_untold(&self) -> bool {
        self.is_untold.swap(false, Ordering::AcqRel)
    }

    /// Both of one moment.
    pub fn histories(&self) -> Histories {
        let state = self.locked.state();
        Histories {
            filters: state.history,
            queries: state.queries,
        }
    }

    /// Does a `prefs.set` that is about a history. Gives any other one back.
    ///
    /// # Errors
    ///
    /// `filter` and `query`, as [`Store::set`](crate::prefs::Store::set).
    pub fn change_history(&self, change: PrefsSet) -> Result<Option<PrefsSet>, Failure> {
        let mut result = Ok(None);
        self.locked.change(|state| {
            result = prefs::change_history(&mut state.history, &mut state.queries, change);
        });
        if matches!(result, Ok(None)) {
            self.is_due_in(SESSION_WRITE_DELAY);
        }
        result
    }

    /// What a page shows. `open` are the paths of the open files, and `names` the names
    /// that lead to the containers. An older view than the last one is of no use.
    ///
    /// The page never names a file that is missing, and it can have missed that one was
    /// opened. So the places of a file that it does not name stay.
    fn show(
        &self,
        number: u64,
        mut view: SessionView,
        mut open: HashSet<String>,
        mut known: KnownTrees,
        names: Vec<NamedContainer>,
    ) {
        let open_at = lock(&self.open_at).clone();
        let mut elsewhere = HashMap::new();
        if !open_at.is_empty() {
            let files = self.locked.state().files;
            let paths = files
                .iter()
                .filter_map(|file| Some((open_at.get(&file.key)?.clone(), self.shown(file))));
            elsewhere = paths.collect();
            rename(&mut view, &elsewhere);
            known.rename(&elsewhere);
            open.extend(elsewhere.values().cloned());
        }
        let mut newest = lock(&self.newest_view);
        if number <= *newest {
            return;
        }
        *newest = number;
        let mut untold = lock(&self.untold);
        let mut has_other_trees = false;
        self.locked.change(|state| {
            let files: HashMap<String, FileKey> = state
                .files
                .iter()
                .map(|file| (self.shown(file), file.key.clone()))
                .collect();
            // One can have been closed since `open` was made.
            let is_known = |path: &str| open.contains(path) && files.contains_key(path);
            let mut places: Vec<SessionPlace> = view.places;
            places.retain(|place| is_known(&place.file));
            let shown: HashSet<String> = places.iter().map(|place| place.file.clone()).collect();
            let named = places.iter();
            let named = named.map(|it| (it.file.clone(), it.container.clone()));
            let named: HashSet<_> = named.collect();
            // By the paths of the state.
            let list_of = |(file, list): &(String, ContainerPath)| {
                (elsewhere.get(file).unwrap_or(file).clone(), list.clone())
            };
            untold.retain(|list| !named.contains(&list_of(list)));
            let untold: HashSet<_> = untold.iter().map(list_of).collect();
            // A tab does not name a list that only another tab has shown, and a tree is
            // work of the user. Whether there still is one, the hub knows best.
            let old = std::mem::take(&mut state.view.places);
            let trees = trees_in(&old);
            keep_anchors(&mut places, &old);
            let old = old.into_iter().map(|mut place| {
                known.put_into(&mut place);
                place
            });
            places.extend(old.filter(|place| {
                let list = || (place.file.clone(), place.container.clone());
                let stays = || !place.stages.is_empty() || untold.contains(&list());
                !shown.contains(&place.file) || (stays() && !named.contains(&list()))
            }));
            // One that the session does not have, or that is closed by now, gets none.
            known.add_missing(&mut places);
            places.retain(|place| files.contains_key(&place.file));
            has_other_trees = trees_in(&places) != trees;
            state.view.places = places;
            let is_missing = |path: &str| files.contains_key(path) && !open.contains(path);
            let old = state.view.active.take();
            let new = view.active.filter(|active| is_known(active));
            state.view.active = new.or(old.filter(|active| is_missing(active)));
            let mut seen = HashSet::new();
            (view.chosen).retain(|file| is_known(file) && seen.insert(file.clone()));
            state.view.chosen = view.chosen;
            state.view.wanted = view.wanted;
            for name in names {
                let is_there = |other: &NamedContainer| {
                    other.file == name.file && other.container == name.container
                };
                if !state.named.iter().any(is_there) {
                    state.named.push(name);
                }
            }
            drop_unused_names(state, &files);
        });
        drop(untold);
        drop(newest);
        // A stage is work of the user, and comes back from nowhere else.
        self.is_due_in(if has_other_trees {
            SESSION_WRITE_DELAY
        } else {
            SESSION_VIEW_INTERVAL
        });
    }

    // ------------------------------------------------------------- the writing

    /// The state was changed, and has to be on the disk after this time.
    pub fn is_due_in(&self, time: Duration) {
        let at = self.timer.now() + time;
        self.due.send_if_modified(|due| {
            let is_sooner = due.is_none_or(|due| at < due);
            if is_sooner {
                *due = Some(at);
            }
            is_sooner
        });
    }

    /// Writes the state if it was changed, and then deletes what it does not name any
    /// more. Blocks. Gives what the user has to hear of: each file that has no room,
    /// and that the state cannot be written, once until it can be again.
    pub fn write(&self) -> Vec<Failure> {
        let (mut told, failure) = self.write_now();
        told.extend(
            failure
                .filter(|(_, is_new)| *is_new)
                .map(|(it, _)| it.into()),
        );
        told
    }

    /// [`write`](Self::write) before the user leaves the session, who is asked when it
    /// fails.
    ///
    /// # Errors
    ///
    /// Also when that was told before. It counts as told.
    pub fn write_to_leave(&self, files: &Files) -> Result<(), NotSaved> {
        let (told, failure) = self.write_now();
        self.tell(files, &told);
        failure.map_or(Ok(()), |(failure, _)| Err(failure))
    }

    /// As long as this is held, no file of the session is read again, and nobody takes trees
    /// of stages from the state or puts some there. The caller does not hold the hub, and
    /// does not call `Files::in_one_step` as long as it holds this.
    pub fn trees_turn(&self) -> impl Drop + '_ {
        #[cfg(test)]
        if self.trees_turn.try_lock().is_err() {
            self.held.waits.fetch_add(1, Ordering::SeqCst);
        }
        lock(&self.trees_turn)
    }

    /// Between the hub and the state, while a file is read again.
    #[cfg(test)]
    pub fn has_moved_in_the_hub(&self) {
        let gate = lock(&self.held.gates).reload.clone();
        if let Some(gate) = gate {
            gate.wait(&Cancel::new());
        }
    }

    /// Between the two looks of a save at the hub.
    #[cfg(test)]
    fn has_seen_the_hub(&self) {
        let gate = lock(&self.held.gates).save.clone();
        if let Some(gate) = gate {
            gate.wait(&Cancel::new());
        }
    }

    /// From now on, saves and reloads wait at these.
    #[cfg(test)]
    pub fn hold_at(&self, gates: Gates) {
        *lock(&self.held.gates) = gates;
    }

    /// How often somebody had to wait for [`trees_turn`](Self::trees_turn).
    #[cfg(test)]
    pub fn waits(&self) -> usize {
        self.held.waits.load(Ordering::SeqCst)
    }

    /// The trees that the state has for a file, as the pages know its path.
    pub fn trees_of(&self, path: &str) -> Vec<(ContainerPath, Vec<Stage>)> {
        let places = self.open_session().view.places.into_iter();
        let places = places.filter(|place| place.file == path && !place.stages.is_empty());
        places
            .map(|place| {
                (
                    place.container,
                    place.stages.into_iter().map(Stage::from).collect(),
                )
            })
            .collect()
    }

    /// As long as this is held, nothing is written, and no file is put where the state
    /// that was written last has it.
    pub fn no_writing(&self) -> impl Drop + '_ {
        lock(&self.writing)
    }

    #[cfg(test)]
    pub fn may_write(&self) -> bool {
        self.writing.try_lock().is_ok()
    }

    /// What the user has to hear of, and why the state cannot be written, with whether
    /// that is new.
    fn write_now(&self) -> (Vec<Failure>, Option<(NotSaved, bool)>) {
        let mut has_failed = lock(&self.writing);
        // Before the writing: a change that comes from here on is due anew.
        self.due.send_replace(None);
        // Everything in it was taken out of the state before this.
        let doomed = std::mem::take(&mut *lock(&self.doomed));
        let unkept = std::mem::take(&mut *lock(&self.unkept));
        if let Some(gate) = &self.disk_gate {
            gate.wait(&Cancel::new());
        }
        let written = self.locked.write();
        let told = self.locked.refused();
        let failure = match written {
            Ok(()) => {
                *has_failed = false;
                for file in unkept.values().filter_map(Weak::upgrade) {
                    file.keep_from_now();
                }
                if let Some(gate) = &self.written_gate {
                    gate.wait(&self.stopping);
                }
                if !self.no_deleting {
                    self.delete(&doomed);
                }
                None
            }
            Err(failure) => {
                lock(&self.doomed).extend(doomed);
                let mut later = lock(&self.unkept);
                for (key, file) in unkept {
                    // One that was read again since then counts.
                    later.entry(key).or_insert(file);
                }
                drop(later);
                Some((failure, !std::mem::replace(&mut *has_failed, true)))
            }
        };
        self.writes.fetch_add(1, Ordering::Release);
        (told, failure)
    }

    /// How often [`write`](Self::write) has ended.
    pub fn writes(&self) -> u64 {
        self.writes.load(Ordering::Acquire)
    }

    fn delete(&self, doomed: &[Doomed]) {
        for Doomed { key, .. } in doomed {
            let folder = self.folder_of(key);
            lock(&self.folders).remove(key);
            // Whoever still builds an index there writes nothing any more.
            if let Err(error) = self.clear(&folder) {
                tracing::warn!("Old indexes cannot be deleted: {error}");
            }
            // One in which somebody else has put something stays.
            let _ = fs::remove_dir(folder.path());
        }
        let copies: Vec<_> = doomed.iter().filter_map(|it| it.copy.as_ref()).collect();
        if copies.is_empty() {
            return;
        }
        // The user can have opened it again.
        let state = self.locked.state();
        for copy in copies {
            let place = FilePlace::Copy(copy.clone());
            if !state.files.iter().any(|file| file.place == place) {
                remove_copy(&self.path_of(&place));
            }
        }
    }

    /// Tells the user of the files that the state has left out just now. At the start
    /// they wait for the first [`write`](Self::write), to be told with the others.
    pub fn tell_refused(&self, files: &Files) {
        if self.has_started.load(Ordering::Acquire) {
            self.tell(files, &self.locked.refused());
        }
    }

    /// The session was opened from the page, and its files are open or missing. Tells
    /// the user what they cannot see there.
    pub fn begins(&self, files: &Files) {
        self.has_started();
        self.tell_refused(files);
        if !self.locked.has_lock() {
            self.say(no_locks(&self.locked.state().name));
        }
        // That it was used, and what has moved in its files.
        self.is_due_in(SESSION_WRITE_DELAY);
    }

    /// The start is over: the user has heard of everything up to now.
    pub fn has_started(&self) {
        self.has_started.store(true, Ordering::Release);
    }

    /// Tells the user what came up later, on the page and in the terminal.
    pub fn tell(&self, files: &Files, failures: &[Failure]) {
        for failure in failures {
            self.say(failure.text().clone());
        }
        for failure in in_short(failures, false) {
            files.report(failure);
        }
    }

    /// Ends with the session.
    pub async fn write_when_due(files: Files, current: Weak<Self>) {
        let (mut due, timer) = match current.upgrade() {
            Some(current) => (current.due.subscribe(), current.timer.clone()),
            None => return,
        };
        // It must not keep the open files alive.
        let files = files.downgrade();
        loop {
            let at = *due.borrow_and_update();
            let is_over = match at {
                None => {
                    if due.changed().await.is_err() {
                        return;
                    }
                    false
                }
                Some(at) => tokio::select! {
                    changed = due.changed() => {
                        if changed.is_err() {
                            return;
                        }
                        false
                    }
                    () = timer.until(at) => true,
                },
            };
            if !is_over {
                continue;
            }
            let (Some(current), Some(files)) = (current.upgrade(), files.upgrade()) else {
                return;
            };
            let work = files.work().clone();
            let write = move || {
                let told = current.write();
                current.tell(&files, &told);
            };
            // A panic is told by the thread itself.
            let _ = work.run(&work.prefs, write).await;
        }
    }
}

/// The trees of stages in these places, without where each stage was left, as hashes: a tree
/// can have 1 MiB.
fn trees_in(places: &[SessionPlace]) -> HashMap<(String, ContainerPath), u64> {
    let places = places.iter().filter(|place| !place.stages.is_empty());
    let trees = places.map(|place| {
        let mut hasher = DefaultHasher::new();
        for stage in &place.stages {
            let SessionStage {
                id,
                parent,
                name,
                text,
                rest,
                ..
            } = stage;
            (id, parent, name, text, rest).hash(&mut hasher);
        }
        let list = (place.file.clone(), place.container.clone());
        (list, hasher.finish())
    });
    trees.collect()
}

/// A page says of a stage that it has never shown that it is at the start. It may not have
/// been told where the stage was left: then that stays.
fn keep_anchors(places: &mut [SessionPlace], before: &[SessionPlace]) {
    let mut known: HashMap<(&str, &ContainerPath), &[SessionStage]> = HashMap::new();
    for place in before {
        known.insert((&place.file, &place.container), &place.stages);
    }
    for place in places {
        let Some(before) = known.get(&(&*place.file, &place.container)) else {
            continue;
        };
        let left: HashMap<StageId, &SessionStage> =
            before.iter().map(|stage| (stage.id, stage)).collect();
        let stages = place.stages.iter_mut();
        for stage in stages.filter(|stage| stage.anchor.is_none() && stage.fraction <= 0.0) {
            if let Some(left) = left.get(&stage.id) {
                stage.anchor.clone_from(&left.anchor);
                stage.fraction = left.fraction;
            }
        }
    }
}

/// Gives the files in a view the names that stand for theirs.
fn rename(view: &mut SessionView, names: &HashMap<String, String>) {
    let places = view.places.iter_mut().map(|place| &mut place.file);
    let named = view.active.iter_mut().chain(&mut view.chosen);
    for path in named.chain(places) {
        if let Some(name) = names.get(path) {
            path.clone_from(name);
        }
    }
}

/// Drops the names of containers that are neither in the view nor indexed.
pub(crate) fn drop_unused_names(state: &mut State, files: &HashMap<String, FileKey>) {
    let mut used = HashSet::new();
    for place in &state.view.places {
        if let Some(key) = files.get(&place.file) {
            used.insert((key, &place.container));
        }
    }
    for file in &state.files {
        let indexed = file.indexed.iter();
        used.extend(indexed.map(|indexed| (&file.key, &indexed.container)));
    }
    let is_used = |named: &NamedContainer| used.contains(&(&named.file, &named.container));
    state.named.retain(is_used);
}

/// The text of the name file of a copy. Somebody else can have written it, so it is
/// read only up to a limit, and without control characters.
pub(crate) fn name_beside(copy: &Path) -> Option<String> {
    use std::io::Read;
    /// bigjson writes at most 255 bytes.
    const MAX_BYTES: u64 = 1_024;
    let path = name_file(copy);
    let is_file = fs::symlink_metadata(&path).is_ok_and(|facts| facts.is_file());
    let mut bytes = Vec::new();
    let file = is_file.then(|| fs::File::open(&path).ok()).flatten()?;
    file.take(MAX_BYTES).read_to_end(&mut bytes).ok()?;
    let name = String::from_utf8_lossy(&bytes);
    let name: String = name.chars().filter(|letter| !letter.is_control()).collect();
    (!name.is_empty()).then_some(name)
}

/// A file of the session that is not open.
#[derive(Clone)]
pub struct MissingRow {
    pub path: String,
    pub name: String,
    pub why: MissingWhy,
    pub message: Text,
}

impl From<MissingRow> for MissingFile {
    fn from(row: MissingRow) -> Self {
        Self {
            path: row.path,
            name: row.name,
            why: row.why,
            message: row.message.into(),
        }
    }
}

/// For the terminal: nothing keeps another bigjson away from the session.
pub(crate) fn no_locks(name: &str) -> Text {
    sessions::no_locks(name)
}

pub(crate) fn no_session() -> Failure {
    Failure::said(ErrorCode::NoSession, sessions::NONE_OPEN.clone())
}

fn ids_of(open: &HashMap<String, Arc<File>>) -> HashMap<String, FileId> {
    let open = open.iter();
    open.map(|(path, file)| (path.clone(), file.id())).collect()
}

/// `session.save`.
pub(super) async fn save(context: &Context, request: SessionSave) -> Result<(), Failure> {
    let asked = Asked {
        files: &context.app.files,
        work: &context.app.work,
        tab: &context.tab,
        cancel: &context.call.cancel,
        number: context.number,
    };
    keep_view(asked, request).await?;
    context.answer(&Empty {});
    Ok(())
}

/// What a `session.save` needs beside its message.
pub(super) struct Asked<'a> {
    pub files: &'a Files,
    pub work: &'a Work,
    pub tab: &'a Tab,
    pub cancel: &'a Cancel,
    /// Which view is the newest: two tasks can end in another order than they were begun
    /// in.
    pub number: u64,
}

/// Puts what a page shows into the state, with the trees of the hub.
///
/// # Errors
///
/// `no_session`.
pub(super) async fn keep_view(asked: Asked<'_>, request: SessionSave) -> Result<(), Failure> {
    let files = asked.files;
    let current = files.current().ok_or_else(no_session)?;
    if request
        .session
        .is_some_and(|session| session != *current.locked().id())
    {
        // The tab has not heard yet that another session is open.
        return Ok(());
    }
    let mut view = request.view;
    for place in &mut view.places {
        // No export takes one that is too long. It can come from a state that another program
        // wrote, and the page would send it with everything that it shows from then on.
        let query = place.query.take();
        place.query = query.filter(|query| prefs::check_query_length(query).is_ok());
        place.check = check_with_room(place.check.take());
        place.search = search_with_room(place.search.take());
        place.search_in = search_in_with_room(place.search_in.take(), place.search.as_deref());
    }
    view.wanted = wanted_with_room(view.wanted.take());
    let open: HashMap<String, Arc<File>> = {
        let hub = files.hub();
        let open = hub.files().iter();
        open.map(|file| (shown_path(file.path()), Arc::clone(file)))
            .collect()
    };
    stages::before_save(files, asked.work, asked.cancel, &open, &view).await;
    // Only for the names: the trees are looked at again below.
    let trees = files.hub().trees.fill(&mut view, &ids_of(&open));
    let lists: Vec<_> = trees.lists().cloned().collect();
    #[cfg(test)]
    current.has_seen_the_hub();
    // Those that are known need not be looked for.
    let wanted: Vec<(Arc<File>, ContainerPath)> = {
        let known = current.locked.state().named;
        let places = view.places.iter();
        let places = places.map(|place| (place.file.clone(), place.container.clone()));
        let all: HashSet<_> = places.chain(lists).collect();
        let inside = all.into_iter().filter(|(_, list)| !list.0.is_empty());
        inside
            .filter_map(|(file, list)| Some((Arc::clone(open.get(&file)?), list)))
            .filter(|(file, list)| {
                let key = file.key();
                let is_known = |named: &NamedContainer| {
                    Some(&named.file) == key.as_ref() && named.container == *list
                };
                file.has_names() && !known.iter().any(is_known)
            })
            .collect()
    };
    let names = if wanted.is_empty() {
        Vec::new()
    } else {
        let _turn = asked.tab.turn(Kind::Record).await;
        let work = asked.work;
        let cancel = asked.cancel.clone();
        let names = move || -> Vec<NamedContainer> {
            let named = wanted.into_iter().filter_map(|(file, container)| {
                Some(NamedContainer {
                    names: file.names_of(&container, &cancel)?,
                    file: file.key()?,
                    container,
                })
            });
            named.collect()
        };
        // Without them, the view is kept all the same.
        work.run(&work.records, names).await.unwrap_or_default()
    };
    // The names can have taken long, and a file can have been read again meanwhile.
    let _turn = current.trees_turn();
    let (open, trees) = {
        let hub = files.hub();
        // One that was closed meanwhile, and maybe opened again, is another file: what
        // the message says is about the one of before.
        let (open, gone): (HashMap<_, _>, HashMap<_, _>) = open
            .into_iter()
            .partition(|(_, file)| hub.file(file.id()).is_ok());
        view.places.retain(|place| !gone.contains_key(&place.file));
        let trees = hub.trees.fill(&mut view, &ids_of(&open));
        (open.into_keys().collect(), trees)
    };
    // The state can be large, and is copied for a change. Not under the hub.
    current.show(asked.number, view, open, trees, names);
    Ok(())
}

/// `session.mend`.
pub(super) async fn mend(context: &Context, request: SessionMend) -> Result<(), Failure> {
    let files = &context.app.files;
    // Asked again when it is this request's turn.
    files.current().ok_or_else(no_session)?;
    let is_right = match request.how {
        MendHow::Move => request.path.is_some() && request.files.len() == 1,
        MendHow::Open | MendHow::Remove => request.path.is_none(),
    };
    if !is_right {
        return Err(bad_request(sessions::PATH_ONLY_WITH_MOVE.as_str()));
    }
    let _turn = context.tab.turn(Kind::Open).await;
    // One change of the open files after the other, also of the session.
    let _one = context.app.sessions.turn.lock().await;
    let current = files.current().ok_or_else(no_session)?;
    let mended = {
        let (files, current) = (files.clone(), Arc::clone(&current));
        let app = Arc::clone(&context.app);
        let work = &context.app.work;
        let job = move || {
            let keys = current.missing_at(&request.files)?;
            let to = request.path.map(PathBuf::from);
            let is_move = to.is_some();
            let opened = if request.how == MendHow::Remove {
                current.take_out(&keys);
                Vec::new()
            } else {
                files.mend(&current, &keys, to.as_deref())
            };
            if is_move && let Some(file) = opened.first() {
                crate::server::remember(&app.store, file.path());
            }
            Ok::<_, Failure>(opened)
        };
        work.run(&work.opens, job).await??
    };
    {
        let hub = files.hub();
        context.answer(&Empty {});
        hub.tell_files();
        // Always, also when no reason has changed: the page waits for it.
        current.is_untold();
        files.tell_session(&hub);
    }
    for file in &mended {
        files.start(file);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
