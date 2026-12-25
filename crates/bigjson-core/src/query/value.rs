//! Values while a query runs (Queries reference, "Values").

use std::borrow::Cow;
use std::rc::Rc;

use super::Number;
use crate::kind::ValueKind;
use crate::span::Span;

/// A value while a query runs.
#[derive(Clone, Debug)]
pub enum Value<'a> {
    /// `undefined`.
    Missing,
    /// `null`.
    Null,
    /// `true` or `false`.
    Boolean(bool),
    /// A number that was calculated, or that the query names.
    Number(Number),
    /// A text that was made, or that the query names.
    Text(Cow<'a, str>),
    /// Any value as JSON has it, handed on as it is written.
    Json(ValueKind, Raw<'a>),
    /// A list that was made.
    List(Rc<Vec<Value<'a>>>),
    /// An object that was made. Each name once, in their order.
    Object(Rc<Vec<(Cow<'a, str>, Value<'a>)>>),
}

/// The bytes of one valid JSON value, without white space around it.
#[derive(Clone, Debug)]
pub enum Raw<'a> {
    /// A part of the record.
    Record(&'a [u8]),
    /// A part of a text that `JSON.parse` has read. The span is in its bytes.
    Parsed(Rc<str>, Span),
}

impl<'a> Raw<'a> {
    /// A value inside of this one. The span is in its bytes.
    pub(super) fn part(&self, part: Span) -> Self {
        match self {
            Self::Record(bytes) => Self::Record(&bytes[part.range()]),
            Self::Parsed(text, span) => Self::Parsed(Rc::clone(text), part.moved(span.start)),
        }
    }

    /// The value as it is written.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::Record(bytes) => bytes,
            Self::Parsed(text, span) => &text.as_bytes()[span.range()],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bytes_of_a_value() {
        let record = br#"{"a": 1.0}"#;
        assert_eq!(Raw::Record(&record[6..9]).bytes(), b"1.0");
        let text: Rc<str> = r#" ["é", 12] "#.into();
        let parsed = |start, end| Raw::Parsed(Rc::clone(&text), Span { start, end });
        assert_eq!(parsed(1, 11).bytes(), r#"["é", 12]"#.as_bytes());
        assert_eq!(parsed(2, 6).bytes(), r#""é""#.as_bytes());
        assert_eq!(parsed(8, 10).bytes(), b"12");
        for whole in [parsed(1, 11), Raw::Record(r#"["é", 12]"#.as_bytes())] {
            let part = whole.part(Span { start: 7, end: 9 });
            assert_eq!(part.bytes(), b"12");
        }
    }
}
