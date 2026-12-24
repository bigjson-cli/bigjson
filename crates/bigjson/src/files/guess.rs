//! How much memory a filter will take, guessed from its text alone, before it is
//! compiled: compiling is what takes the memory. The core does not tell it.
//!
//! A regular expression takes memory twice: for itself, and for each thread that
//! searches with it. A search makes the states of an automaton as it needs them
//! and keeps them, up to a limit. `.{200}` after a common beginning fills that
//! limit with a text of a few hundred characters, and `time out` never does. So
//! the guess is about how many states there can be.
//!
//! It is meant to be right within a factor of two or so where the memory is large.
//! `tests/memory.rs` compares it with what a process really takes.

use bigjson_core::limits::{KIB, MIB};

/// What a condition was measured to take for each byte of its text, and for each
/// word in it that is no text in quotes. The worst are names inside of `any`.
const TEXT_BYTE_BYTES: u64 = 20;
const WORD_BYTES: u64 = 1_900;

/// What a compiled expression takes for itself, for each character, for a class
/// such as `\d`, and for one of very many characters such as `\w`.
const PATTERN_BYTES: u64 = 120 * KIB;
const CHARACTER_BYTES: u64 = 300;
const CLASS_BYTES: u64 = 8 * KIB;
const LARGE_CLASS_BYTES: u64 = 64 * KIB;

/// The core refuses an expression that takes more than 10 MiB when it is compiled.
/// What it keeps beside that for long texts takes about as much again.
const COMPILED_MAX_BYTES: u64 = 11 * MIB;

/// What each thread keeps for its searches: up to 2 MiB in each automaton. There
/// are three of them, but the second and the third are only for long texts.
const THREAD_BYTES: u64 = 60 * KIB;
const AUTOMATON_MAX_BYTES: u64 = 2 * MIB;
const AUTOMATONS: u64 = 2;

/// A text that needs so many states of one automaton hardly exists.
const DOUBLINGS_MAX: u64 = 12;
/// The states in the middle of a character of a large class.
const LARGE_CLASS_STATES: u64 = 120;

/// The words after which a `/` begins an expression. After any other it divides.
const KEYWORDS: [&str; 11] = [
    "and",
    "or",
    "not",
    "in",
    "is",
    "contains",
    "icontains",
    "startswith",
    "endswith",
    "matches",
    "date",
];

/// The guess for the text of a filter that `threads` test records with.
pub(crate) fn filter_bytes(text: &str, threads: usize) -> u64 {
    let (patterns, words) = scan(text);
    let own = text.len() as u64 * TEXT_BYTE_BYTES + words * WORD_BYTES;
    let patterns = patterns
        .iter()
        .map(|pattern| pattern_bytes(pattern, threads));
    patterns.fold(own, u64::saturating_add)
}

/// The regular expressions in the text of a condition, as the language finds them,
/// and the number of words outside of quotes.
fn scan(text: &str) -> (Vec<&str>, u64) {
    let (mut patterns, mut words) = (Vec::new(), 0);
    let mut divides = false;
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let mut length = first.len_utf8();
        match first {
            '"' | '\'' => {
                length = closed(rest, first, false).unwrap_or(rest.len());
                divides = true;
            }
            '/' if !divides => {
                let end = closed(rest, '/', true);
                length = end.unwrap_or(rest.len());
                patterns.push(&rest[1..end.map_or(rest.len(), |end| end - 1)]);
                divides = true;
                // The flags.
                let flags = rest[length..].bytes().take_while(u8::is_ascii_alphabetic);
                length += flags.count();
            }
            _ if first.is_alphanumeric() || first == '_' || first == '$' => {
                let is_part = |other: char| other.is_alphanumeric() || other == '_';
                let end = rest[length..].find(|other| !is_part(other));
                length = end.map_or(rest.len(), |end| length + end);
                let word = &rest[..length];
                words += u64::from(!first.is_numeric());
                divides = !KEYWORDS
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(word));
            }
            _ if first.is_whitespace() || first == '\u{feff}' => {}
            _ => divides = matches!(first, ')' | ']' | '.'),
        }
        rest = &rest[length..];
    }
    (patterns, words)
}

/// The length of what stands between two `end`, both included.
fn closed(text: &str, end: char, has_classes: bool) -> Option<usize> {
    let mut in_class = false;
    let mut characters = text.char_indices().skip(1);
    while let Some((at, character)) = characters.next() {
        match character {
            '\\' => {
                characters.next();
            }
            '[' if has_classes => in_class = true,
            ']' if has_classes => in_class = false,
            _ if character == end && !in_class => return Some(at + 1),
            _ => {}
        }
    }
    None
}

