//! One trait for every list of records: the lines of a file, the items of an
//! array, the members of an object.
//!
//! [`jsonl::Lines`](crate::jsonl::Lines) and the containers that
//! [`doc::Containers`](crate::doc::Containers) opens implement it. The server
//! and the filter pass use containers only through this trait.
//!
//! A container answers where records lie. What a record says is read by
//! [`doc::draw`](crate::doc::draw) and [`doc::read_value`](crate::doc::read_value).
//! All of this is about the file as it is on disk: pending changes are laid
//! over it by `overlay`, in phase 3.
//!
//! All offsets here count from the start of the file.

use std::borrow::Cow;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, TryLockError};
use std::thread;
use std::time::Duration;

use crate::cancel::Cancel;
use crate::error::Error;
use crate::kind::ContainerKind;
use crate::limits::{
    LONG_RECORD_ABOVE_BYTES, LONG_RECORDS_AT_ONCE, MIB, TESTED_ALONE_ABOVE_BYTES,
    TESTED_RECORD_MAX_BYTES,
};
use crate::record::{RecordId, RecordNumber};
use crate::scan::JsonError;
use crate::source::ReadAt;
use crate::span::Span;

/// A list of records in a file.
///
/// Every method may be called from any thread at any time, also while
/// [`index`](Self::index) runs on another one, and none waits for it to end.
/// The answers can differ from call to call as long as it runs.
pub trait Container: Send + Sync {
    /// Whether the records are members with a key. It never changes.
    fn kind(&self) -> ContainerKind;

    /// The file that the container lies in. After
    /// [`Lines::grow`](crate::jsonl::Lines::grow) it is the new source.
    fn bytes(&self) -> Arc<dyn ReadAt>;

    /// The bytes that the container covers.
    fn extent(&self) -> Extent;

    /// How far the index is.
    fn progress(&self) -> Progress;

    /// The syntax error that ends this container (design spec, section 6,
    /// "Broken records"). `None` when there is none, or when the index has not
    /// reached it. Always `None` for the lines of a file: a broken line is a
    /// record.
    ///
    /// The container then ends with the last record before the error.
    fn syntax_error(&self) -> Option<SyntaxError>;

    /// Says that the user looks at the record that holds `offset`. A running
    /// [`index`](Self::index) goes on with the chunk there and then with the
    /// nearest ones. A container inside a document is indexed from its start,
    /// so there this has no effect. An offset outside the container counts as
    /// its nearest end.
    fn focus(&self, offset: u64);

    /// Builds the index and returns when it is complete. It continues where an
    /// earlier call stopped, and returns at once when nothing is left to do.
    ///
    /// The caller gives it a thread of its own. Work that can be shared runs on
    /// the rayon pool that the calling thread belongs to. When two threads call
    /// this, both return when the index is complete.
    ///
    /// A syntax error in a document completes the index; it is not an error of
    /// this call.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`] soon after `cancel` is set; what is indexed stays.
    /// [`Error::Changed`] and [`Error::Read`] when the file cannot be read.
    fn index(&self, cancel: &Cancel) -> Result<(), Error>;

    /// Finds up to `query.count` neighbouring records.
    ///
    /// Lines are found anywhere in a file, indexed or not. Records inside a
    /// document are found up to [`Progress::reach`]; what lies behind it is
    /// answered with [`End::Pending`].
    ///
    /// The answer can hold fewer records than asked for: it stops after the
    /// record with which the found ones cover more than
    /// [`CHUNK_BYTES`](crate::limits::CHUNK_BYTES). `end` is then
    /// [`End::More`], and the caller asks again from the last record. At least
    /// one record is found if there is one.
    ///
    /// # Errors
    ///
    /// [`Error::BadId`] when [`Place::Record`] names an offset at which no
    /// record starts, or, in a document, one that the index has not reached.
    /// [`Error::Cancelled`] soon after `cancel` is set: looking for the end of
    /// a very long line takes time. [`Error::Changed`] and [`Error::Read`] when
    /// the file cannot be read.
    fn records(&self, query: &Query, cancel: &Cancel) -> Result<Found, Error>;

    /// The chunks at this moment.
    fn chunks(&self) -> Chunks;

    /// One chunk. `None` when `index` is not below `chunks().known`.
    fn chunk(&self, index: u64) -> Option<Chunk>;

    /// The chunk whose span holds `offset`; an offset outside the container
    /// counts as its nearest end. `None` when that chunk is not known yet, and
    /// when there is none.
    fn chunk_at(&self, offset: u64) -> Option<u64>;

