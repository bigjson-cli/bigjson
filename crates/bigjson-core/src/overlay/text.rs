//! Edits of one JSON text (design spec, section 10, "Spacing of a raw edit" and "Bulk
//! changes"). Nothing here knows a file. A text is never written anew: each edit is a list
//! of splices, and what they do not name stays byte for byte.

use std::fmt::Write as _;

use crate::cancel::Cancel;
use crate::error::Error;
use crate::overlay::Splice;
use crate::path::FieldPath;
use crate::scan::{JsonError, validate};

mod style;
mod walk;

/// What is done to the values that a path leads to. When a name occurs more than once in an
/// object, a path leads to the last member with it. [`Remove`](Self::Remove) and
/// [`Rename`](Self::Rename) change all of them, so that the path leads to nothing then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act<'a> {
    /// Puts this JSON in their place. A member that is not there is added at the end of
    /// its object, if there is one, spaced like the member before it. A value that differs
    /// only in spacing stays, and so do earlier members with the name.
    ///
    /// The text goes in unchecked and as it is spaced. So it must be one valid JSON value, and
    /// one that [`respaced`] has given: a line end in it would break a file of lines.
    Set(&'a [u8]),
    /// Takes out all members with the name. An item of an array stays.
    Remove,
    /// Gives all members with the name this one, unescaped, each in its place. Those that had
    /// it before go.
    Rename(&'a str),
}

/// What a bulk change does to one record. No splice when it changes nothing: also for a
/// text that is not one valid JSON value. The splices come in the order of the text and do
/// not overlap.
///
/// Of members with the same name the last one counts, as in a filter. In an object above
/// [`NESTED_INDEX_ABOVE_BYTES`](crate::limits::NESTED_INDEX_ABOVE_BYTES) a
/// [`PathStep::Key`](crate::path::PathStep::Key) leads to the first one, so this function
/// would change another member than the one that is shown. The caller must not give it a
/// record above that size.
///
/// # Errors
///
/// [`Error::Cancelled`]. [`Error::TooLarge`] when it takes more than
/// [`CURRENT_SPLICES_MAX`](crate::limits::CURRENT_SPLICES_MAX) splices, or when the different
/// texts of added members take more than
/// [`TESTED_RECORD_MAX_BYTES`](crate::limits::TESTED_RECORD_MAX_BYTES).
pub fn act(
    record: &[u8],
    path: &FieldPath,
    act: Act<'_>,
    cancel: &Cancel,
) -> Result<Vec<Splice>, Error> {
    debug_assert!(
        !matches!(act, Act::Set(text) if validate(text).is_err()),
        "the new value is not JSON"
    );
    walk::splices(record, &path.0, act, &mut |_| cancel.is_cancelled())
}

/// How a text is spaced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Style {
    /// On one line.
    Line {
        /// A space behind each `:` and `,`.
        is_wide: bool,
    },
    /// Each member and item on a line of its own.
    Pretty {
        /// What a level is indented by.
        indent: String,
        /// What stands before the first character of the line in which the text begins.
        base: String,
        /// `\n` or `\r\n`.
        line_end: &'static str,
    },
}

impl Style {
    /// That of a text. `line_start` is what stands before it on its first line, when it lies
    /// in a document; `None` for a line of a file.
    ///
    /// Only a text in which a member or an item begins a line is [`Pretty`](Self::Pretty). A
    /// single value tells nothing of the document around it: ask for the record it lies in.
    #[must_use]
    pub fn of(text: &[u8], line_start: Option<&[u8]>) -> Self {
        style::of(text, line_start)
    }
}

/// A new text in the spacing of its place. Digits and escapes stay as they are. One that would
/// be larger than [`TESTED_RECORD_MAX_BYTES`](crate::limits::TESTED_RECORD_MAX_BYTES) with an
/// indent for each level is written on one line.
///
/// # Errors
///
/// The first fault of a text that is not one valid JSON value.
pub fn respaced(text: &str, style: &Style) -> Result<Vec<u8>, JsonError> {
    style::respaced(text, style)
}

/// Whether two valid texts differ in nothing but white space outside strings.
#[must_use]
pub fn is_same_but_for_space(one: &[u8], other: &[u8]) -> bool {
    style::is_same_but_for_space(one, other)
}

/// A name as JSON text with its quotes. Only what JSON does not allow in a text is escaped.
#[must_use]
pub fn name_text(name: &str) -> String {
    let mut text = String::with_capacity(name.len() + 2);
    text.push('"');
    for character in name.chars() {
        match character {
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            '\u{8}' => text.push_str("\\b"),
            '\u{c}' => text.push_str("\\f"),
            '\n' => text.push_str("\\n"),
            '\r' => text.push_str("\\r"),
            '\t' => text.push_str("\\t"),
            control @ ..' ' => {
                let _ = write!(text, "\\u{:04x}", u32::from(control));
            }
            other => text.push(other),
        }
    }
    text.push('"');
    text
}
