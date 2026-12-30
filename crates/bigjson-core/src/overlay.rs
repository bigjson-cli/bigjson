//! Pending changes, undo and redo, and frozen sets: a record as it looks now
//! (design spec, section 10).
//!
//! Everything that is pending comes down to [`Splice`]s: new bytes in the place of a part
//! of the file. They count in the bytes of the file on the disk, never overlap, and are
//! made anew from the list of changes whenever that changes. So an edit in a list that was
//! zoomed into and one of the record around it are the same thing, and Save writes the
//! file with its splices.
//!
//! | Module | Does |
//! |---|---|
//! | [`text`] | Edits one JSON text: set, remove, rename, spacing |
//! | [`changes`] | The list of changes of a file, undo and redo, and the [`Overlay`](changes::Overlay) made of it |
//!
//! Readers do not know the list. They ask a [`Laid`], which is about one container.

use std::sync::Arc;

use crate::cancel::Cancel;
use crate::container::{Chunk, Record};
use crate::error::Error;
use crate::path::PathStep;
use crate::record::RecordId;
use crate::source::ReadAt;
use crate::span::Span;

pub mod changes;
pub mod text;

/// New bytes in the place of a part of the file, or of a text. An empty `span` puts them
/// in before the byte at its start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Splice {
    /// The bytes that go.
    pub span: Span,
    /// What stands there instead.
    pub text: Arc<[u8]>,
}

impl Splice {
    /// Whether it changes the value that lies at `value`. An empty one at either end of it
    /// belongs to what is around the value.
    #[must_use]
    pub fn is_in(&self, value: Span) -> bool {
        if self.span.is_empty() {
            value.start < self.span.start && self.span.start < value.end
        } else {
            value.start <= self.span.start && self.span.end <= value.end
        }
    }
}

/// A text as it looks now: a part of the file with its splices. Offsets count from the
/// start of the text as it looks now.
pub struct Current {
    bytes: Arc<dyn ReadAt>,
    span: Span,
    splices: Arc<[Splice]>,
    /// Where each splice starts in the text as it looks now.
    starts: Vec<u64>,
    size: u64,
}

impl Current {
    /// `splices` are those in `span`, in order.
    #[must_use]
    pub fn new(bytes: Arc<dyn ReadAt>, span: Span, splices: Arc<[Splice]>) -> Self {
        let mut starts = Vec::with_capacity(splices.len());
        let (mut size, mut at) = (0, span.start);
        for splice in &*splices {
            size += splice.span.start - at;
            starts.push(size);
            size += splice.text.len() as u64;
            at = splice.span.end;
        }
        size += span.end - at;
        Self {
            bytes,
            span,
            splices,
            starts,
            size,
        }
    }

    /// The splices in it.
    #[must_use]
    pub fn splices(&self) -> &[Splice] {
        &self.splices
    }
}

impl ReadAt for Current {
    fn size(&self) -> u64 {
        self.size
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let mut filled = 0;
        while filled < buffer.len() {
            match self.read_part(offset + filled as u64, &mut buffer[filled..])? {
                0 => break,
                count => filled += count,
            }
        }
        Ok(filled)
    }
}

impl Current {
    /// The bytes from `offset` on, up to the next place where the text goes on elsewhere.
    fn read_part(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        if buffer.is_empty() || offset >= self.size {
            return Ok(0);
        }
        // The last splice that starts at or before the offset. Of several that start at one
        // place only the last can have text there: the others are empty.
        let next = self.starts.partition_point(|start| *start <= offset);
        let (from, at) = match next.checked_sub(1) {
            None => (self.span.start + offset, self.span.start),
            Some(index) => {
                let Splice { span, text } = &self.splices[index];
                let inside = offset - self.starts[index];
                if let Some(rest) = text.get(usize::try_from(inside).unwrap_or(usize::MAX)..)
                    && !rest.is_empty()
                {
                    let count = rest.len().min(buffer.len());
                    buffer[..count].copy_from_slice(&rest[..count]);
                    return Ok(count);
                }
                (span.end + inside - text.len() as u64, span.end)
            }
        };
        debug_assert!(at <= from);
        let end = self
            .splices
            .get(next)
            .map_or(self.span.end, |one| one.span.start);
        let most = usize::try_from(end - from).unwrap_or(usize::MAX);
        let most = most.min(buffer.len());
        self.bytes.read_at(from, &mut buffer[..most])
    }
}