    /// Calls `each` for every record of the chunk, in file order, and returns
    /// how many there are. A chunk of lines that is not indexed yet is indexed
    /// on the way, from the same bytes, unless another thread is at it.
    ///
    /// `each` must not call [`index`](Self::index) on the same container, nor wait for a
    /// thread that does: this walk can be reading its chunk for the index, which then
    /// waits for the walk to end. Growing the file with
    /// [`Lines::grow`](crate::jsonl::Lines::grow) is fine.
    ///
    /// # Errors
    ///
    /// Those of `each`, and [`Error::Cancelled`], [`Error::Changed`] and
    /// [`Error::Read`].
    fn walk(
        &self,
        chunk: &Chunk,
        how: Walk<'_>,
        each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    ) -> Result<u32, Error>;

    /// The records at these positions of a chunk. `positions` go up.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`], [`Error::Changed`] and [`Error::Read`].
    fn pick(&self, chunk: &Chunk, positions: &[u32], cancel: &Cancel)
    -> Result<Vec<Record>, Error>;
}

/// A piece of a container that a pass tests as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chunk {
    /// Its place among the chunks, from 0.
    pub index: u64,
    /// The bytes in which its records start.
    pub span: Span,
    /// The number of its first record, when the index knows it.
    pub first: Option<u64>,
}

/// How many chunks there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chunks {
    /// The chunks that can be asked for. For lines: all, indexed or not. Inside
    /// a document: those that the index has finished.
    pub known: u64,
    /// Whether no more will come, except when the file grows.
    pub complete: bool,
}

/// A record on its way through a pass.
#[derive(Clone, Debug)]
pub struct Walked<'a> {
    /// Its number is exact only when the chunk knows its first number.
    pub record: Record,
    /// Its place in the chunk, from 0.
    pub position: u32,
    /// The name of a member, with its escapes decoded.
    pub key: Option<Cow<'a, str>>,
    /// Its text. `None` above
    /// [`TESTED_RECORD_MAX_BYTES`](crate::limits::TESTED_RECORD_MAX_BYTES): it
    /// was not read.
    pub text: Option<&'a [u8]>,
}

/// What all walks of one program share.
#[derive(Clone, Copy, Debug)]
pub struct Walk<'a> {
    /// Asked at least once for every
    /// [`CHUNK_BYTES`](crate::limits::CHUNK_BYTES) that are read.
    pub cancel: &'a Cancel,
    /// Held while a record above
    /// [`TESTED_ALONE_ABOVE_BYTES`](crate::limits::TESTED_ALONE_ABOVE_BYTES) is
    /// in memory, so that there is only one of them at a time.
    pub alone: &'a Mutex<()>,
    /// Held while a record above
    /// [`LONG_RECORD_ABOVE_BYTES`] is in memory, so that there are only a few of them at a
    /// time, whatever the number of threads.
    pub long: &'a LongRecords,
}

/// Room for long records (spec section 8, "Testing one record"). The passes have one, which
/// the profile shares, and each export has one.
///
/// It counts records and not bytes, because the length of a line is not known while it is
/// read.
///
/// It also has the memory that they are read into, and uses it again: new memory costs more
/// than reading into it. So the memory of long records is bounded by the places here and not
/// by the threads. It is only kept while somebody is at work: see
/// [`stay_awake`](Self::stay_awake).
#[derive(Debug)]
pub struct LongRecords {
    state: Mutex<Places>,
    /// A place was given back.
    given_back: Condvar,
    /// The signal of a walk wakes nobody, so one that waits for a place looks this often.
    look_again: Duration,
    /// Called before a piece of memory is given back, with what it was for and its length.
    #[cfg(test)]
    pub(crate) before_giving: Hook,
    /// How many pieces were made and not taken from those that were kept.
    #[cfg(test)]
    pub(crate) made: std::sync::atomic::AtomicUsize,
}

#[cfg(test)]
#[derive(Default)]
pub(crate) struct Hook(pub(crate) std::sync::OnceLock<OnGiving>);

#[cfg(test)]
type OnGiving = Box<dyn Fn(Use, usize, &LongRecords) + Send + Sync>;

#[cfg(test)]
impl std::fmt::Debug for Hook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Hook")
    }
}

#[derive(Debug, Default)]
struct Places {
    /// How many are held.
    held: usize,
    /// Those who are at work and will need the memory again.
    awake: usize,
    /// Memory that nobody uses at the moment.
    kept: Kept,
    /// The threads that wait for a place.
    #[cfg(test)]
    waiting: usize,
}

