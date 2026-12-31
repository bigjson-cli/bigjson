//! What the server has to say to a tab, and which of its requests have not
//! ended.
//!
//! **A request ends once.** It stands in the table of the tab until somebody
//! takes it out: its own work, a `cancel`, or the end of its view. Only that one
//! sends its last message. What the others still have to say is dropped.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use axum::extract::ws::Utf8Bytes;
use bigjson_core::cancel::Cancel;
use bigjson_core::limits::{MESSAGE_MAX_BYTES, TOUCHED_IDS_MAX};
use bigjson_text::{files, format, sessions};
use serde::Serialize;
use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore, watch};
use tokio::task::JoinHandle;

use crate::failure::Failure;
use crate::files::{File, NotOpen, lock, not_open};
use crate::protocol::{
    AnswerMessage, ChangesUpdated, ErrorCode, ErrorReport, FieldIndexInfo, FileChange, FileChanged,
    FileId, IndexState, RecordId, ServerEvent, TallyCounts, ViewId,
};
use crate::server::work::internal;

/// Bytes that may wait for a slow tab before its next request is read or worked
/// on. An answer that is being made is still added.
const ROOM_BYTES: usize = 8 * 1024 * 1024;

/// Requests of one tab that work at the same time, for each [`Kind`]. Those that
/// wait for an index or a profile do not count.
const WORKING_MAX: usize = 8;

/// Requests of one tab that have not ended, the waiting ones included.
const OPEN_MAX: usize = 256;

/// What a request spends its time on. The kinds do not wait for each other: a
/// drive that hangs, or a record of many gigabytes, must not hold up scrolling.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Kind {
    Window,
    /// A record, or the way to a container.
    Record,
    Folder,
    Prefs,
    Open,
    /// A step of changes. It can wait for the one of another tab.
    Step,
    /// Showing a file in its folder. One at a time.
    Show,
}

/// One browser tab.
pub(crate) struct Tab {
    pub id: u64,
    /// Whether it has had its answer to `hello`. Events are for a page that
    /// knows what is open.
    pub is_greeted: AtomicBool,
    outbox: Mutex<Outbox>,
    /// Something is in the outbox, or it was closed.
    news: Notify,
    load: watch::Sender<Load>,
    calls: Mutex<Calls>,
    /// One for each [`Kind`].
    turns: [Arc<Semaphore>; 7],
    /// Its tally. Whoever tells of one holds this.
    tally: watch::Sender<TallyNow>,
    last_tally: AtomicU64,
    /// Its task. Whoever begins or ends one holds this until the one before has ended.
    pub tally_task: tokio::sync::Mutex<Option<JoinHandle<()>>>,
    /// See [`news_of_files`](Self::news_of_files).
    files: watch::Sender<()>,
}

/// Which `tally.open` of a tab counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TallyNow {
    /// The number of the newest one that has begun.
    number: u64,
    is_open: bool,
}

impl TallyNow {
    pub fn is(self, number: u64) -> bool {
        self.is_open && self.number == number
    }
}

/// What a tab costs at a moment. Both numbers change under one lock: a request
/// that is no longer at work has its answer in the bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Load {
    /// Bytes of messages that were put in line and not sent.
    pub unsent_bytes: usize,
    /// Requests that have their [`Turn`].
    pub working: usize,
    /// Views, windows and exports that hold a pass. Counted for all tabs
    /// together, so it is 0 for one tab.
    pub passes: usize,
}

/// A request at work. It is dropped after the answer was put in line.
pub(crate) struct Turn<'a> {
    tab: &'a Tab,
    _permit: Option<OwnedSemaphorePermit>,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.tab.load.send_modify(|load| load.working -= 1);
    }
}

#[derive(Default)]
struct Outbox {
    messages: VecDeque<Line>,
    is_closed: bool,
}

/// A message in line.
enum Line {
    /// Always sent.
    Fixed(Utf8Bytes),
    /// Taken back when a newer one makes it useless.
    Event(Event),
}

#[derive(Default)]
struct Calls {
    last: u64,
    open: HashMap<u64, Arc<Call>>,
}

/// A request that was read.
pub(crate) struct Call {
    serial: u64,
    /// The `id` that the page gave it.
    id: u64,
    /// The state of its file that the page knew when it sent the request. `None`: none that is
    /// known here.
    seen: OnceLock<Weak<File>>,
    stops: Stops,
    /// What it ends with, apart from its tab.
    holder: Mutex<Option<Holder>>,
    /// Set when nobody needs the work any more.
    pub cancel: Cancel,
    has_ended: watch::Sender<bool>,
}

/// What `cancel` and the end of its tab do to a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stops {
    /// `cancel` does nothing.
    Never,
    /// It is answered with `cancelled`, and its work is dropped.
    AtOnce,
    /// Its work is told, and gives the one answer: it knows what was done already.
    WhenItCan,
    /// The same, but the end of the tab does not stop it: a save goes on when the page is
    /// loaded again.
    WhenItCanAndOnlyIfTold,
}

/// Something without which a request makes no sense.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Holder {
    /// For `view.window`.
    View(ViewId),
    /// The file as it is open now: it also ends when it is read again. For
    /// `export`, which goes on without its view.
    File(FileId),
    /// The file in whatever state. For `file.reload`.
    AnyStateOf(FileId),
}

impl Call {
    pub fn id(&self) -> u64 {
        self.id
    }

    /// The page has seen records of this state of the file. Said once, when the request came:
    /// the view can be closed before the work begins.
    pub fn note_seen(&self, file: &Arc<File>) {
        let _ = self.seen.set(Arc::downgrade(file));
    }

    /// Whether the page has seen just this state. After the file was read again there is
    /// another one, whatever views the tab has by now.
    pub fn has_seen(&self, file: &File) -> bool {
        let seen = self.seen.get();
        seen.is_some_and(|seen| std::ptr::eq(seen.as_ptr(), file))
    }

    /// The request ends with this. The caller holds the hub, so that it cannot
    /// end in between.
    pub fn end_with(&self, holder: Holder) {
        *lock(&self.holder) = Some(holder);
    }

