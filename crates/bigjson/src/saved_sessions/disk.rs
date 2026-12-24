//! What bigjson does to the disk for sessions, step by step.
//!
//! Everything that changes something below a folder of sessions goes through
//! [`Disk`], so that a test can end it after each step, as a crash does.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::Arc;
#[cfg(windows)]
use std::time::{Duration, Instant};

use crate::folders::{create_private_file, create_private_folder, is_real_folder, sync_folder};

/// Asked before each step. After an error nothing more is done.
pub(super) type BeforeStep = Arc<dyn Fn() -> io::Result<()> + Send + Sync>;

#[derive(Clone, Default)]
pub(super) struct Disk {
    /// For tests.
    pub before_step: Option<BeforeStep>,
}

impl Disk {
    fn step(&self) -> io::Result<()> {
        self.before_step.as_ref().map_or(Ok(()), |before| before())
    }

    /// Makes a folder that only the user can enter, and those around it.
    pub fn make_folder(&self, folder: &Path) -> io::Result<()> {
        self.step()?;
        create_private_folder(folder)
    }

    /// Makes a file with this content, complete on the disk. The name must be
    /// free: what lies there could be a link.
    pub fn make_file(&self, path: &Path, content: &[u8]) -> io::Result<()> {
        self.step()?;
        let mut file = create_private_file(path)?;
        // In two parts, because a crash can come between them.
        let (first, second) = content.split_at(content.len() / 2);
        for part in [first, second] {
            self.step()?;
            file.write_all(part)?;
        }
        self.step()?;
        file.sync_all()
    }

    /// Replaces a file by one with this content. `new` is its name until it is
    /// complete, in the same folder. What has that name is deleted: a crash left
    /// it there, or somebody put it there.
    pub fn replace_file(&self, path: &Path, new: &Path, content: &[u8]) -> io::Result<()> {
        self.remove_file(new)?;
        let replaced = self
            .make_file(new, content)
            .and_then(|()| self.rename(new, path));
        if replaced.is_err() {
            let _ = self.remove_file(new);
        }
        replaced
    }

    /// Copies a file with its time of change, as long as it is now: it can go on
    /// growing. The new one is private.
    pub fn copy_file(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.step()?;
        let mut old = File::open(from)?;
        let facts = old.metadata()?;
        let mut new = create_private_file(to)?;
        self.step()?;
        io::copy(&mut (&mut old).take(facts.len()), &mut new)?;
        // Not every file system keeps every time, and nothing depends on it here.
        let _ = facts.modified().and_then(|time| new.set_modified(time));
        new.sync_all()
    }

    pub fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.step()?;
        rename_patiently(from, to)?;
        if let Some(folder) = to.parent() {
            sync_folder(folder);
        }
        Ok(())
    }

    /// Gives a file a second name, unless something has that name already: then
    /// nothing is done.
    pub fn name_if_free(&self, file: &Path, name: &Path) -> io::Result<()> {
        self.step()?;
        match crate::folders::name_if_free(file, name) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
            named => named,
        }
    }

    /// Deletes a file or a link. One that is not there is no error.
    pub fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.step()?;
        ignore_missing(fs::remove_file(path))
    }

    /// Deletes what bigjson has put into the folder of a session, and the folder
    /// when nothing else is in it. No link is followed.
    pub fn remove_session(&self, folder: &Path) -> io::Result<()> {
        for name in super::OWN_FILES {
            let path = folder.join(name);
            if fs::symlink_metadata(&path).is_ok_and(|facts| !facts.is_dir()) {
                self.remove_file(&path)?;
            }
        }
        for name in super::OWN_FOLDERS {
            let path = folder.join(name);
            if is_real_folder(&path) {
                self.step()?;
                ignore_missing(fs::remove_dir_all(&path))?;
            } else if path.is_symlink() {
                self.step()?;
                // On Windows, a link to a folder is deleted as a folder is.
                ignore_missing(fs::remove_file(&path).or_else(|_| fs::remove_dir(&path)))?;
            }
        }
        self.step()?;
        match ignore_missing(fs::remove_dir(folder)) {
            Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => Ok(()),
            removed => removed,
        }
    }
}

fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

#[cfg(not(windows))]
fn rename_patiently(from: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, to)
}

/// On Windows, another program that has the file open for a moment, such as a
/// virus scanner, is a reason to try again.
#[cfg(windows)]
fn rename_patiently(from: &Path, to: &Path) -> io::Result<()> {
    let start = Instant::now();
    loop {
        match fs::rename(from, to) {
            Err(error)
                if error.kind() == io::ErrorKind::PermissionDenied
                    && start.elapsed() < Duration::from_secs(1) =>
            {
                std::thread::sleep(Duration::from_millis(20));
            }
            renamed => return renamed,
        }
    }
}
