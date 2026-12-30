//! The passes of the program and the threads that work for them.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use tokio::sync::Notify;

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::STACK_BYTES;
use bigjson_core::container::{Chunk, Container, Walk};
use bigjson_core::error::Error;
use bigjson_core::limits::PASS_SPARE_CORES;
use bigjson_core::overlay::changes::{Overlay, Place};
use bigjson_core::overlay::{Differs, Laid, untouched};
use bigjson_core::pass::{Filtered, News, Passes, Question, RecordTest};

use super::pending::PendingNow;
use super::{File, Files, Shared, Track, lock};
use crate::failure::Failure;
use crate::server::testing::{Hooks, PassGate};
use crate::server::work::{Work, internal};
use crate::session::filter::follow::{OnRoute, Routes};

/// All passes, for all files and tabs. Dropped, or stopped, it ends its threads.
pub(crate) struct PassThreads {
    passes: Arc<Passes>,
    /// How many threads there are. They come with the first filter.
    started: Mutex<usize>,
    /// Counts the threads, so that the end of the server waits for them.
    work: Work,
    /// Whoever holds a pass has a clone.
    in_use: Arc<()>,
    laid: LaidByTrack,
    routes: Routes,
}

/// A container for those who look at its changes. Unlike [`File::place`] it does not hold the
/// [`Track`].
fn place_of(track: &Arc<Track>) -> Place {
    Place {
        container: track.job().shared_container(),
        ..File::place(track)
    }
}

/// By which a container is known here, as long as it is there.
fn address(track: &Arc<Track>) -> usize {
    let container = track.job().shared_container();
    Arc::as_ptr(&container).cast::<()>().addr()
}

/// The records of a container at one moment. All that belongs to one answer is made of one of
/// these, and names its `rev`.
#[derive(Clone)]
pub(crate) struct Moment {
    /// The pending changes over the container.
    pub laid: Arc<dyn Laid>,
    pub rev: u64,
    /// Those of the whole file. `None`: the file as it is on the disk.
    pub overlay: Option<Arc<Overlay>>,
}

impl Moment {
    /// Without any change.
    pub fn of_file(rev: u64) -> Self {
        Self {
            laid: untouched(),
            rev,
            overlay: None,
        }
    }
}

/// What differs between two moments of a container. It is worked out when the pass of a view
/// needs it: after a large step that takes a while, and most views find a pass for the new
/// moment that another one has got.
pub(crate) struct Between(Mutex<Found>);

enum Found {
    NotYet {
        before: Arc<Overlay>,
        now: Arc<Overlay>,
        place: Place,
    },
    This(Arc<dyn Differs>),
}

impl Between {
    /// To be called when a pass has taken it: that can keep it for as long as a chunk is not
    /// tested, which is for ever when nobody counts any more. So the two moments must not stay
    /// with it. Reads nothing.
    pub(crate) fn let_go_of_moments(&self) {
        let _ = self.found();
    }

    fn found(&self) -> Arc<dyn Differs> {
        let mut found = lock(&self.0);
        let differs = match &*found {
            Found::This(differs) => return Arc::clone(differs),
            Found::NotYet { before, now, place } => now.differs_from(before, place),
        };
        let moments = std::mem::replace(&mut *found, Found::This(Arc::clone(&differs)));
        drop(found);
        // They can hold much.
        drop(moments);
        differs
    }
}

impl Differs for Between {
    fn in_chunk(&self, chunk: &Chunk, cancel: &Cancel) -> Result<Option<Arc<Vec<u64>>>, Error> {
        self.found().in_chunk(chunk, cancel)
    }
}

/// See [`Differs`]: for a container of a file, between two moments.
pub(crate) fn between(
    track: &Arc<Track>,
    before: &Arc<Overlay>,
    now: &Arc<Overlay>,
) -> Arc<Between> {
    Arc::new(Between(Mutex::new(Found::NotYet {
        before: Arc::clone(before),
        now: Arc::clone(now),
        place: place_of(track),
    })))
}

/// The changes over each container at the last `rev` that somebody has asked for, as long as
/// they are in use. A [`Laid`] lists the new records, and hundreds of views can show one
/// container.
///
/// A container is known by its address: a [`Laid`] holds it, so as long as there is one, no
/// other container can have that address. It does not hold the [`Track`]: the passes keep it
/// with a result, and learn from the end of the track that the container is closed.
#[derive(Default)]
struct LaidByTrack(Mutex<HashMap<usize, AtRev>>);

