//! The chunks of a container in a document, and a walk over one.

use std::sync::Arc;

use crate::cancel::Cancel;
use crate::container::{Record, Walk, Walked, move_to_front};
use crate::doc::marks::{KEEP_WHOLE_ABOVE_BYTES, Marks};
use crate::doc::stream::fill;
use crate::doc::value::Shape;
use crate::error::Error;
use crate::limits::{MIB, TESTED_ALONE_ABOVE_BYTES, TESTED_RECORD_MAX_BYTES};
use crate::record::RecordNumber;
use crate::scan::decode_string;
use crate::scan::machine::{Machine, Step};
use crate::scan::text::is_space;
use crate::source::ReadAt;
use crate::span::Span;

/// A longer name is not read, and its member neither: a pass then knows only the
/// size of the member. Two of them would not fit into the memory of a pass.
const NAME_MAX_BYTES: u64 = TESTED_ALONE_ABOVE_BYTES;

/// How much of a large record is read before the signal is asked again.
const LARGE_PIECE_BYTES: u64 = MIB;

/// Where the chunks of a container begin. A chunk is a run of whole steps of the
/// index with at least `least` bytes.
pub(super) struct Cuts {
    least: u64,
    /// Where the last chunk starts.
    last: u64,
    /// The steps of the index that were looked at.
    steps: usize,
    /// Each chunk but the first one: the index and the start of its first
    /// record.
    borders: Vec<(u64, u64)>,
}

/// What a chunk is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Piece {
    /// The index of its first record.
    pub(super) first: u64,
    /// Where it starts.
    pub(super) start: u64,
    /// The same of the chunk behind it. `None` for the last one.
    pub(super) next: Option<(u64, u64)>,
}

impl Cuts {
    pub(super) fn new(start: u64, least: u64) -> Self {
        Self {
            least,
            last: start,
            steps: 0,
            borders: Vec::new(),
        }
    }

    /// Goes on with the steps that are new in `marks`.
    pub(super) fn grow(&mut self, marks: &Marks) {
        for (index, start) in marks.steps_from(self.steps) {
            self.steps += 1;
            if start - self.last >= self.least {
                self.borders.push((index, start));
                self.last = start;
            }
        }
    }

    /// The chunks that have a chunk behind them.
    pub(super) fn closed(&self) -> usize {
        self.borders.len()
    }

    pub(super) fn piece(&self, chunk: usize, container: u64) -> Piece {
        let (first, start) = match chunk.checked_sub(1) {
            Some(before) => self.borders[before],
            None => (0, container),
        };
        Piece {
            first,
            start,
            next: self.borders.get(chunk).copied(),
        }
    }

    /// The chunk that holds an offset, or the last one if it lies behind.
    pub(super) fn holder_of(&self, offset: u64) -> usize {
        self.borders.partition_point(|&(_, start)| start <= offset)
    }
}

/// A walk over some neighbouring records, all of which the index has read.
pub(super) struct Course {
    pub(super) bytes: Arc<dyn ReadAt>,
    pub(super) shape: Shape,
    /// The index of the first record, and how many there are.
    pub(super) first: u64,
    pub(super) count: u64,
    /// Where the first one starts. For the first one of the container: where the
    /// container starts.
    pub(super) start: u64,
    /// Nothing is read behind this.
    pub(super) limit: u64,
    /// Whether the text ends there, and not only the chunk.
    pub(super) ends: bool,
    /// The large ones among the records.
    pub(super) large: Vec<Record>,
    pub(super) read_bytes: u64,
}

impl Course {
    /// See [`Container::walk`](crate::container::Container::walk).
    pub(super) fn walk(
        &self,
        how: Walk<'_>,
        each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    ) -> Result<u32, Error> {
        let object = self.shape == Shape::Object;
        let is_first = self.first == 0;
        let mut machine = if is_first {
            Machine::lenient(self.start)
        } else {
            Machine::before_child(object, self.start)
        };
        // The text between two records starts here. The opening bracket belongs
        // to none.
        let mut gap = self.start + u64::from(is_first && self.shape != Shape::Single);
        let mut window = Window::new(self, how.cancel);
        let mut large = self.large.iter().peekable();
        let mut position = 0;
        while u64::from(position) < self.count {
            let number = RecordNumber::Exact(self.first + u64::from(position) + 1);
            let end = if let Some(record) = large.next_if(|record| record.number == number) {
                let end = record.text_end.ok_or(Error::Changed)?;
                self.give_large(*record, position, how, each)?;
                machine = Machine::after_child(object, end);
                window.go_to(end);
                end
            } else {
                let mut record = self.next(&mut machine, &mut window, gap)?;
                record.number = number;
                let end = record.text_end.ok_or(Error::Changed)?;
                each(Walked {
                    record,
                    position,
                    key: record.key.map(|key| decode_string(window.text(key))),
                    text: Some(window.text(Span::new(record.text_start, end))),
                })?;
                end
            };
            gap = end;
            position += 1;
        }
        Ok(position)
    }

