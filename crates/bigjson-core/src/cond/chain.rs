//! Several conditions as one: the stages of design spec, section 8b, and the search of the
//! page beside them.
//!
//! A chain is no text. Its parts are compiled one by one and joined in the tree, so an
//! error stays in the part that has it. [`joined_text`] writes a chain as one text.

mod text;

use bigjson_text::filters;

use super::facts::facts;
use super::lexer::{Lexical, PATTERNS_MAX, tokens};
use super::needs::Needs;
use super::outside::{Core, Outside};
use super::parser::parse;
use super::pattern::Pattern;
use super::program::program;
use super::tree::Tree;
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
}

/// Why a chain does not compile.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{error}")]
pub struct ChainError {
    /// The place of the link that has the error, from 0.
    pub link: usize,
    /// Its spans count in the text of that link.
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
/// text is. A search that is too long is refused as a regular expression that is too large.
pub fn compile_chain(links: &[Link<'_>]) -> Result<Condition, ChainError> {
    let mut patterns = 0;
    let mut trees = Vec::with_capacity(links.len());
    for (link, one) in links.iter().enumerate() {
        let Link {
            text,
            is_rest,
            is_search,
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
            trees.push(Tree::Seen(text.to_owned(), Box::new(pattern)));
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
        .filter(|tree| matches!(tree, Tree::Seen(..)))
        .flat_map(|tree| facts(tree).1)
        .collect();
    if !matches!(last, Tree::Seen(..)) {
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
