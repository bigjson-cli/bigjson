//! What the editor needs to know about a query, and the first query for a container.

mod colours;
mod complete;
mod first;
mod known;
mod reading;
mod structure;

use super::{Completion, QueryError, TableColumn, Token, is_all};
use crate::kind::ContainerKind;
use crate::profile::Profile;

/// This package was the last one to call it, and `query.rs` belongs to another one, which
/// can take both away.
const _: fn() -> QueryError = QueryError::not_yet;

/// What the editor needs to know about a text that is being typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Analysis {
    /// In the order of the text. They do not overlap.
    pub tokens: Vec<Token>,
    /// What [`compile`](super::compile) would answer, or
    /// [`Query::columns`](super::Query::columns) when a table is wanted. `None` for a text
    /// without a query. The message has at most 300 characters, and no control characters.
    pub error: Option<QueryError>,
    /// Best first.
    pub completions: Vec<Completion>,
    /// The names of the columns. `None` when the text tells none.
    pub columns: Option<Vec<String>>,
    /// As [`Query::needs_whole_record`](super::Query::needs_whole_record). `false` for a
    /// text with an error.
    pub whole: bool,
}

/// Analyses a text for the editor. It never fails. Needs the stack of
/// [`STACK_BYTES`](crate::cond::STACK_BYTES). `cursor` as in
/// [`cond::analyze`](crate::cond::analyze).
///
/// The verdicts on the last patterns are remembered for all callers, so that a pattern is
/// compiled once and not at each key.
#[must_use]
pub fn analyze(
    text: &str,
    cursor: usize,
    container: ContainerKind,
    is_table: bool,
    profile: Option<&Profile>,
) -> Analysis {
    let reading = reading::read(text);
    let tokens = colours::colours(text, &reading.tokens);
    let completions = complete::complete(&text[..byte_at(text, cursor)], container, profile);
    let mut analysis = Analysis {
        tokens,
        error: None,
        completions,
        columns: None,
        whole: false,
    };
    if is_all(text) {
        return analysis;
    }
    match reading.query {
        Ok(query) => {
            analysis.whole = query.needs_whole_record();
            match query.columns() {
                Ok(columns) => {
                    analysis.columns = Some(columns.iter().map(TableColumn::name).collect());
                }
                Err(error) if is_table => {
                    analysis.error = Some(error);
                    analysis.whole = false;
                }
                Err(_) => {}
            }
        }
        Err(error) => analysis.error = Some(error),
    }
    if let Some(error) = &mut analysis.error {
        error.message = for_the_page(&error.message);
    }
    analysis
}

/// The place of a cursor in bytes. Inside of a character it is the place before it.
fn byte_at(text: &str, cursor: usize) -> usize {
    let mut units = 0;
    let after = text.char_indices().find(|(_, character)| {
        units += character.len_utf16();
        units > cursor
    });
    after.map_or(text.len(), |(at, _)| at)
}

/// The most characters of a message.
const MESSAGE_MAX: usize = 300;

/// A message names what stands in the text, and that can be 256 KiB of anything. Here it
/// loses its middle when it is long, and shows a sign for each control character.
fn for_the_page(message: &str) -> String {
    let mut shown = String::with_capacity(message.len().min(4 * MESSAGE_MAX));
    let mut show = |part: &mut dyn Iterator<Item = char>| {
        shown.extend(part.map(|character| {
            match character {
                // `␀` to `␟`, and `␡`.
                '\0'..='\u{1f}' => char::from_u32(0x2400 + u32::from(character)),
                '\u{7f}' => Some('\u{2421}'),
                _ if character.is_control() => None,
                _ => Some(character),
            }
            .unwrap_or(char::REPLACEMENT_CHARACTER)
        }));
    };
    let count = message.chars().count();
    if count <= MESSAGE_MAX {
        show(&mut message.chars());
    } else {
        // What is wrong stands before the name or behind it.
        let part = (MESSAGE_MAX - 1) / 2;
        show(&mut message.chars().take(part));
        show(&mut std::iter::once('…'));
        show(&mut message.chars().skip(count - part));
    }
    shown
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
