//! Queries: what an export makes of each record (design spec, section 11a). A query is
//! read once, looked at for its columns, and run on one record at a time.
//!
//! The Queries reference
//! (`docs/superpowers/specs/2026-12-25-bigjson-queries-reference.md`) defines the
//! language.
//!
//! `lexer` cuts a text into tokens, `parser` makes a tree of them, and `columns` finds the
//! columns of a table in it. `run` runs it on a record, and `outputs` writes what it gives.

mod analysis;
mod columns;
mod hint;
mod lexer;
mod outputs;
mod parser;
mod run;
mod tree;
mod value;

use std::sync::OnceLock;

use bigjson_text::{Text, queries};

use crate::error::ErrorCode;
use crate::limits::QUERY_MAX_BYTES;
use tree::Tree;

pub use self::analysis::{Analysis, analyze, from_fields};
pub use self::columns::TableColumn;
pub use self::outputs::Outputs;
pub use self::run::Ran;
pub use self::value::{Raw, Value};
pub use crate::cond::{Completion, CompletionKind, Number, TextSpan, Token, TokenKind};

/// Why a text is no query. The text of the error is its message, without the place.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct QueryError {
    /// The sentence for the user.
    pub message: Text,
    /// What to underline, in UTF-16 units. `None` when the error is about no place.
    pub span: Option<TextSpan>,
}

impl QueryError {
    /// The code for the protocol: `query`.
    #[must_use]
    pub fn code(&self) -> ErrorCode {
        ErrorCode::Query
    }
}

/// A query that was read. Several threads can run it at once.
pub struct Query {
    tree: Tree,
    /// The name of the step that tells the columns of a table.
    deciding: TextSpan,
    needs_whole_record: bool,
    needs_number: bool,
    /// Made by the first run: the editor reads a query at each key, and runs none.
    prepared: OnceLock<run::Prepared>,
}

/// Reads a query. Needs the stack of [`STACK_BYTES`](crate::cond::STACK_BYTES). The
/// caller has looked at [`is_all`] first: a text without a query is an error here.
///
/// # Errors
///
/// The first error in the text (Queries reference, "Errors").
pub fn compile(text: &str) -> Result<Query, QueryError> {
    if text.len() as u64 > QUERY_MAX_BYTES {
        return Err(QueryError {
            message: queries::TOO_LONG.clone(),
            span: None,
        });
    }
    read(text, &lexer::tokens(text))
}

/// The same for a text that was cut.
fn read(text: &str, tokens: &[lexer::Lexeme]) -> Result<Query, QueryError> {
    let tree = parser::parse(text, tokens);
    let tree = tree.map_err(|mistake| mistake.into_error(text))?;
    let deciding = tree.deciding_step();
    Ok(Query {
        deciding: lexer::span(text, deciding.start, deciding.end),
        needs_whole_record: tree.needs_whole_record(),
        needs_number: tree.reads_the_number(),
        prepared: OnceLock::new(),
        tree,
    })
}

/// Whether the text says no more than `$`, or nothing: the export is one without a query.
/// `false` for a text that is too long, which [`compile`] refuses.
#[must_use]
pub fn is_all(text: &str) -> bool {
    if text.len() as u64 > QUERY_MAX_BYTES {
        return false;
    }
    let text = lexer::skip_space(text);
    lexer::skip_space(text.strip_prefix('$').unwrap_or(text)).is_empty()
}

/// The line and the column of a place in a text, both from 1. `at` and the column are in
/// UTF-16 units. A place behind the text is that of its end.
#[must_use]
pub fn line_and_column(text: &str, at: usize) -> (usize, usize) {
    let (mut units, mut line, mut start) = (0, 1, 0);
    for character in text.chars() {
        if units >= at {
            break;
        }
        units += character.len_utf16();
        if character == '\n' {
            line += 1;
            start = units;
        }
    }
    (line, at.min(units) - start + 1)
}

impl Query {
    /// Whether a record is built in memory as a whole, by the rule of the Queries
    /// reference, "Whole records".
    #[must_use]
    pub fn needs_whole_record(&self) -> bool {
        self.needs_whole_record
    }

