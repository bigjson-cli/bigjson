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

use std::cell::Cell;
use std::fs::{self, DirBuilder, DirEntry, File, OpenOptions};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::{Duration, Instant, SystemTime};

use bigjson_text::indexes;
use sha2::{Digest, Sha256};

use crate::error::Error;
use crate::path::{ContainerPath, PathStep};
use crate::source::Identity;

/// The file with the state of the indexed file, and the numbers of the runs.
const IDENTITY: &str = "identity";
/// What the names of record indexes end with.
const INDEX_END: &str = ".index";
/// A file has this behind its name until it is complete.
const TEMPORARY_END: &str = ".tmp";

const IDENTITY_FORMAT: &[u8; 8] = b"bigjsonf";
const IDENTITY_VERSION: u32 = 1;
/// How many bytes an [`Identity`] takes.
const IDENTITY_BYTES: usize = 85;
/// The format, the version, the identity, and the number of runs.
const IDENTITY_HEAD_BYTES: usize = 8 + 4 + IDENTITY_BYTES + 4;
/// A run: its number, and up to which size of the file its pieces count.
const RUN_BYTES: usize = 16;
/// The file has room for so many runs (design spec, section 8a, "When the file
/// changes").
const RUNS_MAX: usize = 1_024;

/// The seal or the checksum at the end of a file.
pub(crate) const CHECK_BYTES: usize = 32;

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
/// It is made when something is written, and so is the folder around it, but none
/// further out: so nothing brings a deleted session back. When one of the two is a
/// link, nothing is read or written (design spec, section 14a, "What is trusted").
///
/// Two of them that were not cloned from each other know nothing of each other. So
/// the program makes one for each file, and one bigjson has a session open at a
/// time.
#[derive(Clone)]
pub struct IndexFolder {
    path: PathBuf,
    seal: Seal,
    shared: Arc<Shared>,
}

/// What the clones share.
#[derive(Default)]
struct Shared {
    /// The folder that came after this one, when this one was cleared. Whoever
    /// writes holds it for reading.
    after: RwLock<Option<IndexFolder>>,
    /// Held while a file is replaced, so that nobody else writes the same one.
    replacing: Mutex<()>,
    /// Never held while something is written.
    known: Mutex<Known>,
}

#[derive(Default)]
struct Known {
    is_cleared: bool,
    /// What the file `identity` says. `None` as long as it was not read.
    saved: Option<Option<Saved>>,
    /// The number of this run.
    own: Option<u64>,
}

/// What the file `identity` says.
#[derive(Clone, PartialEq, Eq)]
struct Saved {
    identity: Identity,
    /// The number of each run, and up to which size of the file its pieces count.
    runs: Vec<(u64, u64)>,
}

