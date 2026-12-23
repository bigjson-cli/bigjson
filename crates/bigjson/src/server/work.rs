//! Runs work that blocks, away from the threads that answer.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{Semaphore, watch};

use crate::failure::Failure;
use crate::protocol::ErrorCode;

/// How long a job that asks for files by their path may take. A network drive
/// that is gone can hang for minutes.
const FOLDER_TIME_MAX: Duration = Duration::from_secs(10);

/// How many jobs of each kind run at the same time, for all tabs together. They
/// are apart so that a drive that hangs holds up only its own kind. All
/// together stay far below the number of blocking threads of the runtime.
#[derive(Clone, Debug)]
pub(crate) struct Work {
    pub windows: Arc<Semaphore>,
    /// Records, and the way to a container.
    pub records: Arc<Semaphore>,
    /// Browsing. A thread that hangs keeps its place, so when a drive is gone
    /// all of these can be taken for long.
    pub folders: Arc<Semaphore>,
    pub pages: Arc<Semaphore>,
    pub prefs: Arc<Semaphore>,
    /// Looking whether an open file changed.
    pub checks: Arc<Semaphore>,
    pub opens: Arc<Semaphore>,
    pub uploads: Arc<Semaphore>,
    /// Searches for a dropped file. Each has many threads of its own.
    pub searches: Arc<Semaphore>,
    pub profiles: Arc<Semaphore>,
    /// Indexes of containers inside a value. A file has its own thread always.
    pub inner_indexes: Arc<Semaphore>,
    /// How many jobs run.
    busy: Arc<watch::Sender<usize>>,
}

impl Work {
    pub fn new() -> Self {
        let limit = |jobs| Arc::new(Semaphore::new(jobs));
        Self {
            windows: limit(64),
            records: limit(64),
            folders: limit(64),
            pages: limit(16),
            prefs: limit(16),
            checks: limit(32),
            opens: limit(16),
            uploads: limit(16),
            searches: limit(2),
            profiles: limit(2),
            inner_indexes: limit(32),
            busy: Arc::new(watch::Sender::new(0)),
        }
    }

    /// Counts a job until the result is dropped.
    pub fn count(&self) -> Counted {
        self.busy.send_modify(|jobs| *jobs += 1);
        Counted(Arc::clone(&self.busy))
    }

    /// Waits until no job runs, but not longer than `most`.
    pub async fn idle(&self, most: Duration) {
        let mut jobs = self.busy.subscribe();
        let _ = tokio::time::timeout(most, jobs.wait_for(|jobs| *jobs == 0)).await;
    }

    /// Runs a job when one of `limit` is free. A job that panics gives
    /// `internal`.
    pub async fn run<T: Send + 'static>(
        &self,
        limit: &Arc<Semaphore>,
        job: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Failure> {
        // Nobody closes a limit.
        let permit = Arc::clone(limit).acquire_owned().await;
        let counted = self.count();
        let job = tokio::task::spawn_blocking(move || {
            // Both are kept until the thread is free, also when nobody waits for
            // the result any more.
            let _kept = (permit, counted);
            job()
        });
        job.await.map_err(|_| internal())
    }

    /// The same for a job that asks for files by their path. Its thread is left
    /// behind when it takes too long.
    pub async fn run_in_time<T: Send + 'static>(
        &self,
        limit: &Arc<Semaphore>,
        job: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Failure> {
        tokio::time::timeout(FOLDER_TIME_MAX, self.run(limit, job))
            .await
            .unwrap_or_else(|_| {
                Err(Failure::new(
                    ErrorCode::ReadFailed,
                    "The folder does not answer. The drive may be disconnected.",
                ))
            })
    }
}

/// A job that runs.
pub(crate) struct Counted(Arc<watch::Sender<usize>>);

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.send_modify(|jobs| *jobs -= 1);
    }
}

/// For a fault in the program. What went wrong is not said, because the text of
/// a panic can hold a part of a record.
pub(crate) fn internal() -> Failure {
    Failure::new(
        ErrorCode::Internal,
        "Something went wrong inside bigjson. Try again.",
    )
}