    /// Only the requests that make a step can be stopped in this way.
    fn is_step(&self) -> bool {
        self.stops == Stops::WhenItCan
    }

    fn is_export(&self) -> bool {
        matches!(*lock(&self.holder), Some(Holder::File(_)))
    }

    /// Returns when the last message of the request was put in line.
    pub async fn ended(&self) {
        // The sender is in `self`, so this waits for the value only.
        let _ = self.has_ended.subscribe().wait_for(|ended| *ended).await;
    }
}

impl Tab {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            is_greeted: AtomicBool::new(false),
            outbox: Mutex::default(),
            news: Notify::new(),
            load: watch::Sender::new(Load::default()),
            calls: Mutex::default(),
            turns: std::array::from_fn(|kind| {
                let is_show = kind == Kind::Show as usize;
                Arc::new(Semaphore::new(if is_show { 1 } else { WORKING_MAX }))
            }),
            tally: watch::Sender::default(),
            last_tally: AtomicU64::new(0),
            tally_task: tokio::sync::Mutex::default(),
            files: watch::Sender::default(),
        }
    }

    // ---------------------------------------------------------------- tallies

    /// The number for a `tally.open` that was read. The newer one wins, however long it takes
    /// to read the filter of the other.
    pub fn new_tally(&self) -> u64 {
        self.last_tally.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Ends the tally that runs: nothing is told of it from now on. This one is not open when a
    /// newer one has begun already.
    pub fn begin_tally(&self, number: u64) -> watch::Receiver<TallyNow> {
        self.tally.send_if_modified(|now| {
            let is_newest = now.number < number;
            if is_newest {
                *now = TallyNow {
                    number,
                    is_open: true,
                };
            }
            is_newest
        });
        self.tally.subscribe()
    }

    /// `false` when it had ended already.
    pub fn end_tally(&self, number: u64) -> bool {
        self.tally.send_if_modified(|now| {
            let is_this = now.is(number);
            now.is_open &= !is_this;
            is_this
        })
    }

    /// `false` when this tally has ended.
    pub fn tell_of_tally(&self, number: u64, event: &Event) -> bool {
        // Held until the event is in line, so that none comes behind the answer to the next one.
        let now = self.tally.borrow();
        let is_open = now.is(number);
        if is_open {
            self.tell(event);
        }
        is_open
    }

    /// Changes when the tab was told that a file, its changes or its place on the disk is
    /// another one.
    pub fn news_of_files(&self) -> watch::Receiver<()> {
        self.files.subscribe()
    }

    // --------------------------------------------------------------- requests

    /// Notes a request. `None` when there are too many: it was answered then.
    pub fn begin(&self, id: u64, stops: Stops) -> Option<Arc<Call>> {
        let mut calls = lock(&self.calls);
        if calls.open.len() >= OPEN_MAX {
            drop(calls);
            self.push_failure(
                Some(id),
                &Failure::said(ErrorCode::Internal, sessions::TOO_MANY_REQUESTS.clone()),
            );
            return None;
        }
        calls.last += 1;
        let call = Arc::new(Call {
            serial: calls.last,
            id,
            seen: OnceLock::new(),
            stops,
            holder: Mutex::new(None),
            cancel: Cancel::new(),
            has_ended: watch::Sender::new(false),
        });
        calls.open.insert(call.serial, Arc::clone(&call));
        Some(call)
    }

    /// Waits until one more request of this kind may work, and until the tab has
    /// read enough of its answers.
    pub async fn turn(&self, kind: Kind) -> Turn<'_> {
        // Nobody closes the semaphore.
        let turns = Arc::clone(&self.turns[kind as usize]);
        let permit = turns.acquire_owned().await.ok();
        loop {
            self.has_room().await;
            // Asked again and counted in one step: another answer can have
            // taken the room meanwhile.
            let has_begun = self.load.send_if_modified(|load| {
                let has_room = load.unsent_bytes < ROOM_BYTES;
                load.working += usize::from(has_room);
                has_room
            });
            if has_begun {
                return Turn {
                    tab: self,
                    _permit: permit,
                };
            }
        }
    }

    /// The last message of a request that went well. `false` when it has ended
    /// already.
    pub fn answer<T: Serialize>(&self, call: &Call, answer: &T) -> bool {
        match written(call, answer) {
            Ok(text) => self.end(call, text),
            Err(failure) => self.fail(call, &failure),
        }
    }

    /// A message after which more follow for the same request. `false` when it
    /// has ended.
    pub fn answer_in_part<T: Serialize>(&self, call: &Call, answer: &T) -> bool {
        match written(call, answer) {
            Ok(text) => self.add_part(call, text),
            Err(failure) => {
                self.fail(call, &failure);
                false
            }
        }
    }

    /// The same for an event that belongs to a request, `view.records`.
    pub fn event_of(&self, call: &Call, event: &ServerEvent, is_last: bool) -> bool {
        let text = text_of(event);
        if is_last {
            self.end(call, text)
        } else {
            self.add_part(call, text)
        }
    }

    /// The last message of a request that failed. `false` when it has ended
    /// already.
    pub fn fail(&self, call: &Call, failure: &Failure) -> bool {
        self.end(call, failure_text(Some(call.id), failure))
    }

    fn end(&self, call: &Call, text: Utf8Bytes) -> bool {
        let mut calls = lock(&self.calls);
        let is_open = calls.open.remove(&call.serial).is_some();
        if is_open {
            // Under the lock, so that the messages of a request keep their order.
            self.push(Line::Fixed(text));
        }
        drop(calls);
        if is_open {
            call.has_ended.send_replace(true);
        }
        is_open
    }

    fn add_part(&self, call: &Call, text: Utf8Bytes) -> bool {
        let calls = lock(&self.calls);
        let is_open = calls.open.contains_key(&call.serial);
        if is_open {
            self.push(Line::Fixed(text));
        }
        is_open
    }

    /// `cancel`: ends the request with this id, if it has not ended and can be
    /// stopped. Returns whether it was so.
    pub fn stop(&self, id: u64) -> bool {
        let failure = Failure::said(ErrorCode::Cancelled, files::STOPPED.clone());
        let calls: Vec<Arc<Call>> = lock(&self.calls).open.values().cloned().collect();
        let mut is_told = false;
        for call in calls.iter().filter(|call| call.id == id) {
            if matches!(call.stops, Stops::WhenItCan | Stops::WhenItCanAndOnlyIfTold) {
                call.cancel.cancel();
                is_told = true;
            }
        }
        let ends = |call: &Call| call.stops == Stops::AtOnce && call.id == id;
        self.stop_all(&failure, ends) || is_told
    }

    /// The view is gone, and with it the windows that wait for it.
    pub fn end_view(&self, view: ViewId) {
        self.end_all_of(Holder::View(view), NotOpen::List);
    }

    /// The file was closed, or `is_read_again` and stays open.
    pub fn end_file(&self, file: FileId, is_read_again: bool) {
        self.end_all_of(Holder::File(file), NotOpen::File);
        if !is_read_again {
            self.end_all_of(Holder::AnyStateOf(file), NotOpen::File);
        }
    }

    /// Whether an export runs, or waits for its turn.
    pub fn has_export(&self) -> bool {
        let calls = lock(&self.calls);
        calls.open.values().any(|call| call.is_export())
    }

    /// Whether a step of changes was asked for and has no answer yet. It counts from the moment
    /// in which its request was read, and ends in the step in which its change is shown.
    pub fn has_step(&self) -> bool {
        let calls = lock(&self.calls);
        calls.open.values().any(|call| call.is_step())
    }

    /// Ends the steps and the saves that are on their way: their files are closed.
    pub fn stop_steps(&self) {
        let is_save = |call: &Call| call.stops == Stops::WhenItCanAndOnlyIfTold;
        self.stop_all(&not_open(NotOpen::File), |call| {
            call.is_step() || is_save(call)
        });
    }

    /// Ends the exports as `cancel` does.
    pub fn stop_exports(&self) {
        let failure = Failure::said(ErrorCode::Cancelled, sessions::ANOTHER_OPENED.clone());
        self.stop_all(&failure, Call::is_export);
    }

    fn end_all_of(&self, holder: Holder, what: NotOpen) {
        self.stop_all(&not_open(what), |call| *lock(&call.holder) == Some(holder));
    }

    /// Returns whether one of them has ended by this.
    fn stop_all(&self, failure: &Failure, which: impl Fn(&Call) -> bool) -> bool {
        let calls: Vec<Arc<Call>> = {
            let calls = lock(&self.calls);
            let calls = calls.open.values().filter(|call| which(call));
            calls.cloned().collect()
        };
        let mut is_any = false;
        for call in calls {
            // In this order: work that sees its `cancel` would answer first.
            is_any |= self.fail(&call, failure);
            call.cancel.cancel();
        }
        is_any
    }

    // ----------------------------------------------------------------- outbox

    pub fn tell(&self, event: &Event) {
        self.push(Line::Event(event.clone()));
        if event.topic.is_about_files() {
            self.files.send_replace(());
        }
    }

    pub fn push_failure(&self, re: Option<u64>, failure: &Failure) {
        self.push(Line::Fixed(failure_text(re, failure)));
    }

    fn push(&self, line: Line) {
        let mut outbox = lock(&self.outbox);
        if outbox.is_closed {
            return;
        }
        let line = match line {
            Line::Event(event) => Line::Event(outbox.replace_with(event, &self.load)),
            line @ Line::Fixed(_) => line,
        };
        self.load
            .send_modify(|load| load.unsent_bytes += line.len());
        outbox.messages.push_back(line);
        drop(outbox);
        self.news.notify_one();
    }

    /// The next message to send. `None` when the tab was closed.
    pub async fn next(&self) -> Option<Utf8Bytes> {
        loop {
            {
                let mut outbox = lock(&self.outbox);
                if outbox.is_closed {
                    return None;
                }
                if let Some(line) = outbox.messages.pop_front() {
                    return Some(line.into_text());
                }
            }
            self.news.notified().await;
        }
    }

    /// Until this is called, the bytes of the message still count.
    pub fn sent(&self, bytes: usize) {
        self.load
            .send_modify(|load| load.unsent_bytes = load.unsent_bytes.saturating_sub(bytes));
    }

    pub fn load(&self) -> Load {
        *self.load.borrow()
    }

    pub async fn has_room(&self) {
        let mut load = self.load.subscribe();
        let _ = load.wait_for(|load| load.unsent_bytes < ROOM_BYTES).await;
    }

    /// Ends all requests. Nothing more is sent.
    pub fn close(&self) {
        {
            let mut outbox = lock(&self.outbox);
            outbox.is_closed = true;
            outbox.messages.clear();
        }
        self.news.notify_one();
        let goes_on = Stops::WhenItCanAndOnlyIfTold;
        self.stop_all(&not_open(NotOpen::Tab), |call| call.stops != goes_on);
        // None begins after this.
        self.tally.send_replace(TallyNow {
            number: u64::MAX,
            is_open: false,
        });
        // Whoever waits for room finds out that its request has ended.
        self.load.send_modify(|load| load.unsent_bytes = 0);
    }
}

