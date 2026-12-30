//! The file that a writer makes: it has a name of its own until it is complete.

use std::ffi::OsStr;
use std::fs::{self, File, Metadata, OpenOptions, TryLockError as NoLock};
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::Duration;

use bigjson_text::{Text, files, saving};

use super::not_written;
use crate::error::Error;
use crate::source::Facts;

/// How much of the name of the target is in the name of the temporary file. All
/// of it could make a name that is too long for the system.
const NAME_PART_MAX_BYTES: usize = 100;

/// How often another random name is tried.
const NAMES_MAX: usize = 100;

/// What stands between the name of the target and the number in a temporary name.
const MARK: &str = ".bigjson-";

/// What a temporary name ends with.
const ENDING: &str = ".tmp";

/// How often a reader tries the lock of what a crash has left, and what lies between.
#[cfg(unix)]
const HOLD_TRIES: usize = 10;
#[cfg(unix)]
const HOLD_PAUSE: Duration = Duration::from_millis(5);

/// The calls that a test lets fail.
#[derive(Clone, Copy)]
pub(super) struct System {
    /// Opens a file as if to append to it.
    pub open_to_append: fn(&Path) -> io::Result<File>,
    /// Gives a file this owner, if one is named, and this group.
    pub give_owner: fn(&File, Option<u32>, u32) -> io::Result<()>,
    /// Takes the lock of a file, without waiting for it.
    #[cfg_attr(not(unix), expect(dead_code))]
    pub try_lock: fn(&File) -> Result<(), NoLock>,
    /// Returns when all of a file is on the disk.
    pub sync: fn(&File) -> io::Result<()>,
    /// Waits before a further look.
    pub pause: fn(Duration),
    /// The facts of a file as a system says them that writes down its times less exactly.
    pub facts: fn(Facts) -> Facts,
    /// How long two changes of a file with such facts can have the same time.
    pub tick: fn(&Facts) -> Duration,
    /// A number for a temporary name.
    pub number: fn() -> u64,
}

impl Default for System {
    fn default() -> Self {
        Self {
            // With the right to read, because a pipe would else wait for its reader.
            open_to_append: |path| OpenOptions::new().read(true).append(true).open(path),
            #[cfg(unix)]
            give_owner: |file, owner, group| std::os::unix::fs::fchown(file, owner, Some(group)),
            #[cfg(not(unix))]
            give_owner: |_, _, _| Ok(()),
            try_lock: File::try_lock,
            sync: File::sync_all,
            pause: std::thread::sleep,
            facts: |facts| facts,
            tick: tick_of,
            number: || RandomState::new().hash_one(0),
        }
    }
}

/// The clock of a system for the times of files goes on every few milliseconds. Some file
/// systems keep whole seconds only, or every second one. A time without a part of a second
/// is taken for one of those. The clock for the times of files is a little behind the one
/// that a program reads, so those get the few milliseconds, too.
fn tick_of(facts: &Facts) -> Duration {
    const OF_THE_SYSTEM: Duration = Duration::from_millis(20);
    const OF_SECONDS: Duration = Duration::from_millis(2_020);
    if facts.last_change().subsec_nanos() == 0 {
        OF_SECONDS
    } else {
        OF_THE_SYSTEM
    }
}

/// The temporary files of this process that are still there.
static UNFINISHED: Mutex<Vec<Arc<Unfinished>>> = Mutex::new(Vec::new());

/// What [`delete_unfinished`] has found.
///
/// The later one is the one that is further.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Left {
    /// Nothing: no export has begun its file, or all have ended.
    Nothing,
    /// Unfinished files, which are gone now. Their exports fail.
    Deleted,
    /// An export is just giving its file the name, on a disk that takes long. It can have
    /// it already, so it was left alone.
    Finishing,
    /// A new file has its name and all of its bytes. The disk takes long to bring the
    /// name itself to its place.
    Finished,
}

/// Deletes every file that an export or a save of this process has not finished. For a
/// program that ends at once: an export that brings its last bytes to the disk, or works on
/// a large record, does not hear its signal before that is done.
///
/// It never waits for an export. With several of them, all that can be deleted are, and the
/// answer is about the one that is the furthest.
pub fn delete_unfinished() -> Left {
    let unfinished = lock(&UNFINISHED);
    unfinished
        .iter()
        .map(|one| {
            // Held while the file gets its name. It gets none after this.
            let naming = one.naming.try_lock();
            if one.is_named.load(Ordering::Acquire) {
                Left::Finished
            } else if matches!(naming, Err(TryLockError::WouldBlock)) {
                Left::Finishing
            } else {
                one.delete();
                Left::Deleted
            }
        })
        .max()
        .unwrap_or(Left::Nothing)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where a new file is to go.
pub(super) struct Target<'a> {
    path: &'a Path,
    overwrite: bool,
    /// The file that is to be replaced, when its bits are taken from here.
    old: Option<Metadata>,
    /// The permission bits of the temporary file, before the system takes away those that
    /// no new file has. `None`: those of every new file.
    #[cfg_attr(not(unix), expect(dead_code))]
    bits: Option<u32>,
    system: System,
}

/// The bits of a file that nobody else may open.
const CLOSED: u32 = 0o600;

impl<'a> Target<'a> {
    /// Looks at the target and writes nothing.
    pub fn look_at(path: &'a Path, overwrite: bool) -> Result<Self, Error> {
        // A link is not followed. The caller has decided where the file goes,
        // and a link that is put there later must not lead elsewhere.
        let old = match fs::symlink_metadata(path) {
            Ok(facts) => Some(facts),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(not_written(path, error)),
        };
        if let Some(old) = &old {
            if !overwrite {
                return Err(exists(path));
            }
            // A link is replaced itself, but not one to a pipe or a device, or to a file that
            // has lost its name: whoever names it wants the bytes to go there. One that leads
            // nowhere has no such facts.
            let there = if old.is_symlink() {
                fs::metadata(path).ok()
            } else {
                Some(old.clone())
            };
            let has_no_name = || fs::canonicalize(path).is_err() || leads_through_the_system(path);
            if there.is_some() && has_no_name() {
                let reason = files::LEADS_TO_NO_NAME.as_str();
                let reason = io::Error::new(io::ErrorKind::InvalidInput, reason);
                return Err(not_written(path, reason));
            }
            if let Some(there) = there.filter(|there| !there.is_file()) {
                let reason = if there.is_dir() {
                    io::Error::new(io::ErrorKind::IsADirectory, files::A_FOLDER.as_str())
                } else {
                    io::Error::new(io::ErrorKind::InvalidInput, files::NOT_REGULAR.as_str())
                };
                return Err(not_written(path, reason));
            }
        }
        let old = old.filter(Metadata::is_file);
        Ok(Self {
            path,
            overwrite,
            // The old file can be closed to others. The new one is, too, until it gets the
            // same bits.
            bits: old.as_ref().map(|_| CLOSED),
            old,
            system: System::default(),
        })
    }

