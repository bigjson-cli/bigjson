//! The lines of a JSONL file: finding them, counting them, and keeping that
//! index between runs (design spec, section 6, "JSONL index" and "Index
//! cache").

mod cache;
#[cfg(test)]
mod cache_tests;
mod counted;
mod index;
#[cfg(test)]
mod index_tests;
#[cfg(test)]
mod property_tests;
mod reader;
mod search;
#[cfg(test)]
mod test_sources;
mod walk;
#[cfg(test)]
mod walk_tests;

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub use self::counted::{Counted, Counter};
use self::index::{Index, Job, scan};
use self::search::Search;
use crate::cancel::Cancel;
use crate::container::{
    Chunk, Chunks, Container, Extent, Found, Place, Progress, Query, Record, SyntaxError, Walk,
    Walked,
};
use crate::error::Error;
use crate::kind::ContainerKind;
use crate::limits::{
    CACHED_INDEX_MIN_FILE_BYTES, CHUNK_BYTES, INDEX_CACHE_MAX_BYTES, KIB,
    SESSION_INDEX_MIN_FILE_BYTES, SESSION_INDEX_SAVE_INTERVAL,
};
use crate::saved::IndexFolder;
use crate::source::{Identity, ReadAt};
use crate::span::Span;

/// How much is read at once: small enough for the cache of a processor core,
/// large enough that the calls to the system cost little.
const READ_BYTES: u64 = 256 * KIB;

/// A thread that waits for the chunks of another one looks this often whether
/// it was cancelled.
const CANCEL_CHECK_INTERVAL: Duration = Duration::from_millis(20);

/// The records of a JSONL file.
///
/// Every line is a record, also a blank or a broken one. A line ends with `\n`
/// or `\r\n`. A final line end does not start one more record, and a file
/// without one ends with its last line. A file with no byte after its
/// byte-order mark has no records.
///
/// Its [`Container`] answers as follows, beyond what the trait says:
///
/// - `kind` is [`ContainerKind::List`], and no record has a key.
/// - `extent` starts at `start` and ends at the end of the file, always known.
/// - `records` needs no index for [`Place::Record`](crate::container::Place::Record)
///   and [`Place::Offset`](crate::container::Place::Offset), and every record in
///   an answer has its `text_end`. Only
///   [`Place::Number`](crate::container::Place::Number) can be pending.
/// - A number is exact when all chunks up to the record are indexed. Otherwise
///   it is an estimate; it is unknown as long as no chunk is indexed.
/// - Its chunks are those of the index: the lines that start in the same
///   [`CHUNK_BYTES`]. All are known at once, and a file without a byte has none.
///   An offset at the end of the file belongs to the last one.
pub struct Lines {
    /// Where the first line starts.
    start: u64,
    sizes: Sizes,
    state: Mutex<State>,
    /// Told when a chunk was read or given back, and when the file has grown.
    changed: Condvar,
    /// Held while the index is saved, so that the newest one is written last.
    saving: Mutex<()>,
    /// Says how long ago an index was saved.
    clock: Clock,
}

/// Tells the time. A test turns it.
type Clock = Box<dyn Fn() -> Instant + Send + Sync>;

/// The sizes that a test makes smaller, so that few bytes cross many borders.
#[derive(Clone, Copy, Debug)]
struct Sizes {
    /// One chunk of the index.
    chunk_bytes: u64,
    /// One read.
    read_bytes: u64,
    /// The smallest file whose index is saved in the cache.
    cached_min_bytes: u64,
    /// All saved indexes in the cache together.
    cache_max_bytes: u64,
    /// The smallest file whose index is saved in a session.
    session_min_bytes: u64,
}

impl Default for Sizes {
    fn default() -> Self {
        Self {
            chunk_bytes: CHUNK_BYTES,
            read_bytes: READ_BYTES,
            cached_min_bytes: CACHED_INDEX_MIN_FILE_BYTES,
            cache_max_bytes: INDEX_CACHE_MAX_BYTES,
            session_min_bytes: SESSION_INDEX_MIN_FILE_BYTES,
        }
    }
}

