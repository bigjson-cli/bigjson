//! Conditions, the filter language: compiling a condition, testing records with
//! it, and analysing its text for the editor.
//!
//! The Conditions reference
//! (`docs/superpowers/specs/2026-12-23-bigjson-conditions-reference.md`) defines
//! the language. Its section 14 wins over the others.

mod chain;
mod columns;
mod complete;
mod eval;
mod facts;
mod fan;
mod figures;
mod form;
pub(crate) mod inside;
mod lexer;
mod moment;
mod needs;
mod number;
mod outside;
mod parser;
mod pattern;
#[cfg(test)]
mod plain;
mod program;
#[cfg(test)]
mod property_tests;
mod search;
#[cfg(test)]
mod stand_in;
mod tree;
mod value;
mod watch;

use std::cmp::Ordering;
use std::sync::LazyLock;

use bigjson_text::Text;

use crate::cancel::Cancel;
use crate::error::{Error, ErrorCode};
use crate::kind::ContainerKind;
use crate::path::FieldPath;
use crate::profile::Profile;
use crate::truth::Truth;
use outside::{Core, Outside};

pub use chain::{ChainError, Link, SearchIn, compile_chain, joined_text};
pub use columns::{ChunkColumns, Decided, Plan, field_path};
pub(crate) use complete::{
    About, KnownName, Shape, Surroundings, complete_within, quoted, share_text, type_name,
};
pub(crate) use figures::figures;
pub use form::{Form, Operand, OperandKind, Part};
pub(crate) use lexer::Arithmetic;
pub use number::Number;
pub(crate) use pattern::Pattern;
pub use pattern::is_too_long;
pub(crate) use search::Searches;
pub(crate) use tree::Kind;
pub(crate) use value::Val;
pub(crate) use watch::Watch;

/// The stack of a thread that compiles, analyses or tests conditions.
///
/// The worst condition fits into half of it, also in a debug build.
pub const STACK_BYTES: usize = 4 * 1024 * 1024;

/// A part of the text of a condition, in UTF-16 units from its start, as
/// JavaScript counts. The column that the user sees is `start + 1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextSpan {
    /// The first unit.
    pub start: usize,
    /// The one after the last. Equal to `start` when there is nothing to mark,
    /// at the end of the text.
    pub end: usize,
}

/// Why a condition does not compile: the first error by the rules of the
/// Conditions reference, section 12. The text of the error is its message,
/// worded as there.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ConditionError {
    /// The text is not a condition.
    #[error("{message}")]
    Syntax {
        /// The sentence for the user.
        message: Text,
        /// What to underline.
        span: TextSpan,
    },
    /// A regular expression in it is refused: every message of the Conditions
    /// reference, section 14.5. `Missing closing "/"` is a `Syntax` error.
    #[error("{message}")]
    Pattern {
        /// The sentence for the user.
        message: Text,
        /// The whole literal, with its flags.
        span: TextSpan,
    },
}

impl ConditionError {
    /// The code for the protocol: `filter` or `regex`.
    #[must_use]
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::Syntax { .. } => ErrorCode::Filter,
            Self::Pattern { .. } => ErrorCode::Regex,
        }
    }

    /// What to underline.
    #[must_use]
    pub fn span(&self) -> TextSpan {
        match self {
            Self::Syntax { span, .. } | Self::Pattern { span, .. } => *span,
        }
    }
}

/// A compiled condition. Several threads can test records with it at once.
pub struct Condition {
    program: program::Program<<Core as Outside>::Picker>,
    reads: Reads,
    highlights: Vec<Highlight>,
    needs: needs::Needs,
}

/// A field of the record itself, not of its content (Conditions reference,
/// section 8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MetaField {
    /// `$line`.
    Line,
    /// `$bytes`.
    Bytes,
    /// `$valid`.
    Valid,
    /// `$raw`, and also every text search outside `any`, `all` and `count`.
    Raw,
    /// `$key`, and also the search of the page.
    Key,
}

