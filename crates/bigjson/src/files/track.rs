//! A container in use: its index, which runs on a thread of its own, and what
//! the pages were told about it.

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{
    Chunk, Chunks, Container, Extent, Found, Progress, Query, Record, SyntaxError, Walk, Walked,
};
use bigjson_core::error::Error;
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::ContainerKind;
use bigjson_core::limits::{
    PASS_SPARE_CORES, PROGRESS_EVENTS_PER_SECOND, SAMPLE_AFTER_INDEX_UNDER_BYTES,
};
use bigjson_core::source::ReadAt;
use rayon::ThreadPool;
use tokio::sync::{oneshot, watch};
use tokio::time::{Instant, sleep};

use super::conditions::ChunkEnd;
use super::passes::PassLinks;
use super::profiles::ProfileState;
use super::{File, Files, NotOpen, Shown, lock, not_open};
use crate::failure::Failure;
use crate::protocol::{
    ContainerPath, ErrorCode, ErrorReport, FileChange, FileChanged, FileId, IndexProgress,
    ProfileReady, ServerEvent,
};
use crate::server::testing::Clock;
use crate::server::work::internal;
use crate::session::tab::Event;

/// How often a running index is asked how far it is: often at first, because
/// the first screen may wait for it, and then less.
const FIRST_LOOK: Duration = Duration::from_millis(2);
const LOOK_INTERVAL_MAX: Duration = Duration::from_millis(50);

/// The time between two events of an index. A fifth longer than the limit asks,
/// because the network can bring two events closer together.
const EVENT_INTERVAL: Duration = Duration::from_millis(1_200 / PROGRESS_EVENTS_PER_SECOND as u64);

/// The key of a container in maps: the text of its path.
pub(super) fn key(path: &ContainerPath) -> String {
    // A path of texts and numbers can always be written.
    serde_json::to_string(path).unwrap_or_default()
}

/// The threads that index files of lines. An index keeps all threads of its
/// pool busy until it ends.
#[derive(Default)]
pub(super) struct Pools {
    /// All cores but [`PASS_SPARE_CORES`].
    large: OnceLock<Option<ThreadPool>>,
    /// One thread, so that a small file does not wait for a large one.
    small: OnceLock<Option<ThreadPool>>,
}

impl Pools {
    fn for_file_of(&self, bytes: u64) -> Option<&ThreadPool> {
        let make = |threads| {
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
            pool.thread_name(|_| "index".to_owned()).build().ok()
        };
        if bytes < SAMPLE_AFTER_INDEX_UNDER_BYTES {
            return self.small.get_or_init(|| make(1)).as_ref();
        }
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let threads = cores.saturating_sub(PASS_SPARE_CORES).max(1);
        self.large.get_or_init(|| make(threads)).as_ref()
    }
}

/// A container that somebody holds: a view, or a request. Its work stops when
/// the last one lets it go.
///
/// Passes are opened on it, and on nothing else: it is the same `Arc` for all who
/// hold the container.
pub(crate) struct Track {
    job: Arc<Job>,
    links: PassLinks,
    /// How often the file had grown when the path was followed last.
    checked_at: AtomicU64,
}

/// What the threads and tasks share that work on a container.
pub(crate) struct Job {
    /// On which its passes are open.
    track: Weak<Track>,
    /// The file that it belongs to.
    owner: Weak<File>,
    file: FileId,
    path: ContainerPath,
    container: Arc<dyn Container>,
    cancel: Cancel,
    index: Mutex<IndexRun>,
    /// Changes whenever the index is further, or has ended.
    news: watch::Sender<u64>,
    /// What the last event with `done: true` said. Changed only under the hub.
    pub(super) told: Mutex<Option<Told>>,
    pub(super) profile: Mutex<ProfileState>,
}

#[derive(Default)]
struct IndexRun {
    is_running: bool,
    /// Why the last run ended early.
    failure: Option<Failure>,
    /// The last such failure, and how many there were. They stay when the index is
    /// started again: the passes that they have ended ask for the reason later.
    last_failure: Option<Failure>,
    failures: u64,
    /// The pages were told of `failure`. Set only under the hub: a tab hears of
    /// it with the others, or after its `hello`.
    is_told: bool,
}

/// When the pages are told how far an index is.
struct Pace {
    told_at: Instant,
}

impl Pace {
    /// Whether an event is due. If so, the next one is due only after
    /// [`EVENT_INTERVAL`].
    fn is_due(&mut self, now: Instant) -> bool {
        let is_due = now.duration_since(self.told_at) >= EVENT_INTERVAL;
        if is_due {
            self.told_at = now;
        }
        is_due
    }
}

/// The facts of an index that is complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Told {
    pub records: u64,
    pub end: u64,
}

