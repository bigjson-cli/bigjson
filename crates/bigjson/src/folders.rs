//! Where bigjson keeps its own files, and where it looks for files.

use std::ffi::{OsStr, OsString};
use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use bigjson_core::limits::UPLOADED_COPY_MAX_AGE;
use bigjson_core::saved::Seal;
use directories::{ProjectDirs, UserDirs};

use crate::browse::shown_path;
use crate::failure::Failure;
use crate::protocol::ErrorCode;
use bigjson_text::terminal;

/// For tests: everything of bigjson lies below the folder that it names.
const DATA_DIR_VARIABLE: &str = "BIGJSON_DATA_DIR";

/// How often a lock is tried that somebody can have for an instant, and what lies between.
const HOLD_TRIES: usize = 5;
const HOLD_PAUSE: Duration = Duration::from_millis(5);

/// The name file of a copy has the name of the copy and this extension.
pub(crate) const NAME_FILE_EXTENSION: &str = "name";

/// The lock file of a copy has the name of the copy and this extension.
pub(crate) const LOCK_FILE_EXTENSION: &str = "lock";

/// The secret of the user, in [`Folders::data`].
const SECRET_FILE: &str = "key";

const SECRET_BYTES: usize = 32;

/// How long a secret may be incomplete, because another process is writing it.
const SECRET_PATIENCE: Duration = Duration::from_millis(500);

/// Where bigjson keeps its own files, and where it looks for files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folders {
    /// Saved indexes: `CacheEntry::folder` of the core.
    pub index: PathBuf,
    /// Copies of dropped files, canonical. Beside each copy lies its name file,
    /// `<stored name>.name`, with the name it was dropped with.
    pub copies: PathBuf,
    /// Preferences.
    pub config: PathBuf,
    /// The data folder of the user: the secret, and the folder of sessions.
    pub data: PathBuf,
    /// The sessions of the user, unless `--session-dir` names another folder:
    /// `sessions` in `data`.
    pub sessions: PathBuf,
    /// The folder in which bigjson was started, canonical.
    pub start: PathBuf,
    /// Downloads, Desktop and Documents, those that exist.
    pub user: Vec<PathBuf>,
    /// Whether `mdfind` may be asked. True on macOS only.
    pub spotlight: bool,
}

impl Folders {
    /// The folders of this user. When the environment variable
    /// `BIGJSON_DATA_DIR` is set, the result is [`Folders::under`] that folder.
    ///
    /// # Errors
    ///
    /// `internal` when the system names no home folder or no current folder.
    pub fn find() -> Result<Self, Failure> {
        let start = std::env::current_dir().map_err(|error| {
            Failure::said(ErrorCode::Internal, terminal::no_current_folder(error))
        })?;
        Self::find_from(std::env::var_os(DATA_DIR_VARIABLE), &start)
    }

    fn find_from(data: Option<OsString>, start: &Path) -> Result<Self, Failure> {
        if let Some(data) = data.filter(|data| !data.is_empty()) {
            return Ok(Self::under(&start.join(data), start));
        }
        let (Some(own), Some(user)) = (ProjectDirs::from("", "", "bigjson"), UserDirs::new())
        else {
            return Err(Failure::said(
                ErrorCode::Internal,
                terminal::NO_HOME_FOLDER.clone(),
            ));
        };
        // On Linux the system may name none of the three, although they exist.
        let user = [
            (user.download_dir(), "Downloads"),
            (user.desktop_dir(), "Desktop"),
            (user.document_dir(), "Documents"),
        ]
        .into_iter()
        .map(|(named, usual)| named.map_or_else(|| user.home_dir().join(usual), Path::to_path_buf))
        .filter(|folder| folder.is_dir())
        .collect();
        Ok(Self {
            index: own.cache_dir().join("index"),
            copies: canonical(&own.cache_dir().join("copies")),
            config: own.config_dir().to_path_buf(),
            // Not the other one that Windows has: it goes from computer to computer
            // with the user, and the indexes in a session can take many GB.
            data: own.data_local_dir().to_path_buf(),
            sessions: own.data_local_dir().join("sessions"),
            start: canonical(start),
            user,
            spotlight: cfg!(target_os = "macos"),
        })
    }

