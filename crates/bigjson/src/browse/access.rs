//! From a path as it was given to the canonical one.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use bigjson_text::paths;

use super::paths::{not_a_folder, path_failure};
use crate::failure::Failure;
use crate::folders::Folders;
use crate::protocol::ErrorCode;

/// The longest path that is looked at, in bytes. No system opens a longer one:
/// Linux and macOS stop at 4,096 or before, Windows at 32,767. A message can
/// hold a path of millions of parts, and each part costs a look at the disk.
const PATH_MAX_BYTES: usize = if cfg!(windows) { 32_767 } else { 4_096 };

/// Finds the files and folders that a path leads to, and knows the folders of copies of
/// sessions (spec, section 12, "File access").
#[derive(Clone, Debug)]
pub struct Access {
    /// Canonical. They come and go, so clones share this. A path that is compared is
    /// canonical each time: when a link has taken the place of the folder, it leads
    /// elsewhere.
    of_sessions: Arc<RwLock<OfSessions>>,
    /// Where relative paths start.
    start: PathBuf,
}

/// Folders of copies of sessions.
#[derive(Debug, Default)]
struct OfSessions {
    /// That of the open one. New copies go there.
    open: Option<PathBuf>,
    /// Those of earlier ones, as long as a file in them is open.
    earlier: Vec<PathBuf>,
}

impl OfSessions {
    fn all(&self) -> impl Iterator<Item = &PathBuf> {
        self.open.iter().chain(&self.earlier)
    }
}

impl Access {
    #[must_use]
    pub fn new(folders: &Folders) -> Self {
        Self {
            of_sessions: Arc::default(),
            start: folders.start.clone(),
        }
    }

    /// Another session is open, or none. `copies` is its folder of copies, canonical, and
    /// not a link. The one before stays known until [`keep_copies`](Self::keep_copies).
    pub(crate) fn open_copies(&self, copies: Option<PathBuf>) {
        let folders = &mut *self.write_of_sessions();
        let before = std::mem::replace(&mut folders.open, copies);
        folders.earlier.extend(before);
        folders
            .earlier
            .retain(|earlier| Some(earlier) != folders.open.as_ref());
    }

    /// Of the folders of earlier sessions, only those that `is_used` stay known.
    pub(crate) fn keep_copies(&self, is_used: impl Fn(&Path) -> bool) {
        let mut folders = self.write_of_sessions();
        folders.earlier.retain(|folder| is_used(folder));
    }

    /// Where a copy that is made now belongs, when a session is open.
    pub(crate) fn copies_of_session(&self) -> Option<PathBuf> {
        self.of_sessions().open.clone()
    }

    /// Whether a file lies in a folder of copies of a session.
    pub(crate) fn is_copy_of_session(&self, real: &Path) -> bool {
        let folders = self.of_sessions();
        folders
            .all()
            .any(|folder| real.parent() == Some(folder.as_path()))
    }

