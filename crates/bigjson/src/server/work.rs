//! Runs work that blocks, away from the threads that answer.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use bigjson_core::cond::{self, Condition, STACK_BYTES};
use bigjson_text::{files, terminal};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot, watch};

use crate::failure::Failure;
use crate::files::lock;
use crate::prefs::check_length;
use crate::protocol::ErrorCode;
use crate::session::chain::Chain;

/// How long a job that asks for files by their path may take. A network drive
/// that is gone can hang for minutes.
pub(crate) const FOLDER_TIME_MAX: Duration = Duration::from_secs(10);

/// The texts of conditions and queries that are compiled at once, for all tabs together.
/// One text with a hundred large regular expressions takes seconds and up to about a
/// gigabyte, and it cannot be stopped, so there are never many at once.
const COMPILES: usize = 2;

/// The threads that read these texts. One more than [`COMPILES`]: it is left for the
/// analysis of what somebody types, who sees nothing until that has ended.
const READERS: usize = COMPILES + 1;

/// The files that are opened at once.
const OPENS: usize = 16;

/// One session is open, so it is changed by one after the other.
const SWITCHES: usize = 1;

/// The exports that run at once, downloads included. Each one reads and writes as
/// fast as the disk allows, so more would only take turns.
const EXPORTS: usize = 2;

/// The exports that have their query compiled: those that run, and as many that wait for
/// their place. A query can take 160 MiB, and a tab can ask for hundreds of exports.
const PLANS: usize = 2 * EXPORTS;

/// The saves that run at once. Each one reads and writes as fast as the disk allows, but the
/// files can lie on different disks.
const SAVES: usize = 4;

