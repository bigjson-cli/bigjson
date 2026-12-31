//! Several conditions as one: the stages of design spec, section 8b, and the search of the
//! page beside them.
//!
//! A chain is no text. Its parts are compiled one by one and joined in the tree, so an
//! error stays in the part that has it. [`joined_text`] writes a chain as one text.

mod text;

use bigjson_text::filters;

use super::columns::field_path;
use super::facts::facts;
use super::lexer::{Lexical, PATTERNS_MAX, tokens};
use super::needs::Needs;
use super::outside::{Core, Outside};
use super::parser::parse;
use super::pattern::Pattern;
use super::program::program;
use super::tree::{Origin, SeenIn, Tree};
use super::{Condition, ConditionError, TextSpan};

pub use text::joined_text;

/// A condition of a chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link<'a> {
    /// The text of the condition.
    pub text: &'a str,
    /// The records for which the condition is **not true** go on: also those for which
    /// it is unknown.
    pub is_rest: bool,
    /// The text is no condition: it is looked for in the record, in any letter case, as
    /// `/…/i` looks. It is found in the record as it is written, or in the same text with
    /// every escape of JSON read. A member of an object is found by its key as well, as `$key`
    /// has it, also when its value is too large to be read. No match runs from the key into
    /// the value. `is_rest` is not looked at then.
    ///
    /// Every blank counts. An empty text is in every record: the caller treats it as "no
    /// search" and makes no link of it.
    pub is_search: bool,
    /// Where a search looks. `None`: in the whole record, and in the key of a member. Not
    /// looked at without `is_search`.
    pub search_in: Option<SearchIn<'a>>,
}

/// The one value in which a search looks. The names around that value are not looked at, those
/// inside of it are. It is read as it is written, or with every escape read. Without such a
/// value there is no match, and none in a record that is broken; for one that is too large the
/// search is unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchIn<'a> {
    /// What a [path](super::field_path) leads to in the record, as a condition reads it: with
    /// `[*]` in any of the items.
    Path(&'a str),
    /// The value of the members with this key, as `$key` has it. A list has none.
    Key(&'a str),
}

/// Why a chain does not compile.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{error}")]
pub struct ChainError {
    /// The place of the link that has the error, from 0.
    pub link: usize,
    /// Its spans count in the text of that link, and in its path when that cannot be read.
    pub error: ConditionError,
}

/// Compiles a chain. A record matches when every link lets it through; they are asked
/// from the first one on, and the first `false` ends it. The texts to mark are those of
/// every search, and then those of the last link. With one link that is neither a rest nor
/// a search it is [`compile`](super::compile).
///
/// The limit for regular expressions holds for the whole chain. A search is none of them.
///
/// # Errors
///
/// That of the first link that has one. A chain without links is an error, as an empty
/// text is. A search that is too long is refused as a regular expression that is too large, and
/// a path that is none as [`field_path`] says.
pub fn compile_chain(links: &[Link<'_>]) -> Result<Condition, ChainError> {
    let mut patterns = 0;
    let mut trees = Vec::with_capacity(links.len());
    for (link, one) in links.iter().enumerate() {
        let Link {
            text,
            is_rest,
            is_search,
            search_in,
        } = *one;
        if is_search {
            let pattern = Pattern::new(&regex::escape(text), "i");
            let pattern = pattern.map_err(|message| ChainError {
                link,
                error: ConditionError::Pattern {
                    message,
                    span: TextSpan { start: 0, end: 0 },
                },
            })?;
            let seen = seen(text, pattern, search_in);
            trees.push(seen.map_err(|error| ChainError { link, error })?);
            continue;
        }
        let tree = parsed(text, &mut patterns).map_err(|error| ChainError { link, error })?;
        trees.push(if is_rest {
            Tree::Rest(Box::new(tree))
        } else {
            tree
        });
    }
    let Some(last) = trees.last() else {
        let error = parsed("", &mut patterns).err();
        let nothing = TextSpan { start: 0, end: 0 };
        let message = filters::EXPECTED_FIELD_OR_VALUE.clone();
        let error = error.unwrap_or(ConditionError::Syntax {
            message,
            span: nothing,
        });
        return Err(ChainError { link: 0, error });
    };
    let mut highlights: Vec<_> = trees
        .iter()
        .filter(|tree| is_search(tree))
        .flat_map(|tree| facts(tree).1)
        .collect();
    if !is_search(last) {
        highlights.extend(facts(last).1);
    }
    let tree = if trees.len() == 1 {
        trees.remove(0)
    } else {
        Tree::And(trees)
    };
    Ok(Condition {
        program: program::<Core>(&tree),
        reads: facts(&tree).0,
        highlights,
        needs: Needs::new(&tree),
    })
}

fn is_search(tree: &Tree) -> bool {
    matches!(tree, Tree::Seen(..) | Tree::SeenIn(_))
}

/// The tree of a search.
fn seen(text: &str, pattern: Pattern, place: Option<SearchIn<'_>>) -> Result<Tree, ConditionError> {
    let text = text.to_owned();
    let (key, steps) = match place {
        None => return Ok(Tree::Seen(text, Box::new(pattern))),
        Some(SearchIn::Path(path)) => (None, field_path(path)?.0),
        Some(SearchIn::Key(key)) => (Some(key.to_owned()), Vec::new()),
    };
    Ok(Tree::SeenIn(Box::new(SeenIn {
        text,
        pattern,
        key,
        value: Tree::Path(Origin::Item, steps),
    })))
}

/// The tree of one link. `patterns` is how many regular expressions there were before it.
fn parsed(text: &str, patterns: &mut usize) -> Result<Tree, ConditionError> {
    let tokens = tokens(text);
    let mut own = tokens
        .iter()
        .filter(|token| matches!(token.kind, Lexical::Regex(_)));
    let allowed = PATTERNS_MAX.saturating_sub(*patterns);
    if let Some(token) = own.clone().nth(allowed) {
        let units = |end: usize| text[..end].encode_utf16().count();
        return Err(ConditionError::Pattern {
            message: filters::too_many_stage_patterns(PATTERNS_MAX as u64),
            span: TextSpan {
                start: units(token.start),
                end: units(token.end),
            },
        });
    }
    *patterns += own.by_ref().count();
    parse(text, &tokens, Core::DAY_EXISTS).map_err(|mistake| mistake.into_error(text))
}

#[cfg(test)]
mod property_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod words;
