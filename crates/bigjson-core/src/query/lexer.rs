//! Text to tokens (Queries reference, "Text").
//!
//! What stands in the `( )` of `filter`, `some`, `every` and `find` is a condition. That one is
//! cut by the rules of conditions, and is one token here (Queries reference, 6.3).

use std::fmt;
use std::sync::LazyLock;

use bigjson_text::{Text, queries};
use regex::Regex;

use super::hint::is_keyword;
use super::{Number, QueryError, TextSpan};
use crate::cond::Pattern;
use crate::cond::inside::{Fault, Piece, cut};
use crate::limits::{QUERY_PATTERN_MAX_BYTES, QUERY_PATTERNS_MAX};

/// A piece of the text, in bytes.
#[derive(Debug)]
pub(super) struct Lexeme {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) kind: Lexical,
}

/// What a piece of the text is. What a word means follows from its place, so it is left to
/// those who know that: a name, a member, a function or a word that the language keeps.
#[derive(Debug)]
pub(super) enum Lexical {
    /// Without the line end behind it.
    Comment,
    /// A word, also one that begins with `$` or is no more than that.
    Word,
    /// Without a sign.
    Number(Number),
    /// A text in quotes, with its escapes read.
    Text(String),
    /// A run of characters of a template, with its escapes read. It begins and ends the
    /// template when a backquote stands there. An empty run inside of a template is no
    /// token.
    Characters {
        text: String,
        #[allow(dead_code, reason = "the completion needs it")]
        opens: bool,
        closes: bool,
    },
    Pattern(Pattern),
    /// A pattern that was not compiled, so nobody knows whether it can be read: in the text
    /// before a cursor, and behind a bad pattern. What the parser gets has none of them but
    /// behind the mistake that it tells.
    PatternLeft,
    /// All that stands behind the `(` of a `filter` and its like, up to its `)` or to the end
    /// of the text. It can be empty.
    Condition(Box<Cut>),
    /// One of [`SYMBOLS`], or the `${` of a template. The `}` that ends that one is a
    /// symbol like any other.
    Symbol(&'static str),
    Bad(Bad),
}

/// A condition that was cut and not read.
pub(super) struct Cut {
    pub(super) piece: Piece,
    /// Its patterns, in their order. They are the ones that it tests with.
    pub(super) patterns: Vec<Pattern>,
    /// The old form `r =>` at its beginning. It goes before all that is wrong behind it.
    old_form: Option<Mistake>,
}

impl Cut {
    fn mistake(&self) -> Option<Mistake> {
        let bad = || self.piece.first_bad().map(Mistake::from);
        self.old_form.clone().or_else(bad)
    }
}

impl fmt::Debug for Cut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.piece.colours()).finish()
    }
}

/// A piece that cannot be read.
#[derive(Clone, Debug)]
pub(super) struct Bad {
    /// Its place can be a part of the piece: an escape in a text.
    pub(super) mistake: Mistake,
    /// Whether it is never closed. It goes on to the end of the text then.
    #[allow(dead_code, reason = "the completion needs it")]
    pub(super) is_open: bool,
    /// Whether it stands for a value, so that a `/` behind it divides.
    is_value: bool,
}

/// A mistake in a text, in bytes.
#[derive(Clone, Debug)]
pub(super) struct Mistake {
    pub(super) message: Text,
    pub(super) start: usize,
    pub(super) end: usize,
}

impl Mistake {
    /// The first bad token.
    pub(super) fn first(tokens: &[Lexeme]) -> Option<Self> {
        tokens.iter().find_map(|token| match &token.kind {
            Lexical::Bad(bad) => Some(bad.mistake.clone()),
            Lexical::Condition(cut) => cut.mistake(),
            _ => None,
        })
    }

    /// The error with its place in UTF-16 units.
    pub(super) fn into_error(self, text: &str) -> QueryError {
        QueryError {
            message: self.message,
            span: Some(span(text, self.start, self.end)),
        }
    }
}

impl From<Fault> for Mistake {
    fn from(fault: Fault) -> Self {
        Self {
            message: fault.message,
            start: fault.place.start,
            end: fault.place.end,
        }
    }
}

/// A place in bytes as one in UTF-16 units.
pub(super) fn span(text: &str, start: usize, end: usize) -> TextSpan {
    let units = |text: &str| text.encode_utf16().count();
    let before = units(&text[..start]);
    TextSpan {
        start: before,
        end: before + units(&text[start..end]),
    }
}

/// All symbols (Queries reference, 2.1), the longer ones first.
pub(super) const SYMBOLS: &[&str] = &[
    "...", "===", "!==", "?.", "??", "=>", "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=",
    "/=", "%=", "**", "++", "--", "<<", ">>", ".", "(", ")", "[", "]", "{", "}", ",", ":", "?",
    "+", "-", "*", "/", "%", "!", "<", ">", ";", "=", "&", "|", "^", "~",
];

