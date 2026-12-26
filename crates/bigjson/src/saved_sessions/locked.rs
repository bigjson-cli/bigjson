//! A session that is open here.

use bigjson_text::sessions;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bigjson_core::saved::{IndexFolder, Seal};

use super::content::{Content, Context, LeftOut, no_room_for_trees, not_saved, sealed, tidy};
use super::lock::Lock;
use super::project::Place;
use super::{COPIES, FileKey, INDEXES, NEW_STATE_FILE, STATE_FILE, Settings, State};
use crate::failure::Failure;
use crate::folders::is_something_else;
use crate::protocol::SessionId;

/// A session that is open here. It holds the lock until it is dropped.
///
/// A change that is not written yet is written then.
pub(crate) struct Locked {
    pub(super) inner: Arc<Inner>,
}

/// What [`SavedSessions`](super::SavedSessions) knows of it, too.
pub(super) struct Inner {
    pub id: SessionId,
    /// The folder of the session.
    folder: PathBuf,
    /// That of the session.
    seal: Seal,
    place: Arc<Place>,
    settings: Settings,
    is_own: bool,
    /// `None` when it was let go. Also held while the state is written, and never
    /// asked for by who holds `memory`.
    lock: Mutex<Option<Lock>>,
    memory: Mutex<Memory>,
}

struct Memory {
    content: Content,
    is_changed: bool,
    /// Why files and trees of stages were left out, until somebody asks.
    refused: Vec<Failure>,
    /// The files of which it was said that there is no room for trees. That is said once.
    told_of_trees: HashSet<String>,
}

impl Memory {
    fn leaves_out(&mut self, left_out: LeftOut) {
        self.refused.extend(left_out.files);
        for (file, lists) in left_out.trees {
            if !self.told_of_trees.contains(&file) {
                self.refused.push(no_room_for_trees(&file, lists));
                self.told_of_trees.insert(file);
            }
        }
    }
}

/// What [`Locked`] is made of.
pub(super) struct Opened {
    pub id: SessionId,
    pub folder: PathBuf,
    pub seal: Seal,
    pub place: Arc<Place>,
    pub settings: Settings,
    pub lock: Lock,
    pub content: Content,
    pub is_own: bool,
    pub is_changed: bool,
}

impl Locked {
    pub(super) fn new(opened: Opened) -> Self {
        Self {
            inner: Arc::new(Inner {
                id: opened.id,
                folder: opened.folder,
                seal: opened.seal,
                place: opened.place,
                settings: opened.settings,
                is_own: opened.is_own,
                lock: Mutex::new(Some(opened.lock)),
                memory: Mutex::new(Memory {
                    content: opened.content,
                    is_changed: opened.is_changed,
                    refused: Vec::new(),
                    told_of_trees: HashSet::new(),
                }),
            }),
        }
    }

    pub fn id(&self) -> &SessionId {
        &self.inner.id
    }

    pub fn state(&self) -> State {
        self.inner.memory().content.state.clone()
    }

    /// Changes the state in memory. It is written by [`write`](Self::write).
    ///
    /// What cannot be remembered is left out: see [`refused`](Self::refused). `change`
    /// asks nothing of this session.
    pub fn change(&self, change: impl FnOnce(&mut State)) {
        let mut memory = self.inner.memory();
        // A panic in `change` must not leave half of it.
        let mut new = memory.content.state.clone();
        change(&mut new);
        let left_out = tidy(&mut new, &memory.content.state.name);
        memory.leaves_out(left_out);
        memory.is_changed |= memory.content.state != new;
        memory.content.state = new;
    }

    /// Why files were left out of the state since the last call, a sentence for each:
    /// the path is not UTF-8, there are too many, or the state is too large. They can
    /// be open all the same. [`change`](Self::change) and [`write`](Self::write) leave
    /// them out. Also, once for each file, that there is no room for all of its stages.
    pub fn refused(&self) -> Vec<Failure> {
        std::mem::take(&mut self.inner.memory().refused)
    }

    pub(super) fn leaves_out(&self, left_out: LeftOut) {
        self.inner.memory().leaves_out(left_out);
    }

    /// Writes the state if it was changed since the last time.
    ///
    /// # Errors
    ///
    /// `write_failed`. The next call tries again.
    pub fn write(&self) -> Result<(), Failure> {
        // While somebody else writes, this waits: what is written then can be older.
        let lock = self.inner.lock();
        self.inner.write(&lock, Files::MayGo)
    }

