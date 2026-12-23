//! The JSON scanner over bytes in memory.
//!
//! It never builds a value. It answers with spans into the text that it was
//! given, and spans here always count from the start of that text. It accepts
//! exactly the JSON of RFC 8259, in UTF-8. Nesting has no limit, so it must not
//! use the call stack for it.
//!
//! White space around a value is allowed everywhere: space, tab, line feed and
//! carriage return.
//!
//! Texts here fit in memory. Values larger than that are the business of
//! [`doc`](crate::doc).

use std::borrow::Cow;

use crate::kind::ValueKind;
use crate::path::PathStep;
use crate::span::Span;

pub(crate) mod machine;
mod names;
mod pick;
pub(crate) mod text;

use machine::{Machine, Step};
use pick::Tree;

/// Why a text is not one valid JSON value. The text of each is the reason that
/// the user sees beside a broken record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum JsonFault {
    /// Nothing but white space.
    #[error("empty line")]
    Empty,
    /// Bytes that are not UTF-8, anywhere in the text.
    #[error("not valid UTF-8")]
    NotUtf8,
    /// The text ends inside the value. That includes the inside of a character
    /// of several bytes: more text could still make the value valid.
    #[error("the value is not complete")]
    Incomplete,
    /// A character that cannot stand here. Also a number or a word that is not
    /// written as JSON asks: `01`, `+1`, `True`.
    #[error("unexpected character")]
    Unexpected,
    /// A backslash in a string that starts no escape of JSON.
    #[error("escape that JSON does not allow")]
    Escape,
    /// A control character inside a string, such as a line break.
    #[error("control character in a string")]
    Control,
    /// More text after the end of the value.
    #[error("text after the end of the value")]
    Trailing,
}

/// The first fault in a text, and where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
#[error("{fault}")]
pub struct JsonError {
    /// What is wrong.
    pub fault: JsonFault,
    /// Offset of the first byte that does not fit. For `Empty` and
    /// `Incomplete` it is the length of the text. For `Escape` it is the
    /// backslash.
    pub offset: u64,
}

/// Whether a record is one valid JSON value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Validity {
    /// It is.
    Valid,
    /// It is not, with the reason. The offset counts from the start of the
    /// record's text.
    Broken(JsonError),
    /// Nobody has looked yet, because the record is large.
    Unchecked,
}

/// Where a value lies in a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Value {
    /// Its bytes, without white space around it. A string includes its quotes.
    pub span: Span,
    /// Its type.
    pub kind: ValueKind,
}

/// Checks that `text` is one valid JSON value and says where it lies.
///
/// # Errors
///
/// The first fault from the start of the text. When a byte sequence that is not
/// UTF-8 stands at the same place as another fault, it is
/// [`JsonFault::NotUtf8`].
pub fn validate(text: &[u8]) -> Result<Value, JsonError> {
    let mut machine = Machine::strict(0);
    let mut value = Value {
        span: Span::default(),
        kind: ValueKind::Null,
    };
    loop {
        match machine.next(text, 0, true) {
            Step::Start { at, kind, depth: 0 } => {
                value.kind = kind;
                value.span.start = at;
            }
            Step::End { at, depth: 0 } => value.span.end = at,
            Step::Done => return Ok(value),
            Step::Fault(error) => return Err(error),
            _ => {}
        }
    }
}

/// Checks records and picks the same values out of each, in one pass over the
/// text. Made once for a condition and used for every record, by several
/// threads at once.
///
/// It is for texts up to
/// [`TESTED_RECORD_MAX_BYTES`](crate::limits::TESTED_RECORD_MAX_BYTES), so the
/// exception for large objects at [`PathStep::Key`] never applies here.
pub struct Picker {
    tree: Tree,
}

impl Picker {
    /// A picker for these paths. A path without steps picks the whole value.
    /// The same path may occur twice, and one path may lead into another.
    #[must_use]
    pub fn new(paths: &[Vec<PathStep>]) -> Self {
        Self {
            tree: Tree::new(paths),
        }
    }