impl Line {
    fn len(&self) -> usize {
        match self {
            Self::Fixed(text) => text.len(),
            Self::Event(event) => event.text.len(),
        }
    }

    fn into_text(self) -> Utf8Bytes {
        match self {
            Self::Fixed(text) => text,
            Self::Event(event) => event.text,
        }
    }
}

impl Outbox {
    /// Takes back the events in line that `event` replaces. So a tab that reads
    /// nothing for hours has only the newest state in line, and of the changes of a file at
    /// most one event more than answers.
    fn replace_with(&mut self, mut event: Event, load: &watch::Sender<Load>) -> Event {
        let mut freed = 0;
        let is_files = |line: &Line| matches!(line, Line::Event(old) if old.topic == Topic::Files);
        let is_session =
            |line: &Line| matches!(line, Line::Event(old) if old.topic == Topic::Session);
        // A list that a session in line follows stays with it: the page learns of the
        // files before it learns of the session.
        let last_session = self.messages.iter().rposition(is_session);
        // The last list belongs to the new session. Those before it are of no use.
        let last_files = self.messages.iter().rposition(is_files);
        // An answer can tell the state of an event before it. That event stays there, or the page
        // would hear of the state from the answer first.
        let is_answer = |line: &Line| matches!(line, Line::Fixed(_));
        let last_answer = self.messages.iter().rposition(is_answer);
        let mut at = 0;
        self.messages.retain(|line| {
            at += 1;
            let Line::Event(old) = line else { return true };
            let is_useless = match event.topic {
                Topic::Files if is_files(line) => last_session.is_none_or(|last| at > last),
                Topic::Session if is_files(line) => last_files.is_some_and(|last| at <= last),
                Topic::Changes(_) if last_answer.is_some_and(|last| at <= last) => false,
                _ => event.topic.replaces(&old.topic),
            };
            if !is_useless {
                return true;
            }
            freed += old.text.len();
            event = event.after(old);
            false
        });
        load.send_modify(|load| load.unsent_bytes = load.unsent_bytes.saturating_sub(freed));
        event
    }
}

