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
use crate::limits::{LONG_RECORD_ABOVE_BYTES, LONG_RECORDS_AT_ONCE, TESTED_ALONE_ABOVE_BYTES};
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
#[derive(Debug, Default)]
pub struct LongRecords {
    /// How many are held.
    held: Mutex<usize>,
    /// A place was given back.
    given_back: Condvar,
}

/// The signal of a walk wakes nobody, so one that waits for a place looks this often.
const LONG_CHECK_INTERVAL: Duration = Duration::from_millis(20);

impl LongRecords {
    /// Nothing can panic while this is locked.
    fn held(&self) -> MutexGuard<'_, usize> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How many places are taken.
    #[cfg(test)]
    pub(crate) fn taken(&self) -> usize {
        *self.held()
    }
}

/// A place among the long records. Dropped, it is given back.
#[derive(Debug)]
pub(crate) struct LongHeld<'a> {
    room: &'a LongRecords,
}

impl Drop for LongHeld<'_> {
    fn drop(&mut self) {
        *self.room.held() -= 1;
        // All of them: one that is just being cancelled would take the news for nothing.
        self.room.given_back.notify_all();
    }
}

/// What a walk holds for one record. It is dropped after the text of the record, and gives
/// back in the opposite order.
#[derive(Debug)]
pub(crate) struct Held<'a> {
    _alone: Option<MutexGuard<'a, ()>>,
    long: Option<LongHeld<'a>>,
}

impl Held<'_> {
    /// Whether the record is long. Its memory then goes before this does.
    pub(crate) fn is_long(&self) -> bool {
        self.long.is_some()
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
        let long = is_long.then(|| self.hold_long()).transpose()?;
        let is_large = bytes > TESTED_ALONE_ABOVE_BYTES;
        let alone = is_large.then(|| self.hold_alone()).transpose()?;
        Ok(Held {
            _alone: alone,
            long,
        })
    }

    /// Waits for a place among the long records. The signal is asked meanwhile.
    pub(crate) fn hold_long(&self) -> Result<LongHeld<'a>, Error> {
        let mut held = self.long.held();
        loop {
            if self.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if *held < LONG_RECORDS_AT_ONCE {
                *held += 1;
                return Ok(LongHeld { room: self.long });
            }
            let waited = self.long.given_back.wait_timeout(held, LONG_CHECK_INTERVAL);
            held = waited.unwrap_or_else(PoisonError::into_inner).0;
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
    const PATIENCE: Duration = Duration::from_secs(20);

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
        fn hold(&self, bytes: u64) -> mpsc::Receiver<Result<bool, Error>> {
            let (shared, (ended, has_ended)) = (self.clone(), mpsc::channel());
            thread::spawn(move || {
                let held = shared.how().hold_for(bytes);
                ended.send(held.map(|held| held.is_long()))
            });
            has_ended
        }

        #[track_caller]
        fn wait_for_places(&self, count: usize) {
            let started = std::time::Instant::now();
            while self.0.2.taken() != count {
                assert!(started.elapsed() < PATIENCE, "never {count} places");
                thread::sleep(Duration::from_millis(1));
            }
        }
    }

    #[test]
    fn a_place_is_given_back() {
        let shared = Shared::default();
        let how = shared.how();
        let mut held: Vec<_> = (0..LONG_RECORDS_AT_ONCE)
            .map(|_| how.hold_for(LONG_RECORD_ABOVE_BYTES + 1).expect("a place"))
            .collect();
        assert_eq!(shared.0.2.taken(), LONG_RECORDS_AT_ONCE);
        // One that is not long needs none.
        let short = shared.hold(LONG_RECORD_ABOVE_BYTES);
        let short = short.recv_timeout(PATIENCE).expect("it needs no place");
        assert!(!short.expect("nobody stopped it"));
        let fifth = shared.hold(LONG_RECORD_ABOVE_BYTES + 1);
        held.pop();
        let fifth = fifth.recv_timeout(PATIENCE).expect("it has its place");
        assert!(fifth.expect("nobody stopped it"));
        drop(held);
        shared.wait_for_places(0);
    }

    #[test]
    fn a_wait_for_a_place_can_be_stopped() {
        let shared = Shared::default();
        let how = shared.how();
        let held: Vec<_> = (0..LONG_RECORDS_AT_ONCE)
            .map(|_| how.hold_long().expect("a place"))
            .collect();
        let fifth = shared.hold(LONG_RECORD_ABOVE_BYTES + 1);
        shared.0.0.cancel();
        let fifth = fifth.recv_timeout(PATIENCE).expect("it ends");
        assert!(matches!(fifth, Err(Error::Cancelled)), "{fifth:?}");
        assert_eq!(shared.0.2.taken(), LONG_RECORDS_AT_ONCE);
        drop(held);
        assert_eq!(shared.0.2.taken(), 0);
        // Also when there is room, one that was stopped takes none.
        assert!(matches!(how.hold_long(), Err(Error::Cancelled)));
        assert_eq!(shared.0.2.taken(), 0);
    }

    #[test]
    fn both_places_are_taken_in_order() {
        let shared = Shared::default();
        let alone = shared.0.1.lock().expect("it is free");
        let large = shared.hold(TESTED_ALONE_ABOVE_BYTES + 1);
        // It waits for the lock, and has its place already.
        shared.wait_for_places(1);
        assert!(large.try_recv().is_err());
        // A long one beside it does not wait for the lock.
        let long = shared.hold(TESTED_ALONE_ABOVE_BYTES);
        let long = long.recv_timeout(PATIENCE).expect("it has its place");
        assert!(long.expect("nobody stopped it"));
        // One that is stopped there gives its place back.
        shared.0.0.cancel();
        let large = large.recv_timeout(PATIENCE).expect("it ends");
        assert!(matches!(large, Err(Error::Cancelled)), "{large:?}");
        assert_eq!(shared.0.2.taken(), 0);
        drop(alone);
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