    /// Everything below `data`: `data/cache/index`, `data/cache/copies`,
    /// `data/config`, `data/sessions`. `user` is empty and `spotlight` is false. For
    /// tests.
    #[must_use]
    pub fn under(data: &Path, start: &Path) -> Self {
        let cache = data.join("cache");
        Self {
            index: cache.join("index"),
            copies: canonical(&cache.join("copies")),
            config: data.join("config"),
            data: data.to_owned(),
            sessions: data.join("sessions"),
            start: canonical(start),
            user: Vec::new(),
            spotlight: false,
        }
    }

    /// The secret of this user, made at the first call: 32 random bytes in the file
    /// `key` of `data`, which only the user can read. Another process that makes it at
    /// the same time gets the same one.
    ///
    /// # Errors
    ///
    /// `internal` when it cannot be read or made. One that is damaged is not
    /// replaced: every session would then count as made by somebody else.
    pub fn seal(&self) -> Result<Seal, Failure> {
        let path = self.data.join(SECRET_FILE);
        let failure = |reason: &str| {
            Failure::said(
                ErrorCode::Internal,
                terminal::secret_unusable(shown_path(&path), reason),
            )
        };
        let secret = match read_secret(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.make_secret(&path).and_then(|()| read_secret(&path))
            }
            read => read,
        };
        match secret {
            Ok(Some(secret)) => {
                self.remove_first_names();
                Ok(Seal::new(secret))
            }
            Ok(None) => Err(failure(terminal::SECRET_DAMAGED.as_str())),
            Err(error) => Err(failure(&error.to_string())),
        }
    }

    /// Deletes what a crash has left of the making: the secret under its first name.
    /// Another process that is just making it finds that it is there already.
    fn remove_first_names(&self) {
        for entry in fs::read_dir(&self.data).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let digits = name
                .to_str()
                .and_then(|name| name.strip_prefix(SECRET_FILE)?.strip_prefix('.'));
            let is_first = digits.is_some_and(|digits| {
                digits.len() == 32
                    && digits
                        .bytes()
                        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
            });
            if is_first && entry.file_type().is_ok_and(|kind| kind.is_file()) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// Makes the secret, unless another process is faster.
    fn make_secret(&self, path: &Path) -> io::Result<()> {
        let mut secret = [0; SECRET_BYTES];
        getrandom::fill(&mut secret).map_err(|error| io::Error::other(error.to_string()))?;
        create_private_folder(&self.data)?;
        // Under another name first, so that nobody finds a part of it.
        let new = self.data.join(format!("{SECRET_FILE}.{}", random_name()?));
        let named = create_private_file(&new)
            .and_then(|mut file| {
                file.write_all(&secret)?;
                file.sync_all()
            })
            .and_then(|()| name_if_empty(&new, path));
        let _ = fs::remove_file(&new);
        match named {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
            named => named,
        }
    }

    /// Empties `index`, `copies` and [`downloads`](Self::downloads). A folder
    /// that is not there is no error. One that is a link is left as it is: what
    /// lies behind it need not be bigjson's. A copy of standard input stays while
    /// the bigjson that made it runs, and any other one while a bigjson has it open.
    ///
    /// # Errors
    ///
    /// `internal` when something cannot be deleted, or when a folder is a link.
    /// Everything else is deleted all the same.
    pub fn clear_cache(&self) -> Result<(), Failure> {
        // All run, also when the first one fails.
        let results = [
            empty(&self.index, |_| false),
            empty(&self.named_copies(), is_in_use),
            empty(&self.downloads(), |_| false),
        ];
        results
            .into_iter()
            .collect::<io::Result<()>>()
            .map_err(|error| Failure::said(ErrorCode::Internal, terminal::cache_not_emptied(error)))
    }

    /// Exports that wait for their download. The folder lies beside the copies,
    /// and not among them: those stay for days, and every `--root` allows them.
    ///
    /// It is named from `index` and not from `copies`: that one is canonical, so
    /// when it is a link, what lies beside it is the user's.
    #[must_use]
    pub fn downloads(&self) -> PathBuf {
        self.index.with_file_name("downloads")
    }

    /// `copies`, unless something else than a folder has its name: then what lies
    /// behind it is not bigjson's. Also `None` when it was a link at the start:
    /// `copies` then leads to where that led. A folder that is not there yet is
    /// fine.
    #[must_use]
    pub fn own_copies(&self) -> Option<&Path> {
        let named = self.named_copies();
        (!is_something_else(&named) && canonical(&named) == self.copies).then_some(&self.copies)
    }

    /// A sentence for the user about each folder in the cache that is a link, or
    /// no folder at all, and is left alone for that.
    #[must_use]
    pub fn left_alone(&self) -> Vec<String> {
        [
            (&self.index, &terminal::NOT_EMPTIED),
            (&self.named_copies(), &terminal::NO_COPIES),
            (&self.downloads(), &terminal::NO_DOWNLOADS),
        ]
        .into_iter()
        .filter(|(folder, _)| is_something_else(folder))
        .map(|(folder, effect)| {
            let is_link = folder.is_symlink();
            let kind = if is_link {
                &terminal::A_LINK
            } else {
                &terminal::NOT_A_FOLDER
            };
            terminal::left_alone(effect, kind, folder.display()).into()
        })
        .collect()
    }

    /// `copies` by its name in the cache, which may be a link.
    fn named_copies(&self) -> PathBuf {
        self.index.with_file_name("copies")
    }

    /// Keeps other programs from deleting a copy that is open here, as long as the result is
    /// held. Several can hold one. `None` for a file that is none of these copies, for that of
    /// standard input, which has a lock already, and on a drive that knows no locks.
    pub(crate) fn hold_copy(&self, path: &Path) -> Option<File> {
        if path.parent() != Some(self.own_copies()?) || is_beside_a_copy(path) {
            return None;
        }
        let path = lock_file(path);
        let lock = create_private_file(&path);
        let lock = lock.or_else(|_| OpenOptions::new().write(true).open(&path));
        let pause = || thread::sleep(HOLD_PAUSE);
        lock.ok().filter(|lock| lock_shared(lock, pause))
    }

    /// Deletes copies that are [`UPLOADED_COPY_MAX_AGE`] old or older at `now`,
    /// each together with its name file. Returns how many copies; name files
    /// are not counted. A copy that cannot be deleted is skipped, and so is one
    /// that another bigjson still writes or has open. Nothing is deleted when the folder is a
    /// link.
    pub fn remove_old_copies(&self, now: SystemTime) -> usize {
        self.remove_old(now, |_| true)
    }

    /// The same, but only for copies that a bigjson had open and has left. One of a dropped
    /// file that nobody has opened has no lock file, and somebody can be about to do so.
    pub(crate) fn remove_old_pipes(&self, now: SystemTime) -> usize {
        self.remove_old(now, |copy| {
            !is_beside_a_copy(copy) && lock_file(copy).symlink_metadata().is_ok()
        })
    }

    fn remove_old(&self, now: SystemTime, is_wanted: impl Fn(&Path) -> bool) -> usize {
        let Some(Ok(entries)) = self.own_copies().map(fs::read_dir) else {
            return 0;
        };
        let mut removed = 0;
        for entry in entries.flatten() {
            let path = entry.path();
            let is_old = entry.metadata().is_ok_and(|facts| {
                facts.is_file()
                    && facts.modified().is_ok_and(|time| {
                        now.duration_since(time)
                            .is_ok_and(|age| age >= UPLOADED_COPY_MAX_AGE)
                    })
            });
            if !is_old || !is_wanted(&path) || is_in_use(&path) {
                continue;
            }
            if is_beside_a_copy(&path) {
                // It goes with its copy. Without one, nothing else deletes it.
                if !path.with_extension("").exists() {
                    let _ = fs::remove_file(&path);
                }
            } else if fs::remove_file(&path).is_ok() {
                let _ = fs::remove_file(name_file(&path));
                let _ = fs::remove_file(lock_file(&path));
                removed += 1;
            }
        }
        removed
    }
}

