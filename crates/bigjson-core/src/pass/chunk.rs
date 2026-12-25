//! Tests the records of one chunk.

use std::sync::{Arc, Mutex};

use super::density::Density;
use super::matches::{Collector, Matches};
use super::{Answered, Candidate, RecordTest};
use crate::cancel::Cancel;
use crate::container::{Chunk, Container, Record, Walk};
use crate::error::Error;
use crate::kind::ContainerKind;
use crate::limits::{TESTED_ALONE_ABOVE_BYTES, TESTED_RECORD_MAX_BYTES};
use crate::scan::validate_within;
use crate::source::ReadAt;
use crate::span::Span;
use crate::truth::Truth;

/// A chunk that a thread has to test.
pub(super) struct Job {
    /// The number of its pass.
    pub(super) pass: u64,
    pub(super) chunk: Chunk,
    pub(super) container: Arc<dyn Container>,
    pub(super) test: Arc<dyn RecordTest>,
    pub(super) cancel: Cancel,
    /// The cells of the density.
    pub(super) cell: u64,
}

/// What is kept of a chunk that was tested.
pub(super) struct Checked {
    pub(super) span: Span,
    pub(super) records: u32,
    pub(super) matches: Matches,
    pub(super) matched: u32,
    pub(super) too_large: u32,
    pub(super) broken: u32,
    pub(super) density: Density,
    /// Where the file ended, when the last record ended with it and not with a
    /// line end. When the file grows, that record can go on, although it may start
    /// many chunks before the end.
    pub(super) open_end: Option<u64>,
    /// Whether the test did the chunk as a whole.
    pub(super) is_answered: bool,
}

impl Checked {
    /// The bytes that it takes.
    pub(super) fn bytes(&self) -> u64 {
        size_of::<Self>() as u64 + self.matches.bytes() + self.density.bytes()
    }

    /// The bytes of the chunk, if the test did it as a whole.
    pub(super) fn answered_bytes(&self) -> u64 {
        if self.is_answered { self.span.len() } else { 0 }
    }

    /// Whether the container has other records in this chunk now.
    pub(super) fn is_stale(&self, index: u64, container: &dyn Container) -> bool {
        container.chunk(index).map(|chunk| chunk.span) != Some(self.span)
            || self
                .open_end
                .is_some_and(|end| end != container.extent().span.end)
    }
}

/// Up to so many open records of a chunk are found and read one by one. With more of
/// them the chunk is walked. Measured: up to here a walk is faster only for large
/// items of a list, and beyond it there is little left to win for lines.
pub(crate) const PICKED_MAX: u32 = 64;

/// How much of a record is read before the signal is asked again.
const PIECE_BYTES: usize = 1 << 20;

/// What a test says about one record.
enum Said {
    No,
    /// It matches. `is_broken`: it is not one valid JSON value.
    Match {
        is_broken: bool,
    },
    /// It was too large to be read, and the result is unknown.
    TooLarge,
}

/// What was found in a chunk so far.
struct Findings {
    collector: Collector,
    density: Density,
    too_large: u32,
    broken: u32,
}

impl Findings {
    fn new(cell: u64) -> Self {
        Self {
            collector: Collector::default(),
            density: Density::new(cell),
            too_large: 0,
            broken: 0,
        }
    }

    /// The record at `position` matches. The positions go up.
    #[inline]
    fn add_match(&mut self, position: u32, start: u64, is_broken: bool) {
        self.collector.add(position);
        self.density.add(start);
        self.broken += u32::from(is_broken);
    }
}

