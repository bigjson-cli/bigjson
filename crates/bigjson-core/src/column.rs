//! The values of one field in the records of one chunk, and what is known of them
//! without reading them (design spec, section 8a, "What is kept").
//!
//! Nothing here reads or writes a file. So far these are only the types: nothing is
//! kept yet.

use crate::kind::ValueKind;

/// What the records of a chunk are, without their content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Records {
    count: u32,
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

impl Records {
    /// For a chunk that starts at `start`.
    #[must_use]
    pub fn new(_start: u64) -> Self {
        Self { count: 0 }
    }

    /// The next record: where it starts, the size of its text, what it is.
    pub fn add(&mut self, _start: u64, _bytes: u64, _state: RecordState) {
        self.count += 1;
    }

    /// The number of records.
    #[must_use]
    pub fn len(&self) -> u32 {
        self.count
    }

    /// Whether there is no record.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// For [`read`](Self::read).
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        Vec::new()
    }

    /// `None` when the bytes are not those of such a chunk.
    #[must_use]
    pub fn read(_start: u64, _bytes: &[u8]) -> Option<Self> {
        None
    }
}

/// The values of one field in the records of a chunk: each different JSON text
/// once, and for each record which one it has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    _values: (),
}

/// What can be said of all values of a column without reading it. It speaks of the
/// values themselves, never of what lies inside them, and it says when a value was too
/// long to keep: that one is in none of its figures.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    _figures: (),
}

/// Makes a column, record by record.
#[derive(Default)]
pub struct ColumnBuilder {
    _values: (),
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
    /// record is then "too long to say".
    pub fn add(&mut self, _value: Option<(ValueKind, &[u8])>) {}

    /// The next record is broken, or was not read.
    pub fn add_unknown(&mut self) {}

    /// The column, and what is known of it.
    #[must_use]
    pub fn finish(self) -> (Summary, Column) {
        (Summary { _figures: () }, Column { _values: () })
    }
}

impl Column {
    /// For [`read`](Self::read).
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        Vec::new()
    }

    /// `None` when the bytes are not those of a column of so many records.
    #[must_use]
    pub fn read(_records: u32, _bytes: &[u8]) -> Option<Self> {
        None
    }
}

impl Summary {
    /// For [`read`](Self::read).
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        Vec::new()
    }

    /// `None` when the bytes are not those of a summary.
    #[must_use]
    pub fn read(_bytes: &[u8]) -> Option<Self> {
        None
    }
}
