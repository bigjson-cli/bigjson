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

use bigjson_core::cond::is_too_long;
use bigjson_core::limits::{KIB, MIB};

/// What a condition was measured to take for each byte of its text, and for each
/// word in it that is no text in quotes. The worst are names inside of `any`.
const TEXT_BYTE_BYTES: u64 = 20;
const WORD_BYTES: u64 = 1_900;
/// The same for each sign that is no bracket that closes and no comma, and for each
/// number. The worst are the `[0]` of a long path.
const SIGN_BYTES: u64 = 200;
const NUMBER_BYTES: u64 = 60;

/// What a compiled expression takes for itself, for each character, for a class
/// such as `\d`, and for one of very many characters such as `\w`.
const PATTERN_BYTES: u64 = 120 * KIB;
const CHARACTER_BYTES: u64 = 300;
const CLASS_BYTES: u64 = 8 * KIB;
const LARGE_CLASS_BYTES: u64 = 64 * KIB;
/// And for each range of characters in brackets, `a-z` or only `a`.
const ASCII_RANGE_BYTES: u64 = 8;
const RANGE_BYTES: u64 = 160;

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
/// So many places where a match can go on or not are no matter: a date and a UUID have as
/// many, and need few states.
const TURNS_FREE: u64 = 4;
/// The states in the middle of a character of a large class, at most.
const LARGE_CLASS_STATES: u64 = 120;

/// The language compiles no more expressions than this of one text.
const PATTERNS_MAX: usize = 100;

/// The guess for the text of a filter that `threads` test records with.
pub(crate) fn filter_bytes(text: &str, threads: usize) -> u64 {
    let (patterns, own) = scan(text);
    let own = text.len() as u64 * TEXT_BYTE_BYTES + own;
    let patterns = patterns
        .iter()
        // The core refuses the others before it reads them.
        .filter(|(pattern, _)| !is_too_long(pattern))
        .map(|(pattern, flags)| pattern_bytes(pattern, flags, threads));
    patterns.fold(own, u64::saturating_add)
}

/// The same for the search of the page: the core makes an expression of it, in any letter
/// case, in which each character stands for itself.
pub(crate) fn search_bytes(text: &str, threads: usize) -> u64 {
    let mut pattern = String::with_capacity(text.len());
    for character in text.chars() {
        if character.is_ascii_punctuation() {
            pattern.push('\\');
        }
        pattern.push(character);
    }
    if is_too_long(&pattern) {
        return 0;
    }
    pattern_bytes(&pattern, "i", threads)
}

/// What stands before a place in the text of a condition, as far as it says what a
/// `/` or a word at that place is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Before {
    /// Something that can be divided: a `/` after it divides.
    Operand,
    /// A dot that ends here. The word that touches it is a name.
    Dot(usize),
    Is,
    IsNot,
    /// After all else a `/` begins an expression.
    Other,
}

/// The regular expressions in the text of a condition with their flags, and what the
/// words, the numbers and the signs outside of quotes come to.
///
/// It follows the lexer of the core step by step. The core gives its tokens only
/// together with the compiled expressions, and here nothing may be compiled yet.
/// Where a text is no condition the two can differ: then nothing is opened.
fn scan(text: &str) -> (Vec<(&str, &str)>, u64) {
    let (mut patterns, mut bytes) = (Vec::new(), 0);
    let mut before = Before::Other;
    let mut at = 0;
    while let Some(first) = text[at..].chars().next() {
        let rest = &text[at..];
        let mut length = first.len_utf8();
        match first {
            _ if first.is_whitespace() || first == '\u{feff}' => {}
            '"' | '\'' => {
                length = closed(rest, first, false).unwrap_or(rest.len());
                before = Before::Operand;
            }
            '/' if !matches!(before, Before::Operand | Before::Dot(_)) => {
                let Some(end) = closed(rest, '/', true) else {
                    break;
                };
                let flags = rest[end..].bytes().take_while(u8::is_ascii_alphabetic);
                length = end + flags.count();
                // The words behind the last expression that counts still count.
                if patterns.len() < PATTERNS_MAX {
                    patterns.push((&rest[1..end - 1], &rest[end..length]));
                }
                before = Before::Operand;
            }
            '0'..='9' => {
                length = number_length(rest);
                bytes += NUMBER_BYTES;
                before = Before::Operand;
            }
            '$' => {
                let letters = rest[1..].bytes().take_while(u8::is_ascii_alphabetic);
                length += letters.count();
                bytes += WORD_BYTES;
                before = Before::Operand;
            }
            // `a-b` is no condition, but `date-time` is one word.
            _ if first.is_alphabetic() || first == '_' => {
                let is_part = |other: char| other.is_alphanumeric() || other == '_';
                let end = rest[length..].find(|other| !is_part(other));
                length = end.map_or(rest.len(), |end| length + end);
                let is_date = rest[..length].eq_ignore_ascii_case("date");
                let time = "-time".len();
                if is_date
                    && let Some(more) = rest.get(length..length + time)
                    && more.eq_ignore_ascii_case("-time")
                    && !rest[length + time..].starts_with(is_part)
                {
                    length += time;
                }
                bytes += WORD_BYTES;
                before = after_word(before, at, &rest[..length]);
            }
            ')' | ']' => before = Before::Operand,
            ',' => before = Before::Other,
            // The name behind it is counted.
            '.' => before = Before::Dot(at + 1),
            // `is !email` is `is not email`.
            '!' if before == Before::Is && !rest.starts_with("!=") => before = Before::IsNot,
            _ => {
                bytes += SIGN_BYTES;
                before = Before::Other;
            }
        }
        at += length;
    }
    (patterns, bytes)
}

