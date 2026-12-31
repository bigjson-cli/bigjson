//! The indexes on fields of the open files (design spec, section 8a).
//!
//! A container of a file has one [`Indexed`] for all its indexes. It knows which fields
//! are wanted, holds the pass that builds them, and hands what is there to the filters.
//! A task follows the pass and tells the pages. For the file itself the pass is held as
//! long as the file is open, so that growth reaches it. For a container inside a document
//! it is held until the indexes are ready, because a pass keeps its container open.
//!
//! Which fields are indexed stands in the state of the session. What is built lies in the
//! folder of the file there. Both can change at any moment: the file is closed or read
//! again, or its session gives place to another one. Then [`Indexed::reset`] takes
//! everything back in one step, and what a thread has begun before is dropped.
//!
//! The order of the locks: the hub, then the state of an [`Indexed`]. The disk is asked
//! with `turn` alone.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{Condition, Reads, field_path};
use bigjson_core::container::{Chunk, Container, Walk};
use bigjson_core::error::Error;
use bigjson_core::fields::{FieldIndex, FieldIndexes, FieldReader, Room, indexed_field};
use bigjson_core::limits::{
    FIELD_INDEX_MIN_BYTES, FIELD_INDEXES_MAX, FIELD_INDEXES_MAX_BYTES, SESSION_WRITE_DELAY,
    UNINDEXED_FIELDS_MAX,
};
use bigjson_core::pass::{Answered, Candidate, Filtered, News, RecordTest, Verdict};
use bigjson_core::path::{self, FieldPath};
use bigjson_core::saved::{IndexFolder, Seal};
use bigjson_text::{Text, filters, indexes as texts};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};
use tokio::time::{Instant, sleep_until};

use super::track::{count_walks, key};
use super::{File, Files, NotOpen, Track, WeakFiles, convert, lock, not_open};
use crate::failure::Failure;
use crate::folders::is_real_folder;
use crate::protocol::{
    ContainerIndexes, ContainerPath, ErrorCode, FieldIndexInfo, FileId, FileKind, IndexInfo,
    IndexRefused, IndexState, ServerEvent,
};
use crate::saved_sessions::{
    IndexedFields, NamedContainer, SavedFile, State as SessionState, is_folder_name,
};
use crate::server::testing::Hooks;
use crate::session::filter::{Looks, Pace};
use crate::session::saved::{Current, no_session};
use crate::session::tab::Event;

/// Builds that run at the same time. With more of them the turns of a filter would get
/// rare.
const BUILDS_MAX: usize = 2;

/// Containers that are looked at at the same time.
const LOOKS_MAX: usize = 16;

/// The lists of an index on a growing file are written at most so often. Without them the
/// next start searches a little longer.
const LISTS_INTERVAL: Duration = Duration::from_secs(60);

// -------------------------------------------------------------- the open folders

/// The open indexes of all files, and the room that they share.
///
/// There is one [`FieldIndexes`] for each container and folder. It can be held by a
/// thread that ends its last chunk, long after the file was closed or read again, so all
/// of them are known here.
pub(crate) struct FieldFolders {
    kept: Mutex<Kept>,
    /// The most that they may take together.
    max: u64,
    /// A smaller container gets no indexes.
    min_bytes: u64,
    /// See [`BUILDS_MAX`].
    turns: Arc<Semaphore>,
    /// See [`LOOKS_MAX`].
    looks: Arc<Semaphore>,
    /// How many passes were begun, so that each has a name of its own.
    passes: AtomicU64,
}

#[derive(Default)]
struct Kept {
    /// There as soon as it is needed: what all sessions have is counted for it.
    room: Option<Arc<Room>>,
    open: Vec<Live>,
}

struct Live {
    folder: IndexFolder,
    container: path::ContainerPath,
    indexes: Weak<FieldIndexes>,
}

/// Whether the folder was given up: whatever is written there is lost.
pub(super) fn is_given_up(folder: &IndexFolder) -> bool {
    matches!(folder.while_current(|| Ok(())), Ok(None))
}

/// The bytes of the indexes on fields in the folder of a session.
pub(crate) fn field_bytes_in(session: &Path) -> u64 {
    let indexes = session.join("indexes");
    if !is_real_folder(&indexes) {
        return 0;
    }
    let files = std::fs::read_dir(indexes).into_iter().flatten().flatten();
    let files = files.map(|entry| entry.path());
    // Only sizes are asked for, so no seal is needed.
    let bytes = |folder: PathBuf| IndexFolder::new(folder, Seal::new([0; 32])).sizes().1;
    files
        .filter(|folder| is_real_folder(folder))
        .map(bytes)
        .sum()
}

/// The same for all sessions in a folder.
fn field_bytes_of_all(sessions: &Path) -> u64 {
    let entries = std::fs::read_dir(sessions).into_iter().flatten().flatten();
    let is_session = |entry: &std::fs::DirEntry| {
        let name = entry.file_name();
        name.to_str().is_some_and(is_folder_name) && is_real_folder(&entry.path())
    };
    let sessions = entries.filter(is_session);
    sessions.map(|entry| field_bytes_in(&entry.path())).sum()
}

/// Whether the indexes on the fields of a container lie in a folder of this name.
pub(super) fn is_container(name: &str) -> bool {
    let is_hex = |byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    name.len() == 16 && name.bytes().all(is_hex)
}

impl FieldFolders {
    pub fn new(hooks: &Hooks) -> Arc<Self> {
        Arc::new(Self {
            kept: Mutex::default(),
            max: hooks.field_indexes_max.unwrap_or(FIELD_INDEXES_MAX_BYTES),
            min_bytes: hooks.field_index_min.unwrap_or(FIELD_INDEX_MIN_BYTES),
            turns: Arc::new(Semaphore::new(BUILDS_MAX)),
            looks: Arc::new(Semaphore::new(LOOKS_MAX)),
            passes: AtomicU64::new(0),
        })
    }

    /// The indexes of a container in this folder: those that somebody has open still, or
    /// what lies on the disk. Blocks.
    fn open(&self, folder: &IndexFolder, container: &path::ContainerPath) -> Arc<FieldIndexes> {
        let mut kept = lock(&self.kept);
        kept.open.retain(|live| live.indexes.strong_count() > 0);
        let known = kept.open.iter().find_map(|live| {
            let is_this = live.folder.path() == folder.path()
                && live.container == *container
                && !is_given_up(&live.folder);
            is_this.then(|| live.indexes.upgrade()).flatten()
        });
        if let Some(known) = known {
            return known;
        }
        let max = self.max;
        let room = kept.room.get_or_insert_with(|| {
            // `<sessions>/<session>/indexes/<file>`
            let sessions = folder.path().ancestors().nth(3);
            Room::new(max, sessions.map_or(0, field_bytes_of_all))
        });
        let indexes = FieldIndexes::open(folder, container, room);
        kept.open.push(Live {
            folder: folder.clone(),
            container: container.clone(),
            indexes: Arc::downgrade(&indexes),
        });
        indexes
    }

    /// Drops all indexes in the folder of a file, gives back their room, and gives the
    /// folder anew. Blocks.
    ///
    /// # Errors
    ///
    /// [`Error::Write`], after a second attempt.
    pub fn clear(&self, folder: &IndexFolder) -> Result<IndexFolder, Error> {
        let kept = lock(&self.kept);
        let of_this = kept
            .open
            .iter()
            .filter(|live| live.folder.path() == folder.path());
        let live: Vec<Arc<FieldIndexes>> =
            of_this.filter_map(|live| live.indexes.upgrade()).collect();
        // Those that are open know what they take, and give it back themselves.
        let room = kept.room.as_ref().filter(|_| live.is_empty());
        let before = room.map(|room| (room, folder.sizes().1));
        // After an error, the next call goes on with what is left.
        let cleared = folder.clear().or_else(|_| folder.clear());
        for indexes in live {
            // They notice it with the next question.
            let _ = indexes.list();
        }
        if let Some((room, before)) = before {
            room.freed(before.saturating_sub(folder.sizes().1));
        }
        cleared
    }

    /// Deletes the indexes on fields in the folder of a file for which the session names
    /// none: a crash can leave them, just after the first ones were asked for. Those of the
    /// records stay. Blocks.
    pub fn delete_unnamed(&self, folder: &IndexFolder) {
        // Held, so that nobody opens one meanwhile.
        let kept = lock(&self.kept);
        let is_open =
            |live: &Live| live.indexes.strong_count() > 0 && live.folder.path() == folder.path();
        let before = folder.sizes().1;
        if before == 0 || kept.open.iter().any(is_open) {
            return;
        }
        let entries = std::fs::read_dir(folder.path())
            .into_iter()
            .flatten()
            .flatten();
        let containers =
            entries.filter(|entry| entry.file_name().to_str().is_some_and(is_container));
        for path in containers
            .map(|entry| entry.path())
            .filter(|path| is_real_folder(path))
        {
            // Only what is ours, and never what a link leads to.
            let files = std::fs::read_dir(&path).into_iter().flatten().flatten();
            let is_own = |path: &PathBuf| {
                let end = path.extension().and_then(|end| end.to_str());
                matches!(end, Some("data" | "list" | "tmp"))
            };
            for file in files.map(|entry| entry.path()).filter(is_own) {
                if let Err(error) = std::fs::remove_file(&file) {
                    tracing::warn!("An index that nobody needs stays: {error}");
                }
            }
            // Something else can lie there.
            let _ = std::fs::remove_dir(&path);
        }
        if let Some(room) = &kept.room {
            room.freed(before.saturating_sub(folder.sizes().1));
        }
    }

    /// Runs something that deletes indexes which nobody has open here, and gives back
    /// their room. `measure` says what they take. Blocks.
    pub fn deleting<T>(&self, measure: impl Fn() -> u64, delete: impl FnOnce() -> T) -> T {
        let room = lock(&self.kept).room.clone();
        let before = room.map(|room| (room, measure()));
        let deleted = delete();
        if let Some((room, before)) = before {
            room.freed(before.saturating_sub(measure()));
        }
        deleted
    }

    /// Whether somebody still has indexes open below this folder, and may write there.
    pub fn are_open_below(&self, folder: &Path) -> bool {
        let kept = lock(&self.kept);
        let mut open = kept.open.iter();
        open.any(|live| live.indexes.strong_count() > 0 && live.folder.path().starts_with(folder))
    }

    /// What all indexes take. `None` as long as nobody has asked for any.
    pub fn used(&self) -> Option<u64> {
        lock(&self.kept).room.as_ref().map(|room| room.used())
    }
}

// --------------------------------------------------------------- for the filters

/// What the filters on a container get to read from.
#[derive(Default)]
struct Served {
    now: Mutex<Option<Arc<FieldIndexes>>>,
    readers: Mutex<Vec<Weak<Reader>>>,
}

impl Served {
    /// The filters go on with these, also those that are at work, or with none. Nobody
    /// holds the ones of before after this, but for a thread that is at a chunk.
    fn change(&self, indexes: Option<Arc<FieldIndexes>>) {
        let before = std::mem::replace(&mut *lock(&self.now), indexes);
        let readers: Vec<_> = {
            let mut readers = lock(&self.readers);
            readers.retain(|reader| reader.strong_count() > 0);
            readers.iter().filter_map(Weak::upgrade).collect()
        };
        for reader in readers {
            // One that is being made at this moment is waited for.
            let old = std::mem::replace(&mut *lock(&reader.known), Known::Unasked);
            drop(old);
        }
        drop(before);
    }
}

/// The place in the test of a filter for what the indexes answer. The passes keep the
/// tests of closed filters, so a test has not the indexes themselves: they can be taken
/// back.
pub(crate) struct Reader {
    served: Arc<Served>,
    known: Mutex<Known>,
}

enum Known {
    Unasked,
    /// No index helps this condition.
    Nothing,
    Reader(Arc<FieldReader>),
}