/// What a part of an expression comes to, with what is repeated counted as often
/// as it is repeated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Part {
    bytes: u64,
    characters: u64,
    /// Those that fit many characters, so that a search can be at many places of
    /// the expression at once.
    wide: u64,
    /// The large ones among them.
    large: u64,
    /// It holds a `|`.
    is_choice: bool,
    /// How often the number of states can double: see [`is_steady`].
    doublings: u64,
}

impl Part {
    fn plus(self, other: Self) -> Self {
        Self {
            bytes: self.bytes.saturating_add(other.bytes),
            characters: self.characters.saturating_add(other.characters),
            wide: self.wide.saturating_add(other.wide),
            large: self.large.saturating_add(other.large),
            doublings: self.doublings.saturating_add(other.doublings),
            is_choice: self.is_choice,
        }
    }

    fn times(self, count: u64) -> Self {
        Self {
            bytes: self.bytes.saturating_mul(count),
            characters: self.characters.saturating_mul(count),
            wide: self.wide.saturating_mul(count),
            large: self.large.saturating_mul(count),
            doublings: self.doublings.saturating_mul(count),
            is_choice: false,
        }
    }

    fn character(length: usize) -> Self {
        Self {
            bytes: CHARACTER_BYTES * length as u64,
            characters: 1,
            ..Self::default()
        }
    }

    fn class(bytes: u64) -> Self {
        Self {
            bytes,
            characters: 1,
            wide: 1,
            large: u64::from(bytes >= LARGE_CLASS_BYTES),
            doublings: 1,
            is_choice: false,
        }
    }
}

fn pattern_bytes(pattern: &str, threads: usize) -> u64 {
    // The flags in front, such as `(?i)`, do not matter here.
    let flags = pattern.strip_prefix("(?").and_then(|rest| {
        let length = rest.find(|other: char| !other.is_ascii_alphabetic() && other != '-')?;
        rest[length..].strip_prefix(')')
    });
    let pattern = flags.unwrap_or(pattern);
    let mut part = measure(pattern);
    // More than these are refused anyway, and the numbers stay small.
    part.characters = part.characters.min(MIB);
    if is_steady(pattern) {
        part.doublings = 0;
    }
    let compiled = part.bytes.saturating_add(PATTERN_BYTES);
    let compiled = compiled.min(COMPILED_MAX_BYTES);
    // Different characters lead to different states.
    let mut known = [false; 128];
    pattern
        .bytes()
        .filter(u8::is_ascii)
        .for_each(|byte| known[usize::from(byte)] = true);
    let different = known.iter().filter(|known| **known).count() as u64;
    let columns = (2 * different + 8 * part.wide.min(4)).max(if part.large > 0 { 128 } else { 0 });
    let columns = columns.min(256).next_power_of_two();

    let begun = part.characters + 1 + LARGE_CLASS_STATES * part.large.min(40);
    let states = begun.saturating_add(2 << part.doublings.min(DOUBLINGS_MAX));
    let state_bytes = 60 + 4 * columns + 2 * part.characters;
    let automaton = states.saturating_mul(state_bytes).min(AUTOMATON_MAX_BYTES);
    // Lists as long as the expression.
    let thread = THREAD_BYTES + compiled / 4 + AUTOMATONS * automaton;
    compiled + threads as u64 * thread
}

/// Whether a search is only ever at one place of an expression, or at places that
/// follow from each other: it is tied to the beginning of the text and all is
/// there a fixed number of times, or it is the same thing over and over, with at
/// most some plain characters after it. Then the states do not double.
///
/// They do when a search has to remember which of the last characters began a
/// match: `a.{20}b` has two answers for each of twenty.
fn is_steady(pattern: &str) -> bool {
    if pattern.starts_with('^') {
        return !pattern.contains(['*', '+', '?', ',', '|']);
    }
    let first = match pattern.chars().next() {
        Some('[') => class(pattern).0,
        Some('\\') => escaped(pattern).0,
        Some('.') => 1,
        _ => return false,
    };
    let rest = &pattern[first..];
    let rest = rest.strip_prefix('{').map_or(rest, |counts| {
        counts.find('}').map_or("", |end| &counts[end + 1..])
    });
    let rest = rest.trim_start_matches(['*', '+', '?']);
    !rest.contains(['.', '*', '+', '?', '[', '(', '|', '{', '\\'])
}

