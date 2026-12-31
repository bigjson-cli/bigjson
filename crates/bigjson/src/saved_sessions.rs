//! The named sessions of the user, on the disk (design spec, section 14a). The module
//! [`session`](crate::session) is something else: one browser tab.
//!
//! ```text
//! <folder of sessions>/
//!   .gitignore               only in the folder of `--session-dir`
//!   api-errors-3f9a61c2/
//!     session.jsonl          the state, and its seal
//!     lock                   held by the bigjson that has it open
//!     indexes/<key>/         one folder for each file
//!     copies/                data of pipes, and dropped copies
//!   .new-<8 hex>/            a session that is being made
//!   .deleted-<8 hex>/        one that is being deleted
//! ```
//!
//! Everything in it can come from somebody else. So nothing of it is followed or
//! believed before it was looked at, and nothing is changed that has not a name which
//! bigjson gives.

mod content;
mod disk;
mod entry;
mod lock;
mod locked;
mod names;
mod project;
mod sizes;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

use bigjson_core::limits::{SESSION_LEFTOVER_AGE, SESSION_STATE_MAX_BYTES};
use bigjson_core::saved::Seal;
use bigjson_text::{Text, sessions};
use directories::UserDirs;

use self::content::{Content, Context, Damaged, is_sealed, not_saved, sealed, split, tidy};
pub(crate) use self::content::{
    NotSaved, check_with_room, hold_view, length_of, search_in_with_room, search_with_room,
    wanted_with_room,
};
use self::disk::Disk;
use self::lock::{Lock, Share, TryLock};
pub(crate) use self::locked::Locked;
use self::locked::{Inner, Opened, state_seal, write_state};
pub(crate) use self::names::{checked_name, is_folder_name, same_name};
use self::project::{Place, ReadLink};
use self::sizes::{Sizes, last_change};
use crate::browse::shown_path;
use crate::failure::Failure;
use crate::folders::{
    Folders, NAME_FILE_EXTENSION, canonical, create_private_folder, is_real_folder,
    is_something_else, name_file, sync_folder,
};
use crate::protocol::{
    ContainerPath, ErrorCode, FileKind, HistoryEntry, SessionId, SessionInfo, SessionState,
    SessionView,
};

const STATE_FILE: &str = "session.jsonl";
/// The state until it is complete.
const NEW_STATE_FILE: &str = "session.jsonl.new";
const LOCK_FILE: &str = "lock";
const INDEXES: &str = "indexes";
const COPIES: &str = "copies";
/// The `.gitignore` until it is complete, in the folder of a new session.
const NEW_IGNORE_FILE: &str = "gitignore";
const IGNORE_FILE: &str = ".gitignore";
/// What holds values of the user's files.
const IGNORED: &str = "*/indexes/\n*/copies/\n*/lock\n";

/// Everything that bigjson puts into the folder of a session.
const OWN_FILES: [&str; 4] = [STATE_FILE, NEW_STATE_FILE, NEW_IGNORE_FILE, LOCK_FILE];
const OWN_FOLDERS: [&str; 2] = [INDEXES, COPIES];

/// Before the digits of a folder that is being made or deleted.
const NEW: &str = ".new-";
const DELETED: &str = ".deleted-";

/// So many files are named in the list.
const FIRST_FILES: usize = 3;
/// The most that is read of a name file. bigjson writes at most 255 bytes.
const NAME_FILE_MAX_BYTES: u64 = 1_024;

/// What a test does in another way.
#[derive(Clone)]
struct Settings {
    disk: Disk,
    now: Arc<dyn Fn() -> SystemTime + Send + Sync>,
    /// The home folder of the user.
    home: Option<PathBuf>,
    read_link: ReadLink,
    try_lock: TryLock,
    state_max: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            disk: Disk::default(),
            now: Arc::new(SystemTime::now),
            home: UserDirs::new().map(|user| user.home_dir().to_path_buf()),
            read_link: Arc::new(project::read_link),
            try_lock: Arc::new(lock::try_lock),
            state_max: SESSION_STATE_MAX_BYTES,
        }
    }
}

impl Settings {
    fn now_ms(&self) -> i64 {
        milliseconds((self.now)())
    }
}

fn milliseconds(time: SystemTime) -> i64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}

/// The sessions of one folder. All functions block.
pub(crate) struct SavedSessions {
    folders: Folders,
    place: Arc<Place>,
    settings: Settings,
    /// Those that are open here.
    open: Mutex<HashMap<SessionId, Weak<Inner>>>,
    /// Held from the look at the names until a new one is on the disk.
    naming: Mutex<()>,
}

