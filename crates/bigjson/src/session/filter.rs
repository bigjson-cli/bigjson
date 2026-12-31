//! The filter of a view: its condition as the test of a pass, and the count that
//! its tab is told.
//!
//! | Module | Does |
//! |---|---|
//! | `follow` | Takes the filter on to the newest state of its file after a step |

use std::collections::VecDeque;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{self, Condition, Content, MetaField, Subject};
use bigjson_core::container::{Chunk, Container, Direction, Walk};
use bigjson_core::error::Error;
use bigjson_core::limits::{CHANGE_TEXT_MAX_BYTES, PROGRESS_EVENTS_PER_SECOND};
use bigjson_core::overlay::changes::{Action, Step};
use bigjson_core::pass::{Answered, Candidate, Count, Filtered, News, RecordTest, Verdict};
use bigjson_core::rows::{RowPlace, RowSearch};
use bigjson_text::{Text, editing, files as files_texts, filters};
use tokio::sync::watch;
use tokio::time::{Instant, sleep_until};

use self::follow::{At, OnRoute, Reached, Seen, news_to};
use super::chain::Chain;
use super::message::bad_request;
use super::tab::{Event, Tab};
use crate::failure::Failure;
use crate::files::conditions::{ChunkEnd, List, Placed, Room, Slot};
use crate::files::indexes::Reader;
use crate::files::pending::PendingNow;
use crate::files::{File, Files, InUse, Moment, NotOpen, Track, View, is_walking, lock, not_open};
use crate::protocol::{
    BulkAction, BulkWhere, ErrorCode, ErrorReport, Highlight, ServerEvent, ViewCount, ViewId,
};
use crate::server::work::Work;

pub(crate) mod follow;
#[cfg(test)]
mod over_save_tests;

/// The least time between two looks at a pass that has news: short at first,
/// because the first screen may wait for it and a small file is done at once,
/// and then longer. A pass has news for each chunk, hundreds of times a second.
const FIRST_LOOK: Duration = Duration::from_millis(2);
const LOOK_INTERVAL_MAX: Duration = Duration::from_millis(50);

/// The time between two events about a pass. A fifth longer than the limit asks,
/// because the network can bring two events closer together.
const EVENT_INTERVAL: Duration = Duration::from_millis(1_200 / PROGRESS_EVENTS_PER_SECOND as u64);

/// Never more events than this in so much time, those included that do not wait
/// for their turn. One is left for a count that the user stops.
const EVENTS_MAX: usize = PROGRESS_EVENTS_PER_SECOND as usize - 1;
const EVENTS_TIME: Duration = Duration::from_millis(1_050);

/// When steps come so quickly that no count is that of the newest state, the tab is told after
/// this time what was counted a moment ago.
const HELD_MAX: Duration = Duration::from_millis(500);

/// Whether a text is empty or only white space, as the language of conditions
/// counts it. Such a filter is none.
pub(super) fn is_blank(text: &str) -> bool {
    text.chars().all(is_space)
}

/// A text without the blanks around it.
pub(super) fn trimmed(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// The byte-order mark is a blank there, and "next line" is not.
fn is_space(character: char) -> bool {
    (character.is_whitespace() && character != '\u{85}') || character == '\u{feff}'
}

/// A filter that compiles.
pub(crate) struct CompiledFilter {
    /// Two filters with one name give the same results.
    name: String,
    condition: Placed,
    /// `None`: whoever has made it by [`again`](Self::again) keeps the room.
    room: Option<Room>,
    /// As the page has sent it, for the list of changes.
    scope: BulkWhere,
}

impl CompiledFilter {
    /// `list` is what the view will show.
    ///
    /// # Errors
    ///
    /// Those of [`Work::compile_chain`] and of
    /// [`Conditions::room`](crate::files::conditions::Conditions::room).
    pub async fn new(
        files: &Files,
        work: &Work,
        chain: Chain,
        list: &List,
    ) -> Result<Self, Failure> {
        // One that is in use is not compiled again, whatever blanks are around it.
        let name = chain.name();
        let scope = chain.scope();
        // Before it is compiled: that is what takes the memory.
        let room = files.conditions().room(&name, &chain, list)?;
        let condition = match room.find() {
            Some(condition) => condition,
            None => room.place(work.compile_chain(chain).await?)?,
        };
        Ok(Self {
            name,
            condition,
            room: Some(room),
            scope,
        })
    }

    /// The same for one more list of a tally, which keeps this one and with it the room.
    pub(super) fn again(&self) -> Self {
        Self {
            name: self.name.clone(),
            condition: self.condition.clone(),
            room: None,
            scope: self.scope.clone(),
        }
    }
}

/// A condition asks a pass about each record.
struct ByCondition {
    /// Not the condition itself: the passes keep this with the results of a filter
    /// that is closed.
    condition: Arc<Slot>,
    needs_number: bool,
    /// What the indexes of the container answer. `None` when it can have none.
    indexes: Option<Arc<Reader>>,
}

impl ByCondition {
    fn new(placed: &Placed, indexes: Option<Arc<Reader>>) -> Self {
        let reads = placed.condition().reads();
        Self {
            condition: placed.slot(),
            needs_number: reads.meta.contains(&MetaField::Line),
            indexes,
        }
    }

    /// Asks the condition. The thread keeps it until the end of the walk through a chunk.
    /// Without a walk, when an index has answered, nobody would tell it to let go.
    fn ask<T>(&self, question: impl FnOnce(&Condition) -> T) -> Option<T> {
        // Most questions are about one record in a walk, so they cost nothing more.
        if is_walking() {
            return self.condition.with(question);
        }
        let _end = ChunkEnd;
        self.condition.with(question)
    }
}

impl RecordTest for ByCondition {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        let subject = Subject {
            content: match record.text {
                Some(text) => Content::Text(text),
                None => Content::TooLarge {
                    bytes: record.bytes,
                },
            },
            number: record.number,
            key: record.key,
        };
        let test = |condition: &Condition| condition.test_within(&subject, cancel);
        // Without it nobody waits for the pass any more, which was stopped before.
        let tested = self.ask(test).ok_or(Error::Cancelled)??;
        Ok(Verdict {
            truth: tested.truth,
            valid: tested.valid,
        })
    }

    fn cannot_match(&self, text: &[u8]) -> bool {
        let ask = |condition: &Condition| condition.cannot_match(text);
        self.ask(ask).unwrap_or(false)
    }

    fn whole_chunk(
        &self,
        container: &dyn Container,
        chunk: &Chunk,
        how: Walk<'_>,
    ) -> Result<Option<Answered>, Error> {
        let indexes = self.indexes.as_ref();
        let Some(reader) = indexes.and_then(|it| it.get(|question| self.ask(question))) else {
            return Ok(None);
        };
        let answer = |condition: &Condition| reader.answer(condition, container, chunk, how.cancel);
        self.ask(answer).ok_or(Error::Cancelled)?
    }

    fn needs_number(&self) -> bool {
        self.needs_number
    }
}

fn highlight(highlight: &cond::Highlight) -> Highlight {
    match highlight {
        cond::Highlight::Text { text, ignore_case } => Highlight::Text {
            text: text.clone(),
            ignore_case: *ignore_case,
        },
        cond::Highlight::Pattern { pattern, flags } => Highlight::Pattern {
            pattern: pattern.clone(),
            flags: flags.clone(),
        },
    }
}

/// The filter of an open view.
pub(crate) struct Filter {
    /// These two name its pass, with the `rev`: see [`again_at`](Self::again_at).
    name: String,
    test: Arc<ByCondition>,
    scope: BulkWhere,
    highlights: Vec<Highlight>,
    /// See [`View::unindexed`](crate::protocol::View::unindexed).
    unindexed: Vec<String>,
    /// How often the index had failed before the pass was opened.
    failures_before: u64,
    /// The hold on its pass, and the state of the file that this is about. `None` once the
    /// view has ended.
    at: Mutex<Option<At>>,
    /// The state from which on it counts as applied, when it has not got there yet: before
    /// that, nothing was listed.
    begins: Mutex<Option<PendingNow>>,
    /// Held while it goes on to a new state.
    turn: Mutex<()>,
    /// The states through which it goes, with all others of its name.
    route: OnRoute,
    /// The user needs no count any more.
    is_stopped: AtomicBool,
    /// The room of its condition, as long as `at`.
    room: Mutex<Option<Room>>,
    /// Changes when the pass may have a new answer, or a step was made. Closed when the view
    /// has ended.
    news: watch::Receiver<()>,
    wake: Weak<watch::Sender<()>>,
    /// Changed only under the hub.
    told: Mutex<Told>,
}

/// A part of a pass that keeps it going, and is counted.
///
/// The condition is dropped after `pass`, which stops the pass if nobody else needs
/// it. The other way round, a thread at work would miss the condition in a pass that
/// nobody has stopped: a fault, and the result would not be kept.
#[derive(Clone)]
pub(crate) struct Held<T> {
    pub pass: T,
    condition: Placed,
    in_use: InUse,
}

impl<T> Held<T> {
    /// The same hold for another part of the pass.
    fn of<U>(&self, pass: U) -> Held<U> {
        Held {
            pass,
            condition: self.condition.clone(),
            in_use: self.in_use.clone(),
        }
    }
}

/// A pass at one moment, as [`Filter::now`] gives it.
pub(crate) type Shown = (Held<Arc<Filtered>>, Moment);

/// See [`Filter::again_at`].
pub(crate) struct Again {
    pub held: Held<Filtered>,
    pub test: Arc<dyn RecordTest>,
    /// What to draw the records with.
    pub moment: Moment,
}

/// What the tab was told about the count.
#[derive(Clone, Debug, PartialEq)]
enum Told {
    Nothing,
    /// This one, which may be done, of this state of the file. With `cancelled` when the pass
    /// had failed before the first one: then the reason is still to be told.
    Count(ViewCount, u64),
    /// This one with `cancelled`: the user has stopped it. Another one follows only when a
    /// step has changed what was counted till then. The state is `None` when that was not put
    /// right yet as the user stopped it: then the right one follows.
    Stopped(ViewCount, Option<u64>),
    /// That the pass has ended early, and why. No count follows.
    Failed,
}

impl Filter {
    /// Opens a pass over the records as they are in the file on the disk, whatever is pending:
    /// for the command, which knows no changes. The caller then starts the index of the
    /// container.
    ///
    /// # Errors
    ///
    /// Those of [`PassThreads::open`](crate::files::PassThreads::open).
    pub(crate) fn open(
        files: &Files,
        track: &Arc<Track>,
        filter: CompiledFilter,
        rev: u64,
    ) -> Result<Self, Failure> {
        Self::open_at(files, track, filter, Moment::of_file(rev))
    }

