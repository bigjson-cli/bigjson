//! The JSON parser. It is asked for the next token, and it can stop and go on
//! at any byte, so a text may be larger than memory.

use crate::kind::ValueKind;
use crate::scan::text::is_space;
use crate::scan::{JsonError, JsonFault};
use crate::span::Span;

/// A piece that is not the last one has at least this many bytes. The parser
/// leaves the start of an escape, a word or a character unread when its end is
/// not in the piece, and the longest of them, with the byte after it, is
/// shorter than this.
pub(crate) const PIECE_MIN_BYTES: usize = 16;

/// What the parser found next. All offsets count from the start of the text.
/// `depth` is the number of open brackets around the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// The first byte of a value.
    Start {
        at: u64,
        kind: ValueKind,
        depth: u64,
    },
    /// The byte after the last one of a value. Every start gets its end, or a
    /// fault comes before.
    End { at: u64, depth: u64 },
    /// The name of a member, with its quotes. `depth` is that of its value.
    Key { span: Span, depth: u64 },
    /// The piece is used up. The next one starts at [`Machine::at`], or before.
    More,
    /// The text is one valid value and ends here.
    Done,
    /// The text is broken. Nothing may be asked after this.
    Fault(JsonError),
}

/// What may come next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// A value.
    Value,
    /// A value or `]`.
    FirstItem,
    /// A name or `}`.
    FirstName,
    /// A name.
    Name,
    /// `:`.
    Colon,
    /// What follows a value: a comma, a closing bracket, or the end.
    After,
    /// The rest of a string.
    Text { name: bool },
    /// The rest of a number.
    Number(Part),
    /// `true`, `false` or `null`, from its first letter on.
    Word(&'static [u8]),
}

/// The part of a number that was read last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Minus,
    Zero,
    Whole,
    Point,
    Fraction,
    E,
    Sign,
    Exponent,
}

impl Part {
    fn next(self, byte: u8) -> Option<Self> {
        match (self, byte) {
            (Self::Minus, b'0') => Some(Self::Zero),
            (Self::Minus | Self::Whole, b'0'..=b'9') => Some(Self::Whole),
            (Self::Zero | Self::Whole, b'.') => Some(Self::Point),
            (Self::Point | Self::Fraction, b'0'..=b'9') => Some(Self::Fraction),
            (Self::Zero | Self::Whole | Self::Fraction, b'e' | b'E') => Some(Self::E),
            (Self::E, b'+' | b'-') => Some(Self::Sign),
            (Self::E | Self::Sign | Self::Exponent, b'0'..=b'9') => Some(Self::Exponent),
            _ => None,
        }
    }

    /// Whether a number may end here.
    fn is_whole(self) -> bool {
        matches!(
            self,
            Self::Zero | Self::Whole | Self::Fraction | Self::Exponent
        )
    }
}

/// The parser between two tokens.
#[derive(Clone, Debug)]
pub(crate) struct Machine {
    at: u64,
    state: State,
    levels: Levels,
    /// First byte of the string that is being read.
    text_start: u64,
    /// Whether the name that was read last has an escape.
    escaped: bool,
    /// Whether bytes in a string that are not UTF-8 are a fault.
    strict: bool,
    bad_text: Option<u64>,
}

impl Machine {
    /// For a text of one value that starts at `at`. Bytes that are not UTF-8
    /// are a fault everywhere.
    pub(crate) fn strict(at: u64) -> Self {
        Self {
            strict: true,
            ..Self::lenient(at)
        }
    }

    /// The same, but bytes in a string that are not UTF-8 are only noted: see
    /// [`bad_text`](Self::bad_text).
    pub(crate) fn lenient(at: u64) -> Self {
        Self {
            at,
            state: State::Value,
            levels: Levels::default(),
            text_start: at,
            escaped: false,
            strict: false,
            bad_text: None,
        }
    }

    /// The same between two members of an object or two items of an array: the
    /// next one starts at `at` or after white space.
    pub(crate) fn before_child(object: bool, at: u64) -> Self {
        let mut machine = Self::lenient(at);
        machine.levels.push(object);
        machine.state = if object { State::Name } else { State::Value };
        machine
    }

    /// The same directly behind a member or an item that ends at `at`.
    pub(crate) fn after_child(object: bool, at: u64) -> Self {
        let mut machine = Self::before_child(object, at);
        machine.state = State::After;
        machine
    }