    /// The place of a file that is saved. [`may_be_replaced`] and [`may_be_written`] have
    /// looked at it.
    pub fn in_place(path: &'a Path, system: System) -> Self {
        Self {
            path,
            overwrite: true,
            old: None,
            bits: Some(CLOSED),
            system,
        }
    }

    /// A new file does not show others what they cannot read in `old`.
    #[cfg(unix)]
    pub fn closed_like(mut self, old: &Metadata) -> Self {
        use std::os::unix::fs::PermissionsExt;

        const EVERY_NEW_FILE: u32 = 0o666;
        self.bits
            .get_or_insert(old.permissions().mode() & EVERY_NEW_FILE | CLOSED);
        self
    }

    /// Windows has no such bits: the rights come from the folder.
    #[cfg(not(unix))]
    pub fn closed_like(self, _old: &Metadata) -> Self {
        self
    }

    /// Makes the temporary file in the folder of the target.
    pub fn begin(&self) -> Result<(File, Temporary), Error> {
        self.create().map_err(|error| not_written(self.path, error))
    }

    fn create(&self) -> io::Result<(File, Temporary)> {
        let beginning = beginning_of(self.path).ok_or(io::ErrorKind::InvalidInput)?;
        // An existing file is never opened, so nothing depends on how hard the
        // number is to guess.
        for number in (0..NAMES_MAX).map(|_| (self.system.number)()) {
            let path = self
                .path
                .with_file_name(format!("{beginning}{number:016x}{ENDING}"));
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            if let Some(bits) = self.bits {
                std::os::unix::fs::OpenOptionsExt::mode(&mut options, bits);
            }
            // No lock there: it would also stop the second handle from reading. As long as
            // this one is open, nobody can write to the file or delete it.
            #[cfg(windows)]
            {
                const FILE_SHARE_READ: u32 = 1;
                std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, FILE_SHARE_READ);
            }
            match options.open(&path) {
                Ok(file) => {
                    let own = Own::of(&file, &path)?;
                    if self.is_guarded(&file, &own, &path) {
                        return Ok((file, Temporary::new(path, own)));
                    }
                    own.delete(&path);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    /// Takes the lock that says that somebody still writes this new file. Between its birth
    /// and this, whoever [clears](clear) the folder can have taken the lock or the name.
    /// `false`: another file must be made. A system that knows no locks gives none to those
    /// either.
    #[cfg(unix)]
    fn is_guarded(&self, file: &File, own: &Own, path: &Path) -> bool {
        match (self.system.try_lock)(file) {
            Err(NoLock::WouldBlock) => false,
            Ok(()) | Err(NoLock::Error(_)) => own.is_at(path, None),
        }
    }

    #[cfg(not(unix))]
    fn is_guarded(&self, _file: &File, _own: &Own, _path: &Path) -> bool {
        true
    }

    /// Gives the complete file, which has `size` bytes, the name of the target.
    /// It is closed already: Windows may give no open file another name.
    ///
    /// Others can have a right to write to the folder. So the temporary name is
    /// not trusted: what has it now must still be the file that was written.
    pub fn finish(&self, temporary: Temporary, size: u64) -> Result<(), Error> {
        self.take_bits(&temporary)
            .and_then(|()| self.finish_then(temporary, size, || self.sync_folder()))
            .map_err(|error| self.not_finished(error))
    }

    /// The same for a file that has its bits. `sync_folder` is what comes after it has its
    /// name.
    pub fn finish_then(
        &self,
        temporary: Temporary,
        size: u64,
        sync_folder: impl FnOnce(),
    ) -> io::Result<()> {
        let give_name = if self.overwrite {
            |from: &Path, to: &Path| fs::rename(from, to)
        } else {
            name_new
        };
        self.finish_by(temporary, size, give_name, sync_folder)
    }

    /// The error of a file that did not get its name.
    pub fn not_finished(&self, error: io::Error) -> Error {
        // Only without `overwrite` does the system say this.
        if error.kind() == io::ErrorKind::AlreadyExists {
            exists(self.path)
        } else {
            not_written(self.path, error)
        }
    }

    /// Gives the new file the permission bits of the one that it replaces.
    pub fn take_bits(&self, temporary: &Temporary) -> io::Result<()> {
        let old = self.old.as_ref();
        old.map_or(Ok(()), |old| {
            temporary.0.own.take_bits_of(old, self.system.give_owner)
        })
    }

    /// Takes from a new file, which replaces none, what `old` gives its own group only. The
    /// rest was taken when it was [made](Self::closed_like).
    #[cfg(unix)]
    pub fn close_to_the_group(&self, temporary: &Temporary, old: &Metadata) -> io::Result<()> {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};

        if self.old.is_some() {
            return Ok(());
        }
        temporary.0.own.with(|file| {
            let own = file.metadata()?;
            if own.gid() == old.gid() {
                return Ok(());
            }
            let bits = without_the_group(old.permissions().mode() & 0o777) | CLOSED;
            let bits = own.permissions().mode() & bits;
            file.set_permissions(fs::Permissions::from_mode(bits))
        })
    }

    /// Windows has no such bits.
    #[cfg(not(unix))]
    pub fn close_to_the_group(&self, _temporary: &Temporary, _old: &Metadata) -> io::Result<()> {
        Ok(())
    }

    /// Gives the new file the permission bits of `old`. When root replaces the file of
    /// somebody else, it goes on belonging to them, if the system allows it.
    pub fn take_rights(&self, temporary: &Temporary, old: &Metadata) -> io::Result<()> {
        let own = &temporary.0.own;
        // First, because it can take bits away.
        #[cfg(unix)]
        own.take_owner_of(old, self.system.give_owner);
        own.take_bits_of(old, self.system.give_owner)
    }

    /// `give_name` as in [`name`](Self::name), and `sync_folder` comes at the end.
    fn finish_by(
        &self,
        temporary: Temporary,
        size: u64,
        give_name: impl FnOnce(&Path, &Path) -> io::Result<()>,
        sync_folder: impl FnOnce(),
    ) -> io::Result<()> {
        let Unfinished {
            path,
            own,
            naming,
            is_named,
        } = &*temporary.0;
        // Until this returns. Whoever deletes what is unfinished has done so before.
        let naming = lock(naming);
        self.name(path, own, size, give_name)?;
        is_named.store(true, Ordering::Release);
        own.delete(path);
        sync_folder();
        drop(naming);
        // It is forgotten when `temporary` goes, which asks nothing of the disk any more. So
        // whoever asks what is unfinished hears of a finished file until then.
        own.close();
        Ok(())
    }

    /// `give_name` takes the old and the new name. A test can do something of its
    /// own in it, between the two looks at the file.
    fn name(
        &self,
        temporary: &Path,
        own: &Own,
        size: u64,
        give_name: impl FnOnce(&Path, &Path) -> io::Result<()>,
    ) -> io::Result<()> {
        if !own.is_at(temporary, Some(size)) {
            // With its folder it can be gone from there. That the system tells.
            fs::symlink_metadata(temporary)?;
            return Err(taken());
        }
        give_name(temporary, self.path)?;
        // It can have been changed after the first look. That cannot be undone,
        // but it must not be called a success.
        if own.has_name(self.path, size) {
            Ok(())
        } else {
            Err(taken())
        }
    }

    /// Brings the new name to the disk. Not every file system can do this, and
    /// the file is complete without it.
    pub fn sync_folder(&self) {
        #[cfg(unix)]
        let _ = File::open(folder_of(self.path)).and_then(|folder| folder.sync_all());
    }
}

/// The error of a new file whose name leads to another one.
pub(super) fn taken() -> io::Error {
    io::Error::other(files::NEW_FILE_DISPLACED.as_str())
}

/// The folder in which a file lies.
pub(super) fn folder_of(path: &Path) -> &Path {
    match path.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    }
}

/// Whether a link leads on through one that the system has made for a file that is open
/// somewhere, as `/dev/stdout` does. Whoever names it means that open file, and not the path
/// that it has at the moment, or had.
fn leads_through_the_system(path: &Path) -> bool {
    const LINKS_MAX: usize = 40;
    let mut at = path.to_owned();
    for _ in 0..LINKS_MAX {
        let Ok(next) = fs::read_link(&at) else {
            return false;
        };
        // Not all of `/dev`: people keep files in `/dev/shm`.
        let is_of_the_system = |folder: PathBuf| {
            folder.starts_with("/proc")
                || [Path::new("/dev"), Path::new("/dev/fd")].contains(&&*folder)
        };
        if fs::canonicalize(folder_of(&at)).is_ok_and(is_of_the_system) {
            return true;
        }
        at = folder_of(&at).join(next);
    }
    false
}

fn cannot_replace(reason: &Text) -> Error {
    let reason = reason.clone();
    Error::CannotReplace { reason }
}

/// The error of the system for a file that must be there.
fn gone(error: io::Error) -> Error {
    match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => Error::Changed,
        _ => Error::Read(error),
    }
}

