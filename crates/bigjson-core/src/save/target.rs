//! The file that a writer makes: it has a name of its own until it is complete.

use std::fs::{self, File, Metadata, OpenOptions};
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};

use super::not_written;
use crate::error::Error;

/// How much of the name of the target is in the name of the temporary file. All
/// of it could make a name that is too long for the system.
const NAME_PART_MAX_BYTES: usize = 100;

/// How often another random name is tried.
const NAMES_MAX: usize = 100;

/// The temporary files of this process that are still there.
static UNFINISHED: Mutex<Vec<Arc<Unfinished>>> = Mutex::new(Vec::new());

/// What [`delete_unfinished`] has found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// Deletes every file that an export of this process has not finished. For a program that
/// ends at once: an export that brings its last bytes to the disk, or works on a large
/// record, does not hear its signal before that is done.
///
/// It never waits for an export.
pub fn delete_unfinished() -> Left {
    let unfinished = lock(&UNFINISHED);
    let mut left = Left::Nothing;
    for one in &*unfinished {
        // Held while the file gets its name. It gets none after this.
        if let Err(TryLockError::WouldBlock) = one.naming.try_lock().map(|_naming| one.delete()) {
            return if one.is_named.load(Ordering::Acquire) {
                Left::Finished
            } else {
                Left::Finishing
            };
        }
        left = Left::Deleted;
    }
    left
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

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
            // A link is replaced itself, but not one to a pipe or a device, or to a file that
            // has lost its name: whoever names it wants the bytes to go there. One that leads
            // nowhere has no such facts.
            let there = if old.is_symlink() {
                fs::metadata(path).ok()
            } else {
                Some(old.clone())
            };
            if there.is_some() && fs::canonicalize(path).is_err() {
                let reason = "it leads to something that has no name";
                let reason = io::Error::new(io::ErrorKind::InvalidInput, reason);
                return Err(not_written(path, reason));
            }
            if let Some(there) = there.filter(|there| !there.is_file()) {
                let reason = if there.is_dir() {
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
                Ok(file) => {
                    let own = Own::of(&file, &path)?;
                    return Ok((file, Temporary::new(path, own)));
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    /// Gives the complete file, which has `size` bytes, the name of the target.
    /// It is closed already: Windows may give no open file another name.
    ///
    /// Others can have a right to write to the folder. So the temporary name is
    /// not trusted: what has it now must still be the file that was written.
    pub fn finish(&self, temporary: Temporary, size: u64) -> Result<(), Error> {
        let give_name = if self.overwrite {
            |from: &Path, to: &Path| fs::rename(from, to)
        } else {
            name_new
        };
        self.finish_by(temporary, size, give_name, || self.sync_folder())
    }

    /// `give_name` as in [`name`](Self::name), and `sync_folder` comes at the end.
    fn finish_by(
        &self,
        temporary: Temporary,
        size: u64,
        give_name: impl FnOnce(&Path, &Path) -> io::Result<()>,
        sync_folder: impl FnOnce(),
    ) -> Result<(), Error> {
        let Unfinished {
            path,
            own,
            naming,
            is_named,
        } = &*temporary.0;
        // Until this returns. Whoever deletes what is unfinished has done so before.
        let naming = lock(naming);
        self.name(path, own, size, give_name).map_err(|error| {
            // Only without `overwrite` does the system say this.
            if error.kind() == io::ErrorKind::AlreadyExists {
                exists(self.path)
            } else {
                not_written(self.path, error)
            }
        })?;
        is_named.store(true, Ordering::Release);
        own.delete(path);
        sync_folder();
        temporary.0.forget();
        drop(naming);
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
        let taken = || io::Error::other("another file took the place of the new one");
        if !own.is_at(temporary, Some(size)) {
            return Err(taken());
        }
        if let Some(old) = &self.old {
            own.take_bits_of(old)?;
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

impl Drop for Temporary {
    fn drop(&mut self) {
        self.0.delete();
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
    #[cfg(unix)]
    file: File,
    #[cfg(not(unix))]
    created: Option<std::time::SystemTime>,
}

impl Own {
    /// For a file that was made at `path` just now. When this fails, for example
    /// because too many files are open, it is deleted.
    fn of(file: &File, path: &Path) -> io::Result<Self> {
        #[cfg(unix)]
        let own = file.try_clone().map(|file| Self { file });
        #[cfg(not(unix))]
        let own = file.metadata().map(|facts| Self {
            created: facts.created().ok(),
        });
        own.inspect_err(|_| {
            let _ = fs::remove_file(path);
        })
    }

    /// Whether the path leads to this file, and not through a link. With `size`,
    /// also whether it has that many bytes.
    fn is_at(&self, path: &Path, size: Option<u64>) -> bool {
        fs::symlink_metadata(path).is_ok_and(|facts| {
            facts.is_file() && size.is_none_or(|size| size == facts.len()) && self.is_same(&facts)
        })
    }

    /// Deletes the file, if it still has this name.
    fn delete(&self, path: &Path) {
        if self.is_at(path, None) {
            let _ = fs::remove_file(path);
        }
    }

    /// Whether the path leads to this file after it was given this name.
    #[cfg(unix)]
    fn has_name(&self, path: &Path, size: u64) -> bool {
        self.is_at(path, Some(size))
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

        let own = self.file.metadata();
        own.is_ok_and(|own| (own.dev(), own.ino()) == (facts.dev(), facts.ino()))
    }

    #[cfg(not(unix))]
    fn is_same(&self, facts: &Metadata) -> bool {
        facts.created().ok() == self.created
    }

    /// Gives the file the permission bits of the one that it replaces, through
    /// the open file: a path could lead to another one by now. Not the bits with
    /// which a program runs as another user, because this is a new content.
    #[cfg(unix)]
    fn take_bits_of(&self, old: &Metadata) -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;

        let bits = old.permissions().mode() & 0o777;
        self.file.set_permissions(fs::Permissions::from_mode(bits))
    }

    /// Windows has no such bits: the rights come from the folder.
    #[cfg(not(unix))]
    fn take_bits_of(&self, _old: &Metadata) -> io::Result<()> {
        Ok(())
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
        fs::write(&theirs, "theirs").expect("another file");

        assert_eq!(delete_unfinished(), Left::Deleted);
        assert!(!left.0.path.exists());
        // Its export has not heard of it yet.
        assert_eq!(delete_unfinished(), Left::Deleted);
        targets[0].finish(left, 3).expect_err("it is gone");
        assert!(!paths[0].exists());
        assert_eq!(fs::read_to_string(&paths[1]).expect("a file"), "new");
        assert_eq!(fs::read_to_string(&theirs).expect("a file"), "theirs");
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
