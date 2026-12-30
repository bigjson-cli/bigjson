//! The pass: tests every record of a container, chunk by chunk, and keeps which
//! records match, how many, and where they lie (design spec, section 8, "The
//! pass").
//!
//! The program makes one [`Passes`] and gives it some threads of its own, which
//! call [`Passes::work`]. For a filter it calls [`Passes::open`] and holds the
//! [`Filtered`] as long as the filter is on screen. Then it asks: how many match so
//! far ([`Filtered::count`]), which ones are next ([`Search::next`]), and all of
//! them ([`Filtered::in_order`]). Nothing here is pushed to the caller except
//! [`News`], which says no more than that asking is worth it.
//!
//! What a record is tested for is not known here: see [`RecordTest`].
//!
//! A pass is about the records as they look at one moment, with the pending changes in a
//! [`Laid`]. After a change [`Filtered::after_change`] gives the view of the next moment. It
//! takes over what is known and tests only what differs. The modules:
//!
//! | Module | Does |
//! |---|---|
//! | `state` | All that the threads share, behind one lock, and which work comes next |
//! | `chunk` | The work of a thread: a chunk, or what differs in chunks that were counted |
//! | `board` | What was found in a chunk, while it is made and as it is kept |
//! | `notes` | What a test notes beside its verdicts, and how many records have it |
//! | `new` | The records that are not in the file |
//! | `past` | What a pass still needs of earlier moments |
//! | `matches`, `density` | Which records of a chunk match, and where they lie |
//! | `search` | Finds the matches around a place, and all of them |

mod board;
#[cfg(test)]
mod changes_tests;
mod chunk;
mod density;
mod matches;
mod new;
mod notes;
mod past;
#[cfg(test)]
pub(crate) mod property_tests;
mod search;
mod state;
#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use self::chunk::Job;
use self::density::{Density, draw};
use self::new::New;
use self::state::{Asked, Change, Next, Pass, State, again};
use crate::cancel::Cancel;
use crate::container::{Awake, Chunk, Container, Direction, LongRecords, Progress, Walk};
use crate::error::Error;
use crate::limits::KEPT_RESULTS_MAX_BYTES;
use crate::overlay::{Differs, Frozen, Laid, Untouched};
use crate::record::RecordId;
use crate::span::Span;
use crate::truth::Truth;

pub(crate) use self::chunk::{PICKED_MAX, has_bit, ones, read_into, read_record};
pub(crate) use self::matches::Matches;
pub use self::notes::Notes;
pub use self::search::{InOrder, Search};

/// Nobody tells a pass that the index of its container has moved, so a thread
/// that waits for that looks this often.
const CONTAINER_CHECK_INTERVAL: Duration = Duration::from_millis(20);

/// Called when `count`, `failure` or a waiting search may have a new answer. It is
/// called often, from any thread of the pass and without a lock held, and by
/// [`Passes::grown`] and [`Passes::forget`] on the thread of their caller. It only
/// notes that there is something to ask, and returns at once.
///
/// It can still be called shortly after its [`Filtered`] was dropped: once by each
/// thread in [`Passes::work`] that was about to.
pub type News = Arc<dyn Fn() + Send + Sync>;

