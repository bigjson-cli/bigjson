//! The filter of a view: its condition as the test of a pass, and the count that
//! its tab is told.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{self, Condition, Content, MetaField, Subject};
use bigjson_core::container::{Chunk, Container, Direction, Walk};
use bigjson_core::error::Error;
use bigjson_core::limits::PROGRESS_EVENTS_PER_SECOND;
use bigjson_core::overlay::changes::Step;
use bigjson_core::pass::{Answered, Candidate, Count, Filtered, News, RecordTest, Search, Verdict};
use tokio::sync::watch;
use tokio::time::{Instant, sleep_until};

use super::chain::Chain;
use super::tab::{Event, Tab};
use crate::failure::Failure;
use crate::files::conditions::{ChunkEnd, List, Placed, Room, Slot};
use crate::files::indexes::Reader;
use crate::files::{Files, InUse, NotOpen, Track, View, is_walking, lock, not_open};
use crate::protocol::BulkAction;
use crate::protocol::{ErrorCode, ErrorReport, Highlight, ServerEvent, ViewCount, ViewId};
use crate::server::work::Work;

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
    room: Room,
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
        // Before it is compiled: that is what takes the memory.
        let room = files.conditions().room(&name, &chain, list)?;
        let condition = match room.find() {
            Some(condition) => condition,
            None => room.place(work.compile_chain(chain).await?)?,
        };
        Ok(Self {
            name,
            condition,
            room,
        })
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
    /// These three name its pass: see [`again`](Self::again).
    name: String,
    test: Arc<ByCondition>,
    rev: u64,
    highlights: Vec<Highlight>,
    /// See [`View::unindexed`](crate::protocol::View::unindexed).
    unindexed: Vec<String>,
    /// How often the index had failed before the pass was opened.
    failures_before: u64,
    /// The hold on its pass. `None` once the view has ended.
    held: Mutex<Option<Held<Filtered>>>,
    /// The room of its condition, as long as `held`.
    room: Mutex<Option<Room>>,
    /// Changes when the pass may have a new answer. Closed when the view has
    /// ended.
    news: watch::Receiver<()>,
    /// Changed only under the hub.
    told: Mutex<Told>,
}

/// A part of a pass that keeps it going, and is counted.
///
/// The condition is dropped after `pass`, which stops the pass if nobody else needs
/// it. The other way round, a thread at work would miss the condition in a pass that
/// nobody has stopped: a fault, and the result would not be kept.
pub(crate) struct Held<T> {
    pub pass: T,
    condition: Placed,
    in_use: InUse,
}

/// What the tab was told about the count.
#[derive(Clone, Debug, PartialEq)]
enum Told {
    Nothing,
    /// This one, which may be done.
    Count(ViewCount),
    /// That it has ended early, with `cancelled`: the user has stopped it, or the
    /// pass has failed. No count follows.
    End {
        is_stopped: bool,
    },
}

