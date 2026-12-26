//! Reads a query for the editor: at each key again, although its patterns can be dear.
//!
//! A pattern of a few letters can take a tenth of a second and tens of megabytes to compile,
//! and a query has up to 16 of them. The analysis runs none, so it needs only to know which
//! are sound and what is wrong with the others. It remembers that and not the compiled
//! patterns, and it gives the reader a text in which a cheap pattern stands for each known
//! one: with the same length, and sound or not as the other one is.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use bigjson_text::Text;

use super::super::lexer::{Bad, Lexeme, Lexical, Mistake, tokens, tokens_before};
use super::super::parser::parse;
use super::super::{Query, QueryError, compile};
use crate::cond::Pattern;
use crate::limits::{QUERY_PATTERN_MAX_BYTES, QUERY_PATTERNS_MAX};

/// How many patterns are remembered: those of several queries.
const REMEMBERED_MAX: usize = 256;

/// The bytes of all of them together, with their messages.
const REMEMBERED_MAX_BYTES: usize = 1024 * 1024;

/// The flags that a pattern can have.
const FLAGS: &str = "smxi";

/// What was read of a text.
pub(super) struct Reading {
    /// Comments included.
    pub(super) tokens: Vec<Lexeme>,
    /// As [`compile`] of the same text.
    pub(super) query: Result<Query, QueryError>,
}

