//! Copies of dropped files (`POST /upload`).

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use bigjson_core::limits::{COPY_NAME_MAX_BYTES, MIB};
use percent_encoding::percent_decode_str;

use super::{Access, Browser};
use crate::failure::Failure;
use crate::folders::{
    LOCK_FILE_EXTENSION, NAME_FILE_EXTENSION, create_private_file, create_private_folder,
    lock_file, name_file, random_name,
};
use crate::protocol::ErrorCode;
use crate::session::saved::name_beside;

/// A longer extension says nothing about the content.
const EXTENSION_MAX_LETTERS: usize = 16;

/// A copy that is being written. Dropped before `finish`, it deletes the file.
#[derive(Debug)]
pub struct Upload {
    path: PathBuf,
    /// The text of the name file.
    name: String,
    /// `None` once the copy is complete.
    file: Option<File>,
    /// The first failure of `write`. A part is then missing, so the copy can no
    /// longer be finished.
    failed: Option<Failure>,
    /// The folder of copies of the session that was open at the beginning.
    session: Option<PathBuf>,
    access: Access,
}

impl Browser {
    /// Starts a copy of a dropped file, in the open session if there is one. `name` is the value of `X-File-Name`,
    /// still percent-encoded. It is used for display and for the extension
    /// only: the stored name is random.
    ///
    /// # Errors
    ///
    /// `upload` when `name` cannot be decoded or when the file cannot be
    /// created.
    pub fn begin_upload(&self, name: &str) -> Result<Upload, Failure> {
        let name = decoded(name).ok_or_else(|| {
            Failure::new(ErrorCode::Upload, "The name of the file cannot be read")
        })?;
        let name = last_part(&name);
        let session = self.access.copies_of_session();
        let (path, file) = self
            .create_copy(session.as_deref(), extension(&name))
            .map_err(|error| failure(&error))?;
        Ok(Upload {
            path,
            name: name[..name.floor_char_boundary(COPY_NAME_MAX_BYTES)].to_owned(),
            file: Some(file),
            failed: None,
            session,
            access: self.access.clone(),
        })
    }

    /// A new copy that is shown as `name` from the start, and not only when it
    /// is complete. Its path is canonical. Whoever makes it also deletes it.
    ///
    /// Until the lock is dropped, no other bigjson deletes the copy. In `session`, its
    /// folder of copies, no other one deletes anything, so there is no lock.
    pub(crate) fn begin_named_copy(
        &self,
        name: &str,
        session: Option<&Path>,
    ) -> io::Result<NamedCopy> {
        let path = match session {
            Some(copies) => new_place(copies, None)?,
            None => new_place(self.copies()?, None)?,
        };
        let begin = || {
            // First, so that the copy is never there without it.
            let lock = match session {
                Some(_) => None,
                None => Some(create_private_file(&lock_file(&path))?),
            };
            // Some network drives know no locks. The copy is needed all the same.
            let _ = lock.as_ref().map(File::try_lock);
            let file = create_private_file(&path)?;
            create_private_file(&name_file(&path))?.write_all(name.as_bytes())?;
            let path = fs::canonicalize(&path)?;
            Ok(NamedCopy { path, file, lock })
        };
        begin().inspect_err(|_| remove_copy(&path))
    }

    fn create_copy(
        &self,
        session: Option<&Path>,
        extension: Option<String>,
    ) -> io::Result<(PathBuf, File)> {
        let copies = session.map_or_else(|| self.copies(), Ok)?;
        let path = new_place(copies, extension)?;
        let file = create_private_file(&path)?;
        Ok((path, file))
    }

    fn copies(&self) -> io::Result<&Path> {
        // Looked at each time: a link can have been put there since the start.
        self.folders.own_copies().ok_or_else(|| {
            io::Error::other("the folder for copies is a link or a file, so it is left alone")
        })
    }
}

/// A copy with its name file and, outside of sessions, its lock file.
pub(crate) struct NamedCopy {
    pub path: PathBuf,
    pub file: File,
    pub lock: Option<File>,
}