/// A lock is held only for a few assignments, or by something that leaves nothing
/// half done behind it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl IndexFolder {
    /// Nothing is read or made here. `seal` is that of the file: see [`Seal`].
    #[must_use]
    pub fn new(path: PathBuf, seal: Seal) -> Self {
        Self {
            path,
            seal,
            shared: Arc::default(),
        }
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
        self.ask(|saved| saved.identity.clone())
    }

    /// Asks what is saved. `None` when nothing is, or when the folder was cleared.
    fn ask<T>(&self, question: impl FnOnce(&Saved) -> T) -> Option<T> {
        let mut known = lock(&self.shared.known);
        if known.is_cleared {
            return None;
        }
        let saved = known.saved.get_or_insert_with(|| self.read_saved());
        saved.as_ref().map(question)
    }

    /// The file is now in this state. [`Lines`](crate::jsonl::Lines) calls it itself
    /// after it has saved, with [`Kept::Session`](crate::jsonl::Kept::Session); the
    /// server calls it only for an empty folder.
    ///
    /// The numbers of all runs stay, so this is right only for the same file: it has
    /// grown, or nothing was saved. Else pieces of field indexes about the old file
    /// would be believed. For another file, [`clear`](Self::clear) comes first.
    ///
    /// # Errors
    ///
    /// [`Error::Write`], [`Error::NoSpace`].
    pub fn set_identity(&self, identity: &Identity) -> Result<(), Error> {
        self.set(identity, |_| true)
    }

    /// The same for a caller that knows only of one state that the file has grown from:
    /// `before`. When another one is saved here, nobody knows what the file was then,
    /// and the numbers of all runs go, that of this run too.
    pub(crate) fn set_grown_identity(
        &self,
        identity: &Identity,
        before: &Identity,
    ) -> Result<(), Error> {
        self.set(identity, |saved| saved == before || saved == identity)
    }

    /// Whether this is a clone of the other one.
    pub(crate) fn is_clone_of(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.shared, &other.shared)
    }

    /// `is_known` says of the saved state whether it is one of the same file.
    fn set(&self, identity: &Identity, is_known: impl Fn(&Identity) -> bool) -> Result<(), Error> {
        self.while_current(|| {
            let _alone = lock(&self.shared.replacing);
            let before = self.ask(Saved::clone);
            let own = lock(&self.shared.known).own;
            let known = before.as_ref().filter(|old| is_known(&old.identity));
            let mut runs = known.map_or_else(Vec::new, |old| old.runs.clone());
            for run in &mut runs {
                if Some(run.0) == own {
                    run.1 = identity.size;
                }
            }
            let identity = identity.clone();
            let keeps_own = runs.iter().any(|run| Some(run.0) == own);
            self.save(before.as_ref(), Saved { identity, runs })?;
            if !keeps_own {
                // The next piece gets a number that counts.
                lock(&self.shared.known).own = None;
            }
            Ok(())
        })
        .map(|_| ())
    }

    /// The number of this run, for each piece of a field index that is written. The
    /// first call writes it down beside the identity, on the disk, before it returns.
    /// The number that a cleared folder gives is worth nothing.
    ///
    /// # Errors
    ///
    /// [`Error::Write`], also when there is no identity yet, and [`Error::NoSpace`].
    pub fn stamp(&self) -> Result<u64, Error> {
        let known = |folder: &Self| lock(&folder.shared.known).own;
        if let Some(own) = known(self) {
            return Ok(own);
        }
        let stamp = self.while_current(|| {
            let _alone = lock(&self.shared.replacing);
            // Another thread can have been here first.
            if let Some(own) = known(self) {
                return Ok(own);
            }
            let before = self.ask(Saved::clone).ok_or_else(|| {
                let reason = indexes::STATE_NOT_SAVED.as_str();
                not_written(
                    &self.path.join(IDENTITY),
                    io::Error::new(io::ErrorKind::NotFound, reason),
                )
            })?;
            let mut after = before.clone();
            if after.runs.len() >= RUNS_MAX {
                after.runs.clear();
            }
            let is_new = |number: &u64| after.runs.iter().all(|run| run.0 != *number);
            let own = std::iter::repeat_with(random).find(is_new);
            let own = own.expect("there are more numbers than runs");
            after.runs.push((own, before.identity.size));
            self.save(Some(&before), after)?;
            lock(&self.shared.known).own = Some(own);
            Ok(own)
        })?;
        Ok(stamp.unwrap_or_else(random))
    }

    /// Whether a piece with this number, about bytes up to `end`, describes the file
    /// in the state of [`identity`](Self::identity). `false` for a number that is not
    /// written down.
    #[must_use]
    pub fn believes(&self, stamp: u64, end: u64) -> bool {
        let vouches = |&(number, size): &(u64, u64)| number == stamp && end <= size;
        self.ask(|saved| saved.runs.iter().any(vouches)) == Some(true)
    }

    /// Drops all indexes: the file is another one now, or the user wants new ones.
    /// Gives the folder anew. Whoever still holds this one or a clone of it writes
    /// nothing any more, and is told nothing.
    ///
    /// When it was cleared before, this clears the one that came after it. After an
    /// error it was given up all the same, and the next call goes on with what is
    /// left.
    ///
    /// # Errors
    ///
    /// [`Error::Write`].
    pub fn clear(&self) -> Result<Self, Error> {
        let mut after = self
            .shared
            .after
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(next) = &*after {
            let next = next.clone();
            drop(after);
            return next.clear();
        }
        {
            let mut known = lock(&self.shared.known);
            known.is_cleared = true;
            known.saved = None;
        }
        let new = Self::new(self.path.clone(), self.seal.clone());
        *after = Some(new.clone());
        // The lock is still held: the new one is not handed out before the old
        // files are gone.
        self.delete_all()?;
        Ok(new)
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
        let after = self.shared.after.read();
        let after = after.unwrap_or_else(PoisonError::into_inner);
        if after.is_some() {
            return Ok(None);
        }
        write().map(Some)
    }

    /// The saved record index of a container: its bytes, and when it was saved.
    #[must_use]
    pub fn record_index(&self, container: &ContainerPath) -> Option<(u64, SystemTime)> {
        if lock(&self.shared.known).is_cleared || !self.is_in_place() {
            return None;
        }
        let facts = fs::symlink_metadata(self.record_file(container)).ok()?;
        let saved = facts.is_file().then(|| facts.modified().ok())??;
        Some((facts.len(), saved))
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

    /// The saved record index of a container, without its seal. One above `max` bytes
    /// is not read.
    pub(crate) fn read_index(
        &self,
        container: &ContainerPath,
        max: u64,
    ) -> Result<Vec<u8>, Unusable> {
        if lock(&self.shared.known).is_cleared || !self.is_in_place() {
            return Err(Unusable::Other);
        }
        read_sealed(
            &self.record_file(container),
            max,
            &self.record_seal(container),
        )
    }

    /// Seals and writes the record index of a container. `None` when the folder was
    /// cleared.
    pub(crate) fn save_index(
        &self,
        container: &ContainerPath,
        mut content: Vec<u8>,
    ) -> Result<Option<()>, Error> {
        self.while_current(|| {
            content.extend(self.record_seal(container).of(&content));
            let _alone = lock(&self.shared.replacing);
            self.write(&self.record_file(container), &content)
        })
    }

    /// Deletes the record index of a container, because it is of no use.
    pub(crate) fn remove_index(&self, container: &ContainerPath) {
        let _ = self.while_current(|| {
            if self.is_in_place() {
                delete(&self.record_file(container))?;
            }
            Ok(())
        });
    }

    fn record_seal(&self, container: &ContainerPath) -> Seal {
        self.seal.within("records", &name_of(container))
    }

    fn record_file(&self, container: &ContainerPath) -> PathBuf {
        self.path.join(name_of(container) + INDEX_END)
    }

    /// Whether the folder is there, and neither it nor the one around it is a link.
    fn is_in_place(&self) -> bool {
        self.places()
            .all(|place| fs::symlink_metadata(place).is_ok_and(|facts| facts.is_dir()))
    }

    /// The folder around this one, and this one.
    fn places(&self) -> impl Iterator<Item = &Path> {
        let around = self.path.parent();
        let around = around.filter(|around| !around.as_os_str().is_empty());
        around.into_iter().chain([&*self.path])
    }

    /// Makes the folder and the one around it, as far as they are missing.
    pub(crate) fn make(&self) -> io::Result<()> {
        for place in self.places() {
            match fs::symlink_metadata(place) {
                Ok(facts) if facts.is_dir() => {}
                Ok(_) => {
                    let reason = indexes::FOLDER_TAKEN.as_str();
                    return Err(io::Error::new(io::ErrorKind::NotADirectory, reason));
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => make_folder(place)?,
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn read_saved(&self) -> Option<Saved> {
        if !self.is_in_place() {
            return None;
        }
        let max = IDENTITY_HEAD_BYTES + RUNS_MAX * RUN_BYTES + CHECK_BYTES;
        let seal = self.seal.within(IDENTITY, "");
        let path = self.path.join(IDENTITY);
        Saved::read(&read_sealed(&path, max as u64, &seal).ok()?)
    }

    /// Writes the file `identity`, unless it says this already. The caller holds
    /// `replacing`.
    fn save(&self, before: Option<&Saved>, after: Saved) -> Result<(), Error> {
        if before == Some(&after) {
            return Ok(());
        }
        let mut bytes = after.to_bytes();
        bytes.extend(self.seal.within(IDENTITY, "").of(&bytes));
        self.write(&self.path.join(IDENTITY), &bytes)?;
        lock(&self.shared.known).saved = Some(Some(after));
        Ok(())
    }

    /// Puts a file with these bytes in the place of the old one, so that nobody ever
    /// reads half a file. The caller holds `replacing`.
    fn write(&self, path: &Path, bytes: &[u8]) -> Result<(), Error> {
        let write = || {
            self.make()?;
            let named = |end: &str| {
                let mut name = path.to_owned().into_os_string();
                name.push(end);
                PathBuf::from(name)
            };
            let mut temporary = named(TEMPORARY_END);
            if is_folder(&temporary) {
                // Somebody else has made it, so it stays.
                temporary = named(&format!(".{:016x}{TEMPORARY_END}", random()));
            }
            // One of a crash, or a link that somebody has put there.
            match patiently(|| fs::remove_file(&temporary)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
            let written = write_new(&temporary, bytes)
                .and_then(|()| patiently(|| fs::rename(&temporary, path)));
            if written.is_err() {
                let _ = fs::remove_file(&temporary);
            }
            written
        };
        write().map_err(|reason| not_written(path, reason))
    }

    /// Deletes what bigjson has written here.
    fn delete_all(&self) -> Result<(), Error> {
        if !self.is_in_place() {
            return Ok(());
        }
        let (files, folders) = self.own_files();
        files.iter().try_for_each(|file| delete(file))?;
        for folder in folders {
            // A link to a folder goes, but not what it leads to. One with a note in it
            // stays.
            let _ = fs::remove_file(&folder).or_else(|_| fs::remove_dir(&folder));
        }
        Ok(())
    }

    /// The files that bigjson has written here, in the order in which they are deleted,
    /// and then the folders of the field indexes.
    ///
    /// A crash can come after each of them. A record index counts by itself, so these
    /// go first. Field indexes count only with the numbers in the file `identity`, so
    /// that goes before them.
    fn own_files(&self) -> (Vec<PathBuf>, Vec<PathBuf>) {
        let (mut files, mut fields, mut folders) = (Vec::new(), Vec::new(), Vec::new());
        let mut identity = vec![self.path.join(IDENTITY)];
        for entry in entries(&self.path) {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let complete = without_temporary_end(name);
            if complete == IDENTITY && name != IDENTITY {
                identity.push(entry.path());
            } else if complete.strip_suffix(INDEX_END).is_some_and(is_container) {
                files.push(entry.path());
            } else if is_container(name) {
                fields.extend(field_files(&entry.path()));
                folders.push(entry.path());
            }
        }
        files.append(&mut identity);
        files.append(&mut fields);
        (files, folders)
    }
}

/// The name that a temporary file gets when it is complete. Any other name is given
/// back.
fn without_temporary_end(name: &str) -> &str {
    let Some(complete) = name.strip_suffix(TEMPORARY_END) else {
        return name;
    };
    match complete.rsplit_once('.') {
        Some((before, number)) if is_container(number) => before,
        _ => complete,
    }
}

impl Saved {
    fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = IDENTITY_FORMAT.to_vec();
        bytes.extend(IDENTITY_VERSION.to_le_bytes());
        bytes.extend(identity_bytes(&self.identity));
        let count = u32::try_from(self.runs.len()).expect("there are few runs");
        bytes.extend(count.to_le_bytes());
        for (number, size) in &self.runs {
            bytes.extend(number.to_le_bytes());
            bytes.extend(size.to_le_bytes());
        }
        bytes
    }

    /// `None` when these are not the bytes of [`to_bytes`](Self::to_bytes).
    fn read(bytes: &[u8]) -> Option<Self> {
        let rest = bytes.strip_prefix(IDENTITY_FORMAT)?;
        let rest = rest.strip_prefix(&IDENTITY_VERSION.to_le_bytes())?;
        let (identity, rest) = rest.split_first_chunk()?;
        let (count, runs) = rest.split_first_chunk()?;
        let (runs, []) = runs.as_chunks::<RUN_BYTES>() else {
            return None;
        };
        let is_whole = u32::from_le_bytes(*count) as usize == runs.len() && runs.len() <= RUNS_MAX;
        let run = |run: &[u8; RUN_BYTES]| {
            let (numbers, _) = run.as_chunks::<8>();
            (
                u64::from_le_bytes(numbers[0]),
                u64::from_le_bytes(numbers[1]),
            )
        };
        let identity = read_identity(identity)?;
        is_whole.then(|| Self {
            identity,
            runs: runs.iter().map(run).collect(),
        })
    }
}

/// The bytes of an identity: the size; the modification time as 0 (before 1970) or
/// 1, seconds and nanoseconds; both hashes.
pub(crate) fn identity_bytes(identity: &Identity) -> [u8; IDENTITY_BYTES] {
    let (after_1970, distance) = match identity.modified.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(after) => (1, after),
        Err(before) => (0, before.duration()),
    };
    let mut bytes = Vec::with_capacity(IDENTITY_BYTES);
    bytes.extend(identity.size.to_le_bytes());
    bytes.push(after_1970);
    bytes.extend(distance.as_secs().to_le_bytes());
    bytes.extend(distance.subsec_nanos().to_le_bytes());
    bytes.extend(identity.head);
    bytes.extend(identity.tail);
    bytes.try_into().expect("the parts have fixed sizes")
}

fn read_identity(bytes: &[u8; IDENTITY_BYTES]) -> Option<Identity> {
    let (size, rest) = bytes.split_first_chunk()?;
    let (after_1970, rest) = rest.split_first()?;
    let (seconds, rest) = rest.split_first_chunk()?;
    let (nanoseconds, rest) = rest.split_first_chunk()?;
    let (head, tail) = rest.split_first_chunk()?;
    let nanoseconds = u32::from_le_bytes(*nanoseconds);
    if nanoseconds >= 1_000_000_000 {
        return None;
    }
    let distance = Duration::new(u64::from_le_bytes(*seconds), nanoseconds);
    let modified = match after_1970 {
        0 => SystemTime::UNIX_EPOCH.checked_sub(distance),
        1 => SystemTime::UNIX_EPOCH.checked_add(distance),
        _ => None,
    };
    Some(Identity {
        size: u64::from_le_bytes(*size),
        modified: modified?,
        head: *head,
        tail: tail.try_into().ok()?,
    })
}

/// A number that nobody has had before. It is no secret, so it need not be hard to
/// guess.
pub(crate) fn random() -> u64 {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    RandomState::new().hash_one((now.unwrap_or_default(), std::process::id()))
}

/// The hash of a container path, written as in the protocol.
pub(crate) fn hash_of(container: &ContainerPath) -> [u8; 32] {
    Sha256::digest(text_of(container)).into()
}

/// How the indexes of a container are named: the first 8 bytes of its hash.
pub(crate) fn name_of(container: &ContainerPath) -> String {
    let hash = hash_of(container);
    hash[..8].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A container path as in the protocol: `["8421376","items",3]`.
fn text_of(container: &ContainerPath) -> String {
    let ContainerPath::Inside { record, steps } = container else {
        return "[]".to_owned();
    };
    let steps = steps.iter().map(|step| match step {
        PathStep::Key(name) => quoted(name),
        PathStep::Position(position) => position.to_string(),
    });
    let parts: Vec<String> = [format!("\"{record}\"")].into_iter().chain(steps).collect();
    format!("[{}]", parts.join(","))
}

/// A JSON string with only the escapes that it needs.
fn quoted(text: &str) -> String {
    let mut quoted = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            '\u{8}' => quoted.push_str("\\b"),
            '\u{c}' => quoted.push_str("\\f"),
            control if control < ' ' => quoted += &format!("\\u{:04x}", u32::from(control)),
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

/// Why a saved file is not used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unusable {
    /// It is not there, or it is a sound one about another state of the file.
    Other,
    /// Its bytes are not what was written for this place, another version wrote them,
    /// or it is larger than it can be.
    Damaged,
}

/// Reads a file that ends with a check over all that is before it, and gives that. A
/// file above `max` bytes is not read.
pub(crate) fn read_checked(
    path: &Path,
    max: u64,
    check: impl FnOnce(&[u8]) -> [u8; CHECK_BYTES],
) -> Result<Vec<u8>, Unusable> {
    let file = File::open(path).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => Unusable::Other,
        _ => Unusable::Damaged,
    })?;
    let length = file.metadata().map(|facts| facts.len());
    if length.map_or(true, |length| length > max) {
        return Err(Unusable::Damaged);
    }
    // The file can grow after its length was asked.
    let mut bytes = Vec::new();
    let read = file.take(max.saturating_add(1)).read_to_end(&mut bytes);
    if read.is_err() || bytes.len() as u64 > max {
        return Err(Unusable::Damaged);
    }
    let (content, end) = bytes
        .split_last_chunk::<CHECK_BYTES>()
        .ok_or(Unusable::Damaged)?;
    if check(content) != *end {
        return Err(Unusable::Damaged);
    }
    bytes.truncate(bytes.len() - CHECK_BYTES);
    Ok(bytes)
}

/// The same for a file in a session: its check is the seal, and it is no link.
fn read_sealed(path: &Path, max: u64, seal: &Seal) -> Result<Vec<u8>, Unusable> {
    let facts = fs::symlink_metadata(path).map_err(|_| Unusable::Other)?;
    if !facts.is_file() {
        return Err(Unusable::Other);
    }
    read_checked(path, max, |content| seal.of(content))
}

pub(crate) fn not_written(path: &Path, reason: io::Error) -> Error {
    let path = path.to_owned();
    match reason.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Error::NoSpace { path },
        _ => Error::Write { path, reason },
    }
}

/// Makes a folder that only the user can look into.
pub(crate) fn make_folder(path: &Path) -> io::Result<()> {
    // Only Unix changes it.
    #[cfg_attr(not(unix), expect(unused_mut))]
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    match builder.create(path) {
        // Another thread was faster.
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        made => made,
    }
}

/// Writes a file that is not there yet and that only the user can read. It is on the
/// disk when this returns.
pub(crate) fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// How long [`patiently`] tries again.
const PATIENCE: Duration = Duration::from_secs(1);

thread_local! {
    /// What is left of the time that all calls in [`with_one_patience`] have together.
    static PATIENCE_LEFT: Cell<Option<Duration>> = const { Cell::new(None) };
}

/// Renames or deletes a file. On Windows another program that has it open for a moment is a
/// reason to try again for a second: a virus scanner looks into each new file.
///
/// # Errors
///
/// Those of `action`, the last time.
pub fn patiently<T>(action: impl Fn() -> io::Result<T>) -> io::Result<T> {
    patiently_while(is_held, action)
}

fn patiently_while<T>(
    is_held: impl Fn(&io::Error) -> bool,
    action: impl Fn() -> io::Result<T>,
) -> io::Result<T> {
    let shared = PATIENCE_LEFT.get();
    let most = shared.unwrap_or(PATIENCE);
    let begun = Instant::now();
    let mut has_waited = false;
    let done = loop {
        match action() {
            Err(error) if is_held(&error) && begun.elapsed() < most => {
                has_waited = true;
                std::thread::sleep(Duration::from_millis(20));
            }
            done => break done,
        }
    };
    if has_waited && shared.is_some() {
        PATIENCE_LEFT.set(Some(most.saturating_sub(begun.elapsed())));
    }
    done
}

/// Runs `work`, in which all calls of [`patiently`] on this thread wait for a second
/// together, and not each of them. For many files, one after another, while somebody waits.
pub fn with_one_patience<T>(work: impl FnOnce() -> T) -> T {
    /// Puts back what was there, also after a panic: the thread goes on to other work.
    struct Before(Option<Duration>);
    impl Drop for Before {
        fn drop(&mut self) {
            PATIENCE_LEFT.set(self.0);
        }
    }
    let before = Before(PATIENCE_LEFT.get());
    PATIENCE_LEFT.set(Some(before.0.unwrap_or(PATIENCE)));
    work()
}

/// Access denied, a sharing violation or a lock violation. The first can have other reasons.
fn is_held(error: &io::Error) -> bool {
    cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

/// Whether a folder has this name, and not a link to one.
fn is_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|facts| facts.is_dir())
}