impl Track {
    pub(super) fn root(
        owner: Weak<File>,
        file: FileId,
        container: Arc<dyn Container>,
        links: PassLinks,
    ) -> Arc<Self> {
        let path = ContainerPath(Vec::new());
        Self::inside(owner, file, path, container, 0, links)
    }

    pub(super) fn inside(
        owner: Weak<File>,
        file: FileId,
        path: ContainerPath,
        container: Arc<dyn Container>,
        checked_at: u64,
        links: PassLinks,
    ) -> Arc<Self> {
        Arc::new_cyclic(|track| Self {
            links,
            job: Arc::new(Job {
                track: Weak::clone(track),
                owner,
                file,
                path,
                container,
                cancel: Cancel::new(),
                index: Mutex::default(),
                news: watch::Sender::new(0),
                told: Mutex::default(),
                profile: Mutex::default(),
            }),
            checked_at: AtomicU64::new(checked_at),
        })
    }

    pub(super) fn links(&self) -> &PassLinks {
        &self.links
    }

    /// Why a pass, or a question about it, has failed. When the index ended
    /// early, that is the reason, and the pass itself only knows that it was
    /// given up, with [`Error::Changed`]. The file can have changed all the same,
    /// so the caller looks at the disk after that error.
    ///
    /// `failures_before` is what [`index_failures`](Self::index_failures) said
    /// before the pass was opened: one that came earlier has not ended it.
    pub(crate) fn failure_of_pass(&self, error: Error, failures_before: u64) -> Failure {
        let of_index = match error {
            Error::Changed => {
                let run = lock(&self.job.index);
                let is_new = run.failures > failures_before;
                run.last_failure.clone().filter(|_| is_new)
            }
            _ => None,
        };
        of_index.unwrap_or_else(|| error.into())
    }

    /// How often the index has ended early.
    pub(crate) fn index_failures(&self) -> u64 {
        lock(&self.job.index).failures
    }

    pub(crate) fn job(&self) -> &Arc<Job> {
        &self.job
    }

    pub(super) fn is_checked_at(&self, grown: u64) -> bool {
        self.checked_at.load(Ordering::Acquire) == grown
    }

    pub(super) fn set_checked_at(&self, grown: u64) {
        self.checked_at.store(grown, Ordering::Release);
    }

    pub(super) fn is_for(&self, container: &Arc<dyn Container>) -> bool {
        let address = |container: &Arc<dyn Container>| Arc::as_ptr(container).cast::<()>();
        address(&self.job.container) == address(container)
    }
}

thread_local! {
    static IS_WALKING: Cell<bool> = const { Cell::new(false) };
    static WALKS: RefCell<Option<Arc<AtomicU64>>> = const { RefCell::new(None) };
}

/// Runs something that may read chunks, and counts in `walks` each one that this thread
/// begins to read: before its first byte, so before anything can be made of it.
pub(super) fn count_walks<T>(walks: &Arc<AtomicU64>, run: impl FnOnce() -> T) -> T {
    struct End;
    impl Drop for End {
        fn drop(&mut self) {
            WALKS.set(None);
        }
    }
    WALKS.set(Some(Arc::clone(walks)));
    let _end = End;
    run()
}

/// This thread goes through the records of a chunk. At the end of the walk, the
/// [`ChunkEnd`] lets go of the condition. Without a walk, whoever asks the condition does.
struct Walking;

impl Walking {
    fn begin() -> Self {
        IS_WALKING.set(true);
        WALKS.with_borrow(|walks| {
            if let Some(walks) = walks {
                walks.fetch_add(1, Ordering::AcqRel);
            }
        });
        Self
    }
}

impl Drop for Walking {
    fn drop(&mut self) {
        IS_WALKING.set(false);
    }
}

/// See [`Walking`].
pub(crate) fn is_walking() -> bool {
    IS_WALKING.get()
}

impl Drop for Track {
    fn drop(&mut self) {
        self.job.cancel();
        self.links.container_is_closed();
    }
}

/// So that whoever holds the container keeps its index running.
impl Container for Track {
    fn kind(&self) -> ContainerKind {
        self.job.container.kind()
    }

    fn bytes(&self) -> Arc<dyn ReadAt> {
        self.job.container.bytes()
    }

    fn extent(&self) -> Extent {
        self.job.container.extent()
    }

    fn progress(&self) -> Progress {
        self.job.container.progress()
    }

    fn syntax_error(&self) -> Option<SyntaxError> {
        self.job.container.syntax_error()
    }

    fn focus(&self, offset: u64) {
        self.job.container.focus(offset);
    }

    fn index(&self, cancel: &Cancel) -> Result<(), Error> {
        self.job.container.index(cancel)
    }