/// White space as `\s` of JavaScript has it (Conditions reference, section 2).
pub(super) fn is_space(character: char) -> bool {
    matches!(character,
        '\t'..='\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}'
        | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

/// A text without the white space and the comments at its start. A comment that is not closed
/// stays.
pub(super) fn skip_space(text: &str) -> &str {
    let mut rest = text;
    loop {
        rest = rest.trim_start_matches(is_space);
        let behind = if rest.starts_with("//") {
            Some(rest.find('\n').unwrap_or(rest.len()))
        } else if let Some(comment) = rest.strip_prefix("/*") {
            comment.find("*/").map(|end| end + "/**/".len())
        } else {
            None
        };
        match behind {
            Some(at) => rest = &rest[at..],
            None => return rest,
        }
    }
}

/// Cuts a text into tokens, comments included. It never fails: what cannot be read is a
/// token with its message. A template that is not closed is one such token, whatever stands
/// in it.
pub(super) fn tokens(text: &str) -> Vec<Lexeme> {
    tokens_with(text, &mut Pattern::new)
}

/// The same with somebody else who makes a pattern of its source and its flags, or says what is
/// wrong with it. He is not asked for those that are too many or too long, and for none behind
/// a bad one.
pub(super) fn tokens_with(text: &str, compile: Compile<'_>) -> Vec<Lexeme> {
    let mut lexer = Lexer::new(text, Some(compile));
    lexer.read_all();
    lexer.close_templates();
    lexer.tokens
}

/// The same for the text before a cursor, for the completion. A template that is not closed
/// is left cut into its parts, and patterns are not compiled, because that costs much more
/// than all the rest: each of them is a [`Lexical::PatternLeft`], and in a condition any other
/// one stands in its place.
pub(super) fn tokens_before(text: &str) -> Vec<Lexeme> {
    let mut lexer = Lexer::new(text, None);
    lexer.read_all();
    lexer.tokens
}

fn expression(pattern: &str) -> Regex {
    Regex::new(pattern).expect("the expression is valid")
}

static WORD: LazyLock<Regex> = LazyLock::new(|| expression(r"^[\p{L}_$][\p{L}\p{N}_$]*"));
static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| expression(r"^(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?"));
/// What touches the end of a number belongs to it, and makes it wrong.
static NUMBER_RUN: LazyLock<Regex> = LazyLock::new(|| expression(r"^[\p{L}\p{N}_.]+"));

/// A pattern that costs nothing. It stands for others where nobody tests with them.
pub(super) static ANY_PATTERN: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::new("", "").expect("the expression is valid"));
/// A name as conditions have it: no `$` in it.
static NAME: LazyLock<Regex> = LazyLock::new(|| expression(r"^[\p{L}_][\p{L}\p{N}_]*"));

/// Makes a pattern of its source and its flags, or says why not.
type Compile<'p> = &'p mut dyn FnMut(&str, &str) -> Result<Pattern, Text>;

/// The patterns of a text, those in its conditions among them.
struct Patterns<'p> {
    /// How many there were.
    count: usize,
    /// `None` when they are not compiled: for the completion, and behind the first bad one.
    compile: Option<Compile<'p>>,
}

impl Patterns<'_> {
    /// The next one. `None` for one that nobody looks at.
    fn read(&mut self, source: &str, flags: &str) -> Result<Option<Pattern>, Text> {
        self.count += 1;
        let Some(compile) = &mut self.compile else {
            return Ok(None);
        };
        let read = if self.count > QUERY_PATTERNS_MAX {
            Err(queries::too_many_patterns(QUERY_PATTERNS_MAX as u64))
        } else if source.len() as u64 > QUERY_PATTERN_MAX_BYTES {
            // To read such a one can take more than a gigabyte.
            Err(queries::PATTERN_TOO_LARGE.clone())
        } else {
            compile(source, flags).map(Some)
        };
        if read.is_err() {
            // The error of the text is this one or stands before it: nobody needs the others.
            self.compile = None;
        }
        read
    }
}

/// What is open at a place, as far as a `}` needs to know.
enum Open {
    /// The characters of a template. Its first token is the one with this number.
    Template(usize),
    /// `${`.
    Hole,
    /// `{`.
    Brace,
}

struct Lexer<'a, 'p> {
    text: &'a str,
    at: usize,
    tokens: Vec<Lexeme>,
    open: Vec<Open>,
    patterns: Patterns<'p>,
    /// Whether the last token ends a value. A `/` is a division then, and otherwise it
    /// starts a pattern. Comments do not count, here and in the next one.
    ends_a_value: bool,
    /// Whether the last token is `.` or `?.`.
    is_behind_a_dot: bool,
    /// The last token, when it is the name of a method or a step that takes a condition.
    asks: Option<&'a str>,
}

impl<'a, 'p> Lexer<'a, 'p> {
    fn new(text: &'a str, compile: Option<Compile<'p>>) -> Self {
        Self {
            text,
            at: 0,
            tokens: Vec::new(),
            open: Vec::new(),
            patterns: Patterns { count: 0, compile },
            ends_a_value: false,
            is_behind_a_dot: false,
            asks: None,
        }
    }

    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn read_all(&mut self) {
        while let Some(character) = self.rest().chars().next() {
            if is_space(character) {
                self.at += character.len_utf8();
            } else {
                self.read(character);
            }
        }
    }

    /// The outermost template that is still open takes all that stands behind its start.
    fn close_templates(&mut self) {
        let outermost = self.open.iter().find_map(|open| match open {
            Open::Template(first) => Some(*first),
            _ => None,
        });
        if let Some(first) = outermost {
            self.at = self.tokens[first].start;
            self.tokens.truncate(first);
            self.push_open(queries::MISSING_BACKQUOTE.clone());
        }
    }

    /// Adds the token from the current place on, and goes behind it.
    fn push(&mut self, length: usize, kind: Lexical) {
        let start = self.at;
        self.at += length;
        let ends_a_value = match &kind {
            Lexical::Comment => None,
            Lexical::Word => Some(self.is_behind_a_dot || !is_keyword(&self.text[start..self.at])),
            Lexical::Number(_) | Lexical::Text(_) | Lexical::Pattern(_) | Lexical::PatternLeft => {
                Some(true)
            }
            Lexical::Characters { closes, .. } => Some(*closes),
            Lexical::Symbol(symbol) => Some(matches!(*symbol, ")" | "]" | "}")),
            Lexical::Condition(_) => Some(false),
            Lexical::Bad(bad) => Some(bad.is_value),
        };
        if let Some(ends_a_value) = ends_a_value {
            let word = &self.text[start..self.at];
            let is_member = matches!(kind, Lexical::Word) && self.is_behind_a_dot;
            self.asks = (is_member && takes_a_condition(word)).then_some(word);
            self.ends_a_value = ends_a_value;
            self.is_behind_a_dot = matches!(kind, Lexical::Symbol("." | "?."));
        }
        self.tokens.push(Lexeme {
            start,
            end: self.at,
            kind,
        });
    }