/// What a pass asks about each record: a condition, or whether it fits a schema.
/// The caller makes it; `pass` does not know what it looks for.
///
/// The same record always gets the same answer. The pass believes the test: it
/// checks neither that [`cannot_match`](Self::cannot_match) is right nor that
/// [`needs_number`](Self::needs_number) is.
pub trait RecordTest: Send + Sync {
    /// Tests one record. It is a match when the truth is [`Truth::True`].
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`], soon after `cancel` is set. Any other error ends the
    /// pass.
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error>;

    /// The same, for a pass: the test can note more about the record than its verdict. The
    /// same record always gets the same notes, too.
    ///
    /// # Errors
    ///
    /// Those of [`test`](Self::test).
    fn test_noting(
        &self,
        record: &Candidate<'_>,
        cancel: &Cancel,
        _notes: &mut Notes,
    ) -> Result<Verdict, Error> {
        self.test(record, cancel)
    }

    /// Whether a record with this text surely does not match, found without
    /// reading it as JSON. `false` says nothing. After `true` the record is not
    /// tested, it is no match, and nothing is noted about it.
    fn cannot_match(&self, _text: &[u8]) -> bool {
        false
    }

    /// Whether the result depends on the number of the record. A chunk then waits
    /// until its first number is known. This is all that a pass has to know about
    /// what the test reads. It is asked once, when the pass is opened.
    fn needs_number(&self) -> bool;

    /// Does a whole chunk in its own way, for example from an index. `None`: the
    /// pass reads the records of the chunk and tests each. What is said here must be
    /// what [`test`](Self::test) would say. A record about which there is something to note
    /// is one of those that the answer leaves [`open`](Answered::open).
    ///
    /// It is asked for each chunk, on the threads in [`Passes::work`], in any order,
    /// and again when the chunk has other records after the file has grown. It may
    /// read the chunk itself with [`Container::walk`], and hands on `how` then. An
    /// answer that cannot be about the chunk ends the pass with [`Error::Fault`]: see
    /// [`Answered`]. What `each` must not do in [`Container::walk`] holds for its walks
    /// too.
    ///
    /// # Errors
    ///
    /// Those of `test`.
    fn whole_chunk(
        &self,
        _container: &dyn Container,
        _chunk: &Chunk,
        _how: Walk<'_>,
    ) -> Result<Option<Answered>, Error> {
        Ok(None)
    }

    /// Whether the result is worth keeping when nobody holds the pass any more. It is
    /// asked once, when the pass is opened.
    fn is_kept(&self) -> bool {
        true
    }
}

/// What a test knows of a chunk that it did as a whole. The records are counted
/// from 0; bit `n % 64` of word `n / 64` belongs to record `n`.
///
/// Each of the three sets has exactly `records.div_ceil(64)` words, also when no bit
/// is set, and no bit behind the last record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answered {
    /// The number of records in the chunk.
    pub records: u32,
    /// These match.
    pub matches: Vec<u64>,
    /// About these it cannot say: the pass reads and tests them. No record is in
    /// both.
    pub open: Vec<u64>,
    /// These are one valid JSON value each. Only what it says about `matches` counts.
    pub valid: Vec<u64>,
    /// Where each record starts in the file, all of them in the span of the chunk. May
    /// be empty when nothing matches.
    pub starts: Vec<u64>,
    /// The last record ends with the file, so it can go on when the file grows. The end
    /// of the file is the one from before the chunk was read: the file can grow
    /// meanwhile.
    pub is_open_ended: bool,
}

/// A record to test.
#[derive(Clone, Copy, Debug)]
pub struct Candidate<'a> {
    /// `None` above
    /// [`TESTED_RECORD_MAX_BYTES`](crate::limits::TESTED_RECORD_MAX_BYTES): it was
    /// not read.
    pub text: Option<&'a [u8]>,
    /// The size of its text.
    pub bytes: u64,
    /// Its exact number. `None` when it is not known.
    pub number: Option<u64>,
    /// The name of a member, with its escapes decoded. Also `None` when the name
    /// is so long, above 16 MiB, that the member was not read.
    pub key: Option<&'a str>,
}

/// The answer of a [`RecordTest`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict {
    /// The result. A record without a text whose result is unknown counts as too
    /// large to test.
    pub truth: Truth,
    /// Whether the text is one valid JSON value. `None` when the test did not need
    /// to know.
    pub valid: Option<bool>,
}

/// All passes of the program.
///
/// What the caller has to do:
///
/// - It runs [`Container::index`] beside a pass. When that fails, or is never
///   called, a container in a document gets no more chunks, and a pass or an
///   [`InOrder`] waits for them until it is cancelled. So after an error of `index`
///   it calls [`forget`](Self::forget).
/// - It calls [`grown`](Self::grown) after
///   [`Lines::grow`](crate::jsonl::Lines::grow), and `forget` when the file was
///   changed in another way.
/// - It calls `forget` when it closes a container. Nothing tells the passes that
///   the last [`Arc`] of a container is gone: its results would take memory until
///   the next chunk of any pass is done, a [`Filtered`] is opened or dropped, or
///   [`kept_bytes`](Self::kept_bytes) is asked. These three drop all results of
///   containers that are gone, those of their own container that are of no use any
///   more, and the oldest ones when all together take too much.
/// - It limits how many exports run at once. Each [`InOrder`] always waits for
///   chunks, and all searches that wait take turns, chunk by chunk. So beside `n`
///   exports a new search gets about every `n + 1`th chunk: a window that needs 10
///   chunks waits for about 20 beside one export, and for about 90 beside 8.
///
/// A test, a [`News`] and the reason of an error may own anything, also a
/// [`Filtered`]: they are never called or dropped while the passes are locked. Only
/// the questions of a [`Container`] about its chunks, its extent and its progress
/// are asked then, so these must not ask the passes.
pub struct Passes {
    /// Never held while the file is read, a record is tested or [`News`] is
    /// called.
    state: Mutex<State>,
    /// There may be something to test.
    work: Condvar,
    /// A search that waits may have a new answer.
    answers: Condvar,
    /// Held while a large record is in memory.
    alone: Mutex<()>,
    /// The room for long records.
    long: LongRecords,
    /// Kept results are dropped when all results together take more.
    max_bytes: u64,
}

impl Passes {
    /// No passes, and no thread that works for them.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Self::with_limit(KEPT_RESULTS_MAX_BYTES)
    }

    fn with_limit(max_bytes: u64) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::default(),
            work: Condvar::new(),
            answers: Condvar::new(),
            alone: Mutex::new(()),
            long: LongRecords::default(),
            max_bytes,
        })
    }

    /// The state is sound after a panic of another thread: no code that is not of
    /// this module runs between two changes that belong together.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Tests chunks until [`stop`](Self::stop) is called. The program calls it on
    /// threads of its own, each with the stack that its tests need.
    ///
    /// A panic in a test, in an answer of a container, or while the file is read, ends the
    /// pass that it belongs to with [`Error::Fault`], and nothing else.
    pub fn work(&self) {
        // Only a thread with nothing to do lets it go.
        let mut awake = Some(self.long.stay_awake());
        while let Some((job, news)) = self.next_job(&mut awake) {
            if !news.is_empty() {
                // An export waits for the end of an index too. It would look by
                // itself, but later.
                self.answers.notify_all();
                tell(news);
            }
            if let Some(job) = job {
                awake.get_or_insert_with(|| self.long.stay_awake());
                self.run(job);
            }
        }
    }

    /// Waits for a chunk to test, or for something to tell. `None` when the
    /// passes were stopped.
    ///
    /// The lock is free when the caller gets the news, and so when they are
    /// dropped: this can be the last one to hold them. And so when `awake` goes, before the
    /// thread waits: the last one gives back the memory of the long records.
    fn next_job(&self, awake: &mut Option<Awake<'_>>) -> Option<(Option<Box<Job>>, Vec<News>)> {
        let mut state = self.state();
        loop {
            if state.is_stopped {
                return None;
            }
            let (next, news) = state.next();
            match next {
                Next::Test(job) => return Some((Some(job), news)),
                Next::Nothing { .. } if !news.is_empty() => return Some((None, news)),
                Next::Nothing { .. } if awake.is_some() => {
                    drop(state);
                    *awake = None;
                    // There can be something by now.
                    state = self.state();
                }
                Next::Nothing { asks_again: true } => {
                    let waited = self.work.wait_timeout(state, CONTAINER_CHECK_INTERVAL);
                    state = waited.unwrap_or_else(PoisonError::into_inner).0;
                }
                Next::Nothing { asks_again: false } => {
                    #[cfg(test)]
                    {
                        state.sleeping += 1;
                    }
                    let waited = self.work.wait(state);
                    state = waited.unwrap_or_else(PoisonError::into_inner);
                    #[cfg(test)]
                    {
                        state.sleeping -= 1;
                    }
                }
            }
        }
    }

    /// What a walk outside of a pass has to hold, so that it shares the room of the filters:
    /// for the profile.
    pub fn walk<'a>(&'a self, cancel: &'a Cancel) -> Walk<'a> {
        Walk {
            cancel,
            alone: &self.alone,
            long: &self.long,
        }
    }

    fn run(&self, job: Box<Job>) {
        // The error of a source can hold anything. Only its kind and its text go
        // behind the lock, and it is dropped here.
        let result = guarded(|| {
            job.run(self.walk(&job.cancel))
                .map_err(|error| again(&error))
        });
        let result = result.unwrap_or(Err(Error::Fault));
        let (news, gone, shed) = {
            let mut state = self.state();
            let news = state.commit(&job, result);
            let gone = state.clean(address_of(&job.container), self.max_bytes);
            (news, gone, state.take_shed())
        };
        // This only saves time. This thread itself takes the next chunk, also one
        // that is to be tested again, and the others that wait for the number of a
        // chunk look again after `CONTAINER_CHECK_INTERVAL`.
        self.work.notify_all();
        // An export that waits would look by itself, but later.
        self.answers.notify_all();
        tell(news);
        // This thread can be the last one to hold them.
        guarded(|| drop(gone));
        guarded(|| drop(shed));
        guarded(|| drop(job));
    }

    /// Ends every [`work`](Self::work), soon and for good.
    ///
    /// Results stay and can be asked for. What waits for more, as
    /// [`InOrder`] does, ends with [`Error::Cancelled`].
    pub fn stop(&self) {
        self.state().stop();
        self.work.notify_all();
        // An export that waits would look by itself, but later.
        self.answers.notify_all();
    }

    /// Starts a pass, or goes on with one for the same container, `name` and `rev`
    /// that runs or was kept; `test` is then dropped. So two tests with the same
    /// name must give the same results. `focus` is the offset of the place on
    /// screen. `container` is the same `Arc` each time.
    ///
    /// A pass that has failed is not gone on with. So opening again after a fault
    /// is a new attempt.
    ///
    /// The caller runs [`index`](Container::index) on the container beside the
    /// pass: a container in a document has no chunks without it.
    pub fn open(
        self: &Arc<Self>,
        container: &Arc<dyn Container>,
        name: &str,
        test: Arc<dyn RecordTest>,
        rev: u64,
        focus: u64,
        news: News,
    ) -> Filtered {
        let laid = Arc::new(Untouched);
        let question = Question {
            name,
            test,
            laid,
            rev,
            focus,
        };
        self.open_over(container, question, news)
    }

    /// [`open`](Self::open) for records as they look now. What the question says of them,
    /// `laid`, is the same for the same `rev`.
    ///
    /// A record that is touched is read, and tested as it looks now, whatever
    /// [`cannot_match`](RecordTest::cannot_match) and
    /// [`whole_chunk`](RecordTest::whole_chunk) say. One that is marked deleted never counts;
    /// when it matches it is shown. The records that are not in the file are tested as a
    /// chunk of their own.
    ///
    /// A view that has got the same filter for this `rev` by
    /// [`after_change`](Filtered::after_change) has found out all that is needed here, and
    /// it is used. But what is only kept there is not listed here.
    pub fn open_over(
        self: &Arc<Self>,
        container: &Arc<dyn Container>,
        question: Question<'_>,
        news: News,
    ) -> Filtered {
        let opened = self.open_if(container, question, news, false);
        opened.expect("a new one is made")
    }

    /// The same, but only a pass that is there and has counted something. Else `None`, and
    /// nothing is begun.
    pub fn go_on_over(
        self: &Arc<Self>,
        container: &Arc<dyn Container>,
        question: Question<'_>,
        news: News,
    ) -> Option<Filtered> {
        self.open_if(container, question, news, true)
    }

    fn open_if(
        self: &Arc<Self>,
        container: &Arc<dyn Container>,
        question: Question<'_>,
        news: News,
        only_known: bool,
    ) -> Option<Filtered> {
        let Question {
            name,
            test,
            laid,
            rev,
            focus,
        } = question;
        let is_untouched = laid.is_empty();
        let needs_number = test.needs_number();
        let is_kept = test.is_kept();
        let test = Asked {
            test,
            needs_number,
            is_kept,
            laid: Arc::clone(&laid),
            is_untouched,
        };
        let mut state = self.state();
        if only_known && !state.has_counted(container, name, rev) {
            return None;
        }
        let (pass, hold, spare) = state.open(container, name, test, rev, focus, news);
        // Whoever goes on can hold a lock, under which nothing large is dropped. The next call
        // that brings a pass clears up, and at the latest the end of this view.
        let gone = (!only_known).then(|| {
            let gone = state.clean(address_of(container), self.max_bytes);
            (gone, state.take_shed())
        });
        drop(state);
        self.work.notify_all();
        drop((spare, gone));
        Some(Filtered {
            passes: Arc::clone(self),
            container: Arc::clone(container),
            laid,
            pass,
            hold,
        })
    }

    /// After [`Lines::grow`](crate::jsonl::Lines::grow): tests the chunks again
    /// that have other records now, and then the new ones.
    ///
    /// Such are the last old chunk, when it was not full, and the one in which the
    /// last old record starts, when that had no line end.
    ///
    /// A [`Search`] or an [`InOrder`] that is under way goes on into the new part,
    /// but not back. So what it finds in all can differ from that of a new one in
    /// one record: the old last line, when it had no line end. It was handed out
    /// as it was then, or passed over because it did not match.
    pub fn grown(&self, container: &Arc<dyn Container>) {
        let news = self.state().grown(container);
        self.work.notify_all();
        tell(news);
    }

    /// Drops what is kept of a container and ends its passes with
    /// [`Error::Changed`].
    pub fn forget(&self, container: &Arc<dyn Container>) {
        let (gone, news) = self.state().forget(container);
        // An export that waits would look by itself, but later.
        self.answers.notify_all();
        tell(news);
        drop(gone);
    }

    /// The bytes that the results of all passes take, those in use included. Results
    /// of containers that are closed are dropped first.
    pub fn kept_bytes(&self) -> u64 {
        let (gone, bytes) = {
            let mut state = self.state();
            (state.clean_all(self.max_bytes), state.bytes())
        };
        drop(gone);
        bytes
    }
}

/// What is asked of every record of a container.
pub struct Question<'a> {
    /// Two tests with the same name give the same results.
    pub name: &'a str,
    /// The test.
    pub test: Arc<dyn RecordTest>,
    /// The pending changes.
    pub laid: Arc<dyn Laid>,
    /// Goes up with each change of the file. Results of an older one are not used again.
    pub rev: u64,
    /// The offset of the place on the screen.
    pub focus: u64,
}

fn address_of(container: &Arc<dyn Container>) -> usize {
    state::address(Arc::as_ptr(container)).addr()
}

/// Calls each of them, and drops it. The lock is free.
fn tell(news: Vec<News>) {
    for news in news {
        guarded(move || news());
    }
}

/// Runs something of the caller. A panic in it, or in what it drops, does not end
/// the thread.
pub(crate) fn guarded<T>(action: impl FnOnce() -> T) -> Option<T> {
    match catch_unwind(AssertUnwindSafe(action)) {
        Ok(result) => Some(result),
        Err(carried) => {
            // What a panic carries can panic again when it is dropped.
            std::mem::forget(carried);
            None
        }
    }
}

/// The hold of one view on a pass. When the last hold is dropped, the pass stops
/// and becomes a kept result.
///
/// A [`Search`] or an [`InOrder`] that is still there lets the pass go on for what
/// it needs, and for no more.
pub struct Filtered {
    passes: Arc<Passes>,
    container: Arc<dyn Container>,
    laid: Arc<dyn Laid>,
    pass: u64,
    hold: u64,
}

impl Filtered {
    /// Its container, and the changes with which the records are looked at.
    pub(crate) fn over(&self) -> (&Arc<dyn Container>, &Arc<dyn Laid>) {
        (&self.container, &self.laid)
    }

    /// The user looks at this offset now: the chunks near it go first.
    pub fn focus(&self, offset: u64) {
        self.with(|pass| pass.focus(offset));
    }

    /// This hold needs no count any more. The pass then tests only wishes, unless
    /// another hold still counts.
    pub fn stop_counting(&self) {
        self.with(|pass| pass.stop_counting(self.hold));
    }

    /// What is known so far, of the records as they look now: `total`, `checked` and
    /// `matched` count the new ones too, and not those that are marked deleted.
    ///
    /// It reads nothing. So `total` can be missing until a thread has read the record around
    /// the container ([`Laid::is_known`]).
    pub fn count(&self) -> Count {
        let asked = guarded(|| {
            let extent = self.container.extent().span;
            // Whoever asks can hold a lock, so nothing is read. The pass finds it out.
            let known = self.laid.is_known().then(|| {
                let new = self.laid.inserted(&Cancel::new()).ok()?;
                Some((new.len() as u64, self.laid.deleted()))
            });
            (extent, self.container.progress(), known.flatten())
        });
        self.with(|pass| {
            let (extent, progress, known) = asked.unwrap_or_else(|| {
                pass.fault();
                (Span::new(0, 0), Progress::default(), None)
            });
            pass.refresh(&*self.container);
            let tally = &pass.tally;
            let done = pass.is_done();
            let new = pass.new_records().map(|new| &**new);
            let of_new = |number: fn(&New) -> u64| new.map_or(0, number);
            let checked = tally.checked + of_new(New::count);
            let total = match known {
                Some((inserted, deleted)) if progress.done => {
                    Some(progress.records.saturating_sub(deleted) + inserted)
                }
                _ => done.then_some(checked),
            };
            // File sizes are below 2^53, so this is exact.
            let part = |bytes: u64| (bytes as f64 / extent.len().max(1) as f64).min(1.0);
            let share = if done {
                1.0
            } else {
                part(tally.covered - pass.late_bytes())
            };
            let places = pass.densities().flat_map(Density::places);
            Count {
                matched: tally.matched + of_new(|new| new.matched),
                matched_bytes: tally.matched_bytes,
                // Until a change is looked at, these are the records from before it.
                checked: match total {
                    Some(total) if !done => checked.min(total),
                    _ => checked,
                },
                total,
                share,
                done,
                too_large: tally.too_large + of_new(|new| new.too_large),
                large: tally.large + of_new(|new| new.large),
                broken: tally.broken + of_new(|new| new.broken),
                elapsed: pass.worked(),
                density: draw(
                    places.chain(new.into_iter().flat_map(|new| new.density.places())),
                    extent,
                ),
                from_index: part(tally.answered),
                kinds: pass.kinds(),
            }
        })
    }

    /// Whether the count still has numbers from before a change, which a thread will put right,
    /// also when the count was stopped. News come then. Whoever wants to know it of a count
    /// asks this first. `false` for a pass that has failed.
    pub fn is_late(&self) -> bool {
        self.with(|pass| pass.is_late())
    }

    /// The same view after a change of the file: a pass of its own for `rev`, or the one that
    /// another view has got already. What this one has found out is taken over, and only the
    /// records that `differs` names are read and tested again. This one goes on for those
    /// who hold it, such as an export.
    ///
    /// A record that this view listed, and that does not match any more, stays listed in the
    /// new one ([`Row::is_kept`](crate::rows::Row::is_kept)). With `is_settled` none does,
    /// also none that was kept before: all changes were discarded. A state that no pass has
    /// come to, because the next change was quicker, has listed nothing.
    ///
    /// It reads nothing itself. The numbers from before stay in the count of the new one, which
    /// is not `done` until a thread has looked at what differs. Then there is news. After a
    /// change of a few records it is the first news, and the count is done with it if it was
    /// before.
    ///
    /// When the count was stopped, it stays so, and only what was counted already is put
    /// right. A pass that has failed gives one that has failed.
    pub fn after_change(
        &self,
        laid: Arc<dyn Laid>,
        differs: Arc<dyn Differs>,
        rev: u64,
        is_settled: bool,
        news: News,
    ) -> Self {
        let change = Change {
            laid: Arc::clone(&laid),
            differs,
            rev,
            is_settled,
            news,
        };
        let mut state = self.passes.state();
        let (pass, hold, spare) = state.change(&self.container, (self.pass, self.hold), change);
        let gone = state.clean(address_of(&self.container), self.passes.max_bytes);
        let gone = (gone, state.take_shed());
        drop(state);
        self.passes.work.notify_all();
        drop((spare, gone));
        Self {
            passes: Arc::clone(&self.passes),
            container: Arc::clone(&self.container),
            laid,
            pass,
            hold,
        }
    }

    /// The records that are not in the file and that this view lists, in their order on the
    /// screen, each with whether it is only kept. They are few, so they are tested here when
    /// the pass has not come to them: on this thread, which needs the stack of the test then.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`], and why the pass ended.
    pub(crate) fn new_rows(&self, cancel: &Cancel) -> Result<Vec<(RecordId, bool)>, Error> {
        let known = self.with(|pass| match pass.failure() {
            Some(error) => Err(error),
            None => Ok(pass.new_or_job(&self.container)),
        })?;
        match known {
            Ok(new) => Ok(new.listed()),
            Err(open) => {
                let (mut job, past) = *open;
                job.cancel = cancel.clone();
                let new = guarded(|| job.test_new(&past));
                Ok(new.unwrap_or(Err(Error::Fault))?.listed())
            }
        }
    }

    /// The records that match now, for a bulk change: exactly those that the count counts.
    /// `None` as long as the count is not done.
    #[must_use]
    pub fn freeze(&self) -> Option<Frozen> {
        let (chunks, new) = self.with(|pass| {
            pass.refresh(&*self.container);
            pass.finished()
        })?;
        // There can be very many, so the lock is free again.
        let chunks = guarded(|| {
            let with_matches = chunks
                .iter()
                .zip(0..)
                .filter(|(checked, _)| checked.matched > 0);
            let set = with_matches.map(|(checked, index)| {
                let chunk = self.container.chunk(index);
                // The file can have grown a moment ago.
                let chunk = chunk.filter(|_| !checked.is_stale(index, &*self.container));
                chunk.map(|chunk| (chunk, checked.matches.clone()))
            });
            set.collect::<Option<Vec<(Chunk, Matches)>>>()
        });
        let chunks = chunks.flatten()?;
        let inserted: Vec<RecordId> = new.matches().collect();
        let in_file = chunks.iter().map(|(_, matches)| matches.count() as u64);
        Some(Frozen {
            count: in_file.sum::<u64>() + inserted.len() as u64,
            chunks: chunks.into(),
            inserted,
        })
    }

    /// Why the pass ended early. The same answer each time. Of an error of the
    /// system, its kind and its text are kept.
    pub fn failure(&self) -> Option<Error> {
        self.with(|pass| pass.failure())
    }

    /// What the pass has found out about a chunk. `None` when it has not tested it, when
    /// the chunk has other records by now, and when a record in it was too large to test or
    /// not tested to its end: nobody knows then which one. Also `None` when the pass has
    /// failed, and when a change is not looked at yet. The matches are the records that count,
    /// as they look now.
    #[must_use]
    pub fn tested(&self, chunk: &Chunk) -> Option<TestedChunk> {
        let (records, matches) = self.with(|pass| pass.tested(chunk, &*self.container))?;
        // There can be a million of them, so the lock is free again.
        Some(TestedChunk {
            records,
            matches: matches.from(0).collect(),
        })
    }

    /// Looks for the records that are listed: those that match, also when they are marked
    /// deleted, and those that are only kept. New ones are not among them. It goes from the record on that starts at or after
    /// `from` ([`Direction::Forward`]), or at or before it
    /// ([`Direction::Backward`]). `inclusive: false` leaves out a record that
    /// starts exactly there.
    pub fn search(&self, from: u64, direction: Direction, inclusive: bool) -> Search {
        Search::new(self, from, direction, inclusive, 1, false)
    }

    /// All records of the file that count, from the start of the container.
    pub fn in_order(&self) -> InOrder {
        InOrder::new(self)
    }

    fn with<T>(&self, action: impl FnOnce(&mut Pass) -> T) -> T {
        let mut state = self.passes.state();
        let pass = state.passes.get_mut(&self.pass);
        let pass = pass.expect("a pass stays as long as it is held");
        let result = action(pass);
        if pass.is_failure_new {
            // A thread tells the others who hold it.
            self.passes.work.notify_all();
        }
        result
    }
}