/// What changes while the container is used. It is locked for each question,
/// and never while the file is read.
struct State {
    bytes: Arc<dyn ReadAt>,
    index: Index,
    kept: Option<Kept>,
    /// Whether the index was handed to that place as it is now, or came from it.
    saved: bool,
    /// When an index was handed to it the last time.
    last_save: Option<Instant>,
    /// Whether the index, or its older part, was a saved one.
    was_saved: bool,
    /// A state from which the file has grown: the one that came with the place, or the
    /// one that was saved there the last time.
    before: Option<Identity>,
    /// Counts how often the index was thrown away. What was found out about an
    /// earlier index is not used for this one.
    generation: u64,
    /// The offset that the user looks at.
    focus: u64,
}

impl State {
    /// How long a session waits before it saves the index of a growing file again.
    fn wait_to_save(&self, now: Instant) -> Duration {
        self.last_save.map_or(Duration::ZERO, |last| {
            SESSION_INDEX_SAVE_INTERVAL.saturating_sub(now.saturating_duration_since(last))
        })
    }
}

/// A job of the index. Dropped before [`commit`](Claim::commit), also by a
/// panic, it gives its chunk back, so that no other thread waits for it.
struct Claim<'a> {
    lines: &'a Lines,
    job: Job,
    generation: u64,
    bytes: Arc<dyn ReadAt>,
    counted: Option<index::Counted>,
}

/// Where the index of a file is kept between runs.
#[derive(Clone)]
pub enum Kept {
    /// The cache folder: from
    /// [`CACHED_INDEX_MIN_FILE_BYTES`] on, and the oldest go first when all take more
    /// than [`INDEX_CACHE_MAX_BYTES`].
    Cache(CacheEntry),
    /// The folder of the file in a session: from
    /// [`SESSION_INDEX_MIN_FILE_BYTES`] on. It is sealed, and no other file is ever
    /// removed. An index for another state than `identity` is not used.
    ///
    /// While the file grows, it is saved at most once in
    /// [`SESSION_INDEX_SAVE_INTERVAL`]. After each time the folder is told the state
    /// of the file, with [`IndexFolder::set_identity`].
    ///
    /// The folder is that of this file, or was cleared. When it holds a state from
    /// which the file has not grown here, the numbers of all runs in it go, and with
    /// them the indexes on fields: nobody knows whether they are about this file.
    Session {
        /// The folder of the file.
        folder: IndexFolder,
        /// The identity of the indexed file.
        identity: Identity,
    },
}

impl Kept {
    /// The state of the file that the index is for.
    fn identity(&self) -> &Identity {
        match self {
            Self::Cache(entry) => &entry.identity,
            Self::Session { identity, .. } => identity,
        }
    }

    fn set_identity(&mut self, new: Identity) {
        match self {
            Self::Cache(entry) => entry.identity = new,
            Self::Session { identity, .. } => *identity = new,
        }
    }

    /// Whether both are the same folder of a session.
    fn is_same_folder(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Session { folder, .. }, Self::Session { folder: other, .. }) => {
                folder.is_clone_of(other)
            }
            _ => false,
        }
    }

    /// Whether the index of these bytes is kept here.
    fn takes(&self, bytes: &dyn ReadAt, sizes: Sizes) -> bool {
        let least = match self {
            Self::Cache(_) => sizes.cached_min_bytes,
            Self::Session { .. } => sizes.session_min_bytes,
        };
        // An identity of another size is that of another file.
        bytes.size() >= least && bytes.size() == self.identity().size
    }
}

/// The place of a file in the cache folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheEntry {
    /// The cache folder. It is created when it is not there.
    pub folder: PathBuf,
    /// The path of the indexed file, canonical, so that one file has one entry.
    pub file: PathBuf,
    /// The identity of the indexed file.
    pub identity: Identity,
}

impl Lines {
    /// The lines of `bytes` from offset `start` on, which
    /// [`first_record_offset`](crate::source::first_record_offset) gives.
    ///
    /// With [`Kept::Cache`], and for a file of
    /// [`CACHED_INDEX_MIN_FILE_BYTES`]
    /// or more, a saved index with the same path and identity is taken over, and
    /// [`progress`](Container::progress) is then done at once. A complete
    /// [`index`](Container::index) saves it, and removes the oldest files of the
    /// folder's indexes until they take at most
    /// [`INDEX_CACHE_MAX_BYTES`]. Other
    /// files in the folder are left alone.
    ///
    /// With [`Kept::Session`] it is the same from [`SESSION_INDEX_MIN_FILE_BYTES`] on,
    /// and nothing is removed. When the file has grown since the index was saved,
    /// `bytes` is the old file, a [`FirstBytes`](crate::source::FirstBytes), and
    /// [`grow`](Self::grow) follows.
    ///
    /// The cache never causes an error. A damaged file in it is deleted and the
    /// index is built again; a folder that cannot be used is as good as none.
    ///
    /// The file is not read here, so that a saved index with a wrong offset can
    /// be noticed only when [`records`](Container::records) uses it. It is then
    /// thrown away: [`progress`](Container::progress) is no longer done, a
    /// question for a number ends with [`End::Pending`](crate::container::End::Pending),
    /// and the caller calls [`index`](Container::index) again.
    #[must_use]
    pub fn new(bytes: Arc<dyn ReadAt>, start: u64, kept: Option<Kept>) -> Self {
        Self::with_sizes(bytes, start, kept, Sizes::default())
    }