    /// Leaves out the rest of the value whose [`Step::Start`] was the last
    /// answer. It ends at `end`. No [`Step::End`] is given for it.
    pub(crate) fn skip_value(&mut self, end: u64) {
        if matches!(self.state, State::FirstItem | State::FirstName) {
            self.levels.pop();
        }
        self.state = State::After;
        self.at = end;
    }

    /// Where the next piece has to start.
    pub(crate) fn at(&self) -> u64 {
        self.at
    }

    /// The first bytes in a string that are not UTF-8.
    pub(crate) fn bad_text(&self) -> Option<u64> {
        self.bad_text
    }

    /// Whether the name of the last [`Step::Key`] is written as it reads: it has
    /// no escape. For a [`strict`](Self::strict) parser, which only gives names
    /// that are UTF-8.
    #[inline]
    pub(crate) fn name_is_plain(&self) -> bool {
        !self.escaped
    }

    /// The next token. `piece` holds the bytes from offset `base` on, and `last`
    /// says that the text ends with it.
    #[inline]
    pub(crate) fn next(&mut self, piece: &[u8], base: u64, last: bool) -> Step {
        let from = usize::try_from(self.at - base).expect("the piece is in memory");
        let input = Input { piece, base, last };
        match self.state {
            State::Text { name } => self.text(input, from, name),
            State::Number(part) => self.number(input, from, part),
            State::Word(word) => self.word(input, from, word),
            _ => self.structure(input, from),
        }
    }

    /// Leaves out the value of the member whose [`Step::Key`] was the last answer,
    /// when that can be done at once: a text without an escape and only of ASCII,
    /// a number or a word, whole in the piece and correct. Says whether it did.
    /// If not, nothing has changed, and [`next`](Self::next) tells what is there.
    ///
    /// Most members of a record are not asked for, and most of them are such
    /// values.
    #[inline]
    pub(crate) fn skip_plain_value(&mut self, piece: &[u8], base: u64) -> bool {
        let from = usize::try_from(self.at - base).expect("the piece is in memory");
        let Some([b':', rest @ ..]) = piece.get(from..) else {
            return false;
        };
        let (space, rest) = match rest {
            [b' ', rest @ ..] => (1, rest),
            _ => (0, rest),
        };
        let length = match rest {
            [b'"', text @ ..] => match plain_run(text) {
                (length, true) if text.get(length) == Some(&b'"') => length + 2,
                _ => return false,
            },
            [first, ..] => {
                let length = match first {
                    b't' if rest.starts_with(b"true") => 4,
                    b'f' if rest.starts_with(b"false") => 5,
                    b'n' if rest.starts_with(b"null") => 4,
                    _ => match number_length(rest) {
                        Some(length) => length,
                        None => return false,
                    },
                };
                match rest.get(length) {
                    Some(&byte) if !belongs_to_word(byte) => length,
                    _ => return false,
                }
            }
            [] => return false,
        };
        self.at += (1 + space + length) as u64;
        self.state = State::After;
        true
    }

    /// Whether the last token was the start of a list or an object, at this depth or
    /// further in.
    #[inline]
    pub(crate) fn starts_container(&self, depth: u64) -> bool {
        matches!(self.state, State::FirstItem | State::FirstName) && self.levels.count > depth
    }

    /// Leaves out the rest of the container for which
    /// [`starts_container`](Self::starts_container) holds, when all of it is in the
    /// piece and correct, and gives its [`Step::End`]. If not, nothing has changed, and
    /// [`next`](Self::next) tells what is there, token by token.
    ///
    /// It takes nothing that is wrong or that goes on behind the piece, so faults and
    /// the borders of pieces are left to [`next`](Self::next).
    pub(crate) fn skip_container(&mut self, piece: &[u8], base: u64) -> Option<Step> {
        let from = usize::try_from(self.at - base).expect("the piece is in memory");
        let end = container_end(piece, from, self.levels.in_object())?;
        self.at = base + end as u64;
        self.levels.pop();
        Some(self.ended())
    }

    /// Everything outside strings, numbers and words.
    #[inline]
    fn structure(&mut self, input: Input<'_>, mut at: usize) -> Step {
        loop {
            let Some(&byte) = input.piece.get(at) else {
                return self.piece_ends(input);
            };
            if is_space(byte) {
                at += 1;
                continue;
            }
            self.at = input.base + at as u64;
            match (self.state, byte) {
                (State::Value | State::FirstItem, _) if starts_value(byte) => {
                    return self.start(byte);
                }
                (State::FirstItem, b']') | (State::FirstName, b'}') => return self.close(),
                (State::FirstName | State::Name, b'"') => {
                    self.text_start = self.at;
                    self.escaped = false;
                    self.at += 1;
                    self.state = State::Text { name: true };
                    return self.text(input, at + 1, true);
                }
                (State::Colon, b':') => self.state = State::Value,
                (State::After, _) if self.levels.count == 0 => {
                    return self.unfit(input, at, JsonFault::Trailing);
                }
                (State::After, b',') => {
                    self.state = if self.levels.in_object() {
                        State::Name
                    } else {
                        State::Value
                    };
                }
                (State::After, b'}') if self.levels.in_object() => return self.close(),
                (State::After, b']') if !self.levels.in_object() => return self.close(),
                _ => return self.unfit(input, at, JsonFault::Unexpected),
            }
            at += 1;
        }
    }