/// What a piece of memory is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Use {
    /// A part of a line that is not known to be long. A thread has one at most, and up to
    /// [`LONG_RECORD_ABOVE_BYTES`] and one byte in it.
    Part,
    /// A long record that is not large: up to [`TESTED_ALONE_ABOVE_BYTES`]. There are no
    /// more of them than places.
    Long,
    /// The one large record that there can be.
    Large,
}

/// Each piece is as long as what was ever written to it.
#[derive(Debug, Default)]
struct Kept {
    parts: Vec<Vec<u8>>,
    long: Vec<Vec<u8>>,
    large: Vec<Vec<u8>>,
}

impl Kept {
    fn of(&mut self, usage: Use) -> &mut Vec<Vec<u8>> {
        match usage {
            Use::Part => &mut self.parts,
            Use::Long => &mut self.long,
            Use::Large => &mut self.large,
        }
    }
}

/// The address space of each piece of memory, also of a short one. The system gives memory
/// only for what is written. The C library of Linux does not give pieces below 32 MiB back to
/// the system, and can hold some for each thread.
const PIECE_ROOM_BYTES: usize = (TESTED_RECORD_MAX_BYTES + MIB) as usize;

/// The address space to ask for when a text of so many bytes is read or made outside of these
/// places. That of a long one is as large as a piece here, so that it goes back to the system
/// as soon as it is dropped.
pub(crate) fn room_for(bytes: usize) -> usize {
    if bytes as u64 > LONG_RECORD_ABOVE_BYTES {
        bytes.max(PIECE_ROOM_BYTES)
    } else {
        bytes
    }
}

/// A piece of memory. Dropped, it is kept for the next one, or goes when nobody is at work.
#[derive(Debug)]
pub(crate) struct Piece<'a> {
    room: &'a LongRecords,
    usage: Use,
    memory: Vec<u8>,
}

impl Piece<'_> {
    /// The first bytes of it. What was written there is still there.
    pub(crate) fn first(&mut self, bytes: usize) -> &mut [u8] {
        if self.memory.len() < bytes {
            #[cfg(test)]
            if self.memory.is_empty() {
                let made = &self.room.made;
                made.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            let more = bytes.max(PIECE_ROOM_BYTES) - self.memory.len();
            self.memory.reserve_exact(more);
            self.memory.resize(bytes, 0);
        }
        &mut self.memory[..bytes]
    }
}

impl Drop for Piece<'_> {
    fn drop(&mut self) {
        let memory = std::mem::take(&mut self.memory);
        if memory.is_empty() {
            return;
        }
        #[cfg(test)]
        if let Some(before) = self.room.before_giving.0.get() {
            before(self.usage, memory.len(), self.room);
        }
        let mut state = self.room.state();
        if state.awake > 0 {
            state.kept.of(self.usage).push(memory);
        } else {
            // Unlocked first: this takes time.
            drop(state);
            drop(memory);
        }
    }
}

impl Default for LongRecords {
    fn default() -> Self {
        Self {
            state: Mutex::default(),
            given_back: Condvar::new(),
            look_again: Duration::from_millis(20),
            #[cfg(test)]
            before_giving: Hook::default(),
            #[cfg(test)]
            made: std::sync::atomic::AtomicUsize::new(0),
        }
    }
}

impl LongRecords {
    /// Nothing can panic while this is locked.
    fn state(&self) -> MutexGuard<'_, Places> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Memory is kept as long as somebody has one of these. A thread that has nothing to do
    /// lets it go.
    pub(crate) fn stay_awake(&self) -> Awake<'_> {
        self.state().awake += 1;
        Awake { room: self }
    }

    /// Lets somebody who is awake wait without the memory. When all of them do, it goes.
    pub(crate) fn rest<T>(&self, wait: impl FnOnce() -> T) -> T {
        /// Also when the wait panics.
        struct Rests<'a>(&'a LongRecords);
        impl Drop for Rests<'_> {
            fn drop(&mut self) {
                self.0.state().awake += 1;
            }
        }
        drop(Awake { room: self });
        let _rests = Rests(self);
        wait()
    }

    fn piece(&self, usage: Use) -> Piece<'_> {
        let memory = self.state().kept.of(usage).pop().unwrap_or_default();
        Piece {
            room: self,
            usage,
            memory,
        }
    }

    /// Memory for a part of a line that is not known to be long.
    pub(crate) fn part_of_a_line(&self) -> Piece<'_> {
        self.piece(Use::Part)
    }

    /// How many places are taken.
    #[cfg(test)]
    pub(crate) fn taken(&self) -> usize {
        self.state().held
    }

    /// The length of each piece of memory that nobody uses: for parts of lines, for long
    /// records, for large ones.
    #[cfg(test)]
    pub(crate) fn kept(&self) -> [Vec<usize>; 3] {
        let state = self.state();
        let kept = &state.kept;
        [&kept.parts, &kept.long, &kept.large].map(|all| all.iter().map(Vec::len).collect())
    }

    /// How many are at work.
    #[cfg(test)]
    pub(crate) fn awake(&self) -> usize {
        self.state().awake
    }

    /// How many threads wait for a place.
    #[cfg(test)]
    pub(crate) fn waiting(&self) -> usize {
        self.state().waiting
    }
}