impl Reader {
    fn new(served: &Arc<Served>) -> Arc<Self> {
        let reader = Arc::new(Self {
            served: Arc::clone(served),
            known: Mutex::new(Known::Unasked),
        });
        lock(&served.readers).push(Arc::downgrade(&reader));
        reader
    }

    /// What answers the condition now. `with` asks a question about the condition: `None`
    /// when it is gone. Runs on a thread with the stack of conditions.
    pub fn get(
        &self,
        with: impl FnOnce(&dyn Fn(&Condition) -> Option<FieldReader>) -> Option<Option<FieldReader>>,
    ) -> Option<Arc<FieldReader>> {
        let mut known = lock(&self.known);
        match &*known {
            Known::Reader(reader) => return Some(Arc::clone(reader)),
            Known::Nothing => return None,
            Known::Unasked => {}
        }
        let now = lock(&self.served.now).clone();
        let Some(now) = now else {
            *known = Known::Nothing;
            return None;
        };
        let reader = with(&|condition| now.reader(condition))?.map(Arc::new);
        *known = match &reader {
            Some(reader) => Known::Reader(Arc::clone(reader)),
            None => Known::Nothing,
        };
        reader
    }
}

// ------------------------------------------------------------ those of a container

/// The indexes of one container of an open file.
pub(crate) struct Indexed {
    path: ContainerPath,
    core: path::ContainerPath,
    served: Arc<Served>,
    /// Held by whoever opens the indexes, begins to build, or deletes one. The disk is
    /// asked meanwhile.
    turn: Mutex<()>,
    /// Held for a few assignments only.
    state: Mutex<State>,
    /// Changes when there may be something to do or to tell.
    news: Arc<watch::Sender<()>>,
    has_task: AtomicBool,
}

#[derive(Default)]
struct State {
    /// In the order in which they were asked for.
    fields: Vec<Field>,
    /// Goes up when everything was taken back: what was begun before is of no use.
    epoch: u64,
    /// The file is closed, or another one has taken its place.
    is_over: bool,
    /// The file on the disk is another one than the indexes are about.
    is_paused: bool,
    /// The container has turned out to be too small.
    is_small: bool,
    opened: Option<Opened>,
    run: Option<Run>,
    /// The pass in `run` was begun for other fields.
    is_stale: bool,
    permit: Option<OwnedSemaphorePermit>,
    /// A filter has ended, and can have met damage.
    is_suspect: bool,
    has_repaired: bool,
    /// When the lists were written.
    listed_at: Option<Instant>,
    /// What the pages were told last. Changed only under the hub.
    told: Option<ContainerIndexes>,
}

#[derive(Clone)]
struct Opened {
    indexes: Arc<FieldIndexes>,
    folder: IndexFolder,
    /// That of the state to which they belong. What they say is of no use to a later one.
    epoch: u64,
    /// How many chunks the builds have begun to read. A build reads whatever is there, and
    /// the file can change before anybody notices.
    read: Arc<AtomicU64>,
    /// So many of them are known to be of the file as it was opened. Both only go up,
    /// whatever is deleted or damaged meanwhile.
    proven: Arc<AtomicU64>,
}

/// Counts what a build reads: see [`Opened::read`].
struct Counted {
    test: Arc<dyn RecordTest>,
    read: Arc<AtomicU64>,
}

impl RecordTest for Counted {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        self.test.test(record, cancel)
    }

    fn cannot_match(&self, text: &[u8]) -> bool {
        self.test.cannot_match(text)
    }

    fn needs_number(&self) -> bool {
        self.test.needs_number()
    }

    fn whole_chunk(
        &self,
        container: &dyn Container,
        chunk: &Chunk,
        how: Walk<'_>,
    ) -> Result<Option<Answered>, Error> {
        count_walks(&self.read, || self.test.whole_chunk(container, chunk, how))
    }

    fn is_kept(&self) -> bool {
        self.test.is_kept()
    }
}

impl Opened {
    /// Deletes all of them.
    fn remove_all(&self) {
        for index in self.indexes.list() {
            if let Err(error) = self.indexes.remove(&index.field) {
                tracing::warn!("An index that nobody needs stays: {error}");
            }
        }
        // One that cannot be deleted is not tried again at each look.
        self.proven
            .fetch_max(self.read.load(Ordering::Acquire), Ordering::AcqRel);
    }
}

/// The pass that builds.
struct Run {
    filtered: Filtered,
    track: Arc<Track>,
    /// How often the index of the records had failed before.
    failures_before: u64,
    /// It was done, so what it does now follows a file that has grown.
    was_done: bool,
}

struct Field {
    path: FieldPath,
    state: IndexState,
    /// It was compared with what lies on the disk.
    is_known: bool,
    share: f64,
    bytes: u64,
    /// The most chunks that the index had, as far as anybody has looked. Fewer than these
    /// are a loss: see [`Files::look_for_lost_chunks`].
    chunks: u64,
    built: Option<SystemTime>,
    message: Option<String>,
}

impl Field {
    fn new(path: FieldPath) -> Self {
        Self {
            path,
            state: IndexState::Building,
            is_known: false,
            share: 0.0,
            bytes: 0,
            chunks: 0,
            built: None,
            message: None,
        }
    }

    fn fail(&mut self, message: &Text) {
        self.state = IndexState::Failed;
        self.message = Some(message.to_string());
    }

    /// It has lost chunks.
    fn is_built_again(&mut self) {
        tracing::warn!("The index on {} is damaged, and is built again", self.path);
        (self.state, self.share) = (IndexState::Building, 0.0);
    }

    fn info(&self) -> FieldIndexInfo {
        FieldIndexInfo {
            path: self.path.to_string(),
            index: IndexInfo {
                state: self.state,
                share: self.share,
                bytes: self.bytes,
                built_at: self.built.map(milliseconds),
                message: self.message.clone(),
            },
        }
    }
}

fn milliseconds(time: SystemTime) -> i64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}

impl State {
    fn is_building(&self) -> bool {
        self.has(IndexState::Building)
    }

    fn has(&self, state: IndexState) -> bool {
        self.fields.iter().any(|field| field.state == state)
    }

    /// Those that a build has to hold.
    fn wanted(&self) -> Vec<FieldPath> {
        let is_wanted =
            |field: &&Field| matches!(field.state, IndexState::Building | IndexState::Ready);
        let wanted = self.fields.iter().filter(is_wanted);
        wanted.map(|field| field.path.clone()).collect()
    }

    /// Whether a pass has to run that does not. The file itself is followed also when all
    /// is ready.
    fn needs_run(&self, is_root: bool) -> bool {
        let is_idle = self.run.is_none() || self.is_stale;
        let can_run = !self.is_over && !self.is_paused && !self.is_small;
        is_idle && can_run && (self.is_building() || (is_root && self.has(IndexState::Ready)))
    }

    /// What is ready and has got a new part counts as built just now. The file has grown then,
    /// and the pass was through the new part before anybody looked: a small part takes less
    /// time than there is between two looks.
    fn take_up_new_parts(&mut self, list: &[FieldIndex]) {
        for field in &mut self.fields {
            let is_other = |index: &&FieldIndex| {
                index.field == field.path
                    && (index.bytes, index.built) != (field.bytes, field.built)
            };
            if field.state == IndexState::Ready && list.iter().any(|index| is_other(&index)) {
                field.state = IndexState::Building;
            }
        }
    }

    /// Takes in what lies on the disk. `known` are the chunks of the container, when all
    /// are known. A filter can have met damage just before this, so that there are fewer
    /// chunks: that is not for this to forget.
    fn take_in(&mut self, list: &[FieldIndex], known: Option<u64>) {
        for field in &mut self.fields {
            let Some(index) = list.iter().find(|index| index.field == field.path) else {
                if field.state != IndexState::Failed {
                    (field.bytes, field.built) = (0, None);
                }
                continue;
            };
            (field.bytes, field.built) = (index.bytes, index.built);
            field.chunks = field.chunks.max(index.chunks);
            if let Some(known) = known
                && field.state != IndexState::Ready
            {
                // Exact: there are fewer than 2^53 chunks.
                let share = index.chunks as f64 / known.max(1) as f64;
                field.share = field.share.max(share.min(1.0));
            }
        }
    }
}

/// What the task of a container waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    /// News.
    Wait,
    /// Its turn to build.
    Turn,
    /// Nothing: there is more to do.
    Again,
    End,
}

/// Whether the indexes of a file have a place.
pub(super) enum Home {
    Folder(IndexFolder),
    /// Its state is on the way to the disk.
    Later,
    /// The file is in no session.
    Nowhere,
    /// They cannot be kept, and why.
    Never(&'static Text),
}

/// What was taken back from an [`Indexed`], to be dropped without a lock.
#[derive(Default)]
#[must_use]
pub(super) struct TakenBack {
    _runs: Vec<Run>,
    _permits: Vec<OwnedSemaphorePermit>,
}

impl Indexed {
    fn new(path: ContainerPath) -> Option<Arc<Self>> {
        Some(Arc::new(Self {
            core: convert::container_path(&path)?,
            path,
            served: Arc::default(),
            turn: Mutex::default(),
            state: Mutex::default(),
            news: Arc::new(watch::Sender::new(())),
            has_task: AtomicBool::new(false),
        }))
    }

    fn is_root(&self) -> bool {
        self.path.0.is_empty()
    }

    fn wake(&self) {
        self.news.send_replace(());
    }

    /// Takes everything back, and gives the indexes that were open.
    fn reset(&self, gone: &mut TakenBack, change: impl FnOnce(&mut State)) -> Option<Opened> {
        let opened = {
            let mut state = lock(&self.state);
            state.epoch += 1;
            state.is_stale = false;
            gone._runs.extend(state.run.take());
            gone._permits.extend(state.permit.take());
            let opened = state.opened.take();
            change(&mut state);
            opened
        };
        self.served.change(None);
        self.wake();
        opened
    }

    /// The file on the disk is another one now. The indexes stay open, because nobody else
    /// writes there, and answer nothing.
    fn pause(&self) {
        let gone = {
            let mut state = lock(&self.state);
            state.epoch += 1;
            let epoch = state.epoch;
            (state.is_paused, state.is_stale) = (true, false);
            if let Some(opened) = &mut state.opened {
                opened.epoch = epoch;
            }
            (state.run.take(), state.permit.take())
        };
        drop(gone);
        self.served.change(None);
        self.wake();
    }

    /// Hands these indexes to the filters, if they are still those of the file.
    fn serve(&self, opened: &Opened) {
        let is_current = || {
            let state = lock(&self.state);
            state.epoch == opened.epoch && !state.is_over && !state.is_paused
        };
        if is_current() {
            self.served.change(Some(Arc::clone(&opened.indexes)));
            // Whoever took them back in between has done so before this.
            if !is_current() {
                self.served.change(None);
            }
        }
    }

    /// Changes what is known, unless everything was taken back since `epoch`.
    fn at<T>(&self, epoch: u64, change: impl FnOnce(&mut State) -> T) -> Option<T> {
        let mut state = lock(&self.state);
        (state.epoch == epoch).then(|| change(&mut state))
    }

    /// `None` when the page has nothing to learn from it: see [`ContainerIndexes`].
    fn fields(&self) -> Vec<FieldIndexInfo> {
        let state = lock(&self.state);
        if state.is_small {
            return Vec::new();
        }
        state.fields.iter().map(Field::info).collect()
    }
}

// ------------------------------------------------------------------ those of a file

/// The indexes of an open file.
#[derive(Default)]
pub(super) struct FileIndexes {
    /// By the text of the path of the container. Also those of containers on which there
    /// was only a filter.
    all: Mutex<HashMap<String, Arc<Indexed>>>,
    /// Those that were open when the file was closed or changed its session. Their lists
    /// are not written yet.
    ended: Mutex<Vec<Opened>>,
    /// What they take on the disk.
    bytes: AtomicU64,
    /// The state of the file could not be written into its folder.
    is_homeless: AtomicBool,
    /// The file on the disk is another one than the open one. Each [`State::is_paused`]
    /// follows it, also that of a container which comes later.
    is_changed: AtomicBool,
}

impl File {
    /// What the indexes on fields take, for the page.
    pub(super) fn index_bytes(&self) -> Option<u64> {
        let bytes = self.indexes.bytes.load(Ordering::Acquire);
        (bytes > 0).then_some(bytes)
    }