    /// The same for the records as they look at a moment. From then on the filter follows the
    /// steps of the file.
    ///
    /// # Errors
    ///
    /// Those of [`open`](Self::open).
    pub(super) fn open_at(
        files: &Files,
        track: &Arc<Track>,
        filter: CompiledFilter,
        moment: Moment,
    ) -> Result<Self, Failure> {
        let open = |files: &Files, name: &str, test: Arc<dyn RecordTest>, news: News| {
            let passes = files.passes();
            let pass = passes.open_at(track, name, test, &moment, news)?;
            Ok(Some((pass, moment)))
        };
        let opened = Self::opened_by(files, track, filter, open)?;
        opened.ok_or_else(|| Error::Fault.into())
    }

    /// A filter that goes on from what another one of its name has counted, or from what is
    /// kept of the moment `before`. `None`: nobody has counted anything. The caller then opens
    /// one that begins anew.
    ///
    /// # Errors
    ///
    /// `internal` when the system gives no thread.
    pub(super) fn go_on(
        files: &Files,
        track: &Arc<Track>,
        filter: CompiledFilter,
        before: Option<Moment>,
    ) -> Result<Option<Self>, Failure> {
        Self::opened_by(files, track, filter, |files, name, test, news| {
            files.passes().go_on(track, name, &test, before, &news)
        })
    }

    fn opened_by(
        files: &Files,
        track: &Arc<Track>,
        filter: CompiledFilter,
        open: impl FnOnce(
            &Files,
            &str,
            Arc<dyn RecordTest>,
            News,
        ) -> Result<Option<(Filtered, Moment)>, Failure>,
    ) -> Result<Option<Self>, Failure> {
        let CompiledFilter {
            name,
            condition,
            room,
            scope,
        } = filter;
        let highlights = condition
            .condition()
            .highlights()
            .iter()
            .map(highlight)
            .collect();
        let (sender, news) = watch::channel(());
        let sender = Arc::new(sender);
        let (tell, has_news) = news_to(&sender);
        let passes = files.passes();
        let test = Arc::new(ByCondition::new(&condition, files.reader_for(track)));
        let asked = Arc::<ByCondition>::clone(&test);
        let unindexed = files.unindexed(track, condition.condition().reads());
        let failures_before = track.index_failures();
        let Some((pass, moment)) = open(files, &name, asked, tell)? else {
            return Ok(None);
        };
        let held = Held {
            pass: Arc::new(pass),
            condition,
            in_use: passes.hold(),
        };
        let route = passes.route(track, &name, &moment);
        Ok(Some(Self {
            name,
            test,
            scope,
            highlights,
            unindexed,
            failures_before,
            route,
            wake: Arc::downgrade(&sender),
            at: Mutex::new(Some(At::new(held, moment, sender, has_news))),
            begins: Mutex::default(),
            turn: Mutex::default(),
            is_stopped: AtomicBool::new(false),
            room: Mutex::new(room),
            news,
            told: Mutex::new(Told::Nothing),
        }))
    }

    pub(super) fn highlights(&self) -> Vec<Highlight> {
        self.highlights.clone()
    }

    /// The fields that it reads and that could have an index.
    pub(super) fn unindexed(&self) -> Vec<String> {
        self.unindexed.clone()
    }

    /// The user looks at this offset now.
    pub(super) fn focus(&self, offset: u64) {
        // It has ended otherwise, and nobody looks at it.
        if let Some(at) = &*lock(&self.at) {
            at.held.pass.focus(offset);
        }
    }

    /// Its pass once more, the test, and the moment that both are about, for somebody who goes
    /// on when the view has ended. He needs no count, so the pass tests for him only what he
    /// asks for. One that has failed begins anew. The caller then starts the index of the
    /// container.
    ///
    /// The moment is the newest one. No later step reaches it.
    /// Nothing that is only kept in the view is listed there.
    ///
    /// # Errors
    ///
    /// `not_open` when the view has ended; those of
    /// [`PassThreads::open`](crate::files::PassThreads::open).
    pub(crate) fn again_at(&self, files: &Files, track: &Arc<Track>) -> Result<Again, Failure> {
        if let Some(file) = track.owner() {
            self.catch_up(files, (&file, track), true)?;
        }
        let (held, moment) = self.now()?;
        let test: Arc<dyn RecordTest> = Arc::<ByCondition>::clone(&self.test);
        let asked = Arc::clone(&test);
        // Without a lock: opening a pass can end others.
        let passes = files.passes();
        let pass = passes.open_at(track, &self.name, asked, &moment, Arc::new(|| ()))?;
        pass.stop_counting();
        Ok(Again {
            held: held.of(pass),
            test,
            moment,
        })
    }

    /// Changes when a search may have a new answer.
    pub(super) fn news(&self) -> watch::Receiver<()> {
        self.news.clone()
    }

    /// Why its pass, or a question about it, has failed.
    pub(super) fn failure_of(&self, track: &Track, error: Error) -> Failure {
        if matches!(error, Error::Fault) {
            return Failure::said(ErrorCode::Internal, files_texts::FAULT.clone());
        }
        track.failure_of_pass(error, self.failures_before)
    }
}

impl Held<Arc<Filtered>> {
    /// Looks for the rows that the filter lists. Blocks, and can test the new records on this
    /// thread: see [`RowSearch::new`].
    pub(super) fn rows(
        self,
        from: RowPlace,
        direction: Direction,
        inclusive: bool,
        cancel: &Cancel,
    ) -> Result<Held<Rows>, Error> {
        let search = RowSearch::new(&self.pass, from, direction, inclusive, cancel)?;
        Ok(Held {
            pass: Rows {
                search,
                _pass: self.pass,
            },
            condition: self.condition,
            in_use: self.in_use,
        })
    }
}

/// The rows of a filter at one moment, for a window. It holds the pass on its own: when the
/// view has gone on to a newer state, nobody else would be told what the old pass finds.
pub(super) struct Rows {
    pub search: RowSearch,
    _pass: Arc<Filtered>,
}

fn view_count(view: ViewId, count: Count) -> ViewCount {
    ViewCount {
        view,
        matched: count.matched,
        checked: count.checked,
        total: count.total,
        share: count.share,
        done: count.done,
        cancelled: false,
        skipped: count.too_large,
        broken: count.broken,
        elapsed: u64::try_from(count.elapsed.as_millis()).unwrap_or(u64::MAX),
        ticks: count.density,
        kinds: None,
        from_index: (count.from_index > 0.0).then_some(count.from_index),
    }
}

/// Whether a count says nothing that `old` did not. The time alone is no news.
fn is_same(new: &ViewCount, old: &ViewCount) -> bool {
    ViewCount {
        elapsed: old.elapsed,
        ..new.clone()
    } == *old
}

/// How often something is looked at that changes all the time.
pub(crate) struct Looks {
    last: Instant,
    interval: Duration,
}

impl Looks {
    /// The first look is due at once.
    pub fn new() -> Self {
        Self {
            last: Instant::now(),
            interval: Duration::ZERO,
        }
    }

    /// Returns when the next look is due, and counts it.
    pub async fn next(&mut self) {
        sleep_until(self.last + self.interval).await;
        self.last = Instant::now();
        self.interval = (self.interval * 3 / 2).clamp(FIRST_LOOK, LOOK_INTERVAL_MAX);
    }

    /// Something new has begun.
    pub fn begin_again(&mut self) {
        self.interval = FIRST_LOOK;
    }
}

/// When a tab may be told how far something is.
pub(crate) struct Pace {
    /// The last times at which it was told something, the latest one last.
    told_at: VecDeque<Instant>,
}

impl Pace {
    /// The first event is due at once.
    pub fn new() -> Self {
        Self {
            told_at: VecDeque::new(),
        }
    }

    /// From when on the next event is due. `None`: now. The last one, `is_last`,
    /// does not wait for its turn, only for the limit: a file that grows all the
    /// time has a last count again and again.
    pub fn due(&self, now: Instant, is_last: bool) -> Option<Instant> {
        let turn = self.told_at.back().map(|last| *last + EVENT_INTERVAL);
        let is_full = self.told_at.len() == EVENTS_MAX;
        let room = self.told_at.front().filter(|_| is_full);
        let room = room.map(|first| *first + EVENTS_TIME);
        let due = if is_last { room } else { turn.max(room) };
        due.filter(|due| *due > now)
    }

    pub fn told(&mut self, now: Instant) {
        if self.told_at.len() == EVENTS_MAX {
            self.told_at.pop_front();
        }
        self.told_at.push_back(now);
    }
}

/// The count that follows the answer to `view.open` at once. The caller holds the
/// hub since that answer.
pub(super) fn tell_first_count(tab: &Tab, view: &View) {
    let Some(filter) = &view.filter else { return };
    let is_late = filter.is_answered_late(&view.file.pending_now());
    let Ok(Seen {
        mut count,
        failure,
        rev,
        ..
    }) = filter.count(view.id)
    else {
        return;
    };
    // The task tells the reason.
    if failure.is_some() {
        end(&mut count);
    }
    // It is that of a state that is gone. The one of the new state follows.
    count.done &= !is_late;
    let told = Told::Count(count.clone(), rev);
    tell(tab, &mut lock(&filter.told), count, told);
}

/// Makes a count the last one of a pass that has failed. It can have been given up
/// just after its last chunk: then every record was tested, and it is done.
fn end(count: &mut ViewCount) {
    count.done = count.share >= 1.0;
    count.cancelled = !count.done;
}

/// Puts a count in line. The caller holds the hub.
fn tell(tab: &Tab, told: &mut Told, count: ViewCount, now: Told) {
    tab.tell(&Event::new(ServerEvent::ViewCount(count)));
    *told = now;
}

/// `cancel` for an answered `view.open`: stops the count of its view. When it is
/// done, or has ended before, this does nothing.
pub(super) fn stop_counts(files: &Files, tab: &Tab, request: u64) {
    let hub = files.hub();
    let views = hub.views_opened_by(tab, request);
    for view in &views {
        let Some(filter) = &view.filter else { continue };
        let mut told = lock(&filter.told);
        if matches!(*told, Told::Stopped(..) | Told::Failed) {
            continue;
        }
        let Ok(Seen {
            mut count,
            failure,
            rev,
            is_quiet,
            is_late,
            ..
        }) = filter.count(view.id)
        else {
            continue;
        };
        // The task tells that it is done, or has failed, if it has not yet. One that was done
        // before the last step is done again at once.
        if count.done || is_quiet || failure.is_some() {
            continue;
        }
        filter.stop_counting();
        count.cancelled = true;
        let stopped = Told::Stopped(count.clone(), (!is_late).then_some(rev));
        tell(tab, &mut told, count, stopped);
    }
    // Each can be the last one to hold its view, and that must not end here.
    drop(hub);
    drop(views);
}

