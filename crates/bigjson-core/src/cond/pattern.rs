//! Regular expression literals (Conditions reference, sections 2.6 and 14.5).

use std::fmt;
use std::sync::Arc;

use bigjson_text::{Text, filters};
use regex::RegexBuilder;

use super::search::Search;
use crate::limits::{CONDITION_PATTERN_MAX_BYTES, KIB};

/// `/pattern/flags`, compiled.
#[derive(Clone)]
pub(crate) struct Pattern {
    /// What stands between the slashes, as typed.
    pub(super) source: String,
    /// The flags, as typed.
    pub(super) flags: String,
    pub(crate) search: Arc<Search>,
}

impl fmt::Debug for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "/{}/{}", self.source, self.flags)
    }
}

#[cfg(test)]
thread_local! {
    /// How many expressions this thread has compiled.
    pub(super) static COMPILED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The most memory that one compiled expression may need. This is the default of
/// the crate, written down so that it cannot change without a sign.
///
/// It bounds the time of a search only badly. So a long one can be stopped: see
/// [`Search`].
const COMPILED_MAX_BYTES: usize = 10 * 1024 * 1024;

/// The longest expression that is made of plain characters and `|` alone: a list of 20,000
/// words fits. To read one takes little memory for each character, but not nothing.
const PLAIN_PATTERN_MAX_BYTES: u64 = 256 * KIB;

/// Whether an expression, without its slashes and flags, is refused for its length. What it takes to read one is not bound by
/// [`COMPILED_MAX_BYTES`]: classes that are repeated can need a gigabyte before they are
/// refused.
#[must_use]
pub fn is_too_long(source: &str) -> bool {
    let length = source.len() as u64;
    length > PLAIN_PATTERN_MAX_BYTES || (length > CONDITION_PATTERN_MAX_BYTES && !is_plain(source))
}

/// Whether an expression has no part that stands for something else than itself, but for
/// `|`. A character of punctuation with a `\` before it is itself. `\<` and `\>` are the
/// beginning and the end of a word.
fn is_plain(source: &str) -> bool {
    let mut characters = source.chars();
    while let Some(character) = characters.next() {
        let is_plain = match character {
            '\\' => characters
                .next()
                .is_some_and(|next| next.is_ascii_punctuation() && !"<>".contains(next)),
            _ => !"[().*+?{^$".contains(character),
        };
        if !is_plain {
            return false;
        }
    }
    true
}

impl Pattern {
    /// Compiles a literal. The error is the message for the user.
    pub(crate) fn new(source: &str, flags: &str) -> Result<Self, Text> {
        if is_too_long(source) {
            return Err(filters::PATTERN_TOO_LARGE.clone());
        }
        if let Some(flag) = flags.chars().find(|flag| !"imsx".contains(*flag)) {
            return Err(filters::flag_not_supported(flag));
        }
        let has = |flag: char| flags.contains(flag);
        if "imsx".chars().any(|flag| flags.matches(flag).count() > 1) {
            return Err(filters::PATTERN_NOT_VALID.clone());
        }
        #[cfg(test)]
        COMPILED.with(|compiled| compiled.set(compiled.get() + 1));
        let regex = RegexBuilder::new(source)
            .case_insensitive(has('i'))
            .multi_line(has('m'))
            .dot_matches_new_line(has('s'))
            .ignore_whitespace(has('x'))
            .size_limit(COMPILED_MAX_BYTES)
            .build()
            .map_err(|error| message(&error).clone())?;
        Ok(Self {
            source: source.to_owned(),
            flags: flags.to_owned(),
            search: Arc::new(Search::new(regex, source, flags)),
        })
    }
}

/// The crate tells its reasons apart only in the text of the error, in the last
/// line. The text before that line holds the pattern, so it must not be looked
/// at.
fn message(error: &regex::Error) -> &'static Text {
    match error {
        regex::Error::CompiledTooBig(_) => &filters::PATTERN_TOO_LARGE,
        regex::Error::Syntax(text) => {
            // not a text: what stands before the reason in the error of the regex crate
            let reason = text.rsplit("error: ").next().unwrap_or_default();
            if reason.starts_with("look-around") {
                &filters::LOOK_AROUND
            } else if reason.starts_with("backreferences") {
                &filters::BACK_REFERENCES
            } else {
                &filters::PATTERN_NOT_VALID
            }
        }
        _ => &filters::PATTERN_NOT_VALID,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Highlight, Link, TextSpan, compile, compile_chain};
    use super::*;

    const LONGEST: usize = CONDITION_PATTERN_MAX_BYTES as usize;
    const LONGEST_PLAIN: usize = PLAIN_PATTERN_MAX_BYTES as usize;

    /// The message, and whether the expression was read.
    fn read(source: &str, flags: &str) -> (Option<String>, bool) {
        let before = COMPILED.get();
        let message = Pattern::new(source, flags).err().map(String::from);
        (message, COMPILED.get() > before)
    }

    fn refused_unread() -> (Option<String>, bool) {
        (Some(filters::PATTERN_TOO_LARGE.to_string()), false)
    }

    /// Different words of 8 letters with a bar between them.
    fn words(count: usize) -> Vec<String> {
        let letter = |rest: usize| char::from(b'a' + u8::try_from(rest % 26).expect("a letter"));
        (0..count)
            .map(|word| {
                let mut rest = word * 7_919;
                let mut next = || {
                    let one = letter(rest);
                    rest /= 26;
                    one
                };
                (0..8).map(|_| next()).collect()
            })
            .collect()
    }

    #[test]
    fn a_long_pattern_is_refused_before_it_is_read() {
        let classes = |count: usize| r"\W1".repeat(count);
        let short = classes(LONGEST / 3);
        assert_eq!(short.len(), 8_190);
        // Read as before: the crate refuses it itself.
        let refused_by_the_crate = (Some(filters::PATTERN_TOO_LARGE.to_string()), true);
        assert_eq!(read(&short, ""), refused_by_the_crate);
        // The longest one, and one byte more.
        assert_eq!(read(&format!("{short}11"), ""), refused_by_the_crate);
        assert_eq!(read(&format!("{short}111"), ""), refused_unread());
        // Bytes count, not characters.
        assert_eq!(read(&format!("{short}é"), ""), refused_by_the_crate);
        let across = format!("{short}1é");
        assert_eq!((across.len(), across.chars().count()), (8_193, 8_192));
        assert_eq!(read(&across, ""), refused_unread());
        // The length is told before anything about the flags.
        assert_eq!(read(&across, "g"), refused_unread());
        assert_eq!(read(&across, "ii"), refused_unread());
        // One that compiles, at the same border.
        let dots = |count: usize| ".".repeat(count);
        assert_eq!(read(&dots(LONGEST), ""), (None, true));
        assert_eq!(read(&dots(LONGEST + 1), ""), refused_unread());
        assert!(
            read(&short, "g")
                .0
                .is_some_and(|said| said.contains("\"g\""))
        );
    }

    #[test]
    fn a_long_list_of_words_is_taken() {
        let list = words(20_000);
        assert_eq!(read(&list.join("|"), ""), (None, true));
        assert_eq!(read(&list.join(r"\.|"), ""), (None, true));
        for other in [r"\d", "("] {
            let source = format!("{}|{other}", list.join("|"));
            assert_eq!(read(&source, ""), refused_unread(), "{other}");
        }
        // The longest one, and one byte more.
        let mut longest = words(LONGEST_PLAIN / 9 + 1).join("|");
        longest.truncate(LONGEST_PLAIN);
        assert_eq!(longest.len(), 262_144);
        assert_eq!(read(&longest, ""), (None, true));
        longest.push('a');
        assert_eq!(read(&longest, ""), refused_unread());
    }

    #[test]
    fn what_is_plain() {
        for one in r"\[().*+?{^$".chars() {
            assert!(!is_plain(&one.to_string()), "{one}");
            assert!(!is_plain(&format!("ab{one}")), "{one}");
            assert!(is_plain(&format!(r"ab\{one}c")), "{one}");
        }
        for plain in [
            "", "|", "a|b", "a b", "é|漢", "]}", "#", "/", "<>", r"\/", r"\-\|",
        ] {
            assert!(is_plain(plain), "{plain}");
        }
        for other in [
            r"\n", r"\b", r"\d", r"\1", r"\x41", r"\pL", r"\<", r"\>", r"\é", r"\ ", r"a\\\",
        ] {
            assert!(!is_plain(other), "{other}");
        }

        // The same through the length that is allowed, whatever the flags are: a blank is
        // plain with `x`, too.
        let long = |piece: &str| piece.repeat(LONGEST / piece.len() + 1);
        assert_eq!(read(&long(r"\.b|"), ""), (None, true));
        assert_eq!(read(&long("a |b"), "x"), (None, true));
        assert_eq!(read(&long(r"\<b|"), ""), refused_unread());
    }

    #[test]
    fn the_place_of_a_long_pattern() {
        let long = r"\W1".repeat(LONGEST / 3 + 1);
        // The place counts in UTF-16 units.
        let before = "é matches /ok/ and b matches ";
        let start = before.encode_utf16().count();
        let span = TextSpan {
            start,
            end: start + long.len() + "//i".len(),
        };
        let compiled = COMPILED.get();
        let error = compile(&format!("{before}/{long}/i and c"))
            .err()
            .expect("it is too long");
        assert_eq!(COMPILED.get() - compiled, 1, "the first one only");
        assert_eq!(
            (error.to_string(), error.span()),
            (filters::PATTERN_TOO_LARGE.to_string(), span)
        );

        // As one of several stages, where the spans count in its own text.
        let text = format!("/{long}/");
        let links = [("a", false), (text.as_str(), true)];
        let links = links.map(|(text, is_rest)| Link {
            text,
            is_rest,
            is_search: false,
            search_in: None,
        });
        let refused = compile_chain(&links).err().expect("it is too long");
        assert_eq!(
            (refused.link, refused.error.to_string()),
            (1, filters::PATTERN_TOO_LARGE.to_string())
        );
        assert_eq!(
            refused.error.span(),
            TextSpan {
                start: 0,
                end: text.len()
            }
        );

        // What is long and plain is marked in the records.
        let list = words(1_000).join("|");
        assert!(list.len() > LONGEST);
        let condition = compile(&format!("a matches /{list}/i")).expect("it compiles");
        let marked = Highlight::Pattern {
            pattern: list,
            flags: "i".to_owned(),
        };
        assert_eq!(condition.highlights(), [marked]);
    }
}