/// What a condition looks at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reads {
    /// The fields, each once, in the order in which the text names them first.
    /// Inside `any`, `all` and `count` the path of the array and
    /// [`FieldStep::Each`](crate::path::FieldStep::Each) are put in front:
    /// `any(items, price > 1)` reads `items` and `items[].price`. `.` is the
    /// path without steps, or `items[]` inside such a call.
    ///
    /// When this is empty, no result depends on the fields of a record.
    ///
    /// At most 1,000 fields, with paths of at most 1 MiB. See
    /// [`more`](Self::more).
    pub fields: Vec<FieldPath>,
    /// The meta fields, each once, in the order of [`MetaField`].
    pub meta: Vec<MetaField>,
    /// `fields` was cut: the condition reads more than are listed.
    ///
    /// A caller must look at it before it draws anything from a field that is
    /// not in `fields`. When it is true, any field can matter: a change of any
    /// value can change the result, and a message must not name `fields` as all
    /// that is read. It is only about fields: `meta` is always whole.
    pub more: bool,
}

/// A text that the view marks in the records it shows (Conditions reference,
/// section 9, "Highlighting").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Highlight {
    /// A plain text.
    Text {
        /// The text, with its escapes decoded.
        text: String,
        /// Whether case is ignored: true for `icontains`.
        ignore_case: bool,
    },
    /// A regular expression.
    Pattern {
        /// What stands between the slashes, as it was typed.
        pattern: String,
        /// The flags, as they were typed.
        flags: String,
    },
}

/// The result of [`Condition::test_within`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tested {
    /// The result of the condition.
    pub truth: Truth,
    /// Whether the text is one valid JSON value. `None` when the condition did
    /// not need to know.
    pub valid: Option<bool>,
}

/// A record to test.
#[derive(Clone, Copy, Debug)]
pub struct Subject<'a> {
    /// What the record says.
    pub content: Content<'a>,
    /// `$line`: its number, from 1. `None` when it has none, as an inserted
    /// record; `$line` is then missing. A caller that knows only an estimate
    /// must not test a condition that reads [`MetaField::Line`].
    pub number: Option<u64>,
    /// `$key`: the name of the member as text, in an object container. `None`
    /// in a list; `$key` is then missing.
    pub key: Option<&'a str>,
}

/// The content of a record to test.
#[derive(Clone, Copy, Debug)]
pub enum Content<'a> {
    /// The text of the record as it looks now: without its line end, and for a
    /// member only its value. It need not be valid JSON or UTF-8. `$bytes` is
    /// its length.
    Text(&'a [u8]),
    /// The record is above
    /// [`TESTED_RECORD_MAX_BYTES`](crate::limits::TESTED_RECORD_MAX_BYTES) and
    /// was not read. Every test is unknown, also one on literals only, except
    /// those on `$line`, `$bytes` and `$key` without a path, `$valid`, `$raw` or
    /// a text search in them, and the search of the page when the key has its text.
    TooLarge {
        /// `$bytes`: the size of its text.
        bytes: u64,
    },
}

/// Compiles a condition.
///
/// A thread that compiles, analyses or tests conditions has a stack of
/// [`STACK_BYTES`], because a condition can be nested 200 levels deep.
///
/// The memory that this needs grows with the length of the text and not faster,
/// whatever the text is. The worst that was measured is about 470 bytes for each
/// byte of the text, with `any(., a + b + c + …)` on 33 names, over and over.
/// Up to 10 MiB for each of at most 100 regular expressions come on top, and
/// about as much again for one that searches long texts. So a caller sets a limit
/// for the length.
///
/// # Errors
///
/// The first error in the text. A text that is empty or only white space is an
/// error too: the caller treats it as "no filter" and does not call this.
pub fn compile(text: &str) -> Result<Condition, ConditionError> {
    let tree = parse::<Core>(text)?;
    let (reads, highlights) = facts::facts(&tree);
    Ok(Condition {
        program: program::program::<Core>(&tree),
        reads,
        highlights,
        needs: needs::Needs::new(&tree),
    })
}

