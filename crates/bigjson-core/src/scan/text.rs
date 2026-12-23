//! Strings and one-line texts.

use std::borrow::Cow;

use crate::limits::ONE_LINE_MAX_BYTES;
use crate::scan::{OneLine, Spacing};

/// The text between the quotes of a JSON string.
fn inside(literal: &[u8]) -> &[u8] {
    literal
        .strip_prefix(b"\"")
        .map_or(literal, |text| text.strip_suffix(b"\"").unwrap_or(text))
}

pub(super) fn decode_string(literal: &[u8]) -> Cow<'_, str> {
    decode(inside(literal))
}

/// Decodes the text of a string without its quotes. It may break off anywhere;
/// an escape that is not whole is left out.
fn decode(text: &[u8]) -> Cow<'_, str> {
    let Some(first) = memchr::memchr(b'\\', text) else {
        return String::from_utf8_lossy(text);
    };
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    let mut next = Some(first);
    while let Some(at) = next {
        decoded.push_str(&String::from_utf8_lossy(&rest[..at]));
        let (character, length) = escape(&rest[at..]);
        decoded.extend(character);
        rest = &rest[(at + length).min(rest.len())..];
        next = memchr::memchr(b'\\', rest);
    }
    decoded.push_str(&String::from_utf8_lossy(rest));
    Cow::Owned(decoded)
}

/// The character of the escape at the start of `text`, and its length.
fn escape(text: &[u8]) -> (Option<char>, usize) {
    let character = match text.get(1) {
        Some(b'b') => '\u{8}',
        Some(b'f') => '\u{c}',
        Some(b'n') => '\n',
        Some(b'r') => '\r',
        Some(b't') => '\t',
        Some(b'u') => return unicode_escape(text),
        Some(&other) => char::from(other),
        None => return (None, 1),
    };
    (Some(character), 2)
}

fn unicode_escape(text: &[u8]) -> (Option<char>, usize) {
    let Some(first) = code_unit(text) else {
        return (None, 6);
    };
    if let 0xd800..0xdc00 = first
        && let Some(second @ 0xdc00..0xe000) = text.get(6..).and_then(code_unit)
    {
        let code = 0x1_0000 + ((first - 0xd800) << 10) + (second - 0xdc00);
        return (char::from_u32(code), 12);
    }
    (
        Some(char::from_u32(first).unwrap_or(char::REPLACEMENT_CHARACTER)),
        6,
    )
}

/// The number in `\uXXXX`.
fn code_unit(text: &[u8]) -> Option<u32> {
    let digits = text.strip_prefix(b"\\u")?.get(..4)?;
    digits.iter().try_fold(0, |number, &digit| {
        Some(number * 16 + char::from(digit).to_digit(16)?)
    })
}

/// Whether a name, as it is written between its quotes, stands for `name`.
/// `literal` includes the quotes.
pub(crate) fn is_name(literal: &[u8], name: &str) -> bool {
    let written = inside(literal);
    if written == name.as_bytes() && !written.contains(&b'\\') {
        return true;
    }
    // The shortest and the longest way to write a name: 6 bytes for one letter
    // (`\u0061`), and 1 byte that is not UTF-8 for the 3 bytes of `�`.
    if written.len() > 6 * name.len() || 3 * written.len() < name.len() {
        return false;
    }
    let plain = !written.contains(&b'\\') && std::str::from_utf8(written).is_ok();
    !plain && decode(written) == name
}

pub(super) fn one_line(text: &[u8], spacing: Spacing) -> OneLine {
    let limit = usize::try_from(ONE_LINE_MAX_BYTES).expect("the limit is small");
    let mut line = String::new();
    let mut in_string = false;
    let mut escaped = false;
    let mut before = ' ';
    let mut chunk_end = 0;
    for chunk in text.utf8_chunks() {
        let chunk_start = chunk_end;
        let invalid_start = chunk_start + chunk.valid().len();
        let characters = chunk
            .valid()
            .char_indices()
            .map(move |(at, character)| (chunk_start + at, character));
        let replaced =
            (!chunk.invalid().is_empty()).then_some((invalid_start, char::REPLACEMENT_CHARACTER));
        chunk_end = invalid_start + chunk.invalid().len();

        for (at, character) in characters.chain(replaced) {
            let after = std::mem::replace(&mut before, character);
            if spacing == Spacing::Remove {
                if !in_string && matches!(character, ' ' | '\t' | '\n' | '\r') {
                    continue;
                }
                if escaped {
                    escaped = false;
                } else if character == '"' {
                    in_string = !in_string;
                } else {
                    escaped = in_string && character == '\\';
                }
            }
            let written = match character {
                '\n' if after == '\r' => continue,
                '\n' | '\r' => ' ',
                other => other,
            };
            if line.len() + written.len_utf8() > limit {
                let cut = text[at..].iter().any(|byte| !is_space(*byte));
                return OneLine { text: line, cut };
            }
            line.push(written);
        }
    }
    OneLine {
        text: line,
        cut: false,
    }
}

/// White space of JSON.
pub(crate) fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
}