/// The `rev`, and the changes then.
type AtRev = (u64, Weak<dyn Laid>);

impl LaidByTrack {
    fn get(&self, track: &Arc<Track>, now: &PendingNow) -> Arc<dyn Laid> {
        let place = place_of(track);
        let key = address(track);
        let mut all = lock(&self.0);
        if let Some((rev, laid)) = all.get(&key)
            && *rev == now.rev
            && let Some(laid) = laid.upgrade()
        {
            return laid;
        }
        // It reads nothing.
        let laid = now.overlay.over(&place);
        all.retain(|_, (_, laid)| laid.strong_count() > 0);
        all.insert(key, (now.rev, Arc::downgrade(&laid)));
        laid
    }
}

/// Counts a view, a window or an export that holds a pass, as long as it lives.
#[derive(Clone)]
pub(crate) struct InUse {
    _count: Arc<()>,
}

impl PassThreads {
    pub fn new(work: Work) -> Self {
        Self {
            passes: Passes::new(),
            started: Mutex::new(0),
            work,
            in_use: Arc::default(),
            laid: LaidByTrack::default(),
            routes: Routes::default(),
        }
    }

    /// For a view that opens a filter on a container, at this moment.
    pub fn route(&self, track: &Arc<Track>, name: &str, moment: &Moment) -> OnRoute {
        self.routes.begin(address(track), name, moment)
    }

    /// Goes on from what another view with the same filter has counted, at the moment to which
    /// that one has got: see [`Passes::go_on_over`]. `before` is one more moment to look at.
    ///
    /// # Errors
    ///
    /// `internal` when the system gives no thread.
    pub fn go_on(
        &self,
        track: &Arc<Track>,
        name: &str,
        test: &Arc<dyn RecordTest>,
        before: Option<Moment>,
        news: &News,
    ) -> Result<Option<(Filtered, Moment)>, Failure> {
        self.start()?;
        let container = as_container(track);
        let at = |moment: &Moment| {
            let question = Question {
                name,
                test: Arc::clone(test),
                laid: Arc::clone(&moment.laid),
                rev: moment.rev,
                focus: track.extent().span.start,
            };
            let pass = self
                .passes
                .go_on_over(&container, question, Arc::clone(news))?;
            Some((pass, moment.clone()))
        };
        let of_others = self.routes.first_of(address(track), name, at);
        Ok(of_others.or_else(|| before.as_ref().and_then(at)))
    }

    /// [`open_at`](Self::open_at) for the records as they are in the file on the disk.
    ///
    /// # Errors
    ///
    /// Those of [`open_at`](Self::open_at).
    pub fn open(
        &self,
        track: &Arc<Track>,
        name: &str,
        test: Arc<dyn RecordTest>,
        rev: u64,
        news: News,
    ) -> Result<Filtered, Failure> {
        self.open_at(track, name, test, &Moment::of_file(rev), news)
    }

    /// See [`Passes::open_over`]. `focus` starts at the beginning of the container:
    /// the page says soon where it looks.
    ///
    /// The index of the container has to run beside the pass. So the caller
    /// starts it **after** this: if it fails then, it ends this pass, too.
    ///
    /// # Errors
    ///
    /// `internal` when the system gives no thread.
    pub fn open_at(
        &self,
        track: &Arc<Track>,
        name: &str,
        test: Arc<dyn RecordTest>,
        moment: &Moment,
        news: News,
    ) -> Result<Filtered, Failure> {
        self.start()?;
        let question = Question {
            name,
            test,
            laid: Arc::clone(&moment.laid),
            rev: moment.rev,
            focus: track.extent().span.start,
        };
        Ok(self.passes.open_over(&as_container(track), question, news))
    }

    /// Starts the threads that are missing.
    fn start(&self) -> Result<(), Failure> {
        let mut started = lock(&self.started);
        while *started < threads() {
            let (passes, counted) = (Arc::clone(&self.passes), self.work.count());
            let thread = std::thread::Builder::new()
                .name("pass".to_owned())
                .stack_size(STACK_BYTES)
                .spawn(move || {
                    let _counted = counted;
                    passes.work();
                });
            if let Err(error) = thread {
                tracing::warn!("A thread for filters is missing: {error}");
                // With fewer of them it only takes longer.
                return if *started > 0 {
                    Ok(())
                } else {
                    Err(internal())
                };
            }
            *started += 1;
        }
        Ok(())
    }

