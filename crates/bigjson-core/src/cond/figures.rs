//! What the summary of a column knows of a single value: how a filter finds it
//! again, and what it is when values are compared by size (design spec, section 8a).
//!
//! It must say of two values that are equal by `==` that they are, so it reads them
//! with the same functions as a test does.

use super::moment::moment;
use super::number::Number;
use super::outside::{Core, Outside};
use super::tree::Literal;
use crate::kind::ValueKind;

/// What is known of a value of the file.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Figures {
    /// The same for two values that are equal. `None` for a list and an object, which
    /// no literal is equal to.
    pub(crate) key: Option<u64>,
    /// The nearest double of a number. It can be infinite.
    pub(crate) number: Option<f64>,
    /// The moment that a text names.
    pub(crate) moment: Option<i64>,
}

/// What is known of the value with this JSON text.
pub(crate) fn figures(kind: ValueKind, json: &[u8]) -> Figures {
    match kind {
        ValueKind::String => {
            let text = Core::decode(json);
            Figures {
                key: Some(key_of_text(&text)),
                moment: moment(&text, Core::DAY_EXISTS),
                number: None,
            }
        }
        ValueKind::Number => {
            let number = Number::written(std::str::from_utf8(json).unwrap_or_default());
            Figures {
                key: Some(key_of_number(number)),
                number: Some(number.as_double()),
                moment: None,
            }
        }
        ValueKind::Boolean => with_key(key_of_boolean(json.starts_with(b"t"))),
        ValueKind::Null => with_key(key_of_null()),
        ValueKind::Array | ValueKind::Object => Figures::default(),
    }
}

fn with_key(key: u64) -> Figures {
    Figures {
        key: Some(key),
        ..Figures::default()
    }
}

/// The key of the values that are equal to a literal. `None` for a date: it is equal
/// to texts that are written in many ways.
pub(super) fn key_of(literal: &Literal) -> Option<u64> {
    Some(match literal {
        Literal::String(text) => key_of_text(text),
        Literal::Number(number) => key_of_number(*number),
        Literal::Boolean(value) => key_of_boolean(*value),
        Literal::Null => key_of_null(),
        Literal::Moment(_) => return None,
    })
}

fn key_of_text(text: &str) -> u64 {
    key(0, text.as_bytes())
}

/// Two integers that round to the same double share a key.
fn key_of_number(number: Number) -> u64 {
    key(1, &number.rounded_key().to_le_bytes())
}

fn key_of_boolean(value: bool) -> u64 {
    key(2, &[value.into()])
}

fn key_of_null() -> u64 {
    key(3, &[])
}

/// `moment`, `Number::written`, `decode_string` and `day_exists` are a part of the format
/// as well: what they make of a text is in the key, and in the smallest and the largest
/// value.
///
/// FNV-1a, mixed at the end as SplitMix64 does it. Keys lie on the disk, so this
/// never changes without a new format of the summary.
fn key(kind: u8, content: &[u8]) -> u64 {
    let start = 0xcbf2_9ce4_8422_2325;
    let add = |key: u64, byte: &u8| (key ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
    let mut key = content.iter().fold(add(start, &kind), add);
    key = (key ^ key >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    key = (key ^ key >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
    key ^ key >> 31
}