/// Whether the system refuses it for good.
pub(super) fn is_forbidden(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
    )
}

/// Whether another program holds the file onto which a rename was refused.
#[cfg(windows)]
pub(super) fn is_held(error: &io::Error) -> bool {
    codes::is_held(error.raw_os_error())
}

/// The same for a file that was to be opened.
#[cfg(windows)]
fn is_held_from_opening(error: &io::Error) -> bool {
    codes::is_held_from_opening(error.raw_os_error())
}

/// What Windows says of a file that another program has open.
#[cfg(any(windows, test))]
mod codes {
    /// To whoever opens it: sharing violation, lock violation. "Access denied" says there that
    /// this user may not write to the file, whoever has it open.
    pub(super) fn is_held_from_opening(code: Option<i32>) -> bool {
        matches!(code, Some(32 | 33))
    }

    /// To whoever renames another file onto it: "access denied", too. That the file may be
    /// written was looked at before.
    pub(super) fn is_held(code: Option<i32>) -> bool {
        code == Some(5) || is_held_from_opening(code)
    }
}

/// Only Windows says this.
#[cfg(not(windows))]
pub(super) fn is_held(_error: &io::Error) -> bool {
    false
}

#[cfg(not(windows))]
fn is_held_from_opening(_error: &io::Error) -> bool {
    false
}

/// Whether a new file can take the place of this one: by what the system says of the file
/// and its folder, and nothing is tried. `true`: it also has a name that a crash has left,
/// and which [`clear`] takes away.
pub(super) fn may_be_replaced(path: &Path) -> Result<bool, Error> {
    let facts = fs::symlink_metadata(path).map_err(gone)?;
    if !facts.is_file() {
        return Err(cannot_replace(&saving::NOT_REGULAR));
    }
    let (names, ours) = names_of(path, &facts);
    if names > 1 {
        return Err(cannot_replace(&saving::has_names(names)));
    }
    // By its mode: root may write to such a file all the same.
    if facts.permissions().readonly() {
        return Err(cannot_replace(&saving::ONLY_READ));
    }
    // On Windows this bit says something else of a folder.
    #[cfg(unix)]
    if fs::metadata(folder_of(path)).is_ok_and(|folder| folder.permissions().readonly()) {
        return Err(cannot_replace(&saving::CLOSED_FOLDER));
    }
    Ok(ours > 0)
}

/// How many names the file has beside those that a crash has left, and how many of these. An
/// export that ended between "it has its name" and "the temporary name is gone" leaves both.
#[cfg(unix)]
fn names_of(path: &Path, facts: &Metadata) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;

    let names = facts.nlink();
    if names < 2 {
        return (names, 0);
    }
    let is_same = |other: &PathBuf| {
        fs::symlink_metadata(other)
            .is_ok_and(|other| (other.dev(), other.ino()) == (facts.dev(), facts.ino()))
    };
    let ours = leftovers_of(path).filter(is_same).count() as u64;
    (names.saturating_sub(ours), ours)
}

/// Windows tells the number of names only to `unsafe` code.
#[cfg(not(unix))]
fn names_of(_path: &Path, _facts: &Metadata) -> (u64, u64) {
    (1, 0)
}

/// Whether this user may write to the file. Nothing is written, but on a file system with
/// layers the whole file can be copied to the upper one. The caller looks after this whether
/// it is still the right file.
pub(super) fn may_be_written(path: &Path, system: System) -> Result<(), Error> {
    match (system.open_to_append)(path) {
        Ok(_) => Ok(()),
        Err(error) if is_held_from_opening(&error) => Err(Error::Locked),
        Err(error) if is_forbidden(&error) => Err(cannot_replace(&saving::NOT_WRITABLE)),
        Err(error) => match gone(error) {
            Error::Read(error) => Err(not_written(path, error)),
            error => Err(error),
        },
    }
}

/// The folder takes no new file.
pub(super) fn is_closed_folder() -> Error {
    cannot_replace(&saving::CLOSED_FOLDER)
}