impl Drop for Filtered {
    fn drop(&mut self) {
        leave(&self.passes, self.pass, self.hold);
    }
}

/// Ends a hold or a search.
fn leave(passes: &Passes, pass: u64, hold_or_wish: u64) {
    let gone = {
        let mut state = passes.state();
        let gone = state.leave(pass, hold_or_wish, passes.max_bytes);
        // Whoever has gone on with a pass has left this for later. When the file is closed
        // nobody else may come, and it would hold the file open.
        (gone, state.take_shed())
    };
    drop(gone);
}

/// The records of a chunk that match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestedChunk {
    /// The number of records in the chunk.
    pub records: u32,
    /// The positions of the matches, going up.
    pub matches: Vec<u32>,
}

/// How far a pass is, and what it has found.
#[derive(Clone, Debug, PartialEq)]
pub struct Count {
    /// Records that match.
    pub matched: u64,
    /// The bytes that they take in the file, each from its start to the start of the next one,
    /// and the last one of a chunk to the end of its text. A changed record counts with its size
    /// in the file, and a new one with nothing.
    pub matched_bytes: u64,
    /// Records that were tested.
    pub checked: u64,
    /// The number of records of the container, as soon as it is known.
    pub total: Option<u64>,
    /// The part of the container's bytes that is done, from 0 to 1.
    pub share: f64,
    /// Whether every record was tested. After the file has grown it is `false`
    /// again.
    pub done: bool,
    /// Records above
    /// [`TESTED_RECORD_MAX_BYTES`](crate::limits::TESTED_RECORD_MAX_BYTES) with an
    /// unknown result, and those that the test has [not tested](Notes::is_not_tested) to
    /// their end.
    pub too_large: u64,
    /// Of those that match, the records above that size.
    pub large: u64,
    /// Matches that are broken records. One above that size is not read, so it
    /// does not count here. An export does read it, so this is no upper bound for
    /// what [`export`](crate::save::export) leaves out of a JSON array.
    pub broken: u64,
    /// The time in which the pass worked, without its pauses.
    pub elapsed: Duration,
    /// How many matches start in each of
    /// [`DENSITY_PARTS`](crate::limits::DENSITY_PARTS) equal parts of the
    /// container's bytes. Their sum is `matched`.
    pub density: Vec<u64>,
    /// The part of the container's bytes that [`RecordTest::whole_chunk`] answered,
    /// from 0 to 1. A chunk counts also when the test left records of it open.
    pub from_index: f64,
    /// How many of the records have each kind that the test has [noted](Notes::add_kind),
    /// going up by the number of the kind. None has 0. Empty for a test that notes none.
    pub kinds: Vec<(u32, u64)>,
}