    /// The lines of a file that was just written, with the index that was made on the way.
    /// One that is not about these bytes is not used.
    #[must_use]
    pub fn counted(
        bytes: Arc<dyn ReadAt>,
        start: u64,
        kept: Option<Kept>,
        counted: Counted,
    ) -> Self {
        let size = bytes.size();
        let mut lines = Self::new(bytes, start, kept);
        let state = lines
            .state
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(chunks) = counted.fitting(&state.index, size) {
            state.index = state.index.completed(chunks);
            // An index can be kept for a state of the same size, time and ends: the one that
            // was saved over. This one takes its place.
            (state.saved, state.was_saved) = (false, false);
        }
        lines
    }

    /// With small chunks and reads, so that few bytes cross many borders.
    #[cfg(test)]
    pub(crate) fn with_chunks(
        bytes: Arc<dyn ReadAt>,
        start: u64,
        chunk_bytes: u64,
        read_bytes: u64,
    ) -> Self {
        let sizes = Sizes {
            chunk_bytes,
            read_bytes,
            ..Sizes::default()
        };
        Self::with_sizes(bytes, start, None, sizes)
    }

    fn with_sizes(bytes: Arc<dyn ReadAt>, start: u64, kept: Option<Kept>, sizes: Sizes) -> Self {
        let start = start.min(bytes.size());
        let empty = Index::new(start, bytes.size(), sizes.chunk_bytes);
        let before = kept.as_ref().map(|kept| kept.identity().clone());
        let saved = kept
            .as_ref()
            .filter(|kept| kept.takes(&*bytes, sizes))
            .and_then(|kept| cache::load(kept, &empty, sizes.cache_max_bytes));
        Self {
            start,
            sizes,
            state: Mutex::new(State {
                bytes,
                kept,
                saved: saved.is_some(),
                last_save: None,
                was_saved: saved.is_some(),
                before,
                generation: 0,
                index: saved.unwrap_or(empty),
                focus: start,
            }),
            changed: Condvar::new(),
            saving: Mutex::new(()),
            clock: Box::new(Instant::now),
        }
    }

    /// With another clock, which says when a growing file is saved again. A test turns it.
    #[must_use]
    pub fn timed_by(mut self, clock: impl Fn() -> Instant + Send + Sync + 'static) -> Self {
        self.clock = Box::new(clock);
        self
    }

    /// How long it takes until a complete index that is not saved in its session yet can
    /// be: a growing file waits for that. The next [`index`](Container::index) from then
    /// on saves it. Nobody else comes back for it, so the caller has to. `None`: there is
    /// nothing to save.
    #[must_use]
    pub fn save_due(&self) -> Option<Duration> {
        let now = (self.clock)();
        let state = self.state();
        let is_in_session = |kept: &Kept| matches!(kept, Kept::Session { .. });
        let is_wanted = state.kept.as_ref().is_some_and(|kept| {
            is_in_session(kept) && kept.takes(&*state.bytes, self.sizes) && state.index.is_done()
        });
        (is_wanted && !state.saved).then(|| state.wait_to_save(now))
    }

    /// From now on the index is kept there. One that is complete is saved before this
    /// returns; one that is not, when it is. It blocks. The identity in `kept` is that
    /// of the bytes that the lines have now; with another one nothing is saved until
    /// the next [`grow`](Self::grow).
    ///
    /// Nothing is read from the new place. With the place that it had already, a
    /// complete index is saved also when the last time was not long ago. So the
    /// program calls this before it closes a file that was growing.
    pub fn keep_in(&self, kept: Kept) {
        {
            let mut state = self.state();
            // The same state in the same folder: what it has grown from stays known.
            let goes_on = state
                .kept
                .as_ref()
                .is_some_and(|old| old.is_same_folder(&kept) && old.identity() == kept.identity());
            if !goes_on {
                state.before = Some(kept.identity().clone());
            }
            state.kept = Some(kept);
            state.saved = false;
            state.last_save = None;
        }
        self.save();
    }