impl Filter {
    /// Opens a pass. The caller then starts the index of the container.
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
        let CompiledFilter {
            name,
            condition,
            room,
        } = filter;
        let highlights = condition
            .condition()
            .highlights()
            .iter()
            .map(highlight)
            .collect();
        let (sender, news) = watch::channel(());
        // It owns nothing but the sender, so nothing that a pass calls or drops
        // comes back to it.
        let tell: News = Arc::new(move || {
            sender.send_replace(());
        });
        let passes = files.passes();
        let test = Arc::new(ByCondition::new(&condition, files.reader_for(track)));
        let asked = Arc::<ByCondition>::clone(&test);
        let unindexed = files.unindexed(track, condition.condition().reads());
        let failures_before = track.index_failures();
        let held = Held {
            pass: passes.open(track, &name, asked, rev, tell)?,
            condition,
            in_use: passes.hold(),
        };
        Ok(Self {
            name,
            test,
            rev,
            highlights,
            unindexed,
            failures_before,
            held: Mutex::new(Some(held)),
            room: Mutex::new(Some(room)),
            news,
            told: Mutex::new(Told::Nothing),
        })
    }

    pub(super) fn highlights(&self) -> Vec<Highlight> {
        self.highlights.clone()
    }

    /// The fields that it reads and that could have an index.
    pub(super) fn unindexed(&self) -> Vec<String> {
        self.unindexed.clone()
    }

    /// The view has ended. Its pass stops, unless others need it.
    pub(crate) fn end(&self) {
        let held = lock(&self.held).take();
        drop(held);
        let room = lock(&self.room).take();
        drop(room);
    }

    fn with<T>(&self, question: impl FnOnce(&Filtered) -> T) -> Result<T, Failure> {
        let held = lock(&self.held);
        let held = held.as_ref().ok_or_else(|| not_open(NotOpen::List))?;
        Ok(question(&held.pass))
    }

    /// The same for something that keeps the pass going on its own.
    fn part<T>(&self, part: impl FnOnce(&Filtered) -> T) -> Result<Held<T>, Failure> {
        let held = lock(&self.held);
        let held = held.as_ref().ok_or_else(|| not_open(NotOpen::List))?;
        Ok(Held {
            pass: part(&held.pass),
            condition: held.condition.clone(),
            in_use: held.in_use.clone(),
        })
    }

    /// The user looks at this offset now.
    pub(super) fn focus(&self, offset: u64) {
        // It has ended otherwise, and nobody looks at it.
        let _ = self.with(|filtered| filtered.focus(offset));
    }

    /// Looks for matches. See [`Filtered::search`].
    pub(super) fn search(
        &self,
        from: u64,
        direction: Direction,
        inclusive: bool,
    ) -> Result<Held<Search>, Failure> {
        self.part(|filtered| filtered.search(from, direction, inclusive))
    }

    /// Its pass once more, and the test, for somebody who goes on when the view has
    /// ended. He needs no count, so the pass tests for him only what he asks for. One
    /// that has failed begins anew. The caller then starts the index of the container.
    ///
    /// # Errors
    ///
    /// `not_open` when the view has ended; those of
    /// [`PassThreads::open`](crate::files::PassThreads::open).
    pub(crate) fn again(
        &self,
        files: &Files,
        track: &Arc<Track>,
    ) -> Result<(Held<Filtered>, Arc<dyn RecordTest>), Failure> {
        // Not under the lock: opening a pass can end others.
        let (condition, in_use) = {
            let held = lock(&self.held);
            let held = held.as_ref().ok_or_else(|| not_open(NotOpen::List))?;
            (held.condition.clone(), held.in_use.clone())
        };
        let test: Arc<dyn RecordTest> = Arc::<ByCondition>::clone(&self.test);
        let asked = Arc::clone(&test);
        let passes = files.passes();
        let pass = passes.open(track, &self.name, asked, self.rev, Arc::new(|| ()))?;
        pass.stop_counting();
        let held = Held {
            pass,
            condition,
            in_use,
        };
        Ok((held, test))
    }

    /// Changes when a search may have a new answer.
    pub(super) fn news(&self) -> watch::Receiver<()> {
        self.news.clone()
    }

    /// Why its pass, or a question about it, has failed.
    pub(super) fn failure_of(&self, track: &Track, error: Error) -> Failure {
        track.failure_of_pass(error, self.failures_before)
    }

    /// The count at this moment, and why the pass has ended early, if it has.
    fn count(&self, view: ViewId) -> Result<(ViewCount, Option<Error>), Failure> {
        self.with(|filtered| {
            let failure = filtered.failure();
            (view_count(view, filtered.count()), failure)
        })
    }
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
    let Ok((mut count, failure)) = filter.count(view.id) else {
        return;
    };
    // The task tells the reason.
    if failure.is_some() {
        end(&mut count);
    }
    tell(tab, &mut lock(&filter.told), count);
}