    fn records(&self, query: &Query, cancel: &Cancel) -> Result<Found, Error> {
        self.job.container.records(query, cancel)
    }

    fn chunks(&self) -> Chunks {
        self.job.container.chunks()
    }

    fn chunk(&self, index: u64) -> Option<Chunk> {
        self.job.container.chunk(index)
    }

    fn chunk_at(&self, offset: u64) -> Option<u64> {
        self.job.container.chunk_at(offset)
    }

    fn walk(
        &self,
        chunk: &Chunk,
        how: Walk<'_>,
        each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    ) -> Result<u32, Error> {
        // Only passes walk.
        self.links.before_a_chunk(how.cancel)?;
        let _walking = Walking::begin();
        let _end = ChunkEnd;
        self.job.container.walk(chunk, how, each)
    }

    fn pick(
        &self,
        chunk: &Chunk,
        positions: &[u32],
        cancel: &Cancel,
    ) -> Result<Vec<Record>, Error> {
        self.job.container.pick(chunk, positions, cancel)
    }
}

impl Job {
    pub(super) fn owner(&self) -> Weak<File> {
        Weak::clone(&self.owner)
    }

    /// `None` when nobody holds the container any more.
    pub(super) fn held(&self) -> Option<Arc<Track>> {
        self.track.upgrade()
    }

    pub(crate) fn path(&self) -> &ContainerPath {
        &self.path
    }

    /// Why its index has ended early, if it has.
    pub(super) fn failure(&self) -> Option<Failure> {
        lock(&self.index).failure.clone()
    }

    pub(super) fn profile_ready(&self) -> Event {
        Event::new(ServerEvent::ProfileReady(ProfileReady {
            file: self.file,
            container: self.path.clone(),
        }))
    }

    pub(crate) fn container(&self) -> &dyn Container {
        &*self.container
    }

    /// The container without the [`Track`] around it, for somebody who must not keep that.
    pub(super) fn shared_container(&self) -> Arc<dyn Container> {
        Arc::clone(&self.container)
    }

    pub(super) fn signal(&self) -> &Cancel {
        &self.cancel
    }

    pub(super) fn cancel(&self) {
        self.cancel.cancel();
        self.tell_waiting();
    }

    /// Returns when nobody holds the container any more.
    pub(super) async fn closed(&self) {
        let is_over = |_: &u64| self.cancel.is_cancelled();
        let _ = self.news.subscribe().wait_for(is_over).await;
    }

    fn is_root(&self) -> bool {
        self.path.0.is_empty()
    }

    fn tell_waiting(&self) {
        self.news
            .send_modify(|count| *count = count.wrapping_add(1));
    }

    /// Starts the index if it is not complete and does not run, also after a
    /// failure. If it is complete already, the pages are told. But it runs also when only
    /// the save is left: the threads of a filter can be through the new part of a file
    /// before this is called, and they do not save it.
    pub(crate) fn start_index(self: &Arc<Self>, files: &Files) {
        if self.container.progress().done && self.save_due().is_none() {
            self.report(files);
        } else {
            self.run_index(files, true);
        }
    }

    /// The index of a file from the cache is thrown away when it turns out not
    /// to fit. Then it has to be built, although nobody asked for it.
    pub(crate) fn keep_indexing(self: &Arc<Self>, files: &Files) {
        if !self.container.progress().done {
            self.run_index(files, false);
        }
    }

    /// See [`Lines::save_due`]. `None` also for what is no file of lines.
    fn save_due(&self) -> Option<Duration> {
        let file = self.owner.upgrade().filter(|_| self.is_root())?;
        file.lines.as_ref()?.save_due()
    }

    fn run_index(self: &Arc<Self>, files: &Files, also_after_failure: bool) {
        let mut run = lock(&self.index);
        if run.is_running
            || self.cancel.is_cancelled()
            || (run.failure.is_some() && !also_after_failure)
        {
            return;
        }
        run.is_running = true;
        run.failure = None;
        run.is_told = false;
        drop(run);
        let runtime = files.shared.runtime.clone();
        runtime.spawn(index(files.clone(), Arc::clone(self)));
    }

    fn progress_event(&self, extent: Extent, progress: Progress) -> IndexProgress {
        let size = extent.span.len();
        IndexProgress {
            file: self.file,
            container: self.path.clone(),
            bytes: if progress.done { size } else { progress.bytes },
            records: progress.records,
            done: progress.done,
            size: extent.end_known.then_some(size),
        }
    }

    /// Whether a thread reads the container for its index, or may still save that.
    pub(crate) fn is_being_indexed(&self) -> bool {
        lock(&self.index).is_running
    }

