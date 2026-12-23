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
        let copies = &self.folders.copies;
        let (path, file) = create(copies, extension(&name)).map_err(|error| failure(&error))?;
        Ok(Upload {
            path,
            name: name[..name.floor_char_boundary(COPY_NAME_MAX_BYTES)].to_owned(),
            file: Some(file),
        })
    }
}

impl Upload {
    /// Adds bytes at the end.
    ///
    /// # Errors
    ///
    /// `upload`, with the reason of the system.
    pub fn write(&mut self, bytes: &[u8]) -> Result<(), Failure> {
        self.file
            .as_mut()
            .map_or(Ok(()), |file| file.write_all(bytes))
            .map_err(|error| failure(&error))
    }

    /// Writes the name file, and gives the canonical path of the copy, complete
    /// on disk.
    ///
    /// # Errors
    ///
    /// `upload`, with the reason of the system. The copy is then deleted.
    pub fn finish(mut self) -> Result<PathBuf, Failure> {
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
            let _ = fs::remove_file(&self.path);
            let _ = fs::remove_file(name_file(&self.path));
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