/// Deletes a file, or a link that has its name. A folder there is not ours.
fn delete(path: &Path) -> Result<(), Error> {
    if is_folder(path) {
        return Ok(());
    }
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(not_written(path, error)),
        _ => Ok(()),
    }
}

/// The files of the field indexes of a container.
fn field_files(folder: &Path) -> impl Iterator<Item = PathBuf> {
    entries(folder).filter_map(|entry| {
        let name = entry.file_name();
        let (stem, _) = name.to_str()?.split_once('.')?;
        is_field_file(stem).then(|| entry.path())
    })
}

/// Whether a file of field indexes begins like this: `records`, or 8 hex digits.
fn is_field_file(stem: &str) -> bool {
    stem == "records" || (stem.len() == 8 && stem.bytes().all(is_hex))
}

/// Whether this is how the indexes of a container are named: 16 hex digits.
fn is_container(name: &str) -> bool {
    name.len() == 16 && name.bytes().all(is_hex)
}

fn is_hex(byte: u8) -> bool {
    matches!(byte, b'0'..=b'9' | b'a'..=b'f')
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_container_is_named_as_in_the_protocol() {
        let key = |name: &str| PathStep::Key(name.to_owned());
        let path = |record, steps| ContainerPath::Inside { record, steps };
        let hard = "\"\\/\n\r\t\u{8}\u{c}\u{1}\u{1f}\u{7f}é漢🙂\u{2028}";
        let rows = [
            (ContainerPath::File, json!([])),
            (path(0, vec![]), json!(["0"])),
            (
                path(8_421_376, vec![key("items"), PathStep::Position(3)]),
                json!(["8421376", "items", 3]),
            ),
            (path(1, vec![key(hard), key("")]), json!(["1", hard, ""])),
        ];
        for (path, expected) in rows {
            assert_eq!(text_of(&path), expected.to_string());
        }
        // The first digits of the SHA-256 of `[]`.
        assert_eq!(name_of(&ContainerPath::File), "4f53cda18c2baa0c");
    }

    #[test]
    fn a_crash_while_clearing_leaves_nothing_that_counts() {
        let place = tempfile::tempdir().expect("a folder");
        let folder = || IndexFolder::new(place.path().join("a"), Seal::new([1; 32]));
        let identity = Identity {
            size: 7,
            modified: SystemTime::UNIX_EPOCH,
            head: [1; 32],
            tail: [2; 32],
        };
        // The crash comes after so many of the three files.
        for step in 0..=3 {
            let whole = folder();
            whole.set_identity(&identity).expect("it writes");
            let stamp = whole.stamp().expect("it writes");
            let saved = whole.save_index(&ContainerPath::File, vec![1, 2, 3]);
            assert_eq!(saved.expect("it writes"), Some(()));
            let fields = whole.path().join("0123456789abcdef");
            make_folder(&fields).expect("it is made");
            fs::write(fields.join("records.data"), b"x").expect("it writes");
            let (files, _) = whole.own_files();
            assert_eq!(files.len(), 3);
            for file in &files[..step] {
                delete(file).expect("it is deleted");
            }
            let left = folder();
            let has_index = left.record_index(&ContainerPath::File).is_some();
            assert_eq!(has_index, step == 0);
            // As long as there are field indexes without their numbers, none counts.
            assert_eq!(left.believes(stamp, 7), step < 2);
            assert_eq!(fields.join("records.data").exists(), step < 3);
        }
    }

    /// As a virus scanner does, which allows nobody to replace the file meanwhile.
    #[test]
    #[cfg(windows)]
    fn an_index_that_another_program_reads_for_a_moment_is_replaced() {
        use std::os::windows::fs::OpenOptionsExt as _;
        const READ_BESIDE: u32 = 1;

        let place = tempfile::tempdir().expect("a folder");
        let folder = IndexFolder::new(place.path().join("a"), Seal::new([1; 32]));
        let identity = Identity {
            size: 7,
            modified: SystemTime::UNIX_EPOCH,
            head: [1; 32],
            tail: [2; 32],
        };
        folder.set_identity(&identity).expect("it writes");
        let save = |content: &[u8]| folder.save_index(&ContainerPath::File, content.to_vec());
        save(b"old").expect("it writes");
        let path = folder.record_file(&ContainerPath::File);
        let mut alone = OpenOptions::new();
        alone.read(true).share_mode(READ_BESIDE);
        let held = alone.open(&path).expect("it is there");
        // It is held: without patience nobody can replace it.
        let other = place.path().join("other");
        fs::write(&other, b"x").expect("it writes");
        fs::rename(&other, &path).expect_err("somebody has it open");
        let reader = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        save(b"new").expect("it waits, and writes");
        reader.join().expect("it ends");
        assert!(fs::read(&path).expect("it is there").starts_with(b"new"));
    }

    /// Each of these files stays open in another program.
    #[test]
    fn many_files_wait_for_one_time_together() {
        let held = || {
            let tries = Cell::new(0);
            let done: io::Result<()> = patiently_while(
                |_| true,
                || {
                    tries.set(tries.get() + 1);
                    Err(io::ErrorKind::PermissionDenied.into())
                },
            );
            done.expect_err("it is held");
            tries.get()
        };
        let tries: Vec<u32> = with_one_patience(|| (0..12).map(|_| held()).collect());
        // The first one takes all of the time, and the others are still tried.
        assert!(tries[0] > 1, "{tries:?}");
        assert_eq!(tries[1..], [1; 11]);
        // After it each has its own again, also when it has ended with a panic.
        let panic = std::panic::catch_unwind(|| with_one_patience(|| panic!("on purpose")));
        assert!(panic.is_err());
        assert_eq!(PATIENCE_LEFT.get(), None);
        assert!(held() > 1);
    }

    /// Only waiting counts, however long the work itself takes.
    #[test]
    fn what_is_not_held_takes_nothing_of_the_time() {
        with_one_patience(|| {
            let slow = || {
                std::thread::sleep(Duration::from_millis(5));
                Ok(())
            };
            patiently(slow).expect("it is done");
            assert_eq!(PATIENCE_LEFT.get(), Some(PATIENCE));
        });
    }

    #[test]
    fn numbers_of_runs_differ() {
        let numbers: std::collections::HashSet<u64> = (0..1_000).map(|_| random()).collect();
        assert_eq!(numbers.len(), 1_000);
    }
}