/// An event that is not tied to a request. Written once for all tabs.
#[derive(Clone)]
pub(crate) struct Event {
    text: Utf8Bytes,
    topic: Topic,
}

/// What an event is about.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Topic {
    /// The index of a container, by the text of its path.
    Index {
        file: FileId,
        container: String,
        done: bool,
    },
    Profile {
        file: FileId,
        container: String,
    },
    /// The count of a view. The last one says that it is done, or stopped.
    Count {
        view: ViewId,
        is_last: bool,
    },
    /// The indexes on fields of a container, by the text of its path. `done`: nothing is
    /// being built.
    Fields {
        file: FileId,
        container: String,
        done: bool,
    },
    /// The tree of stages of a container, by the text of its path. Each event has all of it.
    Stages {
        file: FileId,
        container: String,
    },
    /// How far a save is. The last one is always sent.
    Saving {
        file: FileId,
        is_last: bool,
    },
    Files,
    /// The open session. It follows the list of files that belongs to it.
    Session,
    Disk(FileChanged),
    /// The pending changes of a file. A newer one names the records of both. One that is in
    /// line before an answer stays.
    Changes(Arc<ChangesUpdated>),
    /// The counts of a tally. A newer one has the files of both.
    Tally(Arc<TallyCounts>),
    /// The same failure again says nothing new.
    Error(ErrorReport),
    Other,
}

impl Topic {
    /// Whether a file can have another state than before.
    fn is_about_files(&self) -> bool {
        matches!(
            self,
            Self::Files | Self::Disk(_) | Self::Changes(_) | Self::Saving { is_last: true, .. }
        )
    }

    /// Whether nobody needs `old` any more once this one is sent.
    fn replaces(&self, old: &Self) -> bool {
        match (self, old) {
            (
                Self::Index {
                    file,
                    container,
                    done,
                },
                Self::Index {
                    file: old_file,
                    container: old_container,
                    done: old_done,
                },
            )
            | (
                Self::Fields {
                    file,
                    container,
                    done,
                },
                Self::Fields {
                    file: old_file,
                    container: old_container,
                    done: old_done,
                },
            ) => {
                file == old_file
                    && container == old_container
                    // The event with `done: true` is always sent.
                    && (*done || !old_done)
            }
            (
                Self::Count { view, is_last },
                Self::Count {
                    view: old_view,
                    is_last: old_is_last,
                },
            ) => view == old_view && (*is_last || !old_is_last),
            (
                Self::Saving { file, .. },
                Self::Saving {
                    file: old_file,
                    is_last: false,
                },
            ) => file == old_file,
            (Self::Disk(new), Self::Disk(old)) => new.file == old.file,
            (Self::Changes(new), Self::Changes(old)) => new.file == old.file,
            // There is one at a time, so an older one has ended.
            (Self::Tally(_), Self::Tally(_)) => true,
            (Self::Saving { .. } | Self::Other, _) => false,
            (new, old) => new == old,
        }
    }
}

impl Event {
    pub fn new(event: ServerEvent) -> Self {
        let container = |path| serde_json::to_string(path).unwrap_or_default();
        let topic = match &event {
            ServerEvent::IndexProgress(progress) => Topic::Index {
                file: progress.file,
                container: container(&progress.container),
                done: progress.done,
            },
            ServerEvent::IndexUpdated(indexes) => {
                let is_building =
                    |field: &FieldIndexInfo| field.index.state == IndexState::Building;
                Topic::Fields {
                    file: indexes.file,
                    container: container(&indexes.container),
                    done: !indexes.fields.iter().any(is_building),
                }
            }
            ServerEvent::ProfileReady(ready) => Topic::Profile {
                file: ready.file,
                container: container(&ready.container),
            },
            ServerEvent::ViewCount(count) => Topic::Count {
                view: count.view,
                is_last: count.done || count.cancelled,
            },
            ServerEvent::StagesUpdated(tree) => Topic::Stages {
                file: tree.file,
                container: container(&tree.container),
            },
            ServerEvent::SaveProgress(progress) => Topic::Saving {
                file: progress.file,
                is_last: progress.done,
            },
            ServerEvent::FilesUpdated(_) => Topic::Files,
            ServerEvent::SessionUpdated(_) => Topic::Session,
            ServerEvent::FileChanged(changed) => Topic::Disk(changed.clone()),
            ServerEvent::ChangesUpdated(changes) => Topic::Changes(Arc::new(changes.clone())),
            ServerEvent::TallyCounts(counts) => Topic::Tally(Arc::new(counts.clone())),
            ServerEvent::Error(report) => Topic::Error(report.clone()),
            _ => Topic::Other,
        };
        Self {
            text: text_of(&event),
            topic,
        }
    }

