//! Reads Rust and TypeScript far enough to find the strings in it.

use std::sync::LazyLock;

use regex::Regex;

/// The strings of a file outside of comments, each with its line from 1. A place in it is
/// `{}`. Left out: what follows one of `skipped` up to its closing bracket, the tests at
/// the end of a Rust file, imports, and what a note frees (see [`free_lines`]).
pub fn strings(code: &str, is_rust: bool, skipped: &[&str]) -> Vec<(usize, String)> {
    let code = without_tests(code, is_rust);
    let mut reader = Reader {
        code,
        at: 0,
        is_rust,
        skipped,
        found: Vec::new(),
        before: ' ',
    };
    reader.read(None, false);
    let lines: Vec<&str> = code.lines().collect();
    let starts: Vec<usize> = code.match_indices('\n').map(|(at, _)| at).collect();
    let line_of = |at: usize| starts.partition_point(|start| *start < at);
    let free = free_lines(code);
    let is_free = |line: usize| {
        let here = lines.get(line).copied().unwrap_or_default();
        let is_import = !is_rust && (here.starts_with("import ") || here.starts_with("} from "));
        is_import || free.get(line).copied().unwrap_or(false)
    };
    let found = reader.found.into_iter();
    let found = found.map(|(at, text)| (line_of(at), text));
    found
        .filter(|(line, _)| !is_free(*line))
        .map(|(line, text)| (line + 1, text))
        .collect()
}

/// The lines that a comment `// not a text: <reason>` frees. Behind code, it frees its own
/// line. Alone on its line, it frees what stands below: attributes, the first line, and the
/// lines that go further in, up to one that opens a block with `{`.
pub fn free_lines(code: &str) -> Vec<bool> {
    let lines: Vec<&str> = code.lines().collect();
    let indent = |line: &str| line.len() - line.trim_start().len();
    let mut free = vec![false; lines.len()];
    for (at, line) in lines.iter().enumerate() {
        let Some((before, why)) = line.split_once("// not a text: ") else {
            continue;
        };
        if why.trim().is_empty() {
            continue;
        }
        free[at] = true;
        let before = before.trim_start();
        if !before.is_empty() && !before.starts_with("//") {
            continue;
        }
        let mut below = at + 1;
        while let Some(next) = lines.get(below).map(|line| line.trim_start()) {
            if next.starts_with("#[") {
                while lines
                    .get(below)
                    .is_some_and(|line| !line.trim_end().ends_with(']'))
                {
                    free[below] = true;
                    below += 1;
                }
            } else if !next.starts_with("//") {
                break;
            }
            if below < lines.len() {
                free[below] = true;
            }
            below += 1;
        }
        let Some(first) = lines.get(below) else {
            continue;
        };
        free[below] = true;
        while !lines[below].trim_end().ends_with('{')
            && lines
                .get(below + 1)
                .is_some_and(|next| !next.trim().is_empty() && indent(next) > indent(first))
        {
            below += 1;
            free[below] = true;
        }
    }
    free
}