    /// Its folder is a new one.
    pub(super) fn has_no_indexes(&self) {
        self.indexes.is_homeless.store(false, Ordering::Release);
        self.indexes.bytes.store(0, Ordering::Release);
    }

    /// Asks the disk. Whether it is something new. Blocks.
    pub(super) fn measure_indexes(&self) -> bool {
        let bytes = self.index_folder().map_or(0, |folder| folder.sizes().1);
        self.indexes.bytes.swap(bytes, Ordering::AcqRel) != bytes
    }

    /// Whether its state can come into its folder later.
    pub(super) fn has_no_home(&self) {
        self.indexes.is_homeless.store(true, Ordering::Release);
        self.hold_no_longer();
        self.wake_indexes();
    }

    pub(super) fn indexes_are_homeless(&self) -> bool {
        self.indexes.is_homeless.load(Ordering::Acquire)
    }

    /// `None` for a container that can never have indexes.
    fn indexed(&self, path: &ContainerPath) -> Option<Arc<Indexed>> {
        if self.is_inside_a_line(path) {
            return None;
        }
        let mut all = lock(&self.indexes.all);
        let known = all.get(&key(path));
        if let Some(known) = known {
            return Some(Arc::clone(known));
        }
        let new = Indexed::new(path.clone())?;
        {
            // It would never hear of the end, or of the change.
            let mut state = lock(&new.state);
            state.is_over = self.is_closed();
            state.is_paused = self.is_changed_on_disk();
        }
        all.insert(key(path), Arc::clone(&new));
        Some(new)
    }

    fn is_changed_on_disk(&self) -> bool {
        self.indexes.is_changed.load(Ordering::Acquire)
    }

    fn all_indexed(&self) -> Vec<Arc<Indexed>> {
        lock(&self.indexes.all).values().cloned().collect()
    }

    fn is_inside_a_line(&self, path: &ContainerPath) -> bool {
        self.lines.is_some() && !path.0.is_empty()
    }

    /// The session wants these fields to be indexed. What was built for another session is
    /// taken back. Nothing begins before [`Files::follow_indexes`]. The caller can hold the
    /// hub: the disk is not asked.
    pub(super) fn want_indexes(&self, indexed: &[IndexedFields]) -> TakenBack {
        let mut gone = TakenBack::default();
        let mut wanted: HashMap<String, (ContainerPath, Vec<FieldPath>)> = HashMap::new();
        for known in self.all_indexed() {
            wanted.insert(key(&known.path), (known.path.clone(), Vec::new()));
        }
        for IndexedFields { container, fields } in indexed {
            let entry = wanted.entry(key(container));
            let (_, all) = entry.or_insert_with(|| (container.clone(), Vec::new()));
            for field in fields.iter().filter_map(|text| read_field(text)) {
                // Somebody else can have written the state.
                let is_field = indexed_field(&field).as_ref() == Some(&field);
                if is_field && !all.contains(&field) && all.len() < FIELD_INDEXES_MAX {
                    all.push(field);
                }
            }
        }
        for (path, fields) in wanted.into_values() {
            let Some(indexed) = self.indexed(&path) else {
                continue;
            };
            let opened = indexed.reset(&mut gone, |state| {
                state.fields = fields.into_iter().map(Field::new).collect();
                // Asked with the state locked: a change that comes now is told after this.
                state.is_paused = self.is_changed_on_disk();
                state.is_small = false;
                (state.is_suspect, state.has_repaired) = (false, false);
            });
            lock(&self.indexes.ended).extend(opened);
        }
        gone
    }

    /// The file is closed: its builds end, and no filter reads its indexes any more. To be
    /// called without a lock.
    pub(super) fn end_indexes(&self) {
        let mut gone = TakenBack::default();
        for indexed in self.all_indexed() {
            let opened = indexed.reset(&mut gone, |state| state.is_over = true);
            lock(&self.indexes.ended).extend(opened);
        }
        drop(gone);
    }

    /// Writes the lists of the indexes that have ended, and lets go of them. Blocks.
    pub(super) fn save_ended_indexes(&self) {
        for opened in self.take_ended_indexes() {
            if !self.proves(&opened) {
                opened.remove_all();
            } else if let Err(error) = opened.indexes.save() {
                tracing::warn!("The list of an index is not written: {error}");
            }
        }
    }

    /// Lets go of them without that.
    pub(super) fn drop_ended_indexes(&self) {
        self.take_ended_indexes();
    }

    fn take_ended_indexes(&self) -> Vec<Opened> {
        std::mem::take(&mut *lock(&self.indexes.ended))
    }

    /// Whether these indexes are of the file as it was opened, as far as anybody can tell.
    /// To be asked when no build runs on them, or when one has read all: what is read after
    /// this is not covered. Blocks.
    fn proves(&self, opened: &Opened) -> bool {
        // Before the file is asked: what is read from now on is not covered.
        let read = opened.read.load(Ordering::Acquire);
        if read <= opened.proven.load(Ordering::Acquire) {
            return true;
        }
        let is_same = self.is_as_it_was_read();
        if is_same == Some(true) {
            opened.proven.fetch_max(read, Ordering::AcqRel);
        }
        is_same != Some(false)
    }

    /// Whether the bytes that a build or an export has read are still those of the open file. More at its
    /// end changes nothing. `None` when the disk does not say. Blocks.
    pub(crate) fn is_as_it_was_read(&self) -> Option<bool> {
        let source = Arc::clone(&lock(&self.disk).source);
        // The open handle is what is read, also when nothing or something else lies at the
        // path now: a log can grow and be moved away before anybody has looked.
        if source.is_intact().ok()? {
            return Some(true);
        }
        let files = self.files.upgrade();
        let _still = files.as_ref().map(|files| files.own_copy.hold(&self.path));
        // A document that grew is another one.
        Some(self.kind == FileKind::Jsonl && source.has_grown().ok()?)
    }

    /// The file on the disk is another one than the indexes are about. They answer nothing
    /// until it is read again, or is the same again.
    pub(super) fn pause_indexes(&self) {
        // First: what is made from now on begins with it.
        self.indexes.is_changed.store(true, Ordering::Release);
        self.all_indexed()
            .iter()
            .for_each(|indexed| indexed.pause());
    }

    /// The file is the one that is open, or has grown.
    pub(super) fn go_on_with_indexes(&self) {
        self.indexes.is_changed.store(false, Ordering::Release);
        for indexed in self.all_indexed() {
            let opened = {
                let mut state = lock(&indexed.state);
                let was_paused = std::mem::take(&mut state.is_paused);
                was_paused.then(|| state.opened.clone())
            };
            if let Some(opened) = opened {
                opened.iter().for_each(|opened| indexed.serve(opened));
                indexed.wake();
            }
        }
    }

    /// Something has changed for the builds: the state of the file is kept now, or its
    /// size is another one.
    pub(super) fn wake_indexes(&self) {
        self.all_indexed().iter().for_each(|indexed| indexed.wake());
    }

    /// A filter on this container has ended.
    pub(crate) fn look_for_damage(&self, path: &ContainerPath) {
        let known = lock(&self.indexes.all).get(&key(path)).cloned();
        if let Some(indexed) = known {
            let is_new = {
                let mut state = lock(&indexed.state);
                let can_be = !state.has_repaired && state.has(IndexState::Ready);
                can_be && !std::mem::replace(&mut state.is_suspect, true)
            };
            if is_new {
                indexed.wake();
            }
        }
    }
}

// ------------------------------------------------------------------- what is refused

fn refuse(reason: Text) -> Failure {
    Failure::said(ErrorCode::IndexRefused, reason)
}

/// The path of a field, as the field list writes it. It can come from a state that
/// somebody else wrote.
fn read_field(text: &str) -> Option<FieldPath> {
    /// More than the names of an index can take, each of their bytes escaped.
    const MAX_BYTES: usize = 64 * 1024;
    (text.len() <= MAX_BYTES)
        .then(|| field_path(text).ok())
        .flatten()
}

/// A field path that the user has given, as the index has it.
fn field_to_index(text: &str) -> Result<FieldPath, Failure> {
    let field = read_field(text).as_ref().and_then(indexed_field);
    field.ok_or_else(|| refuse(filters::EXPECTED_FIELD_PATH.clone()))
}

/// Why a build has failed, for the user.
fn failure_of_build(error: Error) -> Text {
    match error {
        Error::NoSpace { .. } => texts::NO_SPACE.clone(),
        Error::Write { reason, .. } => texts::cannot_be_written(reason),
        error => Failure::from(error).text().clone(),
    }
}

impl Files {
    pub(crate) fn fields(&self) -> &Arc<FieldFolders> {
        &self.shared.fields
    }

    /// Whether filters on the container are fast without an index. As long as its end is
    /// not known, only the rest of the file is too small for sure.
    fn is_small(&self, track: &Track) -> bool {
        let extent = track.extent();
        let size = if extent.end_known {
            extent.span.len()
        } else {
            track.bytes().size().saturating_sub(extent.span.start)
        };
        size < self.fields().min_bytes
    }

    /// Why no field of the container can be indexed. The session comes last: it would not
    /// help a small file.
    fn refusal(&self, file: &File, track: &Track) -> Option<IndexRefused> {
        if file.is_inside_a_line(track.job().path()) {
            Some(IndexRefused::Inside)
        } else if self.is_small(track) {
            Some(IndexRefused::Small)
        } else {
            matches!(file.home(), Home::Nowhere).then_some(IndexRefused::Session)
        }
    }

    // ------------------------------------------------------------- what is there

    /// What `index.list` answers. Blocks.
    pub(crate) fn indexes_of(&self, file: &Arc<File>, track: &Arc<Track>) -> ContainerIndexes {
        let path = track.job().path();
        self.open_indexes(file, path);
        let known = lock(&file.indexes.all).get(&key(path)).cloned();
        if let Some(indexed) = &known {
            self.settle(file, indexed, track);
        }
        let mut told = self.facts_of(file, track);
        if told.refused != Some(IndexRefused::Small) {
            told.fields = known.map_or_else(Vec::new, |indexed| indexed.fields());
        }
        told
    }

    /// The same without the fields. Blocks.
    fn facts_of(&self, file: &File, track: &Track) -> ContainerIndexes {
        let path = track.job().path();
        let saved = file.record_index(path);
        let progress = track.progress();
        let size = track.extent().span.len();
        let failure = track.job().failure();
        ContainerIndexes {
            file: file.id,
            container: path.clone(),
            records: IndexInfo {
                state: match (&failure, progress.done) {
                    (_, true) => IndexState::Ready,
                    (Some(_), false) => IndexState::Failed,
                    (None, false) => IndexState::Building,
                },
                share: if progress.done || size == 0 {
                    1.0
                } else {
                    // File sizes are below 2^53, so this is exact.
                    (progress.bytes as f64 / size as f64).min(1.0)
                },
                bytes: saved.map_or(0, |(bytes, _)| bytes),
                built_at: saved.map(|(_, time)| milliseconds(time)),
                message: failure
                    .filter(|_| !progress.done)
                    .map(|failure| failure.message().to_owned()),
            },
            fields: Vec::new(),
            refused: self.refusal(file, track),
        }
    }