fn parse<O: Outside>(text: &str) -> Result<tree::Tree, ConditionError> {
    parser::parse(text, &lexer::tokens(text), O::DAY_EXISTS)
        .map_err(|mistake| mistake.into_error(text))
}

/// The signal of a test that nobody stops.
static NEVER: LazyLock<Cancel> = LazyLock::new(Cancel::new);

impl Condition {
    /// Tests one record. It never fails: a test that cannot be answered is
    /// [`Truth::Unknown`], by the rules of the Conditions reference, section 11.
    ///
    /// The text is checked to be one valid JSON value, and the fields are picked
    /// out, in the same pass. A text that is not valid makes every test that
    /// reads a field unknown, and `$valid` false. The check is left out when the
    /// condition reads neither a field nor `$valid`.
    #[must_use]
    pub fn test(&self, subject: &Subject<'_>) -> Truth {
        let tested = self.test_within(subject, &NEVER);
        tested.expect("nothing sets the signal").truth
    }

    /// The same, and it can be stopped. It also tells whether the text is valid.
    ///
    /// The signal is asked at least once
    ///
    /// - for every [`CHUNK_BYTES`](crate::limits::CHUNK_BYTES) of JSON that are
    ///   read, also inside one value,
    /// - for every 4,096 pairs of values that are compared or calculated,
    /// - before each operation on a text of that size, and for every
    ///   `CHUNK_BYTES` that such operations on shorter texts go through together,
    ///
    /// - in a search with a regular expression, after work that was measured to
    ///   take about a tenth of a second at most, however slow the expression is.
    ///
    /// Any other single operation on one text is not interrupted. To decode or
    /// compare a text, to look for another one in it, and to change its case,
    /// takes at most a fraction of a second for the largest record.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`] when `cancel` is set, as soon as the signal is asked
    /// again. It never fails in another way.
    pub fn test_within(&self, subject: &Subject<'_>, cancel: &Cancel) -> Result<Tested, Error> {
        eval::test::<Core>(&self.program, subject, cancel)
    }

    /// Whether a record with this text surely does not match, found without
    /// reading it as JSON. `false` says nothing. A text with a backslash always
    /// gives `false`.
    ///
    /// `text` is that of [`Content::Text`].
    #[must_use]
    pub fn cannot_match(&self, text: &[u8]) -> bool {
        self.needs.are_missing(text)
    }

    /// What the condition looks at.
    #[must_use]
    pub fn reads(&self) -> &Reads {
        &self.reads
    }

    /// The texts to mark in the view, in the order of the condition.
    #[must_use]
    pub fn highlights(&self) -> &[Highlight] {
        &self.highlights
    }
}

// What queries get of conditions: the functions of `value` and `eval` with the real
// modules filled in.

/// Whether two values are equal by `==`. Both have been [read](Val::read).
pub(crate) fn equal(a: &Val<'_>, b: &Val<'_>, watch: &Watch<'_>) -> bool {
    value::equal::<Core>(a, b, watch)
}

/// Which of two values is larger. `None` when they have no order. Both have been
/// [read](Val::read).
pub(crate) fn order(a: &Val<'_>, b: &Val<'_>, watch: &Watch<'_>) -> Option<Ordering> {
    value::order::<Core>(a, b, watch)
}

/// Whether a value is of a kind, as `is` tests it.
pub(crate) fn is_of_kind(val: &Val<'_>, kind: Kind, watch: &Watch<'_>) -> bool {
    eval::is_kind::<Core>(val, kind, watch)
}

/// Whether no two items of an array are equal, as `unique` tests it: `false` for any other
/// value. The answer is wrong when the watch says "stop" meanwhile.
pub(crate) fn is_unique(array: &Val<'_>, watch: &Watch<'_>) -> bool {
    value::is_unique::<Core>(array, watch)
}