/// The previews that run at once. Each one ends about two seconds after it was asked for.
const PREVIEWS: usize = 4;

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
    /// The list of sessions, and what changes one that is not open.
    pub sessions: Arc<Semaphore>,
    /// Adding up and clearing what is kept on the disk. It holds up nothing.
    pub storage: Arc<Semaphore>,
    /// Opening another session. One after the other.
    pub switches: Arc<Semaphore>,
    pub uploads: Arc<Semaphore>,
    /// Searches for a dropped file. Each has many threads of its own.
    pub searches: Arc<Semaphore>,
    pub profiles: Arc<Semaphore>,
    /// Writing long answers. It reads nothing, so no drive holds it up.
    pub answers: Arc<Semaphore>,
    /// Indexes of containers inside a value. A file has its own thread always.
    pub inner_indexes: Arc<Semaphore>,
    /// Exports. The others wait, and can be stopped.
    pub exports: Arc<Semaphore>,
    /// Saves. The others wait, and can be stopped.
    pub saves: Arc<Semaphore>,
    /// Compiled queries of exports. Taken before the query is compiled, and given back when
    /// the export has ended.
    pub plans: Arc<Semaphore>,
    /// The first outputs of exports. They take no place of an export. Taken before the
    /// query is compiled, and given back when the preview has ended.
    pub previews: Arc<Semaphore>,
    /// The threads of those previews that look at records.
    pub looks: Arc<Semaphore>,
    /// Reading the text of conditions: one place for each of the [`READERS`]. To
    /// be used through [`Typed::run`] and [`Work::compile`] only.
    pub conditions: Arc<Semaphore>,
    /// One place for each of the [`COMPILES`], taken before one of `conditions`. An
    /// analysis takes none of these.
    compiles: Arc<Semaphore>,
    readers: Readers,
    /// The texts that are being typed.
    typing: Arc<Mutex<HashMap<Field, Typing>>>,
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
            opens: limit(OPENS),
            sessions: limit(4),
            storage: limit(1),
            switches: limit(SWITCHES),
            uploads: limit(16),
            searches: limit(2),
            profiles: limit(2),
            answers: limit(16),
            inner_indexes: limit(32),
            exports: limit(EXPORTS),
            saves: limit(SAVES),
            plans: limit(PLANS),
            previews: limit(PREVIEWS),
            looks: limit(PREVIEWS),
            conditions: limit(READERS),
            compiles: limit(COMPILES),
            readers: Readers::start(),
            typing: Arc::default(),
            busy: Arc::new(watch::Sender::new(0)),
        }
    }

    /// Counts a job until the result is dropped.
    pub fn count(&self) -> Counted {
        self.busy.send_modify(|jobs| *jobs += 1);
        Counted(Arc::clone(&self.busy))
    }

    #[cfg(test)]
    pub fn busy(&self) -> usize {
        *self.busy.borrow()
    }

    /// Waits until no job runs, but not longer than `most`.
    pub async fn idle(&self, most: Duration) {
        let mut jobs = self.busy.subscribe();
        let _ = tokio::time::timeout(most, jobs.wait_for(|jobs| *jobs == 0)).await;
    }

    /// How many files are being opened or read again.
    pub fn opening(&self) -> usize {
        OPENS - self.opens.available_permits()
    }

    /// How many threads change the session.
    pub fn switching(&self) -> usize {
        SWITCHES - self.switches.available_permits()
    }

    /// How many tabs wait for a preview, or have a thread that works for one.
    pub fn asked_previews(&self) -> usize {
        let all = lock(&self.typing);
        all.keys()
            .filter(|(_, kind)| *kind == Kind::Preview)
            .count()
    }

    /// How many previews have a place. They take it when they know the state that they are about.
    pub fn placed_previews(&self) -> usize {
        PREVIEWS - self.previews.available_permits()
    }

    /// How many previews look at records.
    pub fn previewing(&self) -> usize {
        PREVIEWS - self.looks.available_permits()
    }

    /// How many exports have their query compiled, or are about to.
    pub fn planned(&self) -> usize {
        PLANS - self.plans.available_permits()
    }

    /// Waits until no export runs, but not longer than `most`. The caller has
    /// stopped all of them.
    pub async fn exports_ended(&self, most: Duration) {
        let all = self.exports.acquire_many(EXPORTS as u32);
        let _ = tokio::time::timeout(most, all).await;
    }

    /// Waits until no save runs, but not longer than `most`. The caller has
    /// [stopped](crate::files::Files::stop_saves) all that can be stopped.
    pub async fn saves_ended(&self, most: Duration) {
        let all = self.saves.acquire_many(SAVES as u32);
        let _ = tokio::time::timeout(most, all).await;
    }

    /// Runs a job when one of `limit` is free. A job that panics gives
    /// `internal`.
    pub async fn run<T: Send + 'static>(
        &self,
        limit: &Arc<Semaphore>,
        job: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Failure> {
        let place = Self::place(limit).await;
        self.run_at(place, job).await
    }

    /// Waits until one of `limit` is free, for a job that is not to begin at once.
    pub async fn place(limit: &Arc<Semaphore>) -> Option<OwnedSemaphorePermit> {
        // Nobody closes a limit.
        Arc::clone(limit).acquire_owned().await.ok()
    }

    /// [`run`](Self::run) for somebody who has a place already.
    pub async fn run_at<T: Send + 'static>(
        &self,
        place: Option<OwnedSemaphorePermit>,
        job: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Failure> {
        let counted = self.count();
        let job = tokio::task::spawn_blocking(move || {
            // Both are kept until the thread is free, also when nobody waits for
            // the result any more.
            let _kept = (place, counted);
            job()
        });
        job.await.map_err(|_| internal())
    }

    /// Compiles the condition of a view: its stages and its filter together. Where and
    /// when it runs is as for [`compile`](Self::compile).
    ///
    /// # Errors
    ///
    /// `filter` and `regex` with their span, and with the stage that is wrong.
    pub async fn compile_chain(&self, chain: Chain) -> Result<Condition, Failure> {
        self.read(move || chain.compile()).await?
    }

    /// Compiles the condition of a view. Unlike a [`Typed`] text, no other
    /// request of the tab replaces it: it ends early only when it is dropped
    /// before a thread is free. An empty text is an error here, so the caller
    /// looks for it first.
    ///
    /// # Errors
    ///
    /// `filter` and `regex` with their span, and `filter` for a text that is too
    /// long, which is not compiled.
    #[allow(dead_code, reason = "the change of a stage reads its filter with it")]
    pub async fn compile(&self, text: String) -> Result<Condition, Failure> {
        check_length(&text)?;
        let compiled = self.read(move || cond::compile(&text)).await?;
        Ok(compiled?)
    }

    /// Runs a job that compiles the text of a condition or a query on one of the
    /// [`READERS`], as one of the [`COMPILES`]. A job that panics gives `internal`. For a
    /// text that nothing replaces; one that is being typed goes through
    /// [`typed`](Self::typed).
    pub async fn read<T: Send + 'static>(
        &self,
        job: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Failure> {
        let compiles = Self::place(&self.compiles).await;
        self.read_with(compiles, job).await
    }

    /// `compiles` is the place of a job that needs one, and is kept as long as its thread
    /// works.
    async fn read_with<T: Send + 'static>(
        &self,
        compiles: Option<OwnedSemaphorePermit>,
        job: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Failure> {
        let permit = Self::place(&self.conditions).await;
        let counted = self.count();
        let (sender, result) = oneshot::channel();
        self.readers.run(Box::new(move || {
            let result = catch_unwind(AssertUnwindSafe(job));
            // Kept until the thread is free, also when nobody waits for the
            // result any more.
            drop((permit, compiles, counted));
            if let Ok(result) = result {
                let _ = sender.send(result);
            }
        }));
        result.await.map_err(|_| internal())
    }

    /// [`run`](Self::run) for a job that asks for files by their path. Its thread is left
    /// behind when it takes too long.
    pub async fn run_in_time<T: Send + 'static>(
        &self,
        limit: &Arc<Semaphore>,
        job: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Failure> {
        in_time(FOLDER_TIME_MAX, self.run(limit, job)).await?
    }
}