/// Somebody who is at work with long records: see [`LongRecords::stay_awake`].
#[derive(Debug)]
pub(crate) struct Awake<'a> {
    room: &'a LongRecords,
}

impl Drop for Awake<'_> {
    fn drop(&mut self) {
        let mut state = self.room.state();
        state.awake -= 1;
        let gone = (state.awake == 0).then(|| std::mem::take(&mut state.kept));
        // To give memory back takes time, so the lock is free.
        drop(state);
        drop(gone);
    }
}

/// A place among the long records, with the memory for one. Dropped, it is given back.
#[derive(Debug)]
pub(crate) struct LongHeld<'a> {
    // The memory goes first: whoever gets the place finds it, and takes no new one.
    piece: Piece<'a>,
    _seat: Seat<'a>,
}

/// The count of a place.
#[derive(Debug)]
struct Seat<'a> {
    room: &'a LongRecords,
}

impl Drop for Seat<'_> {
    fn drop(&mut self) {
        self.room.state().held -= 1;
        // All of them: one that is just being cancelled would take the news for nothing.
        self.room.given_back.notify_all();
    }
}

impl LongHeld<'_> {
    /// The first bytes of its memory. What was written there is still there.
    pub(crate) fn memory(&mut self, bytes: usize) -> &mut [u8] {
        self.piece.first(bytes)
    }

    /// Goes over to the memory for large records, with what is in the first `filled` bytes.
    /// The caller has [`Walk::alone`], and keeps it for longer than this. So there is only
    /// one such piece.
    pub(crate) fn become_large(&mut self, filled: usize) {
        let mut large = self.piece.room.piece(Use::Large);
        large.first(filled).copy_from_slice(self.memory(filled));
        self.piece = large;
    }
}

/// What a walk holds for one record. Large memory goes back before the lock is free, so that
/// the next one finds it.
#[derive(Debug)]
pub(crate) struct Held<'a> {
    long: Option<LongHeld<'a>>,
    _alone: Option<MutexGuard<'a, ()>>,
}

impl Held<'_> {
    /// Memory for the text of the record: that of the place when it is long, and otherwise
    /// `own`, which the thread may keep.
    pub(crate) fn memory<'b>(&'b mut self, own: &'b mut Vec<u8>, bytes: usize) -> &'b mut [u8] {
        match &mut self.long {
            Some(long) => long.memory(bytes),
            None => {
                own.resize(bytes, 0);
                own
            }
        }
    }
}

/// A walk that waits for [`Walk::alone`] looks this often whether it can go on,
/// and whether it was cancelled.
const ALONE_CHECK_INTERVAL: Duration = Duration::from_millis(2);

