//! Reads a query for the editor: at each key again, although its patterns can be dear.
//!
//! A pattern of a few letters can take a tenth of a second and tens of megabytes to compile,
//! and a query has up to 16 of them. The analysis runs none, so it needs only to know which
//! are sound and what is wrong with the others. It remembers that and not the compiled
//! patterns, and it gives the reader a text in which a cheap pattern stands for each known
//! one: with the same length, and sound or not as the other one is.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use super::super::lexer::{Bad, Lexeme, Lexical, Mistake, tokens, tokens_before};
use super::super::parser::parse;
use super::super::{Query, QueryError, compile};
use crate::cond::Pattern;
use crate::limits::{QUERY_MAX_BYTES, QUERY_PATTERN_MAX_BYTES, QUERY_PATTERNS_MAX};

/// How many patterns are remembered: those of several queries. Each has at most
/// [`QUERY_PATTERN_MAX_BYTES`] and its flags.
const REMEMBERED_MAX: usize = 256;

/// What was read of a text.
pub(super) struct Reading {
    /// Comments included.
    pub(super) tokens: Vec<Lexeme>,
    /// As [`compile`] of the same text.
    pub(super) query: Result<Query, QueryError>,
}

/// Reads a text. The answer is that of [`compile`].
pub(super) fn read(text: &str) -> Reading {
    let patterns = check_patterns(text);
    if patterns.is_empty() {
        return Reading {
            tokens: tokens(text),
            query: compile(text),
        };
    }
    let light = lightened(text, &patterns);
    let mut tokens = tokens(&light);
    // What is wrong with a pattern is that of the real one.
    for pattern in &patterns {
        if let Some(message) = &pattern.message
            && let Ok(at) = tokens.binary_search_by_key(&pattern.start, |token| token.start)
            && let Lexical::Bad(Bad { mistake, .. }) = &mut tokens[at].kind
            && (mistake.start, mistake.end) == (pattern.start, pattern.end)
        {
            mistake.message.clone_from(message);
        }
    }
    let query = compile(&light).map_err(|error| {
        if text.len() as u64 > QUERY_MAX_BYTES {
            return error;
        }
        // A message can name what stands in the text.
        let exact = parse(text, &tokens).err();
        exact.map_or(error, |mistake: Mistake| mistake.into_error(text))
    });
    Reading { tokens, query }
}

/// A pattern in a text, in bytes, with what is wrong with it.
struct Known {
    start: usize,
    /// Behind the second slash.
    flags: usize,
    end: usize,
    message: Option<String>,
}

/// Looks at the patterns of a text up to the first bad one, as the reader does. New ones are
/// compiled one after the other, so that no more than one is in memory. Those that the
/// reader refuses without compiling them are left to it.
fn check_patterns(text: &str) -> Vec<Known> {
    if !text.contains('/') {
        return Vec::new();
    }
    let mut known = Vec::new();
    let tokens = tokens_before(text);
    let patterns = tokens
        .iter()
        .filter(|token| matches!(token.kind, Lexical::PatternLeft));
    for token in patterns.take(QUERY_PATTERNS_MAX) {
        let literal = &text[token.start..token.end];
        let slash = literal.rfind('/').expect("a pattern ends with a slash");
        let source = &literal[1..slash];
        if source.len() as u64 > QUERY_PATTERN_MAX_BYTES {
            break;
        }
        let message = check(literal, source, &literal[slash + 1..]);
        let is_bad = message.is_some();
        known.push(Known {
            start: token.start,
            flags: token.start + slash + 1,
            end: token.end,
            message,
        });
        if is_bad {
            break;
        }
    }
    known
}

/// A pattern with its slashes and flags, and what is wrong with it.
type Checked = (String, Option<String>);

/// The patterns that were looked at last, the newest at the end.
static REMEMBERED: Mutex<VecDeque<Checked>> = Mutex::new(VecDeque::new());