impl Job {
    /// Finds out about all records of the chunk.
    pub(super) fn run(&self, alone: &Mutex<()>) -> Result<Checked, Error> {
        // Asked before: when the file grows during the walk, this is at most the
        // end that the walk sees, and the chunk is tested once too often.
        let end = self.container.extent().span.end;
        let how = Walk {
            cancel: &self.cancel,
            alone,
        };
        if let Some(answered) = self.test.whole_chunk(&*self.container, &self.chunk, how)? {
            return self.take_over(&answered, how, end);
        }
        let mut findings = Findings::new(self.cell);
        let mut last_end = None;
        let records = self.container.walk(&self.chunk, how, &mut |walked| {
            last_end = walked.record.text_end;
            if self.is_passed_over(walked.text)? {
                return Ok(());
            }
            match self.ask(&walked.record, walked.key.as_deref(), walked.text)? {
                Said::No => {}
                Said::Match { is_broken } => {
                    findings.add_match(walked.position, walked.record.start, is_broken);
                }
                Said::TooLarge => findings.too_large += 1,
            }
            Ok(())
        })?;
        let is_open_ended = last_end.is_some_and(|last| last >= end);
        Ok(self.checked(records, findings, is_open_ended.then_some(end), false))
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

    /// Tests one record that is not passed over. Inlined, because a call for each
    /// record costs a pass with many matches about 3 in 100.
    #[inline(always)]
    fn ask(&self, record: &Record, key: Option<&str>, text: Option<&[u8]>) -> Result<Said, Error> {
        let candidate = Candidate {
            text,
            bytes: record.text().map_or(0, Span::len),
            number: record.number.exact(),
            key,
        };
        let verdict = self.test.test(&candidate, &self.cancel)?;
        Ok(match (verdict.truth, text) {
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
                }
            }
            (Truth::Unknown, None) => Said::TooLarge,
            _ => Said::No,
        })
    }

    fn checked(
        &self,
        records: u32,
        findings: Findings,
        open_end: Option<u64>,
        is_answered: bool,
    ) -> Checked {
        let Findings {
            collector,
            mut density,
            too_large,
            broken,
        } = findings;
        density.shrink();
        Checked {
            span: self.chunk.span,
            records,
            matched: collector.count(),
            matches: collector.finish(records),
            too_large,
            broken,
            density,
            open_end,
            is_answered,
        }
    }

    /// Takes what the test knows of the whole chunk, and tests the records about
    /// which it cannot say. `end` is where the container ended before it was asked.
    fn take_over(&self, answered: &Answered, how: Walk<'_>, end: u64) -> Result<Checked, Error> {
        // A test can ignore the signal and answer all the same.
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        if !answered.is_sound(self.chunk.span) {
            return Err(Error::Fault);
        }
        let mut findings = Findings::new(self.cell);
        // The open ones that match: position, start, and whether it is broken.
        let mut more: Vec<(u32, u64, bool)> = Vec::new();
        self.test_open(answered, how, &mut |position, start, said| match said {
            Said::No => {}
            Said::Match { is_broken } => more.push((position, start, is_broken)),
            Said::TooLarge => findings.too_large += 1,
        })?;
        let mut more = more.into_iter().peekable();
        for position in ones(&answered.matches) {
            while let Some((at, start, is_broken)) = more.next_if(|open| open.0 < position) {
                findings.add_match(at, start, is_broken);
            }
            let start = answered.starts[in_memory(position)];
            findings.add_match(position, start, !has_bit(&answered.valid, position));
        }
        for (at, start, is_broken) in more {
            findings.add_match(at, start, is_broken);
        }
        let open_end = answered.is_open_ended.then_some(end);
        Ok(self.checked(answered.records, findings, open_end, true))
    }

    /// Reads and tests the open records, in the order of the file. `each` gets the
    /// position of each, where it starts, and what the test says.
    fn test_open(
        &self,
        answered: &Answered,
        how: Walk<'_>,
        each: &mut dyn FnMut(u32, u64, Said),
    ) -> Result<(), Error> {
        let count: u32 = answered.open.iter().map(|word| word.count_ones()).sum();
        if count == 0 {
            return Ok(());
        }
        // The name of a member lies outside of its text, so an object is walked.
        let positions: Vec<u32> =
            if count <= PICKED_MAX && self.container.kind() == ContainerKind::List {
                ones(&answered.open).collect()
            } else {
                Vec::new()
            };
        let picked = if positions.is_empty() {
            None
        } else {
            match self.container.pick(&self.chunk, &positions, &self.cancel) {
                Ok(records) if records.len() == positions.len() => Some(records),
                // Either the file was changed, or the answer names a record that is
                // not there. A walk tells the two apart.
                Ok(_) | Err(Error::Changed) => None,
                Err(error) => return Err(error),
            }
        };
        if let Some(records) = picked {
            let bytes = self.container.bytes();
            let mut buffer = Vec::new();
            for (position, record) in positions.into_iter().zip(records) {
                answered.check_start(position, record.start)?;
                let said = self.read_and_ask(&*bytes, &record, &mut buffer, how)?;
                each(position, record.start, said);
            }
            return Ok(());
        }
        let records = self.container.walk(&self.chunk, how, &mut |walked| {
            if !has_bit(&answered.open, walked.position) {
                return Ok(());
            }
            answered.check_start(walked.position, walked.record.start)?;
            if !self.is_passed_over(walked.text)? {
                let said = self.ask(&walked.record, walked.key.as_deref(), walked.text)?;
                each(walked.position, walked.record.start, said);
            }
            Ok(())
        })?;
        if records == answered.records {
            Ok(())
        } else {
            // The answer is about other records.
            Err(Error::Fault)
        }
    }

    /// Reads one record as a walk does, and tests it.
    fn read_and_ask(
        &self,
        bytes: &dyn ReadAt,
        record: &Record,
        buffer: &mut Vec<u8>,
        how: Walk<'_>,
    ) -> Result<Said, Error> {
        let span = record.text().ok_or(Error::Changed)?;
        if span.len() > TESTED_RECORD_MAX_BYTES {
            if self.is_passed_over(None)? {
                return Ok(Said::No);
            }
            return self.ask(record, None, None);
        }
        let is_large = span.len() > TESTED_ALONE_ABOVE_BYTES;
        let alone = is_large.then(|| how.hold_alone()).transpose()?;
        read_record(bytes, span, buffer, &self.cancel)?;
        let said = if self.is_passed_over(Some(buffer))? {
            Ok(Said::No)
        } else {
            self.ask(record, None, Some(buffer))
        };
        if is_large {
            // The memory goes before others may take as much.
            *buffer = Vec::new();
        }
        drop(alone);
        said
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
    let mut at = span.start;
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