    /// Tells the pages how far the index is. When it is complete, also what
    /// follows for the file from that.
    pub(super) fn report(&self, files: &Files) {
        let hub = files.hub();
        if self.cancel.is_cancelled() {
            return;
        }
        let progress = self.container.progress();
        let extent = self.container.extent();
        let span = extent.span;
        let event = self.progress_event(extent, progress);
        let event = Event::new(ServerEvent::IndexProgress(event));
        let now = progress.done.then_some(Told {
            records: progress.records,
            end: span.end,
        });
        let before = std::mem::replace(&mut *lock(&self.told), now);
        if !self.is_root() {
            if now.is_none() || now != before {
                hub.tell_viewers(&event, self);
            }
            return;
        }
        let Some(file) = self.owner.upgrade() else {
            return;
        };
        let growth = progress.done.then(|| lock(&file.disk).growth.take());
        let growth = growth.flatten();
        if now.is_some() && now == before && growth.is_none() {
            return;
        }
        hub.tell_all(&event);
        if !progress.done {
            return;
        }
        let shown = Shown {
            size: self.container.bytes().size(),
            records: Some(progress.records),
        };
        let shown_before = std::mem::replace(&mut *lock(&file.shown), shown);
        // The first index changes nothing that a page has to be told twice.
        let is_other = shown_before.size != shown.size
            || (shown_before.records.is_some() && shown_before.records != shown.records);
        if is_other || growth.is_some() {
            hub.tell_files();
        }
        if let Some(growth) = growth {
            hub.tell_all(&Event::new(ServerEvent::FileChanged(FileChanged {
                file: self.file,
                what: FileChange::Grown,
                added: growth
                    .records_before
                    .map(|before| progress.records.saturating_sub(before)),
                can_save_as: true,
            })));
            files.follow_growth(file.root.job());
        }
    }

    /// Tells the pages that show the container why its index has ended early.
    /// Otherwise they would show an estimate for ever and not say why.
    fn report_failure(&self, files: &Files, failure: &Failure) {
        let event = self.failure_event(failure);
        let hub = files.hub();
        // Closed meanwhile.
        if self.cancel.is_cancelled() {
            return;
        }
        {
            let mut run = lock(&self.index);
            // Not when the index was started again meanwhile.
            run.is_told = run.failure.as_ref() == Some(failure);
        }
        if self.is_root() {
            hub.tell_all(&event);
        } else {
            hub.tell_viewers(&event, self);
        }
    }

    fn failure_event(&self, failure: &Failure) -> Event {
        Event::new(ServerEvent::Error(ErrorReport {
            re: None,
            code: failure.code(),
            message: failure.message().to_owned(),
            view: None,
            file: Some(self.file),
            span: None,
            link: None,
        }))
    }

    /// What the other tabs were told when the index ended early, for a tab that
    /// was not there. The caller holds the hub.
    pub(super) fn missed_failure(&self) -> Option<Event> {
        let run = lock(&self.index);
        let failure = run.failure.as_ref().filter(|_| run.is_told)?;
        Some(self.failure_event(failure))
    }

    /// Blocks. Runs on a thread that does nothing else.
    fn index_now(&self, files: &Files) -> Result<(), Failure> {
        let shared = &files.shared;
        if let Some(gate) = &shared.hooks.index_gate {
            gate.wait(&self.cancel);
        }
        if let Some(kind) = shared.hooks.index_failure {
            return Err(Error::Read(kind.into()).into());
        }
        let run = || self.container.index(&self.cancel);
        // The pass over a document is sequential. It needs no pool, and there it
        // would wait behind the files.
        let is_lines = self.is_root()
            && self
                .owner
                .upgrade()
                .is_some_and(|file| file.lines.is_some());
        let pool = is_lines
            .then(|| shared.pools.for_file_of(self.container.bytes().size()))
            .flatten();
        pool.map_or_else(run, |pool| pool.install(run))
            .map_err(Failure::from)
    }
}

/// Runs the index of a container to its end.
async fn index(files: Files, job: Arc<Job>) {
    let limit = Arc::clone(&files.shared.work.inner_indexes);
    // Nobody closes the limit.
    let _permit = if job.is_root() {
        None
    } else {
        limit.acquire_owned().await.ok()
    };
    loop {
        let result = index_once(&files, &job).await;
        let mut run = lock(&job.index);
        run.failure = match result {
            // The file has grown just now.
            Ok(()) if !job.container.progress().done && !job.cancel.is_cancelled() => continue,
            Ok(()) => None,
            Err(_) if job.cancel.is_cancelled() => Some(not_open(NotOpen::File)),
            Err(failure) => Some(failure),
        };
        run.is_running = false;
        if run.failure.is_some() {
            run.last_failure = run.failure.clone();
            run.failures += 1;
        }
        break;
    }
    if job.container.progress().done {
        job.report(&files);
        // It was saved on the way.
        if let Some(track) = job.track.upgrade() {
            files.records_are_kept(track);
        }
        files.save_when_due(&job);
    }
    job.tell_waiting();
    let failure = lock(&job.index).failure.clone();
    if let Some(failure) = failure
        && !job.cancel.is_cancelled()
    {
        tracing::warn!("The index of a file ended early: {failure}");
        // They would wait for the rest of it. This comes after `is_running` was
        // set back: a pass that is opened later starts the index again.
        if let Some(track) = job.track.upgrade() {
            files.passes().forget(&track);
        }
        if failure.code() != ErrorCode::Changed {
            job.report_failure(&files, &failure);
        } else if let Some(file) = job.owner.upgrade() {
            // This tells it with `file.changed`.
            files.check(&file);
        }
    }
}

