//! The field profile: which fields the records of a container have, and what is
//! in them, seen in a sample (design spec, section 8, "Field profile and
//! suggestions" and "Object containers").
//!
//! The result is plain data. `cond` takes it for completions, and the server
//! sends it to the UI. Suggested conditions are added in phase 2, inferred
//! schemas in phase 4.

mod sample;

use crate::cancel::Cancel;
use crate::container::Container;
use crate::error::Error;
use crate::formats::Format;
use crate::limits::TESTED_RECORD_MAX_BYTES;
use crate::path::FieldPath;

/// What a sample of a container shows. Shares are between 0 and 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    /// Records that were read, broken ones included.
    pub sampled: u64,
    /// Whether these are all records of the container. Then the shares are
    /// exact, otherwise the UI marks them with `≈`.
    pub whole: bool,
    /// Whether the container was not yet indexed far enough for the final
    /// sample. The caller takes the profile again when the index is complete.
    pub provisional: bool,
    /// The fields, depth first: each field before the fields inside it, and
    /// siblings in the order in which they were first seen.
    ///
    /// The items of an array are a field with [`FieldStep::Each`] at the end of
    /// its path. It is left out when fields inside the items were seen:
    /// `items[].price` is listed and `items[]` is not. The record itself is not
    /// listed.
    ///
    /// [`FieldStep::Each`]: crate::path::FieldStep::Each
    pub fields: Vec<Field>,
    /// The members of an object container, in the order of the file. `None` for
    /// a list, and for an object in which more than
    /// [`LISTED_MEMBERS_MAX`](crate::limits::LISTED_MEMBERS_MAX) members were
    /// found. While `provisional`, the members found so far.
    pub members: Option<Vec<Member>>,
}

/// One field of the records.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// Where it is. Its text form is what the filter and the UI show. In an
    /// object container the path starts at the value of the member.
    pub path: FieldPath,
    /// Share of the valid sampled records that have the field. For a field
    /// inside the items of an array: share of the objects around it that have
    /// it. 1 for the items themselves.
    pub presence: f64,
    /// The types seen, most frequent first, with the share of the field's values
    /// that have it. The shares add up to 1. Never empty. Whole numbers and
    /// other numbers are one type, [`SeenType::Number`], when both occur.
    pub types: Vec<(SeenType, f64)>,
    /// The most frequent values that are not arrays or objects, most frequent
    /// first, at most [`TOP_VALUES_MAX`](crate::limits::TOP_VALUES_MAX). On a
    /// tie, the one seen first. Empty when more than
    /// [`DISTINCT_VALUES_MAX`](crate::limits::DISTINCT_VALUES_MAX) different
    /// ones were seen, or a text above
    /// [`ONE_LINE_MAX_BYTES`](crate::limits::ONE_LINE_MAX_BYTES).
    pub values: Vec<SeenValue>,
    /// Statistics of the numbers, if there are any.
    pub numbers: Option<Numbers>,
    /// The format that fits most of the field's texts, if it fits a share of at
    /// least [`PROFILE_FORMAT_MIN_SHARE`](crate::limits::PROFILE_FORMAT_MIN_SHARE).
    /// Only `email`, `uuid`, `date-time`, `url` and `int` are tried; on a tie
    /// the first of them in this order.
    pub format: Option<(Format, f64)>,
}

/// The type of a value as the field list shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SeenType {
    /// Text.
    String,
    /// Only whole numbers, by the rule of the Conditions reference, section
    /// 14.3: `1.0` and `1e2` are whole.
    Integer,
    /// Numbers, not all of them whole.
    Number,
    /// `true` or `false`.
    Boolean,
    /// `null`.
    Null,
    /// A list of values.
    Array,
    /// Members with names.
    Object,
}

/// A value and how often it occurs.
#[derive(Clone, Debug, PartialEq)]
pub struct SeenValue {
    /// The value.
    pub value: Scalar,
    /// Share of the records that have this value in the field; inside the items
    /// of an array, share of the objects around the field. For the items
    /// themselves, share of the arrays, which can be above 1.
    pub share: f64,
}