    /// Checks `text` as [`validate`] does and puts one entry for each path into
    /// `found`, in the order of [`new`](Self::new). What `found` held before is
    /// removed, so one vector serves for many records.
    ///
    /// An entry is `None` when the path leads to nothing: the member does not
    /// exist, the position is past the last item, or a step meets a value of
    /// another type. When a name occurs twice in an object, the last member
    /// counts, also when the rest of the path leads to nothing there. Names are
    /// compared after decoding escapes.
    ///
    /// # Errors
    ///
    /// As [`validate`]. `found` is then empty.
    pub fn pick(&self, text: &[u8], found: &mut Vec<Option<Value>>) -> Result<(), JsonError> {
        self.tree.pick(text, found)
    }
}

/// One item of an array or one member of an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Child {
    /// The name of a member with its quotes, as it is written; `None` for an
    /// item. [`decode_string`] turns it into text.
    pub key: Option<Span>,
    /// The value.
    pub value: Value,
}

/// The children of the array or object in `text`, in the order of the text.
/// Members with the same name are all listed. A value that is neither an array
/// nor an object has no children.
///
/// `text` may have white space around the value. It is checked on the way: the
/// iterator gives the first fault as its last element. After a text that
/// [`validate`] accepts there is never a fault.
#[must_use]
pub fn children(text: &[u8]) -> Children<'_> {
    Children {
        text,
        machine: Machine::strict(0),
        done: false,
    }
}

/// The iterator of [`children`]. It reads the text as it goes and keeps no list.
pub struct Children<'a> {
    text: &'a [u8],
    machine: Machine,
    done: bool,
}

impl Iterator for Children<'_> {
    type Item = Result<Child, JsonError>;

    fn next(&mut self) -> Option<Self::Item> {
        let mut key = None;
        let mut value = Value {
            span: Span::default(),
            kind: ValueKind::Null,
        };
        while !self.done {
            match self.machine.next(self.text, 0, true) {
                Step::Key { span, depth: 1 } => key = Some(span),
                Step::Start { at, kind, depth: 1 } => {
                    value.kind = kind;
                    value.span.start = at;
                }
                Step::End { at, depth: 1 } => {
                    value.span.end = at;
                    return Some(Ok(Child { key, value }));
                }
                Step::Done => self.done = true,
                Step::Fault(error) => {
                    self.done = true;
                    return Some(Err(error));
                }
                _ => {}
            }
        }
        None
    }
}

/// The text that a JSON string stands for. `literal` is the string with its
/// quotes, as a span of this module gives it. Borrowed when there is no escape.
///
/// Half of a surrogate pair, such as `\ud800` alone, is read as U+FFFD
/// (Conditions reference, section 14.6).
///
/// # Panics
///
/// May panic, or give any text, when `literal` is not a valid JSON string.
#[must_use]
pub fn decode_string(literal: &[u8]) -> Cow<'_, str> {
    text::decode_string(literal)
}

/// The one-line text of a record (design spec, section 6, "How much of a record
/// is sent").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OneLine {
    /// At most [`ONE_LINE_MAX_BYTES`](crate::limits::ONE_LINE_MAX_BYTES), and
    /// never a line break.
    pub text: String,
    /// Whether `text` leaves out something at the end other than white space.
    pub cut: bool,
}

/// How [`one_line`] treats white space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Spacing {
    /// Leaves out white space outside strings. For JSON.
    Remove,
    /// Keeps every character, but writes each line break (`\r\n`, `\n` or `\r`)
    /// as one space. For a text that is not JSON.
    Keep,
}

/// Makes the one-line text of a record. `text` may be the first part of a
/// longer record; the caller then sets `cut` itself.
///
/// Everything but white space stays as written: digits, escapes, the order of
/// members. A byte sequence that is not UTF-8 becomes `�` (U+FFFD). The text is
/// cut between two characters, never inside one. It never fails, whatever the
/// bytes are.
#[must_use]
pub fn one_line(text: &[u8], spacing: Spacing) -> OneLine {
    text::one_line(text, spacing)
}
