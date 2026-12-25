//! What the editor needs to know about a query, and the first query for a container.

mod colours;
mod complete;
mod first;
mod known;
mod reading;
mod structure;
#[cfg(test)]
mod tests;
mod work;

use super::{Completion, QueryError, TableColumn, Token, compile, is_all};
use crate::kind::ContainerKind;
use crate::limits::QUERY_MAX_BYTES;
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
    /// without a query. The message has at most 300 characters, and shows signs for
    /// control characters and direction marks.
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
///
/// A text above [`QUERY_MAX_BYTES`] is not looked at: the answer has the error of
/// [`compile`](super::compile) and nothing else, no colours and no offers.
#[must_use]
pub fn analyze(
    text: &str,
    cursor: usize,
    container: ContainerKind,
    is_table: bool,
    profile: Option<&Profile>,
) -> Analysis {
    if text.len() as u64 > QUERY_MAX_BYTES {
        return Analysis {
            tokens: Vec::new(),
            error: compile(text).err(),
            completions: Vec::new(),
            columns: None,
            whole: false,
        };
    }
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
/// loses its middle when it is long.
fn for_the_page(message: &str) -> String {
    let count = message.chars().count();
    if count <= MESSAGE_MAX {
        return shown(message.chars());
    }
    // What is wrong stands before the name or behind it.
    let part = (MESSAGE_MAX - 1) / 2;
    let before = message.chars().take(part);
    let behind = message.chars().skip(count - part);
    shown(before.chain(std::iter::once('…')).chain(behind))
}

/// A text of the user or of a file as the page shows it: with a sign for each character that
/// has none or that turns the direction of the others.
fn shown(text: impl Iterator<Item = char>) -> String {
    text.map(|character| match character {
        // `␀` to `␟`, and `␡`.
        '\0'..='\u{1f}' => {
            char::from_u32(0x2400 + u32::from(character)).unwrap_or(char::REPLACEMENT_CHARACTER)
        }
        '\u{7f}' => '\u{2421}',
        '\u{80}'..='\u{9f}'
        | '\u{61c}'
        | '\u{200e}'
        | '\u{200f}'
        | '\u{2028}'..='\u{202e}'
        | '\u{2066}'..='\u{2069}' => char::REPLACEMENT_CHARACTER,
        _ => character,
    })
    .collect()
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
