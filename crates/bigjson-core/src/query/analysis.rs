//! What the editor needs to know about a query, and the first query for a container.

mod first;

use super::{Completion, QueryError, Token};
use crate::kind::ContainerKind;
use crate::profile::Profile;

/// What the editor needs to know about a text that is being typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Analysis {
    /// In the order of the text. They do not overlap.
    pub tokens: Vec<Token>,
    /// What [`compile`](super::compile) would answer, or
    /// [`Query::columns`](super::Query::columns) when a table is wanted. `None` for a text
    /// without a query.
    pub error: Option<QueryError>,
    /// Best first.
    pub completions: Vec<Completion>,
    /// The names of the columns. `None` when the text tells none.
    pub columns: Option<Vec<String>>,
    /// As [`Query::needs_whole_record`](super::Query::needs_whole_record). `false` for a
    /// text with an error.
    pub whole: bool,
}

/// Analyses a text for the editor. It never fails. `cursor` as in
/// [`cond::analyze`](crate::cond::analyze).
#[must_use]
pub fn analyze(
    _text: &str,
    _cursor: usize,
    _container: ContainerKind,
    _is_table: bool,
    _profile: Option<&Profile>,
) -> Analysis {
    Analysis {
        tokens: Vec::new(),
        error: Some(QueryError::not_yet()),
        completions: Vec::new(),
        columns: None,
        whole: false,
    }
}

/// The first query for a container, from the fields of its records (Queries reference,
/// "Tables").
///
/// # Errors
///
/// No field is known, there are too many, or the text would be longer than
/// [`QUERY_MAX_BYTES`](crate::limits::QUERY_MAX_BYTES). Without a span.
pub fn from_fields(profile: &Profile) -> Result<String, QueryError> {
    first::from_fields(profile)
}