    /// Tells the tabs with a view on the container what is there now, and the tab that has
    /// asked. `None`: nobody has a view, so nothing is found out. Blocks.
    pub(crate) fn tell_indexes(&self, file: &Arc<File>, track: &Arc<Track>, tab: Option<u64>) {
        let path = track.job().path();
        if tab.is_none() && !self.hub().has_viewer(file.id, path) {
            return;
        }
        let told = self.facts_of(file, track);
        let known = lock(&file.indexes.all).get(&key(path)).cloned();
        self.send_indexes(file, known.as_deref(), told, tab);
    }

    /// `facts` with the fields as they are at this moment. Under one hold of the hub, so
    /// that a later event never says something older.
    fn send_indexes(
        &self,
        file: &File,
        indexed: Option<&Indexed>,
        mut told: ContainerIndexes,
        tab: Option<u64>,
    ) {
        let hub = self.hub();
        if file.is_closed() {
            return;
        }
        if let Some(indexed) = indexed {
            told.fields = indexed.fields();
            lock(&indexed.state).told = Some(told.clone());
        }
        let path = told.container.clone();
        let event = Event::new(ServerEvent::IndexUpdated(told));
        hub.tell_viewers_of(&event, file.id, &path, tab);
    }

    /// The index of the records of a container is complete, and can be on the disk now.
    pub(super) fn records_are_kept(&self, track: Arc<Track>) {
        let Some(file) = track.job().owner().upgrade() else {
            return;
        };
        file.wake_indexes();
        if file.index_folder().is_none() {
            return;
        }
        let files = self.clone();
        let (work, looks) = (self.work().clone(), Arc::clone(&self.fields().looks));
        self.shared.runtime.spawn(async move {
            let tell = move || files.tell_indexes(&file, &track, None);
            let _ = work.run(&looks, tell).await;
        });
    }

    /// The bytes of a file's indexes have changed.
    fn tell_index_bytes(&self, file: &File) {
        if file.measure_indexes() {
            self.hub().tell_files();
        }
    }

    // --------------------------------------------------------------- for filters

    /// The place for what indexes answer, for the test of a filter on this container.
    /// `None` when it can have none.
    pub(crate) fn reader_for(&self, track: &Track) -> Option<Arc<Reader>> {
        let file = track.job().owner().upgrade()?;
        let indexed = file.indexed(track.job().path())?;
        Some(Reader::new(&indexed.served))
    }

    /// Opens the indexes of a container, if there are any, so that a filter has them from
    /// its first chunk on. Blocks.
    pub(crate) fn open_indexes(&self, file: &Arc<File>, path: &ContainerPath) {
        let known = lock(&file.indexes.all).get(&key(path)).cloned();
        // Some that the session does not name can be left: they go when they are opened.
        let has_any = file.index_bytes().is_some();
        let known = known.or_else(|| has_any.then(|| file.indexed(path)).flatten());
        let Some(indexed) = known else { return };
        let is_needed = {
            let state = lock(&indexed.state);
            (has_any || !state.fields.is_empty()) && state.opened.is_none()
        };
        if is_needed {
            {
                let _turn = lock(&indexed.turn);
                let _ = self.opened(file, &indexed);
            }
            self.tell_index_bytes(file);
        }
    }

    /// The fields that a condition reads, that have no index and could have one.
    pub(crate) fn unindexed(&self, track: &Track, reads: &Reads) -> Vec<String> {
        let Some(file) = track.job().owner().upgrade() else {
            return Vec::new();
        };
        // Without a session too: the page offers to make one.
        let could_be = !file.is_inside_a_line(track.job().path()) && !self.is_small(track);
        if !could_be {
            return Vec::new();
        }
        let known = lock(&file.indexes.all)
            .get(&key(track.job().path()))
            .cloned();
        let known: Vec<FieldPath> = known.map_or_else(Vec::new, |indexed| {
            let state = lock(&indexed.state);
            state.fields.iter().map(|it| it.path.clone()).collect()
        });
        if known.len() >= FIELD_INDEXES_MAX {
            return Vec::new();
        }
        let mut unindexed: Vec<FieldPath> = Vec::new();
        for field in reads.fields.iter().filter_map(indexed_field) {
            // An index on `user` serves `user.id`.
            let is_served = known.iter().any(|known| field.0.starts_with(&known.0));
            if !is_served && !unindexed.contains(&field) {
                unindexed.push(field);
            }
        }
        let unindexed = unindexed.iter().take(UNINDEXED_FIELDS_MAX);
        unindexed.map(ToString::to_string).collect()
    }

    // ---------------------------------------------------------------- the builds

    /// Starts to build what the session wants of a file, and to follow it.
    pub(super) fn follow_indexes(&self, file: &Arc<File>) {
        for indexed in file.all_indexed() {
            if !lock(&indexed.state).fields.is_empty() {
                self.follow(file, &indexed);
            }
        }
    }

    fn follow(&self, file: &Arc<File>, indexed: &Arc<Indexed>) {
        indexed.wake();
        if !indexed.has_task.swap(true, Ordering::AcqRel) {
            let (files, file) = (self.downgrade(), Arc::downgrade(file));
            let task = follow(files, file, Arc::downgrade(indexed));
            self.shared.runtime.spawn(task);
        }
    }

    /// The indexes of a container, opened if they are not yet. The caller has the turn.
    /// Blocks.
    fn opened(&self, file: &File, indexed: &Indexed) -> Result<Opened, Home> {
        let epoch = {
            let mut state = lock(&indexed.state);
            if state
                .opened
                .as_ref()
                .is_some_and(|it| is_given_up(&it.folder))
            {
                // The file could not be read again after its indexes were deleted.
                state.opened = None;
                state.run = None;
                for field in &mut state.fields {
                    if field.state == IndexState::Ready {
                        *field = Field::new(field.path.clone());
                    }
                }
            }
            if let Some(opened) = &state.opened {
                return Ok(opened.clone());
            }
            state.epoch
        };
        let folder = match file.home() {
            Home::Folder(folder) => folder,
            home => return Err(home),
        };
        let opened = Opened {
            indexes: self.fields().open(&folder, &indexed.core),
            folder,
            epoch,
            read: Arc::default(),
            proven: Arc::default(),
        };
        {
            let mut state = lock(&indexed.state);
            if state.epoch != epoch || state.is_over {
                return Err(Home::Later);
            }
            state.opened = Some(opened.clone());
        }
        Self::remove_unwanted(indexed, &opened);
        indexed.serve(&opened);
        Ok(opened)
    }

    /// Deletes the indexes that the session does not name. A crash can leave one, just after
    /// it was asked for. Nobody else would ever give back its room.
    fn remove_unwanted(indexed: &Indexed, opened: &Opened) {
        for index in opened.indexes.list() {
            let is_wanted = indexed.at(opened.epoch, |state| {
                state.fields.iter().any(|field| field.path == index.field)
            });
            if is_wanted == Some(false)
                && let Err(error) = opened.indexes.remove(&index.field)
            {
                tracing::warn!("An index that nobody needs stays: {error}");
            }
        }
    }

    /// Finds out how much of the wanted indexes lies on the disk. One that is complete is
    /// ready before a pass has looked at it. Blocks.
    fn settle(&self, file: &File, indexed: &Indexed, track: &Track) {
        let is_known = lock(&indexed.state).fields.iter().all(|it| it.is_known);
        if is_known {
            return;
        }
        let _turn = lock(&indexed.turn);
        let Ok(opened) = self.opened(file, indexed) else {
            return;
        };
        self.settle_with(file, &opened, indexed, track);
    }

    fn settle_with(&self, file: &File, opened: &Opened, indexed: &Indexed, track: &Track) {
        let list = opened.indexes.list();
        let chunks = track.chunks();
        let known = chunks.complete.then_some(chunks.known);
        let mut state = lock(&indexed.state);
        if state.epoch != opened.epoch {
            return;
        }
        let fields = state.fields.iter();
        let new: Vec<FieldPath> = fields
            .filter(|field| !field.is_known)
            .map(|field| field.path.clone())
            .collect();
        state.take_in(&list, known);
        for field in state.fields.iter_mut().filter(|it| new.contains(&it.path)) {
            field.is_known = true;
            // The last chunk of a file of lines is never kept. That of a document is.
            let kept = known.map(|known| known.saturating_sub(u64::from(file.lines.is_some())));
            let now = list.iter().find(|index| index.field == field.path);
            let now = now.map_or(0, |index| index.chunks);
            let is_whole = kept.is_some_and(|kept| now >= kept);
            if field.state == IndexState::Building && field.built.is_some() && is_whole {
                (field.state, field.share) = (IndexState::Ready, 1.0);
            }
        }
    }

    /// Looks what is to be done for a container, and does it. Blocks.
    fn look_at_indexes(&self, file: &Arc<File>, indexed: &Arc<Indexed>) -> Next {
        let next = self.do_what_is_next(file, indexed);
        // Whatever has ended the build: nobody else asks for the file then.
        if next != Next::End && lock(&indexed.state).run.is_none() {
            self.are_proven(file, indexed);
        }
        next
    }

    /// Whether the indexes are of the open file. If not, the file has changed while they were
    /// built, and nobody has noticed it. They are deleted, because they would be believed as
    /// soon as the file is the same again. Blocks.
    fn are_proven(&self, file: &Arc<File>, indexed: &Indexed) -> bool {
        let Some(opened) = lock(&indexed.state).opened.clone() else {
            return true;
        };
        if file.proves(&opened) {
            return true;
        }
        indexed.pause();
        {
            let _turn = lock(&indexed.turn);
            opened.remove_all();
            let mut state = lock(&indexed.state);
            // Another session can have begun with the file meanwhile.
            let is_this = |now: &Opened| Arc::ptr_eq(&now.indexes, &opened.indexes);
            let is_current = state.opened.as_ref().is_some_and(is_this);
            for field in state.fields.iter_mut().filter(|_| is_current) {
                if matches!(field.state, IndexState::Building | IndexState::Ready) {
                    *field = Field::new(field.path.clone());
                } else {
                    (field.bytes, field.chunks, field.built) = (0, 0, None);
                    field.share = 0.0;
                }
            }
        }
        self.tell_index_bytes(file);
        // The page hears of the change, or the build goes on when it was undone.
        self.check(file);
        false
    }

    fn do_what_is_next(&self, file: &Arc<File>, indexed: &Arc<Indexed>) -> Next {
        let is_root = indexed.is_root();
        let (epoch, is_idle, gone) = {
            let mut state = lock(&indexed.state);
            if state.is_over || file.is_closed() {
                return Next::End;
            }
            let is_building = state.is_building();
            let is_idle = !is_building && !state.has(IndexState::Ready);
            // It was stopped just when it began.
            let is_too_late = is_idle || (state.is_stale && !state.needs_run(is_root));
            state.is_stale &= !is_too_late;
            let run = if is_too_late { state.run.take() } else { None };
            // Its turn can come too late, too.
            let permit = if is_building {
                None
            } else {
                state.permit.take()
            };
            (state.epoch, is_idle, (run, permit))
        };
        drop(gone);
        if is_idle {
            return Next::Wait;
        }
        // The one that a build holds, or somebody else.
        let track = match self.track_of(file, indexed) {
            Ok(Some(track)) => track,
            Ok(None) => return Next::Wait,
            Err(failure) => return Self::give_up(indexed, epoch, failure.text()),
        };
        if self.is_small(&track) {
            return self.is_too_small(file, indexed, epoch);
        }
        lock(&indexed.state).is_small = false;
        if let Some(reason) = Self::never_begins(file, indexed) {
            return Self::give_up(indexed, epoch, reason);
        }
        self.settle(file, indexed, &track);
        self.look_for_lost_chunks(indexed);
        if lock(&indexed.state).needs_run(is_root) {
            let next = self.begin_to_build(file, indexed, &track);
            if next != Next::Again {
                return next;
            }
        }
        self.look_at_build(file, indexed)
    }

