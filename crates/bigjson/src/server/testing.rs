//! What tests of the server can change. The program never uses it.

use std::collections::VecDeque;
use std::io::{ErrorKind, PipeReader};
use std::net::IpAddr;
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::Container;
use bigjson_core::error::Error;
use bigjson_core::profile::Profile;
use bigjson_core::save::SaveWatch;
use tokio::sync::watch;

use super::Running;
pub use super::program::runtime;
pub use super::show::{Shows, Start, StartProgram, System};
pub use super::start_with;
use crate::protocol::FileId;
pub use crate::session::tab::Load;

/// Called with the name of each request, before its work starts.
pub type BeforeRequest = dyn Fn(&str) + Send + Sync;

/// Called while a step is prepared, with what stops it.
pub type Prepare = dyn Fn(&Cancel) + Send + Sync;

/// Stands in for `bigjson_core::profile::profile`.
pub type MakeProfile = dyn Fn(&dyn Container, &Cancel) -> Result<Profile, Error> + Send + Sync;

/// Stands in for standard input. Clones share it.
#[derive(Clone)]
pub struct PipedInput(Arc<Mutex<Option<PipeReader>>>);

impl PipedInput {
    #[must_use]
    pub fn new(read: PipeReader) -> Self {
        Self(Arc::new(Mutex::new(Some(read))))
    }

    pub(crate) fn take(&self) -> Option<PipeReader> {
        let mut read = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        read.take()
    }
}