    /// Begins the value that starts with `byte`.
    #[inline]
    fn start(&mut self, byte: u8) -> Step {
        let at = self.at;
        let depth = self.levels.count;
        let (kind, state) = match byte {
            b'"' => (ValueKind::String, State::Text { name: false }),
            b'[' => (ValueKind::Array, State::FirstItem),
            b'{' => (ValueKind::Object, State::FirstName),
            b't' => (ValueKind::Boolean, State::Word(b"true")),
            b'f' => (ValueKind::Boolean, State::Word(b"false")),
            b'n' => (ValueKind::Null, State::Word(b"null")),
            b'-' => (ValueKind::Number, State::Number(Part::Minus)),
            b'0' => (ValueKind::Number, State::Number(Part::Zero)),
            _ => (ValueKind::Number, State::Number(Part::Whole)),
        };
        self.state = state;
        match kind {
            ValueKind::Array | ValueKind::Object => self.levels.push(kind == ValueKind::Object),
            ValueKind::String => self.text_start = at,
            _ => {}
        }
        if !matches!(state, State::Word(_)) {
            self.at += 1;
        }
        Step::Start { at, kind, depth }
    }

    /// The closing bracket at [`Self::at`].
    #[inline]
    fn close(&mut self) -> Step {
        self.levels.pop();
        self.at += 1;
        self.ended()
    }

    /// A value ends at [`Self::at`].
    #[inline]
    fn ended(&mut self) -> Step {
        self.state = State::After;
        Step::End {
            at: self.at,
            depth: self.levels.count,
        }
    }

    // Measured: short records are read a little faster with it.
    #[inline(always)]
    fn text(&mut self, input: Input<'_>, mut at: usize, name: bool) -> Step {
        let piece = input.piece;
        loop {
            let (length, ascii) = plain_run(&piece[at..]);
            let end = at + length;
            while !ascii && at < end {
                let Err(error) = std::str::from_utf8(&piece[at..end]) else {
                    break;
                };
                let bad = at + error.valid_up_to();
                if error.error_len().is_none() && end == piece.len() {
                    // The start of a character, whose rest may follow.
                    self.at = input.base + bad as u64;
                    return self.piece_ends(input);
                }
                let offset = input.base + bad as u64;
                if self.strict {
                    return broken(JsonFault::NotUtf8, offset);
                }
                self.bad_text.get_or_insert(offset);
                at = error.error_len().map_or(end, |length| bad + length);
            }
            self.at = input.base + end as u64;
            match piece.get(end) {
                None => return self.piece_ends(input),
                Some(b'"') => {
                    self.at += 1;
                    if !name {
                        return self.ended();
                    }
                    self.state = State::Colon;
                    return Step::Key {
                        span: Span::new(self.text_start, self.at),
                        depth: self.levels.count,
                    };
                }
                Some(b'\\') => match escape_length(&piece[end..]) {
                    Escape::Whole(length) => {
                        self.escaped = true;
                        at = end + length;
                    }
                    Escape::Broken => return broken(JsonFault::Escape, self.at),
                    Escape::Cut => return self.piece_ends(input),
                },
                Some(_) => return broken(JsonFault::Control, self.at),
            }
        }
    }

    #[inline]
    fn number(&mut self, input: Input<'_>, mut at: usize, mut part: Part) -> Step {
        while let Some(next) = input.piece.get(at).and_then(|&byte| part.next(byte)) {
            part = next;
            at += 1;
        }
        self.at = input.base + at as u64;
        self.state = State::Number(part);
        match input.piece.get(at) {
            None if input.last && part.is_whole() => self.ended(),
            None => self.piece_ends(input),
            Some(&byte) if part.is_whole() && !belongs_to_word(byte) => self.ended(),
            Some(_) => self.unfit(input, at, JsonFault::Unexpected),
        }
    }