    /// See [`Passes::walk`]: what the profile holds, so that it shares the room of the
    /// filters.
    pub fn walk<'a>(&'a self, cancel: &'a Cancel) -> Walk<'a> {
        self.passes.walk(cancel)
    }

    /// To be called after the lines of a file have grown.
    pub fn grown(&self, track: &Arc<Track>) {
        self.passes.grown(&as_container(track));
    }

    /// Ends the passes of a container with [`Error::Changed`].
    pub fn forget(&self, track: &Arc<Track>) {
        self.passes.forget(&as_container(track));
    }

    /// Drops the results of containers that are closed. Nothing else tells the
    /// passes that one is.
    fn tidy(&self) {
        self.passes.kept_bytes();
    }

    /// Ends the threads, soon and for good.
    pub fn stop(&self) {
        self.passes.stop();
    }

    pub fn hold(&self) -> InUse {
        InUse {
            _count: Arc::clone(&self.in_use),
        }
    }

    pub fn in_use(&self) -> usize {
        Arc::strong_count(&self.in_use) - 1
    }
}

impl Drop for PassThreads {
    fn drop(&mut self) {
        self.stop();
    }
}

fn as_container(track: &Arc<Track>) -> Arc<dyn Container> {
    Arc::<Track>::clone(track)
}

impl Track {
    /// The file that it belongs to. `None` when that is gone.
    pub(crate) fn owner(&self) -> Option<Arc<File>> {
        self.job().owner().upgrade()
    }
}

impl File {
    /// `None` when all files are gone.
    pub(crate) fn files(&self) -> Option<Files> {
        self.files.upgrade().map(|shared| Files { shared })
    }
}

impl Files {
    /// The newest state of a file that the tabs know. Taken under the hub: a step is told in
    /// the same turn in which it is made, so nobody can answer with a `rev` before that.
    pub(crate) fn state_of(&self, file: &File) -> PendingNow {
        let _hub = self.hub();
        file.pending_now()
    }

    /// The records of a container at a state of its file.
    pub(crate) fn moment_at(&self, track: &Arc<Track>, now: &PendingNow) -> Moment {
        Moment {
            laid: self.passes().laid.get(track, now),
            rev: now.rev,
            overlay: Some(Arc::clone(&now.overlay)),
        }
    }

    /// The records of a container as they look now. For whoever has no filter.
    pub(crate) fn moment(&self, file: &File, track: &Arc<Track>) -> Moment {
        self.moment_at(track, &self.state_of(file))
    }

    /// For what was taken out by [`Hub::replace_saved`](super::Hub::replace_saved), in the
    /// place of [`let_go_of_file`](Self::let_go_of_file): whoever still reads the old state,
    /// as an export does, keeps its passes.
    pub(crate) fn let_go_of_saved(&self, gone: super::hub::Gone) {
        let file = Arc::clone(&gone.file);
        file.end_indexes();
        drop(gone);
        // They describe the old bytes.
        file.drop_ended_indexes();
    }
}

/// All cores but [`PASS_SPARE_CORES`], and at least one.
pub(crate) fn threads() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    cores.saturating_sub(PASS_SPARE_CORES).max(1)
}

/// What a container has to do with the passes that are open on it.
#[derive(Clone, Default)]
pub(super) struct PassLinks {
    /// Told when a container is closed: the results of its passes are of no use
    /// then. It is closed on any thread, also on one in the middle of a question to
    /// the passes, so only a note is left here.
    closed: Arc<Notify>,
    /// Where a test holds the passes, or lets one fail. The program has none.
    gate: Option<PassGate>,
    fault: Arc<AtomicBool>,
}

/// Drops the results of closed containers, until the files are gone.
pub(super) async fn tidy(files: Weak<Shared>, links: PassLinks) {
    loop {
        links.closed.notified().await;
        let Some(shared) = files.upgrade() else {
            return;
        };
        shared.passes.tidy();
    }
}