/// What every temporary name for a target begins with.
fn beginning_of(target: &Path) -> Option<String> {
    let name = target.file_name()?.to_string_lossy();
    let name = &name[..name.floor_char_boundary(NAME_PART_MAX_BYTES)];
    Some(format!(".{name}{MARK}"))
}

/// What a temporary name begins with, for whatever target it was made. `None`: it is no
/// temporary name.
fn beginning_in(name: &OsStr) -> Option<&str> {
    let rest = name.to_str()?.strip_suffix(ENDING)?;
    let (beginning, number) = rest.split_at_checked(rest.len().checked_sub(16)?)?;
    let is_digit = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    let is_ours = number.bytes().all(is_digit)
        && beginning
            .strip_suffix(MARK)
            .is_some_and(|name| name.starts_with('.'));
    is_ours.then_some(beginning)
}

/// Keeps a file that is read from being [cleared](clear) away, until it is closed. Somebody
/// can have opened what a crash has left, to rescue it. The files of all others get no lock.
#[cfg(unix)]
pub(crate) fn keep(file: &File, path: &Path) {
    if path.file_name().and_then(beginning_in).is_some() {
        // A file that is still written has the lock of its writer. Some network drives know
        // no locks, and nothing is cleared there.
        lock_shared(file, || std::thread::sleep(HOLD_PAUSE));
    }
}

/// A writer that is done can seem to have its lock for an instant longer: a program that this
/// process starts right then has all of its files until its own code begins. So this tries it
/// a few times.
#[cfg(unix)]
fn lock_shared(file: &File, pause: impl Fn()) -> bool {
    for _ in 1..HOLD_TRIES {
        match file.try_lock_shared() {
            Err(NoLock::WouldBlock) => pause(),
            other => return other.is_ok(),
        }
    }
    file.try_lock_shared().is_ok()
}

/// On Windows [`clear`] leaves a file that is open, and a lock would stop its writer.
#[cfg(not(unix))]
pub(crate) fn keep(_file: &File, _path: &Path) {}

/// Everything in the folder of `target` that has a temporary name for it.
fn leftovers_of(target: &Path) -> impl Iterator<Item = PathBuf> {
    let beginning = beginning_of(target);
    let entries = fs::read_dir(folder_of(target)).into_iter().flatten();
    entries.flatten().filter_map(move |entry| {
        let name = entry.file_name();
        let is_ours = beginning_in(&name)? == beginning.as_deref()?;
        is_ours.then(|| entry.path())
    })
}

/// Deletes what a crash has left of earlier writers of this target: files with a temporary
/// name that nobody writes any more, and no bigjson [reads](keep). What cannot be deleted
/// stays.
pub(super) fn clear(target: &Path, system: System) {
    for path in leftovers_of(target) {
        if fs::symlink_metadata(&path).is_ok_and(|facts| facts.is_file()) {
            delete_unused(&path, system);
        }
    }
}

/// Whoever writes a temporary file holds its lock, and so does whoever [reads](keep) it. The
/// system lets go of it when that program ends. A lock that cannot be had, for whatever
/// reason, means: leave it.
#[cfg(unix)]
fn delete_unused(path: &Path, system: System) {
    // Some network drives give a lock only to those who may write. But the file can have got
    // the bits of one that can only be read.
    let Ok(file) = (system.open_to_append)(path).or_else(|_| File::open(path)) else {
        return;
    };
    if (system.try_lock)(&file).is_ok() {
        Own::holding(file).delete(path);
    }
}

/// Nobody has it open, when it can be opened for nobody else.
#[cfg(not(unix))]
fn delete_unused(path: &Path, _system: System) {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
    if options.open(path).is_ok() {
        let _ = fs::remove_file(path);
    }
}

/// The temporary file. Dropped, it is deleted; once it has another name, nothing
/// is there to delete.
pub(super) struct Temporary(Arc<Unfinished>);

struct Unfinished {
    path: PathBuf,
    own: Own,
    /// Held while the file gets its name.
    naming: Mutex<()>,
    /// It has got it.
    is_named: AtomicBool,
}

impl Unfinished {
    fn delete(&self) {
        self.own.delete(&self.path);
    }

    fn forget(&self) {
        lock(&UNFINISHED).retain(|one| !std::ptr::eq(&**one, self));
    }
}

impl Temporary {
    fn new(path: PathBuf, own: Own) -> Self {
        let one = Arc::new(Unfinished {
            path,
            own,
            naming: Mutex::new(()),
            is_named: AtomicBool::new(false),
        });
        lock(&UNFINISHED).push(Arc::clone(&one));
        Self(one)
    }
}

impl Temporary {
    /// Whether its name still leads to it, with so many bytes.
    #[cfg(test)]
    pub fn is_there(&self, size: u64) -> bool {
        self.0.own.is_at(&self.0.path, Some(size))
    }

    /// Whether this is what the system says of it.
    pub fn is_same(&self, facts: &Metadata) -> bool {
        self.0.own.is_same(facts)
    }

    pub fn path(&self) -> &Path {
        &self.0.path
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        if !self.0.is_named.load(Ordering::Acquire) {
            self.0.delete();
        }
        self.0.forget();
    }
}

/// Tells a file that was made here from any other that has its name later.
///
/// On Unix this is the file itself, still open: as long as it is, no other file
/// can get its number. Windows tells the number of a file only to `unsafe` code
/// or unstable parts of the standard library, and an open file may not get
/// another name everywhere. There it is the time at which the file was made, as
/// long as it has its first name. A new file under a name that has just become
/// free can get the same time, so this and the size find an accident, and not
/// every attack. What guards the
/// file on Windows are the rights of its folder.
struct Own {
    /// `None` when it has its name and is no longer looked at.
    #[cfg(unix)]
    file: Mutex<Option<File>>,
    #[cfg(not(unix))]
    created: Option<std::time::SystemTime>,
}

impl Own {
    /// For a file that was made at `path` just now. When this fails, for example
    /// because too many files are open, it is deleted.
    fn of(file: &File, path: &Path) -> io::Result<Self> {
        #[cfg(unix)]
        let own = file.try_clone().map(Self::holding);
        #[cfg(not(unix))]
        let own = file.metadata().map(|facts| Self {
            created: facts.created().ok(),
        });
        own.inspect_err(|_| {
            let _ = fs::remove_file(path);
        })
    }

    #[cfg(unix)]
    fn holding(file: File) -> Self {
        let file = Mutex::new(Some(file));
        Self { file }
    }

    /// Lets go of the file. From now on no path leads to it.
    fn close(&self) {
        #[cfg(unix)]
        lock(&self.file).take();
    }