impl SavedSessions {
    /// `given` is `--session-dir`. Without it, the folder of the user.
    ///
    /// The folder that is given is made. That of the user is made with the first
    /// session. What a crash has left in either is deleted.
    ///
    /// # Errors
    ///
    /// `internal`: the folder that is given cannot be used.
    pub fn new(folders: &Folders, given: Option<&Path>) -> Result<Self, Failure> {
        Self::with(folders, given, Settings::default())
    }

    fn with(folders: &Folders, given: Option<&Path>, settings: Settings) -> Result<Self, Failure> {
        let folder = match given {
            Some(given) => create_private_folder(given)
                .and_then(|()| fs::canonicalize(given))
                .map_err(|error| {
                    Failure::said(
                        ErrorCode::Internal,
                        sessions::folder_unusable(error, shown_path(given)),
                    )
                })?,
            // Not the folder itself: whoever puts a link there means something else.
            None => match (folders.sessions.parent(), folders.sessions.file_name()) {
                (Some(around), Some(name)) => canonical(around).join(name),
                _ => folders.sessions.clone(),
            },
        };
        let place = Place::new(folder, given.is_some(), folders, settings.home.as_deref());
        let sessions = Self {
            folders: folders.clone(),
            place: Arc::new(place),
            settings,
            open: Mutex::default(),
            naming: Mutex::default(),
        };
        sessions.remove_leftovers();
        Ok(sessions)
    }

    /// Canonical, so on Windows not as a user knows it.
    pub fn folder(&self) -> &Path {
        self.place.folder()
    }

    /// The folder around it, when that is a project: files below it are opened whoever
    /// wrote the session.
    pub fn project(&self) -> Option<&Path> {
        self.place.project()
    }

    /// The one used last first. Also those that are damaged or open elsewhere.
    ///
    /// # Errors
    ///
    /// `internal`: the folder cannot be read.
    pub fn list(&self) -> Result<Vec<Entry>, Failure> {
        let mut entries: Vec<_> = self
            .ids()?
            .into_iter()
            .filter_map(|id| self.entry(id))
            .collect();
        entries.sort_by(|one, other| {
            let (one, other) = (&one.info, &other.info);
            (other.used_at, &one.id.0).cmp(&(one.used_at, &other.id.0))
        });
        Ok(entries)
    }

    /// Compared as [`same_name`] does. Of several, the one used last.
    ///
    /// Also one that is damaged, when its name can still be read and no sound one has
    /// it.
    ///
    /// # Errors
    ///
    /// `internal`: the folder cannot be read.
    pub fn find(&self, name: &str) -> Result<Option<SessionId>, Failure> {
        let name = name.trim();
        let mut found = Vec::new();
        for id in self.ids()? {
            let (is_sound, its_name, used_at) = match self.look(&id) {
                Look::Sound(content) => (true, content.state.name, Some(content.used_at)),
                Look::Damaged(Damaged {
                    name: Some(name),
                    used_at,
                    ..
                }) => (false, name, used_at),
                Look::Damaged(_) | Look::Gone => continue,
            };
            if same_name(&its_name, name) {
                found.push((is_sound, used_at, id));
            }
        }
        if found.len() > 1 {
            tracing::warn!(
                "{} sessions have the name {name:?}. The one that was used last is taken.",
                found.len()
            );
        }
        let last = found
            .into_iter()
            .max_by(|one, other| (one.0, one.1, &one.2.0).cmp(&(other.0, other.1, &other.2.0)));
        Ok(last.map(|(_, _, id)| id))
    }

    /// Makes a session and opens it. `name` counts, and not the one in `state`. What of
    /// `state` cannot be remembered is told by [`Locked::refused`].
    ///
    /// # Errors
    ///
    /// `bad_name`, `exists`, `write_failed`, `internal`. There is no new session then,
    /// unless another bigjson opens it at the same moment: `session_busy`.
    pub fn create(&self, name: &str, state: State) -> Result<Locked, Failure> {
        let mut state = state;
        state.name = checked_name(name)?;
        let mut left_out = tidy(&mut state, name);
        let secret = self.secret()?;
        let id = new_id(&state.name)?;
        let content = Content::new(state, self.settings.now_ms());
        let naming = self.naming();
        self.check_free(&content.state.name, None)?;
        let copies = self.path_of(&id).join(COPIES);
        let context = self.context(&copies);
        let fitted = content.fitted(context, self.settings.state_max)?;
        left_out.files.extend(fitted.refused);
        for (file, lists) in fitted.lost_trees {
            *left_out.trees.entry(file).or_default() += lists;
        }
        self.build(|new| self.finish(new, &id, &fitted.line, &secret))?;
        drop(naming);
        let locked = self.open_as(&id, false).inspect_err(|failure| {
            // Else the name would be taken when the user tries again.
            if failure.code() != ErrorCode::SessionBusy
                && let Err(failure) = self.delete(&id)
            {
                tracing::warn!("{failure}");
            }
        })?;
        locked.leaves_out(left_out);
        Ok(locked)
    }

