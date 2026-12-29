//! Stands in for `scan` and `formats` in the unit tests, on top of `serde_json`
//! and small tables.

use std::borrow::Cow;

use serde_json::value::RawValue;

use super::moment::DayExists;
use super::outside::{Outside, PickedItems};
use super::watch::Watch;
use crate::formats::Format;
use crate::kind::ValueKind;
use crate::path::PathStep;
use crate::scan::{Child, Value};
use crate::span::Span;

pub(super) struct StandIn;

impl Outside for StandIn {
    const DAY_EXISTS: DayExists = day_exists;

    type Picker = Vec<Vec<PathStep>>;

    fn picker(paths: &[Vec<PathStep>]) -> Self::Picker {
        paths.to_vec()
    }

    fn pick(
        picker: &Self::Picker,
        text: &[u8],
        found: &mut [Option<Value>],
        _: &Watch<'_>,
    ) -> bool {
        let Some(whole) = whole(text) else {
            return false;
        };
        for (path, found) in picker.iter().zip(found) {
            *found = path
                .iter()
                .try_fold(whole, |value, step| step_into(text, value, step));
        }
        true
    }

    fn items<'a>(
        picker: &'a Self::Picker,
        array: &'a [u8],
        _: &'a Watch<'a>,
    ) -> impl PickedItems + 'a {
        Items {
            picker,
            array,
            children: children(array).into_iter(),
        }
    }

    fn is_json(text: &[u8], _: &Watch<'_>) -> bool {
        whole(text).is_some()
    }

    fn children<'a>(text: &'a [u8], _: &'a Watch<'a>) -> impl Iterator<Item = Child> + 'a {
        children(text).into_iter()
    }

    fn decode(literal: &[u8]) -> Cow<'_, str> {
        // `serde_json` refuses half of a surrogate pair.
        let decoded = serde_json::from_slice(literal).unwrap_or_else(|_| {
            let text = String::from_utf8_lossy(literal);
            serde_json::from_str(&without_halves(&text)).expect("it is a string")
        });
        Cow::Owned(decoded)
    }

    /// Only the texts that the unit tests use, but any number: `number` asks for it.
    fn has_format(format: Format, text: &str) -> bool {
        const TABLE: [(Format, &str); 12] = [
            (Format::Email, "a.b+c@mail.example.com"),
            (Format::Uuid, "7C9E6679-7425-40de-944b-e07fc1f90ae7"),
            (Format::DateTime, "2026-12-15T08:30:00.123Z"),
            (Format::DateTime, "2026-12-15T08:30:00-23:59"),
            (Format::DateTime, "2026-12-15T23:59:60Z"),
            (Format::Date, "2026-12-15"),
            (Format::Date, "2028-02-29"),
            (Format::Ipv4, "10.0.0.7"),
            (Format::Ipv4, "0.0.0.0"),
            (Format::Url, "https://example.com/a?b=c"),
            (Format::Int, "-42"),
            (Format::Int, "1"),
        ];
        if format == Format::Numeric {
            return is_numeric(text);
        }
        TABLE.contains(&(format, text))
    }
}

fn is_numeric(text: &str) -> bool {
    let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    let unsigned = |text: &str| text.strip_prefix(['+', '-']).unwrap_or(text).to_owned();
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, unsigned(exponent)),
        None => (text, "0".to_owned()),
    };
    let mantissa = unsigned(mantissa);
    let (before, after) = mantissa.split_once('.').unwrap_or((&mantissa, ""));
    let has_digits = !(before.is_empty() && after.is_empty() || exponent.is_empty());
    has_digits && digits(before) && digits(after) && digits(&exponent)
}

struct Items<'a> {
    picker: &'a [Vec<PathStep>],
    array: &'a [u8],
    children: std::vec::IntoIter<Child>,
}

