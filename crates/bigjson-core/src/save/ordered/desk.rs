//! What the threads of an export and its writer share: which chunks are in work, the
//! bytes that wait for their turn, and the first error.
//!
//! All of it is behind one lock. Nothing here reads a file, asks a container or calls
//! anything of the caller.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::cancel::Cancel;
use crate::error::Error;
use crate::limits::MIB;

/// How much of its outputs each thread may keep until they are written, besides the
/// outputs of one record.
///
/// Measured (`benches/export.rs`): with 1 or 2 MiB three threads stand still for each
/// other and take up to 1.7 times as long, with 4 to 16 MiB they do not. An output can be
/// larger than its record, so it is not the smallest of these.
const KEPT_BYTES: usize = 8 * MIB as usize;

/// A thread hands over its outputs when it has so many of them.
pub(super) const PIECE_BYTES: usize = 256 * 1024;

/// Outputs that the threads have handed over are counted. Those in their hands are not,
/// and neither is what the writer collects before it writes. So the threads are asked to
/// stop earlier, by the most that can be in these two places.
const COUNTED_BYTES: usize = KEPT_BYTES - 2 * PIECE_BYTES;

/// The signal of the caller wakes nobody, so the writer looks this often while it waits.
const CANCEL_CHECK_INTERVAL: Duration = Duration::from_millis(20);

/// Nobody tells an export that the index of its container has moved, so a thread that
/// waits for that looks this often. A chunk is read in a few of these.
const CONTAINER_CHECK_INTERVAL: Duration = Duration::from_millis(2);

pub(super) struct Desk<'a> {
    state: Mutex<State>,
    /// The writer may have something to do.
    made: Condvar,
    /// A thread may go on.
    room: Condvar,
    threads: usize,
    /// The signal of the caller.
    cancel: &'a Cancel,
    /// Ends the threads. Not the signal of the caller, because they must also end when
    /// the writer has failed.
    stop: Cancel,
}

#[derive(Default)]
struct State {
    /// The chunk that a thread takes next.
    next: u64,
    /// The chunk whose bytes go out now.
    first: u64,
    /// There is no chunk from this one on.
    end: Option<u64>,
    /// The chunks in work, and those that are done and not written.
    parts: BTreeMap<u64, Part>,
    /// The bytes that the writer is writing.
    in_writing: usize,
    /// These, and those of all parts.
    kept: usize,
    failure: Option<Error>,
}

#[derive(Default)]
struct Part {
    pieces: VecDeque<Piece>,
    /// Of all pieces.
    bytes: usize,
    done: Option<Done>,
}

/// Whole outputs of one chunk.
pub(super) struct Piece {
    pub(super) bytes: Vec<u8>,
    /// Where the last record ends whose outputs are here.
    pub(super) reached: u64,
}

/// What became of the records of a chunk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Done {
    pub(super) records: u32,
    pub(super) outputs: u64,
    pub(super) skipped: u64,
    pub(super) failed: u64,
    /// The position of the first one of these.
    pub(super) first_failed: Option<u32>,
    /// Where the chunk ends.
    pub(super) reached: u64,
}

/// What the writer does next.
pub(super) enum Next {
    Write(Piece),
    /// All outputs of a chunk were written.
    Chunk(Done),
    /// All chunks were.
    End,
}

impl State {
    /// Whether a thread may make more for this chunk.
    ///
    /// The first chunk waits for the writer alone, and the writer waits for nobody. So
    /// it always goes on, and with it, sooner or later, all others.
    fn has_room(&self, chunk: u64, threads: usize) -> bool {
        if chunk == self.first {
            let own = self.parts.get(&chunk).map_or(0, |part| part.bytes);
            self.in_writing + own < COUNTED_BYTES
        } else {
            self.kept < (threads - 1) * COUNTED_BYTES
        }
    }
}