/// What a word at `at` is depends on what stands before it.
fn after_word(before: Before, at: usize, word: &str) -> Before {
    if before == Before::Dot(at) {
        return Before::Operand;
    }
    match (word.to_lowercase().as_str(), before) {
        ("not", Before::Is) => Before::IsNot,
        ("not", _) => Before::Other,
        // The name of a kind.
        (_, Before::Is | Before::IsNot) => Before::Other,
        ("is", _) => Before::Is,
        (
            "and" | "or" | "in" | "contains" | "icontains" | "startswith" | "endswith" | "matches",
            _,
        ) => Before::Other,
        _ => Before::Operand,
    }
}

/// The length of a number: `12`, `1.5`, `1e-3`.
fn number_length(text: &str) -> usize {
    let digits = |from: usize| {
        let digits = text[from..].bytes().take_while(u8::is_ascii_digit);
        digits.count()
    };
    let mut length = digits(0);
    if text[length..].starts_with('.') && digits(length + 1) > 0 {
        length += 1 + digits(length + 1);
    }
    if text[length..].starts_with(['e', 'E']) {
        let sign = usize::from(text[length + 1..].starts_with(['+', '-']));
        let exponent = digits(length + 1 + sign);
        if exponent > 0 {
            length += 1 + sign + exponent;
        }
    }
    length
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
    /// The states in the middle of their characters.
    middles: u64,
    /// It holds a `|`.
    is_choice: bool,
    /// How often the number of states can double: see [`is_steady`].
    doublings: u64,
    /// How many places there are where the next characters decide whether a match that has
    /// begun goes on, though each such place ends all others: the `\d` in `(-\d){30}`, the
    /// `b?` in `(b?a){30}`. Many of them double the states as well, when some of what they
    /// take can be the beginning of a match and some cannot.
    turns: u64,
}

impl Part {
    fn plus(self, other: Self) -> Self {
        Self {
            bytes: self.bytes.saturating_add(other.bytes),
            characters: self.characters.saturating_add(other.characters),
            wide: self.wide.saturating_add(other.wide),
            middles: self.middles.saturating_add(other.middles),
            doublings: self.doublings.saturating_add(other.doublings),
            turns: self.turns.saturating_add(other.turns),
            is_choice: self.is_choice,
        }
    }

    fn times(self, count: u64) -> Self {
        Self {
            bytes: self.bytes.saturating_mul(count),
            characters: self.characters.saturating_mul(count),
            wide: self.wide.saturating_mul(count),
            middles: self.middles.saturating_mul(count),
            doublings: self.doublings.saturating_mul(count),
            turns: self.turns.saturating_mul(count),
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
            middles: LARGE_CLASS_STATES * u64::from(bytes >= LARGE_CLASS_BYTES),
            doublings: 1,
            turns: 0,
            is_choice: false,
        }
    }
}