    /// Adds a literal that cannot be read. The mistake is the whole of it.
    fn push_bad(&mut self, length: usize, message: Text) {
        self.push_bad_part(length, message, (self.at, self.at + length));
    }

    fn push_bad_part(&mut self, length: usize, message: Text, (start, end): (usize, usize)) {
        let mistake = Mistake {
            message,
            start,
            end,
        };
        let bad = Bad {
            mistake,
            is_open: false,
            is_value: true,
        };
        self.push(length, Lexical::Bad(bad));
    }

    /// Adds all the rest as something that is never closed.
    fn push_open(&mut self, message: Text) {
        let mistake = Mistake {
            message,
            start: self.at,
            end: self.text.len(),
        };
        let bad = Bad {
            mistake,
            is_open: true,
            is_value: true,
        };
        self.push(self.rest().len(), Lexical::Bad(bad));
    }

    fn read(&mut self, first: char) {
        let rest = self.rest();
        match first {
            '"' | '\'' => self.read_text(first),
            '`' => {
                self.open.push(Open::Template(self.tokens.len()));
                self.read_characters(true);
            }
            '/' if rest.starts_with("//") => {
                self.push(rest.find('\n').unwrap_or(rest.len()), Lexical::Comment);
            }
            '/' if rest.starts_with("/*") => match rest[2..].find("*/") {
                Some(length) => self.push(length + "/**/".len(), Lexical::Comment),
                None => self.push_open(queries::MISSING_COMMENT_END.clone()),
            },
            '/' if !self.ends_a_value => self.read_pattern(),
            '0'..='9' => self.read_number(),
            '.' if !self.ends_a_value
                && rest[1..].starts_with(|next: char| next.is_ascii_digit()) =>
            {
                self.read_number();
            }
            _ => match word_length(rest) {
                0 => self.read_symbol(first),
                length => self.push(length, Lexical::Word),
            },
        }
    }

    fn read_text(&mut self, quote: char) {
        let rest = self.rest();
        match text_end(rest, quote) {
            TextEnd::Quote(at) => match decode(&rest[1..at]) {
                Ok(value) => self.push(at + 1, Lexical::Text(value)),
                Err(escape) => self.push_bad_escape(at + 1, 1, escape),
            },
            TextEnd::Line(at) => {
                let message = queries::TEXT_ENDS_WITH_LINE.clone();
                self.push_bad(at, message);
            }
            TextEnd::Nowhere => self.push_open(queries::MISSING_QUOTE.clone()),
        }
    }

    /// `before` bytes stand between the start of the token and what was decoded.
    fn push_bad_escape(&mut self, length: usize, before: usize, escape: (usize, usize)) {
        let from = self.at + before;
        let place = (from + escape.0, from + escape.1);
        self.push_bad_part(length, queries::UNKNOWN_ESCAPE.clone(), place);
    }

    /// The characters of a template up to its end or the next `${`, and that `${`.
    fn read_characters(&mut self, opens: bool) {
        let rest = self.rest();
        let start = usize::from(opens);
        let mut end = rest.len();
        let mut closes = false;
        let mut bytes = rest.bytes().enumerate().skip(start);
        while let Some((at, byte)) = bytes.next() {
            match byte {
                // What stands behind it is skipped: the first byte of it is enough.
                b'\\' => {
                    bytes.next();
                }
                b'`' => {
                    closes = true;
                    end = at;
                    break;
                }
                b'$' if rest[at + 1..].starts_with('{') => {
                    end = at;
                    break;
                }
                _ => {}
            }
        }
        let is_last = end == rest.len();
        let length = end + usize::from(closes);
        if length > 0 {
            match decode(&rest[start..end]) {
                Ok(text) => {
                    self.push(
                        length,
                        Lexical::Characters {
                            text,
                            opens,
                            closes,
                        },
                    );
                }
                Err(escape) => self.push_bad_escape(length, start, escape),
            }
        }
        if closes {
            self.open.pop();
        } else if !is_last {
            self.open.push(Open::Hole);
            self.push(2, Lexical::Symbol("${"));
        }
    }

    fn read_pattern(&mut self) {
        let rest = self.rest();
        let Some(body) = pattern_length(rest) else {
            self.push_open(queries::MISSING_SLASH.clone());
            return;
        };
        let flags = rest[body..].bytes();
        let length = body + flags.take_while(u8::is_ascii_alphabetic).count();
        match self.patterns.read(&rest[1..body - 1], &rest[body..length]) {
            Ok(Some(pattern)) => self.push(length, Lexical::Pattern(pattern)),
            Ok(None) => self.push(length, Lexical::PatternLeft),
            Err(message) => self.push_bad(length, message),
        }
    }

    /// What stands behind the `(` of a call that takes a condition, without its `)`.
    fn read_condition(&mut self, method: &str) {
        let old_form = old_form(self.rest()).map(|(start, end)| Mistake {
            message: only_condition(&self.rest()[start..end], method),
            start: self.at + start,
            end: self.at + end,
        });
        let mut patterns = Vec::new();
        let piece = cut(self.text, self.at, &mut |source, flags| {
            let Some(pattern) = self.patterns.read(source, flags)? else {
                return Ok(ANY_PATTERN.clone());
            };
            patterns.push(pattern.clone());
            Ok(pattern)
        });
        let end = piece.close().unwrap_or(self.text.len());
        let condition = Box::new(Cut {
            piece,
            patterns,
            old_form,
        });
        self.push(end - self.at, Lexical::Condition(condition));
    }

    fn read_number(&mut self) {
        let rest = self.rest();
        let number = NUMBER.find(rest).map_or("", |number| number.as_str());
        if let Some(more) = NUMBER_RUN.find(&rest[number.len()..]) {
            let run = &rest[..number.len() + more.len()];
            let message = queries::not_a_number(run);
            self.push_bad(run.len(), message);
            return;
        }
        let value = Number::written(number);
        if value.as_double().is_finite() {
            self.push(number.len(), Lexical::Number(value));
        } else {
            self.push_bad(number.len(), queries::number_too_large(number));
        }
    }

