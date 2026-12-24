//! What is kept of a file in a session, and the seals on it (design spec, section
//! 14a, "What is trusted").
//!
//! ```text
//! <folder of a file>/
//!   identity              the state of the file, and the numbers of the runs, sealed
//!   <16 hex>.index        a record index: of the file itself, or of a container in a document
//!   <16 hex>/             the field indexes of one container
//! ```
//!
//! The 16 hex digits are the first 8 bytes of the SHA-256 of the container path,
//! written as in the protocol (`[]` for the file itself).

use std::fs::{self, DirEntry};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sha2::{Digest, Sha256};

use crate::error::Error;
use crate::path::ContainerPath;
use crate::source::Identity;

/// The secret of this user, with which bigjson seals what it keeps in a session, for
/// one purpose. What has another seal was damaged, somebody else wrote it, or it
/// belongs to another place.
///
/// The seal of a file is `secret.within("session", <folder name of the
/// session>).within("file", <key of the file>)`. From it: `within("identity", "")`,
/// `within("records", <16 hex>)`, and `within("field", <16 hex of the
/// container>/<random name of the data file>)`. The state of a session has
/// `secret.within("session", <folder name>).within("state", "")`.
#[derive(Clone)]
pub struct Seal([u8; 32]);

impl Seal {
    /// From the 32 random bytes of the user.
    #[must_use]
    pub fn new(secret: [u8; 32]) -> Self {
        Self(secret)
    }

    /// The seal for a narrower purpose: SHA-256 of this secret, the lengths of both
    /// texts as 8 bytes each, little-endian, and the texts.
    #[must_use]
    pub fn within(&self, kind: &str, name: &str) -> Self {
        let mut hash = Sha256::new();
        hash.update(self.0);
        for text in [kind, name] {
            hash.update((text.len() as u64).to_le_bytes());
        }
        for text in [kind, name] {
            hash.update(text);
        }
        Self(hash.finalize().into())
    }

    /// SHA-256 of the secret and the SHA-256 of `content`, one behind the other.
    #[must_use]
    pub fn of(&self, content: &[u8]) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(self.0);
        hash.update(Sha256::digest(content));
        hash.finalize().into()
    }
}

/// The folder in a session that holds the saved indexes of one file. Clones share
/// what they know of it.
///
/// So far only [`sizes`](Self::sizes) looks at the disk. Nothing is saved: there is no
/// identity, and what would write one fails.
#[derive(Clone)]
pub struct IndexFolder {
    path: PathBuf,
    seal: Seal,
}

impl IndexFolder {
    /// Nothing is read or made here. `seal` is that of the file: see [`Seal`].
    #[must_use]
    pub fn new(path: PathBuf, seal: Seal) -> Self {
        Self { path, seal }
    }

    /// Where it is.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// That of the file.
    #[must_use]
    pub fn seal(&self) -> &Seal {
        &self.seal
    }

    /// The state of the file for which the indexes were saved. `None` when there is
    /// none, or when its seal is wrong.
    #[must_use]
    pub fn identity(&self) -> Option<Identity> {
        None
    }

    /// The file is now in this state. [`Lines`](crate::jsonl::Lines) calls it itself
    /// after it has saved, with [`Kept::Session`](crate::jsonl::Kept::Session); the
    /// server calls it only for an empty folder.
    ///
    /// # Errors
    ///
    /// [`Error::Write`], [`Error::NoSpace`]. So far always [`Error::Fault`].
    pub fn set_identity(&self, _identity: &Identity) -> Result<(), Error> {
        Err(Error::Fault)
    }

    /// The number of this run, for each piece of a field index that is written. The
    /// first call writes it down beside the identity, on the disk, before it returns.
    ///
    /// # Errors
    ///
    /// When there is no identity yet. [`Error::Write`], [`Error::NoSpace`].
    pub fn stamp(&self) -> Result<u64, Error> {
        Err(Error::Fault)
    }

    /// Whether a piece with this number, about bytes up to `end`, describes the file
    /// in the state of [`identity`](Self::identity). `false` for a number that is not
    /// written down.
    #[must_use]
    pub fn believes(&self, _stamp: u64, _end: u64) -> bool {
        false
    }

    /// Drops all indexes: the file is another one now, or the user wants new ones.
    /// Gives the folder anew. Whoever still holds this one or a clone of it writes
    /// nothing any more, and is told nothing.
    ///
    /// # Errors
    ///
    /// [`Error::Write`]. So far always [`Error::Fault`].
    pub fn clear(&self) -> Result<Self, Error> {
        Err(Error::Fault)
    }

    /// Runs `write` unless the folder was cleared; then the answer is `None`.
    /// [`clear`](Self::clear) waits for those that run. Every change of a file below
    /// [`path`](Self::path) goes through this. Several may run at once. `write` is
    /// short, and calls nothing of this folder that changes it.
    ///
    /// # Errors
    ///
    /// Those of `write`.
    pub fn while_current<T>(
        &self,
        write: impl FnOnce() -> Result<T, Error>,
    ) -> Result<Option<T>, Error> {
        write().map(Some)
    }

    /// The saved record index of a container: its bytes, and when it was saved.
    #[must_use]
    pub fn record_index(&self, _container: &ContainerPath) -> Option<(u64, SystemTime)> {
        None
    }

    /// The bytes of the record indexes, and those of the field indexes.
    ///
    /// Only what lies where bigjson puts it counts, and no link does. What cannot be
    /// looked at counts as nothing.
    #[must_use]
    pub fn sizes(&self) -> (u64, u64) {
        let mut sizes = (0, 0);
        for entry in entries(&self.path) {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if name.strip_suffix(".index").is_some_and(is_container) {
                sizes.0 += file_bytes(&entry);
            } else if is_container(name) {
                sizes.1 += entries(&entry.path())
                    .map(|entry| file_bytes(&entry))
                    .sum::<u64>();
            }
        }
        sizes
    }
}

/// Whether this is how the indexes of a container are named: 16 hex digits.
fn is_container(name: &str) -> bool {
    name.len() == 16
        && name
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// What lies in a folder. Nothing when it is a link, or cannot be read.
fn entries(folder: &Path) -> impl Iterator<Item = DirEntry> {
    let is_folder = fs::symlink_metadata(folder).is_ok_and(|facts| facts.is_dir());
    let entries = is_folder.then(|| fs::read_dir(folder).ok()).flatten();
    entries.into_iter().flatten().flatten()
}

/// The length of a file. 0 for anything else. A link is not followed.
fn file_bytes(entry: &DirEntry) -> u64 {
    let facts = entry.metadata().ok().filter(fs::Metadata::is_file);
    facts.map_or(0, |facts| facts.len())
}