    /// Goes on with a file that has grown
    /// ([`DiskState::Grown`](crate::source::DiskState::Grown)). `bytes` is the
    /// file opened again and `identity` its new identity, which replaces the one
    /// in [`Kept`].
    ///
    /// The index of the old part stays. If the old file had no final line end,
    /// its last record is read again, because the new text can continue it: its
    /// id stays and its end moves. `progress` is no longer done. A running
    /// [`index`](Container::index) goes on into the new part; otherwise the
    /// caller calls it again. When the index was complete before, the difference
    /// in `progress().records` is the number of records that were added.
    pub fn grow(&self, bytes: Arc<dyn ReadAt>, identity: Identity) {
        let mut state = self.state();
        // Two calls can arrive in the wrong order. The later state wins.
        if bytes.size() < state.bytes.size() {
            return;
        }
        state.index.grow(bytes.size());
        let old = std::mem::replace(&mut state.bytes, bytes);
        state.saved = false;
        if let Some(kept) = &mut state.kept {
            kept.set_identity(identity);
        }
        drop(state);
        self.changed.notify_all();
        // Without the lock: a source can do anything when it goes.
        drop(old);
    }

    /// The state is sound after a panic of another thread: no code that can
    /// panic runs between two changes that belong together.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until a chunk is free or all are read. `true` means that all are.
    fn wait_for_work(&self, cancel: &Cancel) -> Result<bool, Error> {
        let mut state = self.state();
        loop {
            if state.index.is_done() {
                return Ok(true);
            }
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if state.index.has_open_chunks() {
                return Ok(false);
            }
            // Other calls of `index` read the last chunks. They always end:
            // nothing waits while it holds a chunk.
            let waited = self.changed.wait_timeout(state, CANCEL_CHECK_INTERVAL);
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// Reads the chunks that are free, on all threads of the pool that the
    /// calling thread belongs to. Outside a pool that is the global one.
    fn read_open_chunks(&self, cancel: &Cancel) -> Result<(), Error> {
        let failed = Mutex::new(None);
        rayon::scope(|scope| {
            for _ in 0..rayon::current_num_threads() {
                scope.spawn(|_| self.read_chunks(cancel, &failed));
            }
        });
        let failed = failed.into_inner().unwrap_or_else(PoisonError::into_inner);
        failed.map_or(Ok(()), Err)
    }

    /// Reads chunks until none is free, `cancel` is set, or a read fails here
    /// or in another thread that shares `failed`.
    fn read_chunks(&self, cancel: &Cancel, failed: &Mutex<Option<Error>>) {
        let failed = || failed.lock().unwrap_or_else(PoisonError::into_inner);
        let mut buffer = Vec::new();
        while !cancel.is_cancelled()
            && failed().is_none()
            && let Some(claim) = self.claim()
        {
            let read_bytes = self.sizes.read_bytes;
            match scan(&claim.job, &*claim.bytes, read_bytes, &mut buffer, cancel) {
                Ok(counted) => claim.commit(counted),
                Err(error) => {
                    failed().get_or_insert(error);
                }
            }
        }
    }

    /// Hands a complete index to the place where it is kept, once. Another thread
    /// that does this already is waited for.
    fn save(&self) {
        let _one_at_a_time = self.saving.lock().unwrap_or_else(PoisonError::into_inner);
        let now = (self.clock)();
        let (kept, index, before) = {
            let mut state = self.state();
            let Some(kept) = &state.kept else { return };
            let wanted = kept.takes(&*state.bytes, self.sizes);
            // A session waits a while before it saves a growing file again.
            let was_just_saved =
                matches!(kept, Kept::Session { .. }) && !state.wait_to_save(now).is_zero();
            if state.saved || !wanted || was_just_saved || !state.index.is_done() {
                return;
            }
            let copy = (kept.clone(), state.index.clone(), state.before.clone());
            state.saved = true;
            state.last_save = Some(now);
            copy
        };
        if cache::save(&kept, &index, before.as_ref(), self.sizes.cache_max_bytes) {
            let mut state = self.state();
            // Unless there is another place meanwhile.
            let is_there = |now: &Kept| now.is_same_folder(&kept);
            if state.before == before && state.kept.as_ref().is_some_and(is_there) {
                state.before = Some(kept.identity().clone());
            }
        }
    }

    /// Told that the index of a generation does not fit the file. If it was a
    /// saved one, it is thrown away there and here, so that it is built anew, and
    /// the answer is `true`. `false`: the index was made from this file.
    fn distrust(&self, generation: u64) -> bool {
        // So that this deletes no index that was built meanwhile.
        let _nobody_saves = self.saving.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = {
            let mut state = self.state();
            if state.generation != generation {
                return true;
            }
            if !state.was_saved {
                return false;
            }
            state.index = Index::new(self.start, state.bytes.size(), self.sizes.chunk_bytes);
            state.generation += 1;
            state.was_saved = false;
            state.saved = false;
            state.last_save = None;
            state.kept.clone()
        };
        if let Some(kept) = kept {
            cache::remove(&kept);
        }
        self.changed.notify_all();
        true
    }

    fn claim(&self) -> Option<Claim<'_>> {
        let mut state = self.state();
        let focus = state.focus;
        let job = state.index.claim(focus)?;
        Some(Claim {
            lines: self,
            job,
            generation: state.generation,
            bytes: Arc::clone(&state.bytes),
            counted: None,
        })
    }
}

impl Claim<'_> {
    fn commit(mut self, counted: index::Counted) {
        self.counted = Some(counted);
    }
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        let mut state = self.lines.state();
        match self.counted.take() {
            _ if state.generation != self.generation => {}
            Some(counted) => state.index.commit(&self.job, counted),
            None => state.index.release(&self.job),
        }
        drop(state);
        self.lines.changed.notify_all();
    }
}