/// The default changes nothing.
#[derive(Clone, Default)]
pub struct Hooks {
    /// No index starts to read before this gate is open.
    pub index_gate: Option<Gate>,
    /// Every index ends with this error of the system.
    pub index_failure: Option<ErrorKind>,
    /// No request about folders looks at the disk before this gate is open: a
    /// drive that hangs.
    pub folder_gate: Option<Gate>,
    /// No file that is being opened is read before this gate is open.
    pub open_gate: Option<Gate>,
    /// No pass reads a chunk before this gate lets it through.
    pub pass_gate: Option<PassGate>,
    /// The next chunk that a pass reads panics. Those after it do not.
    pub pass_fault: bool,
    /// No view that is closed gives its pass back before this gate is open.
    pub end_gate: Option<Gate>,
    /// The list of files is not told after a close before this gate is open.
    pub list_gate: Option<Gate>,
    /// An export waits here after its last record, and cannot be stopped there: as
    /// when a slow disk takes its last bytes.
    pub flush_gate: Option<Gate>,
    /// A download that is written waits here before it is offered.
    pub offer_gate: Option<Gate>,
    /// No preview reads a record before this gate lets it through, and nothing stops it
    /// there: a drive that hangs.
    pub preview_gate: Option<PassGate>,
    /// Counts the records that previews have begun to work on.
    pub previewed: Option<Arc<AtomicUsize>>,
    /// Counts the requests about a record that have begun to wait for the index of its list.
    pub index_waits: Option<Arc<AtomicUsize>>,
    /// Changes on disk are noticed only when the page gets the focus.
    pub no_watcher: bool,
    /// The system tells of a write only when the writer closes the file, as macOS does. The
    /// watcher does what it does there.
    pub late_notices: bool,
    /// A panic in it is a panic in the work of the request.
    pub before_request: Option<Arc<BeforeRequest>>,
    pub profile: Option<Arc<MakeProfile>>,
    /// How long an upload may send nothing.
    pub upload_pause_max: Option<Duration>,
    /// How long the browser may take nothing of a download.
    pub download_pause_max: Option<Duration>,
    /// Decides when the open session is written, and when the time of a preview is over.
    pub clock: Option<Clock>,
    /// The system gives no more handles for files than these.
    pub handles: Option<Handles>,
    /// The state of the session was written, and what it does not name any more is not
    /// deleted before this gate is open.
    pub written_gate: Option<Gate>,
    /// The state of the session is not written before this gate is open: a disk that
    /// hangs.
    pub disk_gate: Option<Gate>,
    /// No list is looked for by its names before this gate is open.
    pub find_gate: Option<Gate>,
    /// No copy is copied into a session before this gate is open.
    pub copy_gate: Option<Gate>,
    /// No thread that has indexed ends before this gate is open: a disk that hangs.
    pub index_end_gate: Option<Gate>,
    /// Standard input is open, and nothing more is read of it before this gate is open.
    pub piped_gate: Option<Gate>,
    /// What `--from-pipe` reads in the place of standard input. It is taken once.
    pub piped_input: Option<PipedInput>,
    /// Called when a thread has taken a file of a session, before it opens it, with
    /// whether the user has looked at the file.
    pub before_opening: Option<Arc<dyn Fn(bool) + Send + Sync>>,
    /// How long a session that was let go may still be held here.
    pub let_go_max: Option<Duration>,
    /// How long lists are looked for.
    pub find_time_max: Option<Duration>,
    /// How long the end waits for the session to be written.
    pub session_end_max: Option<Duration>,
    /// bigjson ends between the writing of a session and the deleting of what it does
    /// not name any more: nothing is deleted.
    pub no_deleting: bool,
    /// The fields of a container of this size or more can be indexed.
    pub field_index_min: Option<u64>,
    /// So many bytes all indexes on fields may take together.
    pub field_indexes_max: Option<u64>,
    /// A step of changes has the lock of its file, and nobody can stop it before this gate is
    /// open.
    pub step_gate: Option<Gate>,
    /// Called while a step is prepared, with what stops it.
    pub prepare: Option<Arc<Prepare>>,
    /// The changes of a list are known, and nobody looks which of them rest before this gate is
    /// open.
    pub rests_gate: Option<Gate>,
    /// So many bytes the pending changes of all files may take together.
    pub pending_max: Option<u64>,
    /// Sees each step of a save.
    pub save_watch: Option<Arc<dyn SaveWatch>>,
    /// Whether somebody has tried Save on this system. The program knows it by itself.
    pub save_is_tried: Option<bool>,
    /// Called whenever a saved file is about to take the place of the old one here, and when it
    /// has done so, with whether it has. Also when the old one was closed instead.
    pub swap: Option<Arc<dyn Fn(bool) + Send + Sync>>,
    /// So many of the next looks at a file that was just saved fail.
    pub saved_faults: Option<Arc<AtomicUsize>>,
    /// Nobody looks at the old file of a save again before this gate is open: a disk that hangs.
    pub late_gate: Option<Gate>,
    /// So long the end of a file waits for that look. The program has its own limit.
    pub late_wait: Option<Duration>,
    /// So many threads make the outputs of an export, whatever the machine has.
    pub export_threads: Option<NonZeroUsize>,
    /// Every page counts as one that comes from this address.
    pub comes_from: Option<IpAddr>,
    /// How a file is shown in its folder. Without it a test would open a window.
    pub shows: Option<Shows>,
    /// How long a request to show a file waits for the one before it.
    pub show_wait_max: Option<Duration>,
}

/// How long changes on disk are collected before a file is looked at.
pub const COLLECT_TIME: Duration = crate::files::COLLECT_TIME;

/// What all tabs together cost at this moment.
#[must_use]
pub fn load(server: &Running) -> Load {
    let files = &server.app.files;
    let load = files.hub().load();
    Load {
        passes: files.passes().in_use(),
        ..load
    }
}

/// For the tests of the requests, which are in this crate.
#[cfg(test)]
pub(crate) fn app(server: &Running) -> Arc<super::App> {
    Arc::clone(&server.app)
}

/// How often the state of the open session was written, or was tried to, and what it does
/// not name was deleted. 0 without a session.
#[must_use]
pub fn session_writes(server: &Running) -> u64 {
    let session = server.app.files.current();
    session.map_or(0, |session| session.writes())
}