/// The file beside a copy that holds the name it was dropped with.
pub(crate) fn name_file(copy: &Path) -> PathBuf {
    beside(copy, NAME_FILE_EXTENSION)
}

/// Whoever looks whether a copy is in use has its lock alone for an instant, so this tries it a
/// few times. That of standard input is taken for good.
fn lock_shared(lock: &File, pause: impl Fn()) -> bool {
    (0..HOLD_TRIES).any(|time| {
        if time > 0 {
            pause();
        }
        lock.try_lock_shared().is_ok()
    })
}

/// The file beside a copy that a bigjson keeps locked as long as it writes the copy or has it
/// open. The system gives the lock back when that program ends, in whatever way. The copy
/// itself is not locked: on Windows nobody could read it then.
pub(crate) fn lock_file(copy: &Path) -> PathBuf {
    beside(copy, LOCK_FILE_EXTENSION)
}

fn beside(copy: &Path, extension: &str) -> PathBuf {
    let mut path = copy.as_os_str().to_owned();
    path.push(".");
    path.push(extension);
    path.into()
}

/// Whether this is the name file or the lock file of a copy.
fn is_beside_a_copy(path: &Path) -> bool {
    [NAME_FILE_EXTENSION, LOCK_FILE_EXTENSION]
        .iter()
        .any(|extension| path.extension() == Some(OsStr::new(extension)))
}