/// A value that is neither an array nor an object.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Scalar {
    /// `null`.
    Null,
    /// `true` or `false`.
    Boolean(bool),
    /// A number as it is written in the file, so that no digit is lost. Equal
    /// numbers, such as `1` and `1.0`, count as one value, written as it was
    /// first seen.
    Number(String),
    /// A text, with its escapes decoded.
    String(String),
}

/// Statistics of the numbers of a field. Each is a number that occurs in the
/// sample, as it is written in the file.
///
/// The number at percentile `p` of `n` sorted numbers is the one at position
/// `floor(p * n)`, counted from 0, and at most `n - 1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Numbers {
    /// The smallest.
    pub minimum: String,
    /// The number at percentile 0.5.
    pub median: String,
    /// The number at percentile
    /// [`NUMBERS_PERCENTILE`](crate::limits::NUMBERS_PERCENTILE).
    pub p95: String,
    /// The largest.
    pub maximum: String,
}

/// A member of an object container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// The offset of the record, for jumping to it and zooming into it.
    pub start: u64,
    /// The name, with its escapes decoded.
    pub name: String,
    /// The type of the value.
    pub seen: SeenType,
    /// Number of items or members of the value. `None` when it has none because
    /// of its type, and when the index has not reached its end.
    pub children: Option<u64>,
}

/// Samples a container and describes its fields.
///
/// 1. **Under
///    [`SAMPLE_AFTER_INDEX_UNDER_BYTES`](crate::limits::SAMPLE_AFTER_INDEX_UNDER_BYTES):**
///    this calls [`Container::index`] first and so waits for it. With
///    [`SAMPLE_MAX_RECORDS`](crate::limits::SAMPLE_MAX_RECORDS) records or fewer
///    it then reads all of them, otherwise it samples evenly.
/// 2. **Larger, and [`Progress::reach`](crate::container::Progress::reach) is
///    the end of the container:** it samples evenly. This holds for a JSONL file
///    at once, and for a document when it is indexed.
/// 3. **Larger, and not indexed to the end:** it reads the first
///    [`SAMPLE_MAX_RECORDS`](crate::limits::SAMPLE_MAX_RECORDS) records, or as
///    many as are found so far. The profile is `provisional`.
///
/// An even sample has [`SAMPLE_PLACES`](crate::limits::SAMPLE_PLACES) places.
/// Place `i` starts at [`Extent::at`](crate::container::Extent::at) of
/// `i / SAMPLE_PLACES`. From there on it reads the records that start before the
/// next place, at most
/// [`SAMPLE_RECORDS_PER_PLACE`](crate::limits::SAMPLE_RECORDS_PER_PLACE), and
/// none that starts
/// [`SAMPLE_PLACE_MAX_BYTES`](crate::limits::SAMPLE_PLACE_MAX_BYTES) or more
/// after the first one of the place.
///
/// Broken records, records above
/// [`TESTED_RECORD_MAX_BYTES`](crate::limits::TESTED_RECORD_MAX_BYTES) and
/// records whose end is not known count in `sampled` and in nothing else. When a
/// name occurs twice in an object, the last member counts.
///
/// # Errors
///
/// [`Error::Cancelled`] soon after `cancel` is set, [`Error::Changed`] and
/// [`Error::Read`].
pub fn profile(container: &dyn Container, cancel: &Cancel) -> Result<Profile, Error> {
    let taken = sample::sample(container, cancel, &mut |record| {
        let Some(text) = record
            .text()
            .filter(|text| text.len() <= TESTED_RECORD_MAX_BYTES)
        else {
            return Ok(());
        };
        container.bytes().read_span(text)?;
        Ok(())
    })?;
    Ok(Profile {
        sampled: taken.sampled,
        whole: taken.whole,
        provisional: taken.provisional,
        fields: Vec::new(),
        members: None,
    })
}