/// Tells the tab how far the count of a view is, until the view ends.
pub(super) fn follow_count(files: &Files, tab: &Arc<Tab>, view: &Arc<View>) {
    if let Some(filter) = &view.filter {
        let (files, tab) = (files.clone(), Arc::clone(tab));
        let task = tell_counts(files, tab, Arc::downgrade(view), filter.news());
        tokio::spawn(task);
    }
}

/// What a look at a count was good for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    /// The tab knows everything now. `is_done` until the file grows.
    UpToDate { is_done: bool },
    /// There will be something to tell in a moment: a step was just made. News come then.
    Held,
    /// There is something to tell, but not before this moment.
    Later(Instant),
    /// Nothing will follow.
    End,
}

async fn tell_counts(files: Files, tab: Arc<Tab>, view: Weak<View>, mut news: watch::Receiver<()>) {
    let mut looks = Looks::new();
    let mut pace = Pace::new();
    pace.told(Instant::now());
    let mut held = None;
    loop {
        looks.next().await;
        news.mark_unchanged();
        let look = match view.upgrade() {
            Some(view) => follow_and_look(&files, &tab, &view, &mut pace, &mut held),
            None => Look::End,
        };
        let changed = match look {
            Look::UpToDate { is_done } => {
                if is_done {
                    looks.begin_again();
                }
                news.changed().await
            }
            Look::Held => news.changed().await,
            Look::Later(due) => tokio::select! {
                changed = news.changed() => changed,
                () = sleep_until(due) => Ok(()),
            },
            Look::End => return,
        };
        // The view has ended.
        if changed.is_err() {
            return;
        }
    }
}

/// The caller holds the view only for this. It goes on also when nothing more is told of the
/// count, so that an old state of the file does not stay with a view that nobody looks at.
/// `held`: when the tab is told something all the same, though nobody has looked at the last
/// step yet.
fn follow_and_look(
    files: &Files,
    tab: &Tab,
    view: &View,
    pace: &mut Pace,
    held: &mut Option<Instant>,
) -> Look {
    let Some(filter) = &view.filter else {
        return Look::End;
    };
    tell_held(files, tab, view, filter, pace, held);
    let Ok(reached) = filter.catch_up(files, (&view.file, &view.track), false) else {
        return Look::End;
    };
    let look = look_at_count(files, tab, view, pace);
    match look {
        Look::Held => {
            // No news may come for long: a look at large records takes seconds.
            let until = *held.get_or_insert_with(|| Instant::now() + HELD_MAX);
            return Look::Later(match reached {
                Reached::Later(due) => due.min(until),
                Reached::Newest => until,
            });
        }
        _ => *held = None,
    }
    match (look, reached) {
        (Look::UpToDate { .. }, Reached::Later(due)) => Look::Later(due),
        (Look::Later(look), Reached::Later(due)) => Look::Later(look.min(due)),
        (look, _) => look,
    }
}

/// Steps have come one after the other for so long, or a look at one takes so long, that the
/// tab is told where the count is, though it is not that of the newest state. Else it would
/// take the count from before for one that is done.
fn tell_held(
    files: &Files,
    tab: &Tab,
    view: &View,
    filter: &Filter,
    pace: &mut Pace,
    held: &mut Option<Instant>,
) {
    let now = Instant::now();
    if held.is_some_and(|until| until <= now)
        && let Ok(mut seen) = filter.count(view.id)
        && seen.failure.is_none()
    {
        *held = None;
        // Else the look at the step has just ended, and its count is told now.
        if seen.is_quiet || seen.rev < view.file.rev() {
            seen.count.done = false;
            if let Look::Later(due) = tell_count(files, tab, view, filter, seen, pace, now) {
                *held = Some(due);
            }
        }
    }
}

fn look_at_count(files: &Files, tab: &Tab, view: &View, pace: &mut Pace) -> Look {
    let Some(filter) = &view.filter else {
        return Look::End;
    };
    if *lock(&filter.told) == Told::Failed {
        return Look::UpToDate { is_done: false };
    }
    // An index from the cache is thrown away when it turns out not to fit, and
    // the pass can be the one that finds out.
    view.track.job().keep_indexing(files);
    let Ok(mut seen) = filter.count(view.id) else {
        return Look::End;
    };
    if let Some(error) = seen.failure.take() {
        tell_failure(files, tab, view, filter, seen, error);
        return Look::UpToDate { is_done: false };
    }
    if seen.is_quiet {
        // One edit is looked at in a moment, and no page sees that a count begins again.
        return Look::Held;
    }
    if seen.count.done {
        view.file.look_for_damage(view.track.job().path());
    }
    tell_count(files, tab, view, filter, seen, pace, Instant::now())
}

/// Tells a count that was asked for just now, if it is news and it is its turn.
fn tell_count(
    files: &Files,
    tab: &Tab,
    view: &View,
    filter: &Filter,
    seen: Seen,
    pace: &mut Pace,
    now: Instant,
) -> Look {
    let Seen {
        mut count,
        rev,
        is_late,
        ..
    } = seen;
    let is_done = count.done;
    let hub = files.hub();
    let mut told = lock(&filter.told);
    // The view can have been closed since the count was asked for.
    if !hub.has_view(view.id) {
        return Look::End;
    }
    let next = match &*told {
        Told::Failed => return Look::UpToDate { is_done: false },
        Told::Count(old, at) if *at == rev && is_same(&count, old) => {
            return Look::UpToDate { is_done };
        }
        Told::Stopped(old, at) => {
            count.cancelled = !is_done;
            // Only one count follows a step, so it must not be told with old numbers.
            if is_late || *at == Some(rev) {
                return Look::UpToDate { is_done: false };
            }
            let now = Told::Stopped(count.clone(), Some(rev));
            if is_same(&count, old) {
                *told = now;
                return Look::UpToDate { is_done: false };
            }
            now
        }
        Told::Nothing | Told::Count(..) => Told::Count(count.clone(), rev),
    };
    // A step was made just now, so this is not the last word. The step has woken the task.
    if is_done && view.file.rev() > rev {
        return Look::Held;
    }
    if let Some(due) = pace.due(now, is_done) {
        return Look::Later(due);
    }
    tell(tab, &mut told, count, next);
    pace.told(now);
    Look::UpToDate { is_done }
}

/// Tells that a pass has ended early: the last count, with `cancelled`, and then
/// why. When the file has changed, `file.changed` says that to all tabs.
fn tell_failure(files: &Files, tab: &Tab, view: &View, filter: &Filter, seen: Seen, error: Error) {
    let Seen { mut count, rev, .. } = seen;
    if matches!(error, Error::Changed) {
        files.check(&view.file);
    }
    let failure = filter.failure_of(&view.track, error);
    let hub = files.hub();
    let mut told = lock(&filter.told);
    if !hub.has_view(view.id) || matches!(*told, Told::Stopped(..)) {
        return;
    }
    let is_told = match &*told {
        Told::Failed | Told::Stopped(..) => true,
        // It stays, unless the pass went on after that because the file has grown, or a step
        // was made.
        Told::Count(old, at) => {
            old.cancelled
                || old.done && (old.checked, old.share, *at) == (count.checked, count.share, rev)
        }
        Told::Nothing => false,
    };
    if !is_told {
        end(&mut count);
        tell(tab, &mut told, count, Told::Failed);
    }
    *told = Told::Failed;
    if failure.code() != ErrorCode::Changed {
        tab.tell(&Event::new(ServerEvent::Error(ErrorReport {
            re: None,
            code: failure.code(),
            message: failure.message().to_owned(),
            view: Some(view.id),
            file: None,
            span: None,
            link: None,
        })));
    }
}

/// A bulk change of what a view counts now: its frozen set, the action, and as the label the
/// `where` of the view as JSON. Called while no other step can be made. Blocks.
///
/// # Errors
///
/// `counting`; `bad_request` for a view of all records; `change_refused` for an action that
/// cannot be read; those of [`Filter::counted`].
pub(super) fn bulk_step(
    view: &View,
    action: &BulkAction,
    cancel: &Cancel,
) -> Result<Step, Failure> {
    let Some(filter) = &view.filter else {
        // not a text: only a page with a fault asks for it
        return Err(bad_request("no filter"));
    };
    let action = action_of(action)?;
    let place = (&*view.file, &view.track);
    let counting = || Failure::said(ErrorCode::Counting, editing::STILL_COUNTING.clone());
    let files = view.file.files().ok_or_else(|| not_open(NotOpen::File))?;
    let (held, _) = filter
        .counted(&files, place, cancel)?
        .ok_or_else(counting)?;
    // The file can have grown since the count was looked at.
    let set = held.pass.freeze().ok_or_else(counting)?;
    let label = serde_json::to_string(&filter.scope).map_err(|_| Error::Fault)?;
    Ok(Step::Bulk {
        at: File::place(&view.track),
        set,
        action,
        label: label.into(),
    })
}

/// The action as the core takes it.
///
/// # Errors
///
/// `change_refused` for a path that cannot be read; `too_large`.
pub(super) fn action_of(action: &BulkAction) -> Result<Action, Failure> {
    let path = |text: &str| {
        let bytes = text.len() as u64;
        if bytes > CHANGE_TEXT_MAX_BYTES {
            let limit = CHANGE_TEXT_MAX_BYTES;
            return Err(Error::TooLarge { bytes, limit }.into());
        }
        let refused = |text: Text| Failure::said(ErrorCode::ChangeRefused, text);
        cond::field_path(text).map_err(|_| refused(filters::EXPECTED_FIELD_PATH.clone()))
    };
    Ok(match action {
        BulkAction::Set { path: at, text } => Action::Set {
            path: path(at)?,
            text: text.clone(),
        },
        BulkAction::Remove { path: at } => Action::Remove { path: path(at)? },
        BulkAction::Rename { path: at, to } => Action::Rename {
            path: path(at)?,
            to: to.clone(),
        },
        BulkAction::Delete {} => Action::Delete,
    })
}

#[cfg(test)]
mod tests {
    use bigjson_core::cond::{analyze, compile};
    use bigjson_core::kind::ContainerKind;
    use bigjson_core::overlay::changes::NewChange;
    use bigjson_core::record::RecordId as CoreId;
    use bigjson_core::truth::Truth;