    /// Reads the next record, which is not a large one. All of it is then in the
    /// window.
    fn next(
        &self,
        machine: &mut Machine,
        window: &mut Window<'_>,
        mut gap: u64,
    ) -> Result<Record, Error> {
        let records = u64::from(self.shape != Shape::Single);
        let mut key: Option<Span> = None;
        let mut text_start = None;
        loop {
            match window.step(machine) {
                Step::Key { span, depth } if depth == records => key = Some(span),
                Step::Key { .. } => {
                    machine.skip_plain_value(window.filled(), window.base);
                }
                Step::Start { at, depth, .. } if depth == records => text_start = Some(at),
                Step::End { at, depth } if depth == records => {
                    // An end without a start would be a fault of the machine.
                    let text_start = text_start.ok_or(Error::Fault)?;
                    return Ok(Record {
                        start: key.map_or(text_start, |key| key.start),
                        number: RecordNumber::Unknown,
                        key,
                        text_start,
                        text_end: Some(at),
                    });
                }
                Step::More => {
                    let start = key.map(|key| key.start).or(text_start);
                    let start = start.unwrap_or_else(|| {
                        gap = gap.max(window.behind_gap(gap));
                        // At first the machine has not read the bracket.
                        gap.min(machine.at())
                    });
                    // The index knows the large records, so this is not one that
                    // it has read.
                    if machine.at() - start > KEEP_WHOLE_ABOVE_BYTES || !window.fill(start)? {
                        return Err(Error::Changed);
                    }
                }
                // The index has read records here. They are gone.
                Step::Done | Step::Fault(_) => return Err(Error::Changed),
                _ => {}
            }
        }
    }

    fn give_large(
        &self,
        record: Record,
        position: u32,
        how: Walk<'_>,
        each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let text = record.text().ok_or(Error::Changed)?;
        let has_short_name = record.key.is_none_or(|key| key.len() <= NAME_MAX_BYTES);
        if text.len() > TESTED_RECORD_MAX_BYTES || !has_short_name {
            if how.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let key = record.key.filter(|_| has_short_name);
            // Dropped after the name.
            let _held = how.hold_for(key.map_or(0, Span::len))?;
            let key = key.map(|key| self.read_name(key, how.cancel)).transpose()?;
            return each(Walked {
                record,
                position,
                key: key.as_deref().map(decode_string),
                text: None,
            });
        }
        // Dropped after the name and the text.
        let mut held = how.hold_for(record.bytes().ok_or(Error::Changed)?)?;
        let key = record.key.map(|key| self.read_name(key, how.cancel));
        let key = key.transpose()?;
        let mut own = Vec::new();
        let memory = held.memory(&mut own, text.range().len());
        self.read(text.start, memory, how.cancel)?;
        each(Walked {
            record,
            position,
            key: key.as_deref().map(decode_string),
            text: Some(memory),
        })
    }

    fn read_name(&self, span: Span, cancel: &Cancel) -> Result<Vec<u8>, Error> {
        let mut name = vec![0; span.range().len()];
        self.read(span.start, &mut name, cancel)?;
        Ok(name)
    }

    fn read(&self, mut at: u64, text: &mut [u8], cancel: &Cancel) -> Result<(), Error> {
        let piece = usize::try_from(LARGE_PIECE_BYTES).expect("a piece is small");
        for piece in text.chunks_mut(piece) {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if fill(&*self.bytes, at, piece)? < piece.len() {
                return Err(Error::Changed);
            }
            at += piece.len() as u64;
        }
        Ok(())
    }
}