/// `flags` are those behind the expression.
fn pattern_bytes(pattern: &str, flags: &str, threads: usize) -> u64 {
    let bare = without_blanks(pattern);
    // Flags inside of it, `(?x)`, hold for a part of it. Here they hold for all.
    let has = |flag: char| flags.contains(flag) || sets(pattern, flag) || sets(&bare, flag);
    let flags = Flags {
        ignore_case: has('i'),
        many_lines: has('m'),
    };
    let as_written = guess(pattern, flags, threads);
    if !has('x') {
        return as_written;
    }
    // `\w {40}` repeats the `\w`. And where the flag holds only for a part, a `#` before it
    // begins no comment.
    let spaceless = pattern.replace(char::is_whitespace, "");
    [bare, spaceless]
        .iter()
        .map(|pattern| guess(pattern, flags, threads))
        .fold(as_written, u64::max)
}

/// The flags that matter for the memory.
#[derive(Clone, Copy)]
struct Flags {
    ignore_case: bool,
    /// `^` is at the beginning of each line.
    many_lines: bool,
}

/// Whether `(?…)` or `(?…:` somewhere in an expression sets or clears a flag.
fn sets(pattern: &str, flag: char) -> bool {
    pattern.split("(?").skip(1).any(|group| {
        let end = group.find(|other: char| !other.is_ascii_alphabetic() && other != '-');
        let (letters, rest) = group.split_at(end.unwrap_or(group.len()));
        rest.starts_with([':', ')']) && letters.contains(flag)
    })
}

/// An expression as the flag `x` reads it: without blanks and comments.
fn without_blanks(pattern: &str) -> String {
    let mut bare = String::with_capacity(pattern.len());
    let mut characters = pattern.chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' => {
                bare.push(character);
                bare.extend(characters.next());
            }
            '#' => {
                characters.find(|other| *other == '\n');
            }
            _ if character.is_whitespace() => {}
            _ => bare.push(character),
        }
    }
    bare
}

fn guess(pattern: &str, flags: Flags, threads: usize) -> u64 {
    // The flags in front, such as `(?i)`, do not matter here.
    let first = pattern.strip_prefix("(?").and_then(|rest| {
        let length = rest.find(|other: char| !other.is_ascii_alphabetic() && other != '-')?;
        rest[length..].strip_prefix(')')
    });
    let pattern = first.unwrap_or(pattern);
    let mut part = measure(pattern, flags);
    // More than these are refused anyway, and the numbers stay small.
    part.characters = part.characters.min(MIB);
    if is_steady(pattern, flags) {
        part.doublings = 0;
    }
    // Where a match begins only once, nothing has to be remembered of others.
    let begins_once =
        pattern.starts_with('^') && !flags.many_lines && !pattern.contains(['*', '+', '|']);
    if !begins_once {
        let more = part.turns.saturating_sub(TURNS_FREE);
        part.doublings = part.doublings.saturating_add(more).max(part.turns);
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
    let state_bytes = 60 + 4 * columns(part, different) + 2 * part.characters;
    let automaton = states(part).saturating_mul(state_bytes);
    let automaton = automaton.min(AUTOMATON_MAX_BYTES);
    // Lists as long as the expression.
    let thread = THREAD_BYTES + compiled / 4 + AUTOMATONS * automaton;
    compiled + threads as u64 * thread
}

/// How many kinds of bytes an automaton tells apart: each state has a place for each.
fn columns(part: Part, different: u64) -> u64 {
    let least = if part.middles > 0 { 128 } else { 0 };
    let columns = (2 * different + 8 * part.wide.min(4)).max(least);
    columns.min(256).next_power_of_two()
}

/// How many states an automaton can have.
fn states(part: Part) -> u64 {
    let begun = part.characters + 1 + part.middles.min(40 * LARGE_CLASS_STATES);
    begun.saturating_add(2 << part.doublings.min(DOUBLINGS_MAX))
}

/// Whether a search is only ever at one place of an expression, or at places that
/// follow from each other: it is tied to the beginning of the text and all is
/// there a fixed number of times, or it is the same thing over and over, with at
/// most some plain characters after it. Then the states do not double.
///
/// They do when a search has to remember which of the last characters began a
/// match: `a.{20}b` has two answers for each of twenty.
fn is_steady(pattern: &str, flags: Flags) -> bool {
    if pattern.starts_with('^') {
        return !flags.many_lines && !pattern.contains(['*', '+', '?', ',', '|']);
    }
    let first = match pattern.chars().next() {
        Some('[') => class(pattern, flags).0,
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

fn measure(pattern: &str, flags: Flags) -> Part {
    // For each open group what is in it so far, and first what is outside.
    let mut groups = vec![Part::default()];
    let mut last = Part::default();
    // Whether a match of a word can begin here only after something that ends
    // every other match of that word.
    let mut is_apart = true;
    // Whether the part before is followed by how often it is there: a `?` then says how
    // it is looked for.
    let mut is_counted = false;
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
                    group.wide = group.wide.saturating_add(1);
                    group.doublings = group.doublings.saturating_add(1);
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
                let counts: Vec<u64> = counts.filter_map(|count| count.parse().ok()).collect();
                let most = counts.iter().copied().max().unwrap_or(1);
                // It was counted once already.
                let mut more = last.times(most.saturating_sub(1));
                more.turns += u64::from(is_text(last) && counts.iter().any(|count| *count < most));
                more
            }
            '\\' => {
                let (escape, part) = escaped(rest);
                length = escape;
                part
            }
            '[' => {
                let (class, part) = class(rest, flags);
                length = class;
                part
            }
            '.' => Part::class(4 * KIB),
            // Whether it is `a?` or `a*?`, it repeats nothing.
            '?' => Part {
                turns: u64::from(!is_counted && is_text(last)),
                ..Part::default()
            },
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
            // Not once for each time that it is repeated: `\d{4}` goes on or not.
            if let Some(group) = groups.last_mut() {
                group.turns = group.turns.saturating_add(1);
            }
        }
        is_apart = is_separator(&rest[..length]);
        is_counted = matches!(character, '{' | '*' | '+' | '?');
        if let Some(group) = groups.last_mut() {
            *group = group.plus(part);
        }
        // `a{2}{3}` is six of them.
        last = if is_counted { last.plus(part) } else { part };
        rest = &rest[length..];
    }
    groups.into_iter().fold(Part::default(), Part::plus)
}