    /// Does something with the open file.
    #[cfg(unix)]
    fn with<T>(&self, act: impl FnOnce(&File) -> io::Result<T>) -> io::Result<T> {
        let file = lock(&self.file);
        file.as_ref().map_or(Err(taken()), act)
    }

    /// Whether the path leads to this file, and not through a link. With `size`,
    /// also whether it has that many bytes.
    fn is_at(&self, path: &Path, size: Option<u64>) -> bool {
        fs::symlink_metadata(path)
            .is_ok_and(|facts| size.is_none_or(|size| size == facts.len()) && self.is_same(&facts))
    }

    /// Deletes the file, if it still has this name.
    fn delete(&self, path: &Path) {
        if self.is_at(path, None) {
            let _ = fs::remove_file(path);
        }
    }

    /// Whether the path leads to this file after it was given this name. Its size does not
    /// matter: whoever opens the name now may write to it.
    #[cfg(unix)]
    fn has_name(&self, path: &Path, _size: u64) -> bool {
        self.is_at(path, None)
    }

    /// The same as far as Windows tells it, which is only the size. A file gets
    /// the time at which it was made anew with its name: when the name became
    /// free less than 15 seconds ago, it is the time of the file that had it
    /// ("file system tunneling"). So a complete file would look like another.
    #[cfg(not(unix))]
    fn has_name(&self, path: &Path, size: u64) -> bool {
        fs::symlink_metadata(path).is_ok_and(|facts| facts.is_file() && facts.len() == size)
    }

    #[cfg(unix)]
    fn is_same(&self, facts: &Metadata) -> bool {
        use std::os::unix::fs::MetadataExt;

        let own = self.with(File::metadata);
        own.is_ok_and(|own| (own.dev(), own.ino()) == (facts.dev(), facts.ino()))
    }

    #[cfg(not(unix))]
    fn is_same(&self, facts: &Metadata) -> bool {
        facts.is_file() && facts.created().ok() == self.created
    }

    /// Gives the file the permission bits of the one that it replaces, through
    /// the open file: a path could lead to another one by now. Not the bits with
    /// which a program runs as another user, because this is a new content.
    ///
    /// They are about the group of the old file, which the new one gets, too, if the system
    /// allows it. If not, nobody may do more with the new file than with the old one.
    #[cfg(unix)]
    fn take_bits_of(
        &self,
        old: &Metadata,
        give_owner: impl FnOnce(&File, Option<u32>, u32) -> io::Result<()>,
    ) -> io::Result<()> {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};

        let mut bits = old.permissions().mode() & 0o777;
        self.with(|file| {
            if file.metadata()?.gid() != old.gid() && give_owner(file, None, old.gid()).is_err() {
                bits = without_the_group(bits);
            }
            file.set_permissions(fs::Permissions::from_mode(bits))
        })
    }

    /// Only root can give a file away, and the new file of root belongs to root. Where the
    /// system refuses it, the file stays as it is.
    #[cfg(unix)]
    fn take_owner_of(
        &self,
        old: &Metadata,
        give_owner: impl FnOnce(&File, Option<u32>, u32) -> io::Result<()>,
    ) {
        use std::os::unix::fs::MetadataExt;

        const ROOT: u32 = 0;
        let _ = self.with(|file| {
            let own = file.metadata()?;
            if own.uid() == ROOT && (own.uid(), own.gid()) != (old.uid(), old.gid()) {
                give_owner(file, Some(old.uid()), old.gid())?;
            }
            Ok(())
        });
    }

    /// Windows has no such bits: the rights come from the folder.
    #[cfg(not(unix))]
    fn take_bits_of(
        &self,
        _old: &Metadata,
        _give_owner: impl FnOnce(&File, Option<u32>, u32) -> io::Result<()>,
    ) -> io::Result<()> {
        Ok(())
    }
}

/// The bits of a file that has another group now. Who was in the old one is among all others
/// now, and who is in the new one was among them. So both get what both had.
#[cfg(unix)]
fn without_the_group(bits: u32) -> u32 {
    let both = (bits >> 3) & bits & 0o7;
    bits & 0o700 | both << 3 | both
}

/// Gives a file a name that must be free. A rename would replace what has the
/// name, on every system; a second name for the file is refused then. The first
/// name goes away with [`Temporary`].
fn name_new(temporary: &Path, target: &Path) -> io::Result<()> {
    match fs::hard_link(temporary, target) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
            // The file system may know no second names. If it is something else,
            // this fails, too, and tells it.
            name_reserved(temporary, target, |from, to| fs::rename(from, to))
        }
        done => done,
    }
}

/// The same without a second name: an empty file takes the name, which is
/// refused when it is taken, and is then replaced at once. So nobody ever finds
/// a part of the content under the name. `rename` is for tests, as in
/// [`Target::name`].
fn name_reserved(
    temporary: &Path,
    target: &Path,
    rename: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    let reserved = Own::of(&File::create_new(target)?, target)?;
    let renamed = rename(temporary, target);
    if renamed.is_err() && reserved.is_at(target, Some(0)) {
        let _ = fs::remove_file(target);
    }
    renamed
}