/// Whether a bigjson still writes this copy or has it open, or the one that this file lies
/// beside.
fn is_in_use(path: &Path) -> bool {
    let copy = if is_beside_a_copy(path) {
        path.with_extension("")
    } else {
        path.to_owned()
    };
    let lock = OpenOptions::new().write(true).open(lock_file(&copy));
    lock.is_ok_and(|lock| matches!(lock.try_lock(), Err(TryLockError::WouldBlock)))
}

/// Makes a folder and those around it that are missing. On Unix only the user
/// can enter what is made here. On Windows the user's own folders are closed to
/// others already.
pub(crate) fn create_private_folder(folder: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}

/// Creates a file that only the user can read. Fails when it is there already.
pub(crate) fn create_private_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

/// `None` when it is damaged. One that stays empty is as good as none.
fn read_secret(path: &Path) -> io::Result<Option<[u8; SECRET_BYTES]>> {
    let start = Instant::now();
    loop {
        let file = File::open(path)?;
        if !file.metadata()?.is_file() {
            return Ok(None);
        }
        let mut secret = Vec::with_capacity(SECRET_BYTES + 1);
        file.take(SECRET_BYTES as u64 + 1)
            .read_to_end(&mut secret)?;
        if let Ok(secret) = <[u8; SECRET_BYTES]>::try_from(secret.as_slice()) {
            return Ok(Some(secret));
        }
        // See `name_with`: where a file has only one name, it is empty for a
        // moment.
        if !secret.is_empty() {
            return Ok(None);
        }
        if start.elapsed() >= SECRET_PATIENCE {
            return Err(io::ErrorKind::NotFound.into());
        }
        thread::sleep(Duration::from_millis(5));
    }
}

/// Gives a complete file another name in the same folder, which must be free. What
/// has the name, also an empty file or a link that leads to nothing, is never replaced.
/// The first name may stay.
pub(crate) fn name_if_free(file: &Path, name: &Path) -> io::Result<()> {
    name_with(file, name, |file, name| fs::hard_link(file, name), || ())
}

/// The same, but an empty file with the name is replaced: a crash has left it.
fn name_if_empty(file: &Path, name: &Path) -> io::Result<()> {
    match name_if_free(file, name) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            replace_empty(file, name, error)
        }
        named => named,
    }
}