/// What a copy is copied for.
#[derive(Clone, Copy)]
pub(crate) enum CopyFor {
    /// A session that is made from the open files.
    NewSession,
    /// The user opens it in a session.
    OpenFile,
}

/// Copies a copy into the folder of copies of a session, under a new name, with its name
/// file and the time of its change. Gives the new path, complete on the disk. It ends soon
/// after `is_over` says so.
///
/// # Errors
///
/// `cancelled`, `no_space`, `write_failed`, with a sentence for the `purpose`. Nothing is
/// left then.
pub(crate) fn copy_into(
    from: &Path,
    copies: &Path,
    purpose: CopyFor,
    is_over: &dyn Fn() -> bool,
) -> Result<PathBuf, Failure> {
    /// After so many bytes `is_over` is asked. The system copies them by itself if it can.
    const PART_BYTES: u64 = 16 * MIB;
    let (no_space, not_copied) = match purpose {
        CopyFor::NewSession => (
            "There is not enough space to copy the copies into the session",
            "The session cannot be saved: a copy cannot be copied",
        ),
        CopyFor::OpenFile => (
            "There is not enough space to copy this file into the session",
            "This file cannot be copied into the session",
        ),
    };
    let failure = |error: io::Error| match error.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
            Failure::new(ErrorCode::NoSpace, no_space)
        }
        _ => Failure::new(ErrorCode::WriteFailed, format!("{not_copied}: {error}")),
    };
    let extension = from.extension().and_then(|extension| extension.to_str());
    let to = new_place(copies, extension.map(str::to_owned)).map_err(failure)?;
    let copy = || -> io::Result<bool> {
        let mut old = File::open(from)?;
        let facts = old.metadata()?;
        let mut new = create_private_file(&to)?;
        let mut left = facts.len();
        while left > 0 {
            if is_over() {
                return Ok(false);
            }
            let part = left.min(PART_BYTES);
            if io::copy(&mut (&mut old).take(part), &mut new)? < part {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            left -= part;
        }
        // It is a part of what tells whether the file is the same.
        new.set_modified(facts.modified()?)?;
        new.sync_all()?;
        if let Some(name) = name_beside(from) {
            let mut beside = create_private_file(&name_file(&to))?;
            beside.write_all(name.as_bytes())?;
            beside.sync_all()?;
        }
        Ok(!is_over())
    };
    match copy() {
        Ok(true) => Ok(to),
        Ok(false) => {
            remove_copy(&to);
            Err(bigjson_core::error::Error::Cancelled.into())
        }
        Err(error) => {
            remove_copy(&to);
            Err(failure(error))
        }
    }
}

/// Deletes a copy together with the files beside it.
pub(crate) fn remove_copy(path: &Path) {
    let _ = fs::remove_file(path);
    let _ = fs::remove_file(name_file(path));
    let _ = fs::remove_file(lock_file(path));
}

impl Upload {
    /// Adds bytes at the end. After a failure every further call, and `finish`,
    /// gives the same failure.
    ///
    /// # Errors
    ///
    /// `upload`, with the reason of the system.
    pub fn write(&mut self, bytes: &[u8]) -> Result<(), Failure> {
        self.look_at_session();
        if self.failed.is_none()
            && let Some(file) = &mut self.file
        {
            self.failed = file.write_all(bytes).err().map(|error| failure(&error));
        }
        self.failed.clone().map_or(Ok(()), Err)
    }

    /// Writes the name file, and gives the canonical path of the copy, complete
    /// on disk.
    ///
    /// # Errors
    ///
    /// `upload`, with the reason of the system, also when a `write` failed
    /// before. The copy is then deleted.
    pub fn finish(mut self) -> Result<PathBuf, Failure> {
        self.look_at_session();
        if let Some(failure) = self.failed.take() {
            return Err(failure);
        }
        let path = self.complete().map_err(|error| failure(&error))?;
        self.file = None;
        Ok(path)
    }