impl PassLinks {
    pub fn new(hooks: &Hooks) -> Self {
        Self {
            closed: Arc::default(),
            gate: hooks.pass_gate.clone(),
            fault: Arc::new(AtomicBool::new(hooks.pass_fault)),
        }
    }

    pub fn container_is_closed(&self) {
        self.closed.notify_one();
    }

    /// Before a pass reads a chunk.
    pub fn before_a_chunk(&self, cancel: &Cancel) -> Result<(), Error> {
        if let Some(gate) = &self.gate
            && !gate.wait(cancel)
        {
            return Err(Error::Cancelled);
        }
        let is_fault = self.fault.swap(false, Ordering::AcqRel);
        assert!(!is_fault, "this is a part of the test");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use bigjson_core::jsonl::Lines;
    use bigjson_core::pass::{Candidate, Verdict};
    use bigjson_core::truth::Truth;

    use super::*;
    use crate::browse::Access;
    use crate::files::Files;
    use crate::folders::Folders;
    use crate::protocol::FileId;
    use crate::server::testing::runtime;
    use crate::server::use_the_stack;

    const PATIENCE: Duration = Duration::from_secs(20);

    /// Needs much of the stack for each record.
    struct Deep;

    impl RecordTest for Deep {
        fn test(&self, _record: &Candidate<'_>, _cancel: &Cancel) -> Result<Verdict, Error> {
            assert!(use_the_stack(None) >= STACK_BYTES / 4 * 3);
            assert_eq!(std::thread::current().name(), Some("pass"));
            Ok(Verdict {
                truth: Truth::True,
                valid: None,
            })
        }

        fn needs_number(&self) -> bool {
            false
        }
    }

    fn track() -> Arc<Track> {
        let lines = Lines::new(Arc::new(b"1\n2\n".to_vec()), 0, None);
        Track::root(
            Weak::new(),
            FileId(1),
            Arc::new(lines),
            PassLinks::default(),
        )
    }

    fn open(threads: &PassThreads, track: &Arc<Track>) -> Filtered {
        let news: News = Arc::new(|| ());
        let opened = threads.open(track, "deep", Arc::new(Deep), 0, news);
        opened.expect("there are threads")
    }

    #[test]
    fn a_thread_of_a_pass_has_the_stack_of_conditions() {
        let (threads, track) = (PassThreads::new(Work::new()), track());
        let filtered = open(&threads, &track);
        let until = Instant::now() + PATIENCE;
        while !filtered.count().done {
            assert!(filtered.failure().is_none(), "the pass has failed");
            assert!(Instant::now() < until, "the pass does not end");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(filtered.count().matched, 2);
    }

    #[test]
    fn the_threads_come_with_the_first_filter() {
        let runtime = runtime().expect("a runtime");
        runtime.block_on(async {
            let work = Work::new();
            let (pass_threads, track) = (PassThreads::new(work.clone()), track());
            assert_eq!(work.busy(), 0);
            let first = open(&pass_threads, &track);
            assert_eq!(work.busy(), threads());
            let second = open(&pass_threads, &track);
            assert_eq!(work.busy(), threads());
            drop((first, second));
            pass_threads.stop();
            work.idle(PATIENCE).await;
            assert_eq!(work.busy(), 0);
            // One that comes too late finds nobody who works, and nothing hangs.
            drop(open(&pass_threads, &track));
            assert_eq!(work.busy(), 0);
        });
    }

    /// The end of the server waits for them, and somebody can still hold the
    /// files then.
    #[test]
    fn the_threads_end_with_the_files() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.jsonl");
        std::fs::write(&path, "1\n").expect("it is written");
        let runtime = runtime().expect("a runtime");
        runtime.block_on(async {
            let folders = Folders::under(&folder.path().join("data"), folder.path());
            let access = Access::new(&folders);
            let hooks = Hooks {
                no_watcher: true,
                ..Hooks::default()
            };
            let work = Work::new();
            let files = Files::new(folders, access, false, work.clone(), hooks);
            let file = files.open(&path, None).expect("it opens");
            let filtered = open(files.passes(), &file.root);
            assert!(work.busy() >= threads());
            files.stop();
            work.idle(PATIENCE).await;
            assert_eq!(work.busy(), 0);
            drop((filtered, file, files));
        });
    }
}
