//! Numbers of the filter language: exact when they are 64-bit integers, IEEE
//! doubles otherwise (Conditions reference, section 14.3).

use std::cmp::Ordering;

/// A number, as a condition compares it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Number {
    size: Size,
    /// Whether it has no fractional part. For a written number this is judged
    /// on its digits, before any rounding.
    whole: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Size {
    /// From -2^63 to 2^64 - 1, never outside.
    Exact(i128),
    /// Everything else. Infinite when a written number is too large.
    Double(f64),
}

const SMALLEST: i128 = i64::MIN as i128;
const LARGEST: i128 = u64::MAX as i128;

/// The most digits that a 64-bit integer has.
const DIGITS_MAX: i64 = 20;

impl Number {
    /// Reads a number as JSON or a condition writes it: digits, with an optional
    /// sign, fraction and exponent. Leading zeros are allowed.
    pub(super) fn written(text: &str) -> Self {
        let (negative, digits) = match text.strip_prefix('-') {
            Some(digits) => (true, digits),
            None => (false, text),
        };
        let (mantissa, exponent) = match digits.split_once(['e', 'E']) {
            Some((mantissa, exponent)) => (mantissa, exponent_of(exponent)),
            None => (digits, 0),
        };
        let (before, after) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let digit = |byte: u8| i128::from(byte - b'0');
        let all = || before.bytes().chain(after.bytes());

        // The number is `kept` digits, read as an integer, times ten to the
        // power of `power`. No zero stands at either end of them.
        let zeros = all().take_while(|&byte| byte == b'0').count();
        let length = before.len() + after.len();
        if zeros == length {
            return Self::exact(0);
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
                .fold(0, |value, byte| value * 10 + digit(byte));
            let value = (0..power).fold(value, |value, _| value * 10);
            let value = if negative { -value } else { value };
            if (SMALLEST..=LARGEST).contains(&value) {
                return Self::exact(value);
            }
        }
        Self {
            size: Size::Double(text.parse().unwrap_or(f64::NAN)),
            whole,
        }
    }

    /// A count, such as the length of a text.
    pub(super) fn count(count: u64) -> Self {
        Self::exact(i128::from(count))
    }

    fn exact(value: i128) -> Self {
        Self {
            size: Size::Exact(value),
            whole: true,
        }
    }

    /// Whether it has no fractional part.
    pub(super) fn is_whole(self) -> bool {
        self.whole
    }

    /// The nearest double.
    #[expect(clippy::cast_precision_loss, reason = "rounding is what is asked for")]
    pub(super) fn as_double(self) -> f64 {
        match self.size {
            Size::Exact(value) => value as f64,
            Size::Double(value) => value,
        }
    }

    /// The position in an array that it means: `None` for a number with a
    /// fractional part. One that is too large for any array is cut to the
    /// largest position.
    pub(super) fn position(self) -> Option<i64> {
        let limit = if self.as_double() < 0.0 {
            i64::MIN
        } else {
            i64::MAX
        };
        match self.size {
            Size::Exact(value) => Some(i64::try_from(value).unwrap_or(limit)),
            Size::Double(_) => self.whole.then_some(limit),
        }
    }

    /// Whether two numbers have the same value.
    pub(super) fn equals(self, other: Self) -> bool {
        self.order(other) == Some(Ordering::Equal)
    }

    /// Which of two numbers is larger: exactly for two 64-bit integers, as
    /// doubles for any other pair.
    pub(super) fn order(self, other: Self) -> Option<Ordering> {
        match (self.size, other.size) {
            (Size::Exact(a), Size::Exact(b)) => Some(a.cmp(&b)),
            _ => self.as_double().partial_cmp(&other.as_double()),
        }
    }
}

/// An exponent, cut to what fits. The text holds a sign and digits only.
fn exponent_of(text: &str) -> i64 {
    text.parse().unwrap_or(if text.starts_with('-') {
        i64::MIN
    } else {
        i64::MAX
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(text: &str) -> Number {
        Number::written(text)
    }

    #[test]
    fn a_number_is_whole_as_it_is_written() {
        for text in [
            "1", "-1", "1.0", "1e2", "1.50e1", "1e400", "0.0", "-0", "100e-2", "01",
        ] {
            assert!(number(text).is_whole(), "{text}");
        }
        for text in ["1.5", "9007199254740992.5", "1e-1", "0.10", "1e-400"] {
            assert!(!number(text).is_whole(), "{text}");
        }
    }

    #[test]
    fn whole_numbers_of_64_bits_are_exact() {
        let exact = |text: &str, value: i128| {
            assert_eq!(number(text), Number::exact(value), "{text}");
        };
        exact("9007199254740993", 9_007_199_254_740_993);
        exact("-9223372036854775808", SMALLEST);
        exact("18446744073709551615", LARGEST);
        exact("1844674407370955161.50e1", LARGEST);
        exact("1.0", 1);
        exact("00120e-1", 12);
        exact("-0.0", 0);
        exact("0e99999999999999999999", 0);
        for text in [
            "18446744073709551616",
            "-9223372036854775809",
            "1e20",
            "1.5",
        ] {
            assert!(matches!(number(text).size, Size::Double(_)), "{text}");
        }
    }

    #[test]
    fn other_pairs_are_compared_as_doubles() {
        let order = |a: &str, b: &str| number(a).order(number(b));
        assert_eq!(
            order("9007199254740993", "9007199254740992"),
            Some(Ordering::Greater)
        );
        assert_eq!(
            order("9007199254740993", "9007199254740992.5"),
            Some(Ordering::Equal)
        );
        assert_eq!(
            order("1e400", "2e400"),
            Some(Ordering::Equal),
            "both infinite"
        );
        assert_eq!(order("-1e400", "0"), Some(Ordering::Less));
        assert_eq!(
            order("1e99999999999999999999", "1"),
            Some(Ordering::Greater)
        );
        assert_eq!(order("1e-99999999999999999999", "0"), Some(Ordering::Equal));
    }

    #[test]
    fn a_position_has_no_fraction() {
        assert_eq!(number("1.0").position(), Some(1));
        assert_eq!(number("-1").position(), Some(-1));
        assert_eq!(number("1.5").position(), None);
        assert_eq!(number("18446744073709551615").position(), Some(i64::MAX));
        assert_eq!(number("-1e400").position(), Some(i64::MIN));
    }
}