/// Waits for what a drive that hangs can hold up, but no longer than `most`.
pub(crate) async fn in_time<T>(
    most: Duration,
    work: impl Future<Output = T>,
) -> Result<T, Failure> {
    let ended = tokio::time::timeout(most, work).await;
    ended.map_err(|_| Failure::said(ErrorCode::ReadFailed, files::FOLDER_SILENT.clone()))
}

type Job = Box<dyn FnOnce() + Send>;

/// Threads of their own for conditions, always the same ones. On the threads
/// that tokio lends, which are others each time, the memory of a large text
/// would stay with each of them: an allocator keeps what a thread has freed for
/// that thread. They end when the last [`Work`] is dropped, after the job that
/// they have.
#[derive(Clone, Debug)]
struct Readers {
    jobs: mpsc::Sender<Job>,
}

impl Readers {
    fn start() -> Self {
        let (jobs, line) = mpsc::channel::<Job>();
        let line = Arc::new(Mutex::new(line));
        for _ in 0..READERS {
            let line = Arc::clone(&line);
            let thread = std::thread::Builder::new()
                .name("condition".to_owned())
                .stack_size(STACK_BYTES)
                .spawn(move || {
                    loop {
                        // The lock is given back before the job begins.
                        let job = lock(&line).recv();
                        match job {
                            Ok(job) => job(),
                            Err(_) => return,
                        }
                    }
                });
            if let Err(error) = thread {
                tracing::warn!("A thread for filters is missing: {error}");
            }
        }
        Self { jobs }
    }

    /// Without a thread the job is dropped, and with it the sender of its
    /// result.
    fn run(&self, job: Job) {
        let _ = self.jobs.send(job);
    }
}

/// What a text is typed for. A newer text of one kind says nothing about the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// `analyze` with the tree: the whole filter.
    Filter,
    /// `analyze` without it: what a list under a box offers.
    List,
    /// `query.analyze`.
    Query,
    /// `export.preview`.
    Preview,
}

/// The id of a tab, and what is typed there.
type Field = (u64, Kind);

/// What is known of a tab in which a text is being typed. It is there as long
/// as somebody has a [`Hold`] on it.
#[derive(Debug)]
struct Typing {
    holds: usize,
    /// How many texts have come.
    count: u64,
    newest: Arc<watch::Sender<Order>>,
    /// Held by the text that is at work, until its thread is free.
    turn: Arc<Semaphore>,
}

/// Which text is newer: the one whose request has the higher id. The tasks of
/// two requests can begin in the other order, so that says nothing. Between
/// equal ids, which no page sends, the one that came later wins.
type Order = (u64, u64);

struct Hold {
    typing: Arc<Mutex<HashMap<Field, Typing>>>,
    field: Field,
}