    /// This event when `old`, which it replaces, was never sent: the records
    /// that were added, or touched, are those of both, and so are the files of a tally.
    fn after(&self, old: &Self) -> Self {
        if let (Topic::Disk(new), Topic::Disk(old)) = (&self.topic, &old.topic)
            && new.what == FileChange::Grown
            && old.what == FileChange::Grown
        {
            let added = new.added.zip(old.added).map(|(new, old)| new + old);
            return Self::new(ServerEvent::FileChanged(FileChanged {
                added,
                ..new.clone()
            }));
        }
        if let (Topic::Changes(new), Topic::Changes(old)) = (&self.topic, &old.topic) {
            return Self::new(ServerEvent::ChangesUpdated(ChangesUpdated {
                touched: touched_by_both(old.touched.as_deref(), new.touched.as_deref()),
                ..ChangesUpdated::clone(new)
            }));
        }
        if let (Topic::Tally(new), Topic::Tally(old)) = (&self.topic, &old.topic)
            && new.tally == old.tally
        {
            let is_known = |file| new.counts.iter().any(|count| count.file == file);
            let mut counts = old.counts.clone();
            counts.retain(|count| !is_known(count.file));
            counts.extend(new.counts.iter().cloned());
            return Self::new(ServerEvent::TallyCounts(TallyCounts {
                counts,
                ..TallyCounts::clone(new)
            }));
        }
        self.clone()
    }
}

/// Each record once. `None`, "any record", when one of them is that, and when there are too many.
fn touched_by_both(old: Option<&[RecordId]>, new: Option<&[RecordId]>) -> Option<Vec<RecordId>> {
    let (old, new) = old.zip(new)?;
    let known: HashSet<&RecordId> = old.iter().collect();
    let more = new.iter().filter(|id| !known.contains(id));
    let both: Vec<RecordId> = old.iter().chain(more).cloned().collect();
    (both.len() <= TOUCHED_IDS_MAX).then_some(both)
}

fn text_of<T: Serialize>(message: &T) -> Utf8Bytes {
    // No message has a map with keys that are not texts, or anything else that
    // cannot be written.
    serde_json::to_string(message).unwrap_or_default().into()
}

fn failure_text(re: Option<u64>, failure: &Failure) -> Utf8Bytes {
    text_of(&ServerEvent::Error(ErrorReport {
        re,
        code: failure.code(),
        message: failure.message().to_owned(),
        view: None,
        file: None,
        span: failure.span(),
        link: failure.link(),
    }))
}

fn written<T: Serialize>(call: &Call, answer: &T) -> Result<Utf8Bytes, Failure> {
    let message = AnswerMessage {
        re: call.id,
        answer,
    };
    let text = serde_json::to_string(&message).map_err(|_| internal())?;
    if text.len() as u64 > MESSAGE_MAX_BYTES {
        let (bytes, max) = format::bytes_apart(text.len() as u64, MESSAGE_MAX_BYTES);
        return Err(Failure::said(
            ErrorCode::TooLarge,
            sessions::message_too_large(&bytes, &max),
        ));
    }
    Ok(text.into())
}

#[cfg(test)]
mod tests {
    use futures_util::FutureExt;

    use bigjson_text::Text;

    use super::*;
    use crate::protocol::{
        ContainerIndexes, ContainerPath, FileCount, FilesUpdated, IndexInfo, IndexProgress,
        PathStep, SaveProgress, Stage, StageId, StagesUpdated, TallyId, TextRange, ViewCount,
    };

    fn progress(records: u64, done: bool) -> Event {
        Event::new(ServerEvent::IndexProgress(IndexProgress {
            file: FileId(1),
            container: ContainerPath(Vec::new()),
            bytes: records,
            records,
            done,
            size: None,
        }))
    }

    fn counts(tally: u64, files: &[(u64, u64)], done: bool) -> Event {
        let count = |&(file, matched): &(u64, u64)| FileCount {
            file: FileId(file),
            rev: 0,
            matched,
            bytes: 0,
            checked: matched,
            done: true,
            failed: false,
        };
        Event::new(ServerEvent::TallyCounts(TallyCounts {
            tally: TallyId(tally),
            counts: files.iter().map(count).collect(),
            done,
        }))
    }

    #[test]
    fn a_slow_tab_has_one_event_of_its_tally() {
        let tab = Tab::new(1);
        let is_told =
            |tally, files: &[_], done| tab.tell_of_tally(tally, &counts(tally, files, done));
        tab.begin_tally(1);
        assert!(is_told(1, &[(1, 5), (2, 6)], false));
        assert!(is_told(1, &[(3, 7), (1, 8)], true));
        let next = || tab.next().now_or_never().flatten();
        let text = |event: &Event| event.text.clone();
        let both = counts(1, &[(2, 6), (3, 7), (1, 8)], true);
        assert_eq!(next(), Some(text(&both)));
        assert_eq!(next(), None);

        // Those of the one before are of no use.
        assert!(is_told(1, &[(1, 5)], true));
        tab.begin_tally(3);
        assert!(!is_told(1, &[(2, 5)], true));
        assert_eq!(next(), Some(text(&counts(1, &[(1, 5)], true))));
        assert_eq!(next(), None);
        tab.tell(&counts(1, &[(1, 5)], true));
        assert!(is_told(3, &[(2, 9)], true));
        assert_eq!(next(), Some(text(&counts(3, &[(2, 9)], true))));
        assert_eq!(next(), None);
    }

    /// The filter of an older request can take longer to read than that of the next one.
    #[test]
    fn the_newest_tally_wins() {
        let tab = Tab::new(1);
        let (first, second) = (tab.new_tally(), tab.new_tally());
        let now = tab.begin_tally(second);
        assert!(now.borrow().is(second));
        tab.begin_tally(first);
        assert!(now.borrow().is(second));
        assert!(!tab.end_tally(first));
        assert!(now.borrow().is(second));
        assert!(tab.end_tally(second));
        assert!(!now.borrow().is(second));
        tab.begin_tally(first);
        assert!(!now.borrow().is(first));
        tab.close();
        let late = tab.new_tally();
        assert!(!tab.begin_tally(late).borrow().is(late));
    }

    fn grown(added: Option<u64>) -> Event {
        Event::new(ServerEvent::FileChanged(FileChanged {
            file: FileId(1),
            what: FileChange::Grown,
            added,
            can_save_as: true,
        }))
    }