impl<'a> Walk<'a> {
    /// Waits for all that a record with so many bytes needs, before it is read.
    ///
    /// The order is the same everywhere: first a place among the long records, then
    /// [`alone`](Self::alone). Whoever has both waits for nothing more, so nobody waits for
    /// ever. A thread that has a place never asks for another one.
    pub(crate) fn hold_for(&self, bytes: u64) -> Result<Held<'a>, Error> {
        let is_long = bytes > LONG_RECORD_ABOVE_BYTES;
        let mut long = is_long.then(|| self.hold_long()).transpose()?;
        let is_large = bytes > TESTED_ALONE_ABOVE_BYTES;
        let alone = is_large.then(|| self.hold_alone()).transpose()?;
        if let (Some(long), true) = (&mut long, is_large) {
            long.become_large(0);
        }
        Ok(Held {
            long,
            _alone: alone,
        })
    }

    /// Waits for a place among the long records. The signal is asked meanwhile.
    pub(crate) fn hold_long(&self) -> Result<LongHeld<'a>, Error> {
        let room = self.long;
        let mut state = room.state();
        loop {
            if self.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if state.held < LONG_RECORDS_AT_ONCE {
                state.held += 1;
                drop(state);
                return Ok(LongHeld {
                    piece: room.piece(Use::Long),
                    _seat: Seat { room },
                });
            }
            #[cfg(test)]
            {
                state.waiting += 1;
            }
            let waited = room.given_back.wait_timeout(state, room.look_again);
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
            #[cfg(test)]
            {
                state.waiting -= 1;
            }
        }
    }

    /// Waits for the lock of the large records. The signal is asked meanwhile. The caller
    /// has a place among the long records.
    pub(crate) fn hold_alone(&self) -> Result<MutexGuard<'a, ()>, Error> {
        loop {
            if self.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            match self.alone.try_lock() {
                Ok(guard) => return Ok(guard),
                // A test panicked. It has left nothing half done behind it.
                Err(TryLockError::Poisoned(poisoned)) => return Ok(poisoned.into_inner()),
                Err(TryLockError::WouldBlock) => thread::sleep(ALONE_CHECK_INTERVAL),
            }
        }
    }
}

/// Moves the bytes from `from` to `end` to the start of a buffer: what is before them is
/// not needed any more.
///
/// The check matters. Some systems move bytes onto themselves without a look at the two
/// places, and for a long record this is called after each piece: the work would grow with
/// the square of its length.
pub(crate) fn move_to_front(buffer: &mut [u8], from: usize, end: usize) {
    if from > 0 {
        #[cfg(test)]
        MOVED_BYTES.with(|moved| moved.set(moved.get() + end - from));
        buffer.copy_within(from..end, 0);
    }
}

#[cfg(test)]
thread_local! {
    /// How many bytes [`move_to_front`] has moved on this thread.
    pub(crate) static MOVED_BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The bytes that a container covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// For a file of lines: from the first record to the end of the file. For
    /// a value inside a document: the whole value, brackets included. As long
    /// as its end is not known, `span.end` is the end of the file.
    pub span: Span,
    /// Whether `span.end` is the real end.
    pub end_known: bool,
}

impl Extent {
    /// The offset at a fraction of the container: `start + fraction * length`,
    /// rounded down. A fraction below 0, or one that is not a number, counts as
    /// 0, and one above 1 as 1. Use the result with [`Place::Offset`].
    #[must_use]
    pub fn at(self, fraction: f64) -> u64 {
        let fraction = if fraction.is_nan() {
            0.0
        } else {
            fraction.clamp(0.0, 1.0)
        };
        // File sizes are below 2^53, so this is exact.
        let distance = (self.span.len() as f64 * fraction) as u64;
        self.span.start + distance.min(self.span.len())
    }
}

/// How far an index is. A snapshot: the caller asks again when it wants to know
/// more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Bytes of the container that are indexed. They need not be neighbours.
    pub bytes: u64,
    /// Records found in these bytes. The number of all records when `done`.
    pub records: u64,
    /// Whether the index is complete.
    pub done: bool,
    /// Records that start below this offset can be asked for. For the lines of
    /// a file it is always the end of the file.
    pub reach: u64,
}

/// A syntax error in a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxError {
    /// The fault. Its offset counts from the start of the file.
    pub error: JsonError,
    /// The [`SYNTAX_ERROR_CONTEXT_BYTES`](crate::limits::SYNTAX_ERROR_CONTEXT_BYTES)
    /// bytes from that offset on, or fewer at the end of the file. Bytes that
    /// are not UTF-8, and a character that is cut at the end, are `�`.
    pub context: String,
}

/// Where a record lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    /// Offset of its first byte: the first byte of a line or of an array item,
    /// the opening quote of the key of a member.
    pub start: u64,
    /// Its number in the container. In one answer the estimates go up by one
    /// from record to record.
    pub number: RecordNumber,
    /// The key with its quotes, in an object container.
    pub key: Option<Span>,
    /// First byte of its text: of the line, or of the value of an item or a
    /// member.
    pub text_start: u64,
    /// The end of its text. For a line it is before the line end, `\n` or
    /// `\r\n`. White space inside a line stays, also at its start and end.
    /// `None` when the index of a document is still inside this value.
    pub text_end: Option<u64>,
}

impl Record {
    /// The id of the record.
    #[must_use]
    pub fn id(&self) -> RecordId {
        RecordId::File(self.start)
    }