    use super::*;
    use crate::browse::Access;
    use crate::files::PassThreads;
    use crate::files::conditions::Conditions;
    use crate::files::pending::pretend;
    use crate::folders::Folders;
    use crate::protocol::{ContainerPath, FileId, PathStep, StageFilter};
    use crate::server::testing::{Hooks, PassGate, runtime};
    use crate::session::requests::show;
    use crate::session::tab::{Call, Stops};
    use crate::session::tally::told_of;
    use futures_util::FutureExt;
    use serde_json::{Value, json};

    /// A filter without stages.
    fn chain_of(text: &str) -> Chain {
        let chain = Chain::of(text.to_owned(), Vec::new());
        chain.expect("it is short").expect("it is not blank")
    }

    /// The condition is there as long as the first value is.
    fn test_of(text: &str) -> (Placed, ByCondition) {
        let condition = compile(text).expect("it compiles");
        let list = List {
            tab: 1,
            file: FileId(1),
            container: ContainerPath(Vec::new()),
        };
        let room = Conditions::default().room(text, &chain_of(text), &list);
        let placed = room.expect("there is room").place(condition);
        let placed = placed.unwrap_or_else(|failure| panic!("{}", failure.message()));
        let test = ByCondition::new(&placed, None);
        (placed, test)
    }

    /// Open files with one of four lines, and a tab, without a server.
    struct Place {
        files: Files,
        work: Work,
        tab: Arc<Tab>,
        file: Arc<File>,
        requests: std::cell::Cell<u64>,
        gate: Option<PassGate>,
        _folder: tempfile::TempDir,
    }

    impl Place {
        /// Inside a runtime.
        fn new() -> Self {
            Self::with(None)
        }

        fn with(pass_gate: Option<PassGate>) -> Self {
            Self::of("1\n2\n3\n[4]\n", pass_gate)
        }

        fn of(content: &str, pass_gate: Option<PassGate>) -> Self {
            let hooks = Hooks {
                pass_gate,
                ..Hooks::default()
            };
            Self::made(content, hooks)
        }

        fn made(content: &str, hooks: Hooks) -> Self {
            let folder = tempfile::tempdir().expect("a temporary folder");
            let path = folder.path().join("a.jsonl");
            std::fs::write(&path, content).expect("it is written");
            let folders = Folders::under(&folder.path().join("data"), folder.path());
            let access = Access::new(&folders);
            let gate = hooks.pass_gate.clone();
            let hooks = Hooks {
                no_watcher: true,
                ..hooks
            };
            let work = Work::new();
            let files = Files::new(folders, access, false, work.clone(), hooks);
            let file = files.open(&path, None).expect("it opens");
            let tab = files.hub().add_tab().expect("it runs");
            Self {
                tab,
                files,
                work,
                file,
                requests: std::cell::Cell::new(0),
                gate,
                _folder: folder,
            }
        }

        fn call(&self) -> Arc<Call> {
            self.requests.set(self.requests.get() + 1);
            let call = self.tab.begin(self.requests.get(), Stops::AtOnce);
            call.expect("there is room")
        }

        async fn view(&self, call: &Call, text: &str) -> View {
            self.view_in(call, ContainerPath(Vec::new()), text).await
        }

        async fn compiled(
            &self,
            path: &ContainerPath,
            text: &str,
        ) -> Result<CompiledFilter, Failure> {
            self.compiled_of(path, chain_of(text)).await
        }

        async fn compiled_of(
            &self,
            path: &ContainerPath,
            chain: Chain,
        ) -> Result<CompiledFilter, Failure> {
            let list = List {
                tab: self.tab.id,
                file: self.file.id(),
                container: path.clone(),
            };
            CompiledFilter::new(&self.files, &self.work, chain, &list).await
        }

        async fn view_in(&self, call: &Call, path: ContainerPath, text: &str) -> View {
            self.view_of(call, path, chain_of(text)).await
        }

        async fn view_of(&self, call: &Call, path: ContainerPath, chain: Chain) -> View {
            let condition = self.compiled_of(&path, chain).await.expect("it compiles");
            let track = self.file.track(&path, &Cancel::new());
            let track = track.expect("a container");
            let moment = self.files.moment(&self.file, &track);
            let filter = Filter::open_at(&self.files, &track, condition, moment);
            let filter = filter.expect("a pass");
            let id = self.files.hub().new_view(&self.tab, &self.file);
            View {
                id: id.expect("there is room"),
                tab: self.tab.id,
                opened_by: call.id(),
                file: Arc::clone(&self.file),
                track,
                filter: Some(filter),
                hinted: std::sync::Mutex::default(),
            }
        }

        /// The next message for the tab, if there is one.
        fn message(&self) -> Option<Value> {
            let text = self.tab.next().now_or_never()?.expect("the tab is open");
            Some(serde_json::from_str(&text).expect("JSON"))
        }

        fn drain(&self) {
            while self.message().is_some() {}
        }

        async fn counted(&self, view: &View) -> ViewCount {
            let filter = view.filter.as_ref().expect("a filter");
            let until = Instant::now() + PATIENCE;
            loop {
                let count = filter.count(view.id).expect("it is open").count;
                if count.done {
                    return count;
                }
                assert!(Instant::now() < until, "the count does not end");
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        }
    }

    const PATIENCE: Duration = Duration::from_secs(20);

    fn in_runtime(test: impl Future<Output = ()>) {
        runtime().expect("a runtime").block_on(test);
    }

    #[test]
    fn the_first_count_follows_the_answer() {
        in_runtime(async {
            let place = Place::new();
            let call = place.call();
            let view = place.view(&call, ". > 1").await;
            place.drain();
            let (_view, is_wanted) = {
                let mut hub = place.files.hub();
                show(&mut hub, &place.tab, &call, view)
            };
            assert!(is_wanted);
            assert_eq!(place.message().expect("an answer")["re"], 1);
            // Nobody has looked at the count yet but the one who opened the view.
            let first = place.message().expect("a count");
            assert_eq!(first["ev"], "view.count");
        });
    }

