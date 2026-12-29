//! Text to tokens (Conditions reference, sections 2, 12.1 and 14.1).

use std::sync::LazyLock;

use bigjson_text::{Text, filters};
use regex::Regex;

use super::number::Number;
use super::pattern::Pattern;
use super::{ConditionError, TextSpan, TokenKind};

/// A piece of the text, in bytes.
#[derive(Clone, Debug)]
pub(super) struct Lexeme {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) kind: Lexical,
}

/// What a piece of the text is.
#[derive(Clone, Debug)]
pub(super) enum Lexical {
    /// The name of a field.
    Field(String),
    Dot,
    /// A name with its `$`, in lower case.
    Meta(String),
    /// A word before `(`, in lower case.
    Function(String),
    Keyword(Keyword),
    /// A word after `is`, in lower case.
    Kind(String),
    Boolean(bool),
    Null,
    /// A text in quotes, decoded.
    String(String),
    /// A number without its sign.
    Number(Number),
    /// A date, not yet looked up in the calendar.
    Date,
    Regex(Pattern),
    Compare(Comparison),
    Calculate(Arithmetic),
    /// One of `(`, `)`, `[`, `]`, `,` and the `*` of `[*]`.
    Punctuation(char),
    Error(Bad),
}

impl Lexical {
    /// The kind of token that the editor shows.
    pub(super) fn colour(&self) -> TokenKind {
        match self {
            Self::Field(_) => TokenKind::Field,
            Self::Dot => TokenKind::Dot,
            Self::Meta(_) => TokenKind::Meta,
            Self::Function(_) => TokenKind::Function,
            Self::Keyword(_) => TokenKind::Keyword,
            Self::Kind(_) => TokenKind::Kind,
            Self::Boolean(_) => TokenKind::Boolean,
            Self::Null => TokenKind::Null,
            Self::String(_) => TokenKind::String,
            Self::Number(_) => TokenKind::Number,
            Self::Date => TokenKind::Date,
            Self::Regex(_) => TokenKind::Regex,
            Self::Compare(_) | Self::Calculate(_) => TokenKind::Operator,
            Self::Punctuation(_) => TokenKind::Punctuation,
            Self::Error(_) => TokenKind::Error,
        }
    }
}

/// A piece that is no token.
#[derive(Clone, Debug)]
pub(super) struct Bad {
    pub(super) message: Text,
    pub(super) reason: Reason,
}

/// Why a piece is no token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reason {
    /// Quotes that are not closed.
    OpenQuote,
    /// A regular expression that is refused.
    Pattern,
    /// A `-` that touches a name or a number.
    Hyphen,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Keyword {
    And,
    Or,
    Not,
    In,
    Is,
    Contains,
    Icontains,
    Startswith,
    Endswith,
    Matches,
}

