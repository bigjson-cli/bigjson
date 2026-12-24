//! The values of one field in the records of one chunk, and what is known of them
//! without reading them (design spec, section 8a, "What is kept").
//!
//! Nothing here reads or writes a file. The bytes that a part is turned into are
//! read back only when they have the right form. That they are those that were
//! written, a checksum or a seal around them must say.

mod packed;
mod records;
mod summary;
#[cfg(test)]
mod tests;
mod values;

use std::hash::RandomState;

use values::Numbers;
pub(crate) use values::{FIRST_TEXT, MISSING, Outcome, TOO_LONG, UNKNOWN, kind_of};

/// What the records of a chunk are, without their content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Records {
    /// Where the chunk starts.
    start: u64,
    /// Where each record starts.
    starts: Vec<u64>,
    /// The size of the text of each.
    sizes: Vec<u64>,
    /// A bit for each that is one valid JSON value.
    valid: Vec<u64>,
    /// A bit for each that is not. One without a bit was not read.
    broken: Vec<u64>,
}

/// What is known of a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordState {
    /// Its text is one valid JSON value.
    Valid,
    /// Its text is not.
    Broken,
    /// Above [`TESTED_RECORD_MAX_BYTES`](crate::limits::TESTED_RECORD_MAX_BYTES): it
    /// was not read.
    Unread,
}

/// The values of one field in the records of a chunk: each different JSON text
/// once, and for each record which one it has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    /// The different texts, one behind the other.
    texts: Vec<u8>,
    /// Where each of them ends.
    ends: Vec<u32>,
    numbers: Numbers,
}

/// What can be said of all values of a column without reading it. It speaks of the
/// values themselves, never of what lies inside them, and it says when a value was too
/// long to keep: that one is in none of its figures.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    /// The number of records of the column.
    records: u32,
    /// The types that occur, one bit for each.
    kinds: u8,
    /// Whether a valid record does not have the field.
    pub(crate) missing: bool,
    /// Whether a value was too long to keep.
    pub(crate) too_long: bool,
    /// Whether a text names no moment.
    pub(crate) other_texts: bool,
    /// The smallest and the largest number, as doubles.
    pub(crate) numbers: Option<(f64, f64)>,
    /// The first and the last moment that a text names.
    pub(crate) moments: Option<(i64, i64)>,
    /// A Bloom filter over the values that a literal can be equal to.
    filter: Vec<u64>,
}

/// Makes a column, record by record.
pub struct ColumnBuilder {
    texts: Vec<u8>,
    ends: Vec<u32>,
    /// That of each record.
    numbers: Vec<u32>,
    /// Whether a record had no value, and whether one had a value that is not kept.
    missing: bool,
    too_long: bool,
    /// Whether record `n` has had text `n` so far.
    in_order: bool,
    /// Finds a text again: the place of each, by its hash. The hash is another one
    /// in each builder, so that no file can make this slow on purpose.
    slots: Vec<u32>,
    hasher: RandomState,
}