impl Files {
    /// The times at which the indexes of growing files are saved, by the clock of a test.
    pub(super) fn timed(&self, lines: Lines) -> Lines {
        let Some(clock) = self.shared.hooks.clock.clone() else {
            return lines;
        };
        let start = std::time::Instant::now();
        lines.timed_by(move || start + clock.now())
    }

    /// A file that goes on growing is saved only from time to time. When it stops, nobody
    /// else comes back for the last part, and what was indexed there on fields would not
    /// count (design spec, section 8a, "Lost growth"). The index of the file runs once
    /// more when the time is over: it finds nothing to read, and saves.
    fn save_when_due(&self, job: &Arc<Job>) {
        if job.save_due().is_none() {
            return;
        }
        let Some(file) = job.owner.upgrade() else {
            return;
        };
        if file.is_save_due.swap(true, Ordering::AcqRel) {
            return;
        }
        let (files, job) = (self.downgrade(), Arc::downgrade(job));
        let clock = self.shared.hooks.clock.clone();
        self.shared.runtime.spawn(async move {
            // It keeps neither the file nor the others while it waits.
            loop {
                let (now, wait) = {
                    let Some(job) = job.upgrade().filter(|job| !job.cancel.is_cancelled()) else {
                        return;
                    };
                    let Some(file) = job.owner.upgrade() else {
                        return;
                    };
                    // First, so that whoever has something new to save from here on sees it.
                    file.is_save_due.store(false, Ordering::Release);
                    // Before the question: a clock that is turned after it counts, too.
                    let now = clock.as_ref().map(Clock::now);
                    let Some(wait) = job.save_due() else { return };
                    if wait.is_zero() {
                        if let Some(files) = files.upgrade() {
                            job.run_index(&files, false);
                        }
                        return;
                    }
                    if file.is_save_due.swap(true, Ordering::AcqRel) {
                        return;
                    }
                    (now, wait)
                };
                match (&clock, now) {
                    (Some(clock), Some(now)) => clock.until(now + wait).await,
                    _ => sleep(wait).await,
                }
            }
        });
    }
}

async fn index_once(files: &Files, job: &Arc<Job>) -> Result<(), Failure> {
    let (sender, mut result) = oneshot::channel();
    let thread = {
        let (files, job) = (files.clone(), Arc::clone(job));
        let counted = files.shared.work.count();
        std::thread::Builder::new()
            .name("index".to_owned())
            .spawn(move || {
                let result = catch_unwind(AssertUnwindSafe(|| job.index_now(&files)));
                if let Some(gate) = &files.shared.hooks.index_end_gate {
                    gate.wait(&Cancel::new());
                }
                // What it holds goes first: it can be the last one to do so.
                drop((job, files, counted));
                let _ = sender.send(result.unwrap_or_else(|_| Err(internal())));
            })
    };
    if thread.is_err() {
        return Err(internal());
    }
    let mut interval = FIRST_LOOK;
    let mut seen = job.container.progress();
    let mut pace = Pace {
        told_at: Instant::now(),
    };
    loop {
        tokio::select! {
            result = &mut result => return result.unwrap_or_else(|_| Err(internal())),
            () = sleep(interval) => {}
        }
        interval = (interval * 3 / 2).min(LOOK_INTERVAL_MAX);
        let progress = job.container.progress();
        if progress == seen {
            continue;
        }
        seen = progress;
        job.tell_waiting();
        // The end is told when the thread has ended.
        if !progress.done && pace.is_due(Instant::now()) {
            job.report(files);
        }
    }
}

/// Waits for an index on behalf of a request that got no full answer.
pub(crate) struct Waiter {
    job: Arc<Job>,
    news: watch::Receiver<u64>,
    has_waited: bool,
}

impl Waiter {
    pub fn new(track: &Track) -> Self {
        Self::for_job(track.job())
    }

    pub(super) fn for_job(job: &Arc<Job>) -> Self {
        Self {
            job: Arc::clone(job),
            news: job.news.subscribe(),
            has_waited: false,
        }
    }