/// Reads a text that is not too long for a query. The answer is that of [`compile`].
pub(super) fn read(text: &str) -> Reading {
    let patterns = check_patterns(text);
    let light = lightened(text, &patterns);
    let mut tokens = tokens(&light);
    // What is wrong with a pattern is that of the real one.
    for pattern in &patterns {
        if let Some(message) = &pattern.message
            && let Ok(at) = tokens.binary_search_by_key(&pattern.start, |token| token.start)
            && let Lexical::Bad(Bad { mistake, .. }) = &mut tokens[at].kind
            && (mistake.start, mistake.end) == (pattern.start, pattern.end)
        {
            // `pattern.rs` gives its sentences as a `String` until l3c has moved them.
            mistake.message = Text::data(message);
        }
    }
    // The first bad token is the error, so nobody needs to cut the text once more.
    let query = if let Some(mistake) = Mistake::first(&tokens) {
        Err(mistake.into_error(text))
    } else {
        compile(&light).map_err(|error| {
            if patterns.is_empty() {
                return error;
            }
            // A message can name what stands in the text.
            let exact = parse(text, &tokens).err();
            exact.map_or(error, |mistake| mistake.into_error(text))
        })
    };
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
        let flags = &literal[slash + 1..];
        let has_wrong_flags =
            flags.len() > FLAGS.len() || flags.contains(|flag| !FLAGS.contains(flag));
        if source.len() as u64 > QUERY_PATTERN_MAX_BYTES || has_wrong_flags {
            break;
        }
        let message = check(literal, source, flags);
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
static REMEMBERED: Mutex<Remembered> = Mutex::new(Remembered {
    all: VecDeque::new(),
    bytes: 0,
});

struct Remembered {
    all: VecDeque<Checked>,
    /// Of the patterns and their messages.
    bytes: usize,
}

impl Remembered {
    /// What is known of a pattern. It becomes the newest one.
    fn find(&mut self, literal: &str) -> Option<Option<String>> {
        let at = self.all.iter().rposition(|(known, _)| known == literal)?;
        let checked = self.all.remove(at)?;
        let message = checked.1.clone();
        self.all.push_back(checked);
        Some(message)
    }

    fn put(&mut self, checked: Checked) {
        self.bytes += size(&checked);
        self.all.push_back(checked);
        while self.all.len() > REMEMBERED_MAX || self.bytes > REMEMBERED_MAX_BYTES {
            let Some(oldest) = self.all.pop_front() else {
                break;
            };
            self.bytes -= size(&oldest);
        }
    }
}

fn size((literal, message): &Checked) -> usize {
    literal.len() + message.as_ref().map_or(0, String::len)
}

/// What is wrong with a pattern. It is compiled only when nobody remembers it.
fn check(literal: &str, source: &str, flags: &str) -> Option<String> {
    let remembered = || REMEMBERED.lock().unwrap_or_else(PoisonError::into_inner);
    let known = remembered().find(literal);
    if let Some(message) = known {
        return message;
    }
    #[cfg(test)]
    COMPILED.with(|compiled| compiled.set(compiled.get() + 1));
    // Others go on meanwhile.
    let message = Pattern::new(source, flags).err();
    remembered().put((literal.to_owned(), message.clone()));
    message
}

/// The text with a cheap pattern in place of each known one. Each has the length of the real
/// one in UTF-8 and in UTF-16, so all places stay.
fn lightened(text: &str, patterns: &[Known]) -> String {
    let mut light = String::with_capacity(text.len());
    let mut at = 0;
    for pattern in patterns {
        light.push_str(&text[at..=pattern.start]);
        let source = &text[pattern.start + 1..pattern.flags - 1];
        let flags = &text[pattern.flags..pattern.end];
        let others = source.chars().filter(|character| !character.is_ascii());
        let count = source.chars().filter(char::is_ascii).count();
        if pattern.message.is_some() {
            // What is wrong with it is a sign, which is ASCII, or a flag.
            light.push_str(if count > 0 { "(" } else { "" });
            light.extend(others);
            light.extend(std::iter::repeat_n('a', count.saturating_sub(1)));
            light.push('/');
            light.push_str(flags);
        } else {
            // Only the length of the whole counts, so its flags become letters: as many of
            // them as fit into a pattern. The others stay flags.
            let room = usize::try_from(QUERY_PATTERN_MAX_BYTES).unwrap_or(usize::MAX);
            let moved = flags.len().min(room.saturating_sub(source.len()));
            let count = count + moved;
            // A comment is the cheapest pattern.
            let start = if count >= COMMENT.len() { COMMENT } else { "" };
            light.push_str(start);
            light.extend(others);
            light.extend(std::iter::repeat_n('a', count - start.len()));
            light.push('/');
            light.push_str(&flags[moved..]);
        }
        at = pattern.end;
    }
    light.push_str(&text[at..]);
    light
}

/// Makes a comment of all that stands behind it in a pattern.
const COMMENT: &str = "(?x)#";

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
        remembered();
        assert_eq!(compiled(&text("1", "2", "r")), 2);
    }

    /// The bytes that are remembered, counted anew.
    fn remembered() -> usize {
        let remembered = REMEMBERED.lock().expect("nobody has failed");
        let bytes = remembered.all.iter().map(size).sum();
        assert_eq!(remembered.bytes, bytes);
        assert!(remembered.all.len() <= REMEMBERED_MAX);
        bytes
    }

    #[test]
    fn the_memory_of_patterns_has_a_limit() {
        // Flags that are not known, and too many of them: the reader refuses them unseen.
        for flags in ["z".repeat(100_000), "i".repeat(100_000), "z".to_owned()] {
            let text = format!("$.map(r => /unseen/{flags}.test(r))");
            assert_eq!(compiled(&text), 0);
            let known = &REMEMBERED.lock().expect("nobody has failed").all;
            assert!(
                !known
                    .iter()
                    .any(|(literal, _)| literal.starts_with("/unseen/"))
            );
        }
        for at in 0..200 {
            compiled(&format!("$.map(r => /{at}{}/.test(r))", "é".repeat(4_000)));
            assert!(remembered() <= REMEMBERED_MAX_BYTES);
        }
        assert!(remembered() > REMEMBERED_MAX_BYTES / 2);
    }

    #[test]
    fn a_cheap_pattern_stands_for_a_known_one() {
        for (text, expected) in [
            (r"[/\pL[/]é😀{9}/is, 1]", "[/(?x)#é😀aaaaaa/, 1]"),
            ("[/a/, /é(b/i, /c(/]", "[/a/, /(éa/i, /c(/]"),
            ("[/é/g]", "[/é/g]"),
            ("[/é/ii]", "[/é/ii]"),
            ("[/éb+/i]", "[/éaaa/]"),
            ("`${/a+/xims}`", "`${/(?x)#a/}`"),
        ] {
            assert_eq!(lightened(text, &check_patterns(text)), expected);
        }
    }
}