/// Whether nothing in a part fits more than one text.
fn is_text(part: Part) -> bool {
    part.characters > 0 && part.wide == 0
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
        // All but the digits is a large one, and all but the blanks is not.
        'w' | 'W' | 'p' | 'P' | 'D' => Part::class(LARGE_CLASS_BYTES),
        'd' | 's' | 'S' => Part::class(CLASS_BYTES),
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
fn class(text: &str, flags: Flags) -> (usize, Part) {
    let (mut depth, mut length, mut bytes) = (0_usize, 0, 2 * KIB);
    // What it names by itself: `a` and `b-d` as the first and the last one.
    let mut ranges: Vec<(char, char)> = Vec::new();
    let mut is_range = false;
    // Whether nothing but `^` stands behind the first bracket.
    let mut only_carets = true;
    while let Some(character) = text[length..].chars().next() {
        let step = if character == '\\' {
            let (step, part) = escaped(&text[length..]);
            // `\pL`, and `\x{e9}`, which is taken for one that has no neighbour.
            let is_long = step > 2 && part.wide == 0;
            let own = if is_long { RANGE_BYTES } else { part.bytes };
            if is_long || part.wide > 0 {
                bytes = bytes.saturating_add(own);
                // `[^\d]` is `\D`.
                if text.starts_with("[^") {
                    bytes = bytes.max(LARGE_CLASS_BYTES);
                }
            }
            step
        } else {
            character.len_utf8()
        };
        // A `]` that comes first stands for itself.
        let one = text[length..length + step].chars().next_back();
        let is_first = only_carets;
        only_carets &= length == 0 || character == '^';
        length += step;
        match character {
            '[' => depth += 1,
            ']' if !(depth == 1 && is_first) => depth -= 1,
            '-' if !ranges.is_empty() && !is_range => {
                is_range = true;
                continue;
            }
            _ => match (one, ranges.last_mut()) {
                (Some(one), Some(last)) if is_range => last.1 = one,
                (Some(one), _) => ranges.push((one, one)),
                _ => {}
            },
        }
        is_range = false;
        if depth == 0 {
            break;
        }
    }
    // Neighbours are one range.
    ranges.sort_unstable();
    let mut end = None;
    let (mut own, mut middles) = (0, 0);
    for (from, to) in ranges {
        let is_apart = end.is_none_or(|end: u32| u32::from(from) > end.saturating_add(1));
        if is_apart && from.is_ascii() {
            own += ASCII_RANGE_BYTES;
        } else if is_apart {
            own += RANGE_BYTES;
            middles += 1;
        }
        end = end.max(Some(u32::from(to)));
    }
    if flags.ignore_case {
        // Each letter has two forms then.
        own *= 2;
        middles *= 2;
    }
    let mut part = Part::class(bytes.saturating_add(own));
    part.middles = part.middles.max(middles).min(LARGE_CLASS_STATES);
    (length, part)
}

#[cfg(test)]
mod tests {
    use bigjson_core::cond::{TokenKind, analyze};
    use bigjson_core::kind::ContainerKind;

    use super::*;

    /// The expressions that the lexer of the core finds, with their slashes and
    /// flags. `None` when a part of the text is no token.
    fn expressions(text: &str) -> Option<Vec<String>> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let tokens = analyze(text, 0, ContainerKind::List, None).tokens;
        if tokens.iter().any(|token| token.kind == TokenKind::Error) {
            return None;
        }
        let found = tokens.iter().filter(|token| token.kind == TokenKind::Regex);
        let found = found.map(|token| &units[token.span.start..token.span.end]);
        Some(found.map(String::from_utf16_lossy).collect())
    }

    /// Returns how many there are.
    fn check(text: &str) -> usize {
        let Some(wanted) = expressions(text) else {
            return 0;
        };
        let scanned = scan(text).0.into_iter();
        let scanned: Vec<String> = scanned
            .map(|(pattern, flags)| format!("/{pattern}/{flags}"))
            .collect();
        assert_eq!(scanned, wanted, "{text}");
        wanted.len()
    }

    #[test]
    fn the_expressions_of_a_text_are_found() {
        let cases = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/superpowers/specs/2026-12-23-bigjson-conditions-cases.json"
        ));
        let cases: Vec<serde_json::Value> = serde_json::from_str(cases).expect("JSON");
        let cases = cases.iter().filter_map(|case| case["condition"].as_str());
        let found = cases.map(check).sum::<usize>();
        assert!(found > 10, "{found}");
        for (text, count) in [
            ("/a/ and b / 2 > 1 or c matches /d[/]e\\/{2}/i", 2),
            ("any(items, . / 2 > 1) and not /x/", 1),
            ("\"/a/\" and 'it\\'s /b/' and /c/", 1),
            ("(a + 1) / 2 == 1 / b and (/x/ or /y/)", 2),
            ("$bytes / 2 > 1 and a.b[0] / 2 == 1 and /q/", 1),
            ("A MATCHES /x/ AND /y/", 2),
            ("date / 2 > 1 or a matches /0{100}/ or /b/", 2),
            ("b.in / 2 > 1 or a.is / 2 > 1 or /b/", 1),
            ("a is date-time and /x/", 1),
            ("a is !email or 1.5 / 2 > 1 or /b/", 1),
        ] {
            assert_eq!(check(text), count, "{text}");
        }
    }

    /// Whatever stands beside each other, the core and this read it alike.
    #[test]
    fn a_text_is_read_as_the_core_reads_it() {
        const PIECES: [&str; 47] = [
            "date",
            "date-time",
            "Date-Time",
            "is",
            "IS",
            "not",
            "!",
            "!=",
            "and",
            "or",
            "in",
            "matches",
            "contains",
            "a",
            "Größe",
            "_b",
            ".",
            ".",
            ".in",
            ".is",
            "$bytes",
            "$",
            "(",
            ")",
            "[",
            "]",
            "[*]",
            ",",
            "*",
            "+",
            "-",
            "%",
            "/",
            "/",
            "/x/",
            "/x y/i",
            "/[/]\\//",
            "'/'",
            "\"\\\"/\"",
            "1",
            "1.5",
            "1e3",
            "2026-12-15",
            "2026-12-15T10:00:00.5Z",
            "email",
            "true",
            "\u{a0}",
        ];
        let mut seed = 7_u64;
        let mut below = |count: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            usize::try_from(seed % count as u64).expect("it is small")
        };
        let (mut read, mut found) = (0, 0);
        for _ in 0..20_000 {
            let mut text = String::new();
            for _ in 0..2 + below(8) {
                text.push_str(PIECES[below(PIECES.len())]);
                text.push_str(["", " ", " "][below(3)]);
            }
            read += usize::from(expressions(&text).is_some());
            found += check(&text);
        }
        assert!(read > 5_000 && found > 2_000, "{read} texts, {found}");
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
    fn a_search_counts_as_its_characters() {
        // As a filter it would be a heavy one.
        let heavy = r"a matches /(\w{20}){20}/";
        assert!(filter_bytes(heavy, 4) > 2 * search_bytes(heavy, 4));
        assert_eq!(search_bytes("ab", 4), pattern_bytes("ab", "i", 4));
        assert_eq!(search_bytes("a.*", 4), pattern_bytes(r"a\.\*", "i", 4));
        let longer = search_bytes(&"x".repeat(1_000), 4) - search_bytes("x", 4);
        assert!(longer >= 999 * CHARACTER_BYTES, "{longer}");
        // The core refuses it before it reads it.
        assert_eq!(search_bytes(&"x".repeat(MIB as usize), 4), 0);
    }

    #[test]
    fn each_expression_and_each_range_counts() {
        let one = "a matches /[a-c].{200}x/";
        let all = |count: usize| filter_bytes(&vec![one; count].join(" or "), 1);
        assert!(all(100) > 99 * all(1));
        // The language refuses the next one.
        assert!(all(101) - all(100) < all(1) / 2);
        // What stands behind the hundredth counts as it does behind the first.
        let behind = " or any(b, c)".repeat(1_000);
        let with = |count: usize| {
            let text = vec!["a matches /x/"; count].join(" or ");
            filter_bytes(&format!("{text}{behind}"), 1) - filter_bytes(&text, 1)
        };
        assert_eq!(with(100), with(1));
        assert!(with(100) > 3_000 * WORD_BYTES, "{}", with(100));

        // Neighbours are one range.
        let class = |step: usize| -> u64 {
            let characters = (0x4e00..).step_by(step).take(2_500);
            let class: String = characters.filter_map(char::from_u32).collect();
            pattern_bytes(&format!("[{class}]{{40}}"), "", 1)
        };
        assert!(class(1) < MIB, "{}", class(1));
        // More than all that the thread keeps.
        assert!(class(2) > 10 * MIB, "{}", class(2));
    }

    /// What `tests/memory.rs` measures shows whether the guess is right. This shows that
    /// each rule of it changes the guess of an expression that it is there for.
    #[test]
    fn each_rule_of_the_guess_is_held() {
        let of = |pattern: &str, flags: &str| pattern_bytes(pattern, flags, 1);
        let same = |left: &str, right: &str| {
            assert_eq!(of(left, ""), of(right, ""), "{left} and {right}");
        };
        // The first takes at least so many times as much as the second.
        let more = |left: (&str, &str), times: u64, right: (&str, &str)| {
            let (left_bytes, right_bytes) = (of(left.0, left.1), of(right.0, right.1));
            let is_more = left_bytes >= times * right_bytes;
            assert!(is_more, "{left:?} {left_bytes}, {right:?} {right_bytes}");
        };
        let few = |pattern: &str| {
            let bytes = of(pattern, "");
            assert!(bytes < MIB, "{pattern}: {bytes}");
        };
        let many = |pattern: &str, flags: &str| {
            let bytes = of(pattern, flags);
            assert!(bytes >= 2 * MIB, "{pattern} {flags}: {bytes}");
        };

        // A class behind a separator ends what has begun, but not many times over.
        few(r"a-\d{12}-\d{12}-\d{12}-\d{12}");
        few(r"a\d{8}-\d{4}-\d{4}-\d{4}-\d{12}");
        assert!(of(r"-1(-\d){10}x", "") > 600 * KIB);
        many(r"a \d{12}b", "");
        many(r"-1(-\d){30}x", "");
        many(r"-1(-\d{1,2}){30}x", "");
        many(&format!("-1{}x", r"-\d".repeat(30)), "");
        many(r"a.{9}(-\d){7}x", "");
        // So does what can be left out, but not a `?` or a comma that repeats nothing.
        many("aa(b?a){30}c", "");
        many("aa(b{0,1}a){30}c", "");
        few("aa(b{1}a){30}c");
        few("aa(b{1,1}a){30}c");
        assert!(of("aa(b+?a){30}c", "") == of("aa(b+a){30}c", ""));
        assert_eq!(measure("ab+?", NO_FLAGS).turns, 0);
        assert_eq!(measure("ab??", NO_FLAGS).turns, 1);
        let turns = |pattern: &str| measure(pattern, NO_FLAGS).turns;
        assert_eq!(
            [r"a\d?", r"a\s{1,2}", "a()?", r"a-\d?"].map(turns),
            [0, 0, 0, 1]
        );
        assert!(is_word_class("[a-c_]") && !is_word_class("[a-]") && !is_word_class("[]"));
        assert!(is_separator("-") && is_separator(r"\.") && is_separator("^"));
        assert!(!is_separator(".") && !is_separator("-a") && !is_separator("a"));
        // At the beginning of the text it begins only once.
        few("^aa(b?a){30}c");
        many("^aa(b?a){30}c", "m");
        many("^a*a(b?a){30}c", "");
        many("^a+a(b?a){30}c", "");
        many("^a|aa(b?a){30}c", "");
        // The same without classes behind a separator.
        few("^.{9}x");
        many("^.{12}x", "m");
        many("^.*a.{12}x", "");
        // The same thing over and over, whatever plain characters are behind it.
        few(r".{12}x");
        few(r"\s{12}x");
        assert!(is_steady(".*x", NO_FLAGS) && is_steady(r"\s{2}?x", NO_FLAGS));
        few("[a-c]{12}x");
        many(r"[a-c].{12}x", "");
        // What can be there again and again, and one of several.
        many("(ab*c){12}x", "");
        many("(a|b){12}x", "");
        few("(ab){12}x");
        let wide = |pattern: &str| {
            let part = measure(pattern, NO_FLAGS);
            (part.wide, part.doublings)
        };
        assert_eq!(
            ["ab", "(a|b)", "a*", ".", ".*"].map(wide),
            [(0, 0), (1, 1), (1, 1), (1, 1), (1, 2)]
        );

        // A flag inside counts as one behind, and a blank is none with `x`.
        many("(?m)^.{12}x", "");
        same("(?i)time out", "time out");
        same("(?s).{12}x", ".{12}x");
        many(r"a. {12}x", "x");
        many(r"a(?x:. {12}x)", "");
        many(r"a. {12}x # and so on", "x");
        many(r"#|(?x: a . {12} b)", "");
        few(r"a. {12}x");
        many("a.# a comment\n{12}x", "x");
        // Where the flag holds only for a part, blanks count in the others.
        more(
            (&format!("{}(?x:b)", " ".repeat(2_000)), ""),
            2,
            ("(?x:b)", ""),
        );
        assert!(of("[éà]{40}x", "i") > of("[éà]{40}x", ""));
        assert!(of("( ?i)[éà]{40}x", "x") > of("( ?s)[éà]{40}x", "x"));
        assert!(of("abc # and so on", "x") >= of("abc", ""));

        // `{2}{3}` is six of them.
        same(r"0(ab){2}{3}", r"0(ab){3}{2}");
        more((r"0\w{5}{8}", ""), 2, (r"0\w{8}", ""));

        // The size of a class.
        let class = |text: &str| escaped(text).1.bytes;
        assert_eq!(class(r"\p{Greek}"), CLASS_BYTES);
        assert_eq!(class(r"\p{greek}"), CLASS_BYTES);
        assert_eq!(class(r"\P{Greek}"), LARGE_CLASS_BYTES);
        assert_eq!(class(r"\pL"), LARGE_CLASS_BYTES);
        assert_eq!(class(r"\d"), CLASS_BYTES);
        assert_eq!(class(r"\D"), LARGE_CLASS_BYTES);
        // How long an escape is: this is no repetition, and no letter.
        assert_eq!(escaped(r"\p{Greek}{3}").0, 9);
        assert_eq!(escaped(r"\x{e9}{3}").0, 6);
        assert_eq!(escaped(r"\pLx").0, 3);
        assert_eq!(escaped(r"\-{3}").0, 2);
        let brackets = |text: &str, ignore_case: bool| {
            let flags = Flags {
                ignore_case,
                ..NO_FLAGS
            };
            super::class(text, flags)
        };
        assert!(brackets(r"[^\d]", false).1.bytes >= LARGE_CLASS_BYTES);
        assert!(brackets(r"[\d]", false).1.bytes < LARGE_CLASS_BYTES);
        assert_eq!(brackets("[]a]b", false).0, 4);
        assert_eq!(brackets("[^]a]b", false).0, 5);
        assert_eq!(brackets("[[a]&&[b]]c", false).0, 10);
        let ranges = |text: &str, ignore_case| brackets(text, ignore_case).1.bytes - 2 * KIB;
        assert_eq!(ranges("[a-cx]", false), 2 * ASCII_RANGE_BYTES);
        assert_eq!(ranges("[abc]", false), ASCII_RANGE_BYTES);
        assert_eq!(ranges("[-z]", false), 2 * ASCII_RANGE_BYTES);
        assert_eq!(ranges("[+--z]", false), 2 * ASCII_RANGE_BYTES);
        assert_eq!(ranges("[éà]", false), 2 * RANGE_BYTES);
        assert_eq!(ranges("[éà]", true), 4 * RANGE_BYTES);
        assert_eq!(brackets("[éà]", false).1.middles, 2);
        assert_eq!(brackets("[éà]", true).1.middles, 4);
        assert_eq!(
            brackets(r"[\x{e9}]", false).1.bytes,
            2 * KIB + RANGE_BYTES + ASCII_RANGE_BYTES
        );
        assert_eq!(brackets(r"[a\w]", false).1.middles, LARGE_CLASS_STATES);

        let apart: String = (0..200)
            .filter_map(|at| char::from_u32(0x4e00 + 2 * at))
            .collect();
        assert_eq!(
            brackets(&format!("[{apart}]"), false).1.middles,
            LARGE_CLASS_STATES
        );

        // Many different characters lead to more states, and each thread has its own.
        let different = "abcdefghijklmnopqrstuvwxyz0123456789";
        assert!(of(different, "") > of(&"a".repeat(different.len()), ""));
        let part = |wide, middles, doublings| Part {
            wide,
            middles,
            doublings,
            ..Part::default()
        };
        let columns = |part, different| super::columns(part, different);
        assert_eq!(
            [0, 2, 9].map(|wide| columns(part(wide, 0, 0), 1)),
            [2, 32, 64]
        );
        assert_eq!(
            [1, 100, 128].map(|different| columns(part(0, 1, 0), different)),
            [128, 256, 256]
        );
        assert_eq!(
            [0, 3, 12, 13].map(|often| states(part(0, 0, often))),
            [3, 17, 8_193, 8_193]
        );
        assert_eq!(columns(part(4, 0, 0), 128), 256);
        assert_eq!(states(part(0, 50, 0)), 53);
        let threads = |count| pattern_bytes("abc", "", count);
        assert_eq!(threads(3) - threads(2), threads(2) - threads(1));
        assert!(threads(2) - threads(1) > THREAD_BYTES);

        // Beside the expressions, the text itself.
        let text = |text: &str| filter_bytes(text, 1);
        assert_eq!(text("a") - WORD_BYTES, TEXT_BYTE_BYTES);
        assert_eq!(text("$line") - WORD_BYTES, 5 * TEXT_BYTE_BYTES);
        let [position, one_more, item, bracket] = ["[0]", "+1", ",1", ")"].map(|piece| {
            text(&format!("a{piece}")) - text("a") - piece.len() as u64 * TEXT_BYTE_BYTES
        });
        assert_eq!(position, SIGN_BYTES + NUMBER_BYTES);
        assert_eq!(one_more, SIGN_BYTES + NUMBER_BYTES);
        assert_eq!((item, bracket), (NUMBER_BYTES, 0));
    }

    const NO_FLAGS: Flags = Flags {
        ignore_case: false,
        many_lines: false,
    };

    /// It is refused for its length and never read, so it takes nothing.
    #[test]
    fn an_expression_that_is_too_long_is_not_guessed() {
        let bytes = |pattern: &str| {
            let text = format!("a matches /{pattern}/i");
            filter_bytes(&text, 1) - (text.len() as u64 * TEXT_BYTE_BYTES + 2 * WORD_BYTES)
        };
        // The longest ones that are read, and one byte more.
        let dots = ".".repeat(8_192);
        assert!(bytes(&dots) > PATTERN_BYTES);
        assert_eq!(bytes(&format!("{dots}.")), 0);
        let plain = "a|".repeat(131_072);
        assert!(bytes(&plain) > PATTERN_BYTES);
        assert_eq!(bytes(&format!("{plain}a")), 0);
    }

    /// Each character is looked at a few times, not once for each one behind it. On the
    /// machine of the test this takes a few milliseconds, and with the square of the length
    /// it takes minutes.
    #[test]
    fn a_long_class_is_measured_quickly() {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let text = format!("[{}a]b", "^".repeat(300_000));
            sender.send(class(&text, NO_FLAGS).0)
        });
        let length = receiver.recv_timeout(std::time::Duration::from_secs(20));
        assert_eq!(length, Ok(300_003));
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
            "((((a|b){4000000000}){4000000000}){9}|x)",
            "^",
            ".",
            "|",
        ] {
            assert!(pattern_bytes(pattern, "x", 1_000) > 0, "{pattern}");
        }
        let most = COMPILED_MAX_BYTES + 4 * MIB + COMPILED_MAX_BYTES / 4 + THREAD_BYTES;
        assert_eq!(pattern_bytes(r"(\w{1000}){1000}a.", "", 1), most);
    }
}
