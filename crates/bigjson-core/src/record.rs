//! Ids and numbers of records.

use std::fmt;
use std::str::FromStr;

/// The id of a record (design spec, section 5).
///
/// It travels as text: `8421376` for a record of the file, `8421376+3` for a
/// record inserted after that one, `start+3` for a record inserted at the
/// start. `Display` writes this form and `FromStr` reads it.
///
/// Ids have no order in Rust on purpose. The order of inserted records is kept
/// by the overlay, so comparing two ids says nothing about their places.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RecordId {
    /// A record of the file as it was opened: the offset of its first byte in
    /// the file. For a line that is the first byte of the line, for an array
    /// item the first byte of the value, for an object member the opening quote
    /// of its key.
    File(u64),
    /// A record that is not in the file yet.
    Inserted {
        /// The offset of the record of the file that it follows, or `None` at
        /// the start. Never another inserted record.
        after: Option<u64>,
        /// Its number in the sequence of inserted records of this file.
        sequence: u64,
    },
}

impl RecordId {
    /// The offset of a record of the file, or `None` for an inserted record.
    #[must_use]
    pub fn file_offset(self) -> Option<u64> {
        match self {
            Self::File(offset) => Some(offset),
            Self::Inserted { .. } => None,
        }
    }
}

impl fmt::Display for RecordId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(offset) => write!(f, "{offset}"),
            Self::Inserted {
                after: Some(offset),
                sequence,
            } => write!(f, "{offset}+{sequence}"),
            Self::Inserted {
                after: None,
                sequence,
            } => write!(f, "start+{sequence}"),
        }
    }
}

/// The text is not the text form of a record id.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
// not a text: no user reads it, the program looks only at whether an id is one
#[error("`{0}` is not a record id")]
pub struct NotARecordId(pub String);

impl FromStr for RecordId {
    type Err = NotARecordId;

    /// Reads the text form. Only the form that `Display` writes is accepted:
    /// no sign, no white space, no leading zero, nothing above `u64::MAX`.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let id = match text.split_once('+') {
            None => decimal(text).map(Self::File),
            Some(("start", sequence)) => decimal(sequence).map(|sequence| Self::Inserted {
                after: None,
                sequence,
            }),
            Some((after, sequence)) => {
                decimal(after)
                    .zip(decimal(sequence))
                    .map(|(after, sequence)| Self::Inserted {
                        after: Some(after),
                        sequence,
                    })
            }
        };
        id.ok_or_else(|| NotARecordId(text.to_owned()))
    }
}

/// A number in its only written form: two texts never mean the same id.
fn decimal(text: &str) -> Option<u64> {
    let only_digits = text.bytes().all(|byte| byte.is_ascii_digit());
    let leading_zero = text.len() > 1 && text.starts_with('0');
    if only_digits && !leading_zero {
        text.parse().ok()
    } else {
        None
    }
}

/// The number of a record in its container, counted from 1 (design spec,
/// section 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RecordNumber {
    /// The index has reached the record.
    Exact(u64),
    /// The index has not reached the record. The number is its distance from
    /// the start in bytes, divided by the average record size so far, plus 1.
    Estimate(u64),
    /// There is no number: nothing is indexed yet, or the record is an inserted
    /// one.
    Unknown,
}

impl RecordNumber {
    /// The number, only when it is exact.
    #[must_use]
    pub fn exact(self) -> Option<u64> {
        match self {
            Self::Exact(number) => Some(number),
            Self::Estimate(_) | Self::Unknown => None,
        }
    }
}