    /// The bytes of its text, when the end is known.
    #[must_use]
    pub fn text(&self) -> Option<Span> {
        self.text_end.map(|end| Span::new(self.text_start, end))
    }

    /// The bytes of its name and its text, when the end is known: what a walk has in memory
    /// of a record that it reads.
    pub(crate) fn bytes(&self) -> Option<u64> {
        let key = self.key.map_or(0, Span::len);
        self.text().map(|text| key + text.len())
    }
}

/// A question for neighbouring records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Query {
    /// The record to start from.
    pub from: Place,
    /// Which way to go from there.
    pub direction: Direction,
    /// Most records in the answer. With 0 the answer has none, and its `end` is
    /// [`End::More`].
    pub count: usize,
    /// Whether the record that `from` leads to may be in the answer.
    pub inclusive: bool,
}

/// Names a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The record that starts at this offset.
    Record(u64),
    /// The first record that starts at or after this offset; past the last
    /// record start, the last record. In a document that is still being indexed
    /// "last" means the last one found so far.
    Offset(u64),
    /// The record with this number, from 1. 0 counts as 1, and a number past
    /// the last record as the last record. When the index does not know the
    /// record yet, the answer has no records and ends with [`End::Pending`]: it
    /// does not wait. The caller asks again when [`Progress`] has moved.
    Number(u64),
}

/// A direction in a container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Towards the end of the file.
    Forward,
    /// Towards the start of the file.
    Backward,
}

/// The answer to a [`Query`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The records in file order, in both directions.
    pub records: Vec<Record>,
    /// What lies behind the last record in the direction of the question: after
    /// `records.last()` going forward, before `records.first()` going backward.
    pub end: End,
}