    /// Whether it reads `$line`.
    #[must_use]
    pub fn needs_number(&self) -> bool {
        self.needs_number
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_without_a_query() {
        for text in [
            "",
            " \n\t\u{feff}",
            "$",
            " $ ",
            "// a\n",
            "/* a */ $ // b",
            "$/**/",
        ] {
            assert!(is_all(text), "{text}");
        }
        for text in [
            "$.map", "$line", "$$", "r", "/* a", "$ /* a", "$ $", "// a\n.", "/", "#",
        ] {
            assert!(!is_all(text), "{text}");
            assert!(compile(text).is_err(), "{text}");
        }
        let longest = " ".repeat(256 * 1024);
        assert!(is_all(&longest));
        assert!(!is_all(&format!("{longest} ")));
        let error = compile("").err().expect("a blank text is none");
        assert_eq!(error.span, Some(TextSpan { start: 0, end: 0 }));
    }

    fn read(text: &str) -> Query {
        compile(text).unwrap_or_else(|error| panic!("{text}: {error:?}"))
    }

    #[test]
    fn whole_records_are_told() {
        for (body, is_whole) in [
            ("r", false),
            ("{...r}", true),
            ("[1, ...r]", true),
            ("[...r.a]", false),
            ("r + 1", true),
            ("1 + 2 - r", true),
            ("r == 1", true),
            ("1 < r", true),
            ("\"a\" in r", true),
            ("r in {a: 1}", true),
            ("r.a in r.b", false),
            ("r[r.a]", true),
            ("r[-1]", true),
            ("r[\"a\"]", false),
            ("r[`a`]", false),
            ("r[0]", false),
            ("r.a[r.b]", false),
            ("r.at(0)", true),
            ("r.map(x => 1)", true),
            ("r.reduce((a, x) => a)", true),
            ("r.a.map(x => x)", false),
            ("Object.keys(r)", true),
            ("is(r, \"object\")", true),
            ("/a/.test(r)", true),
            ("/a/.test(r.a)", false),
            ("r.l.includes(r)", true),
            ("[1].reduce((a, x) => a, r)", true),
            ("`${r}`", true),
            ("`${r.a}`", false),
            // Every other place.
            ("{all: r}", false),
            ("[r]", false),
            ("r ?? 1", false),
            ("r || 1", false),
            ("r ? r : 1", false),
            ("!r", false),
            ("-r", false),
            // Inside of others, and through parentheses.
            ("[{a: (r)[r.a]}]", true),
            ("r.l.map(x => [...r])", true),
            // The inner one hides it.
            ("r.l.map(r => [...r])", false),
            // In a condition only the name alone, wherever it stands there.
            ("r.filter(true)", true),
            ("r.l.filter(. == r)", true),
            ("r.l.some(any(., b == r))", true),
            ("r.l.map(x => x.m.find(r))", true),
            ("r.l.map(r => r.m.find(r))", false),
            ("r.l.every(r.a == 1 and r[*] == 2)", false),
            ("r.l.every(.r == 1 and any(l, .r))", false),
            ("r.l.some(. == $record or $raw == \"a\" or \"b\")", false),
            // Put into a list first, it is not followed.
            ("[r].map(x => ({...x}))", false),
        ] {
            for (before, reaches_it) in [
                ("", true),
                // That of a step never sets it.
                (".filter(. == $record or \"b\")", true),
                (".filter(a)", true),
                (".map(r => r.a)", false),
            ] {
                let text = format!("${before}.map(r => ({body}))");
                assert_eq!(
                    read(&text).needs_whole_record(),
                    is_whole && reaches_it,
                    "{text}"
                );
            }
        }
    }

    #[test]
    fn the_number_of_a_record_is_told() {
        for (text, is_read) in [
            ("$.map(r => $line)", true),
            ("$.map(r => r).filter(a).map(r => [{a: -$line + 1}])", true),
            ("$.map(r => r.l.reduce((a, x) => a, $line))", true),
            ("$.map(r => r.l.map(x => `${$line}`))", true),
            ("$.filter(a == $line)", true),
            (
                "$.map(r => r.a).filter(any(., $index == 1 and $line > 2))",
                true,
            ),
            ("$.map(r => r.l.map(x => [x.m.some($line == .)]))", true),
            ("$.filter($bytes > 1 and $key == \"a\" or \"$line\")", false),
            ("$.map(r => r.l.some($index == 1 or .\"$line\"))", false),
            ("$.map(r => [$bytes, $key, r.$line, {$line: 1}])", false),
        ] {
            assert_eq!(read(text).needs_number(), is_read, "{text}");
        }
    }
}