    fn read_symbol(&mut self, first: char) {
        let rest = self.rest();
        let Some(symbol) = SYMBOLS
            .iter()
            .find(|symbol| symbol.starts_with(first) && rest.starts_with(**symbol))
        else {
            let bad = Bad {
                mistake: Mistake {
                    message: queries::unexpected(first),
                    start: self.at,
                    end: self.at + first.len_utf8(),
                },
                is_open: false,
                is_value: false,
            };
            return self.push(first.len_utf8(), Lexical::Bad(bad));
        };
        let asks = self.asks;
        self.push(symbol.len(), Lexical::Symbol(symbol));
        match *symbol {
            "(" => {
                if let Some(method) = asks {
                    self.read_condition(method);
                }
            }
            "{" => self.open.push(Open::Brace),
            "}" => {
                if let Some(Open::Hole) = self.open.pop() {
                    self.read_characters(false);
                }
            }
            _ => {}
        }
    }
}

/// Whether a condition stands in the `( )` behind this word, when it is a member.
fn takes_a_condition(word: &str) -> bool {
    matches!(word, "filter" | "some" | "every" | "find")
}

/// The place of the old form of a condition at the start of a text: `r =>`, from the first name,
/// or from the `(` around the names, to the end of the `=>` (Queries reference, 6.3).
fn old_form(text: &str) -> Option<(usize, usize)> {
    let name = |text| NAME.find(text).map(|name| name.len());
    let start = text.len() - text.trim_start_matches(is_space).len();
    let mut rest = &text[start..];
    if let Some(inside) = rest.strip_prefix('(') {
        rest = inside;
        loop {
            rest = rest.trim_start_matches(is_space);
            rest = rest[name(rest)?..].trim_start_matches(is_space);
            if let Some(behind) = rest.strip_prefix(')') {
                rest = behind;
                break;
            }
            rest = rest.strip_prefix(',')?;
        }
    } else {
        rest = &rest[name(rest)?..];
    }
    let rest = rest.trim_start_matches(is_space).strip_prefix("=>")?;
    Some((start, text.len() - rest.len()))
}

/// The message for this old form. One name is said, because what is left without the `r =>`,
/// `r.a == 1` or `r == 1`, is read and asks for a field `r`.
fn only_condition(form: &str, method: &str) -> Text {
    let names = form.trim_end_matches("=>");
    let names = names.trim_matches(|one| is_space(one) || matches!(one, '(' | ')'));
    if names.contains(',') {
        queries::write_only_condition(method)
    } else {
        queries::write_only_condition_without(names)
    }
}

/// The word at the start of a text, with all those that touch it with a hyphen between two:
/// `x-request-id`.
pub(super) fn hyphened(text: &str) -> &str {
    static RUN: LazyLock<Regex> =
        LazyLock::new(|| expression(r"^[\p{L}\p{N}_$]+(?:-[\p{L}\p{N}_$]+)*"));
    RUN.find(text).map_or("", |run| run.as_str())
}

/// The length of the word at the start of a text, or 0.
fn word_length(text: &str) -> usize {
    let is_plain = |byte: &u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$');
    let length = text.bytes().take_while(is_plain).count();
    if text[length..].starts_with(|next: char| !next.is_ascii()) {
        WORD.find(text).map_or(0, |word| word.len())
    } else {
        length
    }
}

/// How a text in quotes ends.
enum TextEnd {
    /// With the quote at this place.
    Quote(usize),
    /// With its line, before the line break at this place.
    Line(usize),
    Nowhere,
}

fn text_end(text: &str, quote: char) -> TextEnd {
    let is_line_break = |at: usize| text[at..].starts_with('\n') || text[at..].starts_with("\r\n");
    let mut characters = text.char_indices().skip(1);
    while let Some((at, character)) = characters.next() {
        if is_line_break(at) {
            return TextEnd::Line(at);
        } else if character == quote {
            return TextEnd::Quote(at);
        } else if character == '\\' {
            if is_line_break(at + 1) {
                return TextEnd::Line(at + 1);
            }
            characters.next();
        }
    }
    TextEnd::Nowhere
}