impl<'a> Desk<'a> {
    /// For at least one thread.
    pub(super) fn new(threads: usize, cancel: &'a Cancel) -> Self {
        Self {
            state: Mutex::default(),
            made: Condvar::new(),
            room: Condvar::new(),
            threads,
            cancel,
            stop: Cancel::new(),
        }
    }

    /// The signal for the threads and all that they call.
    pub(super) fn stop(&self) -> &Cancel {
        &self.stop
    }

    /// Ends the threads, soon.
    pub(super) fn end(&self) {
        // With the lock, so that a thread that is about to wait does not miss it.
        let state = self.state();
        self.stop.cancel();
        drop(state);
        self.room.notify_all();
        self.made.notify_all();
    }

    /// The first error is the one that is told.
    pub(super) fn fail(&self, error: Error) {
        self.state().failure.get_or_insert(error);
        self.end();
    }

    /// Whether a thread must end. Asked for each record.
    pub(super) fn check(&self) -> Result<(), Error> {
        if self.stop.is_cancelled() || self.cancel.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }

    /// The state is sound after a panic of another thread: no code of others runs
    /// between two changes that belong together.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until something is so, or the threads must end.
    fn wait_until(
        &self,
        mut is_so: impl FnMut(&State) -> bool,
    ) -> Result<MutexGuard<'_, State>, Error> {
        let mut state = self.state();
        loop {
            if self.stop.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if is_so(&state) {
                return Ok(state);
            }
            let waited = self.room.wait(state);
            state = waited.unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// The next chunk for a thread, in the order of the file. `None` when there is none
    /// left. It waits for room.
    pub(super) fn take(&self) -> Result<Option<u64>, Error> {
        let is_over = |state: &State| state.end.is_some_and(|end| end <= state.next);
        let mut state =
            self.wait_until(|state| is_over(state) || state.has_room(state.next, self.threads))?;
        if is_over(&state) {
            return Ok(None);
        }
        let chunk = state.next;
        state.next += 1;
        state.parts.insert(chunk, Part::default());
        Ok(Some(chunk))
    }

    /// There is no such chunk, and none behind it.
    pub(super) fn end_at(&self, chunk: u64) {
        let mut state = self.state();
        state.end = Some(state.end.map_or(chunk, |end| end.min(chunk)));
        drop(state);
        self.made.notify_all();
        self.room.notify_all();
    }

    /// Hands over outputs. `false`: there is no room for more before
    /// [`wait_for_room`](Self::wait_for_room).
    pub(super) fn hand_over(&self, chunk: u64, piece: Piece) -> bool {
        let mut state = self.state();
        let bytes = piece.bytes.len();
        state.kept += bytes;
        if let Some(part) = state.parts.get_mut(&chunk) {
            part.bytes += bytes;
            part.pieces.push_back(piece);
        }
        let is_first = state.first == chunk;
        let has_room = state.has_room(chunk, self.threads);
        drop(state);
        if is_first {
            self.made.notify_all();
        }
        has_room
    }

    pub(super) fn wait_for_room(&self, chunk: u64) -> Result<(), Error> {
        self.wait_until(|state| state.has_room(chunk, self.threads))
            .map(drop)
    }

    pub(super) fn is_first(&self, chunk: u64) -> bool {
        self.state().first == chunk
    }

    pub(super) fn wait_until_first(&self, chunk: u64) -> Result<(), Error> {
        self.wait_until(|state| state.first == chunk).map(drop)
    }

    /// All outputs of a chunk were handed over.
    pub(super) fn finish(&self, chunk: u64, done: Done) {
        if let Some(part) = self.state().parts.get_mut(&chunk) {
            part.done = Some(done);
        }
        self.made.notify_all();
        // The walk may have told the index the numbers that another thread waits for.
        self.room.notify_all();
    }

    /// Waits a moment for the container.
    pub(super) fn wait_for_container(&self) -> Result<(), Error> {
        self.check()?;
        let waited = self
            .room
            .wait_timeout(self.state(), CONTAINER_CHECK_INTERVAL);
        drop(waited.unwrap_or_else(PoisonError::into_inner));
        self.check()
    }

    /// What the writer does next, when that is known at once.
    pub(super) fn next(&self) -> Result<Option<Next>, Error> {
        self.look(&mut self.state())
    }

    /// The same, but it waits. The signal of the caller is asked meanwhile.
    pub(super) fn wait_for_next(&self) -> Result<Next, Error> {
        let mut state = self.state();
        loop {
            if let Some(next) = self.look(&mut state)? {
                return Ok(next);
            }
            let waited = self.made.wait_timeout(state, CANCEL_CHECK_INTERVAL);
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    fn look(&self, state: &mut State) -> Result<Option<Next>, Error> {
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        if let Some(error) = state.failure.take() {
            return Err(error);
        }
        // What it got the last time is written.
        if state.in_writing > 0 {
            state.kept -= state.in_writing;
            state.in_writing = 0;
            self.room.notify_all();
        }
        let first = state.first;
        if state.end.is_some_and(|end| end <= first) {
            return Ok(Some(Next::End));
        }
        let Some(part) = state.parts.get_mut(&first) else {
            return Ok(None);
        };
        if let Some(piece) = part.pieces.pop_front() {
            let bytes = piece.bytes.len();
            part.bytes -= bytes;
            state.in_writing = bytes;
            return Ok(Some(Next::Write(piece)));
        }
        let done = part.done;
        if done.is_some() {
            state.parts.remove(&first);
            state.first += 1;
            self.room.notify_all();
        }
        Ok(done.map(Next::Chunk))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(bytes: usize) -> Piece {
        Piece {
            bytes: vec![b'x'; bytes],
            reached: 0,
        }
    }

    /// Who may go on, step by step, without a thread.
    #[test]
    fn room_is_shared() {
        let cancel = Cancel::new();
        let desk = Desk::new(3, &cancel);
        let take = || desk.take().expect("nobody stopped it").expect("a chunk");
        assert_eq!([take(), take(), take()], [0, 1, 2]);
        // Two threads can be ahead, so there is room for two shares.
        assert!(desk.hand_over(1, piece(COUNTED_BYTES)));
        assert!(desk.hand_over(2, piece(COUNTED_BYTES - 1)));
        assert!(!desk.hand_over(2, piece(1)));
        let has_room = |chunk| desk.state().has_room(chunk, 3);
        assert_eq!([1, 2, 3].map(has_room), [false; 3]);
        // The first one has a share of its own.
        assert!(desk.hand_over(0, piece(COUNTED_BYTES - 1)));
        assert!(!desk.hand_over(0, piece(1)));
        // The bytes count until they are written.
        assert!(matches!(desk.next(), Ok(Some(Next::Write(_)))));
        assert!(!has_room(0));
        assert!(matches!(desk.next(), Ok(Some(Next::Write(_)))));
        assert!(has_room(0));
        assert!(matches!(desk.next(), Ok(None)));
        assert!(!has_room(1));
        // The next one becomes the first, and what it kept is its own share now.
        desk.finish(0, Done::default());
        assert!(matches!(desk.next(), Ok(Some(Next::Chunk(_)))));
        assert_eq!([1, 2, 3].map(has_room), [false; 3]);
        assert!(matches!(desk.next(), Ok(Some(Next::Write(_)))));
        assert!(matches!(desk.next(), Ok(None)));
        assert_eq!([1, 2, 3].map(has_room), [true; 3]);
    }

    #[test]
    fn one_thread_is_never_ahead() {
        let cancel = Cancel::new();
        let desk = Desk::new(1, &cancel);
        assert!(matches!(desk.take(), Ok(Some(0))));
        desk.finish(0, Done::default());
        assert!(!desk.state().has_room(1, 1));
        assert!(matches!(desk.next(), Ok(Some(Next::Chunk(_)))));
        assert!(matches!(desk.take(), Ok(Some(1))));
        desk.end_at(1);
        assert!(matches!(desk.next(), Ok(Some(Next::End))));
        assert!(matches!(desk.take(), Ok(None)));
    }
}