fn measure(pattern: &str) -> Part {
    // For each open group what is in it so far, and first what is outside.
    let mut groups = vec![Part::default()];
    let mut last = Part::default();
    // Whether a match of a word can begin here only after something that ends
    // every other match of that word.
    let mut is_apart = true;
    let mut rest = pattern;
    while let Some(character) = rest.chars().next() {
        let mut length = character.len_utf8();
        let mut part = match character {
            '(' => {
                groups.push(Part::default());
                Part::default()
            }
            ')' if groups.len() > 1 => {
                let mut group = groups.pop().unwrap_or_default();
                // One of several is as good as a class.
                if group.is_choice {
                    group.wide += 1;
                    group.doublings += 1;
                }
                group.is_choice = false;
                group
            }
            '|' => {
                if let Some(group) = groups.last_mut() {
                    group.is_choice = true;
                }
                Part::default()
            }
            '{' => {
                length = rest.find('}').map_or(rest.len(), |end| end + 1);
                let counts = rest[1..length].split(|other: char| !other.is_ascii_digit());
                let most = counts.filter_map(|count| count.parse::<u64>().ok()).max();
                // It was counted once already.
                last.times(most.unwrap_or(1).saturating_sub(1))
            }
            '\\' => {
                let (escape, part) = escaped(rest);
                length = escape;
                part
            }
            '[' => {
                let (class, part) = class(rest);
                length = class;
                part
            }
            '.' => Part::class(4 * KIB),
            // What is before it can be there again and again.
            '*' | '+' => Part {
                wide: u64::from(last.wide == 0),
                doublings: u64::from(last.wide == 0 || last.doublings > 0),
                ..Part::default()
            },
            _ => Part::character(length),
        };
        // `-[0-9a-f]{4}`: each `-` ends what has begun before it.
        if is_apart && part.wide == 1 && is_word_class(&rest[..length]) {
            part.doublings = 0;
        }
        is_apart = is_separator(&rest[..length]);
        if let Some(group) = groups.last_mut() {
            *group = group.plus(part);
        }
        last = part;
        rest = &rest[length..];
    }
    groups.into_iter().fold(Part::default(), Part::plus)
}

/// Whether this part of an expression is a class of nothing but letters, digits
/// and `_`.
fn is_word_class(part: &str) -> bool {
    let Some(inner) = part.strip_prefix('[') else {
        return matches!(part, r"\d" | r"\w");
    };
    let inner = inner.strip_suffix(']').unwrap_or_default();
    let is_word = |other: char| other.is_ascii_alphanumeric() || other == '_';
    // A `-` between two of them makes a range.
    !inner.is_empty()
        && inner
            .split('-')
            .all(|side| !side.is_empty() && side.chars().all(is_word))
}

/// Whether this part is one character that no such class has, or the beginning of
/// the text.
fn is_separator(part: &str) -> bool {
    let part = part
        .strip_prefix('\\')
        .filter(|rest| !rest.is_empty())
        .map_or_else(|| if part == "." { "" } else { part }, |escaped| escaped);
    let mut characters = part.chars();
    let is_one = characters
        .next()
        .is_some_and(|one| "^-.:/,;@=%&~\"'<>!".contains(one));
    is_one && characters.next().is_none()
}

/// The length of what begins with a backslash, and what it comes to.
fn escaped(text: &str) -> (usize, Part) {
    let Some(kind) = text[1..].chars().next() else {
        return (text.len(), Part::default());
    };
    let mut length = 1 + kind.len_utf8();
    let rest = &text[length..];
    // `\p{Greek}`, `\x{e9}`: this is no repetition. And `\pL` is one class.
    if "pPxuU".contains(kind) && rest.starts_with('{') {
        length += rest.find('}').map_or(rest.len(), |end| end + 1);
    } else if "pP".contains(kind) {
        length += rest.chars().next().map_or(0, char::len_utf8);
    }
    let part = match kind {
        'p' if is_script(&text[2..length]) => Part::class(CLASS_BYTES),
        'w' | 'W' | 'p' | 'P' => Part::class(LARGE_CLASS_BYTES),
        'd' | 'D' | 's' | 'S' => Part::class(CLASS_BYTES),
        _ => Part::character(1),
    };
    (length, part)
}