    /// Opens a session, and takes its lock. That it is used now is stored with the
    /// next [`Locked::write`].
    ///
    /// # Errors
    ///
    /// `not_found`; `session_busy`, also when it is open here; `session_damaged`;
    /// `write_failed` when its lock cannot be made; `internal`.
    pub fn open(&self, id: &SessionId) -> Result<Locked, Failure> {
        self.open_as(id, true)
    }

    /// Gives a session another name, also one that is open here.
    ///
    /// # Errors
    ///
    /// As [`open`](Self::open), and `bad_name`, `exists`, `write_failed`; `too_large`
    /// when the state is full, and a file would have to go for the name. Nothing has
    /// changed then.
    pub fn rename(&self, id: &SessionId, name: &str) -> Result<(), Failure> {
        let folder = self.session_folder(id)?;
        let name = checked_name(name)?;
        let _naming = self.naming();
        self.check_free(&name, Some(id))?;
        if let Some(renamed) = self.open_here(id).and_then(|open| open.rename(&name)) {
            return renamed;
        }
        let secret = self.secret()?;
        let _lock = self.lock(id, &folder, Share::Alone)?;
        let (mut content, _) = self.load(id, &secret)?;
        content.state.name = name;
        // The time stays: this is no use of the session.
        let copies = folder.join(COPIES);
        let max = self.settings.state_max;
        let fitted = content.fitted(self.context(&copies), max)?;
        let line = fitted.with_all_files()?.line;
        let written = write_state(&self.settings, &folder, &line, &session_seal(&secret, id));
        Ok(written?)
    }

    /// Makes a session with the same files, filters, places, copies and indexed fields,
    /// and without the indexes. It is not opened. Of one that is open here, what is in
    /// memory counts.
    ///
    /// # Errors
    ///
    /// As [`rename`](Self::rename).
    pub fn duplicate(&self, id: &SessionId, name: &str) -> Result<SessionId, Failure> {
        let folder = self.session_folder(id)?;
        let name = checked_name(name)?;
        self.check_free(&name, None)?;
        let secret = self.secret()?;
        let (mut content, _lock) = match self.open_here(id) {
            Some(open) => (open.content(), None),
            None => {
                // Nobody takes the copies away in the meantime, and in the list the
                // session is still free.
                let lock = self.lock(id, &folder, Share::Readers)?;
                (self.load(id, &secret)?.0, Some(lock))
            }
        };
        let new_id = new_id(&name)?;
        content.state.name = name;
        content.used_at = self.settings.now_ms();
        let keys = content.with_keys(names::new_key);
        keys.map_err(|error| not_saved(&error))?;
        let copies = folder.join(COPIES);
        // As seen from the old folder. The text names a copy without its folder.
        let max = self.settings.state_max;
        let fitted = content.fitted(self.context(&copies), max)?;
        let line = fitted.with_all_files()?.line;
        self.build(|new| {
            self.copy_copies(&content.state, &copies, &new.join(COPIES))
                .map_err(|error| not_saved(&error))?;
            // Again: copying can take long, and others are not held up by it.
            let _naming = self.naming();
            self.check_free(&content.state.name, None)?;
            self.finish(new, &new_id, &line, &secret)
        })?;
        Ok(new_id)
    }

