//! What a thread of an export does: it takes a chunk, finds the records that are wanted
//! and hands over what the maker makes of them.

use std::sync::Mutex;

use super::desk::{Desk, Done, PIECE_BYTES, Piece};
use super::{Choice, Made, Maker};
use crate::container::{Chunk, Container, LongRecords, Record, Walk, Walked};
use crate::error::Error;
use crate::kind::ContainerKind;
use crate::limits::{CHUNK_BYTES, LONG_RECORD_ABOVE_BYTES, TESTED_RECORD_MAX_BYTES};
use crate::pass::{
    Answered, Candidate, Filtered, PICKED_MAX, RecordTest, TestedChunk, guarded, has_bit, ones,
    read_into,
};
use crate::span::Span;
use crate::truth::Truth;

/// A walk can have a place among the long records ([`Walk::long`]), and with it
/// [`Walk::alone`], while a record of this size is in memory. It takes the place for a
/// longer one, and for one that may be longer until its line end was read.
const MAY_BE_LONG_BYTES: u64 = LONG_RECORD_ABOVE_BYTES;

/// A walk over lines keeps its place until it ends. So the line that it took it for must be
/// the last one of its chunk, or this thread would wait with the place after it.
const _: () = assert!(CHUNK_BYTES <= MAY_BE_LONG_BYTES);

/// What an allocation may have beyond the outputs in it when they are handed over: only
/// their length is counted.
const SPARE_BYTES: usize = PIECE_BYTES / 4;

/// What all threads of an export work with.
pub(super) struct Work<'a> {
    pub(super) container: &'a dyn Container,
    pub(super) choice: Choice<'a>,
    pub(super) maker: &'a dyn Maker,
    /// Whether the maker or the test must know the number of a record.
    pub(super) needs_number: bool,
    /// The end of the container when the export began. Records that begin behind it are
    /// left out: a log can grow faster than it is written.
    pub(super) end: u64,
    pub(super) desk: &'a Desk<'a>,
    /// Held while a large record is in memory.
    pub(super) alone: &'a Mutex<()>,
    /// The room for long records.
    pub(super) long: &'a LongRecords,
    /// Whether there is only one thread.
    pub(super) is_one_thread: bool,
}

/// The records of a chunk that are wanted.
enum Wanted {
    All,
    /// Each is to be tested.
    Tested,
    /// Somebody has tested them.
    These(These),
}

struct These {
    /// How many records the chunk has.
    records: u32,
    /// The positions of those that match and of those that are open. They go up.
    positions: Vec<u32>,
    /// What a test has said of the whole chunk, which can leave records open.
    answered: Option<Answered>,
}

/// What is to be done with a record.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asked {
    Skip,
    Test,
    Make,
}

/// What a thread has in its hands of a chunk.
struct Hand {
    chunk: u64,
    out: Vec<u8>,
    /// Where the last record ends that was looked at.
    reached: u64,
    done: Done,
    /// There is no room for more.
    is_full: bool,
}