impl Drop for Hold {
    fn drop(&mut self) {
        let mut all = lock(&self.typing);
        if let Some(typing) = all.get_mut(&self.field) {
            typing.holds -= 1;
            if typing.holds == 0 {
                all.remove(&self.field);
            }
        }
    }
}

/// The text of one request of a tab. A newer one of the same tab and [`Kind`] makes it
/// useless.
pub(crate) struct Typed {
    work: Work,
    order: Order,
    newest: Arc<watch::Sender<Order>>,
    turn: Arc<Semaphore>,
    hold: Hold,
}

impl Work {
    /// Notes a text of a tab. `request` is the id that the page gave.
    pub fn typed(&self, tab: u64, kind: Kind, request: u64) -> Typed {
        let field = (tab, kind);
        let mut all = lock(&self.typing);
        let typing = all.entry(field).or_insert_with(|| Typing {
            holds: 0,
            count: 0,
            newest: Arc::new(watch::Sender::new((0, 0))),
            turn: Arc::new(Semaphore::new(1)),
        });
        typing.holds += 1;
        typing.count += 1;
        let order = (request, typing.count);
        typing.newest.send_if_modified(|newest| {
            let is_newer = order > *newest;
            if is_newer {
                *newest = order;
            }
            is_newer
        });
        Typed {
            work: self.clone(),
            order,
            newest: Arc::clone(&typing.newest),
            turn: Arc::clone(&typing.turn),
            hold: self.hold(field),
        }
    }

    /// The caller has counted it.
    fn hold(&self, field: Field) -> Hold {
        Hold {
            typing: Arc::clone(&self.typing),
            field,
        }
    }
}

impl Typed {
    /// Returns when there is a newer text.
    pub async fn replaced(&self) {
        // The sender is in `self`, so this waits for the value only.
        let mut newest = self.newest.subscribe();
        let _ = newest.wait_for(|newest| *newest > self.order).await;
    }

    /// Waits until no older text of this kind is at work in the tab. The next one waits
    /// for what is given here: it is to be moved into the job, and dropped when its
    /// thread is free.
    pub async fn turn(&self) -> TypedTurn {
        // Nobody closes it.
        let turn = Arc::clone(&self.turn).acquire_owned().await;
        let mut all = lock(&self.work.typing);
        if let Some(typing) = all.get_mut(&self.hold.field) {
            typing.holds += 1;
        }
        drop(all);
        TypedTurn {
            _turn: turn.ok(),
            _hold: self.work.hold(self.hold.field),
        }
    }

    /// Runs the job that reads the text, on a thread with room for it. It waits
    /// for an older text of the tab that is still at work: so a tab never takes
    /// more than one place for each [`Kind`]. To be dropped when the text is
    /// [`replaced`](Self::replaced).
    pub async fn run<T: Send + 'static>(
        &self,
        job: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Failure> {
        let turn = self.turn().await;
        let job = move || {
            // The next text of the tab finds the turn taken as long as this
            // thread works, also when nobody waits for the result any more.
            let _kept = turn;
            job()
        };
        match self.hold.field.1 {
            Kind::Filter | Kind::List | Kind::Query => self.work.read_with(None, job).await,
            // It compiles its query, as an export does.
            Kind::Preview => self.work.read(job).await,
        }
    }
}

/// The turn of a text in its tab. See [`Typed::turn`].
pub(crate) struct TypedTurn {
    _turn: Option<OwnedSemaphorePermit>,
    _hold: Hold,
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
    Failure::said(ErrorCode::Internal, terminal::INSIDE_FAULT.clone())
}

#[cfg(test)]
mod tests {
    use futures_util::FutureExt;
    use tokio::sync::mpsc;
    use tokio::time::timeout;

    use super::*;
    use crate::prefs::FILTER_MAX_BYTES;
    use crate::server::program::tests::use_the_stack;
    use crate::server::testing::{Gate, runtime};
    use bigjson_core::cancel::Cancel;
    use bigjson_text::filters;
    use std::collections::HashSet;
    use std::sync::Weak;
    use std::thread::ThreadId;
    use std::time::Instant;

    /// The same as in the tests of the server.
    const PATIENCE: Duration = Duration::from_secs(20);

    /// Opens a gate at the end, also after a failure: the runtime waits for its
    /// threads.
    struct OpenAtEnd(Gate);