/// `link`, and `reserved`, which is called when the name is taken and still empty, are
/// for tests.
fn name_with(
    file: &Path,
    name: &Path,
    link: impl FnOnce(&Path, &Path) -> io::Result<()>,
    reserved: impl FnOnce(),
) -> io::Result<()> {
    match link(file, name) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
            // The file system may know no second names. Then an empty file takes the
            // name, which is refused when it is taken, and is replaced at once.
            drop(create_private_file(name)?);
            reserved();
            // Another process can have taken it for one that a crash has left.
            replace_empty(file, name, io::ErrorKind::AlreadyExists.into())
        }
        named => {
            named?;
            sync_folder_of(name);
            Ok(())
        }
    }
}

/// Replaces an empty file. Gives `taken` when it is not empty, or when another process is
/// replacing it. When it cannot be replaced, it is deleted.
fn replace_empty(file: &Path, name: &Path, taken: io::Error) -> io::Result<()> {
    let is_empty =
        || fs::symlink_metadata(name).is_ok_and(|facts| facts.is_file() && facts.len() == 0);
    if !is_empty() {
        return Err(taken);
    }
    let old = OpenOptions::new().write(true).open(name)?;
    // Of several that find it, one after the other gets the lock, and looks again: the
    // name then leads to another file, which has a content.
    if matches!(old.try_lock(), Err(TryLockError::WouldBlock)) || !is_empty() {
        return Err(taken);
    }
    fs::rename(file, name).inspect_err(|_| {
        if is_empty() {
            let _ = fs::remove_file(name);
        }
    })?;
    sync_folder_of(name);
    Ok(())
}

fn sync_folder_of(name: &Path) {
    if let Some(folder) = name.parent() {
        sync_folder(folder);
    }
}

/// Brings new names in a folder to the disk. Not every file system can do this, and
/// the files are complete without it.
pub(crate) fn sync_folder(folder: &Path) {
    #[cfg(unix)]
    let _ = File::open(folder).and_then(|folder| folder.sync_all());
    #[cfg(not(unix))]
    let _ = folder;
}

/// 32 random hex digits: a file name that is not there yet.
pub(crate) fn random_name() -> io::Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The canonical path, also when the last parts do not exist yet: then the
/// parts that exist are made canonical.
pub(crate) fn canonical(path: &Path) -> PathBuf {
    for existing in path.ancestors() {
        if let (Ok(real), Ok(rest)) = (fs::canonicalize(existing), path.strip_prefix(existing)) {
            // `join` with nothing would add a separator.
            return if rest.as_os_str().is_empty() {
                real
            } else {
                real.join(rest)
            };
        }
    }
    path.to_path_buf()
}

/// Whether there is a folder at the path itself, and not a link to one. bigjson
/// makes no links, so what lies behind one is not its own.
pub(crate) fn is_real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|facts| facts.is_dir())
}

/// Whether a link or a file has the name of a folder.
pub(crate) fn is_something_else(folder: &Path) -> bool {
    fs::symlink_metadata(folder).is_ok_and(|facts| !facts.is_dir())
}