    fn in_line(tab: &Tab) -> Vec<serde_json::Value> {
        let outbox = lock(&tab.outbox);
        let texts = outbox.messages.iter().map(|line| match line {
            Line::Fixed(text) => text,
            Line::Event(event) => &event.text,
        });
        texts
            .map(|text| serde_json::from_str(text).expect("a message is JSON"))
            .collect()
    }

    #[test]
    fn a_newer_event_replaces_the_one_in_line() {
        let tab = Tab::new(1);
        for event in [
            progress(1, false),
            progress(2, false),
            grown(Some(2)),
            Event::new(ServerEvent::FilesUpdated(FilesUpdated { files: vec![] })),
            progress(3, true),
            Event::new(ServerEvent::FilesUpdated(FilesUpdated { files: vec![] })),
            grown(Some(3)),
            progress(4, false),
        ] {
            tab.tell(&event);
        }
        let lines = in_line(&tab);
        let names: Vec<_> = lines.iter().map(|line| line["ev"].clone()).collect();
        assert_eq!(
            names,
            [
                "index.progress",
                "files.updated",
                "file.changed",
                "index.progress"
            ]
        );
        assert_eq!(
            (&lines[0]["records"], &lines[0]["done"]),
            (&3.into(), &true.into())
        );
        assert_eq!(lines[2]["added"], 5);
        let bytes: usize = lock(&tab.outbox).messages.iter().map(Line::len).sum();
        assert_eq!(tab.load().unsent_bytes, bytes);

        tab.tell(&grown(None));
        assert_eq!(in_line(&tab)[3].get("added"), None);
    }

    /// A save of hours tells ten times a second how far it is.
    #[test]
    fn the_progress_of_a_save_is_one_event_in_line() {
        let tab = Tab::new(1);
        let progress = |file, written, done| {
            Event::new(ServerEvent::SaveProgress(SaveProgress {
                file: FileId(file),
                written,
                total: 9,
                done,
                failed: false,
                anchors: None,
            }))
        };
        for (file, written, done) in [
            (1, 1, false),
            (2, 1, false),
            (1, 2, false),
            (1, 9, true),
            (1, 3, false),
            (1, 4, false),
            (1, 9, true),
        ] {
            tab.tell(&progress(file, written, done));
        }
        let lines = in_line(&tab);
        let told: Vec<_> = lines
            .iter()
            .map(|line| (line["file"].as_u64(), line["written"].as_u64()))
            .collect();
        let expected = [(2, 1), (1, 9), (1, 9)];
        assert_eq!(told, expected.map(|(file, at)| (Some(file), Some(at))));
    }

    fn changed(file: u64, rev: u64, touched: Option<&[&str]>) -> Event {
        let id = |id: &&str| RecordId((*id).to_owned());
        Event::new(ServerEvent::ChangesUpdated(ChangesUpdated {
            file: FileId(file),
            count: 10 * rev,
            rev,
            touched: touched.map(|ids| ids.iter().map(id).collect()),
            undoable: rev.is_multiple_of(2),
            redoable: !rev.is_multiple_of(2),
        }))
    }

    /// The numbers of the last one count, and each record that any of them has named.
    #[test]
    fn changes_that_wait_are_joined() {
        let tab = Tab::new(1);
        for event in [
            changed(1, 1, Some(&["0", "4"])),
            changed(2, 1, Some(&["7"])),
            changed(1, 2, Some(&[])),
            changed(1, 3, Some(&["4+1", "0"])),
        ] {
            tab.tell(&event);
        }
        let line = |file: u64, rev: u64, touched: serde_json::Value| {
            serde_json::json!({
                "ev": "changes.updated", "file": file, "count": 10 * rev, "rev": rev,
                "touched": touched, "undoable": rev.is_multiple_of(2), "redoable": !rev.is_multiple_of(2),
            })
        };
        let other = line(2, 1, serde_json::json!(["7"]));
        let joined = line(1, 3, serde_json::json!(["0", "4", "4+1"]));
        assert_eq!(in_line(&tab), [other.clone(), joined]);
        // "Any record", whichever of them says so.
        tab.tell(&changed(1, 4, None));
        let any = |rev| line(1, rev, serde_json::Value::Null);
        assert_eq!(in_line(&tab), [other.clone(), any(4)]);
        tab.tell(&changed(1, 5, Some(&["0"])));
        assert_eq!(in_line(&tab), [other, any(5)]);
        let bytes: usize = lock(&tab.outbox).messages.iter().map(Line::len).sum();
        assert_eq!(tab.load().unsent_bytes, bytes);
    }

    /// An answer tells the state that it was made of. The event of that state was in line before
    /// it, and stays there when the next step comes: nobody hears of a state from an answer first.
    #[test]
    fn an_answer_stays_behind_the_event_of_its_state() {
        let tab = Tab::new(1);
        let call = tab.begin(7, Stops::AtOnce).expect("there is room");
        let answer = |rev: u64| serde_json::json!({ "rev": rev });
        tab.tell(&changed(1, 1, Some(&["0"])));
        tab.tell(&changed(1, 2, Some(&["4"])));
        assert!(tab.answer_in_part(&call, &answer(2)));
        tab.tell(&changed(1, 3, Some(&["8"])));
        tab.tell(&changed(1, 4, Some(&["12"])));
        assert!(tab.answer(&call, &answer(4)));
        tab.tell(&changed(1, 5, Some(&["16"])));
        let lines = in_line(&tab);
        let told: Vec<_> = lines
            .iter()
            .map(|line| (line["rev"].as_u64(), line["touched"].clone()))
            .collect();
        let event = |rev, ids: &[&str]| (Some(rev), serde_json::json!(ids));
        let answer = |rev| (Some(rev), serde_json::Value::Null);
        // Those between two answers are joined, so there are never many more than answers.
        assert_eq!(
            told,
            [
                event(2, &["0", "4"]),
                answer(2),
                event(4, &["8", "12"]),
                answer(4),
                event(5, &["16"]),
            ]
        );
        let bytes: usize = lock(&tab.outbox).messages.iter().map(Line::len).sum();
        assert_eq!(tab.load().unsent_bytes, bytes);
    }

