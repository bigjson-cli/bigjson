//! Tests the records of a chunk, and the ones of it again that a change has touched.

use std::sync::Arc;

use super::board::{Board, Checked, Said, Seen};
use super::matches::Collector;
use super::new::New;
use super::notes::Notes;
use super::past::{History, Past, PastNew};
use super::{Answered, Candidate, RecordTest};
use crate::cancel::Cancel;
use crate::container::{Chunk, Container, Record, Walk};
use crate::error::Error;
use crate::kind::ContainerKind;
use crate::limits::{
    LONG_RECORD_ABOVE_BYTES, MIB, TESTED_ALONE_ABOVE_BYTES, TESTED_RECORD_MAX_BYTES,
};
use crate::overlay::{Laid, Look, Mark};
use crate::scan::{decode_string, validate_within};
use crate::source::ReadAt;
use crate::span::Span;
use crate::truth::Truth;

/// Something that a thread has to test.
pub(super) struct Job {
    /// The number of its pass.
    pub(super) pass: u64,
    pub(super) task: Task,
    pub(super) container: Arc<dyn Container>,
    pub(super) test: Arc<dyn RecordTest>,
    /// The pending changes.
    pub(super) laid: Arc<dyn Laid>,
    /// Those of earlier moments, as far as somebody needs them.
    pub(super) history: History,
    pub(super) cancel: Cancel,
    /// The cells of the density.
    pub(super) cell: u64,
}

pub(super) enum Task {
    /// One chunk.
    Chunk(Chunk, Past),
    /// What was found before the last change.
    CatchUp {
        /// The numbers of the chunks.
        late: Vec<(u64, Past)>,
        new: Option<PastNew>,
    },
}

/// What came of a job.
pub(super) struct Done {
    pub(super) chunks: Vec<(u64, Outcome)>,
    pub(super) new: Option<New>,
    /// So many records differ that each chunk has to be a job of its own.
    pub(super) is_much: bool,
}

pub(super) enum Outcome {
    Checked(Box<Checked>),
    /// What was found before is still so.
    Same,
    /// Nobody has looked at it, or it has other records by now.
    Left,
}

/// Up to so many open records of a chunk are found and read one by one. With more of
/// them the chunk is walked. Measured: up to here a walk is faster only for large
/// items of a list, and beyond it there is little left to win for lines.
pub(crate) const PICKED_MAX: u32 = 64;

/// How much of a record is read before the signal is asked again.
const PIECE_BYTES: usize = 1 << 20;

/// A thread reads the text of a changed record up to this size into memory of its own, and
/// a longer one into that of a place among the long records. So the memory does not grow
/// with the threads.
const OWN_MEMORY_BYTES: u64 = MIB;

/// A changed record above this size is tested when its walk is over. The walk can have a
/// place among the long records as long as it shows this one, and whoever has a place must
/// not ask for another.
const LATER_ABOVE_BYTES: u64 = LONG_RECORD_ABOVE_BYTES / 2;

/// How a record comes to be tested.
#[derive(Clone, Copy)]
enum Given<'a> {
    /// A walk shows it, as it is in the file.
    Shown {
        key: Option<&'a str>,
        text: Option<&'a [u8]>,
    },
    /// Only its place is known.
    Picked,
}

/// The records of a chunk that are looked at one by one.
#[derive(Default)]
struct Apart {
    /// They have pending changes.
    touched: Collector,
    /// They may not be as they were at the moment from which on records are kept.
    differ: Collector,
}

/// What a thread needs for each record, kept for the next one.
#[derive(Default)]
struct Scratch {
    text: Vec<u8>,
    /// Those of the record that was looked at last. Empty when it does not count.
    notes: Notes,
}

/// The record before the one that a walk shows, when its size is wanted.
enum Before {
    No,
    /// It counts, and starts here.
    Counts(u64),
    /// It is looked at after the walk, and starts here.
    Later(u64),
}