    /// The first count says that it has ended early. The reason follows, and no second such count.
    #[test]
    fn a_fault_before_the_first_count_is_told() {
        in_runtime(async {
            let hooks = Hooks {
                pass_fault: true,
                ..Hooks::default()
            };
            let place = Place::made("1\n2\n", hooks);
            let call = place.call();
            let view = place.view(&call, ". > 1").await;
            let filter = view.filter.as_ref().expect("a filter");
            let until = Instant::now() + PATIENCE;
            while filter.count(view.id).expect("it is open").failure.is_none() {
                assert!(Instant::now() < until, "it does not fail");
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            place.drain();
            let (view, _) = show(&mut place.files.hub(), &place.tab, &call, view);
            assert_eq!(place.message().expect("an answer")["re"], 1);
            let count = place.message().expect("a count");
            assert_eq!(
                (&count["ev"], &count["cancelled"]),
                (&json!("view.count"), &json!(true))
            );
            // Now that it was read, another one would not take its place.
            let mut pace = Pace::new();
            for _ in 0..2 {
                follow_and_look(&place.files, &place.tab, &view, &mut pace, &mut None);
            }
            let error = place.message().expect("the reason");
            assert_eq!(
                (&error["ev"], &error["code"]),
                (&json!("error"), &json!("internal"))
            );
            assert_eq!(place.message(), None);
        });
    }

    /// A pass finds another file, and nobody watches the folder. So the disk is asked at once.
    #[test]
    fn a_pass_that_finds_another_file_has_it_looked_at() {
        in_runtime(async {
            let gate = PassGate::new();
            let place = Place::with(Some(gate.clone()));
            place
                .tab
                .is_greeted
                .store(true, std::sync::atomic::Ordering::Release);
            let call = place.call();
            let view = place.view(&call, ". > 1").await;
            let (view, _) = show(&mut place.files.hub(), &place.tab, &call, view);
            place.files.start(&place.file);
            let until = Instant::now() + PATIENCE;
            while !view.track.progress().done || view.track.job().is_being_indexed() {
                assert!(Instant::now() < until, "the index does not end");
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            place.drain();
            std::fs::write(place.file.path(), "5\n").expect("it is written");
            gate.open();
            follow_count(&place.files, &place.tab, &view);
            let until = Instant::now() + PATIENCE;
            let changed = loop {
                if let Some(changed) = events(&place, "file.changed").pop() {
                    break changed;
                }
                assert!(Instant::now() < until, "nobody has looked at the disk");
                tokio::time::sleep(Duration::from_millis(1)).await;
            };
            assert_eq!(changed["what"], "changed");
        });
    }

    /// It is not added, and not dropped under the lock of the hub.
    #[test]
    fn a_view_of_a_request_that_has_ended_is_given_back() {
        in_runtime(async {
            let place = Place::new();
            let call = place.call();
            let view = place.view(&call, ". > 1").await;
            let id = view.id;
            assert!(place.tab.stop(call.id()));
            let hub_was_free = {
                let mut hub = place.files.hub();
                let (view, is_wanted) = show(&mut hub, &place.tab, &call, view);
                assert!(!is_wanted && !hub.has_view(id));
                assert_eq!(place.files.passes().in_use(), 1, "it was dropped");
                drop(hub);
                drop(view);
                place.files.passes().in_use()
            };
            assert_eq!(hub_was_free, 0);
        });
    }

    #[test]
    fn a_closed_view_gives_its_pass_back_at_once() {
        in_runtime(async {
            let place = Place::new();
            let call = place.call();
            let view = place.view(&call, ". > 1").await;
            // A thread at work has the condition until the end of its chunk.
            place.counted(&view).await;
            let (view, _) = show(&mut place.files.hub(), &place.tab, &call, view);
            // `view` stands for a task that still looks at it.
            let ended = place.files.hub().remove_view(&place.tab, view.id);
            drop(ended.expect("it is open"));
            assert_eq!(place.files.passes().in_use(), 0);
            assert!(!place.files.conditions().has("filter:. > 1"));
        });
    }

    #[test]
    fn a_count_is_told_once_and_only_to_an_open_view() {
        in_runtime(async {
            let place = Place::new();
            let call = place.call();
            let view = place.view(&call, ". > 1").await;
            let done = place.counted(&view).await;
            let (view, _) = show(&mut place.files.hub(), &place.tab, &call, view);
            let filter = view.filter.as_ref().expect("a filter");
            let mut pace = Pace::new();
            let now = Instant::now();
            pace.told(now);
            let mut tell = |count: &ViewCount| {
                place.drain();
                let (files, tab) = (&place.files, &place.tab);
                let seen = seen(count.clone());
                let look = tell_count(files, tab, &view, filter, seen, &mut pace, now);
                let is_told = std::iter::from_fn(|| place.message());
                let is_told = is_told.filter(|message| message["ev"] == "view.count");
                (look, is_told.count())
            };
            // `show` has told it. That it took longer is no news.
            let later = ViewCount {
                elapsed: done.elapsed + 5,
                ..done.clone()
            };
            assert_eq!(tell(&later), (Look::UpToDate { is_done: true }, 0));
            // The file has grown.
            let more = ViewCount {
                checked: 5,
                done: false,
                ..done.clone()
            };
            assert_eq!(tell(&more), (Look::Later(now + EVENT_INTERVAL), 0));
            // The last one does not wait for its turn.
            let last = ViewCount { checked: 5, ..done };
            assert_eq!(tell(&last), (Look::UpToDate { is_done: true }, 1));
            // It was closed after the count was asked for.
            let ended = place.files.hub().remove_view(&place.tab, view.id);
            let last = ViewCount { checked: 6, ..last };
            assert_eq!(tell(&last), (Look::End, 0));
            drop(ended);
        });
    }

    /// Whether the pass had failed before the view was answered, or fails after it.
    #[test]
    fn a_failed_pass_has_one_last_count() {
        in_runtime(async {
            // Else the pass could be done before it fails.
            let place = Place::with(Some(PassGate::new()));
            for is_early in [true, false] {
                let call = place.call();
                let view = place.view(&call, ". > 1").await;
                let forget = |view: &View| place.files.passes().forget(&view.track);
                if is_early {
                    forget(&view);
                }
                let (view, _) = show(&mut place.files.hub(), &place.tab, &call, view);
                // Read at once: in line, a newer count would replace the older.
                let mut messages: Vec<Value> = std::iter::from_fn(|| place.message()).collect();
                let first = messages
                    .iter()
                    .find(|message| message["ev"] == "view.count");
                let first = first.expect("the first count");
                assert_eq!(first["cancelled"] == true, is_early, "{first}");
                if !is_early {
                    forget(&view);
                }
                let mut pace = Pace::new();
                for _ in 0..2 {
                    let look = look_at_count(&place.files, &place.tab, &view, &mut pace);
                    assert_eq!(look, Look::UpToDate { is_done: false });
                    messages.extend(std::iter::from_fn(|| place.message()));
                }
                let of_view = |message: &&Value| message["view"] == view.id.0;
                let last: Vec<&Value> = messages
                    .iter()
                    .filter(|message| of_view(message) && message["cancelled"] == true)
                    .collect();
                assert_eq!(last.len(), 1, "early: {is_early}, {last:?}");
            }
        });
    }

    /// A count of the file as it was opened.
    fn seen(count: ViewCount) -> Seen {
        Seen {
            count,
            bytes: 0,
            failure: None,
            rev: 0,
            is_quiet: false,
            is_late: false,
        }
    }

    fn events(place: &Place, name: &str) -> Vec<Value> {
        let messages = std::iter::from_fn(|| place.message());
        messages.filter(|message| message["ev"] == name).collect()
    }

    /// It has all that was asked for.
    #[test]
    fn a_count_that_is_done_stays_when_the_file_changes() {
        in_runtime(async {
            let place = Place::new();
            for is_told in [true, false] {
                let call = place.call();
                let view = place.view(&call, ". > 1").await;
                if is_told {
                    place.counted(&view).await;
                }
                let (view, _) = show(&mut place.files.hub(), &place.tab, &call, view);
                // Else it ends after the first count, and nobody has looked again.
                place.counted(&view).await;
                let mut all = events(&place, "view.count");
                place.files.passes().forget(&view.track);
                let mut pace = Pace::new();
                look_at_count(&place.files, &place.tab, &view, &mut pace);
                all.extend(events(&place, "view.count"));
                let last = all.last().expect("a count");
                assert_eq!((&last["done"], &last["checked"]), (&true.into(), &4.into()));
                assert!(
                    all.iter().all(|count| count["cancelled"] != true),
                    "{all:?}"
                );
                let done = all.iter().filter(|count| count["done"] == true);
                assert_eq!(done.count(), 1, "{all:?}");
            }
        });
    }

    /// The pass went on after that, and nobody has said how far.
    #[test]
    fn a_count_that_was_done_before_the_file_grew_has_a_last_one() {
        in_runtime(async {
            let place = Place::new();
            let call = place.call();
            let view = place.view(&call, ". > 1").await;
            let done = place.counted(&view).await;
            let (view, _) = show(&mut place.files.hub(), &place.tab, &call, view);
            let filter = view.filter.as_ref().expect("a filter");
            for (checked, share, told) in [(4, 1.0, 0), (5, 1.0, 1), (4, 0.8, 1)] {
                place.drain();
                *lock(&filter.told) = Told::Count(done.clone(), 0);
                let count = ViewCount {
                    checked,
                    share,
                    done: false,
                    ..done.clone()
                };
                let seen = seen(count);
                tell_failure(&place.files, &place.tab, &view, filter, seen, Error::Fault);
                let counts = events(&place, "view.count");
                assert_eq!(counts.len(), told, "{checked}, {share}: {counts:?}");
                let has_ended = counts
                    .iter()
                    .all(|count| (count["cancelled"] == true) == (share < 1.0));
                assert!(has_ended, "{checked}, {share}: {counts:?}");
            }
        });
    }

    /// Every record was tested, though the result is gone again.
    #[test]
    fn a_first_count_can_be_done_in_a_pass_that_was_given_up() {
        in_runtime(async {
            let place = Place::new();
            let call = place.call();
            let view = place.view(&call, ". > 1").await;
            place.counted(&view).await;
            place.files.passes().forget(&view.track);
            show(&mut place.files.hub(), &place.tab, &call, view);
            let counts = events(&place, "view.count");
            let first = counts.first().expect("a count");
            assert_eq!(first["done"], true, "{first}");
            assert!(first["cancelled"] != true, "{first}");
        });
    }

    #[test]
    fn a_count_that_the_user_has_stopped_tells_no_fault() {
        in_runtime(async {
            let place = Place::new();
            let call = place.call();
            let view = place.view(&call, ". > 1").await;
            let (view, _) = show(&mut place.files.hub(), &place.tab, &call, view);
            let filter = view.filter.as_ref().expect("a filter");
            for (is_stopped, errors) in [(true, 0), (false, 1)] {
                place.drain();
                let seen = filter.count(view.id).expect("it is open");
                *lock(&filter.told) = if is_stopped {
                    Told::Stopped(seen.count.clone(), Some(seen.rev))
                } else {
                    Told::Nothing
                };
                tell_failure(&place.files, &place.tab, &view, filter, seen, Error::Fault);
                assert_eq!(events(&place, "error").len(), errors);
            }
        });
    }

    fn change(place: &Place, step: Step) {
        let made = place
            .files
            .change(place.file.id(), |_| Ok(step), |_| (), &Cancel::new());
        made.expect("it is made");
    }

    /// A change of the first line, `1`.
    fn first_line(place: &Place, text: &str) {
        change(
            place,
            Step::Add {
                at: File::place(&place.file.track(&all(), &Cancel::new()).expect("the file")),
                record: Some(CoreId::File(0)),
                change: NewChange::Replace {
                    text: text.to_owned(),
                },
            },
        );
    }

    fn all() -> ContainerPath {
        ContainerPath(Vec::new())
    }

    fn go_on(place: &Place, view: &View) -> Reached {
        let filter = view.filter.as_ref().expect("a filter");
        let reached = filter.catch_up(&place.files, (&view.file, &view.track), true);
        reached.expect("it is open")
    }

    /// The ids of all rows of a view, each with whether it is only kept.
    async fn rows(view: &View) -> Vec<(String, bool)> {
        let filter = view.filter.as_ref().expect("a filter");
        let (held, _) = filter.now().expect("it is open");
        let start = RowPlace::File(bigjson_core::container::Place::Offset(0));
        let mut rows = held
            .rows(start, Direction::Forward, true, &Cancel::new())
            .expect("rows");
        let mut all = Vec::new();
        let until = Instant::now() + PATIENCE;
        loop {
            let found = rows.pass.search.next(100, &Cancel::new()).expect("rows");
            all.extend(
                found
                    .rows
                    .iter()
                    .map(|row| (row.id().to_string(), row.is_kept)),
            );
            if found.end == bigjson_core::container::End::End {
                return all;
            }
            assert!(Instant::now() < until, "the rows do not come");
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }

    /// Whoever only holds a view must not hold every state that the file ever had, also when
    /// nobody counts for it or looks at it, and when none of its chunks is ever tested.
    #[test]
    fn the_states_between_go_away() {
        for is_held in [false, true] {
            in_runtime(async {
                let gate = PassGate::new();
                if !is_held {
                    gate.open();
                }
                let place = Place::with(Some(gate.clone()));
                let mut views = Vec::new();
                for text in [". > 1", ". > 2"] {
                    let call = place.call();
                    let view = place.view(&call, text).await;
                    let (view, _) = show(&mut place.files.hub(), &place.tab, &call, view);
                    follow_count(&place.files, &place.tab, &view);
                    views.push((view, call));
                }
                let filter = views[1].0.filter.as_ref().expect("a filter");
                filter.stop_counting();
                let state = || Arc::downgrade(&place.file.pending_now().overlay);
                let mut states = vec![state()];
                first_line(&place, "7");
                for step in 1..300 {
                    // So that the others get on between.
                    tokio::task::yield_now().await;
                    change(
                        &place,
                        if step % 2 == 1 {
                            Step::Undo
                        } else {
                            Step::Redo
                        },
                    );
                    states.push(state());
                }
                states.pop();
                let until = Instant::now() + PATIENCE;
                let is_there = |state: &Weak<_>| state.strong_count() > 0;
                let rev = |view: &View| view.filter.as_ref().and_then(Filter::rev);
                while states.iter().any(is_there)
                    || views.iter().any(|(view, _)| rev(view) != Some(300))
                {
                    let left = states.iter().filter(|state| is_there(state)).count();
                    assert!(Instant::now() < until, "{left} old states are still there");
                    place.drain();
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
                gate.open();
            });
        }
    }

    /// Two views have one filter. The one that comes later finds the pass of the other one,
    /// which then has to know what the first one has listed.
    #[test]
    fn what_a_view_has_listed_is_known_to_all() {
        in_runtime(async {
            let place = Place::new();
            let (one, other) = (place.call(), place.call());
            let one = place.view(&one, ". > 1").await;
            let other = place.view(&other, ". > 1").await;
            place.counted(&one).await;
            first_line(&place, "7");
            assert_eq!(go_on(&place, &one), Reached::Newest);
            assert_eq!(rows(&one).await[0], ("0".to_owned(), false));
            first_line(&place, "0");
            assert_eq!(go_on(&place, &other), Reached::Newest);
            assert_eq!(go_on(&place, &one), Reached::Newest);
            for view in [&one, &other] {
                assert_eq!(rows(view).await[0], ("0".to_owned(), true));
            }
        });
    }

    /// A step comes between the opening of the pass and the answer. The view has listed
    /// nothing till then, and its first count is not the last word.
    #[test]
    fn a_view_begins_with_its_answer() {
        in_runtime(async {
            let place = Place::new();
            let call = place.call();
            let view = place.view(&call, ". >= 1").await;
            place.counted(&view).await;
            first_line(&place, "0");
            place.drain();
            let (view, _) = show(&mut place.files.hub(), &place.tab, &call, view);
            let first = events(&place, "view.count");
            assert_eq!(first[0]["done"], false, "{first:?}");
            assert_eq!(go_on(&place, &view), Reached::Newest);
            let rows = rows(&view).await;
            assert_eq!(rows[0], ("2".to_owned(), false), "{rows:?}");
        });
    }

    /// A count that is done is that of the newest state, or the page would take it for that.
    #[test]
    fn an_old_count_is_not_told_as_done() {
        in_runtime(async {
            let place = Place::new();
            let call = place.call();
            let view = place.view(&call, ". > 1").await;
            place.counted(&view).await;
            let (view, _) = show(&mut place.files.hub(), &place.tab, &call, view);
            let filter = view.filter.as_ref().expect("a filter");
            *lock(&filter.told) = Told::Nothing;
            place.drain();
            pretend(&place.file, 1, 1);
            let mut pace = Pace::new();
            let look = look_at_count(&place.files, &place.tab, &view, &mut pace);
            assert_eq!(look, Look::Held);
            assert!(events(&place, "view.count").is_empty());
            pretend(&place.file, 0, 0);
            let look = look_at_count(&place.files, &place.tab, &view, &mut pace);
            assert_eq!(look, Look::UpToDate { is_done: true });
            assert_eq!(events(&place, "view.count").len(), 1);
        });
    }

    /// Nobody counts, and the view has gone on without the window. Then only the hold of the
    /// window tells it that something was found.
    #[test]
    fn a_window_hears_of_the_pass_that_its_view_has_left() {
        in_runtime(async {
            let gate = PassGate::new();
            let place = Place::with(Some(gate.clone()));
            let view = place.view(&place.call(), ". > 1").await;
            let filter = view.filter.as_ref().expect("a filter");
            filter.stop_counting();
            let mut news = filter.news();
            let (held, _) = filter.now().expect("it is open");
            let start = RowPlace::File(bigjson_core::container::Place::Offset(0));
            let mut rows = held
                .rows(start, Direction::Forward, true, &Cancel::new())
                .expect("rows");
            let mut next = || rows.pass.search.next(100, &Cancel::new()).expect("rows");
            assert!(next().rows.is_empty(), "the gate is shut");
            first_line(&place, "7");
            assert_eq!(go_on(&place, &view), Reached::Newest);
            gate.open();
            let mut found = Vec::new();
            loop {
                let part = next();
                found.extend(part.rows.iter().map(|row| row.id().to_string()));
                if part.end == bigjson_core::container::End::End {
                    break;
                }
                let told = tokio::time::timeout(PATIENCE, news.changed()).await;
                told.expect("nobody has told it").expect("the view is open");
            }
            // As it was when the window began.
            assert_eq!(found, ["2", "4"]);
        });
    }

    /// Step after step, and no count that is done was the last word for half a second.
    #[test]
    fn a_page_hears_something_between_steps() {
        in_runtime(async {
            let place = Place::new();
            let call = place.call();
            let view = place.view(&call, ". > 1").await;
            place.counted(&view).await;
            let (view, _) = show(&mut place.files.hub(), &place.tab, &call, view);
            let filter = view.filter.as_ref().expect("a filter");
            first_line(&place, "7");
            assert_eq!(go_on(&place, &view), Reached::Newest);
            first_line(&place, "8");
            place.drain();
            for (wait, told) in [(HELD_MAX, 0), (Duration::ZERO, 1)] {
                let mut held = Some(Instant::now() + wait);
                let mut pace = Pace::new();
                tell_held(
                    &place.files,
                    &place.tab,
                    &view,
                    filter,
                    &mut pace,
                    &mut held,
                );
                assert_eq!(held.is_none(), told == 1);
                let counts = events(&place, "view.count");
                assert_eq!(counts.len(), told, "after {wait:?}");
                assert!(counts.iter().all(|count| count["done"] == false));
            }
            // The look has ended in this moment, so the count that is done is told next.
            assert_eq!(go_on(&place, &view), Reached::Newest);
            place.counted(&view).await;
            let mut held = Some(Instant::now());
            tell_held(
                &place.files,
                &place.tab,
                &view,
                filter,
                &mut Pace::new(),
                &mut held,
            );
            assert!(held.is_none() && events(&place, "view.count").is_empty());
        });
    }

    /// A view whose count is done and told, and threads that all wait for a disk that hangs: no
    /// look at a step comes to its end.
    async fn with_a_disk_that_hangs() -> (Place, Arc<View>, PassGate) {
        let gate = PassGate::new();
        gate.open();
        let threads = crate::files::threads();
        let line = format!("7{}\n", " ".repeat((4 << 20) - 2));
        let place = Place::of(&line.repeat(2 * threads), Some(gate.clone()));
        let call = place.call();
        let view = place.view(&call, ". > 1").await;
        place.counted(&view).await;
        let (view, _) = show(&mut place.files.hub(), &place.tab, &call, view);
        gate.close();
        let other = place.view(&place.call(), ". > 2").await;
        let (other, _) = show(&mut place.files.hub(), &place.tab, &place.call(), other);
        let until = Instant::now() + PATIENCE;
        while gate.waiting() < threads {
            assert!(Instant::now() < until, "the threads do not come");
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        drop(other);
        place.drain();
        (place, view, gate)
    }

    /// The count from before is not right any more, and no news say so.
    #[test]
    fn a_long_look_at_a_step_does_not_leave_the_old_count() {
        in_runtime(async {
            let (place, view, gate) = with_a_disk_that_hangs().await;
            first_line(&place, "0");
            // No page sees that a count begins again for a moment.
            let look =
                follow_and_look(&place.files, &place.tab, &view, &mut Pace::new(), &mut None);
            assert!(matches!(look, Look::Later(_)), "{look:?}");
            assert!(events(&place, "view.count").is_empty());
            follow_count(&place.files, &place.tab, &view);
            let until = Instant::now() + PATIENCE;
            let count = loop {
                let mut counts = events(&place, "view.count").into_iter();
                if let Some(count) = counts.find(|count| count["view"] == view.id.0) {
                    break count;
                }
                assert!(Instant::now() < until, "it stands as if it were right");
                tokio::time::sleep(Duration::from_millis(1)).await;
            };
            assert_eq!(count["done"], false);
            gate.open();
        });
    }

    fn above_one() -> Chain {
        chain_of(". > 1")
    }

    /// The same, and a search beside it.
    fn above_one_with_a_seven() -> Chain {
        let search = StageFilter {
            text: "7".to_owned(),
            rest: false,
            search: true,
            search_in: None,
        };
        let chain = Chain::of(". > 1".to_owned(), vec![search]);
        chain.expect("it is short").expect("it is not blank")
    }

    /// A view of which one chunk is counted, another one that shares its pass, and threads that
    /// hang. They do so as long as the last one is held: it keeps the pass from before a step.
    async fn with_one_chunk(chain: fn() -> Chain) -> (Place, Arc<View>, Arc<Call>, View, Shown) {
        let threads = crate::files::threads();
        let gate = PassGate::new();
        gate.let_through(1);
        let line = format!("7{}\n", " ".repeat((4 << 20) - 2));
        let place = Place::of(&line.repeat(2 * threads), Some(gate.clone()));
        let call = place.call();
        let view = place.view_of(&call, all(), chain()).await;
        let (view, _) = show(&mut place.files.hub(), &place.tab, &call, view);
        let other = place.view_of(&place.call(), all(), chain()).await;
        let filter = view.filter.as_ref().expect("a filter");
        let until = Instant::now() + PATIENCE;
        // The index too: the total that it tells is news.
        let is_ready = || {
            let count = filter.count(view.id).expect("it is open").count;
            gate.waiting() == threads && count.checked == 1 && count.total.is_some()
        };
        while !is_ready() {
            assert!(Instant::now() < until, "the threads do not come");
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        let before = filter.now().expect("it is open");
        (place, view, call, other, before)
    }

    /// Each record gets this text, whichever is counted.
    fn all_lines(place: &Place, text: &str) {
        let size = std::fs::metadata(place.file.path()).expect("it is there");
        for at in (0..size.len()).step_by(4 << 20) {
            change(
                place,
                Step::Add {
                    at: File::place(&place.file.track(&all(), &Cancel::new()).expect("the file")),
                    record: Some(CoreId::File(at)),
                    change: NewChange::Replace {
                        text: text.to_owned(),
                    },
                },
            );
        }
    }

    /// A record before the first one.
    fn one_more(place: &Place) {
        change(
            place,
            Step::Add {
                at: File::place(&place.file.track(&all(), &Cancel::new()).expect("the file")),
                record: None,
                change: NewChange::Insert {
                    text: "9".to_owned(),
                },
            },
        );
    }

    /// The counts that the tab is told until the count has no old numbers any more.
    async fn told_until_right(
        place: &Place,
        view: &View,
        held: &mut Option<Instant>,
    ) -> Vec<Value> {
        let filter = view.filter.as_ref().expect("a filter");
        let until = Instant::now() + PATIENCE;
        loop {
            let is_late = filter.count(view.id).expect("it is open").is_late;
            follow_and_look(&place.files, &place.tab, view, &mut Pace::new(), held);
            if !is_late {
                return events(place, "view.count");
            }
            assert!(Instant::now() < until, "nobody looks at the step");
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }

    /// No thread has looked at the step yet: the numbers from before are not told as those of
    /// the new state, because the right ones would not follow.
    #[test]
    fn a_stopped_count_has_no_old_numbers_after_a_step() {
        in_runtime(async {
            // What is told after each step: the records that are counted, and those that match.
            type Case = (&'static str, fn() -> Chain, fn(&Place), Option<(u64, u64)>);
            let steps: [Case; 4] = [
                (
                    "no match",
                    above_one,
                    |place| all_lines(place, "0"),
                    Some((1, 0)),
                ),
                (
                    "still a match",
                    above_one,
                    |place| all_lines(place, "8"),
                    None,
                ),
                ("one more", above_one, one_more, Some((2, 2))),
                (
                    "no match of the search",
                    above_one_with_a_seven,
                    |place| all_lines(place, "8"),
                    Some((1, 0)),
                ),
            ];
            for (what, chain, make, expected) in steps {
                let (place, view, call, other, before) = with_one_chunk(chain).await;
                stop_counts(&place.files, &place.tab, call.id());
                place.drain();
                make(&place);
                for view in [&view, &other] {
                    assert_eq!(go_on(&place, view), Reached::Newest);
                }
                let mut held = None;
                follow_and_look(&place.files, &place.tab, &view, &mut Pace::new(), &mut held);
                assert_eq!(events(&place, "view.count"), [Value::Null; 0], "{what}");
                drop(before);
                let told = told_until_right(&place, &view, &mut held).await;
                let numbers = |count: &Value| (count["checked"].clone(), count["matched"].clone());
                let expected = expected.map(|(checked, matched)| (json!(checked), json!(matched)));
                let told_numbers: Vec<_> = told.iter().map(numbers).collect();
                assert_eq!(told_numbers, Vec::from_iter(expected), "{what}");
                assert!(told.iter().all(|count| count["cancelled"] == true));

                // The other view counts on, and that is not told here.
                place.gate.as_ref().expect("a gate").open();
                place.files.start_track(&other.track);
                place.counted(&other).await;
                follow_and_look(&place.files, &place.tab, &view, &mut Pace::new(), &mut held);
                assert_eq!(events(&place, "view.count"), [Value::Null; 0], "{what}");
            }
        });
    }

    /// The user stops the count just after a step.
    #[test]
    fn a_count_that_is_stopped_with_old_numbers_is_put_right() {
        in_runtime(async {
            let (place, view, call, other, before) = with_one_chunk(above_one).await;
            drop(other);
            all_lines(&place, "0");
            assert_eq!(go_on(&place, &view), Reached::Newest);
            place.drain();
            stop_counts(&place.files, &place.tab, call.id());
            let told = events(&place, "view.count");
            assert_eq!((told.len(), &told[0]["matched"]), (1, &json!(1)));
            drop(before);
            let told = told_until_right(&place, &view, &mut None).await;
            assert_eq!((told.len(), &told[0]["matched"]), (1, &json!(0)));
            assert_eq!(told[0]["cancelled"], true);
        });
    }

    /// A view has counted all and is on its way: it has left the state from which somebody else
    /// comes, and the file is further already. Nobody reads the file again for that.
    #[test]
    fn a_filter_goes_on_from_wherever_another_one_is() {
        in_runtime(async {
            let gate = PassGate::new();
            gate.open();
            let place = Place::of("1\n2\n3\n", Some(gate.clone()));
            let view = place.view(&place.call(), ". > 1").await;
            place.files.start_track(&view.track);
            place.counted(&view).await;
            let read = gate.read();
            gate.close();
            let go_on_as = async |text: &str| {
                let filter = place.compiled(&all(), text).await.expect("it compiles");
                let opened = Filter::go_on(&place.files, &view.track, filter, None);
                opened.expect("there are threads")
            };
            first_line(&place, "5");
            go_on(&place, &view);
            first_line(&place, "6");
            let filter = go_on_as(". > 1").await.expect("the view has counted all");
            assert_eq!((filter.rev(), place.file.rev()), (Some(1), 2));
            let reached = filter.catch_up(&place.files, (&view.file, &view.track), true);
            assert_eq!(reached.expect("it is open"), Reached::Newest);
            let until = Instant::now() + PATIENCE;
            loop {
                let seen = filter.count(ViewId(0)).expect("it is open");
                if seen.count.done {
                    assert_eq!((seen.rev, seen.count.matched), (2, 3));
                    break;
                }
                assert!(Instant::now() < until, "it reads the file again");
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            assert_eq!(gate.read(), read);
            drop(filter);

            // The gate is closed, so this one has begun and counted nothing.
            let _begun = place.view(&place.call(), ". > 2").await;
            assert!(go_on_as(". > 2").await.is_none(), "nothing is counted");
            let filter = view.filter.as_ref().expect("a filter");
            assert_eq!(filter.route_moments(), 1);
            filter.end();
            assert_eq!(
                filter.route_moments(),
                0,
                "it still holds a state of the file"
            );
            assert!(go_on_as(". > 1").await.is_none(), "the view has ended");
        });
    }

    /// A step comes while a file of a tally is counted: its row does not show the numbers from
    /// before as those of the new state.
    #[test]
    fn a_tally_tells_no_old_numbers_after_a_step() {
        in_runtime(async {
            let (place, view, _, other, before) = with_one_chunk(above_one).await;
            drop(other);
            let filter = view.filter.as_ref().expect("a filter");
            let told = || {
                let seen = filter.count(view.id).expect("it is open");
                let told = told_of(place.file.id(), &seen, place.file.rev());
                told.map(|count| (count.rev, count.checked, count.matched, count.done))
            };
            assert_eq!(told(), Some((0, 1, 1, false)));
            all_lines(&place, "0");
            assert_eq!(go_on(&place, &view), Reached::Newest);
            assert_eq!(told(), None);
            drop(before);
            let until = Instant::now() + PATIENCE;
            let first = loop {
                if let Some(first) = told() {
                    break first;
                }
                assert!(Instant::now() < until, "nobody looks at the step");
                tokio::time::sleep(Duration::from_millis(1)).await;
            };
            assert_eq!((first.0, first.2), (place.file.rev(), 0));
        });
    }

    /// Whoever waits for the count holds the steps of the file.
    #[test]
    fn a_bulk_change_that_waits_can_be_stopped() {
        in_runtime(async {
            let (place, view, gate) = with_a_disk_that_hangs().await;
            first_line(&place, "0");
            let (cancel, files) = (Cancel::new(), place.files.clone());
            let (sender, ended) = std::sync::mpsc::channel();
            let signal = cancel.clone();
            std::thread::spawn(move || {
                let filter = view.filter.as_ref().expect("a filter");
                let counted = filter.counted(&files, (&view.file, &view.track), &signal);
                let _ = sender.send(counted.map(|_| ()).map_err(|error| error.code()));
            });
            cancel.cancel();
            let ended = ended.recv_timeout(PATIENCE);
            gate.open();
            assert_eq!(ended, Ok(Err(ErrorCode::Cancelled)));
        });
    }

    /// The step is told under the hub, so nobody knows its state while that is held.
    #[test]
    fn a_state_is_known_only_when_it_is_told() {
        in_runtime(async {
            let place = Place::new();
            let view = Arc::new(place.view(&place.call(), ". > 1").await);
            let (sender, ended) = std::sync::mpsc::channel();
            {
                let _hub = place.files.hub();
                let (files, view) = (place.files.clone(), Arc::clone(&view));
                std::thread::spawn(move || {
                    let filter = view.filter.as_ref().expect("a filter");
                    let reached = filter.catch_up(&files, (&view.file, &view.track), true);
                    let _ = sender.send(reached.is_ok());
                });
                let moment = Duration::from_millis(200);
                assert!(
                    ended.recv_timeout(moment).is_err(),
                    "it has not asked the hub"
                );
            }
            assert_eq!(ended.recv_timeout(PATIENCE), Ok(true));
        });
    }

    /// The count needs its time, and still a window does not wait for it for long.
    #[test]
    fn a_window_waits_for_the_newest_state_only_for_a_moment() {
        in_runtime(async {
            let place = Place::with(Some(PassGate::new()));
            let view = place.view(&place.call(), ". > 1").await;
            let filter = view.filter.as_ref().expect("a filter");
            // Nothing is counted, so each pass gets more time than the one before.
            for number in 0..12 {
                first_line(&place, &number.to_string());
                go_on(&place, &view);
            }
            first_line(&place, "77");
            let waits = filter.catch_up(&place.files, (&view.file, &view.track), false);
            let Ok(Reached::Later(due)) = waits else {
                panic!("it goes on at once: {waits:?}");
            };
            assert!(due > Instant::now() + 2 * PATIENCE, "it is not long enough");
            let newest = filter.newest(&place.files, &view);
            let (_, moment) = tokio::time::timeout(PATIENCE, newest)
                .await
                .expect("it waits as long as the count")
                .expect("it is open");
            assert_eq!(moment.rev, place.file.rev());
        });
    }

    #[test]
    fn no_step_is_late_after_a_count_was_stopped() {
        in_runtime(async {
            let place = Place::with(Some(PassGate::new()));
            let view = place.view(&place.call(), ". > 1").await;
            let filter = view.filter.as_ref().expect("a filter");
            filter.stop_counting();
            for number in 0..12 {
                first_line(&place, &number.to_string());
                let reached = filter.catch_up(&place.files, (&view.file, &view.track), false);
                assert_eq!(reached.expect("it is open"), Reached::Newest);
            }
        });
    }

    /// The user stops the count while a thread takes the view to a new state: the pass that
    /// is told of it is gone in the same moment.
    #[test]
    fn a_count_that_is_stopped_on_the_way_stays_stopped() {
        in_runtime(async {
            // A thread can take a chunk before the new pass is told, but not all of them.
            let chunks = 3 * crate::files::threads();
            let line = format!("7{}\n", " ".repeat((4 << 20) - 2));
            let place = Place::of(&line.repeat(chunks), Some(PassGate::new()));
            let view = place.view(&place.call(), ". > 1").await;
            let filter = view.filter.as_ref().expect("a filter");
            // Only the note, without a word to the pass.
            filter
                .is_stopped
                .store(true, std::sync::atomic::Ordering::Release);
            first_line(&place, "8");
            assert_eq!(go_on(&place, &view), Reached::Newest);
            assert_eq!(filter.rev(), Some(1));
            place.gate.as_ref().expect("a gate").open();
            // This one is counted, and takes turns with every other one.
            let other = place.view(&place.call(), ". > 2").await;
            place.files.start_track(&other.track);
            place.counted(&other).await;
            let count = filter.count(view.id).expect("it is open").count;
            assert!(count.checked < chunks as u64, "{count:?}");
        });
    }

    /// Whoever asks for the state of a file waits until the tabs have been told of it.
    #[test]
    fn no_state_is_known_before_it_is_told() {
        in_runtime(async {
            let place = Place::new();
            let hub = place.files.hub();
            let (sender, receiver) = std::sync::mpsc::channel();
            let (files, file) = (place.files.clone(), Arc::clone(&place.file));
            std::thread::spawn(move || sender.send(files.state_of(&file).rev));
            // As a step does it: the state first, and then the tabs.
            pretend(&place.file, 1, 1);
            let early = receiver.recv_timeout(Duration::from_millis(200));
            assert!(early.is_err(), "{early:?}");
            pretend(&place.file, 2, 2);
            drop(hub);
            assert_eq!(receiver.recv_timeout(PATIENCE), Ok(2));
        });
    }

    /// Looks for the condition when it is dropped.
    struct Probe(Arc<Slot>, Arc<Mutex<bool>>);

    impl Drop for Probe {
        fn drop(&mut self) {
            *lock(&self.1) = self.0.with(|_| ()).is_some();
        }
    }

    #[test]
    fn a_condition_outlives_its_pass() {
        let (condition, _) = test_of("a = 1");
        let was_there = Arc::new(Mutex::new(false));
        drop(Held {
            pass: Probe(condition.slot(), Arc::clone(&was_there)),
            condition,
            in_use: PassThreads::new(Work::new()).hold(),
        });
        drop(ChunkEnd);
        assert!(*lock(&was_there));
    }

    #[test]
    fn a_name_has_no_blanks_around_it() {
        in_runtime(async {
            let place = Place::new();
            let path = ContainerPath(Vec::new());
            let text = "\u{feff}\u{a0} . > 1\n\u{3000}";
            let filter = place.compiled(&path, text).await.expect("it compiles");
            assert_eq!(filter.name, "filter:. > 1");
            // The language does not call this one a blank.
            assert!(place.compiled(&path, ". > 1\u{85}").await.is_err());
        });
    }

    /// Nothing tells the passes that a container was closed.
    #[test]
    fn the_results_of_a_closed_list_are_dropped() {
        in_runtime(async {
            let place = Place::new();
            let call = place.call();
            let path = ContainerPath(vec![PathStep::Key("6".to_owned())]);
            let view = place.view_in(&call, path, ". > 1").await;
            place.files.start_track(&view.track);
            assert_eq!(place.counted(&view).await.checked, 1);
            let kept = Arc::downgrade(&slot_of(&view));
            drop(view);
            is_dropped(&kept).await;
        });
    }

    /// The thread that has tested the last chunk lets go of its test only after
    /// the count is known.
    async fn is_dropped(kept: &Weak<Slot>) {
        let until = Instant::now() + PATIENCE;
        while kept.strong_count() > 0 {
            assert!(Instant::now() < until, "the result is still there");
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }

    fn slot_of(view: &View) -> Arc<Slot> {
        let filter = view.filter.as_ref().expect("a filter");
        let at = lock(&filter.at);
        at.as_ref().expect("it is open").held.condition.slot()
    }

    #[test]
    fn the_results_of_a_closed_file_are_dropped() {
        in_runtime(async {
            let place = Place::new();
            let call = place.call();
            let view = place.view(&call, ". > 1").await;
            place.counted(&view).await;
            let kept = Arc::downgrade(&slot_of(&view));
            drop(view);
            assert!(kept.upgrade().is_some(), "the result was not kept");
            // Somebody holds the file a moment longer.
            let file = Arc::clone(&place.file);
            place.files.close(file.id()).expect("it is open");
            is_dropped(&kept).await;
        });
    }

    /// The passes keep the result of a filter that is closed, without its
    /// condition. One that is opened again gets a new one.
    #[test]
    fn a_closed_filter_keeps_no_condition() {
        in_runtime(async {
            let place = Place::new();
            let call = place.call();
            let first = place.view(&call, ". > 1").await;
            place.counted(&first).await;
            let conditions = place.files.conditions();
            // Another one with the same text shares it.
            let second = place.view(&call, " . > 1 ").await;
            drop(first);
            assert!(conditions.has("filter:. > 1"));
            drop(second);
            assert!(!conditions.has("filter:. > 1"));

            let again = place.view(&call, ". > 1").await;
            let filter = again.filter.as_ref().expect("a filter");
            let count = filter.count(again.id).expect("it is open").count;
            assert!(count.done && count.matched == 2, "the result was not kept");
            // It also tests what is new with the new condition.
            let path = place.file.path();
            let mut lines = std::fs::OpenOptions::new().append(true).open(path);
            let lines = lines.as_mut().expect("the file is there");
            std::io::Write::write_all(lines, b"4\n").expect("it is written");
            place.files.check(&place.file);
            let until = Instant::now() + PATIENCE;
            while place.counted(&again).await.matched != 3 {
                assert!(Instant::now() < until, "the new line is not tested");
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        });
    }

    #[test]
    fn a_condition_is_a_record_test() {
        let with_text = Candidate {
            text: Some(b"{\"a\":1}"),
            bytes: 7,
            number: Some(2),
            key: Some("k"),
        };
        let without = Candidate {
            text: None,
            bytes: 70_000_000,
            ..with_text
        };
        for (text, needs_number, truths) in [
            ("$line > 1", true, [Truth::True, Truth::True]),
            ("a = 1", false, [Truth::True, Truth::Unknown]),
            ("$bytes > 5", false, [Truth::True, Truth::True]),
            ("$bytes > 7", false, [Truth::False, Truth::True]),
            ("$key == \"k\"", false, [Truth::True, Truth::True]),
        ] {
            let (_placed, test) = test_of(text);
            assert_eq!(test.needs_number(), needs_number, "{text}");
            for (candidate, truth) in [with_text, without].iter().zip(truths) {
                let verdict = test.test(candidate, &Cancel::new()).expect("a verdict");
                assert_eq!(verdict.truth, truth, "{text}, {candidate:?}");
            }
        }
        let (_placed, test) = test_of("a = 1");
        let verdict = test.test(&with_text, &Cancel::new());
        assert_eq!(verdict.expect("a verdict").valid, Some(true));
        let other = Candidate {
            number: Some(1),
            key: Some("j"),
            ..with_text
        };
        for text in ["$line > 1", "$key == \"k\""] {
            let (_placed, test) = test_of(text);
            let verdict = test.test(&other, &Cancel::new());
            assert_eq!(verdict.expect("a verdict").truth, Truth::False, "{text}");
        }
        let (placed, test) = test_of("a == \"needle\"");
        assert!(test.cannot_match(b"{\"a\":\"hay\"}"));
        assert!(!test.cannot_match(b"{\"a\":\"needle\"}"));
        // Its last view is closed.
        drop((ChunkEnd, placed));
        assert!(!test.cannot_match(b"{\"a\":\"hay\"}"));
        let verdict = test.test(&with_text, &Cancel::new());
        assert!(matches!(verdict, Err(Error::Cancelled)));
    }

    /// When an index has answered for a chunk, only a few records are read, without a walk
    /// through the chunk that would end.
    #[test]
    fn a_condition_does_not_stay_with_a_thread() {
        let (placed, test) = test_of("a == \"needle\"");
        let text: &[u8] = b"{\"a\":\"needle\"}";
        let record = Candidate {
            text: Some(text),
            bytes: text.len() as u64,
            number: Some(1),
            key: None,
        };
        assert!(!test.cannot_match(text));
        let verdict = test.test(&record, &Cancel::new());
        assert_eq!(verdict.expect("a verdict").truth, Truth::True);
        // Its last view is closed.
        drop(placed);
        let verdict = test.test(&record, &Cancel::new());
        assert!(matches!(verdict, Err(Error::Cancelled)));
    }

    /// In a walk, the thread takes the condition once for all records. To take it for each
    /// of them makes a filter several times slower.
    #[test]
    fn a_thread_keeps_a_condition_through_a_walk() {
        in_runtime(async {
            let place = Place::new();
            let path = ContainerPath(Vec::new());
            let track = place.file.track(&path, &Cancel::new()).expect("the file");
            let (placed, test) = test_of("a == \"needle\"");
            let mut placed = Some(placed);
            let (cancel, alone) = (Cancel::new(), Mutex::new(()));
            let how = Walk {
                cancel: &cancel,
                alone: &alone,
                long: &bigjson_core::container::LongRecords::default(),
            };
            let mut kept = Vec::new();
            let chunk = track.chunk(0).expect("a chunk");
            let walked = track.walk(&chunk, how, &mut |_| {
                kept.push(test.cannot_match(b"{}"));
                // Nobody else has it from now on.
                drop(placed.take());
                Ok(())
            });
            assert_eq!(walked.expect("it is read"), 4);
            assert_eq!(kept, [true; 4]);
            assert!(!test.cannot_match(b"{}"), "it stays after the walk");
        });
    }

    #[test]
    fn blank_is_what_the_language_calls_blank() {
        let blanks = (0..=0xffff).filter_map(char::from_u32);
        let mut count = 0;
        for character in blanks.filter(|one| one.is_whitespace() || *one == '\u{feff}') {
            let text = character.to_string();
            let analysis = analyze(&text, 0, ContainerKind::List, None);
            let is_none = analysis.tokens.is_empty() && analysis.error.is_none();
            assert_eq!(is_blank(&text), is_none, "{character:?}");
            count += usize::from(is_none);
        }
        assert!(count > 20, "{count}");
        assert!(is_blank("") && is_blank(" \t\n"));
        assert!(!is_blank(" a ") && !is_blank("\u{200b}"));
    }

    /// The most events in any second.
    fn most_in_a_second(told: &[Instant]) -> usize {
        let from = |at: usize| {
            let first = told[at];
            let in_a_second = told[at..].iter();
            in_a_second
                .take_while(|time| time.duration_since(first) < Duration::from_secs(1))
                .count()
        };
        (0..told.len()).map(from).max().unwrap_or(0)
    }

    #[test]
    fn a_count_waits_for_its_turn() {
        let begun = Instant::now();
        // For news every other millisecond, for ten seconds. In the second case
        // the file grows all the time, so each third count is a last one.
        for last_every in [usize::MAX, 3] {
            let mut pace = Pace::new();
            let mut told = Vec::new();
            for step in 0..5_000 {
                let now = begun + Duration::from_millis(2 * step as u64);
                let is_last = step % last_every == 1;
                match pace.due(now, is_last) {
                    None => {
                        pace.told(now);
                        told.push(now);
                    }
                    Some(due) => assert!(due > now && due <= now + EVENTS_TIME),
                }
            }
            // One more is allowed for a count that the user stops.
            let most = most_in_a_second(&told);
            assert!(most < PROGRESS_EVENTS_PER_SECOND as usize, "{most}");
            // And they do not stop.
            assert!(told.len() >= 50, "{}", told.len());
        }
        let mut pace = Pace::new();
        pace.told(begun);
        assert_eq!(pace.due(begun, true), None);
        assert_eq!(pace.due(begun, false), Some(begun + EVENT_INTERVAL));
    }
}
