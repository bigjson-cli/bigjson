//! Paths: to a value, to a container, and to a field in many records.

use std::fmt;
use std::sync::LazyLock;

use regex::Regex;

use crate::record::RecordId;

/// One step from a value to a value inside it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PathStep {
    /// To the member with this name, after decoding escapes.
    ///
    /// When the name occurs twice in the object, the step leads to the last
    /// member with it. There is one exception: in an object whose text is larger
    /// than [`NESTED_INDEX_ABOVE_BYTES`](crate::limits::NESTED_INDEX_ABOVE_BYTES)
    /// it leads to the first one. The text of an object is everything from `{`
    /// to `}`, both included. So the rule depends only on the bytes of the file,
    /// never on how far an index is, and a path always means the same value.
    ///
    /// To find the member, read the object from its start. If it ends within the
    /// limit, the last member with the name counts. If it does not, the first
    /// one counts, and reading goes on past the limit only while no member with
    /// the name was seen.
    ///
    /// A path and a filter, which always takes the last member, never disagree
    /// about a record that both can read: a record above
    /// [`TESTED_RECORD_MAX_BYTES`](crate::limits::TESTED_RECORD_MAX_BYTES) is
    /// not tested, and that limit is not above the other one.
    Key(String),
    /// To the item of an array at this position, from 0.
    Position(u64),
}

/// The way from a file down to a container (design spec, section 5, "Container
/// path"). Keys are the names in the opened file, before pending changes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum ContainerPath {
    /// The file itself: `[]`.
    #[default]
    File,
    /// A container in a record of the file: `["8421376", "items", 3]`.
    Inside {
        /// The offset of that record. It is always a record of the file,
        /// because a record that exists only in memory cannot be zoomed into.
        record: u64,
        /// The steps from the value of the record to the container. Empty when
        /// that value is the container.
        steps: Vec<PathStep>,
    },
}

impl ContainerPath {
    /// The path to the value of a record, or to a value inside it. `None` for
    /// an inserted record: it cannot be zoomed into before Save.
    #[must_use]
    pub fn inside(record: RecordId, steps: Vec<PathStep>) -> Option<Self> {
        record
            .file_offset()
            .map(|record| Self::Inside { record, steps })
    }
}

/// One step of a [`FieldPath`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FieldStep {
    /// The member with this name.
    Key(String),
    /// The item at this position. A negative one counts from the end: -1 is the
    /// last item.
    Position(i64),
    /// Every item: `[*]` or `[]`.
    Each,
}

/// A path as the filter language writes it. It names a field in every record,
/// while [`PathStep`]s lead to one value of one record. Without steps it is the
/// record itself.
///
/// `Display` writes the canonical text: `user.email`, `items[].price`,
/// `items[0]`, `."user-agent"`, `.` for the record itself. A name that is not a
/// word is quoted. A keyword at the start gets a dot: `.and`. So does a bracket
/// there, because a path does not begin with one: `.[].price`. The profile, the
/// completions and the messages all use this one form.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FieldPath(pub Vec<FieldStep>);

/// Words that are not field names at the start of a path (Conditions reference,
/// section 2.1).
const RESERVED: [&str; 13] = [
    "and",
    "or",
    "not",
    "in",
    "is",
    "contains",
    "icontains",
    "startswith",
    "endswith",
    "matches",
    "true",
    "false",
    "null",
];

/// A word of the filter language (Conditions reference, section 2.1).
static WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\p{L}_][\p{L}\p{N}_]*$").expect("the expression is valid"));

impl fmt::Display for FieldPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return f.write_str(".");
        }
        if !matches!(self.0[0], FieldStep::Key(_)) {
            f.write_str(".")?;
        }
        for (at, step) in self.0.iter().enumerate() {
            match step {
                FieldStep::Each => f.write_str("[]")?,
                FieldStep::Position(position) => write!(f, "[{position}]")?,
                FieldStep::Key(name) if !WORD.is_match(name) => write_quoted(f, name)?,
                FieldStep::Key(name) if at > 0 || is_reserved(name) => write!(f, ".{name}")?,
                FieldStep::Key(name) => f.write_str(name)?,
            }
        }
        Ok(())
    }
}

fn is_reserved(name: &str) -> bool {
    RESERVED.iter().any(|word| word.eq_ignore_ascii_case(name))
}

/// Writes `."name"` with the escapes of JSON.
fn write_quoted(f: &mut fmt::Formatter<'_>, name: &str) -> fmt::Result {
    f.write_str(".\"")?;
    for character in name.chars() {
        match character {
            '"' => f.write_str("\\\"")?,
            '\\' => f.write_str("\\\\")?,
            '\n' => f.write_str("\\n")?,
            '\r' => f.write_str("\\r")?,
            '\t' => f.write_str("\\t")?,
            control if control < ' ' => write!(f, "\\u{:04x}", u32::from(control))?,
            other => write!(f, "{other}")?,
        }
    }
    f.write_str("\"")
}