/// What the pending changes have done to a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    /// Something in it is another one.
    Edited,
    /// It is not in the file.
    Inserted,
    /// It is marked deleted.
    Deleted,
}

/// A record that is not in the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inserted {
    /// [`RecordId::Inserted`].
    pub id: RecordId,
    /// The record of the file that it follows. `None`: it stands before all.
    pub after: Option<u64>,
    /// As it looks now.
    pub text: Arc<[u8]>,
}

/// The records of a chunk that are not as in the file. Bit `n % 64` of word `n / 64`
/// belongs to record `n` of the chunk. Bits behind the last word are 0.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    /// These have a [`Mark`].
    pub touched: Vec<u64>,
    /// These are marked deleted. Each is in `touched`, too.
    pub deleted: Vec<u64>,
}

/// How much of a record is looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// All of it.
    Whole,
    /// For a row: of a record above
    /// [`TESTED_RECORD_MAX_BYTES`](crate::limits::TESTED_RECORD_MAX_BYTES), only what
    /// changes its first [`DRAW_CHECK_MAX_BYTES`](crate::limits::DRAW_CHECK_MAX_BYTES).
    /// Its size is then that in the file.
    Beginning,
}

/// A record of the file as it looks now.
pub struct Now {
    /// [`Mark::Edited`] or [`Mark::Deleted`].
    pub mark: Mark,
    /// Its text. For a deleted one: as it was when it was deleted.
    pub text: Current,
    /// The new name of a member that was renamed.
    pub key: Option<String>,
    /// The ways to what was changed, in the record as it looks now. An empty one: the
    /// whole record. At most [`CHANGED_PATHS_MAX`](crate::limits::CHANGED_PATHS_MAX).
    pub changed: Vec<Vec<PathStep>>,
}

/// The pending changes as they lie over one container, at one moment. It never changes.
pub trait Laid: Send + Sync {
    /// Whether nothing of this container is touched.
    fn is_empty(&self) -> bool;

    /// Which records of a chunk are not as in the file. `None`: all are. For lines the
    /// chunk may have grown at its end since the changes were made.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`], [`Error::Changed`], [`Error::Read`]; [`Error::Fault`] when
    /// this is not a chunk of the container.
    fn marks(&self, chunk: &Chunk, cancel: &Cancel) -> Result<Option<Arc<Marks>>, Error>;

    /// A record of the file. `None`: it is as in the file.
    ///
    /// # Errors
    ///
    /// As [`marks`](Self::marks); [`Error::TooLarge`] when it holds more than
    /// [`CURRENT_SPLICES_MAX`](crate::limits::CURRENT_SPLICES_MAX) changes.
    fn now(&self, record: &Record, look: Look, cancel: &Cancel) -> Result<Option<Now>, Error>;

    /// The records that are not in the file, in their order on the screen. Whether they are
    /// there can hang on a bulk change over a record around them, which is read for it once.
    ///
    /// # Errors
    ///
    /// As [`marks`](Self::marks).
    fn inserted(&self, cancel: &Cancel) -> Result<&[Inserted], Error>;

    /// How many records of the file are marked deleted.
    fn deleted(&self) -> u64;

    /// Records of the file in which something was changed on its own, and not only by a bulk
    /// change: in their order, and at most `most` of them. It costs what was changed, however
    /// large the container is. One that is only marked deleted is not among them.
    ///
    /// # Errors
    ///
    /// As [`marks`](Self::marks).
    fn changed_alone(&self, _most: usize, _cancel: &Cancel) -> Result<Vec<Record>, Error> {
        Ok(Vec::new())
    }

