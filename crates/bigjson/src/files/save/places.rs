//! Where the bytes of the old file are in the new one.
//!
//! The changes are noted on their way to the writer. So a place can be asked for that nobody
//! knew when the save began: the tabs go on scrolling while it writes.

use std::sync::Mutex;

use bigjson_core::cancel::Cancel;
use bigjson_core::error::Error;
use bigjson_core::overlay::{Edit, Edits};
use bigjson_core::record::RecordId;
use bigjson_core::span::Span;

use super::super::lock;

/// What the notes may take. A change of a few bytes takes 4 or 5, so this holds more than ten
/// million of them. Behind the last one that has room no place is known.
const NOTES_MAX_BYTES: usize = 64 * 1024 * 1024;

/// After so many changes there is a point from which to go on reading.
const POINT_EVERY: usize = 1_024;

/// The changes of a file on their way to the writer.
pub(super) struct Noted<'a> {
    pub edits: Box<dyn Edits + 'a>,
    pub places: &'a Mutex<Places>,
}

impl Edits for Noted<'_> {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Edit>, Error> {
        let next = self.edits.next(cancel)?;
        if let Some(edit) = &next {
            lock(self.places).note(edit);
        }
        Ok(next)
    }
}

/// See [the module](self).
pub(super) struct Places {
    /// Three numbers for each change: the old bytes since the one before it, how many go, and
    /// how many come. The last bit of the third one says that records went or came.
    notes: Vec<u8>,
    points: Vec<Point>,
    count: usize,
    end: Point,
    most_bytes: usize,
    /// Behind this nothing is known.
    known_until: Option<u64>,
    /// Where each new record is, in the order of the file.
    records: Vec<(RecordId, u64)>,
}

/// A place behind a change.
#[derive(Clone, Copy, Debug, Default)]
struct Point {
    /// In [`Places::notes`].
    at: usize,
    old: u64,
    new: u64,
}

/// What a change made of a part of the old file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Change {
    pub old: Span,
    pub new: Span,
    /// Records went, or came before what starts there. Otherwise it is a new text for a value
    /// or a name, or something behind an empty line.
    of_records: bool,
}

/// What has become of a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fate {
    /// It starts there.
    At(u64),
    /// It went with this change.
    Gone(Change),
    /// Nobody knows.
    Unknown,
}

impl Default for Places {
    fn default() -> Self {
        Self {
            notes: Vec::new(),
            points: vec![Point::default()],
            count: 0,
            end: Point::default(),
            most_bytes: NOTES_MAX_BYTES,
            known_until: None,
            records: Vec::new(),
        }
    }
}

impl Places {
    /// The next change. They come in the order of the file.
    fn note(&mut self, edit: &Edit) {
        let Edit {
            splice, records, ..
        } = edit;
        let old = splice.span;
        let skipped = old.start - self.end.old;
        let new = self.end.new + skipped;
        let ids = records.iter().map(|(id, offset)| (*id, new + offset));
        self.records.extend(ids);
        if self.known_until.is_some() {
            // The new places go on: those of new records are right.
            self.pass(old, new, splice.text.len() as u64);
            return;
        }
        if self.notes.len() >= self.most_bytes {
            self.known_until = Some(self.end.old);
            self.pass(old, new, splice.text.len() as u64);
            return;
        }
        // A value is never replaced by nothing. A new record that goes behind an empty line
        // brings a line end first, and leaves that line where it is, as a new text for it does.
        let is_behind = old.is_empty() && records.first().is_some_and(|(_, offset)| *offset > 0);
        let of_records = !is_behind && (!records.is_empty() || splice.text.is_empty());
        let size = splice.text.len() as u64;
        for number in [skipped, old.len(), size << 1 | u64::from(of_records)] {
            write_number(&mut self.notes, number);
        }
        self.pass(old, new, size);
        self.count += 1;
        if self.count.is_multiple_of(POINT_EVERY) {
            self.points.push(self.end);
        }
    }

    fn pass(&mut self, old: Span, new: u64, size: u64) {
        self.end = Point {
            at: self.notes.len(),
            old: old.end,
            new: new + size,
        };
    }