    /// The container has turned out to be so small that it needs no index: the end of a list
    /// in a document is found late. The session still names the fields, because the list can
    /// be large in the next version of the file. But no page is shown them now, so nothing
    /// is built, and what lies on the disk goes.
    fn is_too_small(&self, file: &File, indexed: &Indexed, epoch: u64) -> Next {
        let gone = indexed.at(epoch, |state| {
            state.is_stale = false;
            let was_small = std::mem::replace(&mut state.is_small, true);
            (was_small, state.run.take(), state.permit.take())
        });
        let Some((was_small, run, permit)) = gone else {
            return Next::Again;
        };
        // Others can build now.
        drop((run, permit));
        if was_small {
            return Next::Wait;
        }
        let _turn = lock(&indexed.turn);
        let Ok(opened) = self.opened(file, indexed) else {
            return Next::Wait;
        };
        opened.remove_all();
        indexed.at(opened.epoch, |state| {
            for field in &mut state.fields {
                *field = Field::new(field.path.clone());
            }
        });
        self.tell_index_bytes(file);
        Next::Wait
    }

    /// Why a build that waits for its file will never begin. It is said at once.
    fn never_begins(file: &File, indexed: &Indexed) -> Option<&'static Text> {
        let is_waiting = {
            let state = lock(&indexed.state);
            state.is_paused && state.is_building()
        };
        match is_waiting.then(|| file.home()) {
            Some(Home::Never(reason)) => Some(reason),
            _ => None,
        }
    }

    /// The container, when somebody needs it now: a build does.
    fn track_of(&self, file: &Arc<File>, indexed: &Indexed) -> Result<Option<Arc<Track>>, Failure> {
        let is_needed = {
            let state = lock(&indexed.state);
            if let Some(run) = &state.run {
                return Ok(Some(Arc::clone(&run.track)));
            }
            state.is_building() || indexed.is_root()
        };
        // A list is found when the index of the document has come to it. Its end wakes this.
        let is_there = indexed.is_root() || file.root.progress().done;
        if !is_there || (!is_needed && !lock(&indexed.state).is_suspect) {
            return Ok(None);
        }
        let track = file.track(&indexed.path, &Cancel::new());
        match track {
            Ok(track) => Ok(Some(track)),
            // It is told in another way.
            Err(failure) if failure.code() == ErrorCode::Changed => {
                self.check(file);
                Ok(None)
            }
            Err(failure) => Err(failure),
        }
    }

    /// Marks what is being built as failed.
    fn give_up(indexed: &Indexed, epoch: u64, message: &Text) -> Next {
        let gone = indexed.at(epoch, |state| {
            let is_building = state.is_building();
            for field in &mut state.fields {
                // One that is ready can fail only when it cannot follow the file.
                let fails = field.state == IndexState::Building
                    || (!is_building && field.state == IndexState::Ready);
                if fails {
                    field.fail(message);
                }
            }
            state.is_stale = false;
            (state.run.take(), state.permit.take())
        });
        drop(gone);
        Next::Wait
    }

    /// Opens a pass for all fields that are wanted. [`Next::Again`]: it runs.
    fn begin_to_build(&self, file: &Arc<File>, indexed: &Arc<Indexed>, track: &Arc<Track>) -> Next {
        let _turn = lock(&indexed.turn);
        let epoch = lock(&indexed.state).epoch;
        let opened = match self.opened(file, indexed) {
            Ok(opened) => opened,
            // They stay where they are until the file has a place in a session.
            Err(Home::Later | Home::Nowhere | Home::Folder(_)) => return Next::Wait,
            Err(Home::Never(reason)) => return Self::give_up(indexed, epoch, reason),
        };
        let epoch = opened.epoch;
        let (wanted, old) = {
            let mut state = lock(&indexed.state);
            if state.epoch != epoch || !state.needs_run(indexed.is_root()) {
                return Next::Again;
            }
            // What was ready needs no turn: it is only looked through.
            if state.is_building() && state.permit.is_none() {
                return Next::Turn;
            }
            state.is_stale = false;
            (state.wanted(), state.run.take())
        };
        // It gives its chunks back.
        drop(old);
        let test: Arc<dyn RecordTest> = match opened.indexes.build(&wanted) {
            Ok(test) => Arc::new(Counted {
                test,
                read: Arc::clone(&opened.read),
            }),
            Err(error) => return Self::give_up(indexed, epoch, &failure_of_build(error)),
        };
        // A reader does not see fields that are new.
        indexed.serve(&opened);
        let number = self.fields().passes.fetch_add(1, Ordering::Relaxed);
        // No filter has such a name, and no two builds have the same.
        let name = format!("index:{number}");
        let news = Arc::clone(&indexed.news);
        let news: News = Arc::new(move || {
            news.send_replace(());
        });
        let failures_before = track.index_failures();
        let filtered = match self.passes().open(track, &name, test, 0, news) {
            Ok(filtered) => filtered,
            Err(failure) => return Self::give_up(indexed, epoch, failure.text()),
        };
        let run = Run {
            filtered,
            track: Arc::clone(track),
            failures_before,
            was_done: false,
        };
        let unwanted = {
            let mut state = lock(&indexed.state);
            if state.epoch == epoch && !state.is_over && !state.is_paused {
                // The user can have stopped it meanwhile.
                state.is_stale = state.wanted() != wanted;
                state.run.replace(run)
            } else {
                Some(run)
            }
        };
        drop(unwanted);
        // Beside the pass, and after it was opened: when it fails, it ends the pass.
        track.job().start_index(self);
        Next::Again
    }

    /// Takes in how far the pass is.
    fn look_at_build(&self, file: &Arc<File>, indexed: &Arc<Indexed>) -> Next {
        let (count, failure, track, failures_before, opened) = {
            let state = lock(&indexed.state);
            let (Some(run), Some(opened)) = (&state.run, state.opened.clone()) else {
                return Next::Wait;
            };
            (
                run.filtered.count(),
                run.filtered.failure(),
                Arc::clone(&run.track),
                run.failures_before,
                opened,
            )
        };
        // An index from the disk is thrown away when it turns out not to fit.
        track.job().keep_indexing(self);
        if let Some(error) = failure {
            return self.build_has_failed(file, indexed, &opened, &track, error, failures_before);
        }
        if count.done {
            return self.build_is_done(file, indexed, &opened, &track);
        }
        let list = opened.indexes.list();
        let chunks = track.chunks();
        let known = chunks.complete.then_some(chunks.known);
        let mut state = lock(&indexed.state);
        if state.epoch != opened.epoch {
            return Next::Again;
        }
        let was_done = state
            .run
            .as_mut()
            .is_some_and(|run| std::mem::take(&mut run.was_done));
        if was_done {
            // The file has grown.
            for field in &mut state.fields {
                if field.state == IndexState::Ready {
                    (field.state, field.share) = (IndexState::Building, 0.0);
                }
            }
        }
        for field in &mut state.fields {
            if field.state == IndexState::Building {
                field.share = field.share.max(count.share);
            }
        }
        state.take_in(&list, known);
        Next::Wait
    }

    fn build_is_done(
        &self,
        file: &Arc<File>,
        indexed: &Arc<Indexed>,
        opened: &Opened,
        track: &Arc<Track>,
    ) -> Next {
        // Before any page hears that they are ready.
        if !self.are_proven(file, indexed) {
            return Next::Wait;
        }
        if Self::has_lost_chunks(indexed, opened) {
            return Next::Again;
        }
        let now = Instant::now();
        let has_ended = {
            let list = opened.indexes.list();
            let mut state = lock(&indexed.state);
            if state.epoch == opened.epoch {
                state.take_up_new_parts(&list);
            }
            state.is_building()
        };
        if !has_ended {
            let gone = {
                let mut state = lock(&indexed.state);
                if let Some(run) = &mut state.run {
                    run.was_done = true;
                }
                if indexed.is_root() {
                    None
                } else {
                    state.run.take()
                }
            };
            drop(gone);
            return Next::Wait;
        }
        let is_due = {
            let state = lock(&indexed.state);
            let is_first = state.permit.is_some();
            let last = state.listed_at;
            is_first || last.is_none_or(|last| now.duration_since(last) >= LISTS_INTERVAL)
        };
        if is_due {
            lock(&indexed.state).listed_at = Some(now);
            if let Err(error) = opened.indexes.save() {
                // They save only time.
                tracing::warn!("The list of an index is not written: {error}");
            }
        }
        let list = opened.indexes.list();
        let chunks = track.chunks();
        let gone = {
            let mut state = lock(&indexed.state);
            // It can have been stopped, or have got another field, meanwhile.
            let is_current = |run: &Run| run.filtered.count().done;
            let is_same = state.epoch == opened.epoch && !state.is_stale;
            if !is_same || !state.run.as_ref().is_some_and(is_current) {
                return Next::Again;
            }
            state.take_in(&list, chunks.complete.then_some(chunks.known));
            for field in &mut state.fields {
                if field.state == IndexState::Building {
                    (field.state, field.share) = (IndexState::Ready, 1.0);
                    field.message = None;
                }
            }
            if let Some(run) = &mut state.run {
                run.was_done = true;
            }
            // Whoever holds a container inside a document keeps it open.
            let run = if indexed.is_root() {
                None
            } else {
                state.run.take()
            };
            (run, state.permit.take())
        };
        drop(gone);
        self.tell_index_bytes(file);
        Next::Wait
    }

    fn build_has_failed(
        &self,
        file: &Arc<File>,
        indexed: &Arc<Indexed>,
        opened: &Opened,
        track: &Arc<Track>,
        error: Error,
        failures_before: u64,
    ) -> Next {
        let next = match error {
            Error::Changed => {
                let failure = track.failure_of_pass(Error::Changed, failures_before);
                if failure.code() == ErrorCode::Changed {
                    // That is no failure to show: the file is closed, or the page hears
                    // that it is another one.
                    indexed.pause();
                    self.check(file);
                    Next::Wait
                } else {
                    Self::give_up(indexed, opened.epoch, failure.text())
                }
            }
            Error::Cancelled => Next::Wait,
            Error::IndexRefused { reason } => {
                let there: Vec<FieldPath> = opened
                    .indexes
                    .list()
                    .into_iter()
                    .map(|it| it.field)
                    .collect();
                self.is_refused(file, indexed, opened.epoch, &there, &reason)
            }
            error => Self::give_up(indexed, opened.epoch, &failure_of_build(error)),
        };
        self.tell_index_bytes(file);
        next
    }

    /// One of the indexes has turned out to be too large: it is not `there` any more. The
    /// others are built again. Or there is no room for any of them.
    fn is_refused(
        &self,
        file: &File,
        indexed: &Indexed,
        epoch: u64,
        there: &[FieldPath],
        reason: &Text,
    ) -> Next {
        let refused = indexed.at(epoch, |state| {
            let mut too_large = Vec::new();
            for field in &mut state.fields {
                let is_wanted = matches!(field.state, IndexState::Building | IndexState::Ready);
                if is_wanted && !there.contains(&field.path) {
                    (field.bytes, field.chunks, field.built) = (0, 0, None);
                    field.fail(reason);
                    too_large.push(field.path.clone());
                }
            }
            state.is_stale = false;
            (too_large, state.run.take())
        });
        let Some((too_large, gone)) = refused else {
            return Next::Again;
        };
        drop(gone);
        if too_large.is_empty() {
            return Self::give_up(indexed, epoch, reason);
        }
        // The next start would find out the same.
        self.change_state(file, &indexed.path, |fields| {
            fields.retain(|text| read_field(text).is_none_or(|field| !too_large.contains(&field)));
        });
        Next::Again
    }