    /// The fields that the pending bulk changes of these records make: for each a record that has
    /// nothing else. Which records have it is not looked up, so it may be that none has any more.
    ///
    /// # Errors
    ///
    /// As [`marks`](Self::marks).
    fn made_by_bulks(&self, _cancel: &Cancel) -> Result<Vec<Vec<u8>>, Error> {
        Ok(Vec::new())
    }

    /// Whether [`inserted`](Self::inserted) and [`deleted`](Self::deleted) answer without
    /// reading the file. Reads nothing itself, so it can be asked under a lock.
    fn is_known(&self) -> bool {
        true
    }

    /// Whether the container lies in a record that is marked deleted, or in a value that is
    /// another one now. Nobody can look into it then.
    ///
    /// # Errors
    ///
    /// As [`marks`](Self::marks).
    fn is_gone(&self, _cancel: &Cancel) -> Result<bool, Error> {
        Ok(false)
    }
}

/// The records of a container that are not the same at two moments: touched, let go or
/// changed once more between them. Kept by what lies between the two, so that one edit is
/// one record, however many are touched.
pub trait Differs: Send + Sync {
    /// Those of a chunk, as bits like [`Marks`]. `None`: none of them.
    ///
    /// # Errors
    ///
    /// As [`Laid::marks`].
    fn in_chunk(&self, chunk: &Chunk, cancel: &Cancel) -> Result<Option<Arc<Vec<u64>>>, Error>;
}

/// No pending changes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Untouched;

/// [`Untouched`] for those who share it.
#[must_use]
pub fn untouched() -> Arc<dyn Laid> {
    Arc::new(Untouched)
}

impl Laid for Untouched {
    fn is_empty(&self) -> bool {
        true
    }

    fn marks(&self, _chunk: &Chunk, _cancel: &Cancel) -> Result<Option<Arc<Marks>>, Error> {
        Ok(None)
    }

    fn now(&self, _record: &Record, _look: Look, _cancel: &Cancel) -> Result<Option<Now>, Error> {
        Ok(None)
    }

    fn inserted(&self, _cancel: &Cancel) -> Result<&[Inserted], Error> {
        Ok(&[])
    }

    fn deleted(&self) -> u64 {
        0
    }
}

/// A splice for the writer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// The change.
    pub splice: Splice,
    /// For a change that was made of these bytes earlier: they must still be the same.
    pub seen: Option<Seen>,
    /// The inserted records in its text, with the offset in it at which each will start as
    /// a record of the file.
    pub records: Vec<(RecordId, u64)>,
}

/// A part of the file around a change, and what was in it when the change was made. It is
/// how a save finds that the bytes have moved or changed although size and time say no.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// The changed bytes and some around them, at most
    /// [`SEEN_MAX_BYTES`](crate::limits::SEEN_MAX_BYTES).
    pub span: Span,
    /// Their SHA-256.
    pub hash: [u8; 32],
}

/// All splices of a file from its start to its end, those that take out deleted records and
/// put in new ones included. They do not overlap; several empty ones at one place come in
/// the order in which they are written.
pub trait Edits: Send {
    /// The next one. `None` after the last.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`], [`Error::Changed`], [`Error::Read`].
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Edit>, Error>;
}

/// The matches of a pass at the moment at which a bulk change was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frozen {
    pub(crate) chunks: Arc<[(Chunk, crate::pass::Matches)]>,
    pub(crate) inserted: Vec<RecordId>,
    pub(crate) count: u64,
}

impl Frozen {
    /// How many records are in it.
    #[must_use]
    pub fn count(&self) -> u64 {
        self.count
    }