    impl Drop for OpenAtEnd {
        fn drop(&mut self) {
            self.0.open();
        }
    }

    fn known(work: &Work) -> usize {
        lock(&work.typing).len()
    }

    async fn soon<T>(what: &str, wait: impl Future<Output = T>) -> T {
        let result = timeout(PATIENCE, wait).await;
        result.unwrap_or_else(|_| panic!("{what} did not come"))
    }

    /// A job that says that it has begun and waits at a gate.
    fn held(gate: &Gate, begun: &mpsc::UnboundedSender<u64>, name: u64) -> impl FnOnce() + use<> {
        let (gate, begun) = (gate.clone(), begun.clone());
        move || {
            begun.send(name).expect("the test waits");
            gate.wait(&Cancel::new());
        }
    }

    #[test]
    fn the_newest_text_wins() {
        let runtime = runtime().expect("a runtime");
        let gate = OpenAtEnd(Gate::new());
        runtime.block_on(async {
            let work = Work::new();
            let (begun, mut names) = mpsc::unbounded_channel();
            let (first, second) = (
                work.typed(1, Kind::Filter, 1),
                work.typed(1, Kind::Filter, 2),
            );
            assert!(first.replaced().now_or_never().is_some());
            assert!(second.replaced().now_or_never().is_none());

            let mut job = Box::pin(second.run(held(&gate.0, &begun, 2)));
            tokio::select! {
                _ = &mut job => panic!("the gate is closed"),
                name = soon("the second text", names.recv()) => assert_eq!(name, Some(2)),
            }
            let third = work.typed(1, Kind::Filter, 3);
            soon("the news", second.replaced()).await;
            // Its thread works on, so there is no turn for the third one yet.
            drop(job);
            drop(second);
            let mut job = Box::pin(third.run(held(&gate.0, &begun, 3)));
            assert!((&mut job).now_or_never().is_none());
            assert_eq!(third.turn.available_permits(), 0);
            assert_eq!(work.conditions.available_permits(), READERS - 1);
            gate.0.open();
            soon("the third text", job).await.expect("no panic");
            assert_eq!(names.recv().await, Some(3));
        });
    }

    #[test]
    fn an_older_text_that_comes_late_is_replaced() {
        let work = Work::new();
        let (newer, older) = (
            work.typed(1, Kind::Filter, 5),
            work.typed(1, Kind::Filter, 4),
        );
        let other = work.typed(2, Kind::Filter, 1);
        assert!(older.replaced().now_or_never().is_some());
        assert!(newer.replaced().now_or_never().is_none());
        assert!(other.replaced().now_or_never().is_none());
        // No page sends an id twice. One that does gets one answer.
        let again = work.typed(1, Kind::Filter, 5);
        assert!(newer.replaced().now_or_never().is_some());
        assert!(again.replaced().now_or_never().is_none());
    }

    #[test]
    fn nothing_is_kept_of_a_text_that_is_done() {
        let runtime = runtime().expect("a runtime");
        let gate = OpenAtEnd(Gate::new());
        runtime.block_on(async {
            let work = Work::new();
            let text = work.typed(1, Kind::Filter, 1);
            assert_eq!(soon("the text", text.run(|| 7)).await, Ok(7));
            drop((
                text,
                work.typed(1, Kind::Filter, 2),
                work.typed(1, Kind::Filter, 1),
            ));
            // The thread gives its hold back just after its result.
            soon("the end", work.idle(PATIENCE)).await;
            assert_eq!(known(&work), 0);

            let (begun, mut names) = mpsc::unbounded_channel();
            let text = work.typed(1, Kind::Filter, 1);
            let mut job = Box::pin(text.run(held(&gate.0, &begun, 1)));
            tokio::select! {
                _ = &mut job => panic!("the gate is closed"),
                name = soon("the text", names.recv()) => assert_eq!(name, Some(1)),
            }
            drop(job);
            drop(text);
            assert_eq!(known(&work), 1);
            // What comes now still finds the turn taken.
            assert_eq!(work.typed(1, Kind::Filter, 2).turn.available_permits(), 0);
            gate.0.open();
            soon("the end", work.idle(PATIENCE)).await;
            assert_eq!(known(&work), 0);
        });
    }