    /// What has become of the record that started there.
    pub fn of(&self, start: u64) -> Fate {
        if self.known_until.is_some_and(|until| start >= until) {
            return Fate::Unknown;
        }
        let point = self.points.partition_point(|point| point.old <= start);
        // The first one is the start of the file.
        let mut now = self.points[point.saturating_sub(1)];
        while let Some(change) = self.next(&mut now) {
            if change.old.start > start {
                let skipped = change.old.start - start;
                return Fate::At(change.new.start - skipped);
            }
            // An empty line is a record without a byte: only a new one before it moves it.
            if change.old.is_empty() && change.old.start == start && !change.of_records {
                return Fate::At(change.new.start);
            }
            if start < change.old.end {
                return if change.of_records || change.old.start != start {
                    Fate::Gone(change)
                } else {
                    Fate::At(change.new.start)
                };
            }
        }
        Fate::At(now.new + (start - now.old))
    }

    /// The change behind a point, which moves on.
    fn next(&self, now: &mut Point) -> Option<Change> {
        let mut rest = self.notes.get(now.at..).filter(|rest| !rest.is_empty())?;
        let [skipped, gone, come] = [(); 3].map(|()| read_number(&mut rest));
        let old = Span::new(now.old + skipped, now.old + skipped + gone);
        let start = now.new + skipped;
        let new = Span::new(start, start + (come >> 1));
        *now = Point {
            at: self.notes.len() - rest.len(),
            old: old.end,
            new: new.end,
        };
        Some(Change {
            old,
            new,
            of_records: come & 1 == 1,
        })
    }

    /// The new records that came with a change, in their order.
    pub fn records_of(&self, change: &Change) -> &[(RecordId, u64)] {
        let from = |place: u64| self.records.partition_point(|(_, at)| *at < place);
        &self.records[from(change.new.start)..from(change.new.end)]
    }

    /// Where the last new record is that starts before a place in the new file, when it was put
    /// behind this record of the old one, or at the start of a list.
    pub fn record_before(&self, place: u64, behind: Option<u64>) -> Option<u64> {
        let until = self.records.partition_point(|(_, at)| *at < place);
        let (id, at) = self.records[..until].last()?;
        let is_there = matches!(id, RecordId::Inserted { after, .. } if *after == behind);
        is_there.then_some(*at)
    }

    /// All new records.
    pub fn records(&self) -> &[(RecordId, u64)] {
        &self.records
    }
}

/// Seven bits in each byte. The last one has no high bit.
fn write_number(bytes: &mut Vec<u8>, mut number: u64) {
    while number > 0x7f {
        bytes.push(number.to_le_bytes()[0] | 0x80);
        number >>= 7;
    }
    bytes.push(number.to_le_bytes()[0]);
}

fn read_number(bytes: &mut &[u8]) -> u64 {
    let mut number = 0;
    let mut shift = 0;
    while let Some((byte, rest)) = bytes.split_first() {
        *bytes = rest;
        number |= u64::from(byte & 0x7f) << shift;
        shift += 7;
        if byte & 0x80 == 0 {
            break;
        }
    }
    number
}

#[cfg(test)]
mod tests {
    use bigjson_core::overlay::Splice;

    use super::*;

    fn edit(old: (u64, u64), text: &[u8], records: &[(u64, u64)]) -> Edit {
        Edit {
            splice: Splice {
                span: Span::new(old.0, old.1),
                text: text.into(),
            },
            seen: None,
            records: records
                .iter()
                .map(|&(sequence, at)| (id(sequence), at))
                .collect(),
        }
    }

    fn id(sequence: u64) -> RecordId {
        RecordId::Inserted {
            after: Some(4),
            sequence,
        }
    }

    #[test]
    fn numbers_are_read_as_they_were_written() {
        let numbers = [0, 1, 127, 128, 300, 1 << 35, u64::MAX];
        let mut bytes = Vec::new();
        numbers
            .iter()
            .for_each(|number| write_number(&mut bytes, *number));
        let mut rest = &bytes[..];
        assert_eq!(numbers.map(|_| read_number(&mut rest)), numbers);
        assert!(rest.is_empty());
    }

