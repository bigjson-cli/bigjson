//! Where bigjson keeps its own files, and where it looks for files.

use std::ffi::{OsStr, OsString};
use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use bigjson_core::limits::UPLOADED_COPY_MAX_AGE;
use bigjson_core::saved::Seal;
use directories::{ProjectDirs, UserDirs};

use crate::failure::Failure;
use crate::protocol::ErrorCode;
use crate::saved_sessions::not_yet;

/// For tests: everything of bigjson lies below the folder that it names.
const DATA_DIR_VARIABLE: &str = "BIGJSON_DATA_DIR";

/// The name file of a copy has the name of the copy and this extension.
pub(crate) const NAME_FILE_EXTENSION: &str = "name";

/// The lock file of a copy has the name of the copy and this extension.
pub(crate) const LOCK_FILE_EXTENSION: &str = "lock";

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
            Failure::new(
                ErrorCode::Internal,
                format!("The current folder cannot be used: {error}"),
            )
        })?;
        Self::find_from(std::env::var_os(DATA_DIR_VARIABLE), &start)
    }

    fn find_from(data: Option<OsString>, start: &Path) -> Result<Self, Failure> {
        if let Some(data) = data.filter(|data| !data.is_empty()) {
            return Ok(Self::under(&start.join(data), start));
        }
        let (Some(own), Some(user)) = (ProjectDirs::from("", "", "bigjson"), UserDirs::new())
        else {
            return Err(Failure::new(
                ErrorCode::Internal,
                "Your home folder cannot be found",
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
    /// the same time gets the same one. So far there is none.
    ///
    /// # Errors
    ///
    /// `internal` when it cannot be read or made.
    pub fn seal(&self) -> Result<Seal, Failure> {
        Err(not_yet())
    }

    /// Empties `index`, `copies` and [`downloads`](Self::downloads). A folder
    /// that is not there is no error. One that is a link is left as it is: what
    /// lies behind it need not be bigjson's. A copy of standard input stays while
    /// the bigjson that made it runs.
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
            .map_err(|error| {
                Failure::new(
                    ErrorCode::Internal,
                    format!("The cache cannot be emptied: {error}"),
                )
            })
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
            (&self.index, "--clear-cache does not empty it"),
            (
                &self.named_copies(),
                "nothing in it is used or deleted, and dropped files cannot be copied",
            ),
            (
                &self.downloads(),
                "nothing in it is used or deleted, and exports cannot be downloaded",
            ),
        ]
        .into_iter()
        .filter(|(folder, _)| is_something_else(folder))
        .map(|(folder, effect)| {
            let is_link = folder.is_symlink();
            let kind = if is_link { "a link" } else { "not a folder" };
            format!("{} is {kind}, so {effect}.", folder.display())
        })
        .collect()
    }

    /// `copies` by its name in the cache, which may be a link.
    fn named_copies(&self) -> PathBuf {
        self.index.with_file_name("copies")
    }

    /// Deletes copies that are [`UPLOADED_COPY_MAX_AGE`] old or older at `now`,
    /// each together with its name file. Returns how many copies; name files
    /// are not counted. A copy that cannot be deleted is skipped, and so is one
    /// that another bigjson still writes. Nothing is deleted when the folder is a
    /// link.
    pub fn remove_old_copies(&self, now: SystemTime) -> usize {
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
            if !is_old || is_in_use(&path) {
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

/// The file beside the copy of standard input that its bigjson keeps locked. The
/// system gives the lock back when that program ends, in whatever way. The copy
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

/// Whether a bigjson still writes this copy, or the one that this file lies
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

/// 32 random hex digits: a file name that is not there yet.
pub(crate) fn random_name() -> io::Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The canonical path, also when the last parts do not exist yet: then the
/// parts that exist are made canonical.
fn canonical(path: &Path) -> PathBuf {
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
fn is_something_else(folder: &Path) -> bool {
    fs::symlink_metadata(folder).is_ok_and(|facts| !facts.is_dir())
}

/// Deletes what is in a folder. Goes on after a failure and gives the first one.
/// The folder itself must not be a link. What `stays` is left there.
fn empty(folder: &Path, stays: impl Fn(&Path) -> bool) -> io::Result<()> {
    if is_something_else(folder) {
        return Err(io::Error::other(format!(
            "{} is not a folder but a link or a file, so it is left as it is",
            folder.display()
        )));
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
    use super::*;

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
