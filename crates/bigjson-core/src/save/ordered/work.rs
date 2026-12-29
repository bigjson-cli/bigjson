//! What a thread of an export does: it takes a chunk, finds the records that are wanted
//! and hands over what the maker makes of them.

use std::sync::Mutex;

use super::desk::{Desk, Done, PIECE_BYTES, Piece};
use super::now::{Changed, Here, look};
use super::{Choice, Made, Maker};
use crate::container::{
    Chunk, Container, Direction, End, LongRecords, Place, Query, Record, Walk, Walked,
};
use crate::error::Error;
use crate::kind::ContainerKind;
use crate::limits::{
    CHUNK_BYTES, LONG_RECORD_ABOVE_BYTES, MIB, TESTED_ALONE_ABOVE_BYTES, TESTED_RECORD_MAX_BYTES,
};
use crate::overlay::Inserted;
use crate::pass::{
    Answered, Candidate, Filtered, PICKED_MAX, RecordTest, TestedChunk, guarded, has_bit, ones,
    read_into, read_record,
};
use crate::record::RecordNumber;
use crate::scan::decode_string;
use crate::source::ReadAt;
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

/// A changed record above this size, with its name, is made when the walk is over: the walk
/// can have a place as long as it shows this one, and whoever has a place must not ask for
/// another.
const LATER_ABOVE_BYTES: u64 = LONG_RECORD_ABOVE_BYTES / 2;

/// A thread reads a text up to this size that no walk shows into memory of its own, and a
/// longer one into that of a place. So the memory does not grow with the threads.
const OWN_MEMORY_BYTES: u64 = MIB;

/// A chunk whose records take more than this is taken for one with a long record. Most chunks
/// have 4 MiB and the rest of a record: up to here the record in the middle is asked.
const MARKED_ALONE_ABOVE_BYTES: u64 = CHUNK_BYTES + MIB;

/// Of such a chunk a long record takes more than half, so it holds the middle.
const _: () = assert!(LONG_RECORD_ABOVE_BYTES > MARKED_ALONE_ABOVE_BYTES / 2);

/// How many records are asked for at once behind a walk that was given up.
const RECORDS_AT_ONCE: usize = 1_024;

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
struct Hand<'a> {
    /// Its place in the order of the outputs.
    chunk: u64,
    out: Vec<u8>,
    /// Where the last record ends that was looked at.
    reached: u64,
    done: Done,
    /// There is no room for more.
    is_full: bool,
    /// Its new records that are not made yet, in their order.
    new: &'a [Inserted],
}

impl<'a> Hand<'a> {
    fn new(chunk: u64, reached: u64, new: &'a [Inserted]) -> Self {
        Self {
            chunk,
            out: Vec::new(),
            reached,
            done: Done::default(),
            is_full: false,
            new,
        }
    }

    /// The next new record that stands before a record of the file.
    fn next_new(&mut self, before: u64) -> Option<&'a Inserted> {
        let (new, rest) = self.new.split_first()?;
        if new.after.is_some_and(|after| after >= before) {
            return None;
        }
        self.new = rest;
        Some(new)
    }
}

/// Why a walk was given up.
enum Stopped {
    /// It showed a long record, and there was no room for its outputs.
    Before(u32),
    /// It showed a changed record that is made without it, and what is to be done with it.
    At(Record, u32, Asked),
}

/// What is known of a record that is to be made.
#[derive(Clone, Copy)]
enum Given<'a> {
    /// A walk shows it, as it is in the file.
    Shown {
        key: Option<&'a str>,
        text: Option<&'a [u8]>,
    },
    /// Only its place is known.
    Place,
}

/// Asked for each record of a chunk that is not marked deleted, in the order of the file.
type Ask<'a> = dyn FnMut(u32, &Record) -> Result<Asked, Error> + 'a;