impl Container for Lines {
    fn kind(&self) -> ContainerKind {
        ContainerKind::List
    }

    fn bytes(&self) -> Arc<dyn ReadAt> {
        Arc::clone(&self.state().bytes)
    }

    fn extent(&self) -> Extent {
        Extent {
            span: Span::new(self.start, self.state().bytes.size()),
            end_known: true,
        }
    }

    fn progress(&self) -> Progress {
        self.state().index.progress()
    }

    fn syntax_error(&self) -> Option<SyntaxError> {
        None
    }

    fn focus(&self, offset: u64) {
        self.state().focus = offset;
    }

    fn index(&self, cancel: &Cancel) -> Result<(), Error> {
        loop {
            while !self.wait_for_work(cancel)? {
                self.read_open_chunks(cancel)?;
            }
            self.save();
            // The file can grow while its index is saved.
            if self.progress().done {
                return Ok(());
            }
        }
    }

    fn records(&self, query: &Query, cancel: &Cancel) -> Result<Found, Error> {
        // Both under one lock, so that they belong to the same size. It is not
        // held while the file is read.
        let (bytes, generation, lookup) = {
            let state = self.state();
            let lookup = match query.from {
                Place::Number(number) => Some(state.index.find(number)),
                Place::Record(_) | Place::Offset(_) => None,
            };
            (Arc::clone(&state.bytes), state.generation, lookup)
        };
        Search::new(self, &*bytes, generation, lookup, cancel).records(query)
    }

    fn chunks(&self) -> Chunks {
        Chunks {
            known: self.state().index.chunks().len() as u64,
            complete: true,
        }
    }

    fn chunk(&self, index: u64) -> Option<Chunk> {
        let state = self.state();
        let place = usize::try_from(index).ok()?;
        Some(Chunk {
            index,
            span: state.index.span_of(place)?,
            first: state.index.first_number(place),
        })
    }

    fn chunk_at(&self, offset: u64) -> Option<u64> {
        let place = self.state().index.holder_of(offset)?;
        Some(place as u64)
    }

    fn walk(
        &self,
        chunk: &Chunk,
        how: Walk<'_>,
        each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    ) -> Result<u32, Error> {
        self.walk_chunk(chunk, how, each)
    }

