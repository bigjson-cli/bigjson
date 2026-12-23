//! A number as it is written in a file: whether it is whole, which numbers are
//! equal to it, and where it stands in their order (Conditions reference,
//! section 14.3).

use std::cmp::Ordering;

/// What two equal numbers have in common.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Equal {
    /// A 64-bit integer, signed or unsigned.
    Integer(i128),
    /// Any other number, as the bits of the nearest double.
    Double(u64),
}

/// A written number.
#[derive(Clone, Copy, Debug)]
pub(super) struct Number {
    /// Whether it has no fractional part, judged on its digits.
    pub whole: bool,
    pub equal: Equal,
    double: f64,
}

/// The most digits that a 64-bit integer has.
const DIGITS_MAX: i64 = 20;

impl Number {
    /// Reads a number of JSON.
    pub(super) fn written(text: &str) -> Self {
        let (negative, digits) = text
            .strip_prefix('-')
            .map_or((false, text), |digits| (true, digits));
        let (mantissa, exponent) = digits
            .split_once(['e', 'E'])
            .map_or((digits, 0), |(mantissa, exponent)| {
                (mantissa, exponent_of(exponent))
            });
        let (before, after) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let all = || before.bytes().chain(after.bytes());

        // The number is `kept` digits, read as an integer, times ten to the
        // power of `power`. No zero stands at either end of them.
        let length = before.len() + after.len();
        let zeros = all().take_while(|&byte| byte == b'0').count();
        if zeros == length {
            return Self::integer(0);
        }
        let trailing = after.bytes().rev().chain(before.bytes().rev());
        let trailing = trailing.take_while(|&byte| byte == b'0').count();
        let kept = length - zeros - trailing;
        let count = |number: usize| i64::try_from(number).unwrap_or(i64::MAX);
        let power = exponent
            .saturating_sub(count(after.len()))
            .saturating_add(count(trailing));

        let whole = power >= 0;
        if whole && count(kept).saturating_add(power) <= DIGITS_MAX {
            let value = all()
                .skip(zeros)
                .take(kept)
                .fold(0, |value, byte| value * 10 + i128::from(byte - b'0'));
            let value = (0..power).fold(value, |value, _| value * 10);
            let value = if negative { -value } else { value };
            if (i128::from(i64::MIN)..=i128::from(u64::MAX)).contains(&value) {
                return Self::integer(value);
            }
        }
        // A number that is too large for a double is infinite.
        let double = text.parse().unwrap_or(f64::MAX);
        Self {
            whole,
            equal: Equal::Double((double + 0.0).to_bits()),
            double,
        }
    }

    #[expect(clippy::cast_precision_loss, reason = "rounding is what is asked for")]
    fn integer(value: i128) -> Self {
        Self {
            whole: true,
            equal: Equal::Integer(value),
            double: value as f64,
        }
    }

    /// A total order: by the nearest double, then, among integers that round to
    /// the same one, by their value.
    pub(super) fn order(&self, other: &Self) -> Ordering {
        #[expect(clippy::cast_possible_truncation, reason = "it saturates")]
        let exact = |number: &Self| match number.equal {
            Equal::Integer(value) => value,
            Equal::Double(_) => number.double as i128,
        };
        (self.double + 0.0)
            .total_cmp(&(other.double + 0.0))
            .then_with(|| exact(self).cmp(&exact(other)))
    }
}

/// The exponent of a number, cut to the range of `i64`.
fn exponent_of(text: &str) -> i64 {
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let size = digits.bytes().fold(0_i64, |size, byte| {
        size.saturating_mul(10)
            .saturating_add(i64::from(byte.wrapping_sub(b'0')))
    });
    if negative { -size } else { size }
}