impl Keyword {
    fn of(word: &str) -> Option<Self> {
        Some(match word {
            "and" => Self::And,
            "or" => Self::Or,
            "not" => Self::Not,
            "in" => Self::In,
            "is" => Self::Is,
            "contains" => Self::Contains,
            "icontains" => Self::Icontains,
            "startswith" => Self::Startswith,
            "endswith" => Self::Endswith,
            "matches" => Self::Matches,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Comparison {
    Equal,
    NotEqual,
    Greater,
    GreaterOrEqual,
    Less,
    LessOrEqual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Arithmetic {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
}

fn expression(pattern: &str) -> Regex {
    Regex::new(pattern).expect("the expression is valid")
}

static WORD: LazyLock<Regex> = LazyLock::new(|| expression(r"^[\p{L}_][\p{L}\p{N}_]*"));
static WORD_CHARACTER: LazyLock<Regex> = LazyLock::new(|| expression(r"^[\p{L}\p{N}_]"));
static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| expression(r"^[0-9]+(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?"));
/// The groups are the time, its seconds, their fraction, and the zone.
static DATE: LazyLock<Regex> = LazyLock::new(|| {
    expression(concat!(
        r"^[0-9]{4}-[0-9]{2}-[0-9]{2}",
        r"(?:([Tt][0-9]{2}:[0-9]{2})(?:(:[0-9]{2})(\.[0-9]+)?)?([Zz]|[+-][0-9]{2}:[0-9]{2})?)?"
    ))
});

/// White space as `\s` of JavaScript has it (Conditions reference, section 2).
pub(super) fn is_space(character: char) -> bool {
    matches!(character,
        '\t'..='\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}'
        | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

/// Whether a character can stand inside a word.
fn is_word_character(character: char) -> bool {
    if character.is_ascii() {
        character.is_ascii_alphanumeric() || character == '_'
    } else {
        WORD_CHARACTER.is_match(character.encode_utf8(&mut [0; 4]))
    }
}

/// The most regular expressions in one condition. Each can need megabytes.
pub(super) const PATTERNS_MAX: usize = 100;

/// Splits a text into tokens. It never fails: what cannot be read becomes a
/// [`Lexical::Error`], and the rest of the text is read after it.
pub(super) fn tokens(text: &str) -> Vec<Lexeme> {
    let mut patterns = 0;
    let mut compile = |source: &str, flags: &str| {
        patterns += 1;
        if patterns > PATTERNS_MAX {
            return Err(filters::too_many_patterns(PATTERNS_MAX as u64));
        }
        Pattern::new(source, flags)
    };
    read(text, None, &mut compile).0
}

/// The same for the completion, which does not look into regular expressions.
/// To compile them costs much more than all the rest, so each of them is left as
/// one that is refused.
pub(super) fn tokens_without_patterns(text: &str) -> Vec<Lexeme> {
    // not a text: an empty message that nobody reads, for a token that stays refused
    read(text, None, &mut |_, _| Err(Text::data(""))).0
}

/// The tokens of the condition that begins at `from`, inside of a longer text, and the
/// place of the `)` that closes the bracket before it. All places count from the start
/// of the text.
pub(super) fn tokens_from(
    text: &str,
    from: usize,
    compile: Compile<'_>,
) -> (Vec<Lexeme>, Option<usize>) {
    read(text, Some(from), compile)
}

/// Makes a regular expression of its source and its flags, or says why not.
pub(crate) type Compile<'p> = &'p mut dyn FnMut(&str, &str) -> Result<Pattern, Text>;

/// `inside`: behind a bracket that stands at this place. Only then does a `)` that closes
/// nothing end the condition; in a filter it is a token as others are.
fn read(text: &str, inside: Option<usize>, compile: Compile<'_>) -> (Vec<Lexeme>, Option<usize>) {
    let mut lexer = Lexer {
        text,
        at: inside.unwrap_or(0),
        tokens: Vec::new(),
        compile,
    };
    let mut open = 0_usize;
    while let Some(character) = lexer.rest().chars().next() {
        if is_space(character) {
            lexer.at += character.len_utf8();
            continue;
        }
        if character == ')' && inside.is_some() {
            match open.checked_sub(1) {
                Some(less) => open = less,
                None => return (lexer.tokens, Some(lexer.at)),
            }
        }
        open += usize::from(character == '(');
        lexer.read(character);
    }
    (lexer.tokens, None)
}

struct Lexer<'a, 'p> {
    text: &'a str,
    at: usize,
    tokens: Vec<Lexeme>,
    compile: Compile<'p>,
}

impl<'a> Lexer<'a, '_> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    /// Adds the token from the current place on, and goes behind it.
    fn push(&mut self, length: usize, kind: Lexical) {
        let start = self.at;
        self.at += length;
        self.tokens.push(Lexeme {
            start,
            end: self.at,
            kind,
        });
    }

    fn push_error(&mut self, length: usize, reason: Reason, message: Text) {
        self.push(length, Lexical::Error(Bad { message, reason }));
    }

    fn read(&mut self, first: char) {
        match first {
            '"' | '\'' => self.read_string(first),
            '/' if !self.follows_an_operand() => self.read_regex(),
            '$' => {
                let letters = self.rest()[1..]
                    .bytes()
                    .take_while(u8::is_ascii_alphabetic)
                    .count();
                let name = self.rest()[..=letters].to_ascii_lowercase();
                self.push(1 + letters, Lexical::Meta(name));
            }
            '0'..='9' => self.read_date_or_number(),
            '-' if self.touches_a_word() => self.read_hyphen(),
            _ => {
                if let Some(word) = WORD.find(self.rest()) {
                    self.read_word(word.as_str());
                } else {
                    self.read_symbol(first);
                }
            }
        }
    }

    fn read_string(&mut self, quote: char) {
        let rest = self.rest();
        let Some(length) = string_length(rest, quote) else {
            let message = filters::MISSING_QUOTE.clone();
            self.push_error(rest.len(), Reason::OpenQuote, message);
            return;
        };
        match decode(&rest[1..length - 1], quote) {
            Some(value) => self.push(length, Lexical::String(value)),
            None => self.push_error(length, Reason::Other, filters::BAD_ESCAPE.clone()),
        }
    }

    fn read_regex(&mut self) {
        let rest = self.rest();
        let Some(body) = regex_length(rest) else {
            let message = filters::MISSING_SLASH.clone();
            self.push_error(rest.len(), Reason::Other, message);
            return;
        };
        let flags = rest[body..]
            .bytes()
            .take_while(u8::is_ascii_alphabetic)
            .count();
        let length = body + flags;
        match (self.compile)(&rest[1..body - 1], &rest[body..length]) {
            Ok(pattern) => self.push(length, Lexical::Regex(pattern)),
            Err(message) => self.push_error(length, Reason::Pattern, message),
        }
    }

    fn read_date_or_number(&mut self) {
        let rest = self.rest();
        if let Some(length) = date_length(rest) {
            self.push(length, Lexical::Date);
        } else if let Some(number) = NUMBER.find(rest) {
            let value = Number::written(number.as_str());
            self.push(number.len(), Lexical::Number(value));
        }
    }

    /// Whether a letter, a digit or `_` stands directly before this place.
    fn touches_a_word(&self) -> bool {
        self.text[..self.at]
            .chars()
            .next_back()
            .is_some_and(is_word_character)
    }

    /// The error for a `-` that touches a name or a number. It covers the whole
    /// run around the hyphen, so tokens that were read already give way.
    fn read_hyphen(&mut self) {
        let before = &self.text[..self.at];
        let name = before.trim_end_matches(is_word_character);
        let mut start = name.len();
        if name.ends_with('$') {
            start -= 1;
        }
        // The word `date-time` holds a hyphen itself.
        if let Some(last) = self.tokens.last()
            && last.end == self.at
            && self.text[last.start..last.end].contains('-')
            && matches!(
                last.kind,
                Lexical::Field(_) | Lexical::Kind(_) | Lexical::Function(_)
            )
        {
            start = last.start;
        }
        let after = self.rest();
        let length = after.len()
            - after
                .trim_start_matches(|character| character == '-' || is_word_character(character))
                .len();
        let run = &self.text[start..self.at + length];

        while self.tokens.last().is_some_and(|last| last.start >= start) {
            self.tokens.pop();
        }
        // The run can begin inside a token: `1.5-2`, `/x/i-1`.
        if let Some(last) = self.tokens.last_mut() {
            last.end = last.end.min(start);
        }
        let message = if run.starts_with(char::is_numeric) {
            filters::not_a_date_or_number(run)
        } else {
            filters::hyphen_in_name(run)
        };
        self.at = start;
        self.push_error(run.len(), Reason::Hyphen, message);
    }

    fn read_word(&mut self, word: &str) {
        let rest = self.rest();
        let word = date_time(rest, word).unwrap_or(word);
        let kind = self.classify(word, &rest[word.len()..]);
        self.push(word.len(), kind);
    }

    /// What a word is depends on its place (Conditions reference, section 2.1).
    fn classify(&self, word: &str, after: &str) -> Lexical {
        let last = self.tokens.last();
        if last.is_some_and(|last| matches!(last.kind, Lexical::Dot) && last.end == self.at) {
            return Lexical::Field(word.to_owned());
        }
        let lower = word.to_lowercase();
        if lower != "not" && follows_is(&self.tokens) {
            return Lexical::Kind(lower);
        }
        if let Some(keyword) = Keyword::of(&lower) {
            return Lexical::Keyword(keyword);
        }
        if after.trim_start_matches(is_space).starts_with('(') {
            return Lexical::Function(lower);
        }
        match lower.as_str() {
            "true" => Lexical::Boolean(true),
            "false" => Lexical::Boolean(false),
            "null" => Lexical::Null,
            _ => Lexical::Field(word.to_owned()),
        }
    }

    fn read_symbol(&mut self, first: char) {
        let second = self.rest()[first.len_utf8()..].chars().next();
        let (length, kind) = match (first, second) {
            ('=', Some('=')) => (2, Lexical::Compare(Comparison::Equal)),
            ('=', _) => (1, Lexical::Compare(Comparison::Equal)),
            ('!', Some('=')) => (2, Lexical::Compare(Comparison::NotEqual)),
            ('!', _) => (1, Lexical::Keyword(Keyword::Not)),
            ('>', Some('=')) => (2, Lexical::Compare(Comparison::GreaterOrEqual)),
            ('>', _) => (1, Lexical::Compare(Comparison::Greater)),
            ('<', Some('=')) => (2, Lexical::Compare(Comparison::LessOrEqual)),
            ('<', _) => (1, Lexical::Compare(Comparison::Less)),
            ('&', Some('&')) => (2, Lexical::Keyword(Keyword::And)),
            ('|', Some('|')) => (2, Lexical::Keyword(Keyword::Or)),
            ('.', _) => (1, Lexical::Dot),
            ('*', _) if self.follows_a_bracket() => (1, Lexical::Punctuation('*')),
            ('*', _) => (1, Lexical::Calculate(Arithmetic::Multiply)),
            ('+', _) => (1, Lexical::Calculate(Arithmetic::Add)),
            ('-', _) => (1, Lexical::Calculate(Arithmetic::Subtract)),
            ('/', _) => (1, Lexical::Calculate(Arithmetic::Divide)),
            ('%', _) => (1, Lexical::Calculate(Arithmetic::Remainder)),
            ('(' | ')' | '[' | ']' | ',', _) => (1, Lexical::Punctuation(first)),
            _ => {
                let message = filters::unexpected(first);
                return self.push_error(first.len_utf8(), Reason::Other, message);
            }
        };
        self.push(length, kind);
    }

    fn follows_a_bracket(&self) -> bool {
        matches!(
            self.tokens.last(),
            Some(Lexeme {
                kind: Lexical::Punctuation('['),
                ..
            })
        )
    }

    /// Whether the token before this place ends an operand. A `/` is then a
    /// division, otherwise it starts a regular expression.
    fn follows_an_operand(&self) -> bool {
        self.tokens.last().is_some_and(|last| match &last.kind {
            Lexical::Field(_)
            | Lexical::Meta(_)
            | Lexical::Boolean(_)
            | Lexical::Null
            | Lexical::String(_)
            | Lexical::Number(_)
            | Lexical::Date
            | Lexical::Regex(_)
            | Lexical::Punctuation(')' | ']')
            // `.` alone is the record itself, or the item: `any(sizes, . / 2 > 1)`.
            | Lexical::Dot => true,
            Lexical::Error(bad) => matches!(bad.reason, Reason::Hyphen | Reason::Pattern),
            _ => false,
        })
    }
}

/// Whether the last token is `is`, or the `not` of `is not`.
pub(super) fn follows_is(tokens: &[Lexeme]) -> bool {
    let keyword = |back: usize| match tokens.len().checked_sub(back).map(|at| &tokens[at].kind) {
        Some(Lexical::Keyword(keyword)) => Some(*keyword),
        _ => None,
    };
    match keyword(1) {
        Some(Keyword::Is) => true,
        Some(Keyword::Not) => keyword(2) == Some(Keyword::Is),
        _ => false,
    }
}

/// `date-time` is one word everywhere.
fn date_time<'a>(rest: &'a str, word: &str) -> Option<&'a str> {
    let whole = rest.get(.."date-time".len())?;
    let ends = !rest[whole.len()..]
        .starts_with(|character: char| character.is_ascii_alphanumeric() || character == '_');
    (word.eq_ignore_ascii_case("date") && whole.eq_ignore_ascii_case("date-time") && ends)
        .then_some(whole)
}

/// The length of the date at the start of the text. When the whole match is
/// followed by something that must not follow a date, shorter forms are tried.
fn date_length(text: &str) -> Option<usize> {
    let found = DATE.captures(text)?;
    let end = |group: usize| found.get(group).map(|part| part.end());
    [end(0), end(3), end(2), end(1), Some("2026-12-15".len())]
        .into_iter()
        .flatten()
        .find(|&end| {
            !text[end..].starts_with(|next: char| {
                next.is_ascii_alphanumeric() || next == '_' || next == '-'
            })
        })
}

/// The length of the string at the start of the text, with its quotes.
fn string_length(text: &str, quote: char) -> Option<usize> {
    let mut characters = text.char_indices().skip(1);
    while let Some((at, character)) = characters.next() {
        if character == '\\' {
            characters.next();
        } else if character == quote {
            return Some(at + 1);
        }
    }
    None
}

/// The length of the regular expression at the start of the text, with its
/// slashes. A slash inside `[…]` does not end it.
fn regex_length(text: &str) -> Option<usize> {
    let mut in_class = false;
    let mut characters = text.char_indices().skip(1);
    while let Some((at, character)) = characters.next() {
        match character {
            '\\' => {
                characters.next();
            }
            '[' => in_class = true,
            ']' => in_class = false,
            '/' if !in_class => return Some(at + 1),
            _ => {}
        }
    }
    None
}

/// The text that stands between quotes (Conditions reference, section 2.3).
/// `None` when it has an escape or a character that JSON does not allow.
fn decode(body: &str, quote: char) -> Option<String> {
    let mut decoded = String::with_capacity(body.len());
    let mut rest = body.chars();
    while let Some(character) = rest.next() {
        if character != '\\' {
            if character < ' ' && character != '\t' {
                return None;
            }
            decoded.push(character);
            continue;
        }
        decoded.push(match rest.next()? {
            escaped @ ('"' | '\'') if escaped == quote => escaped,
            escaped @ ('\\' | '/') => escaped,
            'b' => '\u{8}',
            'f' => '\u{c}',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'u' => decode_unit(&mut rest)?,
            _ => return None,
        });
    }
    Some(decoded)
}

/// The character after `\u`. Half of a surrogate pair becomes U+FFFD.
fn decode_unit(rest: &mut std::str::Chars<'_>) -> Option<char> {
    let unit = |rest: &mut std::str::Chars<'_>| {
        (0..4).try_fold(0, |value, _| Some(value * 16 + rest.next()?.to_digit(16)?))
    };
    let first = unit(rest)?;
    if (0xd800..0xdc00).contains(&first) && rest.as_str().starts_with("\\u") {
        let mut ahead = rest.clone();
        ahead.nth(1);
        let second = unit(&mut ahead)?;
        if (0xdc00..0xe000).contains(&second) {
            *rest = ahead;
            return char::from_u32(0x1_0000 + (first - 0xd800) * 0x400 + second - 0xdc00);
        }
    }
    Some(char::from_u32(first).unwrap_or(char::REPLACEMENT_CHARACTER))
}

/// A mistake in a text, in bytes.
#[derive(Clone, Debug)]
pub(super) struct Mistake {
    pub(super) message: Text,
    pub(super) start: usize,
    pub(super) end: usize,
    /// Whether it is about a regular expression.
    pub(super) pattern: bool,
}

impl Mistake {
    /// The first bad token.
    pub(super) fn first(tokens: &[Lexeme]) -> Option<Self> {
        tokens.iter().find_map(|token| match &token.kind {
            Lexical::Error(bad) => Some(Self {
                message: bad.message.clone(),
                start: token.start,
                end: token.end,
                pattern: bad.reason == Reason::Pattern,
            }),
            _ => None,
        })
    }

    /// The error with its place in UTF-16 units.
    pub(super) fn into_error(self, text: &str) -> ConditionError {
        let units = |text: &str| text.encode_utf16().count();
        let start = units(&text[..self.start]);
        let span = TextSpan {
            start,
            end: start + units(&text[self.start..self.end]),
        };
        let message = self.message;
        if self.pattern {
            ConditionError::Pattern { message, span }
        } else {
            ConditionError::Syntax { message, span }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tokens as `kind:text`, with the value where it differs.
    fn shown(text: &str) -> Vec<String> {
        tokens(text)
            .iter()
            .map(|token| {
                let source = &text[token.start..token.end];
                match &token.kind {
                    Lexical::Field(name) => format!("field {name}"),
                    Lexical::Dot => "dot".to_owned(),
                    Lexical::Meta(name) => format!("meta {name}"),
                    Lexical::Function(name) => format!("function {name}"),
                    Lexical::Keyword(keyword) => format!("{keyword:?}"),
                    Lexical::Kind(name) => format!("kind {name}"),
                    Lexical::Boolean(value) => format!("boolean {value}"),
                    Lexical::Null => "null".to_owned(),
                    Lexical::String(value) => format!("string {value}"),
                    Lexical::Number(value) => format!("number {}", value.as_double()),
                    Lexical::Date => format!("date {source}"),
                    Lexical::Regex(pattern) => format!("regex {pattern:?}"),
                    Lexical::Compare(comparison) => format!("{comparison:?}"),
                    Lexical::Calculate(operator) => format!("{operator:?}"),
                    Lexical::Punctuation(character) => character.to_string(),
                    Lexical::Error(bad) => format!("error {}", bad.message),
                }
            })
            .collect()
    }

    fn mistake(text: &str) -> (String, usize, usize) {
        let error = Mistake::first(&tokens(text))
            .unwrap_or_else(|| panic!("{text} has a bad token"))
            .into_error(text);
        (error.to_string(), error.span().start, error.span().end)
    }

    #[test]
    fn every_token_kind() {
        let cases: [(&str, &[&str]); 30] = [
            (
                "level Größe _a1",
                &["field level", "field Größe", "field _a1"],
            ),
            ("user.email", &["field user", "dot", "field email"]),
            (
                ".and a.is",
                &["dot", "field and", "field a", "dot", "field is"],
            ),
            ("$Line $", &["meta $line", "meta $"]),
            ("LEN (a)", &["function len", "(", "field a", ")"]),
            ("AND or Not", &["And", "Or", "Not"]),
            ("&& || !", &["And", "Or", "Not"]),
            ("a is Email", &["field a", "Is", "kind email"]),
            ("a is NOT and", &["field a", "Is", "Not", "kind and"]),
            ("a !in", &["field a", "Not", "In"]),
            ("contains icontains", &["Contains", "Icontains"]),
            ("startswith endswith", &["Startswith", "Endswith"]),
            ("matches", &["Matches"]),
            ("True false", &["boolean true", "boolean false"]),
            ("NULL", &["null"]),
            (
                r#""a\"\u00e9\ud83d\ude00" 'it\'s "x"'"#,
                &["string a\"é😀", "string it's \"x\""],
            ),
            (
                "01 1.50 2e3 1e-5",
                &["number 1", "number 1.5", "number 2000", "number 0.00001"],
            ),
            ("5. .5", &["number 5", "dot", "dot", "number 5"]),
            ("2026-12-15", &["date 2026-12-15"]),
            (
                "2026-12-15T08:30 2026-12-15t08:30:00.5+07:00",
                &["date 2026-12-15T08:30", "date 2026-12-15t08:30:00.5+07:00"],
            ),
            (r"/a[/]\/b/i", &[r"regex /a[/]\/b/i"]),
            ("//", &["regex //"]),
            ("= == !=", &["Equal", "Equal", "NotEqual"]),
            (
                "> >= < <=",
                &["Greater", "GreaterOrEqual", "Less", "LessOrEqual"],
            ),
            (
                "a + b - c",
                &["field a", "Add", "field b", "Subtract", "field c"],
            ),
            (
                "a * b % c",
                &["field a", "Multiply", "field b", "Remainder", "field c"],
            ),
            ("a[*] [ ] ,", &["field a", "[", "*", "]", "[", "]", ","]),
            (
                "date-time DATE-TIME",
                &["field date-time", "field DATE-TIME"],
            ),
            ("a is date-time", &["field a", "Is", "kind date-time"]),
            (
                "a;\u{a0}b",
                &[
                    "field a",
                    &format!("error {}", filters::unexpected(';')),
                    "field b",
                ],
            ),
        ];
        for (text, expected) in cases {
            assert_eq!(shown(text), expected, "{text}");
        }
        let spans: Vec<_> = tokens("a  >= 'é'")
            .iter()
            .map(|token| (token.start, token.end))
            .collect();
        assert_eq!(spans, [(0, 1), (3, 5), (6, 10)]);
    }

    #[test]
    fn the_first_bad_token_wins() {
        assert_eq!(
            mistake("a # \"x"),
            (filters::unexpected('#').to_string(), 2, 3)
        );
    }

    fn a_name(run: &str) -> String {
        filters::hyphen_in_name(run).into()
    }

    fn a_digit(run: &str) -> String {
        filters::not_a_date_or_number(run).into()
    }

    #[test]
    fn a_hyphen_after_a_letter() {
        assert_eq!(
            mistake("user-agent == \"curl\""),
            (a_name("user-agent"), 0, 10)
        );
        assert_eq!(mistake("$line-1 == 0"), (a_name("$line-1"), 0, 7));
        assert_eq!(mistake("user.first-name"), (a_name("first-name"), 5, 15));
        assert_eq!(mistake("a- b"), (a_name("a-"), 0, 2));
        assert_eq!(mistake("date-time-x"), (a_name("date-time-x"), 0, 11));
        assert_eq!(mistake("a is date-timex"), (a_name("date-timex"), 5, 15));
    }

    #[test]
    fn a_hyphen_after_a_digit() {
        assert_eq!(mistake("ts > 2026-12-1"), (a_digit("2026-12-1"), 5, 14));
        assert_eq!(mistake("10-3 == 7"), (a_digit("10-3"), 0, 4));
        assert_eq!(mistake("1.5-2"), (a_digit("5-2"), 2, 5));
        assert_eq!(mistake("2026-12-15x"), (a_digit("2026-12-15x"), 0, 11));
    }

    #[test]
    fn a_hyphen_that_touches_nothing_subtracts() {
        for text in [
            "a -1",
            "(a)-1",
            "len(x)-1",
            "items[0]-1",
            "\"a\"-1",
            "a - b",
            "- 5",
        ] {
            let found = tokens(text);
            assert!(Mistake::first(&found).is_none(), "{text}");
            assert!(
                found
                    .iter()
                    .any(|token| matches!(token.kind, Lexical::Calculate(Arithmetic::Subtract))),
                "{text}"
            );
        }
    }

    #[test]
    fn an_error_never_overlaps_the_token_before_it() {
        for text in [
            "1.5-2",
            "a == /x/i-1",
            "a.b-c",
            "$line-1",
            "a is date-time-x",
        ] {
            let found = tokens(text);
            assert!(
                found.windows(2).all(|pair| pair[0].end <= pair[1].start),
                "{text}"
            );
            assert!(found.iter().all(|token| token.start < token.end), "{text}");
        }
    }

    #[test]
    fn a_slash_after_an_operand_divides() {
        assert_eq!(shown("a / 2"), ["field a", "Divide", "number 2"]);
        assert_eq!(shown("a matches /2/"), ["field a", "Matches", "regex /2/"]);
        for text in [
            "1 /2",
            "\"a\" / 2",
            "/x/ / 2",
            "$line / 2",
            "a[0] / 2",
            "(a) / 2",
            ". / 2",
        ] {
            assert!(shown(text).contains(&"Divide".to_owned()), "{text}");
        }
    }

    #[test]
    fn spans_count_utf16() {
        assert_eq!(
            mistake("\"😀\" == #"),
            (filters::unexpected('#').to_string(), 8, 9)
        );
        assert_eq!(
            mistake("a 😀"),
            (filters::unexpected('😀').to_string(), 2, 4)
        );
    }

    #[test]
    fn quotes_have_their_own_escapes() {
        let bad = &filters::BAD_ESCAPE;
        for text in [
            r#""a\qb""#,
            r#""it\'s""#,
            r#"'a\"b'"#,
            "\"a\nb\"",
            r#""\u12""#,
        ] {
            assert_eq!(mistake(text), (bad.to_string(), 0, text.len()), "{text}");
        }
        assert_eq!(shown("\"a\tb\""), ["string a\tb"]);
        assert_eq!(shown(r#""\ud800x""#), ["string \u{fffd}x"]);
        assert_eq!(
            mistake("level == \"error"),
            (filters::MISSING_QUOTE.to_string(), 9, 15)
        );
        assert_eq!(
            mistake(r#""a\""#),
            (filters::MISSING_QUOTE.to_string(), 0, 4)
        );
    }

    #[test]
    fn a_date_that_does_not_fit_is_read_as_the_preview_does() {
        // A shorter form fits when nothing forbidden follows it.
        assert_eq!(
            shown("2026-12-15T08:30:0"),
            [
                "date 2026-12-15T08:30",
                &format!("error {}", filters::unexpected(':')),
                "number 0"
            ]
        );
        assert_eq!(shown("2026-12-15,1"), ["date 2026-12-15", ",", "number 1"]);
    }

    #[test]
    fn every_message_about_a_pattern() {
        let huge = "/(?:a{1000}){1000}/";
        for (text, message) in [
            ("/a/g", filters::flag_not_supported('g')),
            ("/a/iug", filters::flag_not_supported('u')),
            ("/(?=a)/", filters::LOOK_AROUND.clone()),
            ("/(?!a)/", filters::LOOK_AROUND.clone()),
            ("/(?<=a)b/", filters::LOOK_AROUND.clone()),
            ("/(?<!a)b/", filters::LOOK_AROUND.clone()),
            (r"/(a)\1/", filters::BACK_REFERENCES.clone()),
            (huge, filters::PATTERN_TOO_LARGE.clone()),
            ("/(/", filters::PATTERN_NOT_VALID.clone()),
            ("/a/ii", filters::PATTERN_NOT_VALID.clone()),
            ("/error: look-around(/", filters::PATTERN_NOT_VALID.clone()),
        ] {
            let found = tokens(text);
            let error = Mistake::first(&found).expect("it is refused");
            assert!(error.pattern, "{text}");
            assert_eq!(
                mistake(text),
                (message.to_string(), 0, text.len()),
                "{text}"
            );
        }
        assert_eq!(
            mistake("a matches /x"),
            (filters::MISSING_SLASH.to_string(), 10, 12)
        );
    }
}