/// The part of the file that is in memory: the record that is being read, and
/// what was read with it.
struct Window<'a> {
    bytes: &'a dyn ReadAt,
    cancel: &'a Cancel,
    limit: u64,
    ends: bool,
    read_bytes: usize,
    buffer: Vec<u8>,
    /// How much of the buffer is in use.
    filled: usize,
    /// The offset of its first byte.
    base: u64,
}

impl<'a> Window<'a> {
    fn new(course: &'a Course, cancel: &'a Cancel) -> Self {
        Self {
            bytes: &*course.bytes,
            cancel,
            limit: course.limit,
            ends: course.ends,
            read_bytes: usize::try_from(course.read_bytes).expect("a piece is small"),
            buffer: Vec::new(),
            filled: 0,
            base: course.start,
        }
    }

    fn filled(&self) -> &[u8] {
        &self.buffer[..self.filled]
    }

    fn end(&self) -> u64 {
        self.base + self.filled as u64
    }

    #[inline]
    fn step(&self, machine: &mut Machine) -> Step {
        let last = self.ends && self.end() >= self.limit;
        machine.next(self.filled(), self.base, last)
    }

    fn text(&self, span: Span) -> &[u8] {
        &self.buffer[Span::new(span.start - self.base, span.end - self.base).range()]
    }

    /// The first byte from `gap` on that belongs to a record, as far as the
    /// window goes. Only white space and a comma can stand before it.
    fn behind_gap(&self, gap: u64) -> u64 {
        // In front of the first record there may be nothing in memory yet.
        let Some(from) = gap.checked_sub(self.base) else {
            return self.base;
        };
        let from = usize::try_from(from).map_or(self.filled, |from| from.min(self.filled));
        let rest = &self.buffer[from..self.filled];
        let blank = |&byte: &u8| is_space(byte) || byte == b',';
        let length = rest.iter().position(|byte| !blank(byte));
        self.base + (from + length.unwrap_or(rest.len())) as u64
    }

    /// Reads on, and forgets what lies before `keep`. `false` at the limit.
    fn fill(&mut self, keep: u64) -> Result<bool, Error> {
        let end = self.end();
        if end >= self.limit {
            return Ok(false);
        }
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let from = usize::try_from(keep - self.base).expect("it is in memory");
        move_to_front(&mut self.buffer, from, self.filled);
        self.filled -= from;
        self.base = keep;
        let left = usize::try_from(self.limit - end).unwrap_or(usize::MAX);
        let new_end = self.filled + self.read_bytes.min(left);
        if self.buffer.len() < new_end {
            self.buffer.resize(new_end, 0);
        }
        let piece = &mut self.buffer[self.filled..new_end];
        if fill(self.bytes, end, piece)? < piece.len() {
            return Err(Error::Changed);
        }
        self.filled = new_end;
        Ok(true)
    }

    /// The machine goes on at `offset`, behind what it has read.
    fn go_to(&mut self, offset: u64) {
        if offset > self.end() {
            self.filled = 0;
            self.base = offset;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, TryLockError};

    use proptest::prelude::*;

    use super::*;
    use crate::container::{Container, Direction, LongRecords, MOVED_BYTES, Place, Query};
    use crate::doc::Containers;
    use crate::doc::value::Sizes;
    use crate::generated::{self, Json, json, spaces};

    fn open(text: Vec<u8>, sizes: Sizes) -> Arc<dyn Container> {
        let root = Containers::with_sizes(sizes).document(Arc::new(text), 0);
        let root = root.expect("it opens");
        root.index(&Cancel::new()).expect("it reads");
        root
    }

    fn records(root: &dyn Container) -> Vec<Record> {
        let query = Query {
            from: Place::Number(1),
            direction: Direction::Forward,
            count: usize::MAX,
            inclusive: true,
        };
        let found = root.records(&query, &Cancel::new()).expect("it reads");
        found.records
    }

    fn many() -> impl Strategy<Value = Json> {
        prop_oneof![
            2 => prop::collection::vec(json(), 0..100).prop_map(Json::List),
            2 => prop::collection::vec((generated::string(), json()), 0..100)
                .prop_map(Json::Object),
            1 => json(),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 96, ..ProptestConfig::default() })]