impl Before {
    /// It ends here.
    #[inline(always)]
    fn end_at(&mut self, end: u64, board: &mut Board, later: &mut Vec<u64>) {
        match std::mem::replace(self, Self::No) {
            Self::No => {}
            Self::Counts(start) => board.matched_bytes += end.saturating_sub(start),
            Self::Later(start) => later.push(end.saturating_sub(start)),
        }
    }
}

impl Apart {
    fn has(&self, position: u32) -> bool {
        self.touched.has(position) || self.differ.has(position)
    }
}

impl Job {
    /// Does all of it. The signal of `how` is that of the job.
    pub(super) fn run(&self, how: Walk<'_>) -> Result<Done, Error> {
        match &self.task {
            Task::Chunk(chunk, past) => {
                let outcome = if past.is_counted {
                    self.again(chunk, past, None, how)?
                } else {
                    Outcome::Checked(Box::new(self.whole(chunk, past, how)?))
                };
                Ok(Done {
                    chunks: vec![(chunk.index, outcome)],
                    new: None,
                    is_much: false,
                })
            }
            Task::CatchUp { late, new } => {
                let new = new.as_ref().map(|past| self.test_new(past)).transpose()?;
                let (chunks, is_much) = self.catch_up(late, how)?;
                Ok(Done {
                    chunks,
                    new,
                    is_much,
                })
            }
        }
    }

    /// Tests again what differs in chunks that were counted at an earlier moment, up to
    /// [`PICKED_MAX`] records in all. When there are more, the chunks from there on are
    /// left.
    fn catch_up(
        &self,
        late: &[(u64, Past)],
        how: Walk<'_>,
    ) -> Result<(Vec<(u64, Outcome)>, bool), Error> {
        let mut chunks = Vec::with_capacity(late.len());
        let mut left = PICKED_MAX;
        let mut is_much = false;
        for (index, past) in late {
            if self.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let outcome = match self.container.chunk(*index) {
                Some(chunk) if !is_much => {
                    self.again(&chunk, past, Some((&mut left, &mut is_much)), how)?
                }
                _ => Outcome::Left,
            };
            chunks.push((*index, outcome));
        }
        Ok((chunks, is_much))
    }