    /// Deletes a session with its indexes and copies, and nothing else: no file of the
    /// user, and nothing that somebody else has put into its folder.
    ///
    /// # Errors
    ///
    /// `not_found`; `busy` when it is open here; `session_busy`; `write_failed`.
    pub fn delete(&self, id: &SessionId) -> Result<(), Failure> {
        let folder = self.session_folder(id)?;
        if self.open_here(id).is_some() {
            return Err(Failure::said(
                ErrorCode::Busy,
                sessions::is_open(self.name_of(id)),
            ));
        }
        let not_deleted =
            |error: &io::Error| Failure::said(ErrorCode::WriteFailed, sessions::not_deleted(error));
        // What has the name of the lock and is none keeps nobody away.
        let lock = if is_something_else_than_file(&folder.join(LOCK_FILE)) {
            None
        } else {
            Some(self.lock(id, &folder, Share::Alone)?)
        };
        let deleted = names::new_passing_name(DELETED).map_err(|error| not_deleted(&error))?;
        let deleted = self.folder().join(deleted);
        // On Windows, a folder with an open file in it gets no other name. There
        // another bigjson can come in between, and is then the reason for the failure.
        // Elsewhere the lock is held until the name is gone.
        let kept = if cfg!(windows) {
            drop(lock);
            None
        } else {
            lock
        };
        if let Err(error) = self.settings.disk.rename(&folder, &deleted) {
            drop(kept);
            let is_taken = lock::is_taken(&folder.join(LOCK_FILE), &self.settings.try_lock);
            return Err(if is_taken {
                self.busy(id)
            } else if error.kind() == io::ErrorKind::NotFound {
                // Another bigjson was faster.
                missing()
            } else {
                not_deleted(&error)
            });
        }
        drop(kept);
        // The session is gone. What is left goes at the next start at the latest.
        if let Err(error) = self.settings.disk.remove_session(&deleted) {
            tracing::warn!("{deleted:?} cannot be deleted yet: {error}");
        }
        Ok(())
    }

    /// Deletes what a crash has left behind.
    fn remove_leftovers(&self) {
        let Ok(names) = self.names() else {
            return;
        };
        let now = (self.settings.now)();
        for name in names {
            let folder = self.folder().join(&name);
            // Another bigjson may be making the new one.
            let is_old = || {
                last_change(&folder)
                    .and_then(|time| now.duration_since(time).ok())
                    .is_some_and(|age| age >= SESSION_LEFTOVER_AGE)
            };
            let is_leftover = is_real_folder(&folder)
                && (names::is_passing_name(&name, DELETED)
                    || names::is_passing_name(&name, NEW) && is_old());
            if is_leftover && let Err(error) = self.settings.disk.remove_session(&folder) {
                tracing::warn!("{folder:?} cannot be deleted: {error}");
            }
        }
    }

    /// The names in the folder that are text. None when it is not there.
    fn names(&self) -> Result<Vec<String>, Failure> {
        let folder = self.folder();
        let failure = |reason: &str| {
            Failure::said(
                ErrorCode::Internal,
                sessions::folder_of_sessions_unusable(shown_path(folder), reason),
            )
        };
        if is_something_else(folder) {
            return Err(failure(sessions::LINK_OR_FILE.as_str()));
        }
        let entries = match fs::read_dir(folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries.map_err(|error| failure(&error.to_string()))?,
        };
        let names = entries
            .flatten()
            .map(|entry| entry.file_name().into_string());
        Ok(names.filter_map(Result::ok).collect())
    }

    /// The sessions in the folder, in no order.
    fn ids(&self) -> Result<Vec<SessionId>, Failure> {
        let names = self.names()?.into_iter();
        Ok(names
            .filter(|name| is_folder_name(name) && is_session(&self.folder().join(name)))
            .map(SessionId)
            .collect())
    }

    /// The folder of a session that a page or a user has named.
    ///
    /// # Errors
    ///
    /// `not_found`: there is none, or the text is no name of a folder of bigjson. Then
    /// the disk is not asked.
    fn session_folder(&self, id: &SessionId) -> Result<PathBuf, Failure> {
        if !is_folder_name(&id.0) {
            return Err(missing());
        }
        // Looked for in the folder, because some systems find a name in any case.
        if self.names()?.contains(&id.0) && is_session(&self.path_of(id)) {
            Ok(self.path_of(id))
        } else {
            Err(missing())
        }
    }

    fn path_of(&self, id: &SessionId) -> PathBuf {
        self.folder().join(&id.0)
    }

    fn context<'a>(&'a self, copies: &'a Path) -> Context<'a> {
        Context {
            place: &self.place,
            copies,
        }
    }

    fn secret(&self) -> Result<Seal, Failure> {
        self.folders.seal()
    }

    fn naming(&self) -> MutexGuard<'_, ()> {
        self.naming.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The session, if it is open here.
    fn open_here(&self, id: &SessionId) -> Option<Arc<Inner>> {
        let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let inner = open.get(id).and_then(Weak::upgrade);
        drop(open);
        // It can have been let go, while somebody still asks it something.
        inner.filter(|inner| inner.is_open())
    }