    fn of_sessions(&self) -> RwLockReadGuard<'_, OfSessions> {
        let folders = self.of_sessions.read();
        folders.unwrap_or_else(PoisonError::into_inner)
    }

    fn write_of_sessions(&self) -> RwLockWriteGuard<'_, OfSessions> {
        let folders = self.of_sessions.write();
        folders.unwrap_or_else(PoisonError::into_inner)
    }

    /// The canonical path of an existing file or folder: links are resolved.
    /// A relative path is taken from `folders.start`. Open exactly the path that
    /// this returns: the one that was given can lead elsewhere a moment later.
    ///
    /// # Errors
    ///
    /// `not_found`, also for a path that is too long for any system;
    /// `no_permission`; `read_failed` when the system reports another error.
    pub fn resolve(&self, path: &Path) -> Result<PathBuf, Failure> {
        check_length(path)?;
        self.real(path).map_err(|error| path_failure(path, error))
    }

    /// The full path of a file that is to be written: its folder is resolved as
    /// by [`resolve`](Self::resolve), and the last step is a plain name. The
    /// file may be there or not, and nothing is made.
    ///
    /// A link leads to the file that it names, so that writing replaces the
    /// file and not the link. A link to nothing is given as it is: to a writer
    /// it is something that exists. Write exactly the path that this returns,
    /// and follow no link there: one can have been made a moment later.
    ///
    /// # Errors
    ///
    /// `not_found` when the path has no name at its end, is too long, or its folder
    /// does not exist; `no_permission`; `read_failed` when the system reports
    /// another error about the folder.
    pub fn resolve_new(&self, path: &Path) -> Result<PathBuf, Failure> {
        check_length(path)?;
        let (Some(folder), Some(name)) = (path.parent(), plain_name(path)) else {
            return Err(Failure::said(
                ErrorCode::NotFound,
                paths::NO_FILE_NAME.clone(),
            ));
        };
        let real = self
            .real(folder)
            .map_err(|error| match path_failure(folder, error) {
                failure if failure.code() == ErrorCode::NotFound => not_a_folder(folder),
                failure => failure,
            })?;
        if !real.is_dir() {
            return Err(not_a_folder(folder));
        }
        let new = real.join(name);
        // An error: nothing is there, or a link whose end cannot be found.
        Ok(fs::canonicalize(&new).unwrap_or(new))
    }

    /// The canonical path of something that exists.
    fn real(&self, path: &Path) -> io::Result<PathBuf> {
        fs::canonicalize(self.start.join(path))
    }
}

/// Said without a look at the disk, so it tells nothing about it. The path is
/// not repeated in the message: it can fill megabytes.
fn check_length(path: &Path) -> Result<(), Failure> {
    if path.as_os_str().len() > PATH_MAX_BYTES {
        return Err(Failure::said(ErrorCode::NotFound, paths::TOO_LONG.clone()));
    }
    Ok(())
}

/// The last step of a path, when it is the name of a file. [`Path::file_name`]
/// alone would give `in` for `in/` and `in/.`.
fn plain_name(path: &Path) -> Option<&OsStr> {
    let name = path.file_name()?;
    let whole = path.as_os_str().as_encoded_bytes();
    let bytes = name.as_encoded_bytes();
    let is_wrong = |byte: &u8| {
        // On Windows `a:b` is a second content of the file `a`.
        *byte == 0 || (cfg!(windows) && *byte == b':')
    };
    let is_plain = whole.ends_with(bytes)
        && !bytes.iter().any(is_wrong)
        && !bytes.ends_with(b".")
        && !bytes.ends_with(b" ")
        && !is_device(&name.to_string_lossy());
    is_plain.then_some(name)
}

/// Whether Windows takes a name for a device, whatever stands behind the first
/// dot. Such a name, and one that ends in a dot or a blank, is refused on every
/// system: a file made on one may be opened on another.
fn is_device(name: &str) -> bool {
    let name = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    let name = name.to_ascii_uppercase();
    let has_number = |kind| {
        // Windows also reads the small numbers above the line.
        let mut rest = name.strip_prefix(kind).unwrap_or_default().chars();
        matches!(rest.next(), Some('1'..='9' | '¹' | '²' | '³')) && rest.next().is_none()
    };
    matches!(
        name.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || has_number("COM")
        || has_number("LPT")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copies_of_an_earlier_session_are_known_as_long_as_they_are_used() {
        let folder = tempfile::tempdir().expect("a folder");
        let access = Access::new(&Folders::under(folder.path(), folder.path()));
        let [one, two] = ["one", "two"].map(|name| folder.path().join(name));
        let known = || [&one, &two].map(|it| access.is_copy_of_session(&it.join("a.json")));
        assert_eq!(known(), [false, false]);
        access.open_copies(Some(one.clone()));
        access.open_copies(Some(two.clone()));
        assert_eq!(access.copies_of_session(), Some(two.clone()));
        access.keep_copies(|folder| folder == one);
        assert_eq!(known(), [true, true]);
        access.keep_copies(|_| false);
        assert_eq!(known(), [false, true]);
        access.open_copies(None);
        access.keep_copies(|_| false);
        assert_eq!(known(), [false, false]);
    }
}
