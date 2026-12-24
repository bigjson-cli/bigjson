//! The values of one field: each different text once, and for each record the
//! number of its text.

use std::hash::{BuildHasher, RandomState};

use super::packed::Reader;
use super::{Column, ColumnBuilder, Summary};
use crate::kind::ValueKind;
use crate::limits::FIELD_VALUE_MAX_BYTES;

/// The number of a record without the field.
pub(crate) const MISSING: usize = 0;
/// That of one that is broken or was not read.
pub(crate) const UNKNOWN: usize = 1;
/// That of one whose value was too long to keep.
pub(crate) const TOO_LONG: usize = 2;
/// Text `n` has the number `n + FIRST_TEXT`.
pub(crate) const FIRST_TEXT: usize = 3;

/// What a test can say of the records with a certain number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Outcome {
    True = 1,
    False = 2,
    /// One of the two.
    Either = 3,
}

impl From<bool> for Outcome {
    fn from(result: bool) -> Self {
        if result { Self::True } else { Self::False }
    }
}

/// The number of each record, in as few bytes as hold the largest one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Numbers {
    /// Record `n` has text `n`.
    InOrder,
    One(Vec<u8>),
    Two(Vec<u16>),
    Four(Vec<u32>),
}

impl Numbers {
    /// The bytes for each record when there are so many texts.
    fn width(texts: usize) -> u8 {
        match texts + FIRST_TEXT - 1 {
            0..=0xff => 1,
            0x100..=0xffff => 2,
            _ => 4,
        }
    }
}

/// The type of the value with this JSON text. `None` when it starts or ends as no
/// value does; the text is not checked otherwise.
pub(crate) fn kind_of(text: &[u8]) -> Option<ValueKind> {
    let closed = |kind, sign| (text.len() > 1 && text.last() == Some(&sign)).then_some(kind);
    match text.first()? {
        b'"' => closed(ValueKind::String, b'"'),
        b'[' => closed(ValueKind::Array, b']'),
        b'{' => closed(ValueKind::Object, b'}'),
        b't' | b'f' => Some(ValueKind::Boolean),
        b'n' => Some(ValueKind::Null),
        b'-' | b'0'..=b'9' => Some(ValueKind::Number),
        _ => None,
    }
}

/// A slot of the table of [`ColumnBuilder`] that holds no text.
const FREE: u32 = u32::MAX;

impl Default for ColumnBuilder {
    fn default() -> Self {
        Self {
            texts: Vec::new(),
            ends: Vec::new(),
            numbers: Vec::new(),
            missing: false,
            too_long: false,
            in_order: true,
            slots: vec![FREE; 16],
            hasher: RandomState::new(),
        }
    }
}

impl ColumnBuilder {
    /// Without a record.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The next record is valid, and this is its field: the kind and the JSON text.
    /// `None`: it is missing. A text above
    /// [`FIELD_VALUE_MAX_BYTES`](crate::limits::FIELD_VALUE_MAX_BYTES) is not kept; the
    /// record is then "too long to say". So is one with a text that is no value of
    /// this kind.
    pub fn add(&mut self, value: Option<(ValueKind, &[u8])>) {
        let number = match value {
            None => MISSING,
            Some((kind, text)) if kind_of(text) == Some(kind) => {
                self.number_of(text).unwrap_or(TOO_LONG)
            }
            Some(_) => TOO_LONG,
        };
        self.add_number(number);
    }

    /// The next record is broken, or was not read.
    pub fn add_unknown(&mut self) {
        self.add_number(UNKNOWN);
    }

    fn add_number(&mut self, number: usize) {
        self.missing |= number == MISSING;
        self.too_long |= number == TOO_LONG;
        self.in_order &= number == self.numbers.len() + FIRST_TEXT;
        // `number_of` gives no larger one.
        self.numbers.push(u32::try_from(number).unwrap_or(FREE));
    }