    /// To be called before the container is asked: news from then on end the
    /// next [`wait`](Self::wait).
    pub fn mark(&mut self) {
        self.news.mark_unchanged();
    }

    /// Returns when it is worth asking again.
    ///
    /// # Errors
    ///
    /// Why the index has ended early.
    pub async fn wait(&mut self, files: &Files) -> Result<(), Failure> {
        // Asked after `mark`: a cancel that comes later is news.
        if self.job.cancel.is_cancelled() {
            return Err(not_open(NotOpen::File));
        }
        let failure = |job: &Job| lock(&job.index).failure.clone().map_or(Ok(()), Err);
        if self.has_waited {
            // Before the index is started again, or its failure would be lost.
            failure(&self.job)?;
        }
        self.has_waited = true;
        if !self.job.container.progress().done {
            self.job.run_index(files, true);
        }
        let is_running = lock(&self.job.index).is_running;
        if !is_running && self.job.container.progress().done {
            // It has ended since the container was asked. The pause is for the
            // case that this happens again and again.
            sleep(FIRST_LOOK).await;
            return Ok(());
        }
        // The job holds the sender.
        let _ = self.news.changed().await;
        failure(&self.job)
    }

    /// Waits until the index is complete.
    ///
    /// # Errors
    ///
    /// As [`wait`](Self::wait).
    pub async fn wait_until_done(&mut self, files: &Files) -> Result<(), Failure> {
        loop {
            self.mark();
            if self.job.container.progress().done {
                return Ok(());
            }
            self.wait(files).await?;
        }
    }
}

#[cfg(test)]
mod tests {
    use bigjson_core::record::RecordNumber;
    use bigjson_core::span::Span;

    use bigjson_text::Text;

    use super::*;

    /// Its five answers about chunks differ from those of a container that has
    /// none.
    struct Chunked;

    fn record(start: u64) -> Record {
        Record {
            start,
            number: RecordNumber::Unknown,
            key: None,
            text_start: start,
            text_end: None,
        }
    }

    impl Container for Chunked {
        fn kind(&self) -> ContainerKind {
            ContainerKind::List
        }

        fn bytes(&self) -> Arc<dyn ReadAt> {
            Arc::new(Vec::new())
        }

        fn extent(&self) -> Extent {
            Extent {
                span: Span::new(0, 0),
                end_known: true,
            }
        }

        fn progress(&self) -> Progress {
            Progress {
                bytes: 0,
                records: 0,
                done: true,
                reach: 0,
            }
        }

        fn syntax_error(&self) -> Option<SyntaxError> {
            None
        }

        fn focus(&self, _offset: u64) {}

        fn index(&self, _cancel: &Cancel) -> Result<(), Error> {
            Ok(())
        }

        fn records(&self, _query: &Query, _cancel: &Cancel) -> Result<Found, Error> {
            Err(Error::Changed)
        }

        fn chunks(&self) -> Chunks {
            Chunks {
                known: 7,
                complete: false,
            }
        }

        fn chunk(&self, index: u64) -> Option<Chunk> {
            Some(Chunk {
                index,
                span: Span::new(10, 20),
                first: Some(3),
            })
        }

        fn chunk_at(&self, offset: u64) -> Option<u64> {
            Some(offset / 10)
        }

        fn walk(
            &self,
            chunk: &Chunk,
            how: Walk<'_>,
            each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
        ) -> Result<u32, Error> {
            if how.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            each(Walked {
                record: record(chunk.span.start),
                position: 0,
                key: None,
                text: Some(b"1"),
            })?;
            Ok(1)
        }

        fn pick(
            &self,
            chunk: &Chunk,
            positions: &[u32],
            _cancel: &Cancel,
        ) -> Result<Vec<Record>, Error> {
            let starts = positions.iter().map(|at| chunk.span.start + u64::from(*at));
            Ok(starts.map(record).collect())
        }
    }

    /// The trait has answers of its own for a container that forgets them, so
    /// the compiler does not notice a missing one.
    #[test]
    fn a_track_forwards_the_chunks() {
        let track = Track::root(
            Weak::new(),
            FileId(1),
            Arc::new(Chunked),
            PassLinks::default(),
        );
        assert_eq!(track.chunks(), Chunked.chunks());
        assert_eq!(track.chunk(5), Chunked.chunk(5));
        assert_eq!(track.chunk_at(42), Some(4));

        let chunk = track.chunk(5).expect("it is there");
        let (cancel, alone) = (Cancel::new(), Mutex::new(()));
        let how = Walk {
            cancel: &cancel,
            alone: &alone,
            long: &bigjson_core::container::LongRecords::default(),
        };
        let mut walked = Vec::new();
        let count = track.walk(&chunk, how, &mut |found| {
            walked.push((found.record.start, found.text == Some(b"1")));
            Ok(())
        });
        assert_eq!(count.expect("it reads"), 1);
        assert_eq!(walked, [(10, true)]);
        cancel.cancel();
        let stopped = track.walk(&chunk, how, &mut |_| Ok(()));
        assert!(matches!(stopped, Err(Error::Cancelled)));

        let picked = track.pick(&chunk, &[1, 4], &Cancel::new());
        assert_eq!(picked.expect("it reads"), [record(11), record(14)]);
    }

