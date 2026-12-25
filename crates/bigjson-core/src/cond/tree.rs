//! The syntax tree of a condition (Conditions reference, section 3).
//!
//! There is one type of node for tests and for values. A text such as `"late"`
//! is a search where a test is expected and a value where a value is expected;
//! which of the two holds is decided by the one who walks the tree.

use super::MetaField;
use super::lexer::{Arithmetic, Comparison};
use super::number::Number;
use super::pattern::Pattern;
use crate::formats::Format;
use crate::kind::ValueKind;
use crate::path::FieldStep;

/// A node. Chains of the same level are flat lists, so the tree is never deeper
/// than [`CONDITION_MAX_DEPTH`](crate::limits::CONDITION_MAX_DEPTH) allows.
#[derive(Clone, Debug)]
pub(super) enum Tree {
    /// Two or more.
    Or(Vec<Tree>),
    /// Two or more.
    And(Vec<Tree>),
    Not(Box<Tree>),
    /// The rest of a stage: true exactly where the inside is not true, so also where it is
    /// unknown. No text gives it; only `compile_chain` makes it.
    #[cfg_attr(not(test), expect(dead_code, reason = "a chain makes it"))]
    Rest(Box<Tree>),
    Compare(Comparison, Box<Tree>, Box<Tree>),
    In {
        value: Box<Tree>,
        negated: bool,
        list: Vec<Literal>,
    },
    /// `contains` and its like, but not `matches`.
    Text(TextTest, Box<Tree>, Box<Tree>),
    Matches(Box<Tree>, Box<Pattern>),
    Is {
        value: Box<Tree>,
        negated: bool,
        kind: Kind,
    },

    Literal(Literal),
    Regex(Box<Pattern>),
    Meta(MetaField),
    Path(Vec<FieldStep>),
    Call(Function, Vec<Tree>),
    /// Two or more operands of `+ -`, or of `* / %`, from left to right.
    Calculation(Box<Tree>, Vec<(Arithmetic, Tree)>),
    Negative(Box<Tree>),
    /// Parentheses.
    Group(Box<Tree>),
}

#[derive(Clone, Debug)]
pub(super) enum Literal {
    String(String),
    Number(Number),
    Boolean(bool),
    Null,
    /// A date, in milliseconds since 1970.
    Moment(i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TextTest {
    Contains,
    Icontains,
    Startswith,
    Endswith,
}

impl Tree {
    /// Whether parentheses around this node keep its value. Otherwise they give
    /// true or false (Conditions reference, section 14.2).
    pub(super) fn is_value(&self) -> bool {
        match self {
            Self::Group(inner) => inner.is_value(),
            Self::Literal(_)
            | Self::Regex(_)
            | Self::Meta(_)
            | Self::Path(_)
            | Self::Call(..)
            | Self::Calculation(..)
            | Self::Negative(_) => true,
            _ => false,
        }
    }
}

/// A word after `is` (Conditions reference, section 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Type(ValueKind),
    Integer,
    Format(Format),
    Json,
    Empty,
    Unique,
}

impl Kind {
    /// All kinds, in the order of the Conditions reference, section 6.3.
    pub(crate) const ALL: [Self; 18] = [
        Self::Type(ValueKind::String),
        Self::Type(ValueKind::Number),
        Self::Integer,
        Self::Type(ValueKind::Boolean),
        Self::Type(ValueKind::Null),
        Self::Type(ValueKind::Array),
        Self::Type(ValueKind::Object),
        Self::Format(Format::Email),
        Self::Format(Format::Uuid),
        Self::Format(Format::DateTime),
        Self::Format(Format::Date),
        Self::Format(Format::Ipv4),
        Self::Format(Format::Url),
        Self::Json,
        Self::Format(Format::Int),
        Self::Format(Format::Numeric),
        Self::Empty,
        Self::Unique,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Type(kind) => kind.name(),
            Self::Integer => "integer",
            Self::Format(format) => format.name(),
            Self::Json => "json",
            Self::Empty => "empty",
            Self::Unique => "unique",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Function {
    Exists,
    Missing,
    Len,
    Type,
    Lower,
    Upper,
    Any,
    All,
    Count,
}

impl Function {
    /// All functions, in the order of the Conditions reference, section 7.2.
    pub(super) const ALL: [Self; 9] = [
        Self::Exists,
        Self::Missing,
        Self::Len,
        Self::Type,
        Self::Lower,
        Self::Upper,
        Self::Any,
        Self::All,
        Self::Count,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Exists => "exists",
            Self::Missing => "missing",
            Self::Len => "len",
            Self::Type => "type",
            Self::Lower => "lower",
            Self::Upper => "upper",
            Self::Any => "any",
            Self::All => "all",
            Self::Count => "count",
        }
    }

    pub(super) fn arguments(self) -> &'static [&'static str] {
        match self {
            Self::Exists | Self::Missing => &["path"],
            Self::Len | Self::Type | Self::Lower | Self::Upper => &["value"],
            Self::Any | Self::All | Self::Count => &["array", "condition"],
        }
    }

    /// How it is written: `len(value)`.
    pub(super) fn signature(self) -> String {
        format!("{}({})", self.name(), self.arguments().join(", "))
    }

    /// Whether its argument must be a path and nothing else.
    pub(super) fn needs_path(self) -> bool {
        matches!(self, Self::Exists | Self::Missing)
    }

    /// Whether its second argument is tested on each item of the first.
    pub(super) fn tests_items(self) -> bool {
        matches!(self, Self::Any | Self::All | Self::Count)
    }
}

impl MetaField {
    /// All meta fields, in the order in which messages and completion list them.
    pub(super) const ALL: [Self; 5] = [Self::Line, Self::Bytes, Self::Valid, Self::Raw, Self::Key];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Line => "$line",
            Self::Bytes => "$bytes",
            Self::Valid => "$valid",
            Self::Raw => "$raw",
            Self::Key => "$key",
        }
    }
}