/// Reads a call. `at` is behind its opening bracket. Gives where each string stands that is a
/// value itself, or one side of `?` and `:`, and none inside of another call; and the end.
pub fn strings_of_call(code: &str, at: usize, is_rust: bool) -> (Vec<usize>, usize) {
    let mut reader = Reader {
        code,
        at,
        is_rust,
        skipped: &[],
        found: Vec::new(),
        before: '(',
    };
    let mut starts = Vec::new();
    let mut depth = 0_usize;
    while let Some(sign) = reader.rest().chars().next() {
        if reader.comment() {
            continue;
        }
        if depth == 0 && matches!(sign, ')' | ']' | '}') {
            break;
        }
        let start = reader.at;
        if reader.string(sign, true) {
            reader.before = '"';
            // Not a pattern, a character or a lifetime.
            let is_string = matches!(sign, '"' | '`' | 'r') || (sign == '\'' && !is_rust);
            if depth == 0 && is_string {
                starts.push(start);
            }
            continue;
        }
        reader.at += sign.len_utf8();
        if !sign.is_whitespace() {
            reader.before = sign;
        }
        match sign {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
    }
    (starts, reader.at)
}

/// The code with a blank in the place of each comment.
pub fn without_comments(code: &str, is_rust: bool) -> String {
    let mut reader = Reader {
        code,
        at: 0,
        is_rust,
        skipped: &[],
        found: Vec::new(),
        before: ' ',
    };
    let mut out = String::new();
    while let Some(sign) = reader.rest().chars().next() {
        let start = reader.at;
        if reader.comment() {
            out.push(' ');
            continue;
        }
        if reader.string(sign, true) {
            reader.before = '"';
        } else {
            reader.at += sign.len_utf8();
            if !sign.is_whitespace() {
                reader.before = sign;
            }
        }
        out.push_str(&code[start..reader.at]);
    }
    out
}

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("a pattern")
}

static TAGS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"(?s)<!--.*?-->|</?[a-zA-Z][\w-]*(?:\s(?:"[^"]*"|'[^']*'|[^'">])*)?/?>"#)
});
/// The attributes that a user reads or hears.
static SEEN: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?s)\s(?:title|placeholder|alt|aria-(?:label|description|valuetext|roledescription|placeholder))\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))"#,
    )
});
/// What is no letter of a text: a place, and a sign that has a name.
static NO_LETTERS: LazyLock<Regex> = LazyLock::new(|| pattern(r"\{\}|&#?\w+;"));
static WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"\p{L}{2}"));

/// What a user reads or hears in a string with HTML, each with the lines before it: the
/// texts between the tags, and the attributes with words. `None`: there is no tag in it.
pub fn in_markup(text: &str) -> Option<Vec<(usize, String)>> {
    if !text.contains('<') {
        return None;
    }
    let mut found = Vec::new();
    let mut add = |at: usize, words: &str| {
        if WORD.is_match(&NO_LETTERS.replace_all(words, " ")) {
            let before = &text[..at + words.len() - words.trim_start().len()];
            found.push((before.matches('\n').count(), words.trim().to_owned()));
        }
    };
    let mut from = 0;
    for tag in TAGS.find_iter(text) {
        add(from, &text[from..tag.start()]);
        for one in SEEN.captures_iter(tag.as_str()) {
            let words = one.iter().skip(1).flatten().next().expect("a value");
            add(tag.start() + words.start(), words.as_str());
        }
        from = tag.end();
    }
    if from == 0 {
        return None;
    }
    add(from, &text[from..]);
    Some(found)
}

/// The tests of a module stand at its end: `mod tests {`. A `mod tests;` ends nothing.
pub fn without_tests(code: &str, is_rust: bool) -> &str {
    let mut from = 0;
    while let Some(at) = code[from..].find("\n#[cfg(test)]\n").filter(|_| is_rust) {
        let at = from + at;
        let next = code[at + 1..].lines().nth(1).unwrap_or_default();
        if next.contains("mod ") && next.ends_with('{') {
            return &code[..at];
        }
        from = at + 1;
    }
    code
}

/// A string right behind one of these holds names, and no words.
const NAMES: [&str; 5] = [".on(", "class: ", "cls: ", "className = ", "h("];

struct Reader<'a> {
    code: &'a str,
    at: usize,
    is_rust: bool,
    skipped: &'a [&'a str],
    found: Vec<(usize, String)>,
    /// The last sign that is no white space: before a `/`, it tells a pattern from a
    /// division.
    before: char,
}