    #[test]
    fn each_kind_of_change_moves_records() {
        let mut places = Places::default();
        // A value inside of the record at 0; a new record before the one at 10; the whole
        // record at 20; the one at 30, with a new one in its place.
        places.note(&edit((2, 4), b"123", &[]));
        places.note(&edit((10, 10), b"new\n", &[(1, 0)]));
        places.note(&edit((20, 25), b"0", &[]));
        places.note(&edit((30, 40), b"ab\n", &[(2, 1)]));
        assert_eq!(places.of(0), Fate::At(0));
        assert_eq!(places.of(3), Fate::Gone(places.nth(0)));
        assert_eq!(places.of(4), Fate::At(5));
        assert_eq!(places.of(9), Fate::At(10));
        assert_eq!(places.of(10), Fate::At(15));
        assert_eq!(places.of(20), Fate::At(25));
        assert_eq!(places.of(26), Fate::At(27));
        let gone = places.nth(3);
        assert_eq!(places.of(30), Fate::Gone(gone));
        assert_eq!(places.of(40), Fate::At(34));
        assert_eq!(places.of(1_000), Fate::At(994));
        assert_eq!(places.records(), [(id(1), 11), (id(2), 32)]);
        assert_eq!(places.records_of(&gone), [(id(2), 32)]);
    }

    /// The first line of a file is empty: one comes before it, it gets a text, and one comes
    /// behind it.
    #[test]
    fn an_empty_line_stays_before_what_is_put_behind_it() {
        let changes = [
            edit((0, 0), b"11\n", &[(1, 0)]),
            edit((0, 0), b"5", &[]),
            edit((0, 0), b"\n6", &[(2, 1)]),
        ];
        // Each of them can be missing.
        for which in 0..8 {
            let mut places = Places::default();
            let mut size = 0;
            for (at, edit) in changes.iter().enumerate() {
                if which >> at & 1 == 1 {
                    places.note(edit);
                    size += edit.splice.text.len() as u64;
                }
            }
            let moved = if which & 1 == 1 { 3 } else { 0 };
            assert_eq!(places.of(0), Fate::At(moved), "{which}");
            assert_eq!(places.of(1), Fate::At(1 + size), "{which}");
        }
    }

    /// Against the sum over all changes before, on both sides of each point.
    #[test]
    fn a_place_is_found_from_the_nearest_point() {
        let mut places = Places::default();
        let count = 5 * POINT_EVERY as u64 + 7;
        for at in 0..count {
            let size = usize::try_from(at % 5).expect("it is small");
            places.note(&edit((at * 10 + 3, at * 10 + 5), &b"12345"[..=size], &[]));
        }
        assert_eq!(places.points.len(), 6);
        let mut moved = 0;
        for at in 0..count {
            assert_eq!(places.of(at * 10), Fate::At(at * 10 + moved - 2 * at));
            assert_eq!(
                places.of(at * 10 + 3),
                Fate::At(at * 10 + 3 + moved - 2 * at)
            );
            moved += at % 5 + 1;
        }
    }

    #[test]
    fn notes_have_a_limit() {
        let mut places = Places {
            most_bytes: 6,
            ..Places::default()
        };
        for at in 0..4 {
            places.note(&edit((at * 10 + 9, at * 10 + 9), b"x", &[(at, 0)]));
        }
        assert_eq!(places.notes.len(), 6);
        assert_eq!(places.of(10), Fate::At(11));
        assert_eq!(places.of(18), Fate::At(19));
        assert_eq!(places.of(19), Fate::Unknown);
        assert_eq!(places.of(50), Fate::Unknown);
        // They are few, so all of them are known.
        let places: Vec<u64> = places.records().iter().map(|(_, at)| *at).collect();
        assert_eq!(places, [9, 20, 31, 42]);
    }

    impl Places {
        fn nth(&self, count: usize) -> Change {
            let mut now = Point::default();
            let mut next = || self.next(&mut now).expect("there are as many");
            for _ in 0..count {
                next();
            }
            next()
        }
    }
}