/// What the editor needs to know about a text that is being typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Analysis {
    /// The tokens in the order of the text. They do not overlap. White space
    /// between them belongs to none.
    pub tokens: Vec<Token>,
    /// What [`compile`] would answer. `None` when the text compiles, and when it
    /// is empty or only white space.
    pub error: Option<ConditionError>,
    /// What can be put in at the cursor, best first.
    pub completions: Vec<Completion>,
}

/// A piece of the text with one colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    /// Where it is.
    pub span: TextSpan,
    /// What it is.
    pub kind: TokenKind,
}

/// Kinds of tokens, as the preview tells them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TokenKind {
    /// A word that is a field name.
    Field,
    /// A `.` of a path.
    Dot,
    /// A name with `$`.
    Meta,
    /// The name of a function.
    Function,
    /// `and`, `or`, `not`, `in`, `is`, `contains` and the like, also written
    /// `&&`, `||` and `!`.
    Keyword,
    /// A word after `is` or `is not`, whether it is a known kind or not.
    Kind,
    /// `true` or `false`.
    Boolean,
    /// `null`.
    Null,
    /// A text in quotes, also as a part of a path.
    String,
    /// A number.
    Number,
    /// A date literal.
    Date,
    /// A regular expression with its flags.
    Regex,
    /// A comparison (`==`, `=`, `!=`, `>`, `>=`, `<`, `<=`) or an operator of
    /// arithmetic (`+`, `-`, `*`, `/`, `%`).
    Operator,
    /// `(`, `)`, `[`, `]`, `,`, and the `*` of `[*]`.
    Punctuation,
    /// The name of a value in a query, such as `r`. Not in a condition.
    Name,
    /// A comment in a query. Not in a condition.
    Comment,
    /// A piece that cannot be read. Its span is that of the error.
    Error,
}

/// One offer of the completion (Conditions reference, section 13).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    /// What the list shows.
    pub label: String,
    /// What kind of thing it is.
    pub kind: CompletionKind,
    /// The note at the right. It may be empty.
    pub detail: String,
    /// The text to put in.
    pub insert: String,
    /// The part of the text that `insert` replaces. Empty at the cursor when
    /// nothing is replaced.
    pub replace: TextSpan,
}

/// Kinds of completions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CompletionKind {
    /// `field`.
    Field,
    /// `function`.
    Function,
    /// `record`: a meta field.
    Record,
    /// `operator`, also `and` and `or`.
    Operator,
    /// `value`.
    Value,
    /// `type`: a word after `is`.
    Type,
    /// `method`: of a value in a query. Not in a condition.
    Method,
    /// `query`: a whole one. Not in a condition.
    Query,
}

/// Analyses a text for the editor. It never fails.
///
/// `cursor` is in UTF-16 units. Past the end it counts as the end, and between
/// the two halves of a character as the place before that character. Only the
/// text before it decides the completions; tokens and the error are those of the
/// whole text.
///
/// `container` decides whether `$key` is offered. Without a `profile`, no fields
/// and no values from the file are offered; everything else is.
///
/// Shares in `detail` are written with `≈`, except 100%, and except all shares of
/// a profile that is [`whole`](Profile::whole).
#[must_use]
pub fn analyze(
    text: &str,
    cursor: usize,
    container: ContainerKind,
    profile: Option<&Profile>,
) -> Analysis {
    analyze_with::<Core>(text, cursor, container, profile)
}

fn analyze_with<O: Outside>(
    text: &str,
    cursor: usize,
    container: ContainerKind,
    profile: Option<&Profile>,
) -> Analysis {
    let tokens = lexer::tokens(text);
    let error = if tokens.is_empty() {
        None
    } else {
        let parsed = parser::parse(text, &tokens, O::DAY_EXISTS);
        parsed.err().map(|mistake| mistake.into_error(text))
    };
    Analysis {
        tokens: colours(text, &tokens),
        error,
        completions: complete::complete(&text[..byte_at(text, cursor)], container, profile),
    }
}

