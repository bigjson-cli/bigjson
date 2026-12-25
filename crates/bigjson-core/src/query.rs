//! Queries: what an export makes of each record (design spec, section 11a). A query is
//! read once, looked at for its columns, and run on one record at a time.
//!
//! The Queries reference
//! (`docs/superpowers/specs/2026-12-25-bigjson-queries-reference.md`) defines the
//! language.
//!
//! Only the types are there so far: nothing here reads or runs a query yet.

mod analysis;
mod columns;
#[allow(dead_code, reason = "the reader of the grammar is not there yet")]
mod hint;
#[allow(dead_code, reason = "the reader of the grammar is not there yet")]
mod lexer;
mod outputs;
mod parser;
mod run;
mod tree;
mod value;

use crate::error::ErrorCode;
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
    pub message: String,
    /// What to underline, in UTF-16 units. `None` when the error is about no place.
    pub span: Option<TextSpan>,
}

impl QueryError {
    /// The code for the protocol: `query`.
    #[must_use]
    pub fn code(&self) -> ErrorCode {
        ErrorCode::Query
    }

    /// For what is not built yet.
    fn not_yet() -> Self {
        Self {
            message: "This version of bigjson cannot do this yet.".to_owned(),
            span: None,
        }
    }
}

/// A query that was read. Several threads can run it at once.
pub struct Query {
    #[expect(dead_code, reason = "nothing looks at it yet")]
    tree: Tree,
}

/// Reads a query. Needs the stack of [`STACK_BYTES`](crate::cond::STACK_BYTES). The
/// caller has looked at [`is_all`] first: a text without a query is an error here.
///
/// # Errors
///
/// The first error in the text (Queries reference, "Errors").
pub fn compile(_text: &str) -> Result<Query, QueryError> {
    Err(QueryError::not_yet())
}

/// Whether the text says no more than `$`, or nothing: the export is one without a query.
#[must_use]
pub fn is_all(_text: &str) -> bool {
    // So that no query is ever taken for whole records.
    false
}

/// The line and the column of a place in a text, both from 1. `at` and the column are in
/// UTF-16 units.
#[must_use]
pub fn line_and_column(_text: &str, _at: usize) -> (usize, usize) {
    (1, 1)
}

impl Query {
    /// Whether a record is built in memory as a whole, by the rule of the Queries
    /// reference, "Whole records".
    #[must_use]
    pub fn needs_whole_record(&self) -> bool {
        false
    }

    /// Whether it reads `$line`.
    #[must_use]
    pub fn needs_number(&self) -> bool {
        false
    }
}