impl Work<'_> {
    /// Makes the outputs of chunks until none is left, or until the export ends.
    pub(super) fn run(&self) {
        let _awake = self.long.stay_awake();
        loop {
            match guarded(|| self.next_chunk()) {
                Some(Ok(true)) => {}
                Some(Ok(false)) => return,
                Some(Err(error)) => {
                    let was_stopped = self.desk.check().is_err();
                    return match error {
                        // The writer knows why.
                        Error::Cancelled if was_stopped => self.desk.end(),
                        // Nobody stopped it.
                        Error::Cancelled => self.desk.fail(Error::Fault),
                        error => self.desk.fail(error),
                    };
                }
                None => return self.desk.fail(Error::Fault),
            }
        }
    }

    /// `false`: there was none left.
    fn next_chunk(&self) -> Result<bool, Error> {
        let Some(index) = self.wait(|| self.desk.take())? else {
            return Ok(false);
        };
        let Some(chunk) = self.wait_for(index)? else {
            self.desk.end_at(index);
            return Ok(false);
        };
        let mut hand = Hand {
            chunk: index,
            out: Vec::new(),
            reached: chunk.span.start,
            done: Done::default(),
            is_full: false,
        };
        // Asked before anything is known of the records: a record that ends behind this
        // has gone on since.
        let end = self.container.extent().span.end;
        let wanted = self.wanted(&chunk)?;
        hand.done.records = match wanted {
            Wanted::These(these) => self.make_these(&chunk, &these, end, &mut hand)?,
            Wanted::All => self.make_walked(&chunk, &mut |_, _| Ok(Asked::Make), &mut hand)?,
            Wanted::Tested => self.make_walked(&chunk, &mut |_, _| Ok(Asked::Test), &mut hand)?,
        };
        hand.done.reached = chunk.span.end;
        self.hand_over(&mut hand, true);
        self.desk.finish(index, hand.done);
        Ok(true)
    }

    /// The chunk, as soon as the container knows it, and its number if that is needed.
    /// `None` when there is no such chunk, or when it begins behind the end.
    fn wait_for(&self, index: u64) -> Result<Option<Chunk>, Error> {
        loop {
            let chunks = self.container.chunks();
            if index >= chunks.known && chunks.complete {
                return Ok(None);
            }
            if let Some(chunk) = self.container.chunk(index) {
                if chunk.span.start >= self.end {
                    return Ok(None);
                }
                if chunk.first.is_some() || !self.needs_number {
                    return Ok(Some(chunk));
                }
            }
            // The file may be gone, and then nobody goes on with its index.
            if let Some(error) = self.known().and_then(Filtered::failure) {
                return Err(error);
            }
            self.desk.wait_for_container()?;
        }
    }

    fn known(&self) -> Option<&Filtered> {
        match self.choice {
            Choice::Every => None,
            Choice::Matching { known, .. } => known,
        }
    }

    /// Waits for the writer. The reader of an export can stop for hours, so when all threads
    /// wait, the memory of the long records goes. A thread without others waits after each
    /// chunk, mostly for a moment, and keeps its own: a piece of each kind at most.
    fn wait<T>(&self, wait: impl FnOnce() -> T) -> T {
        if self.is_one_thread {
            wait()
        } else {
            self.long.rest(wait)
        }
    }

    fn how(&self) -> Walk<'_> {
        Walk {
            cancel: self.desk.stop(),
            alone: self.alone,
            long: self.long,
        }
    }

    fn wanted(&self, chunk: &Chunk) -> Result<Wanted, Error> {
        let Choice::Matching { test, known } = self.choice else {
            return Ok(Wanted::All);
        };
        if let Some(tested) = known.and_then(|known| known.tested(chunk)) {
            let TestedChunk { records, matches } = tested;
            return Ok(Wanted::These(These {
                records,
                positions: matches,
                answered: None,
            }));
        }
        let Some(answered) = test.whole_chunk(self.container, chunk, self.how())? else {
            return Ok(Wanted::Tested);
        };
        // A test can ignore the signal and answer all the same.
        self.desk.check()?;
        if !answered.is_sound(chunk.span) {
            return Err(Error::Fault);
        }
        let both = answered.matches.iter().zip(&answered.open);
        let either: Vec<u64> = both.map(|(matches, open)| matches | open).collect();
        Ok(Wanted::These(These {
            records: answered.records,
            positions: ones(&either).collect(),
            answered: Some(answered),
        }))
    }

    /// Takes the records that somebody has picked already. `end` is where the container
    /// ended before he was asked.
    fn make_these(
        &self,
        chunk: &Chunk,
        these: &These,
        end: u64,
        hand: &mut Hand,
    ) -> Result<u32, Error> {
        if these.positions.is_empty() {
            return Ok(these.records);
        }
        // The name of a member lies outside of its text, so an object is walked.
        let is_picked = these.positions.len() <= PICKED_MAX as usize
            && self.container.kind() == ContainerKind::List;
        if is_picked && self.make_picked(chunk, these, end, hand)? {
            return Ok(these.records);
        }
        let mut positions = these.positions.iter().copied().peekable();
        let records = self.make_walked(
            chunk,
            &mut |position, record| {
                while positions.next_if(|&wanted| wanted < position).is_some() {}
                // It stays there: a walk that begins anew asks for the same one again.
                if positions.peek() != Some(&position) {
                    return Ok(Asked::Skip);
                }
                self.ask(these, position, record, end)
            },
            hand,
        )?;
        if records == these.records {
            Ok(records)
        } else if these.answered.is_some() {
            // The answer is about other records.
            Err(Error::Fault)
        } else {
            Err(Error::Changed)
        }
    }

    /// Whether one of these records must be tested. `end` as in
    /// [`make_these`](Self::make_these).
    fn ask(&self, these: &These, position: u32, record: &Record, end: u64) -> Result<Asked, Error> {
        let mut is_open = false;
        if let Some(answered) = &these.answered {
            answered.check_start(position, record.start)?;
            is_open = has_bit(&answered.open, position);
        }
        // The last line had no line end when it was tested. It has gone on since, or a
        // `\r` at its end belongs to its line end now.
        let was_last = record.text_end.is_none_or(|text_end| text_end + 1 >= end);
        let has_changed = was_last && self.container.extent().span.end != end;
        Ok(if is_open || has_changed {
            Asked::Test
        } else {
            Asked::Make
        })
    }

    /// Reads a few records one by one. `false`: they are not there, and a walk finds out
    /// why.
    fn make_picked(
        &self,
        chunk: &Chunk,
        these: &These,
        end: u64,
        hand: &mut Hand,
    ) -> Result<bool, Error> {
        let positions = &these.positions;
        let records = match self.container.pick(chunk, positions, self.desk.stop()) {
            Ok(records) if records.len() == positions.len() => records,
            Ok(_) | Err(Error::Changed) => return Ok(false),
            Err(error) => return Err(error),
        };
        // Not before the records were found: the file can have grown.
        let bytes = self.container.bytes();
        let mut buffer = Vec::new();
        for (&position, record) in positions.iter().zip(&records) {
            if record.start >= self.end {
                break;
            }
            let asked = self.ask(these, position, record, end)?;
            self.wait_if_full(hand)?;
            let span = record.text().ok_or(Error::Changed)?;
            if span.len() > TESTED_RECORD_MAX_BYTES {
                self.make(record, position, None, None, asked, hand)?;
                continue;
            }
            let mut held = self.how().hold_for(span.len())?;
            let text = held.memory(&mut buffer, span.range().len());
            read_into(&*bytes, span.start, text, self.desk.stop())?;
            self.make(record, position, None, Some(text), asked, hand)?;
        }
        Ok(true)
    }

    /// Walks over the chunk and takes the records that `ask` wants. Gives the number of
    /// records in the chunk. `ask` is asked in the order of the file, and it can be asked
    /// for the same record twice, one time after the other.
    fn make_walked(
        &self,
        chunk: &Chunk,
        ask: &mut dyn FnMut(u32, &Record) -> Result<Asked, Error>,
        hand: &mut Hand,
    ) -> Result<u32, Error> {
        let mut from = 0;
        loop {
            let mut goes_on_at = None;
            let walked = self.container.walk(chunk, self.how(), &mut |walked| {
                let Walked {
                    record,
                    position,
                    key,
                    text,
                } = walked;
                self.desk.check()?;
                if position < from || record.start >= self.end {
                    return Ok(());
                }
                let asked = ask(position, &record)?;
                if asked == Asked::Skip {
                    return Ok(());
                }
                // With a long record in memory this thread can have the place that the
                // first chunk waits for. So it must not wait for the first chunk now.
                // Also when it has no text: a line slightly above the limit was read, and so
                // was the name of a member.
                let may_be_long = record
                    .bytes()
                    .is_none_or(|bytes| bytes >= MAY_BE_LONG_BYTES);
                if hand.is_full && may_be_long && !self.desk.is_first(hand.chunk) {
                    goes_on_at = Some(position);
                    return Err(Error::Cancelled);
                }
                self.wait_if_full(hand)?;
                self.make(&record, position, key.as_deref(), text, asked, hand)
            });
            let Some(position) = goes_on_at else {
                return walked;
            };
            // Once for a chunk at most: the first one does not come here.
            self.wait(|| self.desk.wait_until_first(hand.chunk))?;
            from = position;
        }
    }

    fn wait_if_full(&self, hand: &mut Hand) -> Result<(), Error> {
        if hand.is_full {
            self.wait(|| self.desk.wait_for_room(hand.chunk))?;
            hand.is_full = false;
        }
        Ok(())
    }

    /// Tests a record, if that is asked, and makes its outputs.
    fn make(
        &self,
        record: &Record,
        position: u32,
        key: Option<&str>,
        text: Option<&[u8]>,
        asked: Asked,
        hand: &mut Hand,
    ) -> Result<(), Error> {
        self.desk.check()?;
        hand.reached = record.text_end.unwrap_or(record.text_start);
        let candidate = Candidate {
            text,
            bytes: record.text().map_or(0, Span::len),
            number: record.number.exact(),
            key,
        };
        let stop = self.desk.stop();
        if let (Asked::Test, Choice::Matching { test, .. }) = (asked, self.choice) {
            match says(test, &candidate, self.desk)? {
                Truth::True => {}
                Truth::Unknown if text.is_none() => {
                    hand.done.fail(position);
                    return Ok(());
                }
                Truth::False | Truth::Unknown => return Ok(()),
            }
        }
        let before = hand.out.len();
        let made = self.maker.make(&candidate, &mut hand.out, stop)?;
        match made {
            Made::Outputs(0) => {}
            Made::Outputs(count) => {
                hand.done.outputs += count;
                if hand.out.len() >= PIECE_BYTES {
                    self.hand_over(hand, false);
                }
                return Ok(());
            }
            Made::Broken => hand.done.skipped += 1,
            Made::Failed => hand.done.fail(position),
        }
        // Whatever the maker has left there.
        hand.out.truncate(before);
        hand.out.shrink_to(before.max(PIECE_BYTES + SPARE_BYTES));
        Ok(())
    }

    /// Hands over what was made. `is_last`: the chunk has no more.
    fn hand_over(&self, hand: &mut Hand, is_last: bool) {
        if hand.out.is_empty() {
            return;
        }
        let mut bytes = std::mem::take(&mut hand.out);
        // Very many chunks can wait with a few bytes each.
        if is_last || bytes.capacity() > bytes.len() + SPARE_BYTES {
            bytes.shrink_to_fit();
        }
        if !is_last {
            // Most pieces are not much larger, so they need not grow.
            hand.out.reserve_exact(PIECE_BYTES + SPARE_BYTES);
        }
        let piece = Piece {
            bytes,
            reached: hand.reached,
        };
        hand.is_full = !self.desk.hand_over(hand.chunk, piece);
    }
}

impl Done {
    fn fail(&mut self, position: u32) {
        self.failed += 1;
        self.first_failed.get_or_insert(position);
    }
}

/// What a test says about a record.
fn says(test: &dyn RecordTest, record: &Candidate<'_>, desk: &Desk<'_>) -> Result<Truth, Error> {
    if record.text.is_some_and(|text| test.cannot_match(text)) {
        return Ok(Truth::False);
    }
    Ok(test.test(record, desk.stop())?.truth)
}