/// Makes a count the last one of a pass that has failed. It can have been given up
/// just after its last chunk: then every record was tested, and it is done.
fn end(count: &mut ViewCount) {
    count.done = count.share >= 1.0;
    count.cancelled = !count.done;
}

/// Puts a count in line. The caller holds the hub.
fn tell(tab: &Tab, told: &mut Told, count: ViewCount) {
    tab.tell(&Event::new(ServerEvent::ViewCount(count.clone())));
    *told = if count.cancelled {
        Told::End { is_stopped: false }
    } else {
        Told::Count(count)
    };
}

/// `cancel` for an answered `view.open`: stops the count of its view. When it is
/// done, or has ended before, this does nothing.
pub(super) fn stop_counts(files: &Files, tab: &Tab, request: u64) {
    let hub = files.hub();
    let views = hub.views_opened_by(tab, request);
    for view in &views {
        let Some(filter) = &view.filter else { continue };
        let mut told = lock(&filter.told);
        if matches!(*told, Told::End { .. }) {
            continue;
        }
        let Ok((mut count, failure)) = filter.count(view.id) else {
            continue;
        };
        // The task tells that it is done, or has failed, if it has not yet.
        if count.done || failure.is_some() {
            continue;
        }
        let _ = filter.with(Filtered::stop_counting);
        count.cancelled = true;
        tell(tab, &mut told, count);
        *told = Told::End { is_stopped: true };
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
    /// There is something to tell, but not before this moment.
    Later(Instant),
    /// Nothing will follow.
    End,
}

async fn tell_counts(files: Files, tab: Arc<Tab>, view: Weak<View>, mut news: watch::Receiver<()>) {
    let mut looks = Looks::new();
    let mut pace = Pace::new();
    pace.told(Instant::now());
    loop {
        looks.next().await;
        news.mark_unchanged();
        let look = match view.upgrade() {
            Some(view) => look_at_count(&files, &tab, &view, &mut pace),
            None => Look::End,
        };
        let changed = match look {
            Look::UpToDate { is_done } => {
                if is_done {
                    looks.begin_again();
                }
                news.changed().await
            }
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

/// The caller holds the view only for this.
fn look_at_count(files: &Files, tab: &Tab, view: &View, pace: &mut Pace) -> Look {
    let Some(filter) = &view.filter else {
        return Look::End;
    };
    // An index from the cache is thrown away when it turns out not to fit, and
    // the pass can be the one that finds out.
    view.track.job().keep_indexing(files);
    let Ok((count, failure)) = filter.count(view.id) else {
        return Look::End;
    };
    if let Some(error) = failure {
        tell_failure(files, tab, view, filter, count, error);
        return Look::End;
    }
    if count.done {
        view.file.look_for_damage(view.track.job().path());
    }
    tell_count(files, tab, view, filter, count, pace, Instant::now())
}

/// Tells a count that was asked for just now, if it is news and it is its turn.
fn tell_count(
    files: &Files,
    tab: &Tab,
    view: &View,
    filter: &Filter,
    count: ViewCount,
    pace: &mut Pace,
    now: Instant,
) -> Look {
    let is_done = count.done;
    let hub = files.hub();
    let mut told = lock(&filter.told);
    // The view can have been closed since the count was asked for.
    if !hub.has_view(view.id) || matches!(*told, Told::End { .. }) {
        return Look::End;
    }
    if matches!(&*told, Told::Count(old) if is_same(&count, old)) {
        return Look::UpToDate { is_done };
    }
    if let Some(due) = pace.due(now, is_done) {
        return Look::Later(due);
    }
    tell(tab, &mut told, count);
    pace.told(now);
    Look::UpToDate { is_done }
}

/// Tells that a pass has ended early: the last count, with `cancelled`, and then
/// why. When the file has changed, `file.changed` says that to all tabs.
fn tell_failure(
    files: &Files,
    tab: &Tab,
    view: &View,
    filter: &Filter,
    mut count: ViewCount,
    error: Error,
) {
    if matches!(error, Error::Changed) {
        files.check(&view.file);
    }
    let failure = filter.failure_of(&view.track, error);
    let hub = files.hub();
    let mut told = lock(&filter.told);
    if !hub.has_view(view.id) || *told == (Told::End { is_stopped: true }) {
        return;
    }
    let is_told = match &*told {
        Told::End { .. } => true,
        // It stays, unless the pass went on after that because the file has grown.
        Told::Count(old) => old.done && (old.checked, old.share) == (count.checked, count.share),
        Told::Nothing => false,
    };
    if !is_told {
        end(&mut count);
        tell(tab, &mut told, count);
    }
    *told = Told::End { is_stopped: false };
    if failure.code != ErrorCode::Changed {
        tab.tell(&Event::new(ServerEvent::Error(ErrorReport {
            re: None,
            code: failure.code,
            message: failure.message,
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
/// `counting`; `change_refused` for a view of all records or an action that cannot be read.
#[allow(dead_code, reason = "package f1 calls it")]
pub(super) fn bulk_step(
    _view: &View,
    _action: &BulkAction,
    _cancel: &Cancel,
) -> Result<Step, Failure> {
    Err(Failure::not_yet())
}

#[cfg(test)]
mod tests {
    use bigjson_core::cond::{analyze, compile};
    use bigjson_core::kind::ContainerKind;
    use bigjson_core::truth::Truth;

    use super::*;
    use crate::browse::Access;
    use crate::files::conditions::Conditions;
    use crate::files::{File, PassThreads};
    use crate::folders::Folders;
    use crate::protocol::{ContainerPath, FileId, PathStep};
    use crate::server::testing::{Hooks, PassGate, runtime};
    use crate::session::requests::show;
    use crate::session::tab::{Call, Stops};
    use futures_util::FutureExt;
    use serde_json::Value;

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
        let placed = placed.unwrap_or_else(|failure| panic!("{}", failure.message));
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
        _folder: tempfile::TempDir,
    }

    impl Place {
        /// Inside a runtime.
        fn new() -> Self {
            Self::with(None)
        }

        fn with(pass_gate: Option<PassGate>) -> Self {
            let folder = tempfile::tempdir().expect("a temporary folder");
            let path = folder.path().join("a.jsonl");
            std::fs::write(&path, "1\n2\n3\n[4]\n").expect("it is written");
            let folders = Folders::under(&folder.path().join("data"), folder.path());
            let access = Access::new(&[], &folders).expect("no roots");
            let hooks = Hooks {
                no_watcher: true,
                pass_gate,
                ..Hooks::default()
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
            let list = List {
                tab: self.tab.id,
                file: self.file.id(),
                container: path.clone(),
            };
            CompiledFilter::new(&self.files, &self.work, chain_of(text), &list).await
        }

        async fn view_in(&self, call: &Call, path: ContainerPath, text: &str) -> View {
            let condition = self.compiled(&path, text).await.expect("it compiles");
            let track = self.file.track(&path, &Cancel::new());
            let track = track.expect("a container");
            let filter = Filter::open(&self.files, &track, condition, 0).expect("a pass");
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
                let (count, _) = filter.count(view.id).expect("it is open");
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
                let look = tell_count(files, tab, &view, filter, count.clone(), &mut pace, now);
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
                    assert_eq!(look, Look::End);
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
                *lock(&filter.told) = Told::Count(done.clone());
                let count = ViewCount {
                    checked,
                    share,
                    done: false,
                    ..done.clone()
                };
                tell_failure(&place.files, &place.tab, &view, filter, count, Error::Fault);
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
                *lock(&filter.told) = Told::End { is_stopped };
                let (count, _) = filter.count(view.id).expect("it is open");
                tell_failure(&place.files, &place.tab, &view, filter, count, Error::Fault);
                assert_eq!(events(&place, "error").len(), errors);
            }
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
        let held = lock(&filter.held);
        held.as_ref().expect("it is open").condition.slot()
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
            let (count, _) = filter.count(again.id).expect("it is open");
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
