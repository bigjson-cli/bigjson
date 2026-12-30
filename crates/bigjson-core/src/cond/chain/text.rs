//! A chain as one text.
//!
//! The rest of a condition `C` is not `not (C)`: of a broken record and of one that is
//! too large to test, some tests of `C` cannot be answered, and `not` keeps that. So
//! the text names those records, and says when `C` is true for them all the same.
//!
//! The page has this in TypeScript too, for its demo server. Both give the same text.

use std::ops::Range;

use super::{ChainError, Link, compile_chain, parsed};
use crate::cond::lexer::{Keyword, Lexeme, Lexical, is_space, tokens_without_patterns};
use crate::cond::outside::Core;
use crate::cond::program::{Logic, Uses, program};
use crate::limits::TESTED_RECORD_MAX_BYTES;

/// A chain as one condition that has the same records, for any record: valid, broken or
/// too large to test. The one exception is a member with a name above 16 MiB.
///
/// It can be longer than a filter may be, or have too many regular expressions or
/// levels for one: the caller compiles it to find out. It is at most about ten times as
/// long as the chain, so the caller looks at its length first.
///
/// A search is not known here: no condition says the same. The caller refuses a chain that
/// has one.
///
/// Like compiling, this needs a stack of [`STACK_BYTES`](crate::cond::STACK_BYTES).
///
/// # Errors
///
/// As [`compile_chain`].
pub fn joined_text(links: &[Link<'_>]) -> Result<String, ChainError> {
    if links.is_empty() {
        return compile_chain(links).map(|_| String::new());
    }
    let mut patterns = 0;
    let mut texts = Vec::with_capacity(links.len());
    for (at, link) in links.iter().enumerate() {
        let tree =
            parsed(link.text, &mut patterns).map_err(|error| ChainError { link: at, error })?;
        let text = link.text.trim_matches(is_space);
        texts.push(if link.is_rest {
            let mut uses = Vec::new();
            uses_of(&program::<Core>(&tree).logic, &mut uses);
            rest(text, &uses)
        } else if links.len() == 1 {
            text.to_owned()
        } else {
            format!("({text})")
        });
    }
    // not a text: the syntax of a filter
    Ok(texts.join(" and "))
}

/// The smallest part between `and`, `or`, `not` and the parentheses around them.
struct Part {
    place: Range<usize>,
    /// Whether an odd number of `not` stands before it.
    is_negated: bool,
}

/// The rest of a condition. `uses` is what its tests hold, in their order.
fn rest(text: &str, uses: &[Uses]) -> String {
    let parts = parts_of(text);
    debug_assert_eq!(parts.len(), uses.len());
    // not a text: the syntax of a filter
    let mut written = format!("(not ({text})");
    let mut add = |records: &str, is_answered: fn(&Uses) -> bool| {
        let open = uses.iter().filter(|uses| !is_answered(uses)).count();
        if open == 0 {
            return;
        }
        written.push_str(" or "); // not a text: the syntax of a filter
        written.push_str(records);
        if open < uses.len() {
            written.push_str(" and not ("); // not a text: the syntax of a filter
            let mut end = 0;
            for (part, uses) in parts.iter().zip(uses) {
                if !is_answered(uses) {
                    written.push_str(&text[end..part.place.start]);
                    // Known of every record, and neither helps to make the whole true.
                    // Each ends in a digit, so an `or` may touch it.
                    let known = if part.is_negated {
                        "$bytes >= 0"
                    } else {
                        "$bytes < 0"
                    };
                    written.push_str(known);
                    end = part.place.end;
                }
            }
            written.push_str(&text[end..]);
            written.push(')');
        }
    };
    add("$valid == false", |uses| !uses.path);
    let too_large = format!("$bytes > {TESTED_RECORD_MAX_BYTES}");
    add(&too_large, |uses| uses.place && !uses.path && !uses.content);
    written.push(')');
    written
}

/// What the tests hold, in the order of the text.
fn uses_of<P>(logic: &Logic<P>, uses: &mut Vec<Uses>) {
    match logic {
        Logic::Any(parts) | Logic::All(parts) => {
            for part in parts {
                uses_of(part, uses);
            }
        }
        Logic::Not(inner) | Logic::Rest(inner) => uses_of(inner, uses),
        // Only a test inside another one has none.
        Logic::Test(test) => uses.push(test.uses.unwrap_or_default()),
    }
}

/// Where the tests of a text stand that compiles.
fn parts_of(text: &str) -> Vec<Part> {
    // It cuts a text that compiles as `tokens` does, and compiles no pattern again.
    let tokens = tokens_without_patterns(text);
    let mut parts = Vec::new();
    let cut = Cut {
        ends: ends(&tokens),
        tokens,
    };
    cut.collect(0..cut.tokens.len(), false, &mut parts);
    parts
}

/// For each `(` and `[` the token that closes it, and for each other one itself.
fn ends(tokens: &[Lexeme]) -> Vec<usize> {
    let mut ends: Vec<_> = (0..tokens.len()).collect();
    let mut open = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        match token.kind {
            Lexical::Punctuation('(' | '[') => open.push(at),
            Lexical::Punctuation(')' | ']') => {
                if let Some(start) = open.pop() {
                    ends[start] = at;
                }
            }
            _ => {}
        }
    }
    ends
}

struct Cut {
    tokens: Vec<Lexeme>,
    ends: Vec<usize>,
}

impl Cut {
    fn is_keyword(&self, at: usize, one_of: &[Keyword]) -> bool {
        matches!(&self.tokens[at].kind, Lexical::Keyword(keyword) if one_of.contains(keyword))
    }

    /// Adds the tests among these tokens. Each level of parentheses is a call, and a
    /// condition has at most 200 of them.
    fn collect(&self, tokens: Range<usize>, is_negated: bool, parts: &mut Vec<Part>) {
        let mut at = tokens.start;
        while at < tokens.end {
            let mut is_negated = is_negated;
            while at < tokens.end && self.is_keyword(at, &[Keyword::Not]) {
                is_negated = !is_negated;
                at += 1;
            }
            let start = at;
            while at < tokens.end && !self.is_keyword(at, &[Keyword::And, Keyword::Or]) {
                at = self.ends[at] + 1;
            }
            let last = at.saturating_sub(1).max(start);
            let is_group = matches!(self.tokens[start].kind, Lexical::Punctuation('('));
            if is_group && self.ends[start] == last {
                self.collect(start + 1..last, is_negated, parts);
            } else {
                let place = self.tokens[start].start..self.tokens[last].end;
                parts.push(Part { place, is_negated });
            }
            // Behind the `and` or `or`.
            at += 1;
        }
    }
}

#[cfg(test)]
pub(super) fn parts(text: &str) -> Vec<&str> {
    let parts = parts_of(text).into_iter();
    parts.map(|part| &text[part.place]).collect()
}