impl Reader<'_> {
    fn rest(&self) -> &str {
        &self.code[self.at..]
    }

    /// Reads up to the closing bracket `until`, or to the end.
    fn read(&mut self, until: Option<char>, is_skipped: bool) {
        let mut depth = 0_usize;
        while let Some(sign) = self.rest().chars().next() {
            if self.comment() {
                continue;
            }
            let may_skip = matches!(sign, '#' | '.' | 'a'..='z');
            if may_skip && let Some(word) = self.skipped.iter().find(|word| self.starts_word(word))
            {
                self.at += word.len();
                let close = if word.ends_with('[') { ']' } else { ')' };
                self.read(Some(close), true);
                self.before = ')';
                continue;
            }
            if !self.is_rust
                && let Some(word) = NAMES.iter().find(|word| self.starts_word(word))
            {
                // The topics of `.on(`, or the names of classes, but not what follows.
                self.at += word.len();
                if word.ends_with('(') && until == Some(')') {
                    depth += 1;
                }
                let first = self.rest().chars().next().unwrap_or(' ');
                self.string(first, true);
                self.before = '"';
                continue;
            }
            if self.string(sign, is_skipped) {
                self.before = '"';
                continue;
            }
            self.at += sign.len_utf8();
            if let Some(close) = until {
                let open = match close {
                    ')' => '(',
                    ']' => '[',
                    _ => '{',
                };
                if sign == open {
                    depth += 1;
                } else if sign == close {
                    if depth == 0 {
                        return;
                    }
                    depth -= 1;
                }
            }
            if !sign.is_whitespace() {
                self.before = sign;
            }
        }
    }

    /// Reads a comment, if one begins here.
    fn comment(&mut self) -> bool {
        let rest = self.rest();
        let length = if rest.starts_with("//") {
            rest.find('\n').unwrap_or(rest.len())
        } else if rest.starts_with("/*") {
            rest.find("*/").map_or(rest.len(), |end| end + 2)
        } else {
            return false;
        };
        self.at += length;
        true
    }

    fn starts_word(&self, word: &str) -> bool {
        let is_part = |c: char| c.is_alphanumeric() || c == '_';
        self.rest().starts_with(word)
            && (!word.starts_with(is_part) || !self.code[..self.at].ends_with(is_part))
    }

    /// Whether a value can stand here, so that a `/` begins a pattern.
    fn is_before_value(&self) -> bool {
        let before = self.code[..self.at].trim_end();
        let word = before
            .rsplit(|c: char| !(c.is_alphanumeric() || "_$.".contains(c)))
            .next();
        "(,=:[!&|?{};>+".contains(self.before)
            || word.is_some_and(|word| ["return", "case", "typeof"].contains(&word))
    }

    /// Reads a string, a character or a pattern, if one begins here.
    fn string(&mut self, sign: char, is_skipped: bool) -> bool {
        let start = self.at;
        let text = match sign {
            '"' => self.quoted('"'),
            '\'' if self.is_rust => {
                let inside = &self.rest()[1..];
                let length = if inside.starts_with('\\') {
                    inside[2..].find('\'').map(|end| end + 2)
                } else {
                    let first = inside.chars().next().map_or(0, char::len_utf8);
                    inside[first..].starts_with('\'').then_some(first)
                };
                // Without the second quote it is a lifetime.
                self.at += length.map_or(1, |length| length + 2);
                return true;
            }
            '\'' => self.quoted('\''),
            '`' if !self.is_rust => self.template(is_skipped),
            'r' if self.is_rust && (self.starts_word("r\"") || self.starts_word("r#")) => {
                let hashes = self.rest()[1..]
                    .bytes()
                    .take_while(|byte| *byte == b'#')
                    .count();
                if self.rest().as_bytes().get(1 + hashes) != Some(&b'"') {
                    return false;
                }
                let end = format!("\"{}", "#".repeat(hashes));
                let inside = &self.rest()[2 + hashes..];
                let length = inside.find(&end).unwrap_or(inside.len());
                let text = inside[..length].to_owned();
                self.at += 2 + hashes + length + end.len().min(inside.len() - length);
                text
            }
            '/' if !self.is_rust && self.is_before_value() => {
                let mut is_class = false;
                let mut is_escaped = false;
                self.at += 1;
                while let Some(sign) = self.rest().chars().next().filter(|sign| *sign != '\n') {
                    self.at += sign.len_utf8();
                    match sign {
                        _ if is_escaped => is_escaped = false,
                        '\\' => is_escaped = true,
                        '[' => is_class = true,
                        ']' => is_class = false,
                        '/' if !is_class => break,
                        _ => {}
                    }
                }
                return true;
            }
            _ => return false,
        };
        if !is_skipped {
            let text = if self.is_rust { places(&text) } else { text };
            self.found.push((start, text));
        }
        true
    }

    fn quoted(&mut self, quote: char) -> String {
        let mut text = String::new();
        self.at += 1;
        while let Some(sign) = self.rest().chars().next() {
            self.at += sign.len_utf8();
            if sign == quote {
                break;
            }
            text.push(if sign == '\\' { self.escaped() } else { sign });
        }
        text
    }

    /// What stands behind a backslash: the sign that `\u2026`, `\u{2026}` and `\xe9` name,
    /// a blank for a line break and its like, and else the sign itself.
    fn escaped(&mut self) -> char {
        let next = self.rest().chars().next().unwrap_or(' ');
        self.at += next.len_utf8();
        let digits = match (next, self.rest().strip_prefix('{')) {
            ('u', Some(inside)) => inside.split_once('}').map(|(digits, _)| (digits, 2)),
            ('u', None) => self.rest().get(..4).map(|digits| (digits, 0)),
            ('x', _) => self.rest().get(..2).map(|digits| (digits, 0)),
            _ => None,
        };
        let named = digits.and_then(|(digits, around)| {
            let code = u32::from_str_radix(digits, 16).ok()?;
            // Half of a sign in TypeScript is none alone.
            let sign = char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER);
            Some((sign, digits.len() + around))
        });
        if let Some((sign, length)) = named {
            self.at += length;
            return sign;
        }
        if next.is_alphanumeric() || next == '\n' {
            ' '
        } else {
            next
        }
    }

    fn template(&mut self, is_skipped: bool) -> String {
        let mut text = String::new();
        self.at += 1;
        while let Some(sign) = self.rest().chars().next() {
            if self.rest().starts_with("${") {
                self.at += 2;
                self.read(Some('}'), is_skipped);
                text.push_str("{}");
                continue;
            }
            self.at += sign.len_utf8();
            match sign {
                '`' => break,
                '\\' => text.push(self.escaped()),
                _ => text.push(sign),
            }
        }
        text
    }
}

/// The places of a format string as `{}`.
fn places(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((words, inside)) = rest.split_once('{') {
        out.push_str(words);
        out.push_str("{}");
        rest = inside.split_once('}').map_or("", |(_, after)| after);
    }
    out + rest
}

/// Whether it reads like words for a person: two words with a blank between them, or a
/// word beside a place, or a word with a blank at its border: a piece of a sentence.
pub fn is_prose(text: &str) -> bool {
    let words: Vec<&str> = text.split([' ', '\u{a0}']).collect();
    let is_word = |word: &str| {
        let word = word.trim_matches(|c: char| "\"'`“”().,:;?!…·".contains(c));
        let is_long = word.len() > 1 || ["a", "A", "I"].contains(&word);
        is_long
            && word
                .chars()
                .all(|c| c.is_alphabetic() || c == '\'' || c == '-')
    };
    let is_piece = text != text.trim() && words.iter().any(|word| is_word(word));
    is_piece
        || words.windows(2).any(|pair| {
            let is_place = |word: &str| word.contains("{}");
            (is_word(pair[0]) && (is_word(pair[1]) || is_place(pair[1])))
                || (is_place(pair[0]) && is_word(pair[1]))
        })
}