/// What all indexes on fields take. `None` as long as nobody has asked for any.
#[must_use]
pub fn field_room(server: &Running) -> Option<u64> {
    server.app.files.fields().used()
}

/// The chunks that count of the index on a field of a whole file.
#[must_use]
pub fn indexed_chunks(server: &Running, file: u64, field: &str) -> Option<u64> {
    crate::files::indexes::indexed_chunks(&server.app.files, FileId(file), field)
}

/// How much memory a filter is thought to need when so many threads test records.
#[must_use]
pub fn guessed_filter_bytes(text: &str, threads: usize) -> u64 {
    crate::files::guess::filter_bytes(text, threads)
}

/// Offers these bytes as a download, as an export will do, and gives the id. The
/// usual lifetime when `lifetime` is `None`.
#[must_use]
pub fn offer_download(
    server: &Running,
    bytes: &[u8],
    name: &str,
    lifetime: Option<Duration>,
) -> String {
    let downloads = &server.app.downloads;
    let file = downloads.place().expect("a path");
    std::fs::write(&file, bytes).expect("the file is written");
    let id = match lifetime {
        Some(lifetime) => downloads.offer_for(file, name.to_owned(), lifetime),
        None => downloads.offer(file, name.to_owned()),
    };
    id.expect("the file is offered")
}

/// How many downloads are being sent.
#[must_use]
pub fn running_downloads(server: &Running) -> usize {
    server.app.downloads.running()
}

/// How many `profile.get` wait for the first profile of an open file.
#[must_use]
pub fn waiting_for_profiles(server: &Running) -> usize {
    server.app.files.hub().waiting_for_profiles()
}

/// How often the list of open files was told to the pages, whether or not there
/// was one.
#[must_use]
pub fn lists_told(server: &Running) -> u64 {
    server.app.files.hub().lists_told()
}

/// How many lists inside of the open files somebody holds beside the files themselves.
#[must_use]
pub fn lists_in_use(server: &Running) -> usize {
    let files = server.app.files.hub().files().to_vec();
    files.iter().map(|file| file.lists_in_use()).sum()
}

/// How many lists inside of the open files a thread still works on, such as that of an index
/// that has just ended.
#[must_use]
pub fn lists_at_work(server: &Running) -> usize {
    let files = server.app.files.hub().files().to_vec();
    files.iter().map(|file| file.lists_at_work()).sum()
}

/// How many threads look at records for previews.
#[must_use]
pub fn running_previews(server: &Running) -> usize {
    server.app.work.previewing()
}

/// How many previews have a place, those that wait for their turn in the tab included. Each has
/// taken the state that it is about.
#[must_use]
pub fn placed_previews(server: &Running) -> usize {
    server.app.work.placed_previews()
}

/// How many previews were asked for and have not ended, in all tabs. The time of each has
/// begun.
#[must_use]
pub fn asked_previews(server: &Running) -> usize {
    server.app.work.asked_previews()
}

/// How many exports have their query compiled, those that run included.
#[must_use]
pub fn planned_exports(server: &Running) -> usize {
    server.app.work.planned()
}

/// How many tabs are there.
#[must_use]
pub fn tabs(server: &Running) -> usize {
    server.app.files.hub().tabs()
}

/// How many requests change the session, or wait for that.
#[must_use]
pub fn switching(server: &Running) -> usize {
    server.app.work.switching()
}

/// How many files are being opened or read again.
#[must_use]
pub fn opening(server: &Running) -> usize {
    server.app.work.opening()
}

/// A clock that stands still until the test turns it.
#[derive(Clone, Debug)]
pub struct Clock(Arc<(watch::Sender<Duration>, AtomicUsize)>);

impl Default for Clock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock {
    #[must_use]
    pub fn new() -> Self {
        Self(Arc::new((
            watch::Sender::new(Duration::ZERO),
            AtomicUsize::new(0),
        )))
    }