    /// The number of a text, which is kept when it is new. `None` when it cannot
    /// be kept.
    fn number_of(&mut self, text: &[u8]) -> Option<usize> {
        if text.len() > FIELD_VALUE_MAX_BYTES {
            return None;
        }
        let slot = self.slot_of(text);
        let known = self.slots[slot];
        if known != FREE {
            return Some(known as usize + FIRST_TEXT);
        }
        // Texts of 4 GiB in one chunk do not occur.
        let end = u32::try_from(self.texts.len() + text.len()).ok()?;
        let new = self.ends.len();
        self.slots[slot] = u32::try_from(new).ok()?;
        self.texts.extend_from_slice(text);
        self.ends.push(end);
        if 2 * self.ends.len() > self.slots.len() {
            self.slots = vec![FREE; 2 * self.slots.len()];
            for at in 0..=new {
                let slot = self.slot_of(text_at(&self.texts, &self.ends, at));
                self.slots[slot] = u32::try_from(at).ok()?;
            }
        }
        Some(new + FIRST_TEXT)
    }

    /// The slot that holds this text, or the free one where it belongs. At least
    /// half of the slots are free.
    fn slot_of(&self, text: &[u8]) -> usize {
        let last = self.slots.len() - 1;
        let hash = self.hasher.hash_one(text).to_le_bytes();
        let mut slot = usize::from_le_bytes(hash) & last;
        loop {
            let known = self.slots[slot];
            if known == FREE || text_at(&self.texts, &self.ends, known as usize) == text {
                return slot;
            }
            slot = (slot + 1) & last;
        }
    }

    /// The column, and what is known of it.
    #[must_use]
    pub fn finish(self) -> (Summary, Column) {
        let numbers = self.numbers.iter();
        // Each number fits: the width is chosen for the largest.
        let numbers = if self.in_order && !self.numbers.is_empty() {
            Numbers::InOrder
        } else {
            match Numbers::width(self.ends.len()) {
                1 => Numbers::One(numbers.map(|&number| number.to_le_bytes()[0]).collect()),
                2 => Numbers::Two(
                    numbers
                        .map(|&number| {
                            let [low, high, ..] = number.to_le_bytes();
                            u16::from_le_bytes([low, high])
                        })
                        .collect(),
                ),
                _ => Numbers::Four(self.numbers),
            }
        };
        let column = Column {
            texts: self.texts,
            ends: self.ends,
            numbers,
        };
        let summary = Summary::of(&column, self.missing, self.too_long);
        (summary, column)
    }
}

fn text_at<'a>(texts: &'a [u8], ends: &[u32], at: usize) -> &'a [u8] {
    let start = at.checked_sub(1).map_or(0, |before| ends[before]);
    &texts[start as usize..ends[at] as usize]
}

impl Column {
    /// The different texts, in the order of their numbers.
    pub(crate) fn texts(&self) -> impl ExactSizeIterator<Item = &[u8]> {
        (0..self.ends.len()).map(|at| text_at(&self.texts, &self.ends, at))
    }

    /// Whether it was made of so many records.
    pub(crate) fn is_for(&self, records: u32) -> bool {
        self.records() == records as usize
    }

    pub(super) fn records(&self) -> usize {
        match &self.numbers {
            Numbers::InOrder => self.ends.len(),
            Numbers::One(numbers) => numbers.len(),
            Numbers::Two(numbers) => numbers.len(),
            Numbers::Four(numbers) => numbers.len(),
        }
    }

    /// The number of a record.
    pub(crate) fn number(&self, record: usize) -> usize {
        match &self.numbers {
            Numbers::InOrder => record + FIRST_TEXT,
            Numbers::One(numbers) => numbers[record].into(),
            Numbers::Two(numbers) => numbers[record].into(),
            Numbers::Four(numbers) => numbers[record] as usize,
        }
    }

    /// The text at a place in [`texts`](Self::texts).
    pub(crate) fn text(&self, at: usize) -> &[u8] {
        text_at(&self.texts, &self.ends, at)
    }

    /// The records whose outcome can be true, and those for which it can be false.
    /// `outcomes` has one entry for each number.
    pub(crate) fn spread(&self, outcomes: &[Outcome]) -> (Vec<u64>, Vec<u64>) {
        fn words<T: Copy>(numbers: &[T], outcome: impl Fn(T) -> Outcome) -> (Vec<u64>, Vec<u64>) {
            let word = |numbers: &[T]| {
                let (mut yes, mut no) = (0, 0);
                for (at, &number) in numbers.iter().enumerate() {
                    let outcome = outcome(number) as u64;
                    yes |= (outcome & 1) << at;
                    no |= (outcome >> 1) << at;
                }
                (yes, no)
            };
            numbers.chunks(64).map(word).unzip()
        }
        match &self.numbers {
            Numbers::InOrder => words(&outcomes[FIRST_TEXT..], |outcome| outcome),
            Numbers::One(numbers) => words(numbers, |number| outcomes[usize::from(number)]),
            Numbers::Two(numbers) => words(numbers, |number| outcomes[usize::from(number)]),
            Numbers::Four(numbers) => words(numbers, |number| outcomes[number as usize]),
        }
    }