    #[test]
    fn so_many_ids_are_joined_and_no_more() {
        let ids: Vec<String> = (0..=TOUCHED_IDS_MAX).map(|id| id.to_string()).collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let (last, most) = ids.split_last().expect("there are some");
        let tab = Tab::new(1);
        for (rev, id) in (1..).zip(most) {
            tab.tell(&changed(1, rev, Some(&[id])));
        }
        // One of them again.
        tab.tell(&changed(1, 2_000, Some(&[most[0]])));
        // Not `assert_eq`, which would write all of them.
        assert!(in_line(&tab)[0]["touched"] == serde_json::json!(most));
        tab.tell(&changed(1, 2_001, Some(&[last])));
        assert_eq!(in_line(&tab)[0]["touched"], serde_json::Value::Null);
    }

    fn listed(size: u64) -> Event {
        let file = crate::protocol::OpenFile {
            holds: crate::protocol::ViewKind::Object,
            id: FileId(1),
            path: String::new(),
            name: String::new(),
            kind: crate::protocol::FileKind::Json,
            size,
            pending: 0,
            records: None,
            input: None,
            indexes: None,
            moved: None,
        };
        Event::new(ServerEvent::FilesUpdated(FilesUpdated {
            files: vec![file],
        }))
    }

    /// The page learns of the files of a session before it learns of the session, also
    /// when it has not read for long.
    #[test]
    fn the_list_of_files_stays_before_its_session() {
        let tab = Tab::new(1);
        let session = Event::new(ServerEvent::SessionUpdated(
            crate::protocol::SessionUpdated { session: None },
        ));
        let line = || -> Vec<String> {
            let lines = in_line(&tab);
            let name = |line: &serde_json::Value| match line["ev"].as_str() {
                Some("files.updated") => format!("files {}", line["files"][0]["size"]),
                _ => "session".to_owned(),
            };
            lines.iter().map(name).collect()
        };
        tab.tell(&listed(1));
        tab.tell(&listed(2));
        tab.tell(&session);
        assert_eq!(line(), ["files 2", "session"]);
        // A later list, as after a close, does not take the place of that one.
        tab.tell(&listed(3));
        tab.tell(&listed(4));
        assert_eq!(line(), ["files 2", "session", "files 4"]);
        // A new session needs only the list before it.
        tab.tell(&session);
        assert_eq!(line(), ["files 4", "session"]);
        // A new name comes without a list.
        tab.tell(&session);
        assert_eq!(line(), ["files 4", "session"]);
        let bytes: usize = lock(&tab.outbox).messages.iter().map(Line::len).sum();
        assert_eq!(tab.load().unsent_bytes, bytes);
    }

    fn count(view: u64, matched: u64, done: bool, cancelled: bool) -> Event {
        Event::new(ServerEvent::ViewCount(ViewCount {
            view: ViewId(view),
            matched,
            checked: matched,
            total: None,
            share: 0.5,
            done,
            cancelled,
            skipped: 0,
            broken: 0,
            elapsed: 0,
            ticks: Vec::new(),
            kinds: None,
            from_index: None,
        }))
    }

    #[test]
    fn the_last_count_stays_in_line() {
        let tab = Tab::new(1);
        for event in [
            count(1, 1, false, false),
            count(2, 2, false, false),
            count(1, 3, false, false),
            count(1, 4, true, false),
            count(2, 5, false, true),
            // The file of the first view has grown.
            count(1, 6, false, false),
            count(1, 7, false, false),
        ] {
            tab.tell(&event);
        }
        let matched = || -> Vec<u64> {
            let lines = in_line(&tab);
            let matched = lines.iter().map(|line| line["matched"].as_u64());
            matched.map(|number| number.expect("a count")).collect()
        };
        assert_eq!(matched(), [4, 5, 7]);
        tab.tell(&count(1, 8, true, false));
        assert_eq!(matched(), [5, 8]);
        let bytes: usize = lock(&tab.outbox).messages.iter().map(Line::len).sum();
        assert_eq!(tab.load().unsent_bytes, bytes);
    }

    /// A tab that reads nothing while indexes are built gets the newest state, and how each
    /// build has ended.
    #[test]
    fn the_end_of_a_build_stays_in_line() {
        let indexes = |file: u64, share: f64, state: IndexState| {
            let index = |state| IndexInfo {
                state,
                share,
                bytes: 0,
                built_at: None,
                message: None,
            };
            Event::new(ServerEvent::IndexUpdated(ContainerIndexes {
                file: FileId(file),
                container: ContainerPath(Vec::new()),
                records: index(IndexState::Ready),
                fields: vec![FieldIndexInfo {
                    path: "a".to_owned(),
                    index: index(state),
                }],
                refused: None,
            }))
        };
        for end in [IndexState::Ready, IndexState::Stopped, IndexState::Failed] {
            let tab = Tab::new(1);
            for event in [
                indexes(1, 0.1, IndexState::Building),
                indexes(2, 0.2, IndexState::Building),
                indexes(1, 0.3, IndexState::Building),
                indexes(1, 0.4, end),
                // The file has grown.
                indexes(1, 0.5, IndexState::Building),
                indexes(1, 0.6, IndexState::Building),
            ] {
                tab.tell(&event);
            }
            let shares = || -> Vec<f64> {
                let lines = in_line(&tab);
                let share = |line: &serde_json::Value| line["fields"][0]["share"].as_f64();
                lines.iter().filter_map(share).collect()
            };
            assert_eq!(shares(), [0.2, 0.4, 0.6], "{end:?}");
            tab.tell(&indexes(1, 0.7, end));
            assert_eq!(shares(), [0.2, 0.7], "{end:?}");
            let bytes: usize = lock(&tab.outbox).messages.iter().map(Line::len).sum();
            assert_eq!(tab.load().unsent_bytes, bytes);
        }
    }

