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
    /// The search of the page, in any letter case: its text, and what finds it in the record
    /// or in the key of a member. No text gives it; only `compile_chain` makes it.
    Seen(String, Box<Pattern>),
    /// The same in one value.
    SeenIn(Box<SeenIn>),
    Meta(MetaField),
    Item(ItemField),
    Path(Origin, Vec<FieldStep>),
    Call(Function, Vec<Tree>),
    /// Two or more operands of `+ -`, or of `* / %`, from left to right.
    Calculation(Box<Tree>, Vec<(Arithmetic, Tree)>),
    Negative(Box<Tree>),
    /// Parentheses.
    Group(Box<Tree>),
}

/// The search of the page in what a path leads to.
#[derive(Clone, Debug)]
pub(super) struct SeenIn {
    pub(super) text: String,
    pub(super) pattern: Pattern,
    /// Only in the members with this key.
    pub(super) key: Option<String>,
    /// A [`Tree::Path`] from the record on.
    pub(super) value: Tree,
}

/// Where a path begins.
#[derive(Clone, Debug)]
pub(super) enum Origin {
    /// At the record, or at the item of the innermost [`Function::goes_over_items`].
    Item,
    /// `$record`, where that is not the same. The parser gives [`Item`](Self::Item)
    /// everywhere else.
    Record,
    /// One of the names that a query has around the condition, by its place among them.
    Name(usize),
    /// A call of `json`. The path has steps, otherwise it is only the call.
    Json(Box<Tree>),
}

/// What is known of an item beside its value (Conditions reference, section 8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ItemField {
    /// `$index`.
    Index,
    /// `$name`.
    Name,
}

impl ItemField {
    pub(super) const ALL: [Self; 2] = [Self::Index, Self::Name];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Index => "$index",
            Self::Name => "$name",
        }
    }
}

/// The record in a path: the one name with a `$` that can have steps.
pub(super) const RECORD: &str = "$record";

/// All names with a `$`, in the order in which messages list them.
pub(super) fn dollar_names() -> impl Iterator<Item = &'static str> {
    let meta = MetaField::ALL.into_iter().map(MetaField::name);
    let item = ItemField::ALL.into_iter().map(ItemField::name);
    meta.chain([RECORD]).chain(item)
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
    /// Whether `exists` and `missing` take it. In parentheses it is none.
    pub(super) fn is_path(&self) -> bool {
        matches!(self, Self::Path(..) | Self::Call(Function::Json, _))
    }

    /// Whether parentheses around this node keep its value. Otherwise they give
    /// true or false (Conditions reference, section 14.2).
    pub(super) fn is_value(&self) -> bool {
        match self {
            Self::Group(inner) => inner.is_value(),
            Self::Literal(_)
            | Self::Regex(_)
            | Self::Meta(_)
            | Self::Item(_)
            | Self::Path(..)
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
    Sum,
    Number,
    Text,
    Json,
}

impl Function {
    /// All functions, in the order of the Conditions reference, section 7.2.
    pub(super) const ALL: [Self; 13] = [
        Self::Exists,
        Self::Missing,
        Self::Len,
        Self::Type,
        Self::Lower,
        Self::Upper,
        Self::Any,
        Self::All,
        Self::Count,
        Self::Sum,
        Self::Number,
        Self::Text,
        Self::Json,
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
            Self::Sum => "sum",
            Self::Number => "number",
            Self::Text => "text",
            Self::Json => "json",
        }
    }

    pub(super) fn arguments(self) -> &'static [&'static str] {
        match self {
            Self::Exists | Self::Missing => &["path"],
            Self::Len
            | Self::Type
            | Self::Lower
            | Self::Upper
            | Self::Number
            | Self::Text
            | Self::Json => &["value"],
            Self::Any | Self::All | Self::Count => &["array", "condition"],
            Self::Sum => &["array", "value"],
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

    /// Whether its second argument is worked out for each item of the first.
    pub(super) fn goes_over_items(self) -> bool {
        matches!(self, Self::Any | Self::All | Self::Count | Self::Sum)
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