    /// What the state of a session says.
    fn look(&self, id: &SessionId) -> Look {
        if let Some(open) = self.open_here(id) {
            return Look::Sound(open.content());
        }
        self.read(id).0
    }

    /// Reads a state. Also gives the seal that it says it has, and the line that is
    /// sealed.
    fn read(&self, id: &SessionId) -> (Look, Vec<u8>, Option<String>) {
        let folder = self.path_of(id);
        let damaged = |reason: String| {
            let damaged = Damaged {
                reason,
                ..Damaged::default()
            };
            (Look::Damaged(damaged), Vec::new(), None)
        };
        if let Some(name) = link_in(&folder) {
            return damaged(sessions::link_in_folder(name).into());
        }
        let bytes = match read_state(&folder.join(STATE_FILE), self.settings.state_max) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => {
                let max = self.settings.state_max;
                return damaged(sessions::state_too_large(max).into());
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return (Look::Gone, Vec::new(), None);
            }
            Err(error) => return damaged(error.to_string()),
        };
        let (line, seal) = split(&bytes);
        let look = match Content::read(line, self.context(&folder.join(COPIES))) {
            Ok(content) => Look::Sound(content),
            Err(damaged) => Look::Damaged(damaged),
        };
        (look, line.to_vec(), seal)
    }

    /// Reads the state of a session whose lock is held here, holds the files that the
    /// user has to allow, and tells whether this user's bigjson wrote it.
    fn load(&self, id: &SessionId, secret: &Seal) -> Result<(Content, bool), Failure> {
        let (look, line, given) = self.read(id);
        let mut content = match look {
            Look::Sound(content) => content,
            Look::Gone => return Err(missing()),
            Look::Damaged(Damaged { name, reason, .. }) => {
                let name = name.unwrap_or_else(|| id.0.clone());
                // The reason was made of messages of the catalogue, or it is what the
                // system says.
                return Err(Failure::said(
                    ErrorCode::SessionDamaged,
                    sessions::cannot_be_read(name, &Text::data(reason)),
                ));
            }
        };
        let seal = state_seal(&session_seal(secret, id));
        let is_own = is_sealed(&line, given.as_deref(), &seal);
        let copies = self.path_of(id).join(COPIES);
        for file in &mut content.state.files {
            let path = match &file.place {
                FilePlace::Path(path) => path.clone(),
                FilePlace::Copy(name) => {
                    let copy = copies.join(name);
                    // bigjson makes none, so it leads to what somebody else chose.
                    file.is_held |= copy.is_symlink();
                    copy
                }
            };
            file.is_held |= !is_own && !self.place.is_inside(&path, &self.settings.read_link);
            // Nobody else says why the user is asked. A bigjson that does not know the field
            // keeps what somebody else wrote there, below its own seal. So only a path in the
            // project counts: no other one is ever held for its link.
            file.is_link &= is_own && file.is_held && self.place.is_written_inside(&path);
        }
        Ok((content, is_own))
    }

    fn open_as(&self, id: &SessionId, is_use: bool) -> Result<Locked, Failure> {
        let folder = self.session_folder(id)?;
        if self.open_here(id).is_some() {
            return Err(self.busy(id));
        }
        let secret = self.secret()?;
        // Before the lock, because that can be a link.
        self.load(id, &secret)?;
        let lock = self.lock(id, &folder, Share::Alone)?;
        // Again: whoever had the lock can have changed or deleted it.
        let (content, is_own) = self.load(id, &secret)?;
        if let Err(error) = self.mend_ignored() {
            tracing::warn!("The values in the sessions are not kept out of Git: {error}");
        }
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        // Where there are no locks, only this tells it.
        // One that was let go can still be held by who looks at it.
        let here = open.get(id).and_then(Weak::upgrade);
        if here.is_some_and(|here| here.is_open()) {
            drop(open);
            return Err(self.busy(id));
        }
        let locked = Locked::new(Opened {
            id: id.clone(),
            seal: session_seal(&secret, id),
            folder,
            place: Arc::clone(&self.place),
            settings: self.settings.clone(),
            lock,
            content,
            is_own,
            is_changed: is_use,
        });
        open.retain(|_, open| open.strong_count() > 0);
        open.insert(id.clone(), Arc::downgrade(&locked.inner));
        Ok(locked)
    }

    /// Takes the lock of a session that is not open here.
    fn lock(&self, id: &SessionId, folder: &Path, share: Share) -> Result<Lock, Failure> {
        let path = folder.join(LOCK_FILE);
        if is_something_else_than_file(&path) {
            return Err(Failure::said(
                ErrorCode::SessionDamaged,
                sessions::cannot_be_read(self.name_of(id), &sessions::LOCK_IS_NO_FILE),
            ));
        }
        let lock = lock::take(&path, share, &self.settings.try_lock, &self.settings.disk);
        match lock {
            Ok(Some(lock)) => Ok(lock),
            Ok(None) => Err(self.busy(id)),
            // Another bigjson has deleted the session since it was looked for.
            Err(error) if error.kind() == io::ErrorKind::NotFound => Err(missing()),
            Err(error) => Err(Failure::said(
                ErrorCode::WriteFailed,
                sessions::not_locked(error, self.name_of(id)),
            )),
        }
    }

    fn busy(&self, id: &SessionId) -> Failure {
        Failure::said(
            ErrorCode::SessionBusy,
            sessions::open_elsewhere(self.name_of(id)),
        )
    }

    /// The name of a session for a message.
    fn name_of(&self, id: &SessionId) -> String {
        match self.look(id) {
            Look::Sound(content) => content.state.name,
            Look::Damaged(Damaged {
                name: Some(name), ..
            }) => name,
            Look::Damaged(_) | Look::Gone => id.0.clone(),
        }
    }

    /// # Errors
    ///
    /// `exists`: another session than `own` has this name.
    fn check_free(&self, name: &str, own: Option<&SessionId>) -> Result<(), Failure> {
        for id in self.ids()? {
            if own == Some(&id) {
                continue;
            }
            let its_name = match self.look(&id) {
                Look::Sound(content) => Some(content.state.name),
                Look::Damaged(damaged) => damaged.name,
                Look::Gone => None,
            };
            if its_name.is_some_and(|its_name| same_name(&its_name, name)) {
                return Err(Failure::said(ErrorCode::Exists, sessions::name_taken(name)));
            }
        }
        Ok(())
    }

    /// Makes a session in a folder that is not listed. `fill` gets it, and gives it its
    /// name at the end. After a failure nothing is left.
    fn build(&self, fill: impl FnOnce(&Path) -> Result<(), Failure>) -> Result<(), Failure> {
        let disk = &self.settings.disk;
        let new = names::new_passing_name(NEW).map_err(|error| not_saved(&error))?;
        let new = self.folder().join(new);
        // Also the folder of sessions, for the first one.
        let made = disk.make_folder(&new).map_err(|error| not_saved(&error));
        let built = made
            .and_then(|()| self.ignore_values(&new).map_err(|error| not_saved(&error)))
            .and_then(|()| fill(&new));
        if built.is_err() {
            let _ = disk.remove_session(&new);
        }
        built
    }

    /// Writes the state of a new session, and gives its folder the real name.
    fn finish(
        &self,
        new: &Path,
        id: &SessionId,
        line: &[u8],
        secret: &Seal,
    ) -> Result<(), Failure> {
        let text = sealed(line, &state_seal(&session_seal(secret, id)));
        let disk = &self.settings.disk;
        // With its lock, so that nothing is left to be made when it has its name.
        disk.make_file(&new.join(LOCK_FILE), b"")
            .and_then(|()| disk.make_file(&new.join(STATE_FILE), &text))
            .and_then(|()| {
                sync_folder(new);
                disk.rename(new, &self.path_of(id))
            })
            .map_err(|error| not_saved(&error))
    }

    /// Keeps the values of the user's files out of a project's repository. `new` is a
    /// folder in which the file is written, so that nobody finds a part of it.
    fn ignore_values(&self, new: &Path) -> io::Result<()> {
        if !self.has_values_open_to_git() {
            return Ok(());
        }
        let ignore = self.folder().join(IGNORE_FILE);
        let disk = &self.settings.disk;
        let file = new.join(NEW_IGNORE_FILE);
        disk.make_file(&file, IGNORED.as_bytes())?;
        disk.name_if_free(&file, &ignore)?;
        disk.remove_file(&file)
    }

    /// Whether nothing has the name of the `.gitignore`. An empty one, or a link, is the
    /// user's.
    fn has_values_open_to_git(&self) -> bool {
        self.place.is_given()
            && fs::symlink_metadata(self.folder().join(IGNORE_FILE))
                .is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
    }

    /// For sessions that came without a `.gitignore`.
    fn mend_ignored(&self) -> io::Result<()> {
        if !self.has_values_open_to_git() {
            return Ok(());
        }
        let new = self.folder().join(names::new_passing_name(NEW)?);
        let disk = &self.settings.disk;
        let mended = disk
            .make_folder(&new)
            .and_then(|()| self.ignore_values(&new));
        let _ = disk.remove_session(&new);
        mended
    }

    /// Copies the copies that a state names, with their name files. One that is not
    /// there is missing in both sessions.
    fn copy_copies(&self, state: &State, from: &Path, to: &Path) -> io::Result<()> {
        let disk = &self.settings.disk;
        disk.make_folder(to)?;
        for file in &state.files {
            let FilePlace::Copy(name) = &file.place else {
                continue;
            };
            for name in [name.clone(), format!("{name}.{NAME_FILE_EXTENSION}")] {
                let (old, new) = (from.join(&name), to.join(&name));
                if is_file(&old) && !new.exists() {
                    disk.copy_file(&old, &new)?;
                }
            }
        }
        sync_folder(to);
        Ok(())
    }

    /// `None` when the session has vanished.
    fn entry(&self, id: SessionId) -> Option<Entry> {
        let folder = self.path_of(&id);
        let open = self.open_here(&id);
        let is_open = open.is_some();
        let look = match open {
            Some(open) => Look::Sound(open.content()),
            None => self.look(&id),
        };
        let info = match look {
            Look::Sound(content) => {
                let state = if is_open {
                    SessionState::Open
                } else if lock::is_taken(&folder.join(LOCK_FILE), &self.settings.try_lock) {
                    SessionState::Elsewhere
                } else {
                    SessionState::Free
                };
                let files = &content.state.files;
                let copies = folder.join(COPIES);
                let first = files.iter().take(FIRST_FILES);
                let piped = files.iter().filter(|file| file.origin == Origin::Pipe);
                SessionInfo {
                    name: content.state.name,
                    state,
                    files: files.len() as u64,
                    first: first.map(|file| shown_name(file, &copies)).collect(),
                    piped: piped.count() as u64,
                    bytes: 0,
                    used_at: content.used_at,
                    id,
                }
            }
            Look::Damaged(damaged) => {
                let changed = || fs::metadata(folder.join(STATE_FILE)).and_then(|it| it.modified());
                let used_at = damaged
                    .used_at
                    .or_else(|| changed().ok().map(milliseconds))
                    .unwrap_or_default();
                SessionInfo {
                    name: id.0.clone(),
                    state: SessionState::Damaged,
                    files: 0,
                    first: Vec::new(),
                    piped: 0,
                    bytes: 0,
                    used_at,
                    id,
                }
            }
            Look::Gone => return None,
        };
        let sizes = Sizes::of(&folder);
        Some(Entry {
            info: SessionInfo {
                bytes: sizes.all,
                ..info
            },
            record_indexes: sizes.record_indexes,
            field_indexes: sizes.field_indexes,
            copies: sizes.copies,
        })
    }
}