    #[inline]
    fn word(&mut self, input: Input<'_>, at: usize, word: &[u8]) -> Step {
        let rest = &input.piece[at..];
        let same = word.iter().zip(rest).take_while(|(a, b)| a == b).count();
        let next = rest.get(same);
        if same == word.len() && next.is_none_or(|&byte| !belongs_to_word(byte)) {
            if next.is_none() && !input.last {
                return Step::More;
            }
            self.at += same as u64;
            return self.ended();
        }
        if next.is_none() {
            return self.piece_ends(input);
        }
        self.unfit(input, at + same, JsonFault::Unexpected)
    }

    /// The piece has no byte that could be read now.
    fn piece_ends(&mut self, input: Input<'_>) -> Step {
        let end = input.base + input.piece.len() as u64;
        if !input.last {
            if !matches!(self.state, State::Text { .. } | State::Word(_)) {
                self.at = end;
            }
            return Step::More;
        }
        match self.state {
            State::After if self.levels.count == 0 => Step::Done,
            State::Value if self.levels.count == 0 => broken(JsonFault::Empty, end),
            _ => broken(JsonFault::Incomplete, end),
        }
    }

    /// The byte at `at` cannot stand there. That is `fault`, unless the bytes
    /// there are not UTF-8.
    fn unfit(&mut self, input: Input<'_>, at: usize, fault: JsonFault) -> Step {
        let rest = &input.piece[at..];
        let offset = input.base + at as u64;
        let fault = match std::str::from_utf8(&rest[..rest.len().min(4)]) {
            Err(error) if error.valid_up_to() == 0 => {
                if error.error_len().is_none() && !input.last {
                    return Step::More;
                }
                JsonFault::NotUtf8
            }
            _ => fault,
        };
        broken(fault, offset)
    }
}

#[derive(Clone, Copy)]
struct Input<'a> {
    piece: &'a [u8],
    base: u64,
    last: bool,
}

fn broken(fault: JsonFault, offset: u64) -> Step {
    Step::Fault(JsonError { fault, offset })
}

fn starts_value(byte: u8) -> bool {
    matches!(
        byte,
        b'"' | b'[' | b'{' | b't' | b'f' | b'n' | b'-' | b'0'..=b'9'
    )
}

/// The containers in one that [`container_end`] goes into, with itself.
const LEFT_OUT_LEVELS: u32 = u64::BITS;

/// The place behind a list or an object of which the text from `at` on is what
/// follows the opening bracket. `None` when it does not end in `text`, when
/// something in it is wrong, and when it has more than [`LEFT_OUT_LEVELS`].
fn container_end(text: &[u8], mut at: usize, mut object: bool) -> Option<usize> {
    // The kinds of the open containers around the innermost one, as in `Levels`.
    let (mut around, mut levels) = (0u64, 1);
    // An empty container has neither a name nor a value.
    let mut first = true;
    loop {
        at = behind_space(text, at)?;
        if !(first && text[at] == closing(object)) {
            if object {
                if text[at] != b'"' {
                    return None;
                }
                at = behind_space(text, text_end(text, at + 1)?)?;
                if text[at] != b':' {
                    return None;
                }
                at = behind_space(text, at + 1)?;
            }
            // What stands behind a value is looked at below, so `01` and `truex`
            // are refused there.
            at = match text[at] {
                b'"' => text_end(text, at + 1)?,
                bracket @ (b'[' | b'{') => {
                    if levels == LEFT_OUT_LEVELS {
                        return None;
                    }
                    levels += 1;
                    around = around << 1 | u64::from(object);
                    object = bracket == b'{';
                    first = true;
                    at += 1;
                    continue;
                }
                b't' if text[at..].starts_with(b"true") => at + 4,
                b'f' if text[at..].starts_with(b"false") => at + 5,
                b'n' if text[at..].starts_with(b"null") => at + 4,
                _ => at + number_length(&text[at..])?,
            };
            at = behind_space(text, at)?;
        }
        while text[at] != b',' {
            if text[at] != closing(object) {
                return None;
            }
            at += 1;
            levels -= 1;
            if levels == 0 {
                return Some(at);
            }
            object = around & 1 == 1;
            around >>= 1;
            at = behind_space(text, at)?;
        }
        at += 1;
        first = false;
    }
}

fn closing(object: bool) -> u8 {
    if object { b'}' } else { b']' }
}

/// The next place from `at` on that is no white space.
#[inline]
fn behind_space(text: &[u8], mut at: usize) -> Option<usize> {
    while is_space(*text.get(at)?) {
        at += 1;
    }
    Some(at)
}