    /// The bytes that it takes.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        let own = size_of_val(&*self.chunks) + size_of_val(&*self.inserted);
        let matches = self.chunks.iter().map(|(_, matches)| matches.bytes());
        own as u64 + matches.sum::<u64>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One read gives all that there is, over every place where the text goes on elsewhere.
    #[test]
    fn a_read_ends_only_with_the_text() {
        let file = br#"{"a":1,"b":[1,2,3]}"#.to_vec();
        let splice = Splice {
            span: Span::new(14, 15),
            text: b"22".as_slice().into(),
        };
        let size = file.len() as u64;
        let now = Current::new(Arc::new(file), Span::new(0, size), [splice].into());
        let after = br#"{"a":1,"b":[1,22,3]}"#;
        let mut buffer = [0; 32];
        assert_eq!(now.read_at(0, &mut buffer).expect("a read"), after.len());
        assert_eq!(&buffer[..after.len()], after);
        let whole = Span::new(0, now.size());
        assert_eq!(now.read_span(whole).expect("a read"), after);
        assert_eq!(now.read_at(13, &mut buffer[..4]).expect("a read"), 4);
        assert_eq!(&buffer[..4], b",22,");
    }
    use crate::container::Container;
    use crate::jsonl::Lines;
    use crate::record::RecordNumber;

    #[test]
    fn an_empty_splice_at_a_border_is_outside() {
        let value = Span::new(5, 9);
        let is_in = |start, end| {
            let text = Arc::from(&b"1"[..]);
            let span = Span::new(start, end);
            Splice { span, text }.is_in(value)
        };
        let all = [(5, 5), (7, 7), (9, 9), (5, 9), (4, 6), (8, 10)];
        let inside: Vec<_> = all
            .into_iter()
            .filter(|&(from, to)| is_in(from, to))
            .collect();
        assert_eq!(inside, [(7, 7), (5, 9)]);
    }

    #[test]
    fn untouched_says_nothing_is_touched() {
        let cancel = Cancel::new();
        let lines = Lines::new(Arc::new(b"1\n2\n".to_vec()), 0, None);
        lines.index(&cancel).expect("it is indexed");
        let chunk = lines.chunk(0).expect("a chunk");
        let record = Record {
            start: 0,
            number: RecordNumber::Exact(1),
            key: None,
            text_start: 0,
            text_end: Some(1),
        };
        let laid = untouched();
        assert!(laid.is_empty());
        assert_eq!(laid.marks(&chunk, &cancel).expect("it reads nothing"), None);
        for look in [Look::Whole, Look::Beginning] {
            let now = laid.now(&record, look, &cancel);
            assert!(now.expect("it reads nothing").is_none());
        }
        assert_eq!(laid.inserted(&cancel).expect("it reads nothing"), []);
        assert_eq!(laid.deleted(), 0);
    }

    /// Every read of a text with splices is what the text written out has.
    #[test]
    fn a_current_text_reads_as_it_is_written_out() {
        let mut state = 7_u64;
        let mut next = move |below: u64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) % below
        };
        for _ in 0..20_000 {
            let file: Vec<u8> = (0..next(24)).map(|n| b'a' + n as u8).collect();
            let (start, len) = (next(file.len() as u64 + 1), file.len() as u64);
            let end = start + next(len - start + 1);
            let (mut at, mut splices, mut naive) = (start, Vec::new(), Vec::new());
            for n in 0..next(5) {
                let from = at + next(end - at + 1);
                let to = from + next(end - from + 1).min(3);
                let text: Arc<[u8]> = vec![b'0' + n as u8; next(4) as usize].into();
                naive.extend_from_slice(&file[at as usize..from as usize]);
                naive.extend_from_slice(&text);
                splices.push(Splice {
                    span: Span {
                        start: from,
                        end: to,
                    },
                    text,
                });
                at = to;
            }
            naive.extend_from_slice(&file[at as usize..end as usize]);
            let now = Current::new(Arc::new(file), Span { start, end }, splices.into());
            assert_eq!(now.size(), naive.len() as u64);
            for from in 0..=naive.len() {
                let size = 1 + next(6) as usize;
                let (mut got, mut at) = (Vec::new(), from);
                loop {
                    let mut part = vec![0; size];
                    let count = now.read_at(at as u64, &mut part).expect("a read");
                    if count == 0 {
                        break;
                    }
                    got.extend_from_slice(&part[..count]);
                    at += count;
                }
                assert_eq!(got, naive[from..], "from {from}");
            }
        }
    }
}
