//! The lock of a session. It is one of the system, so it ends with the program, in
//! whatever way that ends.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use super::disk::Disk;

/// How long opening a session tries: those that list sessions try each lock for a
/// moment.
const PATIENCE: Duration = Duration::from_millis(200);
const PAUSE: Duration = Duration::from_millis(2);
/// So many times at least, also when the system lets this thread wait.
const TIMES_MIN: usize = 20;

/// Who else may have the lock at the same time.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Share {
    /// Nobody.
    Alone,
    /// Those that only read.
    Readers,
}

/// Asks the system for a lock, without waiting.
pub(super) type TryLock = Arc<dyn Fn(&File, Share) -> Result<(), TryLockError> + Send + Sync>;

pub(super) fn try_lock(file: &File, share: Share) -> Result<(), TryLockError> {
    match share {
        Share::Alone => file.try_lock(),
        Share::Readers => file.try_lock_shared(),
    }
}

/// A lock that is held until this is dropped.
pub(super) struct Lock {
    /// `None` where the system has no locks.
    file: Option<File>,
}

impl Lock {
    pub fn is_real(&self) -> bool {
        self.file.is_some()
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        // Closing the file would do, unless a program that is being started has it for
        // a moment, too.
        if let Some(file) = &self.file {
            let _ = file.unlock();
        }
    }
}

/// Takes the lock at `path`, and makes the file if it is not there. `None` when
/// somebody else has it. What lies at `path` must not be a link.
pub(super) fn take(
    path: &Path,
    share: Share,
    try_lock: &TryLock,
    disk: &Disk,
) -> io::Result<Option<Lock>> {
    let open = || OpenOptions::new().read(true).write(true).open(path);
    let file = match open() {
        // It is made with its session, but Git leaves it out.
        Err(error) if error.kind() == io::ErrorKind::NotFound => match disk.make_file(path, b"") {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
            _ => open()?,
        },
        file => file?,
    };
    let start = Instant::now();
    for times in 1.. {
        match try_lock(&file, share) {
            Ok(()) => break,
            Err(TryLockError::WouldBlock) => {
                if times >= TIMES_MIN && start.elapsed() >= PATIENCE {
                    return Ok(None);
                }
                thread::sleep(PAUSE);
            }
            // Some network drives know no locks. They say it in many ways.
            Err(TryLockError::Error(error)) => {
                tracing::warn!(
                    "There are no locks at {path:?}, so nothing keeps another bigjson from \
                     opening this session: {error}"
                );
                return Ok(Some(Lock { file: None }));
            }
        }
    }
    Ok(Some(Lock { file: Some(file) }))
}

/// Whether somebody has the lock alone. Nothing is made, and those that look at the
/// same time do not see each other.
pub(super) fn is_taken(path: &Path, try_lock: &TryLock) -> bool {
    let is_file = fs::symlink_metadata(path).is_ok_and(|facts| facts.is_file());
    if !is_file {
        return false;
    }
    let Ok(file) = File::open(path) else {
        return false;
    };
    match try_lock(&file, Share::Readers) {
        Ok(()) => {
            let _ = file.unlock();
            false
        }
        Err(TryLockError::WouldBlock) => true,
        Err(TryLockError::Error(_)) => false,
    }
}
