//! The named sessions of the user, on the disk (design spec, section 14a). The module
//! [`session`](crate::session) is something else: one browser tab.
//!
//! So far these are only the types. There is no session yet, and none can be made.

#![allow(dead_code, reason = "the server does not use sessions yet")]

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use bigjson_core::saved::{IndexFolder, Seal};

use crate::failure::Failure;
use crate::folders::Folders;
use crate::protocol::{
    ContainerPath, ErrorCode, FileKind, HistoryEntry, SessionId, SessionInfo, SessionView,
};

/// The sessions of one folder. All functions block.
pub(crate) struct SavedSessions {
    folder: PathBuf,
}

impl SavedSessions {
    /// `given` is `--session-dir`. Without it, the folder of the user.
    ///
    /// # Errors
    ///
    /// `internal`: the folder cannot be used.
    pub fn new(folders: &Folders, given: Option<&Path>) -> Result<Self, Failure> {
        let folder = given.unwrap_or(&folders.sessions).to_owned();
        Ok(Self { folder })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The one used last first. Also those that are damaged or open elsewhere.
    pub fn list(&self) -> Result<Vec<Entry>, Failure> {
        Err(not_yet())
    }

    /// Compared as [`same_name`] does. Of several, the one used last.
    pub fn find(&self, _name: &str) -> Result<Option<SessionId>, Failure> {
        Err(not_yet())
    }

    pub fn create(&self, _name: &str, _state: State) -> Result<Locked, Failure> {
        Err(not_yet())
    }

    pub fn open(&self, _id: &SessionId) -> Result<Locked, Failure> {
        Err(not_yet())
    }

    pub fn rename(&self, _id: &SessionId, _name: &str) -> Result<(), Failure> {
        Err(not_yet())
    }

    pub fn duplicate(&self, _id: &SessionId, _name: &str) -> Result<SessionId, Failure> {
        Err(not_yet())
    }

    pub fn delete(&self, _id: &SessionId) -> Result<(), Failure> {
        Err(not_yet())
    }
}

pub(crate) struct Entry {
    pub info: SessionInfo,
    pub record_indexes: u64,
    pub field_indexes: u64,
    pub copies: u64,
}

/// A session that is open here. It holds the lock until it is dropped.
pub(crate) struct Locked {
    id: SessionId,
    /// The folder of the session.
    folder: PathBuf,
    /// That of the session.
    seal: Seal,
    state: Mutex<State>,
}

impl Locked {
    pub fn id(&self) -> &SessionId {
        &self.id
    }

    pub fn state(&self) -> State {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.clone()
    }

    /// Changes the state in memory. It is written by [`write`](Self::write).
    pub fn change(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner));
    }

    /// Writes the state if it was changed since the last time.
    pub fn write(&self) -> Result<(), Failure> {
        Err(not_yet())
    }

    /// Whether this user's bigjson wrote what was read.
    pub fn is_own(&self) -> bool {
        false
    }

    /// With the seal of this session and file.
    pub fn indexes_of(&self, file: &FileKey) -> IndexFolder {
        let folder = self.folder.join("indexes").join(&file.0);
        IndexFolder::new(folder, self.seal.within("file", &file.0))
    }

    /// Where copies for this session lie. Made at the first call.
    pub fn copies(&self) -> Result<PathBuf, Failure> {
        Err(not_yet())
    }
}

/// The name of the folder of a file's indexes: 16 random hex digits.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FileKey(pub String);

/// What a session remembers.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct State {
    pub name: String,
    pub files: Vec<SavedFile>,
    pub view: SessionView,
    /// Newest first.
    pub history: Vec<HistoryEntry>,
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
    /// Somebody else named this file, and the user has not said yet to open it.
    pub is_held: bool,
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

/// Why a name cannot be used, or the name without white space around it.
pub(crate) fn checked_name(_name: &str) -> Result<String, Failure> {
    Err(not_yet())
}

/// Whether a text has the form of a session's folder name: up to 32 of `a` to `z`, `0`
/// to `9` and `-`, then `-` and 8 hex digits, or the 8 digits alone.
pub(crate) fn is_folder_name(_name: &str) -> bool {
    false
}

/// Whether two names are the same to the user: in any case of the letters.
pub(crate) fn same_name(_one: &str, _other: &str) -> bool {
    false
}

/// For what comes with a later package.
pub(crate) fn not_yet() -> Failure {
    Failure::new(
        ErrorCode::Internal,
        "This version of bigjson cannot do this yet.",
    )
}