impl PickedItems for Items<'_> {
    fn next(&mut self, found: &mut Vec<Option<Value>>) -> Option<Value> {
        found.clear();
        let item = self.children.next()?.value;
        found.extend(self.picker.iter().map(|path| {
            path.iter()
                .try_fold(item, |value, step| step_into(self.array, value, step))
        }));
        Some(item)
    }
}

/// A JSON string with U+FFFD for each half of a surrogate pair that stands alone
/// (Conditions reference, section 14.6).
fn without_halves(literal: &str) -> String {
    let unit = |text: &str| {
        let digits = text.strip_prefix("\\u")?.get(..4)?;
        u32::from_str_radix(digits, 16).ok()
    };
    let mut whole = String::new();
    let mut rest = literal;
    while let Some(at) = rest.find('\\') {
        whole.push_str(&rest[..at]);
        rest = &rest[at..];
        let next = rest.get(6..).and_then(unit);
        let length = match (unit(rest), next) {
            (Some(0xd800..0xdc00), Some(0xdc00..0xe000)) => 12,
            (Some(0xd800..0xe000), _) => {
                whole.push(char::REPLACEMENT_CHARACTER);
                rest = &rest[6..];
                continue;
            }
            _ => 2,
        };
        whole.push_str(&rest[..length]);
        rest = &rest[length..];
    }
    whole + rest
}

pub(super) fn day_exists(year: u32, month: u32, day: u32) -> bool {
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    (1..=days).contains(&day)
}

fn whole(text: &[u8]) -> Option<Value> {
    let text = std::str::from_utf8(text).ok()?;
    let value: &RawValue = serde_json::from_str(text).ok()?;
    Some(place(text, value))
}

/// Where a value lies that was borrowed from `text`.
fn place(text: &str, value: &RawValue) -> Value {
    let value = value.get();
    let start = value.as_ptr() as usize - text.as_ptr() as usize;
    let end = start + value.len();
    Value {
        span: Span::new(start as u64, end as u64),
        kind: match value.as_bytes()[0] {
            b'"' => ValueKind::String,
            b'{' => ValueKind::Object,
            b'[' => ValueKind::Array,
            b't' | b'f' => ValueKind::Boolean,
            b'n' => ValueKind::Null,
            _ => ValueKind::Number,
        },
    }
}

fn step_into(text: &[u8], value: Value, step: &PathStep) -> Option<Value> {
    let part = &text[value.span.range()];
    let mut children = children(part).into_iter();
    let child = match step {
        PathStep::Key(name) => children.rfind(|child| {
            child
                .key
                .is_some_and(|key| StandIn::decode(&part[key.range()]) == *name)
        }),
        PathStep::Position(at) if value.kind == ValueKind::Array => {
            children.nth(usize::try_from(*at).ok()?)
        }
        PathStep::Position(_) => None,
    }?;
    Some(Value {
        span: child.value.span.moved(value.span.start),
        kind: child.value.kind,
    })
}

/// Reads the values one after the other. `serde_json` reads each of them; the
/// signs between them are skipped here.
fn children(text: &[u8]) -> Vec<Child> {
    let text = std::str::from_utf8(text).expect("the text is valid");
    let signs = |rest: &str| {
        rest.len()
            - rest
                .trim_start_matches([' ', '\t', '\n', '\r', ',', ':'])
                .len()
    };
    let start = signs(text);
    if !text[start..].starts_with(['[', '{']) {
        return Vec::new();
    }
    let is_object = text[start..].starts_with('{');
    let mut at = start + 1;
    let mut children = Vec::new();
    loop {
        at += signs(&text[at..]);
        if text[at..].starts_with([']', '}']) {
            return children;
        }
        let mut next = || {
            at += signs(&text[at..]);
            let mut values =
                serde_json::Deserializer::from_str(&text[at..]).into_iter::<&RawValue>();
            let value = values.next().expect("a value").expect("it is valid");
            let value = place(text, value);
            at = value.span.range().end;
            value
        };
        let key = is_object.then(|| next().span);
        let value = next();
        children.push(Child { key, value });
    }
}