/// What reading a state gives.
enum Look {
    Sound(Content),
    Damaged(Damaged),
    /// The session was deleted in the meantime.
    Gone,
}

fn missing() -> Failure {
    Failure::said(ErrorCode::NotFound, sessions::NO_SUCH_SESSION.clone())
}

/// The seal of a session.
fn session_seal(secret: &Seal, id: &SessionId) -> Seal {
    secret.within("session", &id.0)
}

fn new_id(name: &str) -> Result<SessionId, Failure> {
    let name = names::new_folder_name(name);
    name.map(SessionId).map_err(|error| not_saved(&error))
}

/// Whether a folder is one of a session, when its name is right. No link is followed.
fn is_session(folder: &Path) -> bool {
    is_real_folder(folder) && is_file(&folder.join(STATE_FILE))
}

/// Whether a canonical path lies in the folder of a session, wherever that is: it can also be
/// in a project, or of a session that is not open.
pub(crate) fn is_in_session_folder(path: &Path) -> bool {
    path.ancestors().skip(1).any(|folder| {
        let name = folder.file_name().and_then(|name| name.to_str());
        name.is_some_and(is_folder_name) && is_session(folder)
    })
}

/// Whether there is a file at the path itself, and not a link to one.
fn is_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|facts| facts.is_file())
}