impl Work<'_> {
    /// [`run_over`](Self::run_over) without changes.
    #[cfg(test)]
    pub(super) fn run(&self) {
        self.run_over(None);
    }

    /// Makes the outputs of chunks until none is left, or until the export ends.
    pub(super) fn run_over(&self, changed: Option<&Changed<'_>>) {
        let _awake = self.long.stay_awake();
        loop {
            match guarded(|| self.next_chunk(changed)) {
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
    fn next_chunk(&self, changed: Option<&Changed<'_>>) -> Result<bool, Error> {
        let Some(place) = self.wait(|| self.desk.take())? else {
            return Ok(false);
        };
        // The new records before all others are a chunk that belongs to no bytes. A list
        // without a record has no other one.
        let first = changed.map_or(&[][..], Changed::first);
        let Some(index) = place.checked_sub(u64::from(!first.is_empty())) else {
            let mut hand = Hand::new(place, 0, first);
            self.make_new_ones(u64::MAX, &mut hand)?;
            self.hand_over(&mut hand, true);
            self.desk.finish(place, hand.done);
            return Ok(true);
        };
        let Some(chunk) = self.wait_for(index)? else {
            self.desk.end_at(place);
            return Ok(false);
        };
        let here = changed.map(|changed| self.changes_of(&chunk, changed));
        let here = here.transpose()?;
        let here = here.as_ref();
        let new = here.map_or(&[][..], |here| here.new);
        let mut hand = Hand::new(place, chunk.span.start, new);
        // Asked before anything is known of the records: a record that ends behind this
        // has gone on since.
        let end = self.container.extent().span.end;
        let wanted = self.wanted(&chunk, here)?;
        hand.done.records = match wanted {
            Wanted::These(these) => self.make_these(&chunk, here, &these, end, &mut hand)?,
            Wanted::All => {
                self.make_walked(&chunk, here, &mut |_, _| Ok(Asked::Make), &mut hand)?
            }
            Wanted::Tested => {
                self.make_walked(&chunk, here, &mut |_, _| Ok(Asked::Test), &mut hand)?
            }
        };
        self.make_new_ones(u64::MAX, &mut hand)?;
        hand.done.reached = chunk.span.end;
        self.hand_over(&mut hand, true);
        self.desk.finish(place, hand.done);
        Ok(true)
    }

    /// What is touched in a chunk. With bulk changes that takes reading all of it, into memory
    /// that is not the one of this export. So a chunk with a long record is asked with a place:
    /// else each thread could have such a record in memory. This thread has none.
    fn changes_of<'c>(&self, chunk: &Chunk, changed: &Changed<'c>) -> Result<Here<'c>, Error> {
        let stop = self.desk.stop();
        let first_of = |index| self.container.chunk(index).and_then(|chunk| chunk.first);
        let (first, behind) = (first_of(chunk.index), first_of(chunk.index + 1));
        let count = match first.zip(behind) {
            // Numbers that go down would look like a chunk without a record.
            Some((first, behind)) => Some(behind.checked_sub(first).ok_or(Error::Fault)?),
            None => None,
        };
        if count == Some(0) {
            // No record starts in it: a long line only goes on here.
            return Ok(changed.nothing());
        }
        let query = Query {
            from: Place::Offset(chunk.span.end),
            direction: Direction::Forward,
            count: 1,
            inclusive: true,
        };
        let next = self.container.records(&query, stop)?;
        // The last line of a chunk ends behind it, and only there.
        let end = match next.records.first() {
            Some(record) if record.start >= chunk.span.end => record.start,
            _ if next.end == End::Pending => chunk.span.end,
            _ => self.container.extent().span.end,
        };
        // No record of the chunk is longer than this.
        let most = Span::new(chunk.span.start, end.max(chunk.span.end)).len();
        // Each of the others takes a byte at least. Beside a long one there is no room for as
        // many as most chunks have, so there nobody has to look.
        let beside = most.saturating_sub(LONG_RECORD_ABOVE_BYTES);
        let has_long = most > MARKED_ALONE_ABOVE_BYTES
            || (beside > 0
                && count.is_none_or(|count| count - 1 < beside)
                && self.is_long_around(chunk.span.start + most / 2)?);
        let _held = self.how().hold_for(if has_long {
            most.min(TESTED_RECORD_MAX_BYTES)
        } else {
            0
        })?;
        changed.in_chunk(chunk, stop)
    }

    /// Whether the record that holds an offset is long, or the one behind it.
    fn is_long_around(&self, offset: u64) -> Result<bool, Error> {
        // The first one that starts there or behind, and the one before it.
        let query = Query {
            from: Place::Offset(offset),
            direction: Direction::Backward,
            count: 2,
            inclusive: true,
        };
        let found = self.container.records(&query, self.desk.stop())?;
        // One of them alone is given when it is so long that the answer ends with it.
        let is_long = |record: &Record| {
            let bytes = record.bytes();
            bytes.is_none_or(|bytes| bytes > LONG_RECORD_ABOVE_BYTES)
        };
        Ok(found.records.iter().any(is_long))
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

    fn wanted(&self, chunk: &Chunk, here: Option<&Here<'_>>) -> Result<Wanted, Error> {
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
        let mut either: Vec<u64> = both.map(|(matches, open)| matches | open).collect();
        if let Some(here) = here {
            either = here.with_touched(either, answered.records);
        }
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
        here: Option<&Here<'_>>,
        these: &These,
        end: u64,
        hand: &mut Hand<'_>,
    ) -> Result<u32, Error> {
        if these.positions.is_empty() {
            return Ok(these.records);
        }
        // The name of a member lies outside of its text, so an object is walked.
        let is_picked = these.positions.len() <= PICKED_MAX as usize
            && self.container.kind() == ContainerKind::List;
        if is_picked && self.make_picked(chunk, here, these, end, hand)? {
            return Ok(these.records);
        }
        let mut positions = these.positions.iter().copied().peekable();
        let records = self.make_walked(
            chunk,
            here,
            &mut |position, record| {
                while positions.next_if(|&wanted| wanted < position).is_some() {}
                // It stays there: a walk that begins anew asks for the same one again.
                if positions.peek() != Some(&position) {
                    return Ok(Asked::Skip);
                }
                self.ask(here, these, position, record, end)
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
    fn ask(
        &self,
        here: Option<&Here<'_>>,
        these: &These,
        position: u32,
        record: &Record,
        end: u64,
    ) -> Result<Asked, Error> {
        let mut is_open = false;
        if let Some(answered) = &these.answered {
            answered.check_start(position, record.start)?;
            // The answer is about the text in the file.
            is_open = has_bit(&answered.open, position)
                || here.is_some_and(|here| here.is_touched(position));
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
        here: Option<&Here<'_>>,
        these: &These,
        end: u64,
        hand: &mut Hand<'_>,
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
            let asked = self.ask(here, these, position, record, end)?;
            self.make_new_ones(record.start, hand)?;
            self.wait_if_full(hand)?;
            if let Some(here) = here.filter(|here| here.is_touched(position)) {
                self.make_now(Some(here), record, position, Given::Place, asked, hand)?;
                continue;
            }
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
    /// records in the chunk. `ask` can be asked for the same record twice, one time after
    /// the other.
    fn make_walked(
        &self,
        chunk: &Chunk,
        here: Option<&Here<'_>>,
        ask: &mut Ask<'_>,
        hand: &mut Hand<'_>,
    ) -> Result<u32, Error> {
        let mut from = 0;
        loop {
            let mut stopped = None;
            let walked = self.container.walk(chunk, self.how(), &mut |walked| {
                let Walked {
                    record,
                    position,
                    key,
                    text,
                } = walked;
                self.desk.check()?;
                if position < from
                    || record.start >= self.end
                    || here.is_some_and(|here| here.is_deleted(position))
                {
                    return Ok(());
                }
                let asked = ask(position, &record)?;
                if asked == Asked::Skip {
                    return Ok(());
                }
                if let Some(here) = here.filter(|here| here.is_touched(position)) {
                    if is_for_later(&record) {
                        stopped = Some(Stopped::At(record, position, asked));
                        return Err(Error::Cancelled);
                    }
                    self.make_new_ones(record.start, hand)?;
                    self.wait_if_full(hand)?;
                    let given = Given::Shown {
                        key: key.as_deref(),
                        text,
                    };
                    return self.make_now(Some(here), &record, position, given, asked, hand);
                }
                // With a long record in memory this thread can have the place that the
                // first chunk waits for. So it must not wait for the first chunk now.
                // Also when it has no text: a line slightly above the limit was read, and so
                // was the name of a member.
                let may_be_long = record
                    .bytes()
                    .is_none_or(|bytes| bytes >= MAY_BE_LONG_BYTES);
                loop {
                    if hand.is_full && may_be_long && !self.desk.is_first(hand.chunk) {
                        stopped = Some(Stopped::Before(position));
                        return Err(Error::Cancelled);
                    }
                    self.wait_if_full(hand)?;
                    let Some(new) = hand.next_new(record.start) else {
                        break;
                    };
                    self.make_new(new, hand)?;
                }
                self.make(&record, position, key.as_deref(), text, asked, hand)
            });
            match stopped {
                None => return walked,
                Some(Stopped::Before(position)) => {
                    // Once for a chunk at most: the first one does not come here.
                    self.wait(|| self.desk.wait_until_first(hand.chunk))?;
                    from = position;
                }
                Some(Stopped::At(record, position, asked)) => {
                    return self.make_rest(chunk, here, (record, position, asked), ask, hand);
                }
            }
        }
    }

    /// Makes a changed record that a walk came to, and the rest of the chunk behind it, one
    /// by one. A walk that began anew behind each such record would read all of them again.
    /// Gives the number of records in the chunk.
    fn make_rest(
        &self,
        chunk: &Chunk,
        here: Option<&Here<'_>>,
        (first, position, asked): (Record, u32, Asked),
        ask: &mut Ask<'_>,
        hand: &mut Hand<'_>,
    ) -> Result<u32, Error> {
        let mut asked = Some(asked);
        let mut position = position;
        let mut records = vec![first];
        let mut end = End::More;
        loop {
            for record in &records {
                self.desk.check()?;
                if record.start >= chunk.span.end {
                    return Ok(position);
                }
                let mut record = *record;
                if let Some(first) = chunk.first {
                    record.number = RecordNumber::Exact(first + u64::from(position));
                }
                let is_wanted =
                    record.start < self.end && !here.is_some_and(|here| here.is_deleted(position));
                let asked = match asked.take() {
                    Some(asked) => asked,
                    None if is_wanted => ask(position, &record)?,
                    None => Asked::Skip,
                };
                if asked != Asked::Skip {
                    self.make_new_ones(record.start, hand)?;
                    self.wait_if_full(hand)?;
                    let changes = here.filter(|here| here.is_touched(position));
                    self.make_now(changes, &record, position, Given::Place, asked, hand)?;
                }
                position += 1;
            }
            let Some(last) = records.last().filter(|_| end == End::More) else {
                return Ok(position);
            };
            let query = Query {
                from: Place::Record(last.start),
                direction: Direction::Forward,
                count: RECORDS_AT_ONCE,
                inclusive: false,
            };
            let found = match self.container.records(&query, self.desk.stop()) {
                // It was there a moment ago.
                Err(Error::BadId { .. }) => return Err(Error::Changed),
                found => found?,
            };
            // All of the chunk is known, so what is not known yet lies behind it.
            (records, end) = (found.records, found.end);
        }
    }

    /// Makes the new records that stand before a record of the file. Whoever calls this has
    /// no place among the long records.
    fn make_new_ones(&self, before: u64, hand: &mut Hand<'_>) -> Result<(), Error> {
        while let Some(new) = hand.next_new(before) {
            self.wait_if_full(hand)?;
            self.make_new(new, hand)?;
        }
        Ok(())
    }

    fn make_new(&self, new: &Inserted, hand: &mut Hand<'_>) -> Result<(), Error> {
        self.desk.check()?;
        let bytes = new.text.len() as u64;
        let candidate = Candidate {
            // It is in memory already, so it needs no place among the long ones.
            text: Some(&*new.text).filter(|_| bytes <= TESTED_RECORD_MAX_BYTES),
            bytes,
            number: None,
            key: None,
        };
        let asked = match self.choice {
            Choice::Every => Asked::Make,
            Choice::Matching { .. } => Asked::Test,
        };
        self.make_outputs(&candidate, None, asked, true, hand)
    }

    /// Makes a record as it looks now, or without `here` as it is in the file. The thread has
    /// no place among the long records.
    fn make_now(
        &self,
        here: Option<&Here<'_>>,
        record: &Record,
        position: u32,
        given: Given<'_>,
        asked: Asked,
        hand: &mut Hand<'_>,
    ) -> Result<(), Error> {
        let (stop, how) = (self.desk.stop(), self.how());
        let in_file = record.text().ok_or(Error::Changed)?;
        // A bulk change reads all of it to tell how it looks, into memory of its own. So the
        // place is there before.
        let mut size = match given {
            Given::Shown { .. } => 0,
            Given::Place if in_file.len() > TESTED_RECORD_MAX_BYTES => 0,
            Given::Place => in_file.len(),
        };
        let mut held = how.hold_for(with_place(size))?;
        let (now, can_be_read) = match here {
            Some(here) => look(here.laid, record, stop)?,
            None => (None, true),
        };
        if let (Given::Shown { key, text }, None) = (given, &now) {
            return self.make(record, position, key, text, asked, hand);
        }
        let bytes = self.container.bytes();
        let (source, text): (&dyn ReadAt, Span) = match &now {
            Some(now) => (&now.text, Span::new(0, now.text.size())),
            None => (&*bytes, in_file),
        };
        let new_name = now.as_ref().and_then(|now| now.key.as_deref());
        let name = match given {
            Given::Place if new_name.is_none() => record.key,
            _ => None,
        };
        // As in a walk: a member with such a name is not read.
        let has_short_name = name.is_none_or(|name| name.len() <= TESTED_ALONE_ABOVE_BYTES);
        let name = name.filter(|_| has_short_name);
        let is_read = can_be_read && has_short_name && text.len() <= TESTED_RECORD_MAX_BYTES;
        let needed = name.map_or(0, Span::len) + if is_read { text.len() } else { 0 };
        if room_of(needed) > room_of(size) {
            // Nobody asks for a place with one in his hands.
            drop(held);
            size = needed;
            held = how.hold_for(with_place(size))?;
        }
        let mut name_text = Vec::new();
        if let Some(name) = name {
            read_record(&*bytes, name, &mut name_text, stop)?;
        }
        let name = name.map(|_| decode_string(&name_text));
        let key = match given {
            Given::Shown { key, .. } => new_name.or(key),
            Given::Place => new_name.or(name.as_deref()),
        };
        let mut own = Vec::new();
        let read = if is_read {
            let memory = held.memory(&mut own, text.range().len());
            read_into(source, text.start, memory, stop)?;
            Some(&*memory)
        } else {
            None
        };
        hand.reached = in_file.end;
        let candidate = Candidate {
            text: read,
            bytes: text.len(),
            number: record.number.exact(),
            key,
        };
        self.make_outputs(&candidate, Some(position), asked, now.is_some(), hand)
    }

    fn wait_if_full(&self, hand: &mut Hand<'_>) -> Result<(), Error> {
        if hand.is_full {
            self.wait(|| self.desk.wait_for_room(hand.chunk))?;
            hand.is_full = false;
        }
        Ok(())
    }

    /// Tests a record as it is in the file, if that is asked, and makes its outputs.
    fn make(
        &self,
        record: &Record,
        position: u32,
        key: Option<&str>,
        text: Option<&[u8]>,
        asked: Asked,
        hand: &mut Hand<'_>,
    ) -> Result<(), Error> {
        self.desk.check()?;
        hand.reached = record.text_end.unwrap_or(record.text_start);
        let candidate = Candidate {
            text,
            bytes: record.text().map_or(0, Span::len),
            number: record.number.exact(),
            key,
        };
        self.make_outputs(&candidate, Some(position), asked, false, hand)
    }

    /// `position` is that of a record of the file. `is_changed`: the text is not the one in
    /// the file, so [`RecordTest::cannot_match`] is not asked.
    #[inline]
    fn make_outputs(
        &self,
        candidate: &Candidate<'_>,
        position: Option<u32>,
        asked: Asked,
        is_changed: bool,
        hand: &mut Hand<'_>,
    ) -> Result<(), Error> {
        let stop = self.desk.stop();
        if let (Asked::Test, Choice::Matching { test, .. }) = (asked, self.choice) {
            match says(test, candidate, is_changed, self.desk)? {
                Truth::True => {}
                Truth::Unknown if candidate.text.is_none() => {
                    hand.done.fail(position);
                    return Ok(());
                }
                Truth::False | Truth::Unknown => return Ok(()),
            }
        }
        let before = hand.out.len();
        let made = self.maker.make(candidate, &mut hand.out, stop)?;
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
    fn hand_over(&self, hand: &mut Hand<'_>, is_last: bool) {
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
    /// A record that is not in the file has no position.
    fn fail(&mut self, position: Option<u32>) {
        self.failed += 1;
        self.first_failed = self.first_failed.or(position);
    }
}

fn is_for_later(record: &Record) -> bool {
    record.bytes().is_none_or(|bytes| bytes > LATER_ABOVE_BYTES)
}

/// What [`Walk::hold_for`] is asked for a text that no walk shows.
fn with_place(bytes: u64) -> u64 {
    if bytes <= OWN_MEMORY_BYTES {
        bytes
    } else {
        bytes.max(LONG_RECORD_ABOVE_BYTES + 1)
    }
}

/// Which memory such a text needs: that of the thread, that of a place, or the one for large
/// records.
fn room_of(bytes: u64) -> u8 {
    u8::from(bytes > OWN_MEMORY_BYTES) + u8::from(bytes > TESTED_ALONE_ABOVE_BYTES)
}

/// What a test says about a record.
fn says(
    test: &dyn RecordTest,
    record: &Candidate<'_>,
    is_changed: bool,
    desk: &Desk<'_>,
) -> Result<Truth, Error> {
    if !is_changed && record.text.is_some_and(|text| test.cannot_match(text)) {
        return Ok(Truth::False);
    }
    Ok(test.test(record, desk.stop())?.truth)
}
