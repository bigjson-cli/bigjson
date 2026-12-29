//! Reads a query for the editor: at each key again, although its patterns can be dear.
//!
//! A pattern of a few letters can take a tenth of a second and tens of megabytes to compile,
//! and a query has up to 16 of them, those in its conditions among them. The analysis runs none,
//! so it needs only to know which are sound and what is wrong with the others. It remembers that
//! and not the compiled patterns, and the lexer gets a cheap pattern for each sound one.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use bigjson_text::Text;

use super::super::lexer::{ANY_PATTERN, Lexeme, tokens_with};
use super::super::{Query, QueryError, read as read_tokens};
use crate::cond::Pattern;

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
    /// As [`compile`](super::super::compile) of the same text, but its patterns find anything.
    pub(super) query: Result<Query, QueryError>,
}

/// Reads a text that is not too long for a query. The errors are those of
/// [`compile`](super::super::compile).
pub(super) fn read(text: &str) -> Reading {
    let tokens = tokens_with(text, &mut check);
    let query = read_tokens(text, &tokens);
    Reading { tokens, query }
}

/// A pattern with its slashes and flags, and what is wrong with it.
type Checked = (String, Option<Text>);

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
    fn find(&mut self, literal: &str) -> Option<Option<Text>> {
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
    literal.len() + message.as_ref().map_or(0, |message| message.as_str().len())
}

/// A pattern as far as the analysis needs it, or what is wrong with it. It is compiled only when
/// nobody remembers it, and no more than one at a time is in memory.
fn check(source: &str, flags: &str) -> Result<Pattern, Text> {
    if flags.len() > FLAGS.len() || flags.contains(|flag| !FLAGS.contains(flag)) {
        // It is refused for them, unread. They can be as long as the text.
        return Pattern::new(source, flags);
    }
    let literal = format!("/{source}/{flags}");
    let remembered = || REMEMBERED.lock().unwrap_or_else(PoisonError::into_inner);
    let known = remembered().find(&literal);
    let message = known.unwrap_or_else(|| {
        #[cfg(test)]
        COMPILED.with(|compiled| compiled.set(compiled.get() + 1));
        // Others go on meanwhile.
        let message = Pattern::new(source, flags).err();
        remembered().put((literal, message.clone()));
        message
    });
    message.map_or_else(|| Ok(ANY_PATTERN.clone()), Err)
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
        // Those of conditions are remembered as the others are.
        let filter = |a: &str| format!("$.filter(a matches /once{a}/i and /oncemore{a}/)");
        assert_eq!(compiled(&filter("1")), 1);
        assert_eq!(compiled(&filter("1")), 0);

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
}