/// The form of a condition: levels of `and` and `or`, with one test in each row. `None`: it
/// does not compile, or has more than
/// [`FORM_NODES_MAX`](crate::limits::FORM_NODES_MAX) nodes.
///
/// Like compiling, this needs a stack of [`STACK_BYTES`].
#[must_use]
pub fn form(text: &str) -> Option<Form> {
    let tokens = lexer::tokens(text);
    parser::parse(text, &tokens, Core::DAY_EXISTS).ok()?;
    let units = colours(text, &tokens)
        .into_iter()
        .map(|token| token.span)
        .collect();
    form::form(&tokens, units)
}

/// The place of a cursor in bytes.
fn byte_at(text: &str, cursor: usize) -> usize {
    let mut units = 0;
    let after = text.char_indices().find(|(_, character)| {
        units += character.len_utf16();
        units > cursor
    });
    after.map_or(text.len(), |(at, _)| at)
}

/// The tokens for the editor, with their places in UTF-16 units.
fn colours(text: &str, tokens: &[lexer::Lexeme]) -> Vec<Token> {
    let mut units = 0;
    let mut at = 0;
    let mut units_to = |end: usize| {
        units += text[at..end].encode_utf16().count();
        at = end;
        units
    };
    tokens
        .iter()
        .map(|token| Token {
            span: TextSpan {
                start: units_to(token.start),
                end: units_to(token.end),
            },
            kind: token.kind.colour(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::ValueKind;

    /// `a == b`, `a < b` and `a is kind`, as a condition and through what queries get.
    #[test]
    fn what_queries_get_works_as_in_conditions() {
        let watch = Watch::new(&NEVER);
        let json = |text: &'static str| {
            let kind = match text.as_bytes()[0] {
                b'"' => ValueKind::String,
                b'[' => ValueKind::Array,
                b'{' => ValueKind::Object,
                b't' | b'f' => ValueKind::Boolean,
                b'n' => ValueKind::Null,
                _ => ValueKind::Number,
            };
            Val::Json(kind, text.as_bytes())
        };
        let texts = [
            "1",
            "1.0",
            "2",
            "1e400",
            "1e500",
            "9007199254740993",
            "\"a\"",
            "\"\\u0061\"",
            "\"b\"",
            "\"\"",
            "\"12\"",
            "\"2026-12-25\"",
            "true",
            "false",
            "null",
            "[]",
            "[1,1]",
            "[1.0,2]",
            "{}",
            r#"{"a":1,"b":2}"#,
            r#"{"b":2,"a":1.0}"#,
        ];
        let holds = |condition: &str, record: &str| {
            let subject = Subject {
                content: Content::Text(record.as_bytes()),
                number: None,
                key: None,
            };
            let condition = compile(condition).expect("it compiles");
            condition.test(&subject) == Truth::True
        };
        for a in texts {
            for b in texts {
                let record = format!(r#"{{"a":{a},"b":{b}}}"#);
                let (left, right) = (json(a).read::<Core>(&watch), json(b).read::<Core>(&watch));
                let is_equal = equal(&left, &right, &watch);
                assert_eq!(is_equal, holds("a == b", &record), "{record}");
                let is_less = order(&left, &right, &watch) == Some(Ordering::Less);
                assert_eq!(is_less, holds("a < b", &record), "{record}");
            }
            for kind in Kind::ALL {
                let record = format!(r#"{{"a":{a}}}"#);
                let test = format!("a is {}", kind.name());
                let is_kind = is_of_kind(&json(a), kind, &watch);
                assert_eq!(is_kind, holds(&test, &record), "{a}: {test}");
            }
        }
        assert!(!equal(&Val::Missing, &Val::Missing, &watch));
        assert!(!is_of_kind(&Val::Missing, Kind::Empty, &watch));
    }

    #[test]
    fn a_share_says_whether_it_is_exact() {
        assert_eq!(share_text(0.5, true), "50%");
        assert_eq!(share_text(0.5, false), "≈50%");
        assert_eq!(share_text(1.0, false), "100%");
        assert_eq!(
            (complete::percent(0.0312), quoted("a\"\n")),
            ("3.1%".to_owned(), r#""a\"\n""#.to_owned())
        );
    }
}
