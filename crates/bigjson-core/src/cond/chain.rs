//! Several conditions as one: the stages of design spec, section 8b.
//!
//! A chain is no text. Its parts are compiled one by one and joined in the tree, so an
//! error stays in the part that has it. [`joined_text`] writes a chain as one text.

mod text;

use bigjson_text::Text;

use super::facts::facts;
use super::lexer::{Lexical, PATTERNS_MAX, tokens};
use super::needs::Needs;
use super::outside::{Core, Outside};
use super::parser::parse;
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
/// the last link. With one link that is no rest it is [`compile`](super::compile).
///
/// The limit for regular expressions holds for the whole chain.
///
/// # Errors
///
/// That of the first link that has one. A chain without links is an error, as an empty
/// text is.
pub fn compile_chain(links: &[Link<'_>]) -> Result<Condition, ChainError> {
    let mut patterns = 0;
    let mut trees = Vec::with_capacity(links.len());
    for (link, Link { text, is_rest }) in links.iter().enumerate() {
        let tree = parsed(text, &mut patterns).map_err(|error| ChainError { link, error })?;
        trees.push(if *is_rest {
            Tree::Rest(Box::new(tree))
        } else {
            tree
        });
    }
    let Some(last) = trees.last() else {
        let error = parsed("", &mut patterns).err();
        let nothing = TextSpan { start: 0, end: 0 };
        let message = "Expected a field or a value".to_owned();
        let error = error.unwrap_or(ConditionError::Syntax {
            message: Text::data(message),
            span: nothing,
        });
        return Err(ChainError { link: 0, error });
    };
    let (_, highlights) = facts(last);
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
        let message = format!("These stages have more than {PATTERNS_MAX} regular expressions");
        return Err(ConditionError::Pattern {
            message: Text::data(message),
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