/// The place behind the closing quote of the string whose text goes on at `at`.
/// `None` when it does not end in `text` or something in it is wrong.
// Measured: without it long texts with escapes are read 8 in 100 slower.
#[inline(always)]
fn text_end(text: &[u8], mut at: usize) -> Option<usize> {
    loop {
        let (length, ascii) = plain_run(&text[at..]);
        let end = at + length;
        if !ascii {
            std::str::from_utf8(&text[at..end]).ok()?;
        }
        match text.get(end)? {
            b'"' => return Some(end + 1),
            b'\\' => match escape_length(&text[end..]) {
                Escape::Whole(length) => at = end + length,
                Escape::Broken | Escape::Cut => return None,
            },
            _ => return None,
        }
    }
}

/// The length of the number at the start.
// It has two callers. Without this the compiler takes it out of `skip_plain_value`,
// which conditions are tested with.
#[inline(always)]
fn number_length(text: &[u8]) -> Option<usize> {
    let mut part = match text.first()? {
        b'-' => Part::Minus,
        b'0' => Part::Zero,
        b'1'..=b'9' => Part::Whole,
        _ => return None,
    };
    let mut length = 1;
    while let Some(next) = text.get(length).and_then(|&byte| part.next(byte)) {
        part = next;
        length += 1;
    }
    part.is_whole().then_some(length)
}

/// Whether a byte straight after a number or a word reads as a part of it, so
/// that `01` and `truex` are wrong words, and not a value with text after it.
fn belongs_to_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'+' | b'-' | b'_')
}

enum Escape {
    /// A correct escape of this length.
    Whole(usize),
    Broken,
    /// The text ends inside it.
    Cut,
}

/// Looks at the escape at the start of `text`, which starts with a backslash.
fn escape_length(text: &[u8]) -> Escape {
    match text.get(1) {
        None => Escape::Cut,
        Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => Escape::Whole(2),
        Some(b'u') => {
            let digits = &text[2..text.len().min(6)];
            if !digits.iter().all(u8::is_ascii_hexdigit) {
                Escape::Broken
            } else if digits.len() < 4 {
                Escape::Cut
            } else {
                Escape::Whole(6)
            }
        }
        Some(_) => Escape::Broken,
    }
}

/// How many bytes from the start on are no quote, no backslash and no control
/// character, and whether they are all ASCII. Looks at 8 bytes at a time.
#[inline]
fn plain_run(bytes: &[u8]) -> (usize, bool) {
    const ONES: u64 = u64::from_ne_bytes([0x01; 8]);
    const HIGHS: u64 = u64::from_ne_bytes([0x80; 8]);
    // Each finds the high bit of a byte that fits. Bytes behind the first one
    // that fits can be wrong, so only the first is used.
    let zero = |word: u64| word.wrapping_sub(ONES) & !word & HIGHS;
    let equal = |word: u64, byte: u8| zero(word ^ (ONES * u64::from(byte)));
    let control = |word: u64| word.wrapping_sub(ONES * 0x20) & !word & HIGHS;

    let mut length = 0;
    let mut high = 0;
    let mut chunks = bytes.chunks_exact(8);
    for chunk in &mut chunks {
        let word = u64::from_le_bytes(chunk.try_into().expect("a chunk has 8 bytes"));
        let special = equal(word, b'"') | equal(word, b'\\') | control(word);
        if special != 0 {
            let bits = special.trailing_zeros();
            // The bytes before the first special one.
            high |= word & HIGHS & ((1 << (bits - 7)) - 1);
            return (length + (bits / 8) as usize, high == 0);
        }
        high |= word & HIGHS;
        length += 8;
    }
    let mut ascii = high == 0;
    for &byte in chunks.remainder() {
        if matches!(byte, b'"' | b'\\' | 0..=0x1f) {
            break;
        }
        ascii &= byte.is_ascii();
        length += 1;
    }
    (length, ascii)
}

/// The open brackets, one bit for each: whether it is an object.
#[derive(Clone, Debug, Default)]
struct Levels {
    count: u64,
    /// The innermost ones, the last in the lowest bit.
    last: u64,
    /// The others, 64 in each.
    full: Vec<u64>,
}

impl Levels {
    fn push(&mut self, object: bool) {
        if self.count > 0 && self.count.is_multiple_of(64) {
            self.full.push(self.last);
        }
        self.last = self.last << 1 | u64::from(object);
        self.count += 1;
    }

    fn pop(&mut self) {
        self.count -= 1;
        self.last >>= 1;
        if self.count > 0 && self.count.is_multiple_of(64) {
            self.last = self.full.pop().unwrap_or(0);
        }
    }