/// The length of the pattern at the start of the text, with its slashes. A slash inside of
/// `[…]` does not end it (Conditions reference, section 2.6).
fn pattern_length(text: &str) -> Option<usize> {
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

/// What stands between quotes or in a template. `\r\n` becomes `\n`: it can stand in a
/// template only. The error is the place of an escape that is not known.
fn decode(body: &str) -> Result<String, (usize, usize)> {
    let mut decoded = String::with_capacity(body.len());
    let mut at = 0;
    while let Some(length) = body[at..].find(['\\', '\r']) {
        decoded.push_str(&body[at..at + length]);
        at += length;
        if body[at..].starts_with('\\') {
            let (character, length) = escape(&body[at..]).map_err(|length| (at, at + length))?;
            decoded.push(character);
            at += length;
        } else {
            if !body[at..].starts_with("\r\n") {
                decoded.push('\r');
            }
            at += 1;
        }
    }
    decoded.push_str(&body[at..]);
    Ok(decoded)
}

/// The character of the escape at the start of a text, and the length of the escape. Half
/// of a surrogate pair is U+FFFD. The error is how much of it to underline.
fn escape(text: &str) -> Result<(char, usize), usize> {
    let known = text[1..].chars().next();
    let character = match known {
        Some('n') => '\n',
        Some('r') => '\r',
        Some('t') => '\t',
        Some('b') => '\u{8}',
        Some('f') => '\u{c}',
        Some('v') => '\u{b}',
        Some('0') => '\0',
        Some(same @ ('\\' | '\'' | '"' | '`' | '/' | '$')) => same,
        Some('x' | 'u') => {
            let (first, length) = code(text)?;
            if (0xd800..0xdc00).contains(&first)
                && let Ok((second, more)) = code(&text[length..])
                && (0xdc00..0xe000).contains(&second)
            {
                let whole = 0x1_0000 + (first - 0xd800) * 0x400 + second - 0xdc00;
                let character = char::from_u32(whole).unwrap_or(char::REPLACEMENT_CHARACTER);
                return Ok((character, length + more));
            }
            let character = char::from_u32(first).unwrap_or(char::REPLACEMENT_CHARACTER);
            return Ok((character, length));
        }
        _ => return Err(1 + known.map_or(0, char::len_utf8)),
    };
    Ok((character, 2))
}

/// The number that `\xHH`, `\uHHHH` or `\u{H…}` at the start of a text names, and its
/// length. The error is as that of [`escape`].
fn code(text: &str) -> Result<(u32, usize), usize> {
    let is_digit = |digits: &str| digits.bytes().all(|byte| byte.is_ascii_hexdigit());
    let fixed = |count: usize| {
        let digits = text.get(2..2 + count).filter(|digits| is_digit(digits));
        let value = digits.and_then(|digits| u32::from_str_radix(digits, 16).ok());
        value.map(|value| (value, 2 + count)).ok_or(2)
    };
    if text.starts_with("\\x") {
        return fixed(2);
    }
    if !text.starts_with("\\u") {
        return Err(2);
    }
    let Some(inside) = text.strip_prefix("\\u{") else {
        return fixed(4);
    };
    let digits = inside
        .find(|next: char| !next.is_ascii_hexdigit())
        .unwrap_or(0);
    if digits == 0 || !inside[digits..].starts_with('}') {
        return Err(2);
    }
    let length = "\\u{}".len() + digits;
    // A number of any length: zeros can stand in front.
    let value = u32::from_str_radix(inside[..digits].trim_start_matches('0'), 16);
    let value = if inside[..digits].bytes().all(|byte| byte == b'0') {
        Ok(0)
    } else {
        value
    };
    match value {
        Ok(value) if value <= u32::from(char::MAX) => Ok((value, length)),
        _ => Err(length),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use bigjson_text::filters;

    use super::*;

    /// A token as `kind:text`, with the value where it differs from the text.
    fn shown(text: &str, token: &Lexeme) -> String {
        let source = &text[token.start..token.end];
        match &token.kind {
            Lexical::Comment => format!("comment:{source}"),
            Lexical::Word => format!("word:{source}"),
            Lexical::Number(number) => format!("number:{source}={}", number.as_double()),
            Lexical::Text(value) => format!("text:{source}={value}"),
            Lexical::Characters {
                text,
                opens,
                closes,
            } => {
                let ends = |is_there: bool| if is_there { "`" } else { "" };
                format!("characters:{}{text}{}", ends(*opens), ends(*closes))
            }
            Lexical::Pattern(_) => format!("pattern:{source}"),
            Lexical::PatternLeft => format!("left:{source}"),
            Lexical::Condition(_) => format!("condition:{source}"),
            Lexical::Symbol(symbol) => {
                assert_eq!(*symbol, source);
                format!("symbol:{source}")
            }
            Lexical::Bad(bad) => {
                let place = &text[bad.mistake.start..bad.mistake.end];
                format!("bad:{source}|{place}|{}", bad.mistake.message)
            }
        }
    }

    /// All of them, with a blank between two.
    fn all(text: &str, tokens: &[Lexeme]) -> String {
        let tokens: Vec<_> = tokens.iter().map(|token| shown(text, token)).collect();
        tokens.join(" ")
    }

    /// The message and the place of the first mistake.
    fn mistake(text: &str) -> (String, usize, usize) {
        let mistake = Mistake::first(&tokens(text)).unwrap_or_else(|| panic!("{text} is right"));
        (String::from(mistake.message), mistake.start, mistake.end)
    }

    #[test]
    fn a_text_becomes_tokens() {
        for (text, expected) in [
            // Words, and what begins with `$`.
            ("a _b1 größe", "word:a word:_b1 word:größe"),
            ("r.$a.in", "word:r symbol:. word:$a symbol:. word:in"),
            ("a$b $ $line", "word:a$b word:$ word:$line"),
            // Numbers.
            (
                "0 12.50 1E-3",
                "number:0=0 number:12.50=12.5 number:1E-3=0.001",
            ),
            ("-5", "symbol:- number:5=5"),
            ("a.0", "word:a symbol:. number:0=0"),
            ("(a).0", "symbol:( word:a symbol:) symbol:. number:0=0"),
            (
                "in .5",
                &format!("word:in bad:.5|.5|{}", queries::not_a_number(".5")),
            ),
            ("[...5]", "symbol:[ symbol:... number:5=5 symbol:]"),
            // Texts and templates.
            (r#""a'b" 'c"d'"#, "text:\"a'b\"=a'b text:'c\"d'=c\"d"),
            ("\"a\rb\"", "text:\"a\rb\"=a\rb"),
            ("`a\r\nb\n`", "characters:`a\nb\n`"),
            ("`a$b$`", "characters:`a$b$`"),
            ("``", "characters:``"),
            (
                "`${a}${b}`",
                "characters:` symbol:${ word:a symbol:} symbol:${ word:b symbol:} characters:`",
            ),
            // Patterns.
            (r"/a[/]\/b/im.", "pattern:/a[/]\\/b/im symbol:."),
            // Comments and white space.
            (
                "a // b\n/* c\n */ d\u{a0}\u{feff}//",
                "word:a comment:// b comment:/* c\n */ word:d comment://",
            ),
            ("a /**/ / b", "word:a comment:/**/ symbol:/ word:b"),
            // The longest symbol wins.
            (
                "?.??? === == => = != !== ! <= << < .. ....",
                "symbol:?. symbol:?? symbol:? symbol:=== symbol:== symbol:=> symbol:= symbol:!= symbol:!== symbol:! symbol:<= symbol:<< symbol:< symbol:. symbol:. symbol:... symbol:.",
            ),
            (
                "a+++b-->=>>/=",
                &format!(
                    "word:a symbol:++ symbol:+ word:b symbol:-- symbol:>= symbol:>> bad:/=|/=|{}",
                    queries::MISSING_SLASH.as_str()
                ),
            ),
        ] {
            assert_eq!(all(text, &tokens(text)), expected, "{text}");
        }
        for symbol in SYMBOLS {
            // Behind a name, because a `/` begins a pattern otherwise.
            let text = format!("a {symbol} b");
            let expected = format!("word:a symbol:{symbol} word:b");
            assert_eq!(all(&text, &tokens(&text)), expected);
        }
        let places: Vec<_> = tokens(" é+ \"x\"")
            .iter()
            .map(|token| (token.start, token.end))
            .collect();
        assert_eq!(places, [(1, 3), (3, 4), (5, 8)]);
    }

    #[test]
    fn a_condition_is_one_token() {
        for (text, expected) in [
            (
                "$.filter(a).map(",
                "word:$ symbol:. word:filter symbol:( condition:a symbol:) symbol:. word:map symbol:(",
            ),
            (
                "a?.some()",
                "word:a symbol:?. word:some symbol:( condition: symbol:)",
            ),
            // Comments of the query can stand before the `(`, and none in the condition.
            (
                "a.every /* ( */ (//) / 2",
                "word:a symbol:. word:every comment:/* ( */ symbol:( condition:// symbol:) \
                 symbol:/ number:2=2",
            ),
            (
                "`${a.find( (b) == \")}`\" )}`",
                "characters:` symbol:${ word:a symbol:. word:find symbol:( \
                 condition: (b) == \")}`\"  symbol:) symbol:} characters:`",
            ),
            // Nothing but these four, and only as members.
            ("filter(a)", "word:filter symbol:( word:a symbol:)"),
            (
                "a.map(a)",
                "word:a symbol:. word:map symbol:( word:a symbol:)",
            ),
            (
                "a.filter[(a)",
                "word:a symbol:. word:filter symbol:[ symbol:( word:a symbol:)",
            ),
            // One that is not closed takes the rest.
            (
                "a.filter(b } c",
                "word:a symbol:. word:filter symbol:( condition:b } c",
            ),
        ] {
            assert_eq!(all(text, &tokens(text)), expected, "{text}");
            assert_eq!(all(text, &tokens_before(text)), expected, "{text}");
        }
    }

    #[test]
    fn the_old_form_of_a_condition_is_a_mistake() {
        // The name is that of the message. Without one there are several, or it is no old form.
        for (form, place, name) in [
            ("r => a", Some("r =>"), Some("r")),
            ("( r ) => a", Some("( r ) =>"), Some("r")),
            (" \n r\u{a0}=> a", Some("r\u{a0}=>"), Some("r")),
            ("( x , i ) => a", Some("( x , i ) =>"), None),
            ("(größe)=>#", Some("(größe)=>"), Some("größe")),
            ("in => a", Some("in =>"), Some("in")),
            ("_ =>", Some("_ =>"), Some("_")),
            ("r = > a", None, None),
            ("() => a", None, None),
            ("(x,) => a", None, None),
            ("(x i) => a", None, None),
            ("$x => a", None, None),
            ("a$b => a", None, None),
            ("a.b => a", None, None),
            ("5 => a", None, None),
            ("a or b => a", None, None),
            ("r = 1", None, None),
        ] {
            for word in ["filter", "some"] {
                let message = match name {
                    Some(name) => queries::write_only_condition_without(name),
                    None => queries::write_only_condition(word),
                };
                let text = format!("é.{word}({form})");
                let found = tokens(&text);
                let old = Mistake::first(&found).filter(|first| first.message == message);
                let old = old.map(|old| &text[old.start..old.end]);
                assert_eq!(old, place, "{text}");
                assert_eq!(shown(&text, found.last().expect("a bracket")), "symbol:)");
            }
        }
    }

    /// Of a query and of its conditions.
    #[test]
    fn the_leftmost_mistake_counts() {
        let old = queries::write_only_condition_without("r");
        for (text, message, place) in [
            ("# a.filter(;)", queries::unexpected("#"), "#"),
            ("a.filter(;) #", queries::unexpected(";"), ";"),
            ("a.filter(b).c(#) .filter(;)", queries::unexpected("#"), "#"),
            ("a.filter(r => ;)", old.clone(), "r =>"),
            ("a # .filter(r => b)", queries::unexpected("#"), "#"),
            (
                "a.filter(b == \"c) #",
                queries::MISSING_QUOTE.clone(),
                "\"c) #",
            ),
            (
                "a.filter(b or /c) #",
                queries::MISSING_SLASH.clone(),
                "/c) #",
            ),
            (
                "`${a.filter(b;}`",
                queries::MISSING_BACKQUOTE.clone(),
                "`${a.filter(b;}`",
            ),
        ] {
            let (found, start, end) = mistake(text);
            assert_eq!(
                (&*found, &text[start..end]),
                (message.as_str(), place),
                "{text}"
            );
        }
    }

    #[test]
    fn a_slash_divides_after_a_value() {
        for (text, divides) in [
            ("a / b", true),
            ("(a) / 2", true),
            ("[1] / 2", true),
            ("/a/.test(b)", false),
            ("x => /a/.test(x)", false),
            ("`${a}` / 2", true),
            // Added.
            ("{a: 1} / 2", true),
            ("\"a\" / 2", true),
            ("1 / 2", true),
            ("a /* b */ / 2", true),
            ("r.in / 2", true),
            ("\"a\" in /a/", false),
            ("typeof /a/", false),
            ("`${/a/}`", false),
        ] {
            let tokens = tokens(text);
            let count = |wanted: fn(&Lexical) -> bool| {
                tokens.iter().filter(|token| wanted(&token.kind)).count()
            };
            let found = (
                count(|kind| matches!(kind, Lexical::Symbol("/"))),
                count(|kind| matches!(kind, Lexical::Pattern(_))),
            );
            assert_eq!(found, if divides { (1, 0) } else { (0, 1) }, "{text}");
        }
    }

    #[test]
    fn templates_hold_templates() {
        for (text, expected) in [
            (
                "`a${`b${c}`}d`",
                "characters:`a symbol:${ characters:`b symbol:${ word:c symbol:} characters:` \
                 symbol:} characters:d`",
            ),
            (
                "`a${\"}\"}b`",
                "characters:`a symbol:${ text:\"}\"=} symbol:} characters:b`",
            ),
            (
                "`${{a: {}}}`",
                "characters:` symbol:${ symbol:{ word:a symbol:: symbol:{ symbol:} symbol:} \
                 symbol:} characters:`",
            ),
        ] {
            assert_eq!(all(text, &tokens(text)), expected, "{text}");
        }
    }

    #[test]
    fn an_escape_is_read() {
        for (escape, expected) in [
            (r"\n", "\n"),
            (r"\r", "\r"),
            (r"\t", "\t"),
            (r"\b", "\u{8}"),
            (r"\f", "\u{c}"),
            (r"\v", "\u{b}"),
            (r"\0", "\0"),
            (r"\\", "\\"),
            (r"\'", "'"),
            ("\\\"", "\""),
            (r"\`", "`"),
            (r"\/", "/"),
            (r"\$", "$"),
            (r"\x41", "A"),
            (r"\u00e9", "é"),
            (r"\u{1F600}", "😀"),
            (r"\u{00000000041}", "A"),
            (r"\ud83d\ude00", "😀"),
            // As in JavaScript, whatever the form of the two halves.
            (r"\u{d83d}\ude00", "😀"),
            (r"\ud83d", "\u{fffd}"),
            (r"\ude00\ud83d", "\u{fffd}\u{fffd}"),
            (r"\ud83dx", "\u{fffd}x"),
            (r"\ud83d\n", "\u{fffd}\n"),
            (r"\01", "\u{0}1"),
        ] {
            for quote in ["\"", "'", "`"] {
                let text = format!("{quote}a{escape}b{quote}");
                let read = tokens(&text);
                let [
                    Lexeme {
                        kind: Lexical::Text(value) | Lexical::Characters { text: value, .. },
                        ..
                    },
                ] = &read[..]
                else {
                    panic!("{text}: {read:?}");
                };
                assert_eq!(*value, format!("a{expected}b"), "{text}");
            }
        }
        let bad = queries::UNKNOWN_ESCAPE.clone();
        for (escape, length) in [
            (r"\u{110000}", 10),
            (r"\u{99999999999999999999}", 24),
            (r"\q", 2),
            (r"\8", 2),
            (r"\é", 3),
            (r"\x4", 2),
            (r"\u12", 2),
            (r"\u{12", 2),
            (r"\u{}", 2),
            (r"\u{x}", 2),
            (r"\u+123", 2),
        ] {
            for (before, after) in [
                ("\"\\n", "\""),
                ("'\\n", "'"),
                ("`\\n", "`"),
                ("`${a}\\n", "${b}`"),
            ] {
                let text = format!("{before}{escape}{after}");
                let start = before.len();
                assert_eq!(
                    mistake(&text),
                    (bad.to_string(), start, start + length),
                    "{text}"
                );
            }
        }
    }

    #[test]
    fn what_cannot_be_read_has_its_place() {
        let line = queries::TEXT_ENDS_WITH_LINE.clone();
        for (text, message, place, last) in [
            ("a \"b' c ", queries::MISSING_QUOTE.clone(), "\"b' c ", None),
            ("a 'b\\' ", queries::MISSING_QUOTE.clone(), "'b\\' ", None),
            ("a \"b\\", queries::MISSING_QUOTE.clone(), "\"b\\", None),
            (
                "a `b${\"c\"} ",
                queries::MISSING_BACKQUOTE.clone(),
                "`b${\"c\"} ",
                None,
            ),
            // The outermost one, and whatever is wrong in it.
            (
                "`a${`b` + # + \"c} ",
                queries::MISSING_BACKQUOTE.clone(),
                "`a${`b` + # + \"c} ",
                None,
            ),
            ("a + /b[/] ", queries::MISSING_SLASH.clone(), "/b[/] ", None),
            (
                "a /* b / ",
                queries::MISSING_COMMENT_END.clone(),
                "/* b / ",
                None,
            ),
            ("/*/", queries::MISSING_COMMENT_END.clone(), "/*/", None),
            ("\"a\nb", line.clone(), "\"a", Some("word:b")),
            ("'a\r\nb", line.clone(), "'a", Some("word:b")),
            ("\"a\\\r\nb", line.clone(), "\"a\\", Some("word:b")),
            (
                "/(/ / b",
                filters::PATTERN_NOT_VALID.clone(),
                "/(/",
                Some("word:b"),
            ),
            (
                "1.x5 / b",
                queries::not_a_number("1.x5"),
                "1.x5",
                Some("word:b"),
            ),
            ("1é b", queries::not_a_number("1é"), "1é", Some("word:b")),
            (
                "1e999 b",
                queries::number_too_large("1e999"),
                "1e999",
                Some("word:b"),
            ),
            ("#b", queries::unexpected("#"), "#", Some("word:b")),
            ("\\b", queries::unexpected("\\"), "\\", Some("word:b")),
            (
                "\u{1}b",
                queries::unexpected("\u{1}"),
                "\u{1}",
                Some("word:b"),
            ),
            ("😀b", queries::unexpected("😀"), "😀", Some("word:b")),
        ] {
            let (found, start, end) = mistake(text);
            assert_eq!(
                (&*found, &text[start..end]),
                (message.as_str(), place),
                "{text}"
            );
            let tokens = tokens(text);
            let behind = tokens.last().map(|token| shown(text, token));
            let behind = behind.filter(|last| !last.starts_with("bad:"));
            assert_eq!(behind.as_deref(), last, "{text}");
        }
        // Those of conditions count too, in the order of the text.
        let of_both = format!("{}a.filter({}/b/)", "/a/, ".repeat(10), "/a/ or ".repeat(6));
        let (message, start, end) = mistake(&of_both);
        assert_eq!(message, queries::too_many_patterns(16).to_string());
        assert_eq!(&of_both[start..end], "/b/");
        let of_both = format!("a.filter({}/a/), /b/", "/a/ or ".repeat(15));
        let (_, start, _) = mistake(&of_both);
        assert_eq!(&of_both[start..], "/b/");
        let patterns = "/a/ ".repeat(QUERY_PATTERNS_MAX);
        let patterns = patterns.replace(' ', ",");
        assert!(Mistake::first(&tokens(&patterns)).is_none());
        let (message, start, end) = mistake(&format!("{patterns}/b/i"));
        assert_eq!(message, queries::too_many_patterns(16).to_string());
        assert_eq!((start, end), (patterns.len(), patterns.len() + 4));
    }

    #[test]
    fn a_pattern_has_a_limit() {
        assert_eq!(QUERY_PATTERN_MAX_BYTES, 8 * 1024);
        // Bytes: an `é` has two.
        let longest = format!("/{}/i", "é".repeat(4_096));
        assert!(Mistake::first(&tokens(&longest)).is_none());
        let too_large = queries::PATTERN_TOO_LARGE.to_string();
        for pattern in [
            format!("/{}a/i", "é".repeat(4_096)),
            // Not looked at, so nothing else that is wrong is told.
            format!("/{}(/g", "a".repeat(8_192)),
            format!("/{}/", "\\W1".repeat(80_000)),
        ] {
            let expected = (too_large.clone(), 2, 2 + pattern.len());
            assert_eq!(mistake(&format!("( {pattern}.test(r)")), expected);
            let expected = (too_large.clone(), 9, 9 + pattern.len());
            assert_eq!(mistake(&format!("$.filter({pattern})")), expected);
        }
    }

    /// Only the first mistake is told, and to compile a pattern takes long.
    #[test]
    fn no_pattern_is_compiled_behind_a_bad_one() {
        let text = "/a/, /(/, /b/, /(/g, `${/c/}`, /d/";
        assert_eq!(
            all(text, &tokens(text)),
            format!(
                "pattern:/a/ symbol:, bad:/(/|/(/|{} symbol:, left:/b/ symbol:, left:/(/g \
                 symbol:, characters:` symbol:${{ left:/c/ symbol:}} characters:` symbol:, \
                 left:/d/",
                filters::PATTERN_NOT_VALID.as_str()
            )
        );
        // Whether they stand in a condition or not.
        for text in ["/(/, a.filter(/a/ or /b/)", "a.filter(/(/ or /a/), /b/"] {
            let mut asked = Vec::new();
            tokens_with(text, &mut |source, flags| {
                asked.push(source.to_owned());
                Pattern::new(source, flags)
            });
            assert_eq!(asked, ["("], "{text}");
        }
        // Another mistake stops nothing: there the rest still gets its colours.
        assert_eq!(
            all("# /a/", &tokens("# /a/")),
            format!("bad:#|#|{} pattern:/a/", queries::unexpected("#"))
        );
    }

    #[test]
    fn the_text_before_the_cursor() {
        let all = |text: &str| all(text, &tokens_before(text));
        assert_eq!(
            all("`a${`b${r."),
            "characters:`a symbol:${ characters:`b symbol:${ word:r symbol:."
        );
        assert_eq!(
            all("`a${b}c"),
            "characters:`a symbol:${ word:b symbol:} characters:c"
        );
        assert_eq!(all("`a"), "characters:`a");
        assert_eq!(all("`"), "characters:`");
        // Not compiled: that this one is wrong is not seen.
        assert_eq!(all("/(/."), "left:/(/ symbol:.");
        for text in ["r[\"us", "'us", "/us", "// us", "/* us"] {
            let last = tokens_before(text).pop().expect("there is one");
            let is_open = matches!(&last.kind, Lexical::Bad(bad) if bad.is_open);
            assert_eq!(is_open, !text.starts_with("//"), "{text}");
        }
    }

    const PIECES: [&str; 37] = [
        "`", "`", "${", "}", "\"", "'", "\\", "\\u{", "\\ud83d", "/", "//", "/*", "*/", "\n",
        "\r\n", "\r", " ", "\u{a0}", "$", "$line", "a", "1", "0", ".5", "1e", "é", "😀", "٣", "#",
        "/a/", "[", "in", "\0", ".filter(", "?.some(", "(", ")",
    ];

    /// Pieces that meet in ways that a query does not have.
    fn odd_text() -> impl Strategy<Value = String> {
        let piece = prop_oneof![
            8 => prop::sample::select(SYMBOLS).prop_map(str::to_owned),
            8 => prop::sample::select(&PIECES[..]).prop_map(str::to_owned),
            1 => any::<char>().prop_map(String::from),
        ];
        prop::collection::vec(piece, 0..30).prop_map(|pieces| pieces.concat())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2_000))]

        #[test]
        fn no_text_is_lost(text in odd_text()) {
            for tokens in [tokens(&text), tokens_before(&text)] {
                let mut end = 0;
                for token in &tokens {
                    let is_empty = token.end == token.start;
                    prop_assert!(!is_empty || matches!(token.kind, Lexical::Condition(_)));
                    prop_assert!(token.start >= end);
                    prop_assert!(text[end..token.start].chars().all(is_space));
                    end = token.end;
                    if let Lexical::Bad(bad) = &token.kind {
                        let mistake = &bad.mistake;
                        prop_assert!(token.start <= mistake.start && mistake.end <= token.end);
                        prop_assert!(text.get(mistake.start..mistake.end).is_some());
                    }
                }
                prop_assert!(text[end..].chars().all(is_space));
            }
        }
    }
}