/// What lies further on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// There may be more records.
    More,
    /// There is nothing further that way. An empty container answers this.
    End,
    /// The index has to go on before this can be answered.
    Pending,
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;
    use crate::limits::MIB;

    /// How long a test waits for another thread before it fails.
    const PATIENCE: Duration = Duration::from_secs(60);

    /// What walks share, that lives as long as every thread.
    #[derive(Clone, Default)]
    struct Shared(Arc<(Cancel, Mutex<()>, LongRecords)>);

    impl Shared {
        fn how(&self) -> Walk<'_> {
            let (cancel, alone, long) = &*self.0;
            Walk {
                cancel,
                alone,
                long,
            }
        }

        /// Holds what a record of this size needs on another thread, which then gives it
        /// back at once.
        fn hold(&self, bytes: u64) -> mpsc::Receiver<Result<(), Error>> {
            let (shared, (ended, has_ended)) = (self.clone(), mpsc::channel());
            thread::spawn(move || ended.send(shared.how().hold_for(bytes).map(drop)));
            has_ended
        }

        /// As long as this lives, whoever waits on the thread of a test is stopped when it
        /// takes too long. So a test whose place is lost fails and does not hang.
        #[must_use]
        fn no_wait_for_ever(&self) -> mpsc::Sender<()> {
            let (shared, (running, ended)) = (self.clone(), mpsc::channel());
            thread::spawn(move || {
                if ended.recv_timeout(PATIENCE) == Err(mpsc::RecvTimeoutError::Timeout) {
                    shared.0.0.cancel();
                }
            });
            running
        }

        fn all_places(&self) -> Vec<Held<'_>> {
            let one = |_| self.how().hold_for(LONG_RECORD_ABOVE_BYTES + 1);
            let all = (0..LONG_RECORDS_AT_ONCE).map(one);
            all.map(|held| held.expect("a place")).collect()
        }
    }

    #[track_caller]
    fn wait_for(what: &str, mut is_so: impl FnMut() -> bool) {
        let started = std::time::Instant::now();
        while !is_so() {
            assert!(started.elapsed() < PATIENCE, "waited too long for: {what}");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[track_caller]
    fn ends(what: &str, one: &mpsc::Receiver<Result<(), Error>>) -> Result<(), Error> {
        let ended = one.recv_timeout(PATIENCE);
        ended.unwrap_or_else(|_| panic!("waited too long for: {what}"))
    }

    #[test]
    fn a_place_is_given_back() {
        // Nobody looks again by himself while this test runs.
        let room = LongRecords {
            look_again: 10 * PATIENCE,
            ..LongRecords::default()
        };
        let shared = Shared(Arc::new((Cancel::new(), Mutex::new(()), room)));
        let long = &shared.0.2;
        let mut held = shared.all_places();
        assert_eq!(long.taken(), LONG_RECORDS_AT_ONCE);
        // One that is not long needs none.
        let short = shared.hold(LONG_RECORD_ABOVE_BYTES);
        ends("a short one", &short).expect("no place");
        let fifth = shared.hold(LONG_RECORD_ABOVE_BYTES + 1);
        wait_for("the fifth to wait", || long.waiting() == 1);
        held.pop();
        ends("the fifth", &fifth).expect("nobody stopped it");
        drop(held);
        wait_for("all places", || long.taken() == 0);
    }

    #[test]
    fn a_wait_for_a_place_can_be_stopped() {
        let shared = Shared::default();
        let long = &shared.0.2;
        let held = shared.all_places();
        let fifth = shared.hold(LONG_RECORD_ABOVE_BYTES + 1);
        wait_for("the fifth to wait", || long.waiting() == 1);
        shared.0.0.cancel();
        let fifth = ends("the fifth", &fifth);
        assert!(matches!(fifth, Err(Error::Cancelled)), "{fifth:?}");
        assert_eq!(long.taken(), LONG_RECORDS_AT_ONCE);
        drop(held);
        assert_eq!(long.taken(), 0);
        // Also when there is room, one that was stopped takes none.
        assert!(matches!(shared.how().hold_long(), Err(Error::Cancelled)));
        assert_eq!(long.taken(), 0);
    }

    #[test]
    fn both_places_are_taken_in_order() {
        let shared = Shared::default();
        let long = &shared.0.2;
        let alone = shared.0.1.lock().expect("it is free");
        let large = shared.hold(TESTED_ALONE_ABOVE_BYTES + 1);
        // It waits for the lock, and has its place already.
        wait_for("its place", || long.taken() == 1);
        assert!(large.try_recv().is_err());
        // A long one beside it does not wait for the lock.
        let other = shared.hold(TESTED_ALONE_ABOVE_BYTES);
        ends("the long one", &other).expect("nobody stopped it");
        // One that is stopped there gives its place back.
        shared.0.0.cancel();
        let large = ends("the large one", &large);
        assert!(matches!(large, Err(Error::Cancelled)), "{large:?}");
        assert_eq!(long.taken(), 0);
        drop(alone);
    }

    fn in_memory(bytes: u64) -> usize {
        usize::try_from(bytes).expect("it is in memory")
    }

    /// The C library of Linux keeps what is freed in pieces up to 32 MiB.
    #[test]
    fn a_long_text_does_not_stay_with_its_thread() {
        let long = in_memory(LONG_RECORD_ABOVE_BYTES);
        assert_eq!(room_for(long), long);
        assert!(room_for(long + 1) as u64 > 32 * MIB);
        let most = 2 * PIECE_ROOM_BYTES;
        assert_eq!(room_for(most), most);
        assert_eq!(room_for(0), 0);
    }

    #[test]
    fn memory_is_used_again() {
        let shared = Shared::default();
        let long = &shared.0.2;
        let _awake = long.stay_awake();
        let (five, six) = (in_memory(5 * MIB), in_memory(6 * MIB));
        let mut own = Vec::new();
        let mut held = shared.how().hold_for(5 * MIB).expect("a place");
        held.memory(&mut own, five)[five - 1] = 7;
        assert_eq!(long.kept().concat(), [0; 0]);
        drop(held);
        assert_eq!(long.kept(), [vec![], vec![five], vec![]]);
        let mut held = shared.how().hold_for(6 * MIB).expect("a place");
        let memory = held.memory(&mut own, six);
        assert_eq!((memory.len(), memory[five - 1], memory[five]), (six, 7, 0));
        // A shorter one gets what it asked for, and the rest stays.
        assert_eq!(held.memory(&mut own, 10).len(), 10);
        drop(held);
        assert_eq!(long.kept(), [vec![], vec![six], vec![]]);
        // The memory of the thread is for records that are not long.
        assert_eq!(own.capacity(), 0);
        let mut held = shared.how().hold_for(MIB).expect("no place");
        held.memory(&mut own, in_memory(MIB));
        drop(held);
        assert_eq!(own.len(), in_memory(MIB));
        assert_eq!(long.kept(), [vec![], vec![six], vec![]]);
    }

    #[test]
    fn memory_goes_when_nobody_is_at_work() {
        let shared = Shared::default();
        let _limit = shared.no_wait_for_ever();
        let long = &shared.0.2;
        let use_all = || {
            for bytes in [5 * MIB, 17 * MIB] {
                let mut held = shared.how().hold_for(bytes).expect("a place");
                held.memory(&mut Vec::new(), in_memory(bytes));
            }
            long.part_of_a_line().first(10);
        };
        let count = || long.kept().map(|pieces| pieces.len());
        // Nobody has said that he goes on.
        use_all();
        assert_eq!(count(), [0, 0, 0]);
        let (one, other) = (long.stay_awake(), long.stay_awake());
        use_all();
        assert_eq!(count(), [1, 1, 1]);
        drop(one);
        assert_eq!(count(), [1, 1, 1]);
        // The only one who is left waits for something.
        long.rest(|| {
            assert_eq!(count(), [0, 0, 0]);
            use_all();
            assert_eq!(count(), [0, 0, 0]);
        });
        use_all();
        assert_eq!(count(), [1, 1, 1]);
        drop(other);
        assert_eq!(count(), [0, 0, 0]);
    }

    /// The C library of Linux gives a piece back to the system only above 32 MiB. It would hold
    /// smaller ones for each thread: with 15 threads twice as much as the pieces themselves.
    #[test]
    fn each_piece_has_room_enough_to_go_back() {
        let room = LongRecords::default();
        let _awake = room.stay_awake();
        for usage in [Use::Part, Use::Long, Use::Large] {
            let mut piece = room.piece(usage);
            piece.first(1);
            assert!(piece.memory.capacity() as u64 > 32 * MIB, "{usage:?}");
            // And it need not move for any record that is read.
            let before = piece.memory.capacity();
            piece.first(in_memory(TESTED_ALONE_ABOVE_BYTES));
            assert_eq!(piece.memory.capacity(), before, "{usage:?}");
        }
    }

    /// There is a piece for each place and one for a large record, whatever the threads do.
    #[test]
    fn memory_is_bounded_by_the_places() {
        let shared = Shared::default();
        let _limit = shared.no_wait_for_ever();
        let long = &shared.0.2;
        let _awake = long.stay_awake();
        thread::scope(|scope| {
            for number in 0..8_u64 {
                let shared = &shared;
                scope.spawn(move || {
                    for turn in 0..200 {
                        let is_large = (turn + number) % 3 == 0;
                        let bytes = if is_large { 17 * MIB } else { 5 * MIB };
                        let held = shared.how().hold_for(bytes);
                        // As much as shows whose memory it is.
                        let bytes = if is_large { 2 } else { 1 };
                        held.expect("a place").memory(&mut Vec::new(), bytes);
                    }
                });
            }
        });
        let [parts, usual, large] = long.kept();
        assert_eq!((parts.len(), large), (0, vec![2]));
        assert!(usual.len() <= LONG_RECORDS_AT_ONCE, "{usual:?}");
        assert!(usual.iter().all(|&bytes| bytes == 1), "{usual:?}");
    }

    /// Whoever gets the place or the lock finds the memory, and takes no new one.
    #[test]
    fn memory_goes_before_the_place_and_the_lock() {
        let alone: Arc<Mutex<()>> = Arc::default();
        let long = LongRecords::default();
        let given: Arc<Mutex<Vec<Use>>> = Arc::default();
        let (lock, log) = (Arc::clone(&alone), Arc::clone(&given));
        let before = move |usage: Use, _, room: &LongRecords| {
            assert_eq!(room.taken(), 1, "{usage:?}");
            assert_eq!(lock.try_lock().is_err(), usage == Use::Large);
            log.lock().expect("no panic").push(usage);
        };
        assert!(long.before_giving.0.set(Box::new(before)).is_ok());
        let how = Walk {
            cancel: &Cancel::new(),
            alone: &alone,
            long: &long,
        };
        for bytes in [5 * MIB, 17 * MIB] {
            let mut held = how.hold_for(bytes).expect("a place");
            held.memory(&mut Vec::new(), 1);
        }
        assert_eq!(*given.lock().expect("no panic"), [Use::Long, Use::Large]);
    }

    #[test]
    fn the_name_of_a_record_counts() {
        let mut record = Record {
            start: 10,
            number: RecordNumber::Unknown,
            key: Some(Span::new(10, 10 + MIB)),
            text_start: 20 + MIB,
            text_end: Some(20 + 5 * MIB),
        };
        assert_eq!(record.bytes(), Some(5 * MIB));
        record.key = None;
        assert_eq!(record.bytes(), Some(4 * MIB));
        record.text_end = None;
        assert_eq!(record.bytes(), None);
    }
}
