//! Copies of dropped files (`POST /upload`).

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use bigjson_core::limits::COPY_NAME_MAX_BYTES;
use percent_encoding::percent_decode_str;

use super::Browser;
use crate::failure::Failure;
use crate::folders::{
    NAME_FILE_EXTENSION, create_private_file, create_private_folder, name_file, random_name,
};
use crate::protocol::ErrorCode;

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
}

impl Browser {
    /// Starts a copy of a dropped file. `name` is the value of `X-File-Name`,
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
        let (path, file) = self
            .create_copy(extension(&name))
            .map_err(|error| failure(&error))?;
        Ok(Upload {
            path,
            name: name[..name.floor_char_boundary(COPY_NAME_MAX_BYTES)].to_owned(),
            file: Some(file),
            failed: None,
        })
    }

    /// A new copy that is shown as `name` from the start, and not only when it
    /// is complete. Its path is canonical. Whoever makes it also deletes it.
    pub(crate) fn begin_named_copy(&self, name: &str) -> io::Result<(PathBuf, File)> {
        let (path, file) = self.create_copy(None)?;
        let named = create_private_file(&name_file(&path))
            .and_then(|mut file| file.write_all(name.as_bytes()))
            .and_then(|()| fs::canonicalize(&path));
        match named {
            Ok(path) => Ok((path, file)),
            Err(error) => {
                drop(file);
                remove_copy(&path);
                Err(error)
            }
        }
    }

    fn create_copy(&self, extension: Option<String>) -> io::Result<(PathBuf, File)> {
        // Looked at each time: a link can have been put there since the start.
        let copies = self.folders.own_copies().ok_or_else(|| {
            io::Error::other("the folder for copies is a link or a file, so it is left alone")
        })?;
        create(copies, extension)
    }
}

/// Deletes a copy together with its name file.
pub(crate) fn remove_copy(path: &Path) {
    let _ = fs::remove_file(path);
    let _ = fs::remove_file(name_file(path));
}

impl Upload {
    /// Adds bytes at the end. After a failure every further call, and `finish`,
    /// gives the same failure.
    ///
    /// # Errors
    ///
    /// `upload`, with the reason of the system.
    pub fn write(&mut self, bytes: &[u8]) -> Result<(), Failure> {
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
        if let Some(failure) = self.failed.take() {
            return Err(failure);
        }
        let path = self.complete().map_err(|error| failure(&error))?;
        self.file = None;
        Ok(path)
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
/// file. The one of a name file is left out, so that a copy never looks like
/// one.
fn extension(name: &str) -> Option<String> {
    let (_, extension) = name.rsplit_once('.')?;
    let extension = extension.to_ascii_lowercase();
    let fits = (1..=EXTENSION_MAX_LETTERS).contains(&extension.len())
        && extension.bytes().all(|byte| byte.is_ascii_alphanumeric())
        && extension != NAME_FILE_EXTENSION;
    fits.then_some(extension)
}

fn create(copies: &Path, extension: Option<String>) -> io::Result<(PathBuf, File)> {
    create_private_folder(copies)?;
    // Also when the folder was made with other bits before.
    #[cfg(unix)]
    fs::set_permissions(copies, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    let mut name = random_name()?;
    if let Some(extension) = extension {
        name.push('.');
        name.push_str(&extension);
    }
    let path = copies.join(name);
    let file = create_private_file(&path)?;
    Ok((path, file))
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