/// What is wrong with a pattern. It is compiled only when nobody remembers it.
fn check(literal: &str, source: &str, flags: &str) -> Option<String> {
    let remembered = || REMEMBERED.lock().unwrap_or_else(PoisonError::into_inner);
    {
        let mut all = remembered();
        if let Some(at) = all.iter().rposition(|(known, _)| known == literal)
            && let Some(checked) = all.remove(at)
        {
            let message = checked.1.clone();
            all.push_back(checked);
            return message;
        }
    }
    #[cfg(test)]
    COMPILED.with(|compiled| compiled.set(compiled.get() + 1));
    // Others go on meanwhile.
    let message = Pattern::new(source, flags).err();
    let mut all = remembered();
    if all.len() >= REMEMBERED_MAX {
        all.pop_front();
    }
    all.push_back((literal.to_owned(), message.clone()));
    message
}

/// The text with a cheap pattern in place of each known one. Every character keeps its
/// length in UTF-8 and in UTF-16, so all places stay.
fn lightened(text: &str, patterns: &[Known]) -> String {
    let mut light = String::with_capacity(text.len());
    let mut at = 0;
    for pattern in patterns {
        light.push_str(&text[at..=pattern.start]);
        let source = &text[pattern.start + 1..pattern.flags - 1];
        // What is wrong with a pattern is a sign or a flag, and both are ASCII.
        let mut is_bad = pattern.message.is_some();
        light.extend(source.chars().map(|character| {
            if !character.is_ascii() {
                character
            } else if std::mem::take(&mut is_bad) {
                '('
            } else {
                'a'
            }
        }));
        light.push('/');
        if pattern.message.is_some() {
            // They can be what is wrong.
            light.push_str(&text[pattern.flags..pattern.end]);
        } else {
            // The cheap ones first. A sound pattern has each at most once.
            light.push_str(&"smxi"[..pattern.end - pattern.flags]);
        }
        at = pattern.end;
    }
    light.push_str(&text[at..]);
    light
}

#[cfg(test)]
thread_local! {
    /// How many patterns this thread has looked at itself.
    static COMPILED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compiled(text: &str) -> usize {
        let before = COMPILED.get();
        read(text);
        COMPILED.get() - before
    }

    #[test]
    fn a_pattern_is_compiled_once() {
        let text = |a: &str, b: &str, rest: &str| {
            format!("$.map(r => [/once{a}/i.test(r.a), /once{b}/.test(r.b), {rest}])")
        };
        assert_eq!(compiled(&text("1", "2", "r")), 2);
        assert_eq!(compiled(&text("1", "2", "r.a")), 0);
        // Only what has changed, and what stands before a bad one.
        assert_eq!(compiled(&text("1", "3", "r.a")), 1);
        assert_eq!(compiled(&text("(", "4", "r.a")), 1);
        assert_eq!(compiled(&text("(", "5", "r.a")), 0);
        // Those that the reader refuses without a look at them.
        assert_eq!(compiled(&text("1", &"x".repeat(9_000), "r")), 0);

        for at in 0..=REMEMBERED_MAX {
            compiled(&format!("$.map(r => /once more {at}/.test(r))"));
        }
        assert!(REMEMBERED.lock().expect("nobody has failed").len() <= REMEMBERED_MAX);
        assert_eq!(compiled(&text("1", "2", "r")), 2);
    }

    #[test]
    fn a_cheap_pattern_stands_for_a_known_one() {
        for (text, expected) in [
            (r"[/\pL[/]é😀{9}/is, 1]", "[/aaaaaaé😀aaa/sm, 1]"),
            ("[/a/, /é(b/i, /c(/]", "[/a/, /é(a/i, /c(/]"),
            ("[/é/g]", "[/é/g]"),
            ("`${/a+/xims}`", "`${/aa/smxi}`"),
        ] {
            assert_eq!(lightened(text, &check_patterns(text)), expected);
        }
    }
}