    /// For [`read`](Self::read).
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let count = self.ends.len();
        let mut bytes = Vec::with_capacity(16 + 2 * count + self.texts.len());
        bytes.push(match self.numbers {
            Numbers::InOrder => 0,
            Numbers::One(_) => 1,
            Numbers::Two(_) => 2,
            Numbers::Four(_) => 4,
        });
        bytes.extend(u32::try_from(count).unwrap_or(FREE).to_le_bytes());
        for text in self.texts() {
            // At most `FIELD_VALUE_MAX_BYTES`.
            let length = u16::try_from(text.len()).unwrap_or(u16::MAX);
            bytes.extend(length.to_le_bytes());
        }
        bytes.extend_from_slice(&self.texts);
        match &self.numbers {
            Numbers::InOrder => {}
            Numbers::One(numbers) => bytes.extend_from_slice(numbers),
            Numbers::Two(numbers) => {
                bytes.extend(numbers.iter().flat_map(|number| number.to_le_bytes()));
            }
            Numbers::Four(numbers) => {
                bytes.extend(numbers.iter().flat_map(|number| number.to_le_bytes()));
            }
        }
        bytes
    }

    /// `None` when the bytes are not those of a column of so many records.
    ///
    /// Of the texts only the first and the last byte are looked at. That they are the
    /// JSON texts that were kept, a seal around the bytes must say. A condition on a
    /// column with other texts gives a wrong answer, but it does not panic.
    #[must_use]
    pub fn read(records: u32, bytes: &[u8]) -> Option<Self> {
        let records = usize::try_from(records).ok()?;
        let mut reader = Reader(bytes);
        let width = reader.byte()?;
        let count = usize::try_from(reader.u32()?).ok()?;
        let (lengths, _) = reader.pieces(count, 2)?.as_chunks::<2>();
        let lengths = lengths.iter().map(|&length| u16::from_le_bytes(length));
        let mut end = 0;
        let mut ends = Vec::with_capacity(count);
        for length in lengths {
            if usize::from(length) > FIELD_VALUE_MAX_BYTES {
                return None;
            }
            end = u32::checked_add(end, u32::from(length))?;
            ends.push(end);
        }
        let texts = reader.take(usize::try_from(end).ok()?)?;
        if width != 0 && width != Numbers::width(count) {
            return None;
        }
        let numbers = reader.pieces(records, usize::from(width))?;
        reader.end(())?;

        let limit = count + FIRST_TEXT;
        let numbers = match width {
            0 => (records == count && count > 0).then_some(Numbers::InOrder)?,
            1 => Numbers::One(numbers.to_vec()),
            2 => {
                let (numbers, _) = numbers.as_chunks::<2>();
                Numbers::Two(numbers.iter().map(|&two| u16::from_le_bytes(two)).collect())
            }
            _ => {
                let (numbers, _) = numbers.as_chunks::<4>();
                let numbers = numbers.iter().map(|&four| u32::from_le_bytes(four));
                Numbers::Four(numbers.collect())
            }
        };
        // Without an early end this is much faster.
        let largest = match &numbers {
            Numbers::InOrder => 0,
            Numbers::One(numbers) => numbers.iter().fold(0, |a, &b| a.max(usize::from(b))),
            Numbers::Two(numbers) => numbers.iter().fold(0, |a, &b| a.max(usize::from(b))),
            Numbers::Four(numbers) => numbers.iter().fold(0, |a, &b| a.max(b as usize)),
        };
        let column = Self {
            texts: texts.to_vec(),
            ends,
            numbers,
        };
        let is_whole = largest < limit && column.texts().all(|text| kind_of(text).is_some());
        is_whole.then_some(column)
    }
}