    fn pick(
        &self,
        chunk: &Chunk,
        positions: &[u32],
        cancel: &Cancel,
    ) -> Result<Vec<Record>, Error> {
        self.pick_lines(chunk, positions, cancel)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::test_sources::Endless;
    use super::*;
    use crate::container::{Direction, End};
    use crate::error::ErrorCode;
    use crate::limits::MIB;

    /// Lines at 0, 3, 4 and 7.
    const FILE: &[u8] = b"a\r\n\nbb\nccc";

    fn ask_in(
        bytes: &[u8],
        from: Place,
        direction: Direction,
        inclusive: bool,
        count: usize,
    ) -> Result<Found, Error> {
        let query = Query {
            from,
            direction,
            count,
            inclusive,
        };
        Lines::new(Arc::new(bytes.to_vec()), 0, None).records(&query, &Cancel::new())
    }

    fn ask(from: Place, direction: Direction, inclusive: bool, count: usize) -> Found {
        ask_in(FILE, from, direction, inclusive, count).expect("it reads")
    }

    fn starts(found: &Found) -> Vec<u64> {
        found.records.iter().map(|record| record.start).collect()
    }

    #[test]
    fn text_ends_before_the_line_end() {
        let found = ask(Place::Record(0), Direction::Forward, true, 1);
        assert_eq!(starts(&found), [0]);
        assert_eq!(found.records[0].text_end, Some(1));
    }

    #[test]
    fn a_blank_line_is_a_record() {
        let found = ask(Place::Record(3), Direction::Forward, true, 1);
        assert_eq!(starts(&found), [3]);
        assert_eq!(found.records[0].text(), Some(Span::new(3, 3)));
    }

    #[test]
    fn a_last_line_without_a_line_end_counts() {
        let found = ask(Place::Offset(5), Direction::Forward, true, 9);
        assert_eq!(starts(&found), [7]);
        assert_eq!(found.records[0].text(), Some(Span::new(7, 10)));
        assert_eq!(found.end, End::End);
    }

    #[test]
    fn a_lone_carriage_return_at_the_end_is_text() {
        let found = ask_in(b"a\r", Place::Record(0), Direction::Forward, true, 1);
        let found = found.expect("it reads");
        assert_eq!(found.records[0].text(), Some(Span::new(0, 2)));
    }

    #[test]
    fn an_offset_past_the_last_start_gives_the_last_line() {
        let found = ask(Place::Offset(9), Direction::Forward, true, 1);
        assert_eq!(starts(&found), [7]);
        let found = ask(Place::Offset(u64::MAX), Direction::Forward, true, 1);
        assert_eq!(starts(&found), [7]);
    }

    #[test]
    fn an_offset_inside_a_line_is_no_record() {
        for offset in [5, 10, u64::MAX] {
            let error = ask_in(FILE, Place::Record(offset), Direction::Forward, true, 1)
                .expect_err("no line starts there");
            assert_eq!(error.code(), ErrorCode::BadId);
        }
    }

    #[test]
    fn backward_is_in_file_order() {
        let found = ask(Place::Record(7), Direction::Backward, false, 2);
        assert_eq!((starts(&found), found.end), (vec![3, 4], End::More));
    }

    #[test]
    fn a_question_for_no_records() {
        let found = ask(Place::Record(0), Direction::Forward, true, 0);
        assert_eq!((starts(&found), found.end), (vec![], End::More));
    }

    #[test]
    fn a_long_line_ends_the_answer() {
        let mut line = vec![b'a'; Span::new(0, 3 * MIB).range().len()];
        line.push(b'\n');
        let (file, length) = (line.repeat(3), line.len() as u64);
        let found = ask_in(&file, Place::Record(0), Direction::Forward, true, 10);
        let found = found.expect("it reads");
        assert_eq!((starts(&found), found.end), (vec![0, length], End::More));
        let last = Place::Record(2 * length);
        let found = ask_in(&file, last, Direction::Backward, true, 10).expect("it reads");
        assert_eq!(
            (starts(&found), found.end),
            (vec![length, 2 * length], End::More)
        );
    }

    #[test]
    fn cancel_stops_the_search_for_a_line_end() {
        let cancel = Cancel::new();
        let source = Arc::new(Endless {
            cancel: cancel.clone(),
            reads: Mutex::new(0),
            cancel_after: 8,
        });
        let lines = Lines::new(source.clone(), 0, None);
        let query = Query {
            from: Place::Record(0),
            direction: Direction::Forward,
            count: 1,
            inclusive: true,
        };
        let error = lines.records(&query, &cancel).expect_err("it stops");
        assert_eq!(error.code(), ErrorCode::Cancelled);
        assert!(*source.reads.lock().expect("no thread panicked") <= 16);
    }
}