    /// A copy belongs to the session that is open when it is dropped. The next one could
    /// not keep it.
    fn look_at_session(&mut self) {
        if self.failed.is_none() && self.access.copies_of_session() != self.session {
            self.failed = Some(Failure::new(
                ErrorCode::Upload,
                "Another session was opened during the copy. Drop the file again.",
            ));
        }
    }

    fn complete(&self) -> io::Result<PathBuf> {
        if let Some(file) = &self.file {
            file.sync_all()?;
        }
        create_private_file(&name_file(&self.path))?.write_all(self.name.as_bytes())?;
        fs::canonicalize(&self.path)
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        if let Some(file) = self.file.take() {
            // Closed first: Windows deletes no open file.
            drop(file);
            remove_copy(&self.path);
        }
    }
}

fn failure(error: &io::Error) -> Failure {
    Failure::new(
        ErrorCode::Upload,
        format!("The file could not be copied: {error}"),
    )
}

/// `None` when a `%` is not followed by two hex digits, or when the bytes are
/// not UTF-8.
fn decoded(name: &str) -> Option<String> {
    let whole = name.split('%').skip(1).all(|part| {
        let digits = part.as_bytes().get(..2);
        digits.is_some_and(|digits| digits.iter().all(u8::is_ascii_hexdigit))
    });
    if !whole {
        return None;
    }
    let name = percent_decode_str(name).decode_utf8().ok()?;
    Some(name.into_owned())
}

/// The part after the last separator, of any system, without control characters.
fn last_part(name: &str) -> String {
    let start = name.rfind(['/', '\\']).map_or(0, |at| at + 1);
    name[start..]
        .chars()
        .filter(|letter| !letter.is_control())
        .collect()
}

/// The extension for the stored name, in lower case. It tells the kind of the
/// file. Those of the files beside a copy are left out, so that a copy never
/// looks like one.
fn extension(name: &str) -> Option<String> {
    let (_, extension) = name.rsplit_once('.')?;
    let extension = extension.to_ascii_lowercase();
    let fits = (1..=EXTENSION_MAX_LETTERS).contains(&extension.len())
        && extension.bytes().all(|byte| byte.is_ascii_alphanumeric())
        && ![NAME_FILE_EXTENSION, LOCK_FILE_EXTENSION].contains(&extension.as_str());
    fits.then_some(extension)
}

/// A path in the folder of copies where nothing is yet. The folder is made.
fn new_place(copies: &Path, extension: Option<String>) -> io::Result<PathBuf> {
    create_private_folder(copies)?;
    // Also when the folder was made with other bits before.
    #[cfg(unix)]
    fs::set_permissions(copies, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    let mut name = random_name()?;
    if let Some(extension) = extension {
        name.push('.');
        name.push_str(&extension);
    }
    Ok(copies.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browse::Access;
    use crate::folders::Folders;

    #[test]
    fn a_failed_write_cannot_be_finished() {
        let data = tempfile::tempdir().expect("a temporary folder");
        let folders = Folders::under(data.path(), data.path());
        let access = Access::new(&[], &folders).expect("no roots");
        let browser = Browser::new(folders.clone(), access);
        let mut upload = browser.begin_upload("a.json").expect("a copy begins");
        upload.write(b"[1,").expect("the first part");

        // A file that is open for reading only refuses the next part.
        let reading = File::open(&upload.path).expect("the copy is there");
        let writing = upload.file.replace(reading);
        let failure = upload.write(b"2,").expect_err("it cannot be written");
        assert_eq!(failure.code, ErrorCode::Upload);

        // The disk works again, but a part is missing.
        upload.file = writing;
        assert_eq!(upload.write(b"3]"), Err(failure.clone()));
        assert_eq!(upload.finish(), Err(failure));
        let left = fs::read_dir(&folders.copies).expect("the folder is there");
        assert_eq!(left.count(), 0);
    }
}