        #[test]
        fn small_chunks_equal_records(
            value in many(),
            spaces in spaces(),
            cut in prop::option::of(any::<prop::sample::Index>()),
            damage in prop::option::of((any::<prop::sample::Index>(), any::<u8>())),
            chunk_bytes in 1..600_u64,
            read_bytes in 1..100_u64,
            chosen in prop::collection::vec(any::<bool>(), 1..50),
        ) {
            let mut text = value.spaced(&spaces).into_bytes();
            if let Some(cut) = cut {
                text.truncate(cut.index(text.len()));
            }
            if let Some((at, byte)) = damage && !text.is_empty() {
                let at = at.index(text.len());
                text[at] = byte;
            }
            let root = open(text.clone(), Sizes { chunk_bytes, read_bytes });
            let records = records(&*root);
            let chunks = root.chunks();
            prop_assert!(chunks.complete);
            let mut chosen = chosen.into_iter().cycle();
            let mut seen = Vec::new();
            for index in 0..chunks.known {
                let chunk = root.chunk(index).expect("it is known");
                prop_assert_eq!(chunk.first, Some(seen.len() as u64 + 1));
                if index + 1 < chunks.known {
                    prop_assert!(chunk.span.len() >= chunk_bytes);
                }
                let alone = Mutex::new(());
                let how = Walk { cancel: &Cancel::new(), alone: &alone, long: &LongRecords::default() };
                let mut walked = Vec::new();
                root.walk(&chunk, how, &mut |found| {
                    assert_eq!(found.position as usize, walked.len());
                    assert!(chunk.span.contains(found.record.start));
                    let span = found.record.text().expect("it has an end");
                    assert_eq!(found.text, Some(&text[span.range()]));
                    let key = found.record.key.map(|key| decode_string(&text[key.range()]));
                    assert_eq!(found.key, key);
                    walked.push(found.record);
                    Ok(())
                }).expect("it reads");
                let positions: Vec<u32> = (0..walked.len() as u32)
                    .filter(|_| chosen.next() == Some(true))
                    .collect();
                let picked = root.pick(&chunk, &positions, &Cancel::new()).expect("it reads");
                let wanted: Vec<_> = positions.iter().map(|&at| walked[at as usize]).collect();
                prop_assert_eq!(picked, wanted);
                for record in &walked {
                    prop_assert_eq!(root.chunk_at(record.start), Some(index));
                }
                let behind = root.pick(&chunk, &[walked.len() as u32], &Cancel::new());
                prop_assert!(behind.is_err());
                seen.append(&mut walked);
            }
            prop_assert_eq!(seen, records);
        }
    }

    fn walk_all(root: &dyn Container, each: &mut dyn FnMut(Walked<'_>, &Mutex<()>)) {
        let alone = Mutex::new(());
        for index in 0..root.chunks().known {
            let chunk = root.chunk(index).expect("it is known");
            let how = Walk {
                cancel: &Cancel::new(),
                alone: &alone,
                long: &LongRecords::default(),
            };
            root.walk(&chunk, how, &mut |walked| {
                each(walked, &alone);
                Ok(())
            })
            .expect("it reads");
        }
        assert!(alone.try_lock().is_ok());
    }

    #[test]
    fn a_large_record_of_a_document() {
        let long = |mib: u64| "x".repeat(usize::try_from(mib * MIB).expect("it fits") - 2);
        let text = format!(
            "{{\"a\":1,\"b\":\"{}\",\"c\" : \"{}\" ,\"d\":\"{}\",\"e\":2}}",
            long(17),
            long(65),
            long(1)
        );
        let root = open(text.into_bytes(), Sizes::default());
        let mut found = Vec::new();
        walk_all(&*root, &mut |walked, alone| {
            let is_held = matches!(alone.try_lock(), Err(TryLockError::WouldBlock));
            let size = walked.record.text().expect("it has an end").len();
            let is_read = walked.text.map(|text| text.len() as u64 == size);
            found.push((
                walked.key.expect("a name").into_owned(),
                size,
                is_read,
                is_held,
            ));
        });
        let expected = [
            ("a", 1, Some(true), false),
            ("b", 17 * MIB, Some(true), true),
            ("c", 65 * MIB, None, false),
            ("d", MIB, Some(true), false),
            ("e", 1, Some(true), false),
        ];
        let expected = expected.map(|(name, size, read, held)| (name.to_owned(), size, read, held));
        assert_eq!(found, expected);
    }

    #[test]
    fn a_long_record_of_a_document_has_a_place() {
        // The name and the text of each: together they are what is in memory.
        let sizes = [
            (3, 4 * MIB - 3),
            (3, 4 * MIB - 2),
            (4 * MIB - 1, 1),
            (4 * MIB, 1),
            (3, 65 * MIB),
            (5 * MIB, 65 * MIB),
            (3, 1),
        ];
        let quoted = |length: u64| match length {
            1 => "1".to_owned(),
            _ => format!(
                "\"{}\"",
                "x".repeat(usize::try_from(length - 2).expect("it fits"))
            ),
        };
        let member = |(name, text): (u64, u64)| format!("{}:{}", quoted(name), quoted(text));
        let text = format!("{{{}}}", sizes.map(member).join(","));
        let root = open(text.into_bytes(), Sizes::default());
        let long = LongRecords::default();
        let how = Walk {
            cancel: &Cancel::new(),
            alone: &Mutex::new(()),
            long: &long,
        };
        let mut taken = Vec::new();
        for index in 0..root.chunks().known {
            let chunk = root.chunk(index).expect("it is known");
            let walked = root.walk(&chunk, how, &mut |walked| {
                taken.push((walked.text.is_some(), long.taken()));
                Ok(())
            });
            walked.expect("it reads");
        }
        // Of a record that is not read, the name can be long.
        let expected = [
            (true, 0),
            (true, 1),
            (true, 0),
            (true, 1),
            (false, 0),
            (false, 1),
            (true, 0),
        ];
        assert_eq!(taken, expected);
        assert_eq!(long.taken(), 0);
    }

    #[test]
    fn a_member_with_a_very_long_name_is_not_read() {
        let name = "n".repeat(usize::try_from(NAME_MAX_BYTES).expect("it fits"));
        let text = format!("{{\"a\":1,\"{name}\":2,\"c\":3}}");
        let root = open(text.into_bytes(), Sizes::default());
        let mut found = Vec::new();
        walk_all(&*root, &mut |walked, _| {
            let key = walked.key.map(|key| key.into_owned());
            found.push((key, walked.text.map(<[u8]>::to_vec)));
        });
        let expected = [
            (Some("a".to_owned()), Some(b"1".to_vec())),
            (None, None),
            (Some("c".to_owned()), Some(b"3".to_vec())),
        ];
        assert_eq!(found, expected);
    }

    #[test]
    fn blanks_between_records_are_not_kept() {
        let blanks = " \n".repeat(2 * usize::try_from(MIB).expect("it fits"));
        let text = format!("[{blanks}1{blanks},{blanks}2{blanks},[3]{blanks}]");
        let root = open(text.into_bytes(), Sizes::default());
        let mut found = Vec::new();
        walk_all(&*root, &mut |walked, _| {
            found.push(walked.text.expect("it is small").to_vec());
        });
        assert_eq!(found, [&b"1"[..], b"2", b"[3]"]);
    }

    #[test]
    fn a_record_in_pieces_is_not_moved() {
        // The longest one that a window holds.
        let long = "x".repeat(usize::try_from(KEEP_WHOLE_ABOVE_BYTES).expect("it fits") - 2);
        let text = format!("[\"{long}\",1]");
        let sizes = Sizes {
            read_bytes: 1_000,
            ..Sizes::default()
        };
        let root = open(text.into_bytes(), sizes);
        let mut moved = Vec::new();
        MOVED_BYTES.set(0);
        walk_all(&*root, &mut |_, _| moved.push(MOVED_BYTES.get()));
        // The first piece begins with the bracket, which goes away.
        assert_eq!(moved.len(), 2);
        assert!(moved[0] < 1_000, "{moved:?}");
        assert!(moved[1] < 2_000, "{moved:?}");
    }

    #[test]
    fn a_window_never_grows_with_the_blanks() {
        let course = Course {
            bytes: Arc::new([b"[1", &vec![b' '; 1 << 20][..], b",2]"].concat()),
            shape: Shape::Array,
            first: 0,
            count: 2,
            start: 0,
            limit: (1 << 20) + 5,
            ends: true,
            large: Vec::new(),
            read_bytes: 1_000,
        };
        let cancel = Cancel::new();
        let mut window = Window::new(&course, &cancel);
        let mut machine = Machine::lenient(0);
        let one = course.next(&mut machine, &mut window, 1).expect("it reads");
        let gap = one.text_end.expect("it has an end");
        let two = course
            .next(&mut machine, &mut window, gap)
            .expect("it reads");
        assert_eq!(two.start, (1 << 20) + 3);
        assert!(window.buffer.len() <= 2_000);
    }
}
