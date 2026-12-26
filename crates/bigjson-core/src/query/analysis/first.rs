//! The first query for a container (Queries reference, 12.4).

use bigjson_text::Text;

use super::super::QueryError;
use super::super::lexer::{Lexical, tokens_before};
use crate::cond::quoted;
use crate::limits::{QUERY_FIELDS_MAX, QUERY_MAX_BYTES};
use crate::path::FieldStep;
use crate::profile::Profile;

/// The most fields for which the query stands on one line.
const ON_ONE_LINE_MAX: usize = 3;

/// The query that makes a table of the fields of the record itself.
pub(super) fn from_fields(profile: &Profile) -> Result<String, QueryError> {
    let refused = |message: &str| {
        Err(QueryError {
            message: Text::data(message),
            span: None,
        })
    };
    let fields = profile.fields.iter();
    let names = fields.filter_map(|field| match &field.path.0[..] {
        [FieldStep::Key(name)] => Some(name.as_str()),
        _ => None,
    });
    let names: Vec<_> = names.collect();
    if names.is_empty() {
        return refused(
            "The fields of these records are not known. Write a query that ends in {…} with \
             fixed names.",
        );
    }
    if names.len() > QUERY_FIELDS_MAX {
        return refused(
            "These records have more than 1,000 fields. Write a query with those that you want.",
        );
    }
    let members: Vec<_> = names.into_iter().map(member).collect();
    let text = if members.len() <= ON_ONE_LINE_MAX {
        format!("$.map(r => ({{{}}}))", members.join(", "))
    } else {
        format!("$.map(r => ({{\n  {}\n}}))", members.join(",\n  "))
    };
    if text.len() as u64 > QUERY_MAX_BYTES {
        return refused(
            "The names of these fields are too long for one query. Write a query with those \
             that you want.",
        );
    }
    Ok(text)
}

/// `a: r.a`, or `"user-agent": r["user-agent"]`.
fn member(name: &str) -> String {
    if is_word(name) {
        format!("{name}: r.{name}")
    } else {
        let name = quoted(name);
        format!("{name}: r[{name}]")
    }
}

/// Whether a name can stand behind a `.` as it is.
pub(super) fn is_word(name: &str) -> bool {
    match &tokens_before(name)[..] {
        [only] => matches!(only.kind, Lexical::Word) && (only.start, only.end) == (0, name.len()),
        _ => false,
    }
}