fn exists(path: &Path) -> Error {
    Error::Exists {
        path: path.file_name().unwrap_or(path.as_os_str()).into(),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn rename(from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)
    }

    /// The numbers are those of Windows. No other system gives them this meaning.
    #[test]
    fn a_file_that_may_not_be_written_is_not_called_held() {
        let of = |is_held: fn(Option<i32>) -> bool| {
            let codes = [Some(2), Some(5), Some(32), Some(33), Some(112), None];
            codes.map(is_held)
        };
        let from_opening = [false, false, true, true, false, false];
        assert_eq!(of(codes::is_held_from_opening), from_opening);
        assert_eq!(
            of(codes::is_held),
            [false, true, true, true, false, false],
            "a rename says 5"
        );
    }

    #[test]
    fn a_file_system_without_hard_links() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let [temporary, target] = ["temporary", "target"].map(|name| folder.path().join(name));
        let read = |path| fs::read_to_string(path).expect("the file is there");
        fs::write(&temporary, "new").expect("a file");
        name_reserved(&temporary, &target, rename).expect("the name is free");
        assert_eq!(read(&target), "new");
        assert!(!temporary.exists());

        fs::write(&temporary, "newer").expect("a file");
        let error = name_reserved(&temporary, &target, rename).expect_err("the name is taken");
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(read(&target), "new");

        // When the second step fails, the name is free again.
        let [missing, other] = ["missing", "other"].map(|name| folder.path().join(name));
        name_reserved(&missing, &other, rename).expect_err("there is no file to rename");
        assert!(!other.exists());
    }
    #[test]
    fn a_reserved_name_that_somebody_took_is_not_deleted() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let [temporary, target] = ["temporary", "target"].map(|name| folder.path().join(name));
        fs::write(&temporary, "new").expect("a file");
        let named = name_reserved(&temporary, &target, |_, target| {
            fs::remove_file(target)?;
            fs::write(target, "theirs")?;
            Err(io::ErrorKind::PermissionDenied.into())
        });
        let error = named.expect_err("the rename fails");
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        let left = fs::read_to_string(&target).expect("the file is there");
        assert_eq!(left, "theirs");
    }

    #[test]
    fn the_folder_of_a_path() {
        for (path, folder) in [("a", "."), ("b/a", "b"), ("/a", "/")] {
            assert_eq!(folder_of(Path::new(path)), Path::new(folder));
        }
    }

    #[test]
    fn a_folder_is_told_as_one() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        match Target::look_at(folder.path(), true).map(drop) {
            Err(Error::Write { reason, .. }) => {
                assert_eq!(reason.kind(), io::ErrorKind::IsADirectory);
            }
            other => panic!("{other:?}"),
        }
    }

    /// The bits of a link say nothing: on Linux it has all of them.
    #[cfg(unix)]
    #[test]
    fn a_file_in_the_place_of_a_link_is_like_every_new_file() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let folder = tempfile::tempdir().expect("a temporary folder");
        let [link, plain] = ["link", "plain"].map(|name| folder.path().join(name));
        symlink("nothing", &link).expect("a link");
        fs::write(&plain, "").expect("a file");
        let target = Target::look_at(&link, true).expect("it can be replaced");
        let (_, temporary) = target.begin().expect("a temporary file");
        target.finish(temporary, 0).expect("it gets its name");
        let mode = |path| {
            fs::symlink_metadata(path)
                .expect("a file")
                .permissions()
                .mode()
        };
        assert_eq!(mode(&link), mode(&plain));
    }

    /// Its folder was moved away. Nobody has put another file there. On Windows a file that is
    /// open stays.
    #[cfg(not(windows))]
    #[test]
    fn a_new_file_that_is_gone() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a");
        let target = Target::in_place(&path, System::default());
        let (_file, temporary) = target.begin().expect("it begins");
        fs::remove_file(temporary.path()).expect("it goes");
        let result = target.finish(temporary, 0);
        assert!(
            matches!(&result, Err(Error::Write { reason, .. })
                if reason.kind() == io::ErrorKind::NotFound),
            "{result:?}"
        );
    }

    #[test]
    fn a_temporary_name_that_is_taken() {
        use std::cell::Cell;
        thread_local!(static NEXT: Cell<u64> = const { Cell::new(0) });

        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a");
        let theirs = folder.path().join(".a.bigjson-0000000000000001.tmp");
        fs::write(&theirs, "theirs").expect("a file");
        let system = System {
            number: || {
                NEXT.set(NEXT.get() + 1);
                NEXT.get()
            },
            ..System::default()
        };
        let (_file, temporary) = Target::in_place(&path, system).begin().expect("the second");
        assert!(
            temporary
                .path()
                .ends_with(".a.bigjson-0000000000000002.tmp")
        );
        assert_eq!(fs::read_to_string(&theirs).expect("a file"), "theirs");

        // Not for ever.
        let system = System {
            number: || 1,
            ..System::default()
        };
        let made = Target::in_place(&path, system).begin().map(drop);
        assert!(matches!(made, Err(Error::Write { .. })), "{made:?}");
    }

    /// What has the name is asked for its lock only if it is a file, and is deleted only if
    /// it is still the one with the lock.
    #[cfg(unix)]
    #[test]
    fn only_the_file_with_the_lock_goes() {
        use std::cell::{Cell, RefCell};
        thread_local! {
            static ASKED: Cell<u32> = const { Cell::new(0) };
            static SWAPPED: RefCell<PathBuf> = const { RefCell::new(PathBuf::new()) };
        }

        let folder = tempfile::tempdir().expect("a temporary folder");
        let target = folder.path().join("a");
        let [link, left] = [1, 2].map(|n| folder.path().join(format!(".a.bigjson-{n:016}.tmp")));
        let elsewhere = folder.path().join("elsewhere");
        fs::write(&elsewhere, "theirs").expect("a file");
        std::os::unix::fs::symlink(&elsewhere, &link).expect("a link");
        let system = System {
            try_lock: |_| {
                ASKED.set(ASKED.get() + 1);
                SWAPPED
                    .with_borrow(|path| {
                        fs::remove_file(path)?;
                        fs::write(path, "another")
                    })
                    .map_err(NoLock::Error)
            },
            ..System::default()
        };
        SWAPPED.set(left.clone());
        clear(&target, system);
        assert_eq!(ASKED.get(), 0);
        fs::write(&left, "left").expect("a file");
        clear(&target, system);
        assert_eq!(ASKED.get(), 1);
        assert_eq!(fs::read_to_string(&left).expect("it stays"), "another");
        clear(&target, System::default());
        assert!(!left.exists() && link.is_symlink() && elsewhere.exists());
    }

    #[cfg(unix)]
    #[test]
    fn the_bits_without_the_group() {
        for (old, new) in [
            (0o640, 0o600),
            (0o644, 0o644),
            (0o664, 0o644),
            (0o666, 0o666),
            (0o604, 0o600),
            (0o775, 0o755),
            (0o757, 0o755),
            (0o600, 0o600),
        ] {
            assert_eq!(without_the_group(old), new, "{old:o}");
        }
    }

    /// Its writer had given it the bits of a file that can only be read. Root opens it all
    /// the same, so the refusal is made here.
    #[test]
    fn a_leftover_that_can_only_be_read_goes() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let left = folder.path().join(".a.bigjson-0123456789abcdef.tmp");
        fs::write(&left, "left").expect("a file");
        let system = System {
            open_to_append: |_| Err(io::ErrorKind::PermissionDenied.into()),
            ..System::default()
        };
        clear(&folder.path().join("a"), system);
        assert!(!left.exists());
    }

    /// A child that starts holds the files of this process, with their locks, for an instant.
    #[cfg(unix)]
    #[test]
    fn a_reader_waits_for_a_lock_that_is_given_back() {
        use std::cell::{Cell, RefCell};

        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join(".a.bigjson-0123456789abcdef.tmp");
        let writer = File::create(&path).expect("a file");
        writer.try_lock().expect("nobody has it");
        let reader = File::open(&path).expect("it is there");
        let writer = RefCell::new(Some(writer));
        assert!(lock_shared(&reader, || drop(writer.borrow_mut().take())));

        // One that is not given back is not waited for.
        let (writer, pauses) = (File::open(&path).expect("it is there"), Cell::new(0));
        reader.unlock().expect("it was held");
        writer.try_lock().expect("nobody has it");
        assert!(!lock_shared(&reader, || pauses.set(pauses.get() + 1)));
        assert_eq!(pauses.get(), HOLD_TRIES - 1);
    }

    /// The files of the system can lie elsewhere, too. There, only one that has lost its
    /// name is told apart.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_lost_file_behind_another_folder_of_the_system() {
        use std::os::fd::AsRawFd;

        let folder = tempfile::tempdir().expect("a temporary folder");
        let at = folder.path().join("system");
        fs::create_dir(&at).expect("a folder");
        let run = |program: &str, words: &[&str]| {
            let mut command = std::process::Command::new(program);
            let done = command.args(words).arg(&at).output();
            done.is_ok_and(|done| done.status.success())
        };
        if !run("mount", &["-t", "proc", "proc"]) {
            eprintln!("left out: nothing can be mounted");
            return;
        }
        let gone = tempfile::tempfile().expect("a file without a name");
        let link = folder.path().join("link");
        std::os::unix::fs::symlink(at.join(format!("self/fd/{}", gone.as_raw_fd())), &link)
            .expect("a link");
        let looked = Target::look_at(&link, true).map(drop);
        assert!(run("umount", &[]));
        assert!(matches!(looked, Err(Error::Write { .. })), "{looked:?}");
    }

    /// People keep files in this part of `/dev`.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_link_in_memory_is_replaced() {
        let Ok(folder) = tempfile::tempdir_in("/dev/shm") else {
            eprintln!("left out: there is no /dev/shm");
            return;
        };
        let [file, link] = ["file", "link"].map(|name| folder.path().join(name));
        fs::write(&file, "old").expect("a file");
        std::os::unix::fs::symlink(&file, &link).expect("a link");
        Target::look_at(&link, true)
            .map(drop)
            .expect("it can be replaced");
        // What the system has put into `/dev` itself is another thing.
        if Path::new("/dev/stdout").is_symlink() && Path::new("/dev/stdout").exists() {
            assert!(leads_through_the_system(Path::new("/dev/stdout")));
        }
    }

    #[test]
    fn a_temporary_file_that_somebody_wrote_to_gets_no_name() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.jsonl");
        let target = Target::look_at(&path, false).expect("nothing is there");
        let (mut file, temporary) = target.begin().expect("a temporary file");
        file.write_all(b"new and more").expect("it is written");
        drop(file);
        let result = target.finish(temporary, 3);
        assert!(matches!(result, Err(Error::Write { .. })), "{result:?}");
        assert_eq!(fs::read_dir(folder.path()).expect("the folder").count(), 0);
    }

    /// The other tests of this process can have unfinished files, too, and none of them
    /// may lose one. So this asks for the rule about one file, and once, in a process of
    /// its own, for all of them.
    #[test]
    fn what_is_unfinished_can_be_deleted() {
        const OWN_PROCESS: &str = "BIGJSON_TEST_DELETE_UNFINISHED";
        if std::env::var_os(OWN_PROCESS).is_none() {
            let name = "save::target::tests::what_is_unfinished_can_be_deleted";
            let program = std::env::current_exe().expect("this program");
            let run = std::process::Command::new(program)
                .args(["--exact", name])
                .env(OWN_PROCESS, "1")
                .output()
                .expect("it starts");
            let said = String::from_utf8_lossy(&run.stdout);
            assert!(run.status.success() && said.contains("1 passed"), "{said}");
            return;
        }
        let folder = tempfile::tempdir().expect("a temporary folder");
        let paths = ["left", "done", "taken"].map(|name| folder.path().join(name));
        let targets = paths
            .each_ref()
            .map(|path| Target::look_at(path, false).expect("nothing is there"));
        let [left, done, taken] = targets.each_ref().map(|target| {
            let (mut file, temporary) = target.begin().expect("a temporary file");
            file.write_all(b"new").expect("it is written");
            temporary
        });
        targets[1].finish(done, 3).expect("it gets its name");
        let theirs = taken.0.path.clone();
        fs::remove_file(&theirs).expect("it is there");
        // A new file of the same name gets the time of the old one on Windows, and nothing
        // else tells them apart there. So nobody takes the name then.
        if cfg!(unix) {
            fs::write(&theirs, "theirs").expect("another file");
        }

        assert_eq!(delete_unfinished(), Left::Deleted);
        assert!(!left.0.path.exists());
        // Its export has not heard of it yet.
        assert_eq!(delete_unfinished(), Left::Deleted);
        targets[0].finish(left, 3).expect_err("it is gone");
        assert!(!paths[0].exists());
        assert_eq!(fs::read_to_string(&paths[1]).expect("a file"), "new");
        if cfg!(unix) {
            assert_eq!(fs::read_to_string(&theirs).expect("a file"), "theirs");
        }
        drop(taken);
        assert_eq!(delete_unfinished(), Left::Nothing);

        // One that gets its name at this moment is left alone, whatever name it has.
        let path = folder.path().join("late");
        let late = Target::look_at(&path, false).expect("nothing is there");
        let (_, temporary) = late.begin().expect("a temporary file");
        let first = temporary.0.path.clone();
        let give_name = |from: &Path, to: &Path| {
            assert_eq!(delete_unfinished(), Left::Finishing);
            assert!(first.exists());
            name_new(from, to)
        };
        let sync_folder = || assert_eq!(delete_unfinished(), Left::Finished);
        late.finish_by(temporary, 0, give_name, sync_folder)
            .expect("it gets its name");
        assert!(path.exists() && !first.exists());
        assert_eq!(delete_unfinished(), Left::Nothing);

        // One that has its name is known as finished until its writer has gone, and nothing
        // is deleted for it any more: whatever has the old name now is not looked at.
        let last = folder.path().join("last");
        let last = Target::look_at(&last, false).expect("nothing is there");
        let [named, other] = [(); 2].map(|()| last.begin().expect("a temporary file").1);
        let [first, second] = [&named, &other].map(|one| one.0.path.clone());
        named.0.is_named.store(true, Ordering::Release);
        assert_eq!(delete_unfinished(), Left::Finished);
        // It does not keep the others from being deleted.
        assert!(first.exists() && !second.exists());
        drop(named);
        assert!(first.exists());
        drop(other);
        assert_eq!(delete_unfinished(), Left::Nothing);
    }

    /// Somebody clears the folder all the time, and takes each file that nobody writes.
    #[test]
    fn nobody_takes_a_new_temporary_file() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.jsonl");
        let is_done = AtomicBool::new(false);
        std::thread::scope(|scope| {
            let writers = [(); 2].map(|()| {
                scope.spawn(|| {
                    for number in 0..5_000 {
                        let target = Target::look_at(&path, true).expect("nothing is there");
                        let (file, temporary) = target.begin().expect("a temporary file");
                        assert!(temporary.is_there(0), "file {number} is gone");
                        drop((file, temporary));
                    }
                })
            });
            scope.spawn(|| {
                while !is_done.load(Ordering::Relaxed) {
                    clear(&path, System::default());
                }
            });
            let ended = writers.map(std::thread::ScopedJoinHandle::join);
            is_done.store(true, Ordering::Relaxed);
            for end in ended {
                end.expect("each has its file");
            }
        });
        assert_eq!(fs::read_dir(folder.path()).expect("the folder").count(), 0);
    }

    /// Between the birth of a file and its lock, somebody else has the lock, or the name.
    #[cfg(unix)]
    #[test]
    fn a_new_file_that_somebody_holds_is_left() {
        use std::cell::Cell;
        thread_local!(static CALLS: Cell<u32> = const { Cell::new(0) });

        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.jsonl");
        let held: fn(&File) -> Result<(), NoLock> = |_| {
            CALLS.set(CALLS.get() + 1);
            if CALLS.get() < 3 {
                Err(NoLock::WouldBlock)
            } else {
                Ok(())
            }
        };
        let system = System {
            try_lock: held,
            ..System::default()
        };
        let (_file, temporary) = Target::in_place(&path, system).begin().expect("the third");
        assert_eq!(CALLS.get(), 3);
        assert!(temporary.is_there(0));
        assert_eq!(fs::read_dir(folder.path()).expect("the folder").count(), 1);
    }

    /// A file that is open somewhere has a path of its own there. It is that file that is
    /// meant, and not what its name leads to now.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_link_through_the_system_is_not_replaced() {
        use std::os::fd::AsRawFd;
        use std::os::unix::fs::symlink;

        let folder = tempfile::tempdir().expect("a temporary folder");
        let [log, link, further, good] =
            ["log", "link", "further", "good"].map(|name| folder.path().join(name));
        fs::write(&log, "log").expect("a file");
        let open = File::open(&log).expect("it opens");
        let of_the_system = PathBuf::from(format!("/proc/self/fd/{}", open.as_raw_fd()));
        symlink(&of_the_system, &link).expect("a link");
        symlink("link", &further).expect("a link");
        symlink("log", &good).expect("a link");
        let refused = |path: &Path| {
            let looked = Target::look_at(path, true).map(drop);
            matches!(looked, Err(Error::Write { .. }))
        };
        for path in [&of_the_system, &link, &further] {
            assert!(refused(path), "{path:?}");
        }
        assert!(!refused(&good));
        // The file has lost its name, and another one has the name that the system shows now.
        fs::remove_file(&log).expect("it is there");
        fs::write(folder.path().join("log (deleted)"), "other").expect("a file");
        assert!(refused(&link));
    }

    /// Two links that lead to each other do not hold up anybody.
    #[cfg(unix)]
    #[test]
    fn links_in_a_ring() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let [one, other] = ["one", "other"].map(|name| folder.path().join(name));
        std::os::unix::fs::symlink(&one, &other).expect("a link");
        std::os::unix::fs::symlink(&other, &one).expect("a link");
        assert!(!leads_through_the_system(&one));
        Target::look_at(&one, true)
            .map(drop)
            .expect("it leads nowhere");
    }

    /// What a link leads to would never get a byte, and the link would be gone.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_link_to_no_file_with_a_name_is_not_replaced() {
        use std::os::fd::AsRawFd;
        use std::os::unix::fs::symlink;

        let folder = tempfile::tempdir().expect("a temporary folder");
        let (_reader, writer) = io::pipe().expect("a pipe");
        let [pipe, device, lost, nothing] =
            ["pipe", "device", "lost", "nothing"].map(|name| folder.path().join(name));
        let gone = tempfile::tempfile().expect("a file without a name");
        symlink(format!("/proc/self/fd/{}", gone.as_raw_fd()), &lost).expect("a link");
        symlink(format!("/proc/self/fd/{}", writer.as_raw_fd()), &pipe).expect("a link");
        symlink("/dev/null", &device).expect("a link");
        symlink("none", &nothing).expect("a link");
        for path in [&pipe, &device, &lost] {
            let looked = Target::look_at(path, true).map(drop);
            assert!(matches!(looked, Err(Error::Write { .. })), "{looked:?}");
        }
        Target::look_at(&nothing, true)
            .map(drop)
            .expect("it can be replaced");
    }

    /// Whoever opens the file by its name after the rename has the new one, and may write to
    /// it. That is no other file. Windows knows it only by its size, and refuses it.
    #[cfg(unix)]
    #[test]
    fn a_line_that_comes_right_after_the_rename() {
        for overwrite in [false, true] {
            let folder = tempfile::tempdir().expect("a temporary folder");
            let path = folder.path().join("a.jsonl");
            let target = Target::look_at(&path, overwrite).expect("nothing is there");
            let (mut file, temporary) = target.begin().expect("a temporary file");
            file.write_all(b"new\n").expect("it is written");
            drop(file);
            let give_name = |from: &Path, to: &Path| {
                fs::rename(from, to)?;
                let mut theirs = OpenOptions::new().append(true).open(to)?;
                theirs.write_all(b"theirs\n")
            };
            target
                .finish_by(temporary, 4, give_name, || ())
                .expect("it has its name");
            let content = fs::read_to_string(&path).expect("a file");
            assert_eq!(content, "new\ntheirs\n");
        }
    }

    /// Between the first look and the new name, somebody puts another file in
    /// the place of the temporary one.
    #[test]
    fn a_file_that_was_swapped_at_the_last_moment_is_no_success() {
        for overwrite in [false, true] {
            // Windows knows the file only by its size then.
            let same_size = if cfg!(unix) { Some("bad") } else { None };
            for theirs in ["longer"].into_iter().chain(same_size) {
                let folder = tempfile::tempdir().expect("a temporary folder");
                let path = folder.path().join("a.jsonl");
                let target = Target::look_at(&path, overwrite).expect("nothing is there");
                let (mut file, temporary) = target.begin().expect("a temporary file");
                file.write_all(b"new").expect("it is written");
                drop(file);
                let named = target.name(&temporary.0.path, &temporary.0.own, 3, |from, to| {
                    fs::remove_file(from)?;
                    fs::write(from, theirs)?;
                    fs::rename(from, to)
                });
                named.expect_err("it is another file");
                // It is not ours, so it stays.
                drop(temporary);
                let left = fs::read_to_string(&path).expect("the file is there");
                assert_eq!(left, theirs);
            }
        }
    }
}