    #[test]
    fn few_conditions_are_read_at_once() {
        let runtime = runtime().expect("a runtime");
        let gate = OpenAtEnd(Gate::new());
        runtime.block_on(async {
            let work = Work::new();
            let windows = work.windows.available_permits();
            let most = work.conditions.available_permits() as u64;
            let (begun, mut names) = mpsc::unbounded_channel();
            let jobs: Vec<_> = (0..most + 3)
                .map(|tab| {
                    let (text, job) =
                        (work.typed(tab, Kind::Filter, 1), held(&gate.0, &begun, tab));
                    tokio::spawn(async move { text.run(job).await })
                })
                .collect();
            for _ in 0..most {
                soon("a job", names.recv()).await;
            }
            assert_eq!(work.conditions.available_permits(), 0);
            assert!(names.try_recv().is_err(), "one too many");
            assert_eq!(work.windows.available_permits(), windows);
            gate.0.open();
            for job in jobs {
                let result = soon("the end of a job", job).await;
                assert_eq!(result.expect("no panic"), Ok(()));
            }
        });
    }

    /// The largest queries take seconds. Whoever types in another tab does not wait for them.
    #[test]
    fn an_analysis_has_a_place_when_others_compile() {
        let runtime = runtime().expect("a runtime");
        let gate = OpenAtEnd(Gate::new());
        runtime.block_on(async {
            let work = Work::new();
            let (begun, mut names) = mpsc::unbounded_channel();
            // Of a view, of an export, and of the previews of other tabs.
            let jobs: Vec<_> = (0..6)
                .map(|tab| {
                    let (work, job) = (work.clone(), held(&gate.0, &begun, tab));
                    tokio::spawn(async move {
                        if tab % 2 == 0 {
                            work.read(job).await
                        } else {
                            work.typed(tab, Kind::Preview, 1).run(job).await
                        }
                    })
                })
                .collect();
            for _ in 0..COMPILES {
                soon("a job", names.recv()).await;
            }
            for kind in [Kind::Filter, Kind::List, Kind::Query] {
                let text = work.typed(9, kind, 1);
                assert_eq!(soon("the analysis", text.run(|| 7)).await, Ok(7));
            }
            assert!(names.try_recv().is_err(), "a job took the free place");
            assert!(jobs.iter().all(|job| !job.is_finished()));
            gate.0.open();
            for job in jobs {
                let result = soon("the end of a job", job).await;
                assert_eq!(result.expect("no panic"), Ok(()));
            }
        });
    }

    /// On a thread that somebody lends, the memory of a large text would stay.
    #[test]
    fn conditions_have_threads_of_their_own() {
        let runtime = runtime().expect("a runtime");
        runtime.block_on(async {
            let work = Work::new();
            let mut threads: HashSet<ThreadId> = HashSet::new();
            for round in 0..40 {
                let texts: Vec<_> = (0..4)
                    .map(|tab| {
                        let text = work.typed(tab, Kind::Filter, round);
                        tokio::spawn(async move {
                            let thread = || {
                                let thread = std::thread::current();
                                assert_eq!(thread.name(), Some("condition"));
                                thread.id()
                            };
                            text.run(thread).await
                        })
                    })
                    .collect();
                for text in texts {
                    let thread = soon("a text", text).await.expect("no panic");
                    threads.insert(thread.expect("it runs"));
                }
            }
            assert!(threads.len() <= READERS, "{threads:?}");
            let text = work.typed(1, Kind::Filter, 100);
            let used = soon("the stack", text.run(|| use_the_stack(None))).await;
            assert!(used.expect("it runs") >= STACK_BYTES / 4 * 3);
        });
    }