/// Deletes what is in a folder. Goes on after a failure and gives the first one.
/// The folder itself must not be a link. What `stays` is left there.
fn empty(folder: &Path, stays: impl Fn(&Path) -> bool) -> io::Result<()> {
    if is_something_else(folder) {
        return Err(io::Error::other(String::from(terminal::folder_left_as_is(
            folder.display(),
        ))));
    }
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    let mut result = Ok(());
    for entry in entries {
        let deleted = entry.and_then(|entry| {
            if stays(&entry.path()) {
                return Ok(());
            }
            // The type of the entry itself: a link is deleted, not followed.
            if entry.file_type()?.is_dir() {
                fs::remove_dir_all(entry.path())
            } else {
                fs::remove_file(entry.path())
            }
        });
        match deleted {
            // Another bigjson was faster.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            deleted => result = result.and(deleted),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn a_lock_that_somebody_has_for_an_instant_is_tried_again() {
        let place = tempfile::tempdir().expect("a temporary folder");
        let path = place.path().join("a.lock");
        let looker = File::create(&path).expect("a file");
        let lock = File::open(&path).expect("it is there");
        looker.try_lock().expect("nobody has it");
        // Closing alone would leave the lock to a program that starts in this instant.
        assert!(lock_shared(&lock, || looker.unlock().expect("it was held")));
        // One that is not given back is not waited for.
        let (writer, pauses) = (File::open(&path).expect("it is there"), Cell::new(0));
        lock.unlock().expect("it was held");
        writer.try_lock().expect("nobody has it");
        assert!(!lock_shared(&lock, || pauses.set(pauses.get() + 1)));
        assert_eq!(pauses.get(), HOLD_TRIES - 1);
    }

    /// On a file system that knows no second names.
    #[test]
    fn a_name_is_given_without_hard_links() {
        let place = tempfile::tempdir().expect("a temporary folder");
        let (file, name) = (place.path().join("file"), place.path().join("name"));
        let give = || {
            fs::write(&file, "new").expect("a file");
            let refuse = |_: &Path, _: &Path| Err(io::ErrorKind::Unsupported.into());
            name_with(&file, &name, refuse, || ()).map_err(|error| error.kind())
        };
        let content = || fs::read_to_string(&name).expect("it is there");
        assert_eq!(give(), Ok(()));
        assert_eq!((content().as_str(), file.exists()), ("new", false));

        // What is there stays, also when it is empty.
        for old in ["old", ""] {
            fs::write(&name, old).expect("a file");
            assert_eq!(give(), Err(io::ErrorKind::AlreadyExists));
            assert_eq!(content(), old);
        }
        // For the secret, an empty one is what a crash has left, unless somebody is just
        // replacing it.
        let give = || name_if_empty(&file, &name).map_err(|error| error.kind());
        let empty = File::create(&name).expect("a file");
        empty.lock().expect("a lock");
        assert_eq!(give(), Err(io::ErrorKind::AlreadyExists));
        // Windows lets nobody read what another handle has locked.
        assert_eq!(fs::metadata(&name).expect("it is there").len(), 0);
        drop(empty);
        assert_eq!(give(), Ok(()));
        assert_eq!(content(), "new");
    }

    /// One process has taken the name of the secret and waits. Another takes the empty
    /// file for a leftover, and uses a secret of its own.
    #[test]
    fn a_secret_in_use_is_never_replaced() {
        // Also when the first one's file is still there, because nobody has cleaned up.
        for is_kept in [false, true] {
            let place = tempfile::tempdir().expect("a temporary folder");
            let folders = Folders::under(place.path(), place.path());
            let key = place.path().join(SECRET_FILE);
            let first = if is_kept {
                "slow".to_owned()
            } else {
                format!("{SECRET_FILE}.{}", "a".repeat(32))
            };
            let slow = place.path().join(first);
            fs::write(&slow, [7; SECRET_BYTES]).expect("a file");
            let content = || {
                let seal = folders.seal().map(|seal| seal.of(b"content"));
                seal.expect("a secret")
            };
            let mut used = None;
            let refuse = |_: &Path, _: &Path| Err(io::ErrorKind::Unsupported.into());
            let named = name_with(&slow, &key, refuse, || used = Some(content()));
            let named = named.map_err(|error| error.kind());
            assert_eq!(named, Err(io::ErrorKind::AlreadyExists));
            assert_eq!(slow.exists(), is_kept);
            assert!(key.exists());
            assert_eq!(Some(content()), used);
        }
    }

    #[test]
    fn the_variable_moves_everything() {
        let start = tempfile::tempdir().expect("a temporary folder");
        let data = tempfile::tempdir().expect("a temporary folder");

        let found = Folders::find_from(Some(data.path().into()), start.path());
        assert_eq!(found, Ok(Folders::under(data.path(), start.path())));

        let found = Folders::find_from(Some("data".into()), start.path());
        assert_eq!(
            found,
            Ok(Folders::under(&start.path().join("data"), start.path()))
        );

        let unset = Folders::find_from(None, start.path());
        assert_eq!(Folders::find_from(Some("".into()), start.path()), unset);
        assert_ne!(unset, Ok(Folders::under(Path::new(""), start.path())));
    }
}