    /// Whether the indexes have lost chunks that the pass was done with already: a filter has
    /// met damage while the file grew, or somebody has deleted one of their files. Then they
    /// are built again, once.
    fn has_lost_chunks(indexed: &Indexed, opened: &Opened) -> bool {
        if lock(&indexed.state).has_repaired {
            return false;
        }
        let list = opened.indexes.list();
        let mut state = lock(&indexed.state);
        if state.epoch != opened.epoch {
            return false;
        }
        let mut is_damaged = false;
        for field in &mut state.fields {
            let is_wanted = matches!(field.state, IndexState::Building | IndexState::Ready);
            let has_lost = |index: &FieldIndex| index.field == field.path && index.lost > 0;
            if is_wanted && list.iter().any(has_lost) {
                field.is_built_again();
                is_damaged = true;
            }
        }
        if is_damaged {
            (state.is_stale, state.has_repaired) = (true, true);
        }
        is_damaged
    }

    /// Whether a filter has met damage: then there are fewer chunks than before. They are
    /// built again, once.
    fn look_for_lost_chunks(&self, indexed: &Indexed) {
        let opened = {
            let mut state = lock(&indexed.state);
            let can_be = std::mem::take(&mut state.is_suspect) && !state.has_repaired;
            state.opened.clone().filter(|_| can_be)
        };
        let Some(opened) = opened else { return };
        let list = opened.indexes.list();
        let mut state = lock(&indexed.state);
        if state.epoch != opened.epoch {
            return;
        }
        let mut is_damaged = false;
        for field in &mut state.fields {
            let now = list.iter().find(|index| index.field == field.path);
            let now = now.map_or(0, |index| index.chunks);
            if field.state == IndexState::Ready && now < field.chunks {
                field.is_built_again();
                is_damaged = true;
            } else if field.state == IndexState::Ready {
                // What was built after the file had grown counts later.
                field.chunks = now;
            }
        }
        if is_damaged {
            (state.is_stale, state.has_repaired) = (true, true);
        }
    }

    // ----------------------------------------------------------- what the user asks

    /// Changes the fields that the session has for a container.
    fn change_state(
        &self,
        file: &File,
        path: &ContainerPath,
        change: impl FnOnce(&mut Vec<String>),
    ) {
        let (Some(current), Some(key)) = (self.current(), file.key()) else {
            return;
        };
        Self::change_state_of(&current, &key, path, change);
        current.tell_refused(self);
    }

    fn change_state_of(
        current: &Current,
        key: &crate::saved_sessions::FileKey,
        path: &ContainerPath,
        change: impl FnOnce(&mut Vec<String>),
    ) {
        current.locked().change(|state: &mut SessionState| {
            let Some(file) = state.files.iter_mut().find(|file| file.key == *key) else {
                return;
            };
            let is_this = |indexed: &&mut IndexedFields| indexed.container == *path;
            match file.indexed.iter_mut().find(is_this) {
                Some(indexed) => change(&mut indexed.fields),
                None => {
                    let mut fields = Vec::new();
                    change(&mut fields);
                    file.indexed.push(IndexedFields {
                        container: path.clone(),
                        fields,
                    });
                }
            }
            file.indexed.retain(|indexed| !indexed.fields.is_empty());
        });
        current.is_due_in(SESSION_WRITE_DELAY);
    }

    /// Notes the names that lead to a container with indexes, so that it is found again
    /// when the document has changed. It can read much of the file, so nobody waits for it.
    /// Blocks.
    pub(crate) fn name_indexed(&self, file: &File, path: &ContainerPath) {
        // It ends with the file.
        let cancel = file.root.job().signal();
        let names = (!path.0.is_empty()).then(|| file.names_of(path, cancel));
        let Some(names) = names.flatten() else { return };
        let _step = self.in_one_step();
        let (Some(current), Some(key)) = (self.current(), file.key()) else {
            return;
        };
        current.locked().change(|state| {
            let is_this = |known: &NamedContainer| known.file == key && known.container == *path;
            let is_indexed = |file: &SavedFile| {
                file.key == key && file.indexed.iter().any(|it| it.container == *path)
            };
            if state.files.iter().any(is_indexed) && !state.named.iter().any(is_this) {
                state.named.push(NamedContainer {
                    file: key.clone(),
                    container: path.clone(),
                    names,
                });
            }
        });
        current.is_due_in(SESSION_WRITE_DELAY);
    }

    /// `index.create`: indexes these fields, or goes on with them. Blocks.
    ///
    /// # Errors
    ///
    /// `no_session`; `index_refused` with a sentence; `not_open`.
    pub(crate) fn index_fields(
        &self,
        file: &Arc<File>,
        track: &Arc<Track>,
        texts: &[String],
    ) -> Result<(), Failure> {
        let path = track.job().path();
        match self.refusal(file, track) {
            Some(IndexRefused::Session) if self.current().is_some() => {
                return Err(refuse(texts::FILE_NOT_IN_SESSION.clone()));
            }
            Some(IndexRefused::Session) => return Err(no_session()),
            Some(IndexRefused::Small) => return Err(refuse(texts::FILE_IS_SMALL.clone())),
            Some(IndexRefused::Inside) => return Err(refuse(texts::LIST_IN_RECORD.clone())),
            None => {}
        }
        let mut wanted: Vec<FieldPath> = Vec::new();
        for text in texts {
            let field = field_to_index(text)?;
            if !wanted.contains(&field) {
                wanted.push(field);
            }
        }
        let indexed = file.indexed(path).ok_or_else(|| not_open(NotOpen::File))?;
        {
            let _turn = lock(&indexed.turn);
            let new = {
                let state = lock(&indexed.state);
                let is_new = |field: &&FieldPath| state.fields.iter().all(|it| it.path != **field);
                let new: Vec<FieldPath> = wanted.iter().filter(is_new).cloned().collect();
                if state.fields.len() + new.len() > FIELD_INDEXES_MAX {
                    return Err(refuse(texts::too_many(FIELD_INDEXES_MAX as u64)));
                }
                new
            };
            // Without their files there is nothing to answer for. Any other error is told
            // at the index.
            if !new.is_empty()
                && let Ok(opened) = self.opened(file, &indexed)
                && let Err(Error::IndexRefused { reason }) = opened.indexes.build(&new)
            {
                for field in &new {
                    let _ = opened.indexes.remove(field);
                }
                return Err(refuse(reason));
            }
            // The session of the file, and what is wanted there, in one step.
            let _step = self.in_one_step();
            let (Some(current), Some(key)) = (self.current(), file.key()) else {
                return Err(if self.current().is_some() {
                    not_open(NotOpen::File)
                } else {
                    no_session()
                });
            };
            {
                let mut state = lock(&indexed.state);
                if state.is_over || file.is_closed() {
                    return Err(not_open(NotOpen::File));
                }
                let mut is_any = false;
                for field in &wanted {
                    match state.fields.iter_mut().find(|it| it.path == *field) {
                        // It stays as it is.
                        Some(known) if known.state == IndexState::Ready => continue,
                        Some(known) => {
                            known.state = IndexState::Building;
                            known.message = None;
                        }
                        None => state.fields.push(Field::new(field.clone())),
                    }
                    is_any = true;
                }
                state.is_stale |= is_any;
            }
            Self::change_state_of(&current, &key, path, |fields| {
                for field in wanted.iter().map(ToString::to_string) {
                    if !fields.contains(&field) {
                        fields.push(field);
                    }
                }
            });
            current.tell_refused(self);
        }
        self.follow(file, &indexed);
        Ok(())
    }

    /// `index.stop`: ends the build of a container. What is built stays, and is used.
    /// Blocks.
    pub(crate) fn stop_indexes(&self, file: &Arc<File>, path: &ContainerPath) {
        let known = lock(&file.indexes.all).get(&key(path)).cloned();
        let Some(indexed) = known else { return };
        let (gone, opened) = {
            let mut state = lock(&indexed.state);
            if !state.is_building() {
                return;
            }
            for field in &mut state.fields {
                if field.state == IndexState::Building {
                    field.state = IndexState::Stopped;
                }
            }
            state.is_stale = false;
            (
                (state.run.take(), state.permit.take()),
                state.opened.clone(),
            )
        };
        let track = gone.0.as_ref().map(|run| Arc::clone(&run.track));
        drop(gone);
        if let Some(opened) = opened {
            // More can have been built since the last look.
            let list = opened.indexes.list();
            let chunks = track.map(|track| track.chunks());
            let known = chunks.filter(|chunks| chunks.complete);
            let known = known.map(|chunks| chunks.known);
            indexed.at(opened.epoch, |state| state.take_in(&list, known));
            if let Err(error) = opened.indexes.save() {
                tracing::warn!("The list of an index is not written: {error}");
            }
        }
        // Those that are ready go on with the file.
        indexed.wake();
        self.tell_index_bytes(file);
    }

    /// `index.delete`. Nothing happens for a field without an index. Blocks.
    ///
    /// # Errors
    ///
    /// `write_failed`: that one and those after it are still there.
    pub(crate) fn delete_indexes(
        &self,
        file: &Arc<File>,
        path: &ContainerPath,
        texts: &[String],
    ) -> Result<(), Failure> {
        let known = lock(&file.indexes.all).get(&key(path)).cloned();
        let Some(indexed) = known else {
            return Ok(());
        };
        let mut deleted = Ok(());
        for field in texts.iter().filter_map(|text| read_field(text)) {
            let _turn = lock(&indexed.turn);
            let is_there = lock(&indexed.state)
                .fields
                .iter()
                .any(|it| it.path == field);
            if !is_there {
                continue;
            }
            if let Ok(opened) = self.opened(file, &indexed) {
                deleted = opened.indexes.remove(&field).map_err(Failure::from);
                if deleted.is_err() {
                    break;
                }
            }
            lock(&indexed.state).fields.retain(|it| it.path != field);
            let text = field.to_string();
            let _step = self.in_one_step();
            self.change_state(file, path, |fields| fields.retain(|other| *other != text));
        }
        let opened = lock(&indexed.state).opened.clone();
        // Nobody needs the deleted ones any more.
        if let Some(opened) = opened {
            indexed.serve(&opened);
        }
        indexed.wake();
        self.tell_index_bytes(file);
        deleted
    }
}

/// Builds the indexes of a container, and tells the pages how far they are, until the file
/// is closed.
async fn follow(files: WeakFiles, file: Weak<File>, indexed: Weak<Indexed>) {
    let Some(mut news) = indexed.upgrade().map(|indexed| indexed.news.subscribe()) else {
        return;
    };
    let mut looks = Looks::new();
    let mut pace = Pace::new();
    loop {
        looks.next().await;
        news.mark_unchanged();
        let (next, due) = {
            let (Some(files), Some(file), Some(indexed)) =
                (files.upgrade(), file.upgrade(), indexed.upgrade())
            else {
                return;
            };
            let (work, looks) = (files.work().clone(), Arc::clone(&files.fields().looks));
            let look = {
                let (files, file, indexed) =
                    (files.clone(), Arc::clone(&file), Arc::clone(&indexed));
                move || {
                    let next = files.look_at_indexes(&file, &indexed);
                    let track = file.held_track(&indexed.path);
                    let facts = track.map(|track| files.facts_of(&file, &track));
                    (next, facts)
                }
            };
            // A panic is told by the thread itself.
            let Ok((next, facts)) = work.run(&looks, look).await else {
                let epoch = lock(&indexed.state).epoch;
                Files::give_up(&indexed, epoch, &texts::FAULT);
                continue;
            };
            let due = facts.and_then(|facts| {
                files.tell_if_new(&file, &indexed, facts, &mut pace, Instant::now())
            });
            (next, due)
        };
        let changed = match next {
            Next::End => return,
            Next::Again => continue,
            Next::Turn => {
                let turns = files
                    .upgrade()
                    .map(|files| Arc::clone(&files.fields().turns));
                let Some(turns) = turns else { return };
                tokio::select! {
                    permit = turns.acquire_owned() => {
                        let Some(indexed) = indexed.upgrade() else { return };
                        // One that is stopped meanwhile gives it back at the next look.
                        let mut state = lock(&indexed.state);
                        if !state.is_over {
                            state.permit = permit.ok();
                        }
                        continue;
                    }
                    changed = news.changed() => changed,
                    () = until(due) => Ok(()),
                }
            }
            Next::Wait => {
                if due.is_none() {
                    looks.begin_again();
                }
                tokio::select! {
                    changed = news.changed() => changed,
                    () = until(due) => Ok(()),
                }
            }
        };
        if changed.is_err() {
            return;
        }
    }
}