    fn in_object(&self) -> bool {
        self.last & 1 == 1
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// All tokens of a text that is given in pieces of these sizes.
    fn tokens(text: &[u8], mut machine: Machine, sizes: &[usize]) -> (Vec<Step>, Option<u64>) {
        let mut found = Vec::new();
        let mut sizes = sizes.iter().cycle();
        loop {
            let base = usize::try_from(machine.at()).expect("it fits");
            let end = text
                .len()
                .min(base + sizes.next().expect("there is a size"));
            loop {
                let step = machine.next(&text[base..end], base as u64, end == text.len());
                match step {
                    Step::More => break,
                    Step::Done | Step::Fault(_) => {
                        found.push(step);
                        return (found, machine.bad_text());
                    }
                    _ => found.push(step),
                }
            }
            assert!(machine.at() > base as u64, "a piece moves the parser on");
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 2_000, ..ProptestConfig::default() })]

        #[test]
        fn pieces_change_nothing(
            parts in prop::collection::vec(prop::sample::select(vec![
                &b"["[..], b"]", b"{", b"}", b",", b":", b"\"name\"", b"\"a\\u00e9\\n\"",
                "\"é漢😀 and more text\"".as_bytes(), b"-12.5e+10", b"0", b"true", b"false",
                b"null", b" ", b"\n", b"\"", b"\xff", b"\xc3", b"\\", b"[1,2]", b"{\"a\":[]}",
            ]), 0..30),
            sizes in prop::collection::vec(PIECE_MIN_BYTES..40, 1..6),
        ) {
            let inside = parts.concat();
            let list = [b"[", &inside[..], b"]"].concat();
            for text in [&inside, &list] {
                for machine in [Machine::strict(0), Machine::lenient(0)] {
                    prop_assert_eq!(
                        tokens(text, machine.clone(), &sizes),
                        tokens(text, machine, &[text.len().max(1)])
                    );
                }
            }
        }