    /// Tests again what differs in a chunk. `limit` is how many records may be tested, and
    /// is told when that is not enough. When the file has grown meanwhile, that is noticed
    /// when the answer is taken in.
    fn again(
        &self,
        chunk: &Chunk,
        past: &Past,
        limit: Option<(&mut u32, &mut bool)>,
        how: Walk<'_>,
    ) -> Result<Outcome, Error> {
        let old = past.checked.as_deref().ok_or(Error::Fault)?;
        // It has more records by now, so all of it is tested.
        if chunk.span != old.span {
            return Ok(Outcome::Left);
        }
        let mut differ = self.history.since(past.at, chunk, &self.cancel)?;
        let all = Collector::all(old.records);
        differ.keep_only(&all);
        if let Some((left, is_much)) = limit {
            let Some(rest) = left.checked_sub(differ.count()) else {
                *is_much = true;
                return Ok(Outcome::Left);
            };
            *left = rest;
        }
        let goes_on = past.since == past.at;
        if differ.count() == 0 && (goes_on || !old.has_kept()) {
            return Ok(Outcome::Same);
        }
        let mut board = Board::of(old);
        // Without any, no old text is asked again.
        let has_kinds = !old.kinds.is_empty();
        // Of these it is not known yet whether they matched.
        let mut asked = Collector::default();
        if !goes_on {
            board.once = Collector::default();
            asked = self.history.since(past.since, chunk, &self.cancel)?;
            asked.keep_only(&all);
        }
        let mut scratch = Scratch::default();
        // Those that count now and did not before, or the other way round.
        let mut turned = Vec::new();
        let mut one = |record: &Record, position: u32, given: Given<'_>| {
            if goes_on && board.has_matched(position) {
                board.once.add(position);
            }
            let was_broken = board.asks_if_broken(position)
                && self.was_broken(past.at, record, given, how, &mut scratch)?;
            let did_count = board.counts(position);
            board.take_out(position, record.start, was_broken);
            if has_kinds {
                // Only its text tells which of the kinds are those of this record.
                let laid = self.history.laid(past.at).ok_or(Error::Fault)?;
                self.look(&**laid, record, given, how, &mut scratch)?;
                board.kinds.take_out(&scratch.notes)?;
            }
            let seen = self.look(&*self.laid, record, given, how, &mut scratch)?;
            board.put(position, record.start, seen);
            if board.counts(position) != did_count {
                turned.push((position, did_count));
            }
            board.kinds.add(&scratch.notes);
            if asked.has(position)
                && !seen.matches()
                && self.matched_at(past.since, record, given, how, &mut scratch)?
            {
                board.once.add(position);
            }
            Ok(())
        };
        let records = self.each(chunk, &differ, how, &mut one)?;
        if records.is_some_and(|records| records != old.records) {
            return Err(Error::Changed);
        }
        // Long ones come behind the others.
        turned.sort_unstable();
        let places: Vec<u32> = turned.iter().map(|&(position, _)| position).collect();
        let sizes = self.sizes_at(chunk, &places, old.records)?;
        for ((_, did_count), size) in turned.into_iter().zip(sizes) {
            if did_count {
                board.matched_bytes -= size;
            } else {
                board.matched_bytes += size;
            }
        }
        Ok(Outcome::Checked(Box::new(Checked {
            open_end: old.open_end,
            is_answered: old.is_answered,
            ..board.finish(old.span, old.records)
        })))
    }

    /// The bytes of the file from the start of each of these records to that of the next one in
    /// the chunk; of the last one, to the end of its text. `places` go up. All are picked at
    /// once: one question for each would make a bulk change slow.
    fn sizes_at(&self, chunk: &Chunk, places: &[u32], records: u32) -> Result<Vec<u64>, Error> {
        if places.is_empty() {
            return Ok(Vec::new());
        }
        let both = places.iter().flat_map(|&place| [place, place + 1]);
        let mut wanted: Vec<u32> = both.filter(|&place| place < records).collect();
        wanted.dedup();
        let found = self.container.pick(chunk, &wanted, &self.cancel)?;
        if found.len() != wanted.len() {
            return Err(Error::Changed);
        }
        let mut found = wanted.into_iter().zip(&found).peekable();
        let mut sizes = Vec::with_capacity(places.len());
        for &place in places {
            while found.next_if(|&(at, _)| at < place).is_some() {}
            let (_, record) = found.next().ok_or(Error::Fault)?;
            let end = match found.peek() {
                Some((next, record)) if *next == place + 1 => record.start,
                _ => record.text_end.ok_or(Error::Changed)?,
            };
            sizes.push(end.saturating_sub(record.start));
        }
        Ok(sizes)
    }

    /// Shows some records of a chunk. The number of its records, when it was walked.
    fn each(
        &self,
        chunk: &Chunk,
        wanted: &Collector,
        how: Walk<'_>,
        one: &mut dyn FnMut(&Record, u32, Given<'_>) -> Result<(), Error>,
    ) -> Result<Option<u32>, Error> {
        if wanted.count() <= PICKED_MAX {
            let positions: Vec<u32> = wanted.places().collect();
            let records = self.container.pick(chunk, &positions, &self.cancel)?;
            if records.len() != positions.len() {
                return Err(Error::Changed);
            }
            for (record, position) in records.iter().zip(positions) {
                one(record, position, Given::Picked)?;
            }
            return Ok(None);
        }
        let mut later = Vec::new();
        let records = self.container.walk(chunk, how, &mut |walked| {
            if self.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if !wanted.has(walked.position) {
                return Ok(());
            }
            if is_for_later(&walked.record) {
                later.push((walked.record, walked.position));
                return Ok(());
            }
            let given = Given::Shown {
                key: walked.key.as_deref(),
                text: walked.text,
            };
            one(&walked.record, walked.position, given)
        })?;
        for (record, position) in later {
            one(&record, position, Given::Picked)?;
        }
        Ok(Some(records))
    }

    /// Finds out about all records of a chunk.
    fn whole(&self, chunk: &Chunk, past: &Past, how: Walk<'_>) -> Result<Checked, Error> {
        // Asked before: when the file grows during the walk, this is at most the
        // end that the walk sees, and the chunk is tested once too often.
        let end = self.container.extent().span.end;
        let mut board = Board::new(self.cell);
        let mut apart = Apart::default();
        if let Some(marks) = self.laid.marks(chunk, &self.cancel)? {
            apart.touched = Collector::of_words(&marks.touched);
        }
        self.look_back(chunk, past, &mut board, &mut apart)?;
        if let Some(answered) = self.test.whole_chunk(&*self.container, chunk, how)? {
            return self.take_over(chunk, past, &answered, (board, apart), how, end);
        }
        let mut last_end = None;
        // Most chunks have none, and this is asked for each record.
        let has_apart = apart.touched.count() > 0 || apart.differ.count() > 0;
        let mut scratch = Scratch::default();
        let mut later = Vec::new();
        // The end of a record is known when the next one comes.
        let mut before = Before::No;
        // Of those that are looked at after the walk.
        let mut later_sizes = Vec::new();
        let records = self.container.walk(chunk, how, &mut |walked| {
            let start = walked.record.start;
            before.end_at(start, &mut board, &mut later_sizes);
            last_end = walked.record.text_end;
            if has_apart && apart.has(walked.position) {
                if self.cancel.is_cancelled() {
                    return Err(Error::Cancelled);
                }
                if is_for_later(&walked.record) {
                    before = Before::Later(start);
                    later.push((walked.record, walked.position));
                    return Ok(());
                }
                let given = Given::Shown {
                    key: walked.key.as_deref(),
                    text: walked.text,
                };
                let record = (&walked.record, walked.position, given);
                self.look_apart(record, past, &apart, &mut board, how, &mut scratch)?;
                if board.counts(walked.position) {
                    before = Before::Counts(start);
                }
                return Ok(());
            }
            if self.is_passed_over(walked.text)? {
                return Ok(());
            }
            let candidate = candidate(&walked.record, walked.key.as_deref(), walked.text);
            let said = self.ask(&candidate, &mut scratch.notes)?;
            board.add(walked.position, start, said);
            if matches!(said, Said::Match { .. }) {
                before = Before::Counts(start);
            }
            board.kinds.add(&scratch.notes);
            Ok(())
        })?;
        // Each of the later ones gets a size, or it would not be looked at.
        before.end_at(last_end.unwrap_or(0), &mut board, &mut later_sizes);
        for ((record, position), size) in later.into_iter().zip(later_sizes) {
            let record = (&record, position, Given::Picked);
            self.look_apart(record, past, &apart, &mut board, how, &mut scratch)?;
            if board.counts(position) {
                board.matched_bytes += size;
            }
        }
        let is_open_ended = last_end.is_some_and(|last| last >= end);
        Ok(Checked {
            open_end: is_open_ended.then_some(end),
            ..board.finish(chunk.span, records)
        })
    }

    /// What is known of the records that stay listed although they do not match any more,
    /// and those of which that must be found out.
    fn look_back(
        &self,
        chunk: &Chunk,
        past: &Past,
        board: &mut Board,
        apart: &mut Apart,
    ) -> Result<(), Error> {
        apart.differ = self.history.since(past.since, chunk, &self.cancel)?;
        let Some(old) = past.checked.as_deref().filter(|_| past.since == past.at) else {
            return Ok(());
        };
        if !old.has_kept() && apart.differ.count() == 0 {
            return Ok(());
        }
        // The file has grown since the chunk was counted. Positions stay.
        let known = Board::of(old);
        for position in apart.differ.places() {
            if known.has_matched(position) {
                board.once.add(position);
            }
        }
        board.once.join(&known.once);
        apart.differ.leave_out(&Collector::all(old.records));
        Ok(())
    }

    /// Tests a record that has pending changes or may have been another one before. When it
    /// does not match, it is tested as it was at the moment from which on records are kept.
    fn look_apart(
        &self,
        (record, position, given): (&Record, u32, Given<'_>),
        past: &Past,
        apart: &Apart,
        board: &mut Board,
        how: Walk<'_>,
        scratch: &mut Scratch,
    ) -> Result<(), Error> {
        let seen = if apart.touched.has(position) {
            self.look(&*self.laid, record, given, how, scratch)?
        } else {
            self.look_at_file(record, given, how, scratch)?
        };
        board.put(position, record.start, seen);
        board.kinds.add(&scratch.notes);
        if !seen.matches()
            && apart.differ.has(position)
            && self.matched_at(past.since, record, given, how, scratch)?
        {
            board.once.add(position);
        }
        Ok(())
    }

    /// Whether a record matched at an earlier moment.
    fn matched_at(
        &self,
        moment: u32,
        record: &Record,
        given: Given<'_>,
        how: Walk<'_>,
        scratch: &mut Scratch,
    ) -> Result<bool, Error> {
        // Without an entry it is the moment of the pass, and nothing differs then.
        let Some(laid) = self.history.laid(moment) else {
            return Err(Error::Fault);
        };
        Ok(self.look(&**laid, record, given, how, scratch)?.matches())
    }

    /// Whether the text that was counted is no valid JSON.
    fn was_broken(
        &self,
        moment: u32,
        record: &Record,
        given: Given<'_>,
        how: Walk<'_>,
        scratch: &mut Scratch,
    ) -> Result<bool, Error> {
        let laid = self.history.laid(moment).ok_or(Error::Fault)?;
        let text = &mut scratch.text;
        self.read(&**laid, record, given, how, text, |candidate, _| {
            // One that was not read does not count as broken.
            let Some(text) = candidate.text else {
                return Ok(false);
            };
            let valid = validate_within(text, Some(&self.cancel));
            Ok(valid.ok_or(Error::Cancelled)?.is_err())
        })
    }

    /// Tests a record as it looks with some pending changes. What it notes is in `scratch`
    /// afterwards.
    fn look(
        &self,
        laid: &dyn Laid,
        record: &Record,
        given: Given<'_>,
        how: Walk<'_>,
        scratch: &mut Scratch,
    ) -> Result<Seen, Error> {
        let Scratch { text, notes } = scratch;
        self.read(laid, record, given, how, text, |candidate, mark| {
            let is_deleted = mark == Some(Mark::Deleted);
            // A text that a change has brought is never passed over.
            let said = if mark.is_none() && self.is_passed_over(candidate.text)? {
                notes.clear();
                Said::No
            } else {
                self.ask(candidate, notes)?
            };
            if is_deleted {
                // It is on the screen when it matches, and it does not count.
                notes.clear();
            }
            Ok(Seen { said, is_deleted })
        })
    }

    /// The same for one without changes.
    fn look_at_file(
        &self,
        record: &Record,
        given: Given<'_>,
        how: Walk<'_>,
        scratch: &mut Scratch,
    ) -> Result<Seen, Error> {
        self.look(&crate::overlay::Untouched, record, given, how, scratch)
    }

    /// Reads a record as it looks with some pending changes, and hands it on with its mark.
    fn read<T>(
        &self,
        laid: &dyn Laid,
        record: &Record,
        given: Given<'_>,
        how: Walk<'_>,
        buffer: &mut Vec<u8>,
        then: impl FnOnce(&Candidate<'_>, Option<Mark>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let (now, has_text) = match laid.now(record, Look::Whole, &self.cancel) {
            // It holds too many changes, so it is like one that is too large.
            Err(Error::TooLarge { .. }) => {
                (laid.now(record, Look::Beginning, &self.cancel)?, false)
            }
            now => (now?, true),
        };
        let bytes = self.container.bytes();
        let span = record.text().ok_or(Error::Changed)?;
        // Where the text is, and where it starts there.
        let (source, start, size): (&dyn ReadAt, u64, u64) = match &now {
            Some(now) => (&now.text, 0, now.text.size()),
            None => (&*bytes, span.start, span.len()),
        };
        let mark = now.as_ref().map(|now| now.mark);
        if mark.is_none()
            && let Given::Shown { key, text } = given
        {
            return then(&candidate(record, key, text), None);
        }
        let new_key = now.as_ref().and_then(|now| now.key.as_deref());
        let name = match given {
            Given::Picked if new_key.is_none() => record.key,
            _ => None,
        };
        // As in a walk: a member with such a name is not read.
        let is_named = name.is_none_or(|name| name.len() <= TESTED_ALONE_ABOVE_BYTES);
        let name = name.filter(|_| is_named);
        let has_text = has_text && is_named && size <= TESTED_RECORD_MAX_BYTES;
        let needed = name.map_or(0, Span::len) + if has_text { size } else { 0 };
        let is_own = mark.is_none() || needed <= OWN_MEMORY_BYTES;
        let mut held = how.hold_for(if is_own {
            needed
        } else {
            needed.max(LONG_RECORD_ABOVE_BYTES + 1)
        })?;
        let mut name_text = Vec::new();
        if let Some(name) = name {
            read_record(&*bytes, name, &mut name_text, &self.cancel)?;
        }
        let name = name.map(|_| decode_string(&name_text));
        let key = match given {
            Given::Shown { key, .. } => new_key.or(key),
            Given::Picked => new_key.or(name.as_deref()),
        };
        let text = if has_text {
            let text = held.memory(buffer, Span::new(0, size).range().len());
            read_into(source, start, text, &self.cancel)?;
            Some(&*text)
        } else {
            None
        };
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let candidate = Candidate {
            text,
            bytes: size,
            number: record.number.exact(),
            key,
        };
        then(&candidate, mark)
    }

    /// Whether a record need not be tested, because its text shows that it does not
    /// match. In many passes this is all that is done for most records, so it stands
    /// apart from [`ask`](Self::ask).
    #[inline(always)]
    fn is_passed_over(&self, text: Option<&[u8]>) -> Result<bool, Error> {
        // Also here, because a test can be slow and ignore the signal, and one read
        // can hold very many records.
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(text.is_some_and(|text| self.test.cannot_match(text)))
    }

    /// Tests one record that is not passed over. All go through here: those of a chunk,
    /// those with changes, and those that are not in the file. Inlined, because a call for
    /// each record costs a pass with many matches about 3 in 100.
    ///
    /// `notes` are those of this record afterwards, whatever was in them.
    #[inline(always)]
    pub(super) fn ask(&self, candidate: &Candidate<'_>, notes: &mut Notes) -> Result<Said, Error> {
        notes.clear();
        let verdict = self.test.test_noting(candidate, &self.cancel, notes)?;
        if notes.says_untested() {
            notes.clear();
            return Ok(Said::TooLarge);
        }
        Ok(match (verdict.truth, candidate.text) {
            (Truth::True, text) => {
                let is_valid = match (verdict.valid, text) {
                    (Some(valid), _) => valid,
                    (None, Some(text)) => validate_within(text, Some(&self.cancel))
                        .ok_or(Error::Cancelled)?
                        .is_ok(),
                    // It was not read, so nobody knows.
                    (None, None) => true,
                };
                Said::Match {
                    is_broken: !is_valid,
                    is_large: candidate.bytes > TESTED_RECORD_MAX_BYTES,
                }
            }
            (Truth::Unknown, None) => Said::TooLarge,
            _ => Said::No,
        })
    }

    /// Takes what the test knows of the whole chunk, and tests the records about
    /// which it cannot say, and those with changes. `end` is where the container ended
    /// before it was asked.
    fn take_over(
        &self,
        chunk: &Chunk,
        past: &Past,
        answered: &Answered,
        (mut board, mut apart): (Board, Apart),
        how: Walk<'_>,
        end: u64,
    ) -> Result<Checked, Error> {
        // A test can ignore the signal and answer all the same.
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        if !answered.is_sound(chunk.span) {
            return Err(Error::Fault);
        }
        // The file can have grown between the two questions.
        let all = Collector::all(answered.records);
        apart.touched.keep_only(&all);
        apart.differ.keep_only(&all);
        let mut read = Collector::of_words(&answered.open);
        read.join(&apart.touched);
        read.join(&apart.differ);
        let mut matches = Collector::of_words(&answered.matches);
        matches.leave_out(&read);
        let mut known = matches.places().peekable();
        let add = |board: &mut Board, position: u32| {
            let start = answered.starts[in_memory(position)];
            board.add_match(position, start, !has_bit(&answered.valid, position));
        };
        let mut scratch = Scratch::default();
        self.test_open(
            chunk,
            answered,
            (&read, &apart),
            how,
            &mut |record, position, given| {
                // In the order of the file, as far as they come so.
                while let Some(position) = known.next_if(|&known| known < position) {
                    add(&mut board, position);
                }
                let record = (record, position, given);
                self.look_apart(record, past, &apart, &mut board, how, &mut scratch)
            },
        )?;
        for position in known {
            add(&mut board, position);
        }
        // An index knows where records start, and not where the last one ends.
        let mut unknown = Vec::new();
        let mut bytes = 0;
        for position in board.counted() {
            let place = in_memory(position);
            match (answered.starts.get(place), answered.starts.get(place + 1)) {
                (Some(start), Some(next)) => bytes += next - start,
                _ => unknown.push(position),
            }
        }
        let unknown = self.sizes_at(chunk, &unknown, answered.records)?;
        board.matched_bytes = bytes + unknown.iter().sum::<u64>();
        Ok(Checked {
            open_end: answered.is_open_ended.then_some(end),
            is_answered: true,
            ..board.finish(chunk.span, answered.records)
        })
    }

    /// Shows the records that must be read. `each` gets each one with its position.
    fn test_open(
        &self,
        chunk: &Chunk,
        answered: &Answered,
        (read, apart): (&Collector, &Apart),
        how: Walk<'_>,
        each: &mut dyn FnMut(&Record, u32, Given<'_>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let count = read.count();
        if count == 0 {
            return Ok(());
        }
        // The name of a member lies outside of its text, so an object is walked.
        let positions: Vec<u32> =
            if count <= PICKED_MAX && self.container.kind() == ContainerKind::List {
                read.places().collect()
            } else {
                Vec::new()
            };
        let picked = if positions.is_empty() {
            None
        } else {
            match self.container.pick(chunk, &positions, &self.cancel) {
                Ok(records) if records.len() == positions.len() => Some(records),
                // Either the file was changed, or the answer names a record that is
                // not there. A walk tells the two apart.
                Ok(_) | Err(Error::Changed) => None,
                Err(error) => return Err(error),
            }
        };
        if let Some(records) = picked {
            for (position, record) in positions.into_iter().zip(records) {
                answered.check_start(position, record.start)?;
                each(&record, position, Given::Picked)?;
            }
            return Ok(());
        }
        let mut later = Vec::new();
        let records = self.container.walk(chunk, how, &mut |walked| {
            if !read.has(walked.position) {
                return Ok(());
            }
            answered.check_start(walked.position, walked.record.start)?;
            if apart.has(walked.position) && is_for_later(&walked.record) {
                later.push((walked.record, walked.position));
                return Ok(());
            }
            let given = Given::Shown {
                key: walked.key.as_deref(),
                text: walked.text,
            };
            each(&walked.record, walked.position, given)
        })?;
        if records != answered.records {
            // The answer is about other records.
            return Err(Error::Fault);
        }
        for (record, position) in later {
            each(&record, position, Given::Picked)?;
        }
        Ok(())
    }
}

fn is_for_later(record: &Record) -> bool {
    record
        .text_end
        .is_none_or(|end| end - record.start > LATER_ABOVE_BYTES)
}

/// A record as it is in the file.
#[inline(always)]
fn candidate<'a>(record: &Record, key: Option<&'a str>, text: Option<&'a [u8]>) -> Candidate<'a> {
    Candidate {
        text,
        bytes: record.text().map_or(0, Span::len),
        number: record.number.exact(),
        key,
    }
}

/// Fills `buffer` with the text of a record, and with nothing else.
pub(crate) fn read_record(
    bytes: &dyn ReadAt,
    span: Span,
    buffer: &mut Vec<u8>,
    cancel: &Cancel,
) -> Result<(), Error> {
    buffer.resize(span.range().len(), 0);
    read_into(bytes, span.start, buffer, cancel)
}

/// Fills `buffer` with the bytes from `at` on.
pub(crate) fn read_into(
    bytes: &dyn ReadAt,
    mut at: u64,
    buffer: &mut [u8],
    cancel: &Cancel,
) -> Result<(), Error> {
    for piece in buffer.chunks_mut(PIECE_BYTES) {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        if bytes.read_at(at, piece)? < piece.len() {
            return Err(Error::Changed);
        }
        at += piece.len() as u64;
    }
    Ok(())
}

impl Answered {
    /// Whether this can be about the records of a chunk with this span.
    pub(crate) fn is_sound(&self, span: Span) -> bool {
        let words = in_memory(self.records.div_ceil(64));
        let used = self.records % 64;
        let behind = if used == 0 { 0 } else { u64::MAX << used };
        let is_set = |bits: &Vec<u64>| {
            bits.len() == words && bits.last().is_none_or(|last| last & behind == 0)
        };
        let has_starts = self.starts.len() == in_memory(self.records);
        let has_matches = self.matches.iter().any(|&word| word != 0);
        [&self.matches, &self.open, &self.valid]
            .into_iter()
            .all(is_set)
            && self
                .matches
                .iter()
                .zip(&self.open)
                .all(|(matches, open)| matches & open == 0)
            && (has_starts || (self.starts.is_empty() && !has_matches))
            && self.starts.is_sorted_by(|one, next| one < next)
            && self.starts.iter().all(|&start| span.contains(start))
    }

    /// A record that was read starts at `start`. When the answer says something else,
    /// it is about other records.
    pub(crate) fn check_start(&self, position: u32, start: u64) -> Result<(), Error> {
        match self.starts.get(in_memory(position)) {
            Some(&said) if said != start => Err(Error::Fault),
            _ => Ok(()),
        }
    }
}

/// The positions of the bits that are set.
pub(crate) fn ones(words: &[u64]) -> impl Iterator<Item = u32> {
    words.iter().zip(0_u32..).flat_map(|(&word, at)| {
        let next = |&left: &u64| Some(left & left.wrapping_sub(1));
        std::iter::successors(Some(word), next)
            .take_while(|&left| left != 0)
            .map(move |left| 64 * at + left.trailing_zeros())
    })
}

pub(crate) fn has_bit(words: &[u64], position: u32) -> bool {
    let word = words.get(in_memory(position / 64));
    word.is_some_and(|word| word & (1 << (position % 64)) != 0)
}

fn in_memory(count: u32) -> usize {
    usize::try_from(count).expect("a processor of 32 bits or more")
}