    #[test]
    fn a_condition_of_a_view_is_not_replaced() {
        let runtime = runtime().expect("a runtime");
        let gate = OpenAtEnd(Gate::new());
        runtime.block_on(async {
            let work = Work::new();
            let compiled = soon("a condition", work.compile("a == 1".to_owned())).await;
            assert!(compiled.is_ok());
            let failure = soon("an error", work.compile("a ==".to_owned())).await;
            let failure = failure.err().expect("it is no condition");
            assert_eq!(failure.code(), ErrorCode::Filter);
            assert!(failure.span().is_some());

            // All threads are taken, but not by the places that are counted.
            let (begun, mut names) = mpsc::unbounded_channel();
            for name in 0..READERS as u64 {
                work.readers.run(Box::new(held(&gate.0, &begun, name)));
                soon("a job", names.recv()).await;
            }
            let of_view = {
                let work = work.clone();
                tokio::spawn(async move { work.compile("a == 1".to_owned()).await })
            };
            // It has its place, and only its thread is missing.
            soon("its place", async {
                while work.conditions.available_permits() == READERS {
                    tokio::task::yield_now().await;
                }
            })
            .await;
            for request in 0..3 {
                drop(work.typed(1, Kind::Filter, request));
            }
            soon("a job", work.run(&work.windows, || ()))
                .await
                .expect("it runs");
            assert!(!of_view.is_finished(), "it was compiled on another thread");
            gate.0.open();
            let compiled = soon("the condition", of_view).await.expect("no panic");
            assert!(compiled.is_ok());
        });
    }

    /// Its length is looked at first: it would compile, and it never waits.
    #[test]
    fn a_long_text_does_not_wait_for_a_thread() {
        let runtime = runtime().expect("a runtime");
        let gate = OpenAtEnd(Gate::new());
        runtime.block_on(async {
            let work = Work::new();
            let (begun, mut names) = mpsc::unbounded_channel();
            let jobs: Vec<_> = (0..READERS as u64)
                .map(|tab| {
                    let (text, job) =
                        (work.typed(tab, Kind::Filter, 1), held(&gate.0, &begun, tab));
                    tokio::spawn(async move { text.run(job).await })
                })
                .collect();
            for _ in &jobs {
                soon("a job", names.recv()).await;
            }
            assert_eq!(work.conditions.available_permits(), 0);
            let text = |bytes: usize| format!("a > 1{}", " ".repeat(bytes - 5));
            let failure = work.compile(text(FILTER_MAX_BYTES + 1)).now_or_never();
            let failure = failure.expect("it waits").err().expect("it is too long");
            assert_eq!(
                failure,
                Failure::said(ErrorCode::Filter, filters::TOO_LONG.clone())
            );
            let mut longest = Box::pin(work.compile(text(FILTER_MAX_BYTES)));
            assert!((&mut longest).now_or_never().is_none());
            gate.0.open();
            assert!(soon("the condition", longest).await.is_ok());
        });
    }

    #[test]
    fn a_panic_leaves_the_threads_alive() {
        let runtime = runtime().expect("a runtime");
        runtime.block_on(async {
            let work = Work::new();
            for request in 0..5 {
                let text = work.typed(1, Kind::Filter, request);
                let result = text.run(|| panic!("this is a part of the test"));
                let result: Result<(), Failure> = soon("the end", result).await;
                assert_eq!(result, Err(internal()));
            }
            let text = work.typed(1, Kind::Filter, 9);
            assert_eq!(soon("the text", text.run(|| 7)).await, Ok(7));
        });
    }

    #[test]
    fn the_threads_end_with_the_server() {
        thread_local! {
            /// Dropped when its thread ends.
            static MARK: std::cell::RefCell<Option<Arc<()>>> =
                const { std::cell::RefCell::new(None) };
        }
        let work = Work::new();
        let alive = Arc::new(());
        let (begun, marked) = std::sync::mpsc::channel();
        // Each holds its thread until all have theirs.
        let all = Arc::new(std::sync::Barrier::new(READERS));
        for _ in 0..READERS {
            let (alive, begun, all) = (Arc::clone(&alive), begun.clone(), Arc::clone(&all));
            work.readers.run(Box::new(move || {
                MARK.with(|mark| *mark.borrow_mut() = Some(alive));
                all.wait();
                begun.send(()).expect("the test waits");
            }));
        }
        for _ in 0..READERS {
            marked.recv_timeout(PATIENCE).expect("a thread");
        }
        let threads: Weak<()> = Arc::downgrade(&alive);
        drop(alive);
        let copy = work.clone();
        drop(work);
        assert_eq!(threads.strong_count(), READERS);
        drop(copy);
        let until = Instant::now() + PATIENCE;
        while threads.strong_count() > 0 {
            assert!(Instant::now() < until, "a thread is left");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}