    pub fn advance(&self, by: Duration) {
        self.0.0.send_modify(|now| *now += by);
    }

    /// Whether something is due at a later time.
    #[must_use]
    pub fn is_awaited(&self) -> bool {
        self.0.1.load(Ordering::SeqCst) > 0
    }

    /// How far it was turned.
    #[must_use]
    pub fn time(&self) -> Duration {
        self.now()
    }

    pub(crate) fn now(&self) -> Duration {
        *self.0.0.borrow()
    }

    /// Returns when the clock says this time or a later one.
    pub(crate) async fn until(&self, time: Duration) {
        /// Also when nobody waits for it any more.
        struct Awaited<'a>(&'a AtomicUsize);
        impl Drop for Awaited<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let mut now = self.0.0.subscribe();
        self.0.1.fetch_add(1, Ordering::SeqCst);
        let _awaited = Awaited(&self.0.1);
        // The sender is in `self`, so this waits for the time only.
        let _ = now.wait_for(|now| *now >= time).await;
    }
}

/// So many files can be open at once.
#[derive(Clone, Debug)]
pub struct Handles {
    left: Arc<Mutex<usize>>,
    /// See [`Handles::lent`].
    is_lent: bool,
}

impl Handles {
    #[must_use]
    pub fn new(count: usize) -> Self {
        Self {
            left: Arc::new(Mutex::new(count)),
            is_lent: false,
        }
    }

    /// One more than `count`, which something else has whenever a file wants it, and gives
    /// back at once.
    #[must_use]
    pub fn lent(count: usize) -> Self {
        Self {
            is_lent: true,
            ..Self::new(count)
        }
    }

    /// How many are left.
    #[must_use]
    pub fn free(&self) -> usize {
        *self.left()
    }

    pub(crate) fn are_gone(&self) -> bool {
        !self.is_lent && *self.left() == 0
    }

    /// `None` when there is no more.
    pub(crate) fn take(&self) -> Option<Handle> {
        let mut left = self.left();
        *left = left.checked_sub(1)?;
        Some(Handle(self.clone()))
    }

    fn left(&self) -> MutexGuard<'_, usize> {
        self.left.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Given back when it is dropped.
pub(crate) struct Handle(Handles);

impl Drop for Handle {
    fn drop(&mut self) {
        *self.0.left() += 1;
    }
}

/// Holds threads until it is opened.
#[derive(Clone, Default)]
pub struct Gate(Arc<(Mutex<Entrance>, Condvar)>);

#[derive(Default)]
struct Entrance {
    is_open: bool,
    waiting: usize,
}

impl Gate {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open(&self) {
        self.entrance().is_open = true;
        self.0.1.notify_all();
    }

    /// Holds the threads that come from now on.
    pub fn close(&self) {
        self.entrance().is_open = false;
    }

    /// How many threads wait at this moment.
    #[must_use]
    pub fn waiting(&self) -> usize {
        self.entrance().waiting
    }

    fn entrance(&self) -> MutexGuard<'_, Entrance> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns when the gate is open, or soon after `cancel` is set.
    pub fn wait(&self, cancel: &Cancel) {
        self.wait_unless(&|| cancel.is_cancelled());
    }

    /// Returns when the gate is open, or soon after `is_over` says so.
    pub(crate) fn wait_unless(&self, is_over: &dyn Fn() -> bool) {
        let mut entrance = self.entrance();
        entrance.waiting += 1;
        while !entrance.is_open && !is_over() {
            let waited = self.0.1.wait_timeout(entrance, Duration::from_millis(20));
            entrance = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        entrance.waiting -= 1;
    }
}

/// Holds the threads of passes, each before the chunk that it is about to read.
/// They go through in the order in which they came.
#[derive(Clone, Default)]
pub struct PassGate(Arc<(Mutex<Passage>, Condvar)>);

#[derive(Default)]
struct Passage {
    is_open: bool,
    /// Chunks that may still go through.
    left: usize,
    /// The threads that wait, by a number for each.
    waiting: VecDeque<u64>,
    last: u64,
    read: usize,
}

impl PassGate {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Lets so many more chunks through.
    pub fn let_through(&self, chunks: usize) {
        self.passage().left += chunks;
        self.0.1.notify_all();
    }