/// Whether a class is one of these scripts, which are far smaller than the classes
/// that go over all of them.
fn is_script(name: &str) -> bool {
    const SCRIPTS: [&str; 10] = [
        "Arabic", "Cyrillic", "Greek", "Han", "Hangul", "Hebrew", "Hiragana", "Katakana", "Latin",
        "Thai",
    ];
    let name = name.trim_matches(['{', '}']);
    SCRIPTS
        .iter()
        .any(|script| script.eq_ignore_ascii_case(name))
}

/// The same for `[…]`, with the classes in it: they become one.
fn class(text: &str) -> (usize, Part) {
    let (mut depth, mut length, mut bytes) = (0_usize, 0, 2 * KIB);
    while let Some(character) = text[length..].chars().next() {
        let (step, part) = match character {
            '\\' => escaped(&text[length..]),
            other => (other.len_utf8(), Part::character(other.len_utf8())),
        };
        bytes = bytes.max(part.bytes);
        // A `]` that comes first stands for itself.
        let is_first = text[1..length.max(1)].chars().all(|other| other == '^');
        length += step;
        match character {
            '[' => depth += 1,
            ']' if !(depth == 1 && is_first) => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            break;
        }
    }
    (length, Part::class(bytes))
}

#[cfg(test)]
mod tests {
    use bigjson_core::cond::{Highlight, compile};

    use super::*;

    /// Every condition of the cases file, and some with a `/` in odd places.
    #[test]
    fn the_expressions_of_a_text_are_found() {
        let cases = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/superpowers/specs/2026-12-23-bigjson-conditions-cases.json"
        ));
        let cases: Vec<serde_json::Value> = serde_json::from_str(cases).expect("JSON");
        let cases = cases.iter().filter_map(|case| case["condition"].as_str());
        let own = [
            "/a/ and b / 2 > 1 or c matches /d[/]e\\/{2}/i",
            "any(items, . / 2 > 1) and not /x/",
            "\"/a/\" and 'it\\'s /b/' and /c/",
            "(a + 1) / 2 == 1 / b and (/x/ or /y/)",
            "$bytes / 2 > 1 and \"a b\" / 1 == 2 or a.b[0] / 2 == 1 and /q/",
            "A MATCHES /x/ AND /y/",
        ];
        let mut found = 0;
        for text in cases.chain(own) {
            let Ok(condition) = compile(text) else {
                continue;
            };
            let wanted = condition.highlights().iter();
            let wanted: Vec<&str> = wanted
                .filter_map(|highlight| match highlight {
                    Highlight::Pattern { pattern, .. } => Some(pattern.as_str()),
                    Highlight::Text { .. } => None,
                })
                .collect();
            // Of `a == /x/` the language says nothing to mark, but it compiles it.
            let scanned = scan(text).0;
            let mut rest = scanned.iter();
            let has_all = wanted.iter().all(|one| rest.any(|other| other == one));
            assert!(has_all, "{text}: {scanned:?}, not {wanted:?}");
            if own.contains(&text) {
                assert_eq!(scanned, wanted, "{text}");
            }
            found += wanted.len();
        }
        assert!(found > 20, "{found}");
    }

    #[test]
    fn a_long_text_counts() {
        let list = format!("a in [{}]", vec!["\"abcdefgh\""; 90_000].join(","));
        // About 11 MB were measured for it.
        let guessed = filter_bytes(&list, 4);
        assert!((10 * MIB..30 * MIB).contains(&guessed), "{guessed}");
        assert!(filter_bytes("a == 1", 64) < MIB);
        // About 27 MB for this one.
        let words = vec!["a"; 20_000].join(" or ");
        let guessed = filter_bytes(&words, 4);
        assert!((20 * MIB..100 * MIB).contains(&guessed), "{guessed}");
    }

    #[test]
    fn whatever_is_in_an_expression_it_ends() {
        for pattern in [
            "",
            "[]a]",
            "[^]]{3}",
            "[[a]&&[b]]",
            "\\",
            "a{",
            "é{2}",
            ")",
            "((",
            "[",
            "\\p",
            "\\p{",
            "\\pé",
            "{3}",
            "a{99999999999999999999}",
            "((a{9999}){9999}){9999}{9999}{9999}",
            "^",
            ".",
            "|",
        ] {
            assert!(pattern_bytes(pattern, 1_000) > 0, "{pattern}");
        }
        let most = COMPILED_MAX_BYTES + 4 * MIB + COMPILED_MAX_BYTES / 4 + THREAD_BYTES;
        assert_eq!(pattern_bytes(r"(\w{1000}){1000}a.", 1), most);
    }
}