fn is_something_else_than_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|facts| !facts.is_file())
}

/// The name of something of bigjson in the folder of a session that is a link, or of
/// another kind than it has to be. It would lead bigjson to another place.
fn link_in(folder: &Path) -> Option<&'static str> {
    if is_something_else_than_file(&folder.join(LOCK_FILE)) {
        return Some(LOCK_FILE);
    }
    // No state could be written. A link of this name does no harm: it is deleted.
    if is_real_folder(&folder.join(NEW_STATE_FILE)) {
        return Some(NEW_STATE_FILE);
    }
    if let Some(name) = OWN_FOLDERS
        .into_iter()
        .find(|name| is_something_else(&folder.join(name)))
    {
        return Some(name);
    }
    let indexes = fs::read_dir(folder.join(INDEXES)).into_iter().flatten();
    let has_link = indexes.flatten().any(|entry| {
        let is_key = entry.file_name().to_str().is_some_and(names::is_key);
        is_key && entry.file_type().is_ok_and(|kind| !kind.is_dir())
    });
    has_link.then_some(INDEXES)
}

/// The content of a file with at most `max` bytes. `None` when it has more.
fn read_state(path: &Path, max: u64) -> io::Result<Option<Vec<u8>>> {
    let file = File::open(path)?;
    if file.metadata()?.len() > max {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    // It can grow while it is read.
    file.take(max + 1).read_to_end(&mut bytes)?;
    Ok(Some(bytes).filter(|bytes| bytes.len() as u64 <= max))
}

/// The name of a file for the user. That of a copy is in its name file.
fn shown_name(file: &SavedFile, copies: &Path) -> String {
    let name = match &file.place {
        FilePlace::Path(path) => return last_part(path),
        FilePlace::Copy(name) => name,
    };
    let path = name_file(&copies.join(name));
    let mut text = String::new();
    let read = is_file(&path)
        .then(|| File::open(&path).ok())
        .flatten()
        .and_then(|file| {
            file.take(NAME_FILE_MAX_BYTES)
                .read_to_string(&mut text)
                .ok()
        });
    if read.is_some_and(|bytes| bytes > 0) {
        text
    } else {
        name.clone()
    }
}

fn last_part(path: &Path) -> String {
    match path.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => shown_path(path),
    }
}