        #[test]
        fn a_run_ends_at_the_first_special_byte(bytes in prop::collection::vec(
            prop_oneof![8 => 0x20u8..=0x7f, 1 => any::<u8>()], 0..40,
        )) {
            let length = bytes
                .iter()
                .position(|byte| matches!(byte, b'"' | b'\\' | 0..=0x1f))
                .unwrap_or(bytes.len());
            prop_assert_eq!(plain_run(&bytes), (length, bytes[..length].is_ascii()));
        }
    }

    /// All tokens but those of the values that can be left out.
    fn rest_of(text: &[u8], skip: bool) -> Vec<Step> {
        let mut machine = Machine::strict(0);
        let mut steps = Vec::new();
        let mut skipped = false;
        loop {
            let step = machine.next(text, 0, true);
            if let Step::Key { .. } = step {
                let mut copy = machine.clone();
                skipped = copy.skip_plain_value(text, 0);
                if skipped && skip {
                    machine = copy;
                    skipped = false;
                }
                steps.push(step);
            } else if skipped {
                // Its end gives nothing new either.
                skipped = matches!(step, Step::Start { .. });
                assert!(skipped || matches!(step, Step::End { .. }), "{step:?}");
            } else {
                steps.push(step);
            }
            if matches!(step, Step::Done | Step::Fault(_)) {
                return steps;
            }
        }
    }

    #[test]
    fn a_value_that_is_left_out_is_whole_and_correct() {
        let values = [
            "1",
            "-0.5e+7",
            "01",
            "-",
            "1.",
            "1e",
            "1.5x",
            "true",
            "truex",
            "tru",
            "null",
            "false",
            "nul",
            "\"a\"",
            "\"a",
            "\"\\n\"",
            "\"\\q\"",
            "\"é\"",
            "\"\n\"",
            "[1,{\"b\":2}]",
            "{}",
            "",
            "\"\"",
            "+1",
            "é",
            "\"a\"b",
        ];
        let mut left_out = 0;
        for value in values {
            for space in ["", " ", "  ", "\n"] {
                for end in ["}", ",\"c\":3}", " }", "]", "", ",}"] {
                    let text = format!("{{\"a\":{space}{value}{end}");
                    let all = rest_of(text.as_bytes(), false);
                    assert_eq!(rest_of(text.as_bytes(), true), all, "{text}");
                    let mut machine = Machine::strict(0);
                    machine.next(text.as_bytes(), 0, true);
                    machine.next(text.as_bytes(), 0, true);
                    left_out += usize::from(machine.skip_plain_value(text.as_bytes(), 0));
                }
            }
        }
        // At least 8 of the values, with no space or one, before 5 of the ends.
        assert!(left_out >= 8 * 2 * 5, "{left_out}");
    }

    /// A correct text with a list or an object around everything.
    fn nested() -> impl Strategy<Value = String> {
        let space = || prop::sample::select(vec!["", "", "", " ", "\n\t", "  \r\n"]);
        let text = || {
            prop::sample::select(vec![
                "\"\"",
                "\"a\"",
                "\"a name of 20 bytes\"",
                "\"\\u00e9\\\\\\n\"",
                "\"é漢😀 and more text\"",
                "\"\\\"]}\"",
            ])
        };
        let plain = prop::sample::select(vec![
            "0",
            "-0",
            "7",
            "-12.5e+10",
            "1E5",
            "0.25",
            "123456789012",
            "true",
            "false",
            "null",
        ]);
        let value = prop_oneof![plain, text()].prop_map(str::to_owned);
        let within = move |value: BoxedStrategy<String>| {
            let item = (space(), value, space()).prop_map(|(a, value, b)| format!("{a}{value}{b}"));
            let member = (space(), text(), space(), item.clone())
                .prop_map(|(a, name, b, item)| format!("{a}{name}{b}:{item}"));
            prop_oneof![
                space().prop_map(|space| format!("[{space}]")),
                space().prop_map(|space| format!("{{{space}}}")),
                prop::collection::vec(item, 1..5)
                    .prop_map(|items| format!("[{}]", items.join(","))),
                prop::collection::vec(member, 1..5)
                    .prop_map(|members| format!("{{{}}}", members.join(","))),
            ]
        };
        let inner = value.prop_recursive(5, 60, 4, move |inner| within(inner.boxed()));
        within(inner.boxed())
    }

    /// Reads the container whose start was just given token by token, as far as the
    /// piece goes: its end, if it is there and nothing on the way is wrong.
    fn end_by_tokens(machine: &mut Machine, piece: &[u8], base: u64) -> Option<Step> {
        let around = machine.levels.count - 1;
        let bad_text = machine.bad_text();
        loop {
            match machine.next(piece, base, false) {
                Step::More | Step::Done | Step::Fault(_) => return None,
                step @ Step::End { depth, .. } if depth == around => {
                    return (machine.bad_text() == bad_text).then_some(step);
                }
                _ => {}
            }
        }
    }

    /// What decides how a parser goes on.
    fn place(machine: &Machine) -> String {
        format!("{} {:?} {:?}", machine.at, machine.state, machine.levels)
    }

    /// Compares [`Machine::skip_container`] with the tokens, for each container in a
    /// text. Says how many can be left out.
    fn leave_out_each(text: &[u8], mut machine: Machine, sizes: &[usize]) -> usize {
        let mut left_out = 0;
        for size in sizes.iter().cycle() {
            let base = machine.at();
            let from = usize::try_from(base).expect("it fits");
            let end = text.len().min(from + size);
            let piece = &text[from..end];
            loop {
                // Also at the start of a piece, behind white space.
                if machine.starts_container(0) {
                    let (mut quick, mut slow) = (machine.clone(), machine.clone());
                    let found = quick.skip_container(piece, base);
                    assert_eq!(found, end_by_tokens(&mut slow, piece, base));
                    if found.is_some() {
                        assert_eq!(place(&quick), place(&slow));
                        left_out += 1;
                    } else {
                        assert_eq!(format!("{quick:?}"), format!("{machine:?}"));
                    }
                }
                let step = machine.next(piece, base, end == text.len());
                match step {
                    Step::More => break,
                    Step::Done | Step::Fault(_) => return left_out,
                    Step::Start { kind, .. } => assert_eq!(
                        machine.starts_container(0),
                        matches!(kind, ValueKind::Array | ValueKind::Object)
                    ),
                    _ => assert!(!machine.starts_container(0)),
                }
            }
        }
        unreachable!("there is a size")
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 2_000, ..ProptestConfig::default() })]

        #[test]
        fn a_container_is_left_out_only_when_it_is_whole_and_correct(
            text in nested(),
            change in prop::option::of((any::<prop::sample::Index>(), prop::sample::select(vec![
                &b""[..], b" ", b",", b":", b"]", b"}", b"[", b"{", b"\"", b"\\", b"0", b"-", b".",
                b"e", b"x", b"\n", b"\xff", b"\xc3", b"\x01", b"true", b"{}",
            ]), any::<bool>())),
            sizes in prop::collection::vec(PIECE_MIN_BYTES..60, 1..6),
        ) {
            let mut text = text.into_bytes();
            let correct = change.is_none();
            if let Some((at, bytes, instead)) = change {
                let at = at.index(text.len());
                text.splice(at..at + usize::from(instead), bytes.iter().copied());
            }
            for machine in [Machine::strict(0), Machine::lenient(0)] {
                leave_out_each(&text, machine.clone(), &sizes);
                let whole = leave_out_each(&text, machine, &[text.len().max(1)]);
                prop_assert!(!correct || whole > 0, "all of it can be left out");
            }
        }
    }

    #[test]
    fn what_a_container_may_hold() {
        let right = [
            "",
            " ",
            "1",
            "1 ",
            "-0.5e+7",
            "true",
            "false",
            "null",
            "\"\"",
            "\"é\"",
            "\"\\n\"",
            "\"\\u00e9 and more\"",
            "[]",
            "{}",
            "[ ]",
            "{ }",
            "[1,{\"b\":2}]",
            "[[],[{}]]",
            "1,2",
            " 1 , 2 ",
            "[1] , {\"a\" : [ ] }",
        ];
        let wrong = [
            ",",
            "1,",
            ",1",
            "1 2",
            "01",
            "-",
            "1.",
            "1e",
            "1.5x",
            "+1",
            "truex",
            "trux",
            "falsy",
            "nulx",
            "tru",
            "nul",
            "\"a",
            "\"\\q\"",
            "\"\\u00g9\"",
            "\"\n\"",
            "\"a\"b",
            "]",
            "}",
            "[",
            "{",
            "[}",
            "{]",
            "[1,]",
            "{1}",
            "{\"a\"}",
            "{\"a\":}",
            "{\"a\" 1}",
            "{\"a\":1,}",
            "{,}",
            "{\"a\":1 \"b\":2}",
            "{\"a\"::1}",
            "é",
            "[1}",
        ];
        for (values, expected) in [(&right[..], true), (&wrong[..], false)] {
            for value in values {
                let member = format!("{{\"a\":[{value}]}}");
                for text in [format!("[{value}]"), member] {
                    let mut machine = Machine::strict(0);
                    machine.next(text.as_bytes(), 0, true);
                    let end = machine.skip_container(text.as_bytes(), 0);
                    let whole = Step::End {
                        at: text.len() as u64,
                        depth: 0,
                    };
                    // `[]]` and `{"a":[]]}`: the list is right and the rest is not.
                    if *value == "]" && text == "[]]" {
                        assert_eq!(end, Some(Step::End { at: 2, depth: 0 }), "{text}");
                        continue;
                    }
                    assert_eq!(end, expected.then_some(whole), "{text}");
                    // Whatever is missing at the end, it is not whole.
                    for cut in 1..text.len() {
                        let mut machine = Machine::strict(0);
                        machine.next(&text.as_bytes()[..cut], 0, true);
                        let end = machine.skip_container(&text.as_bytes()[..cut], 0);
                        assert!(end.is_none() || !expected, "{text} up to {cut}");
                    }
                }
            }
        }
    }

    #[test]
    fn more_than_64_levels_are_not_left_out() {
        for object in [false, true] {
            let (open, close) = if object { ("{\"a\":", "}") } else { ("[", "]") };
            for levels in [63, 64, 65, 200] {
                let text = [open.repeat(levels), "1".to_owned(), close.repeat(levels)].concat();
                let mut machine = Machine::strict(0);
                machine.next(text.as_bytes(), 0, true);
                let end = Step::End {
                    at: text.len() as u64,
                    depth: 0,
                };
                assert_eq!(
                    machine.skip_container(text.as_bytes(), 0),
                    (levels <= 64).then_some(end),
                    "{levels} levels"
                );
            }
        }
        // Kinds that change from level to level, up to the border.
        let mut text = String::from("1");
        for level in 0..64 {
            text = if level % 3 == 0 || level % 7 == 0 {
                format!("{{\"a\":{text},\"b\":0}}")
            } else {
                format!("[{text},0]")
            };
        }
        assert!(leave_out_each(text.as_bytes(), Machine::strict(0), &[text.len()]) == 64);
    }

    #[test]
    fn many_levels_keep_their_kinds() {
        let mut levels = Levels::default();
        let object = |level: u64| level.is_multiple_of(3) || level.is_multiple_of(7);
        for level in 0..200 {
            levels.push(object(level));
        }
        for level in (0..200).rev() {
            assert_eq!(levels.in_object(), object(level), "level {level}");
            levels.pop();
        }
        assert_eq!(levels.count, 0);
    }
}