    #[test]
    fn a_progress_event_tells_the_size() {
        let track = Track::root(
            Weak::new(),
            FileId(1),
            Arc::new(Chunked),
            PassLinks::default(),
        );
        let progress = Progress {
            bytes: 5,
            records: 2,
            done: false,
            reach: 25,
        };
        let event = |end_known| {
            let span = Span::new(20, 50);
            track
                .job()
                .progress_event(Extent { span, end_known }, progress)
        };
        assert_eq!((event(true).size, event(true).bytes), (Some(30), 5));
        assert_eq!(event(false).size, None);
    }

    #[test]
    fn progress_is_not_too_frequent() {
        let begun = Instant::now();
        let mut pace = Pace { told_at: begun };
        // An index that is asked every other millisecond, for ten seconds.
        let asked = (1..=5_000).map(|step| begun + Duration::from_millis(2 * step));
        let told: Vec<Instant> = asked.filter(|now| pace.is_due(*now)).collect();
        for (at, first) in told.iter().enumerate() {
            let in_a_second = told[at..].iter();
            let count = in_a_second
                .take_while(|time| time.duration_since(*first) < Duration::from_secs(1))
                .count();
            assert!(count <= PROGRESS_EVENTS_PER_SECOND as usize, "{count}");
        }
        // And they do not stop.
        assert!(told.len() >= 50, "{}", told.len());
    }

    const PATIENCE: Duration = Duration::from_secs(20);

    /// The open files of nobody but this test, with one file in them.
    fn files() -> (Files, Arc<File>, tempfile::TempDir) {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.jsonl");
        std::fs::write(&path, "1\n").expect("it is written");
        let folders = crate::folders::Folders::under(&folder.path().join("data"), folder.path());
        let access = crate::browse::Access::new(&folders);
        let hooks = crate::server::testing::Hooks {
            no_watcher: true,
            ..Default::default()
        };
        let work = crate::server::work::Work::new();
        let files = Files::new(folders, access, false, work, hooks);
        let file = files.open(&path, None).expect("it opens");
        (files, file, folder)
    }

    /// Is further each time that it is asked. Its first index can fail; one that
    /// does not is done after so many questions.
    struct Slow {
        fails: std::sync::atomic::AtomicBool,
        asked: AtomicU64,
        questions: u64,
    }

    impl Slow {
        fn new(fails: bool, questions: u64) -> Self {
            Self {
                fails: fails.into(),
                asked: AtomicU64::new(0),
                questions,
            }
        }
    }

    impl Container for Slow {
        fn progress(&self) -> Progress {
            let asked = self.asked.fetch_add(1, Ordering::SeqCst);
            Progress {
                bytes: asked,
                records: asked,
                done: asked >= self.questions && !self.fails.load(Ordering::SeqCst),
                reach: 0,
            }
        }

        fn index(&self, cancel: &Cancel) -> Result<(), Error> {
            if self.fails.swap(false, Ordering::SeqCst) {
                self.asked.store(0, Ordering::SeqCst);
                return Err(Error::Read(std::io::ErrorKind::TimedOut.into()));
            }
            while self.asked.load(Ordering::SeqCst) < self.questions && !cancel.is_cancelled() {
                std::thread::sleep(Duration::from_millis(1));
            }
            Ok(())
        }

        fn kind(&self) -> ContainerKind {
            ContainerKind::List
        }

        fn bytes(&self) -> Arc<dyn ReadAt> {
            Arc::new(Vec::new())
        }

        fn extent(&self) -> Extent {
            Chunked.extent()
        }

        fn syntax_error(&self) -> Option<SyntaxError> {
            None
        }

        fn focus(&self, _offset: u64) {}

        fn records(&self, _query: &Query, _cancel: &Cancel) -> Result<Found, Error> {
            Err(Error::Changed)
        }

        fn chunks(&self) -> Chunks {
            Chunked.chunks()
        }

        fn chunk(&self, index: u64) -> Option<Chunk> {
            Chunked.chunk(index)
        }

        fn chunk_at(&self, offset: u64) -> Option<u64> {
            Chunked.chunk_at(offset)
        }