    /// Whether this user's bigjson wrote what was read.
    pub fn is_own(&self) -> bool {
        self.inner.is_own
    }

    /// Whether another bigjson is kept from opening the session. Some network drives
    /// know no locks.
    pub fn has_lock(&self) -> bool {
        self.inner.lock().as_ref().is_some_and(Lock::is_real)
    }

    /// With the seal of this session and file.
    pub fn indexes_of(&self, file: &FileKey) -> IndexFolder {
        let folder = self.inner.folder.join(INDEXES).join(&file.0);
        IndexFolder::new(folder, self.inner.seal.within("file", &file.0))
    }

    /// Where copies for this session lie. Made at the first call. The path is
    /// canonical.
    ///
    /// # Errors
    ///
    /// `write_failed`: it cannot be made, or something else has its name.
    pub fn copies(&self) -> Result<PathBuf, Failure> {
        let copies = self.inner.folder.join(COPIES);
        if is_something_else(&copies) {
            return Err(not_saved(&sessions::COPIES_IS_NO_FOLDER));
        }
        let made = self.inner.settings.disk.make_folder(&copies);
        made.map_err(|error| not_saved(&error))?;
        Ok(copies)
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        let mut lock = self.inner.lock();
        if let Err(failure) = self.inner.write(&lock, Files::MayGo) {
            tracing::warn!("{failure}");
        }
        // Nobody has asked for these.
        for failure in self.refused() {
            tracing::warn!("{failure}");
        }
        *lock = None;
    }
}

impl Inner {
    fn memory(&self) -> MutexGuard<'_, Memory> {
        self.memory.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lock(&self) -> MutexGuard<'_, Option<Lock>> {
        self.lock.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the session was not let go yet.
    pub fn is_open(&self) -> bool {
        self.lock().is_some()
    }

    pub fn content(&self) -> Content {
        self.memory().content.clone()
    }

    /// Gives it another name, in memory and on the disk. `None` when it was let go.
    pub fn rename(&self, name: &str) -> Option<Result<(), Failure>> {
        let lock = self.lock();
        lock.as_ref()?;
        let before = {
            let mut memory = self.memory();
            memory.is_changed = true;
            std::mem::replace(&mut memory.content.state.name, name.to_owned())
        };
        let written = self.write(&lock, Files::Stay);
        if written.is_err() {
            self.memory().content.state.name = before;
        }
        Some(written)
    }

    /// Needs the lock, so that one after the other writes. Nothing is written without.
    fn write(&self, lock: &MutexGuard<'_, Option<Lock>>, files: Files) -> Result<(), Failure> {
        if lock.is_none() {
            return Ok(());
        }
        let line = {
            let mut memory = self.memory();
            if !memory.is_changed {
                return Ok(());
            }
            memory.content.used_at = self.settings.now_ms();
            let max = self.settings.state_max;
            let copies = self.folder.join(COPIES);
            let context = Context {
                place: &self.place,
                copies: &copies,
            };
            let mut fitted = memory.content.fitted(context, max)?;
            if files == Files::Stay {
                fitted = fitted.with_all_files()?;
            }
            memory.content = fitted.content;
            memory.leaves_out(LeftOut {
                files: fitted.refused,
                trees: fitted.lost_trees,
            });
            // Before the writing: what is changed from here on is not in it.
            memory.is_changed = false;
            fitted.line
        };
        let written = write_state(&self.settings, &self.folder, &line, &self.seal);
        written.inspect_err(|_| self.memory().is_changed = true)
    }
}

/// What happens to files that have no room in the state.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Files {
    /// They are left out, and the caller is told.
    MayGo,
    /// Nothing is written then.
    Stay,
}

/// Replaces the state of a session. `seal` is that of the session.
pub(super) fn write_state(
    settings: &Settings,
    folder: &Path,
    line: &[u8],
    seal: &Seal,
) -> Result<(), Failure> {
    let text = sealed(line, &state_seal(seal));
    let (path, new) = (folder.join(STATE_FILE), folder.join(NEW_STATE_FILE));
    let written = settings.disk.replace_file(&path, &new, &text);
    written.map_err(|error| not_saved(&error))
}

/// The seal of the state, from that of the session.
pub(super) fn state_seal(session: &Seal) -> Seal {
    session.within("state", "")
}
