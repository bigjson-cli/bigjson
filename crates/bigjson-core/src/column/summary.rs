//! What is known of a column without reading it.

use super::packed::Reader;
use super::values::kind_of;
use super::{Column, Summary};
use crate::cond::figures;
use crate::kind::ValueKind;

// All of this is a part of the format that lies on the disk: a filter that was made in
// another way says that a value is not there, and its records are lost without a sign.
// See `the_bytes_on_the_disk_stay_the_same`.

/// Bits of the filter for each value.
const BITS_EACH: usize = 10;
/// How many of them a value sets. With [`BITS_EACH`] this lets through about one
/// value in a hundred that is not there.
const PROBES: u64 = 7;

/// The marks in the bytes.
const MISSING: u8 = 1;
const TOO_LONG: u8 = 2;
const OTHER_TEXTS: u8 = 4;
const NUMBERS: u8 = 8;
const MOMENTS: u8 = 16;

fn bit(kind: ValueKind) -> u8 {
    match kind {
        ValueKind::String => 1,
        ValueKind::Number => 2,
        ValueKind::Boolean => 4,
        ValueKind::Null => 8,
        ValueKind::Array => 16,
        ValueKind::Object => 32,
    }
}

/// The bits of a key in a filter with so many words.
fn places(key: u64, words: usize) -> impl Iterator<Item = (usize, u64)> {
    let bits = words as u128 * 64;
    let step = key.rotate_left(32) | 1;
    (0..PROBES).map(move |probe| {
        let hash = key.wrapping_add(probe.wrapping_mul(step));
        // Below `bits`, and spread as evenly as the hash.
        let place = usize::try_from((u128::from(hash) * bits) >> 64).unwrap_or_default();
        (place / 64, 1 << (place % 64))
    })
}

fn wider<T: PartialOrd + Copy>(range: Option<(T, T)>, value: T) -> Option<(T, T)> {
    Some(match range {
        None => (value, value),
        Some((low, high)) if value < low => (value, high),
        Some((low, high)) if value > high => (low, value),
        Some(range) => range,
    })
}

impl Summary {
    /// Whether it was made of so many records.
    pub(crate) fn is_for(&self, records: u32) -> bool {
        self.records == records
    }

    /// `missing` and `too_long`: whether a record has no value, or one that was not
    /// kept.
    pub(super) fn of(column: &Column, missing: bool, too_long: bool) -> Self {
        let mut summary = Self {
            // No chunk has more.
            records: u32::try_from(column.records()).unwrap_or(u32::MAX),
            kinds: 0,
            missing,
            too_long,
            other_texts: false,
            numbers: None,
            moments: None,
            filter: Vec::new(),
        };
        let mut keys = Vec::with_capacity(column.texts().len());
        for text in column.texts() {
            let Some(kind) = kind_of(text) else {
                continue;
            };
            let figures = figures(kind, text);
            summary.kinds |= bit(kind);
            keys.extend(figures.key);
            if let Some(number) = figures.number {
                summary.numbers = wider(summary.numbers, number);
            }
            if let Some(moment) = figures.moment {
                summary.moments = wider(summary.moments, moment);
            } else if kind == ValueKind::String {
                summary.other_texts = true;
            }
        }
        summary.filter = vec![0; (keys.len() * BITS_EACH).div_ceil(64)];
        for key in keys {
            for (word, bit) in places(key, summary.filter.len()) {
                summary.filter[word] |= bit;
            }
        }
        summary
    }

    /// Whether a value with this key may be there. `false` is sure for the values
    /// that were kept.
    pub(crate) fn may_hold(&self, key: u64) -> bool {
        !self.filter.is_empty()
            && places(key, self.filter.len()).all(|(word, bit)| self.filter[word] & bit != 0)
    }

    /// Whether there are kept values and all are of this type.
    pub(crate) fn has_only(&self, kind: ValueKind) -> bool {
        self.kinds == bit(kind)
    }

    /// For [`read`](Self::read).
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(40 + 8 * self.filter.len());
        let mark = |is_set: bool, mark: u8| if is_set { mark } else { 0 };
        bytes.push(self.kinds);
        bytes.push(
            mark(self.missing, MISSING)
                | mark(self.too_long, TOO_LONG)
                | mark(self.other_texts, OTHER_TEXTS)
                | mark(self.numbers.is_some(), NUMBERS)
                | mark(self.moments.is_some(), MOMENTS),
        );
        bytes.extend(self.records.to_le_bytes());
        if let Some((low, high)) = self.numbers {
            bytes.extend(low.to_le_bytes());
            bytes.extend(high.to_le_bytes());
        }
        if let Some((low, high)) = self.moments {
            bytes.extend(low.to_le_bytes());
            bytes.extend(high.to_le_bytes());
        }
        // A chunk has fewer values than would need more words.
        let words = u32::try_from(self.filter.len()).unwrap_or(u32::MAX);
        bytes.extend(words.to_le_bytes());
        bytes.extend(self.filter.iter().flat_map(|word| word.to_le_bytes()));
        bytes
    }

    /// `None` when the bytes are not those of a summary.
    #[must_use]
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let mut reader = Reader(bytes);
        let (kinds, marks) = (reader.byte()?, reader.byte()?);
        if kinds >= 64 || marks >= 32 {
            return None;
        }
        let records = reader.u32()?;
        let has = |mark| marks & mark != 0;
        let numbers = if has(NUMBERS) {
            let (low, high) = (reader.u64()?, reader.u64()?);
            let (low, high) = (f64::from_bits(low), f64::from_bits(high));
            // Also when one is not a number.
            Some((low, high)).filter(|(low, high)| low <= high)?;
            Some((low, high))
        } else {
            None
        };
        let moments = if has(MOMENTS) {
            let (low, high) = (reader.u64()?.cast_signed(), reader.u64()?.cast_signed());
            Some((low, high)).filter(|(low, high)| low <= high)?;
            Some((low, high))
        } else {
            None
        };
        let words = usize::try_from(reader.u32()?).ok()?;
        let (filter, _) = reader.pieces(words, 8)?.as_chunks::<8>();
        reader.end(Self {
            records,
            kinds,
            missing: has(MISSING),
            too_long: has(TOO_LONG),
            other_texts: has(OTHER_TEXTS),
            numbers,
            moments,
            filter: filter
                .iter()
                .map(|&word| u64::from_le_bytes(word))
                .collect(),
        })
    }
}
