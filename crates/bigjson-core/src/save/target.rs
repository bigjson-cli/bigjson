//! The file that a writer makes: it has a name of its own until it is complete.

use std::fs::{self, File, Metadata, OpenOptions};
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};

use super::not_written;
use crate::error::Error;

/// How much of the name of the target is in the name of the temporary file. All
/// of it could make a name that is too long for the system.
const NAME_PART_MAX_BYTES: usize = 100;

/// How often another random name is tried.
const NAMES_MAX: usize = 100;

/// Where a new file is to go.
pub(super) struct Target<'a> {
    path: &'a Path,
    overwrite: bool,
    /// The file that is to be replaced.
    old: Option<Metadata>,
}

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
            if !old.is_file() && !old.is_symlink() {
                let reason = if old.is_dir() {
                    io::Error::new(io::ErrorKind::IsADirectory, "it is a folder")
                } else {
                    io::Error::new(io::ErrorKind::InvalidInput, "it is not a regular file")
                };
                return Err(not_written(path, reason));
            }
        }
        Ok(Self {
            path,
            overwrite,
            old: old.filter(Metadata::is_file),
        })
    }

    /// Makes the temporary file in the folder of the target.
    pub fn begin(&self) -> Result<(File, Temporary), Error> {
        self.create().map_err(|error| not_written(self.path, error))
    }

    fn create(&self) -> io::Result<(File, Temporary)> {
        let name = self.path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        let name = name.to_string_lossy();
        let name = &name[..name.floor_char_boundary(NAME_PART_MAX_BYTES)];
        // An existing file is never opened, so nothing depends on how hard the
        // number is to guess.
        for number in (0..NAMES_MAX).map(|n| RandomState::new().hash_one(n)) {
            let path = self
                .path
                .with_file_name(format!(".{name}.bigjson-{number:016x}.tmp"));
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            // The old file can be closed to others. The new one is, too, until
            // it gets the same bits.
            #[cfg(unix)]
            if self.old.is_some() {
                std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            }
            match options.open(&path) {
                Ok(file) => return Ok((file, Temporary(path))),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    /// Gives the complete file the name of the target. It is closed already:
    /// Windows gives no open file another name.
    pub fn finish(&self, temporary: Temporary) -> Result<(), Error> {
        self.keep_bits(&temporary.0)
            .and_then(|()| {
                if self.overwrite {
                    fs::rename(&temporary.0, self.path)
                } else {
                    name_new(&temporary.0, self.path)
                }
            })
            .map_err(|error| {
                // Only without `overwrite` does the system say this.
                if error.kind() == io::ErrorKind::AlreadyExists {
                    exists(self.path)
                } else {
                    not_written(self.path, error)
                }
            })?;
        drop(temporary);
        self.sync_folder();
        Ok(())
    }

    /// Gives the new file the permission bits of the old one. Not those with
    /// which a program runs as another user: this is a new content.
    #[cfg(unix)]
    fn keep_bits(&self, temporary: &Path) -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;

        let Some(old) = &self.old else { return Ok(()) };
        let bits = old.permissions().mode() & 0o777;
        fs::set_permissions(temporary, fs::Permissions::from_mode(bits))
    }

    #[cfg(not(unix))]
    fn keep_bits(&self, _temporary: &Path) -> io::Result<()> {
        // Windows has no such bits, and rights come from the folder.
        let _ = &self.old;
        Ok(())
    }

    /// Brings the new name to the disk. Not every file system can do this, and
    /// the file is complete without it.
    fn sync_folder(&self) {
        #[cfg(unix)]
        if let Some(folder) = self.path.parent() {
            let folder = if folder.as_os_str().is_empty() {
                Path::new(".")
            } else {
                folder
            };
            let _ = File::open(folder).and_then(|folder| folder.sync_all());
        }
    }
}

/// The temporary file. Dropped, it is deleted; once it has another name, nothing
/// is there to delete.
pub(super) struct Temporary(PathBuf);

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Gives a file a name that must be free. A rename would replace what has the
/// name, on every system; a second name for the file is refused then. The first
/// name goes away with [`Temporary`].
fn name_new(temporary: &Path, target: &Path) -> io::Result<()> {
    match fs::hard_link(temporary, target) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
            // The file system may know no second names. If it is something else,
            // this fails, too, and tells it.
            name_reserved(temporary, target)
        }
        done => done,
    }
}

/// The same without a second name: an empty file takes the name, which is
/// refused when it is taken, and is then replaced at once. So nobody ever finds
/// a part of the content under the name.
fn name_reserved(temporary: &Path, target: &Path) -> io::Result<()> {
    File::create_new(target)?;
    let renamed = fs::rename(temporary, target);
    if renamed.is_err() {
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
    use super::*;

    #[test]
    fn a_file_system_without_hard_links() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let [temporary, target] = ["temporary", "target"].map(|name| folder.path().join(name));
        let read = |path| fs::read_to_string(path).expect("the file is there");
        fs::write(&temporary, "new").expect("a file");
        name_reserved(&temporary, &target).expect("the name is free");
        assert_eq!(read(&target), "new");
        assert!(!temporary.exists());

        fs::write(&temporary, "newer").expect("a file");
        let error = name_reserved(&temporary, &target).expect_err("the name is taken");
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(read(&target), "new");

        // When the second step fails, the name is free again.
        let [missing, other] = ["missing", "other"].map(|name| folder.path().join(name));
        name_reserved(&missing, &other).expect_err("there is no file to rename");
        assert!(!other.exists());
    }
}
