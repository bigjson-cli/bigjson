//! Numbers of the filter language: exact when they are 64-bit integers, IEEE
//! doubles otherwise (Conditions reference, section 14.3).

use std::cmp::Ordering;

use super::lexer::Arithmetic;

/// A number, as a condition or a query compares and calculates it: an exact integer of
/// 64 bits, or a double.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Number {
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
    #[must_use]
    pub fn written(text: &str) -> Self {
        let (negative, digits) = match text.strip_prefix('-') {
            Some(digits) => (true, digits),
            None => (false, text),
        };
        let (mantissa, exponent) = match digits.split_once(['e', 'E']) {
            Some((mantissa, exponent)) => (mantissa, exponent_of(exponent)),
            None => (digits, 0),
        };
        let (before, after) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        // A text that is no number gives any number, and no panic.
        let digit = |byte: u8| i128::from(byte.wrapping_sub(b'0'));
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
    pub(crate) fn count(count: u64) -> Self {
        Self::exact(i128::from(count))
    }

    /// `value` is in the range of 64-bit integers.
    pub(crate) fn exact(value: i128) -> Self {
        Self {
            size: Size::Exact(value),
            whole: true,
        }
    }

    /// Whether it has no fractional part.
    pub(crate) fn is_whole(self) -> bool {
        self.whole
    }

    /// The nearest double.
    #[expect(clippy::cast_precision_loss, reason = "rounding is what is asked for")]
    pub(crate) fn as_double(self) -> f64 {
        match self.size {
            Size::Exact(value) => value as f64,
            Size::Double(value) => value,
        }
    }

    /// The position in an array that it means: `None` for a number with a
    /// fractional part. One that is too large for any array is cut to the
    /// largest position.
    pub(crate) fn position(self) -> Option<i64> {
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
    pub(crate) fn equals(self, other: Self) -> bool {
        self.order(other) == Some(Ordering::Equal)
    }

    /// The same for any two numbers that are equal, and for all integers that
    /// round to the same double.
    pub(crate) fn rounded_key(self) -> i128 {
        // Adding zero turns -0 into 0.
        i128::from((self.as_double() + 0.0).to_bits())
    }

    /// The same for two numbers that are equal and have such a key. It tells
    /// large integers apart that round to the same double. `None` for a double
    /// that can equal several of these.
    #[expect(clippy::cast_precision_loss, reason = "the limits are doubles")]
    pub(crate) fn exact_key(self) -> Option<i128> {
        // From here on, not every integer is a double.
        let is_large = self.as_double().abs() >= (1_u64 << 53) as f64;
        match self.size {
            Size::Exact(value) if is_large => Some(value),
            Size::Double(value)
                if is_large && (SMALLEST as f64..=LARGEST as f64).contains(&value) =>
            {
                None
            }
            _ => Some(self.rounded_key()),
        }
    }

    /// Which of two numbers is larger: exactly for two 64-bit integers, as
    /// doubles for any other pair.
    pub(crate) fn order(self, other: Self) -> Option<Ordering> {
        match (self.size, other.size) {
            (Size::Exact(a), Size::Exact(b)) => Some(a.cmp(&b)),
            _ => self.as_double().partial_cmp(&other.as_double()),
        }
    }
}

// ------------------------------------------------------------------ arithmetic

impl Number {
    /// A calculated double. `None` when it is too large or not a number.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "the double is whole and in the range"
    )]
    pub(crate) fn calculated(value: f64) -> Option<Self> {
        let whole = value.fract() == 0.0;
        if whole && value >= SMALLEST as f64 && value < LARGEST as f64 {
            return Some(Self::exact(value as i128));
        }
        value.is_finite().then_some(Self {
            size: Size::Double(value),
            whole,
        })
    }

    /// Calculates exactly when both numbers and the result are 64-bit integers,
    /// with doubles otherwise. `None` is "no number" (Conditions reference,
    /// section 14.1).
    pub(crate) fn calculate(self, operator: Arithmetic, other: Self) -> Option<Self> {
        if matches!(operator, Arithmetic::Divide | Arithmetic::Remainder)
            && other.as_double() == 0.0
        {
            return None;
        }
        if let (Size::Exact(a), Size::Exact(b)) = (self.size, other.size) {
            let exact = match operator {
                Arithmetic::Add => a.checked_add(b),
                Arithmetic::Subtract => a.checked_sub(b),
                Arithmetic::Multiply => a.checked_mul(b),
                Arithmetic::Divide => (a % b == 0).then(|| a / b),
                Arithmetic::Remainder => Some(a % b),
            };
            if let Some(value) = exact.filter(|value| (SMALLEST..=LARGEST).contains(value)) {
                return Some(Self::exact(value));
            }
        }
        let (a, b) = (self.as_double(), other.as_double());
        Self::calculated(match operator {
            Arithmetic::Add => a + b,
            Arithmetic::Subtract => a - b,
            Arithmetic::Multiply => a * b,
            Arithmetic::Divide => a / b,
            Arithmetic::Remainder => a % b,
        })
    }

    pub(crate) fn negative(self) -> Option<Self> {
        Self::exact(0).calculate(Arithmetic::Subtract, self)
    }

    /// The number as `JSON.stringify` writes it, but with every digit of a
    /// 64-bit integer.
    #[must_use]
    pub fn to_json(self) -> String {
        let value = match self.size {
            Size::Exact(value) => return value.to_string(),
            Size::Double(value) => value,
        };
        let sign = if value < 0.0 { "-" } else { "" };
        let shortest = format!("{:e}", value.abs());
        let (digits, exponent) = shortest.split_once('e').unwrap_or((&shortest, "0"));
        let digits = digits.replace('.', "");
        let exponent: i32 = exponent.parse().unwrap_or_default();
        let zeros = |count: i32| "0".repeat(usize::try_from(count).unwrap_or_default());
        let length = i32::try_from(digits.len()).unwrap_or(i32::MAX);
        let number = match exponent {
            21.. | ..-6 => {
                let (first, others) = digits.split_at(1);
                let point = if others.is_empty() { "" } else { "." };
                format!("{first}{point}{others}e{exponent:+}")
            }
            ..0 => format!("0.{}{digits}", zeros(-exponent - 1)),
            _ if length <= exponent + 1 => format!("{digits}{}", zeros(exponent + 1 - length)),
            _ => {
                let (before, after) = digits.split_at(usize::try_from(exponent + 1).unwrap_or(1));
                format!("{before}.{after}")
            }
        };
        format!("{sign}{number}")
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

    #[test]
    fn calculations_are_exact_when_they_can_be() {
        use Arithmetic::{Add, Divide, Multiply, Remainder, Subtract};
        let calculate = |a: &str, operator, b: &str| {
            let result = number(a).calculate(operator, number(b));
            result.map_or_else(|| "none".to_owned(), Number::to_json)
        };
        for (a, operator, b, result) in [
            ("9007199254740993", Add, "2", "9007199254740995"),
            (
                "18446744073709551615",
                Subtract,
                "1",
                "18446744073709551614",
            ),
            ("18446744073709551615", Add, "1", "18446744073709552000"),
            (
                "18446744073709551615",
                Multiply,
                "18446744073709551615",
                "3.402823669209385e+38",
            ),
            ("9007199254740993", Divide, "1", "9007199254740993"),
            ("10", Divide, "4", "2.5"),
            ("-7", Remainder, "5", "-2"),
            ("7", Remainder, "-5", "2"),
            ("5.5", Remainder, "2", "1.5"),
            ("2.5", Multiply, "2", "5"),
            ("1", Divide, "0", "none"),
            ("1", Remainder, "0.0", "none"),
            ("1e308", Multiply, "10", "none"),
            ("1e400", Subtract, "1", "none"),
        ] {
            assert_eq!(calculate(a, operator, b), result, "{a} {operator:?} {b}");
        }
        assert_eq!(number("5").negative(), Some(number("-5")));
        assert_eq!(number("0").negative(), Some(number("0")));
        assert_eq!(number("1e400").negative(), None);
        let five = number("2.5").calculate(Multiply, number("2"));
        assert!(five.is_some_and(Number::is_whole));
    }

    #[test]
    fn a_number_is_written_as_javascript_does() {
        for (text, json) in [
            ("0.1", "0.1"),
            ("-12.5", "-12.5"),
            ("0.000001", "0.000001"),
            ("0.0000001", "1e-7"),
            ("1.25e-10", "1.25e-10"),
            ("1e20", "100000000000000000000"),
            ("123456789012345680000", "123456789012345680000"),
            ("1.5e21", "1.5e+21"),
        ] {
            assert_eq!(number(text).to_json(), json, "{text}");
        }
    }
}