    /// Each event has the whole tree, so a tab that reads nothing needs only the last one.
    #[test]
    fn the_newest_tree_is_enough() {
        let tab = Tab::new(1);
        let updated = |container: &str, ids: std::ops::Range<u32>| {
            let stage = |id| Stage {
                id: StageId(id),
                parent: None,
                name: None,
                text: "a".to_owned(),
                rest: false,
            };
            Event::new(ServerEvent::StagesUpdated(StagesUpdated {
                file: FileId(1),
                container: ContainerPath(vec![PathStep::Key(container.to_owned())]),
                stages: ids.map(stage).collect(),
            }))
        };
        for event in [
            updated("0", 1..2),
            updated("0", 1..3),
            updated("5", 1..2),
            updated("0", 1..1),
        ] {
            tab.tell(&event);
        }
        let lines = in_line(&tab);
        let trees: Vec<_> = lines
            .iter()
            .map(|line| {
                (
                    &line["container"][0],
                    line["stages"].as_array().map(Vec::len),
                )
            })
            .collect();
        assert_eq!(trees, [(&"5".into(), Some(1)), (&"0".into(), Some(0))]);
        let bytes: usize = lock(&tab.outbox).messages.iter().map(Line::len).sum();
        assert_eq!(tab.load().unsent_bytes, bytes);
    }

    #[test]
    fn a_failure_is_sent_with_its_span() {
        let tab = Tab::new(1);
        let failure = Failure::said(ErrorCode::Filter, Text::data("Expected a value"));
        tab.push_failure(Some(7), &failure);
        let failure = failure.with_span(Some(TextRange { start: 3, end: 7 }));
        tab.push_failure(Some(8), &failure);
        let lines = in_line(&tab);
        assert_eq!(lines[0].get("span"), None);
        assert_eq!(
            lines[1]["span"],
            serde_json::json!({ "start": 3, "end": 7 })
        );
    }

    #[test]
    fn an_answer_that_is_too_large_says_its_size_and_the_limit() {
        let tab = Tab::new(1);
        let call = tab.begin(7, Stops::AtOnce).expect("there is room");
        let limit = usize::try_from(MESSAGE_MAX_BYTES).expect("it fits");
        let answer = serde_json::json!({ "text": "x".repeat(limit) });
        let around = serde_json::json!({ "re": 7, "text": "" }).to_string();
        let bytes = MESSAGE_MAX_BYTES + around.len() as u64;
        let failure = written(&call, &answer).expect_err("it is too large");
        assert_eq!(failure.code(), ErrorCode::TooLarge);
        assert_eq!(
            failure.message(),
            format!(
                "This needs a message of {} B. The limit is 41,943,040 B.",
                format::number(bytes)
            )
        );
    }

    #[tokio::test]
    async fn a_kind_of_work_does_not_hold_up_the_others() {
        let tab = Tab::new(1);
        let mut hanging = Vec::new();
        for _ in 0..WORKING_MAX {
            hanging.push(tab.turn(Kind::Folder).await);
        }
        for kind in [Kind::Window, Kind::Record, Kind::Prefs, Kind::Open] {
            let turn = tab.turn(kind).now_or_never();
            assert!(turn.is_some(), "{kind:?}");
        }
        assert!(tab.turn(Kind::Folder).now_or_never().is_none());
        hanging.pop();
        assert!(tab.turn(Kind::Folder).now_or_never().is_some());
    }

    #[test]
    fn a_request_ends_once() {
        let tab = Tab::new(1);
        let call = tab.begin(7, Stops::AtOnce).expect("there is room");
        assert!(tab.answer_in_part(&call, &serde_json::json!({ "part": 1 })));
        tab.stop(7);
        assert!(call.cancel.is_cancelled());
        assert!(!tab.answer_in_part(&call, &serde_json::json!({ "part": 2 })));
        assert!(!tab.answer(&call, &serde_json::json!({ "part": 3 })));
        tab.stop(7);
        let lines = in_line(&tab);
        assert_eq!(lines.len(), 2);
        assert_eq!(
            (&lines[1]["re"], &lines[1]["code"]),
            (&7.into(), &"cancelled".into())
        );
    }

    /// Work that sees its `cancel` answers, too, and would say only that it was cancelled. So
    /// the reason is in line before anybody can see the `cancel`.
    #[test]
    fn the_reason_comes_before_the_stop() {
        /// Woken by the message, on the thread that puts it in line.
        struct Seen {
            call: Arc<Call>,
            was_cancelled: Mutex<Vec<bool>>,
        }
        impl std::task::Wake for Seen {
            fn wake(self: Arc<Self>) {
                lock(&self.was_cancelled).push(self.call.cancel.is_cancelled());
            }
        }
        let tab = Tab::new(1);
        let call = tab.begin(7, Stops::AtOnce).expect("there is room");
        call.end_with(Holder::File(FileId(1)));
        let seen = Arc::new(Seen {
            call: Arc::clone(&call),
            was_cancelled: Mutex::default(),
        });
        let waker = Arc::clone(&seen).into();
        let mut next = Box::pin(tab.next());
        let polled = next
            .as_mut()
            .poll_unpin(&mut std::task::Context::from_waker(&waker));
        assert!(polled.is_pending());
        tab.end_file(FileId(1), false);
        assert_eq!(*lock(&seen.was_cancelled), [false]);
        assert!(call.cancel.is_cancelled());
        assert_eq!(in_line(&tab)[0]["code"], "not_open");
    }

    #[test]
    fn how_a_request_is_stopped() {
        for (stops, is_told, is_answered, is_stopped_with_its_tab) in [
            (Stops::Never, false, false, true),
            (Stops::AtOnce, true, true, true),
            (Stops::WhenItCan, true, false, true),
            (Stops::WhenItCanAndOnlyIfTold, true, false, false),
        ] {
            let tab = Tab::new(1);
            let call = tab.begin(7, stops).expect("there is room");
            assert!(!tab.stop(8));
            assert_eq!(tab.stop(7), is_told, "{stops:?}");
            assert_eq!(call.cancel.is_cancelled(), is_told, "{stops:?}");
            assert_eq!(in_line(&tab).len(), usize::from(is_answered), "{stops:?}");

            let tab = Tab::new(1);
            let call = tab.begin(7, stops).expect("there is room");
            tab.close();
            let is_stopped = call.cancel.is_cancelled();
            assert_eq!(is_stopped, is_stopped_with_its_tab, "{stops:?}");
        }
    }
}