    /// Lets all chunks through, for good.
    pub fn open(&self) {
        self.passage().is_open = true;
        self.0.1.notify_all();
    }

    /// Holds the chunks that come from now on, but for those that were let through.
    pub fn close(&self) {
        self.passage().is_open = false;
    }

    /// How many chunks went through.
    #[must_use]
    pub fn read(&self) -> usize {
        self.passage().read
    }

    /// How many chunks have come to the gate, whatever has become of them.
    #[must_use]
    pub fn arrived(&self) -> u64 {
        self.passage().last
    }

    /// How many threads wait at this moment.
    #[must_use]
    pub fn waiting(&self) -> usize {
        self.passage().waiting.len()
    }

    fn passage(&self) -> MutexGuard<'_, Passage> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns whether the chunk may be read: `false` soon after `cancel` is set.
    pub(crate) fn wait(&self, cancel: &Cancel) -> bool {
        let mut passage = self.passage();
        passage.last += 1;
        let own = passage.last;
        passage.waiting.push_back(own);
        let goes_through = loop {
            // Asked first: what was stopped before the gate opened is not read.
            if cancel.is_cancelled() {
                break false;
            }
            let is_next = passage.waiting.front() == Some(&own);
            if passage.is_open || (is_next && passage.left > 0) {
                break true;
            }
            let waited = self.0.1.wait_timeout(passage, Duration::from_millis(20));
            passage = waited.unwrap_or_else(PoisonError::into_inner).0;
        };
        passage.waiting.retain(|other| *other != own);
        if goes_through {
            passage.left = passage.left.saturating_sub(1);
            passage.read += 1;
        }
        drop(passage);
        // Another one can be the next now.
        self.0.1.notify_all();
        goes_through
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    const PATIENCE: Duration = Duration::from_secs(20);

    #[test]
    fn a_gate_lets_so_many_through() {
        let gate = PassGate::new();
        let signals: Vec<Cancel> = (0..3).map(|_| Cancel::new()).collect();
        let threads: Vec<_> = signals
            .iter()
            .map(|cancel| {
                let (gate, cancel) = (gate.clone(), cancel.clone());
                std::thread::spawn(move || gate.wait(&cancel))
            })
            .collect();
        let until = |what: &str, is_so: &dyn Fn() -> bool| {
            let end = Instant::now() + PATIENCE;
            while !is_so() {
                assert!(Instant::now() < end, "{what}: not in time");
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        until("three threads", &|| gate.waiting() == 3);
        gate.let_through(1);
        until("one chunk", &|| gate.waiting() == 2);
        assert_eq!(gate.read(), 1);
        // The one that went through has left the gate, but may not have ended yet.
        until("its end", &|| {
            threads.iter().any(std::thread::JoinHandle::is_finished)
        });
        let waiting = threads.iter().position(|thread| !thread.is_finished());
        signals[waiting.expect("two wait")].cancel();
        until("a stopped chunk", &|| gate.waiting() == 1);
        assert_eq!(gate.read(), 1);
        gate.open();
        let results = threads.into_iter().map(|thread| thread.join());
        let through = results.filter(|result| *result.as_ref().expect("no panic"));
        assert_eq!((through.count(), gate.read()), (2, 2));
        // What was stopped is not read, also when the gate is open.
        let stopped = Cancel::new();
        stopped.cancel();
        assert!(!gate.wait(&stopped));
        assert_eq!(gate.read(), 2);
    }
}