pub(crate) struct Entry {
    pub info: SessionInfo,
    pub record_indexes: u64,
    pub field_indexes: u64,
    pub copies: u64,
}

/// The name of the folder of a file's indexes: 16 random hex digits.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FileKey(pub String);

impl FileKey {
    /// For a file that is new in a session.
    ///
    /// # Errors
    ///
    /// `internal`: the system gives no random numbers.
    pub fn random() -> Result<Self, Failure> {
        names::new_key()
            .map(Self)
            .map_err(|error| Failure::said(ErrorCode::Internal, Text::data(error)))
    }
}

/// What a session remembers.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct State {
    pub name: String,
    pub files: Vec<SavedFile>,
    pub view: SessionView,
    /// The filters, newest first.
    pub history: Vec<HistoryEntry>,
    /// The queries, newest first.
    pub queries: Vec<HistoryEntry>,
    /// The containers in `view` and in `indexed` that are reached by names alone, so
    /// that they are found again when the file has changed.
    pub named: Vec<NamedContainer>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NamedContainer {
    pub file: FileKey,
    pub container: ContainerPath,
    pub names: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SavedFile {
    pub key: FileKey,
    pub place: FilePlace,
    /// The kind that was given: by `--as`, by "Reopen as", or by the `as` of a manifest
    /// entry. For standard input always the kind that it was opened as, because the copy
    /// alone does not tell it.
    pub kind: Option<FileKind>,
    pub origin: Origin,
    /// The user has not said yet to open it: somebody else named it, or its link leads out of
    /// the project.
    pub is_held: bool,
    /// It is held for its link alone, in a session of the user's own.
    pub is_link: bool,
    pub indexed: Vec<IndexedFields>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum FilePlace {
    /// Full, and valid UTF-8. How it is written in the file is said in the spec,
    /// section 14a.
    Path(PathBuf),
    /// The name of a file in the session's own folder of copies, of the form that
    /// bigjson makes. Never a path.
    Copy(String),
}

/// The fields to index in one container.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct IndexedFields {
    pub container: ContainerPath,
    /// As in the field list.
    pub fields: Vec<String>,
}

/// Where a file came from.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Origin {
    /// Named by the user: on the command line, in the dialog, or dropped.
    Named,
    Manifest(PathBuf),
    Folder(PathBuf),
    /// Data of a pipe. Only with `FilePlace::Copy`.
    Pipe,
    /// A file that was dropped and copied. Only with `FilePlace::Copy`.
    Dropped,
}
