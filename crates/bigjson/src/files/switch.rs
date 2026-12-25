//! Another session takes the place of the one that is open (design spec, section 14a,
//! "Switching").
//!
//! A switch runs on a thread that may block, and one at a time: see
//! [`Files::one_change`]. The hub changes in two steps. First all files go, and from
//! then on it says that nothing is open and tells no list. Then the files of the other
//! session are opened, and one step tells them together with their session.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, MutexGuard, PoisonError, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, Instant};

use super::{File, Files, Hub, lock};
use crate::failure::Failure;
use crate::protocol::{ErrorCode, OpenSession};
use crate::session::saved::Current;

/// How long the threads that index closed files may take to end. They stop as soon as
/// they look at their signal, unless the disk does not answer.
const INDEX_END_MAX: Duration = Duration::from_secs(2);

/// The files of one session are closed, and those of the next are not open yet. Dropped,
/// also after a panic, it ends that.
struct Between<'a>(&'a Files);

impl Drop for Between<'_> {
    fn drop(&mut self) {
        let mut hub = self.0.hub();
        if hub.end_switch() {
            hub.tell_files();
            self.0.tell_session(&hub);
        }
    }
}

impl Files {
    /// Held while the session changes, so that the end of bigjson waits for that.
    pub(super) fn one_change(&self) -> MutexGuard<'_, ()> {
        lock(&self.shared.changing)
    }

    /// Held by what puts a file into the hub and into the session, or takes it out of
    /// both: a change of the session sees both or none.
    pub(crate) fn in_one_step(&self) -> RwLockReadGuard<'_, ()> {
        let steps = self.shared.steps.read();
        steps.unwrap_or_else(PoisonError::into_inner)
    }

    fn alone(&self) -> RwLockWriteGuard<'_, ()> {
        let steps = self.shared.steps.write();
        steps.unwrap_or_else(PoisonError::into_inner)
    }

    /// Why the user has to be asked before the open files are closed for another
    /// session: `busy`.
    pub(crate) fn reason_to_ask(&self) -> Option<Failure> {
        self.reason_in(&self.hub())
    }

    fn reason_in(&self, hub: &Hub) -> Option<Failure> {
        let busy = |text: &str| Some(Failure::new(ErrorCode::Busy, text));
        if hub.has_export() {
            return busy("An export is running. Stop it and switch?");
        }
        let own = &self.shared.own_copy;
        let path = own.path.get().filter(|_| !own.has_ended())?;
        if !own.is_complete.load(Ordering::Acquire) {
            return busy("Standard input is still open. Stop reading it and switch?");
        }
        let is_saved = hub.file_at(path).is_some_and(|file| file.key().is_some());
        if is_saved {
            return None;
        }
        busy("What was piped in is in no session. Delete it and switch?")
    }

    /// Closes all files, lets the open session go, and opens the files of `next`, or
    /// none. `answer` is called when they are open or missing, before the pages are told.
    /// Blocks.
    ///
    /// # Errors
    ///
    /// `busy`, unless `force` is set. Nothing has changed then.
    pub(crate) fn switch_to(
        &self,
        next: Option<&Arc<Current>>,
        force: bool,
        answer: impl FnOnce(Option<OpenSession>),
    ) -> Result<(), Failure> {
        let _one = self.one_change();
        let (left, gone) = {
            let _alone = self.alone();
            let mut hub = self.hub();
            if !force && let Some(reason) = self.reason_in(&hub) {
                return Err(reason);
            }
            let gone = hub.begin_switch()?;
            self.shared.access.open_copies(None);
            (lock(&self.shared.session).take(), gone)
        };
        let between = Between(self);
        // The reading ends. A copy that a session names stays.
        self.shared.own_copy.end();
        let mut files = Vec::with_capacity(gone.len());
        for gone in gone {
            self.shared.watcher.unwatch(&gone.file.path);
            files.push(Arc::clone(&gone.file));
            self.let_go_of_file(gone);
        }
        let told = left.map(|left| {
            let told = self.leave(&left, &files);
            (left, told)
        });
        drop(files);
        let opened = next.map(|next| self.open_files_of(next));
        {
            let mut hub = self.hub();
            hub.end_switch();
            answer(self.session_in(&hub));
            hub.tell_files();
            self.tell_session(&hub);
        }
        drop(between);
        for file in opened.iter().flatten() {
            self.start(file);
        }
        if let Some(next) = next {
            next.begins(self);
        }
        if let Some((left, told)) = told {
            left.tell(self, &told);
        }
        Ok(())
    }

    /// The last of a session: its state is written, then what has grown is saved, and
    /// nothing works for it any more. Its lock is given back when the last one drops it.
    /// Blocks. Gives what the user has to hear of.
    pub(super) fn leave(&self, current: &Current, files: &[Arc<File>]) -> Vec<Failure> {
        current.stopping().cancel();
        // First: the indexes can be built again.
        let told = current.write();
        for file in files {
            file.save_growth();
        }
        let until = Instant::now() + INDEX_END_MAX;
        while files.iter().any(|file| file.is_being_indexed()) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
        }
        self.forget_copies_of_others();
        told
    }

    /// Of the copies of earlier sessions, only those that are open may be used.
    pub(super) fn forget_copies_of_others(&self) {
        let open = self.paths();
        let own = &self.shared.own_copy;
        // Standard input can still open.
        let input = own.path.get().filter(|_| !own.has_ended());
        let is_in = |path: &PathBuf, folder: &Path| path.parent() == Some(folder);
        self.shared
            .access
            .keep_copies(|folder| open.iter().chain(input).any(|path| is_in(path, folder)));
    }
}