        fn walk(
            &self,
            chunk: &Chunk,
            how: Walk<'_>,
            each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
        ) -> Result<u32, Error> {
            Chunked.walk(chunk, how, each)
        }

        fn pick(
            &self,
            chunk: &Chunk,
            positions: &[u32],
            cancel: &Cancel,
        ) -> Result<Vec<Record>, Error> {
            Chunked.pick(chunk, positions, cancel)
        }
    }

    /// The events are counted against the time that has passed, so a slow machine
    /// only makes them fewer.
    #[test]
    fn a_running_index_keeps_the_pace() {
        let runtime = crate::server::testing::runtime().expect("a runtime");
        runtime.block_on(async {
            let (files, file, _folder) = files();
            let tab = files.hub().add_tab().expect("it runs");
            tab.is_greeted.store(true, Ordering::Release);
            // Another id, so that the events of the file itself are not counted.
            let slow = Arc::new(Slow::new(false, 80));
            let track = Track::root(
                Arc::downgrade(&file),
                FileId(77),
                slow,
                PassLinks::default(),
            );
            let begun = Instant::now();
            track.job().start_index(&files);
            let mut events = 0;
            loop {
                let text = tokio::time::timeout(PATIENCE, tab.next()).await;
                let text = text.expect("no event came").expect("the tab is open");
                let event: serde_json::Value = serde_json::from_str(&text).expect("JSON");
                if event["ev"] != "index.progress" || event["file"] != 77 {
                    continue;
                }
                if event["done"] == true {
                    break;
                }
                events += 1;
            }
            let most = begun.elapsed().as_millis() / EVENT_INTERVAL.as_millis();
            assert!(events >= 1, "it is silent");
            assert!(events <= most, "{events} events, and {most} are allowed");
            files.stop();
        });
    }

    #[test]
    fn an_index_that_is_started_again_forgets_its_failure() {
        let runtime = crate::server::testing::runtime().expect("a runtime");
        runtime.block_on(async {
            let (files, file, _folder) = files();
            let slow = Arc::new(Slow::new(true, 40));
            let track = Track::root(
                Arc::downgrade(&file),
                FileId(77),
                slow,
                PassLinks::default(),
            );
            let wait = || async {
                let mut waiter = Waiter::new(&track);
                let result = waiter.wait_until_done(&files);
                let result = tokio::time::timeout(PATIENCE, result).await;
                result.expect("the index does not end")
            };
            let failure = wait().await.expect_err("the first index fails");
            assert_eq!(failure.code(), ErrorCode::ReadFailed);
            // The second one is told of news before its end.
            assert_eq!(wait().await, Ok(()));
            files.stop();
        });
    }

    /// A tab whose `hello` comes between the failure and the news of it gets the
    /// news with the others, and not twice.
    #[test]
    fn a_failure_is_missed_only_when_it_was_told() {
        let runtime = crate::server::testing::runtime().expect("a runtime");
        runtime.block_on(async {
            let (files, file, _folder) = files();
            let track = Track::root(
                Arc::downgrade(&file),
                FileId(77),
                Arc::new(Chunked),
                PassLinks::default(),
            );
            let job = track.job();
            let failure =
                Failure::said(ErrorCode::ReadFailed, Text::data("The file cannot be read"));
            lock(&job.index).failure = Some(failure.clone());
            assert!(job.missed_failure().is_none());
            job.report_failure(&files, &failure);
            assert!(job.missed_failure().is_some());
            // The news of a failure that an index has forgotten meanwhile.
            lock(&job.index).failure = None;
            job.report_failure(&files, &failure);
            assert!(job.missed_failure().is_none());
            // The file was closed before the news of its failure.
            lock(&job.index).failure = Some(failure.clone());
            job.cancel();
            job.report_failure(&files, &failure);
            assert!(job.missed_failure().is_none());
            files.stop();
        });
    }

    /// It has not ended a pass that was opened after it.
    #[test]
    fn an_old_failure_is_no_reason() {
        let track = Track::root(
            Weak::new(),
            FileId(1),
            Arc::new(Chunked),
            PassLinks::default(),
        );
        let fail = || {
            let mut run = lock(&track.job.index);
            run.last_failure = Some(Failure::said(
                ErrorCode::ReadFailed,
                Text::data("The disk is gone"),
            ));
            run.failures += 1;
        };
        let code = |before| track.failure_of_pass(Error::Changed, before).code();
        let before = track.index_failures();
        assert_eq!(code(before), ErrorCode::Changed);
        fail();
        assert_eq!(code(before), ErrorCode::ReadFailed);
        assert_eq!(code(track.index_failures()), ErrorCode::Changed);
        let fault = track.failure_of_pass(Error::Fault, before);
        assert_eq!(fault.code(), ErrorCode::Internal);
    }
}