/// Never, when nothing is due.
async fn until(due: Option<Instant>) {
    match due {
        Some(due) => sleep_until(due).await,
        None => std::future::pending().await,
    }
}

impl Files {
    /// Tells what has changed since the last event, when it is time. Gives when it is
    /// time otherwise.
    fn tell_if_new(
        &self,
        file: &File,
        indexed: &Indexed,
        facts: ContainerIndexes,
        pace: &mut Pace,
        now: Instant,
    ) -> Option<Instant> {
        let (is_new, is_last) = {
            let fields = indexed.fields();
            let state = lock(&indexed.state);
            let is_new = state.told.as_ref().is_none_or(|told| {
                // The progress of the records has an event of its own.
                (told.fields != fields)
                    || (told.records.bytes, told.records.built_at)
                        != (facts.records.bytes, facts.records.built_at)
                    || told.refused != facts.refused
            });
            (is_new, !state.is_building())
        };
        if !is_new {
            return None;
        }
        let due = pace.due(now, is_last);
        if due.is_none() {
            pace.told(now);
            self.send_indexes(file, Some(indexed), facts, None);
        }
        due
    }
}

/// For the tests: the chunks that the index on a field holds.
pub(crate) fn indexed_chunks(files: &Files, file: FileId, field: &str) -> Option<u64> {
    let file = files.get(file).ok()?;
    let indexed = file.indexed(&ContainerPath(Vec::new()))?;
    let opened = lock(&indexed.state).opened.clone()?;
    let list = opened.indexes.list();
    let index = list.iter().find(|index| index.field.to_string() == field)?;
    Some(index.chunks)
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;

    use bigjson_core::limits::{CHUNK_BYTES, SESSION_INDEX_SAVE_INTERVAL};
    use bigjson_core::source::SourceFile;

    use super::*;
    use crate::browse::Access;
    use crate::folders::Folders;
    use crate::saved_sessions::SavedSessions;
    use crate::server::testing::{Clock, PassGate, runtime};
    use crate::server::work::Work;

    const PATIENCE: Duration = Duration::from_secs(20);

    /// Files in a session, without a server. The folder is that of the first one.
    fn in_session(hooks: Hooks, content: &str) -> (tempfile::TempDir, Files, Arc<File>) {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.jsonl");
        std::fs::write(&path, content).expect("it is written");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&folders);
        let sessions = SavedSessions::new(&folders, None).expect("a folder");
        let locked = sessions.create("a", SessionState::default());
        let (notices, _) = tokio::sync::mpsc::unbounded_channel();
        let locked = locked.expect("a session");
        let current = Arc::new(Current::new(locked, None, None, &hooks, notices));
        let files = Files::new(folders, access, true, Work::new(), hooks);
        files.restore(&current);
        let file = files.open(&path, None).expect("it opens");
        (folder, files, file)
    }

    fn any_size() -> Hooks {
        Hooks {
            no_watcher: true,
            field_index_min: Some(1),
            ..Hooks::default()
        }
    }

    /// Waits until each of these has this state, and gives what the page sees.
    fn wait_for(file: &Arc<File>, wanted: &[(&str, IndexState)]) -> Vec<FieldIndexInfo> {
        let until = std::time::Instant::now() + Duration::from_secs(20);
        let indexed = file.indexed(&ContainerPath(Vec::new())).expect("a file");
        loop {
            let fields = indexed.fields();
            let states = fields.iter().map(|it| (it.path.as_str(), it.index.state));
            if states.eq(wanted.iter().copied()) {
                return fields;
            }
            assert!(
                std::time::Instant::now() < until,
                "not {wanted:?}: {fields:?}"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn create(files: &Files, file: &Arc<File>, fields: &[&str]) {
        let fields: Vec<String> = fields.iter().map(ToString::to_string).collect();
        let created = files.index_fields(file, &file.root, &fields);
        created.expect("they can be indexed");
    }

    /// Whoever waits for a turn can get it just when the build is stopped.
    #[test]
    fn a_turn_that_comes_after_a_stop_is_given_back() {
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let (_folder, files, file) = in_session(any_size(), &"{\"a\":1}\n".repeat(400_000));
        create(&files, &file, &["a"]);
        wait_for(&file, &[("a", IndexState::Ready)]);
        let indexed = file.indexed(&ContainerPath(Vec::new())).expect("a file");
        let turns = Arc::clone(&files.fields().turns);
        let until = std::time::Instant::now() + Duration::from_secs(20);
        while turns.available_permits() < BUILDS_MAX {
            assert!(
                std::time::Instant::now() < until,
                "the build keeps its turn"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        for state in [IndexState::Ready, IndexState::Stopped] {
            let turn = Arc::clone(&turns).try_acquire_owned().expect("a turn");
            {
                let mut now = lock(&indexed.state);
                now.fields[0].state = state;
                now.permit = Some(turn);
            }
            files.look_at_indexes(&file, &indexed);
            assert_eq!(turns.available_permits(), BUILDS_MAX, "{state:?}");
        }
    }

    /// The pass is through the new part of a file before anybody looks how far it is.
    #[test]
    fn a_new_part_that_is_indexed_between_two_looks_is_seen() {
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        // The last chunk is never kept, so one of these is.
        let lines = "{\"a\":1}\n".repeat(6 << 17);
        let (_folder, files, file) = in_session(any_size(), &lines);
        create(&files, &file, &["a"]);
        let before = wait_for(&file, &[("a", IndexState::Ready)]).remove(0).index;
        let indexed = file.indexed(&ContainerPath(Vec::new())).expect("a file");
        let opened = lock(&indexed.state).opened.clone().expect("it is open");
        let bytes = || opened.indexes.list()[0].bytes;
        assert_eq!(bytes(), before.bytes);
        let until = std::time::Instant::now() + PATIENCE;
        let wait = |what: &str| {
            assert!(std::time::Instant::now() < until, "{what}: not in time");
            std::thread::sleep(Duration::from_millis(1));
        };

        // Nobody can look now.
        let all = u32::try_from(LOOKS_MAX).expect("a few");
        let looks = Arc::clone(&files.fields().looks);
        let held = loop {
            match Arc::clone(&looks).try_acquire_many_owned(all) {
                Ok(held) => break held,
                Err(_) => wait("the last look"),
            }
        };
        let mut to = std::fs::OpenOptions::new()
            .append(true)
            .open(&file.path)
            .expect("the file");
        std::io::Write::write_all(&mut to, lines.as_bytes()).expect("it is written");
        files.check(&file);
        let is_through = || {
            let state = lock(&indexed.state);
            let run = state.run.as_ref();
            run.is_some_and(|run| run.filtered.count().done)
        };
        while bytes() <= before.bytes || !is_through() {
            wait("the new part");
        }
        assert_eq!(indexed.fields()[0].index.bytes, before.bytes);
        drop(held);

        while indexed.fields()[0].index.bytes <= before.bytes {
            wait("a larger index");
        }
        let now = wait_for(&file, &[("a", IndexState::Ready)]).remove(0).index;
        assert_eq!(now.bytes, bytes());
        assert!(now.built_at > before.built_at, "{now:?} {before:?}");
        assert!((now.share - 1.0).abs() < f64::EPSILON, "{now:?}");
    }

    /// The threads of a filter index what they read. They can be through the new part of a
    /// file before its own index begins, and that has nothing left to do but to save.
    #[test]
    fn a_new_part_that_a_filter_has_indexed_is_saved() {
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let clock = Clock::new();
        let hooks = Hooks {
            clock: Some(clock.clone()),
            ..any_size()
        };
        let content = "{\"a\":1}\n".repeat(1 << 18);
        let (_folder, files, file) = in_session(hooks, &content);
        let lines = file.lines.as_ref().expect("lines");
        let wait_until = |what: &str, is_so: &dyn Fn() -> bool| {
            let until = std::time::Instant::now() + PATIENCE;
            while !is_so() {
                assert!(std::time::Instant::now() < until, "{what}: not in time");
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        let is_saved = || lines.progress().done && lines.save_due().is_none();
        wait_until("the first index", &|| {
            is_saved() && !file.root.job().is_being_indexed()
        });

        std::fs::write(&file.path, content.repeat(2)).expect("it is written");
        let grown = SourceFile::open(&file.path).expect("it opens");
        let identity = grown.identity().clone();
        lines.grow(Arc::new(grown), identity);
        // In the place of the filter. The last save is less than a minute ago.
        lines.index(&Cancel::new()).expect("it is indexed");
        assert_eq!(lines.save_due(), Some(SESSION_INDEX_SAVE_INTERVAL));
        file.root.job().start_index(&files);
        wait_until("a plan to save", &|| clock.is_awaited());
        clock.advance(SESSION_INDEX_SAVE_INTERVAL);
        wait_until("the saved index", &is_saved);
    }

    /// The pass ends for all fields, and says only why.
    #[test]
    fn an_index_that_is_too_large_is_given_up() {
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let (_folder, files, file) = in_session(any_size(), &"{\"a\":1,\"b\":2}\n".repeat(400_000));
        create(&files, &file, &["a", "b"]);
        let both = [("a", IndexState::Ready), ("b", IndexState::Ready)];
        wait_for(&file, &both);
        let indexed = file.indexed(&ContainerPath(Vec::new())).expect("a file");
        // As the build does when it finds that out.
        let opened = lock(&indexed.state).opened.clone().expect("it is open");
        let [a, b] = ["a", "b"].map(|text| read_field(text).expect("a field"));
        opened.indexes.remove(&a).expect("it is deleted");
        let epoch = opened.epoch;
        drop(opened);
        let next = files.is_refused(
            &file,
            &indexed,
            epoch,
            std::slice::from_ref(&b),
            &Text::data("Too large"),
        );
        assert_eq!(next, Next::Again);
        indexed.wake();
        let fields = wait_for(
            &file,
            &[("a", IndexState::Failed), ("b", IndexState::Ready)],
        );
        assert_eq!(fields[0].index.message.as_deref(), Some("Too large"));
        assert_eq!(fields[0].index.bytes, 0);
        // The next start does not try again.
        let state = files.saved().expect("a session").state();
        let kept: Vec<_> = state.files[0].indexed.iter().map(|it| &it.fields).collect();
        assert_eq!(kept, [&vec!["b".to_owned()]]);
        // The other one goes on with the file.
        let until = std::time::Instant::now() + Duration::from_secs(20);
        while lock(&indexed.state).run.is_none() {
            assert!(
                std::time::Instant::now() < until,
                "no pass follows the file"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        files.stop();
        assert!(
            !files.fields().are_open_below(Path::new("/")),
            "something is open"
        );
    }

    /// Two of them would write into the same files.
    #[test]
    fn a_folder_has_its_indexes_open_once() {
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let text = "{\"a\":1}\n".repeat(600_000);
        let (_folder, files, file) = in_session(any_size(), &text);
        create(&files, &file, &["a"]);
        wait_for(&file, &[("a", IndexState::Ready)]);
        let (fields, root) = (files.fields(), path::ContainerPath::File);
        let folder = file.index_folder().expect("a folder");
        let first = fields.open(&folder, &root);
        assert!(Arc::ptr_eq(&first, &fields.open(&folder, &root)));
        let below = folder.path().parent().expect("a folder");
        assert!(fields.are_open_below(below));
        // Read again, the file has the same ones, also when a thread still holds them.
        let again = files.reload(file.id(), None).expect("it is read");
        assert!(again.index_folder().is_some());
        wait_for(&again, &[("a", IndexState::Ready)]);
        let indexed = again.indexed(&ContainerPath(Vec::new())).expect("a file");
        let opened = lock(&indexed.state).opened.clone().expect("it is open");
        assert!(Arc::ptr_eq(&first, &opened.indexes));
        // A new folder has others, and the room of the old ones is free at once.
        assert!(fields.used() > Some(0));
        let new = fields.clear(&folder).expect("it is cleared");
        // A thread that is at a chunk gives back its room when it notices that.
        let until = std::time::Instant::now() + Duration::from_secs(20);
        while fields.used() != Some(0) {
            assert!(
                std::time::Instant::now() < until,
                "{:?} are not given back",
                fields.used()
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(!Arc::ptr_eq(&first, &fields.open(&new, &root)));
        drop((first, opened));
        files.stop();
        assert!(!fields.are_open_below(below));
    }

    fn wait_until(what: &str, is_so: impl Fn() -> bool) {
        let until = std::time::Instant::now() + PATIENCE;
        while !is_so() {
            assert!(std::time::Instant::now() < until, "{what}: not in time");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Writes over all values that lie in the folder of a file.
    fn damage_values(folder: &IndexFolder) {
        let entries = |path: &Path| {
            let entries = std::fs::read_dir(path).expect("a folder");
            entries.map(|entry| entry.expect("an entry").path())
        };
        let containers = entries(folder.path()).filter(|path| is_real_folder(path));
        for path in containers.flat_map(|container| entries(&container)) {
            let name = path.file_name().expect("a name").to_string_lossy();
            if name.ends_with(".data") && !name.starts_with("records") {
                let bytes = std::fs::metadata(&path).expect("a file").len();
                let mut file = std::fs::OpenOptions::new()
                    .write(true)
                    .open(&path)
                    .expect("it opens");
                std::io::copy(&mut std::io::repeat(b'!').take(bytes), &mut file)
                    .expect("it is written");
            }
        }
    }

    /// A filter meets a damaged chunk, and before it ends, the look at a build that still
    /// runs asks how many chunks there are. The loss is seen all the same.
    #[test]
    fn a_look_at_a_build_hides_no_lost_chunk() {
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let gate = PassGate::new();
        let hooks = Hooks {
            pass_gate: Some(gate.clone()),
            ..any_size()
        };
        let line = format!("{{\"a\":1,\"b\":2,\"pad\":\"{}\"}}\n", "-".repeat(1000));
        let chunk = usize::try_from(CHUNK_BYTES).expect("it is small");
        // Two chunks are kept, and the last one is not.
        let (_folder, files, file) = in_session(hooks, &line.repeat(3 * chunk / line.len()));
        gate.let_through(2);
        create(&files, &file, &["a"]);
        wait_for(&file, &[("a", IndexState::Ready)]);
        let indexed = file.indexed(&ContainerPath(Vec::new())).expect("a file");
        let opened = lock(&indexed.state).opened.clone().expect("it is open");
        let chunks = |field: &str| indexed_chunks(&files, file.id(), field);
        assert_eq!(chunks("a"), Some(2));
        damage_values(&opened.folder);

        // The pass for both fields is done with one chunk, and stays at the gate with the
        // other one.
        create(&files, &file, &["b"]);
        gate.let_through(1);
        wait_until("the end of a chunk", || {
            let state = lock(&indexed.state);
            // The pass of before is done with all.
            let run = state.run.as_ref().filter(|_| !state.is_stale);
            run.is_some_and(|run| run.filtered.count().checked > 0)
        });
        assert_eq!((chunks("a"), chunks("b")), (Some(2), Some(1)));

        // The filter comes to the chunk that the pass is done with, and has not ended yet.
        let condition = |text| bigjson_core::cond::compile(text).expect("it compiles");
        let (of_a, of_b) = (condition("a == 1"), condition("b == 2"));
        let container = file.root.job().container();
        let answers = |condition: &Condition, chunk: u64| {
            let chunk = container.chunk(chunk).expect("a chunk");
            let reader = opened.indexes.reader(condition).expect("an index");
            let answer = reader.answer(condition, container, &chunk, &Cancel::new());
            answer.expect("no error").is_some()
        };
        let done = (0..2).find(|chunk| answers(&of_b, *chunk));
        assert!(!answers(&of_a, done.expect("one is done")), "no damage");
        assert_eq!(chunks("a"), Some(1));
        assert_eq!(files.look_at_indexes(&file, &indexed), Next::Wait);
        let states = indexed.fields().into_iter().map(|field| field.index.state);
        assert!(states.eq([IndexState::Ready, IndexState::Building]));

        // Now it ends.
        file.look_for_damage(&ContainerPath(Vec::new()));
        gate.open();
        wait_until("the repair", || chunks("a") == Some(2));
        wait_for(&file, &[("a", IndexState::Ready), ("b", IndexState::Ready)]);
        drop(opened);
        files.stop();
    }

    /// Whatever keeps damaging an index, it is built again only once in a run.
    #[test]
    fn a_second_loss_in_one_run_is_not_repaired() {
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let line = format!("{{\"a\":1,\"pad\":\"{}\"}}\n", "-".repeat(1000));
        let chunk = usize::try_from(CHUNK_BYTES).expect("it is small");
        let (_folder, files, file) = in_session(any_size(), &line.repeat(2 * chunk / line.len()));
        create(&files, &file, &["a"]);
        wait_for(&file, &[("a", IndexState::Ready)]);
        let indexed = file.indexed(&ContainerPath(Vec::new())).expect("a file");
        let opened = lock(&indexed.state).opened.clone().expect("it is open");
        let condition = bigjson_core::cond::compile("a == 1").expect("it compiles");
        let container = file.root.job().container();
        let first = container.chunk(0).expect("a chunk");
        for is_repaired in [true, false] {
            damage_values(&opened.folder);
            // No look at the damage is asked for, so nobody else repairs it.
            let reader = opened.indexes.reader(&condition).expect("an index");
            let answer = reader.answer(&condition, container, &first, &Cancel::new());
            assert!(answer.expect("no error").is_none(), "no damage");
            assert_eq!(Files::has_lost_chunks(&indexed, &opened), is_repaired);
            if is_repaired {
                indexed.wake();
                let chunks = || indexed_chunks(&files, file.id(), "a");
                wait_until("the repair", || chunks() == Some(1));
            }
            wait_for(&file, &[("a", IndexState::Ready)]);
        }
        drop(opened);
        files.stop();
    }

    /// The test of a filter lives as long as its result, and must not keep the indexes.
    #[test]
    fn a_reader_can_be_taken_back() {
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let text = "{\"a\":1}\n".repeat(600_000);
        let (_folder, files, file) = in_session(any_size(), &text);
        let reader = files.reader_for(&file.root).expect("a place for one");
        let condition = bigjson_core::cond::compile("a == 1").expect("it compiles");
        let ask = || reader.get(|question| Some(question(&condition)));
        assert!(ask().is_none(), "nothing is there yet");
        create(&files, &file, &["a"]);
        wait_for(&file, &[("a", IndexState::Ready)]);
        assert!(ask().is_some());
        // The same one, until something changes.
        let same = [ask(), ask()].map(|reader| reader.expect("a reader"));
        assert!(Arc::ptr_eq(&same[0], &same[1]));
        drop(same);
        // One whose condition is gone is asked again later.
        let now = lock(&reader.served.now).clone();
        reader.served.change(now);
        assert!(reader.get(|_| None).is_none());
        assert!(ask().is_some());
        files.close(file.id()).expect("it is open");
        assert!(ask().is_none());
        // The look that has told the end of the build can hold them for a moment longer.
        let until = std::time::Instant::now() + PATIENCE;
        while files.fields().are_open_below(Path::new("/")) {
            assert!(
                std::time::Instant::now() < until,
                "a reader holds them, or a look that does not end"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        files.stop();
    }

    /// The session can change while a thread looks at the disk. What it has found is about
    /// the indexes of the session before.
    #[test]
    fn what_was_found_before_a_change_is_of_no_use() {
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let text = "{\"a\":1}\n".repeat(600_000);
        let (_folder, files, file) = in_session(any_size(), &text);
        create(&files, &file, &["a"]);
        wait_for(&file, &[("a", IndexState::Ready)]);
        let indexed = file.indexed(&ContainerPath(Vec::new())).expect("a file");
        let opened = lock(&indexed.state).opened.clone().expect("it is open");
        // As when the file has no place yet: nothing begins by itself.
        *lock(&file.session) = None;
        drop(file.want_indexes(&[IndexedFields {
            container: ContainerPath(Vec::new()),
            fields: vec!["a".to_owned()],
        }]));
        files.settle_with(&file, &opened, &indexed, &file.root);
        indexed.serve(&opened);
        assert_eq!(
            files.is_refused(&file, &indexed, opened.epoch, &[], &Text::data("Old")),
            Next::Again
        );
        Files::give_up(&indexed, opened.epoch, &Text::data("Old"));
        let fields = indexed.fields();
        let IndexInfo {
            state,
            share,
            bytes,
            ..
        } = fields[0].index;
        assert_eq!((state, bytes), (IndexState::Building, 0));
        assert!(share < f64::EPSILON, "{share}");
        assert!(
            lock(&indexed.served.now).is_none(),
            "filters read the old ones"
        );
        drop(opened);
        file.save_ended_indexes();
        files.stop();
    }

    /// The user has stopped it while the pass was being opened.
    #[test]
    fn a_pass_that_nobody_wants_ends() {
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let text = "{\"a\":1}\n".repeat(600_000);
        let (_folder, files, file) = in_session(any_size(), &text);
        create(&files, &file, &["a"]);
        wait_for(&file, &[("a", IndexState::Ready)]);
        let indexed = file.indexed(&ContainerPath(Vec::new())).expect("a file");
        {
            let mut state = lock(&indexed.state);
            state.fields[0].state = IndexState::Stopped;
            state.is_stale = true;
        }
        assert_eq!(files.look_at_indexes(&file, &indexed), Next::Wait);
        assert!(lock(&indexed.state).run.is_none());
        files.stop();
    }

    #[test]
    fn a_folder_that_was_given_up_takes_nothing() {
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let (_folder, files, file) = in_session(any_size(), &"{\"a\":1}\n".repeat(600_000));
        // Its old indexes could not be deleted.
        file.index_folder()
            .expect("a folder")
            .clear()
            .expect("cleared");
        create(&files, &file, &["a"]);
        let fields = wait_for(&file, &[("a", IndexState::Failed)]);
        let message = fields[0].index.message.as_deref();
        assert_eq!(
            message,
            Some("The old indexes of this file cannot be deleted")
        );
        files.stop();
    }

    /// The text of a field is read by the parser of conditions, on whatever thread reads
    /// the state of a session. A thread that asks for no stack gets twice as much.
    #[test]
    fn a_field_needs_little_stack() {
        const ENOUGH: usize = 1024 * 1024;
        let nested = [
            "(".repeat(100_000),
            "not ".repeat(100_000),
            "-".repeat(100_000),
            "a[".repeat(100_000),
            "any(a, ".repeat(100_000),
            "len(".repeat(199),
            format!("{}a{}", "(".repeat(199), ")".repeat(199)),
            format!("{}a{}", "any(a, ".repeat(199), ")".repeat(199)),
            format!("{}a{}", "not (".repeat(99), ")".repeat(99)),
            "a or ".repeat(100_000),
            "a.".repeat(100_000),
        ];
        let thread = std::thread::Builder::new().stack_size(ENOUGH);
        let read = move || {
            nested
                .iter()
                .filter(|text| field_to_index(text).is_ok())
                .count()
        };
        let fields = thread.spawn(read).expect("a thread").join();
        assert_eq!(fields.expect("the stack is large enough"), 0);
    }
}
