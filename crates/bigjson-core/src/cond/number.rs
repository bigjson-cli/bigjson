//! Numbers of the filter language: exact when they are 64-bit integers, IEEE
//! doubles otherwise (Conditions reference, section 14.3).

use std::cmp::Ordering;
use std::fmt;
use std::io::Write as _;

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
        // By bytes, because this is most of the work on a small number.
        let place = |text: &str, is_it: fn(u8) -> bool| text.bytes().position(is_it);
        let (mantissa, exponent) = match place(digits, |byte| matches!(byte, b'e' | b'E')) {
            Some(at) => (&digits[..at], exponent_of(&digits[at + 1..])),
            None => (digits, 0),
        };
        let (before, after) = match place(mantissa, |byte| byte == b'.') {
            Some(at) => (&mantissa[..at], &mantissa[at + 1..]),
            None => (mantissa, ""),
        };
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
        // The longest is `-1.7976931348623157e308`.
        let mut shortest = [0; 32];
        let mut rest = &mut shortest[..];
        let _ = write!(rest, "{:e}", value.abs());
        let length = 32 - rest.len();
        let mut parts = shortest[..length].split(|&byte| byte == b'e');
        // The digits move to the front, over the point.
        let mut digits = [0; 32];
        let mut count = 0;
        for &byte in parts.next().unwrap_or_default() {
            if byte != b'.' {
                digits[count] = byte;
                count += 1;
            }
        }
        let digits = &mut digits[..count];
        let exponent = parts.next().and_then(|text| std::str::from_utf8(text).ok());
        let exponent: i32 = exponent
            .and_then(|text| text.parse().ok())
            .unwrap_or_default();
        let length = i32::try_from(count).unwrap_or(i32::MAX);
        if is_lower_even(value.abs(), text_of(digits), exponent + 1 - length) {
            // An odd digit, so there is one below it.
            digits[count - 1] -= 1;
        }
        let digits = text_of(digits);

        let mut json = String::with_capacity(32);
        if value < 0.0 {
            json.push('-');
        }
        let zeros = |json: &mut String, count: i32| (0..count).for_each(|_| json.push('0'));
        match exponent {
            21.. | ..-6 => {
                let (first, others) = digits.split_at(1);
                json.push_str(first);
                if !others.is_empty() {
                    json.push('.');
                    json.push_str(others);
                }
                let _ = fmt::Write::write_fmt(&mut json, format_args!("e{exponent:+}"));
            }
            ..0 => {
                json.push_str("0.");
                zeros(&mut json, -exponent - 1);
                json.push_str(digits);
            }
            _ if length <= exponent + 1 => {
                json.push_str(digits);
                zeros(&mut json, exponent + 1 - length);
            }
            _ => {
                let (before, after) = digits.split_at(usize::try_from(exponent + 1).unwrap_or(1));
                json.push_str(before);
                json.push('.');
                json.push_str(after);
            }
        }
        json
    }
}

/// Digits are ASCII.
fn text_of(digits: &[u8]) -> &str {
    std::str::from_utf8(digits).unwrap_or_default()
}

/// Of two shortest forms that are equally near to a number, Rust writes the upper one,
/// and JavaScript the one with the even last digit. This says whether that is the lower
/// one, whose last digit is one less. `digits` times ten to the power of `power` is what
/// Rust writes for `value`, which is not negative.
fn is_lower_even(value: f64, digits: &str, power: i32) -> bool {
    let is_odd = digits.bytes().last().is_some_and(|last| last % 2 == 1);
    // With a `power` of 0 or more, both forms would be too far away from the value to
    // be read as it.
    if !is_odd || power >= 0 {
        return false;
    }
    // The value is an odd integer times two to the power of `twos`.
    let bits = value.to_bits();
    let (exponent, fraction) = (bits >> 52, bits & ((1 << 52) - 1));
    let mantissa = if exponent == 0 {
        fraction
    } else {
        fraction | 1 << 52
    };
    let zeros = mantissa.trailing_zeros();
    let twos = i64::from(zeros) + exponent.max(1).cast_signed() - 1_075;
    // The middle between both forms is `(2 * digits - 1) * 10^power / 2`. The number in
    // the parentheses is odd, so few values get beyond this line.
    if twos != i64::from(power) - 1 {
        return false;
    }
    let odd = u128::from(mantissa >> zeros);
    let fives = 5_u128.checked_pow(power.unsigned_abs());
    let middle = fives.and_then(|fives| odd.checked_mul(fives));
    let Ok(upper) = digits.parse::<u128>() else {
        return false;
    };
    // Below a power of two the doubles are closer together, and the lower form can
    // belong to the next one.
    middle == Some(2 * upper - 1)
        && (fraction != 0 || format!("{}e{power}", upper - 1).parse() == Ok(value))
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
    use proptest::prelude::*;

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

    /// What Node writes for them. Many stand in the middle between two forms of the
    /// same length, where the last digit is even.
    #[test]
    fn hard_numbers_are_written_as_node_does() {
        let hard = [
            ("1125899906842624.25", "1125899906842624.2"),
            ("-1125899906842624.75", "-1125899906842624.8"),
            ("1125899906842623.75", "1125899906842623.8"),
            ("562949953421312.25", "562949953421312.2"),
            ("562949953421312.75", "562949953421312.8"),
            ("1658206780088562.25", "1658206780088562.2"),
            ("-1052730259603333.25", "-1052730259603333.2"),
            ("662936471232937.25", "662936471232937.2"),
            ("2133404967063993.25", "2133404967063993.2"),
            ("2251799813685247.75", "2251799813685247.8"),
            ("2251799813685248.5", "2251799813685248.5"),
            ("4503599627370495.5", "4503599627370495.5"),
            ("4503599627370497.5", "4503599627370498"),
            ("9007199254740991.5", "9007199254740992"),
            ("281474976710656.125", "281474976710656.1"),
            ("233115890514796.125", "233115890514796.12"),
            ("233115890514796.375", "233115890514796.38"),
            ("233115890514796.625", "233115890514796.62"),
            ("233115890514796.875", "233115890514796.88"),
            ("-137851346101943.125", "-137851346101943.12"),
            ("96176592321880.125", "96176592321880.12"),
            ("167830107814863.125", "167830107814863.12"),
            ("-201803140662720.625", "-201803140662720.62"),
            ("140737488355328.0625", "140737488355328.06"),
            ("-9116612518048.3125", "-9116612518048.312"),
            ("-11512972635992.0625", "-11512972635992.062"),
            ("28149755146335.3125", "28149755146335.312"),
            ("-28380908046544.8125", "-28380908046544.812"),
            ("28149755146335.4375", "28149755146335.438"),
            ("83477.633056640625", "83477.63305664062"),
            ("68787607.064453125", "68787607.06445312"),
            ("140247805.494140625", "140247805.49414062"),
            ("568418577.37890625", "568418577.3789062"),
            ("1034375301.00390625", "1034375301.0039062"),
            ("1295744300.45703125", "1295744300.4570312"),
            ("2260465574.12890625", "2260465574.1289062"),
            ("8642224799.7578125", "8642224799.757812"),
            ("13475809570.1953125", "13475809570.195312"),
            ("16711083164.1953125", "16711083164.195312"),
            ("2.98023223876953125e-8", "2.9802322387695312e-8"),
            ("5.9604644775390625e-8", "5.960464477539063e-8"),
            (
                "5.684341886080801486968994140625e-14",
                "5.684341886080802e-14",
            ),
            ("7.450580596923828125e-9", "7.450580596923828e-9"),
            ("5e-324", "5e-324"),
            ("2.2250738585072014e-308", "2.2250738585072014e-308"),
            ("2.2250738585072011e-308", "2.225073858507201e-308"),
            ("1.7976931348623157e308", "1.7976931348623157e+308"),
            ("9.5367431640625e-7", "9.5367431640625e-7"),
            ("1e23", "1e+23"),
            ("9.999999999999999e22", "1e+23"),
            ("5e22", "5e+22"),
            ("36893488147419103232", "36893488147419103000"),
            ("-18446744073709551616", "-18446744073709552000"),
            ("0.3", "0.3"),
            ("1.3333333333333333", "1.3333333333333333"),
            ("0.30000000000000004", "0.30000000000000004"),
        ];
        let written = hard.map(|(text, _)| (text, number(text).to_json()));
        assert_eq!(written, hard.map(|(text, json)| (text, json.to_owned())));
    }

    /// The writer as it was before it wrote into one text.
    fn written_before(value: f64) -> String {
        let sign = if value < 0.0 { "-" } else { "" };
        let shortest = format!("{:e}", value.abs());
        let (digits, exponent) = shortest.split_once('e').unwrap_or((&shortest, "0"));
        let mut digits = digits.replace('.', "");
        let exponent: i32 = exponent.parse().unwrap_or_default();
        let zeros = |count: i32| "0".repeat(usize::try_from(count).unwrap_or_default());
        let length = i32::try_from(digits.len()).unwrap_or(i32::MAX);
        if is_lower_even(value.abs(), &digits, exponent + 1 - length) {
            // An odd digit, so there is one below it.
            let last = digits.pop().and_then(|last| last.to_digit(10));
            digits.extend(last.and_then(|last| char::from_digit(last - 1, 10)));
        }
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

    #[test]
    fn a_fraction_is_written_as_before() {
        let mut seed = 7_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let check = |value: f64| {
            let number = Number {
                size: Size::Double(value),
                whole: false,
            };
            assert_eq!(number.to_json(), written_before(value), "{value:e}");
        };
        #[expect(clippy::cast_precision_loss, reason = "any double will do")]
        for _ in 0..250_000 {
            let bits = next();
            // Any double, results of small calculations, and forms with two neighbours.
            check(f64::from_bits(bits));
            check((bits % 100_000) as f64 / 100.0);
            check(-((bits >> 40) as f64) / ((bits % 997 + 1) as f64));
            check((bits >> 11) as f64 / (1_u64 << (bits % 31)) as f64);
        }
        // Both sides of each border between two ways of writing.
        for value in [
            1e-7,
            1e-6,
            9.999_999e-7,
            0.1,
            1.0,
            12.0,
            1e20,
            1e21,
            1e22,
            1.5e21,
        ] {
            check(value);
            check(-value);
        }
        for value in [
            0.0,
            -0.0,
            f64::MAX,
            f64::MIN_POSITIVE,
            5e-324,
            f64::INFINITY,
            f64::NAN,
        ] {
            check(value);
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(5_000))]

        /// No other form of the same length is nearer, and of two that are equally near
        /// the even one is taken.
        #[test]
        fn the_nearest_of_the_shortest_forms_is_written(
            mantissa in 1_u64 << 52..1 << 53,
            dropped in 0_u32..10,
            fraction in 1_u32..=30,
            negative: bool,
        ) {
            // `whole / 2^fraction`, which has `fraction` decimals at most.
            let whole = mantissa >> dropped;
            #[expect(clippy::cast_precision_loss, reason = "it has 53 bits")]
            let value = whole as f64 / (1_u64 << fraction) as f64;
            let value = if negative { -value } else { value };
            let json = number(&format!("{value}")).to_json();
            prop_assert_eq!(json.parse(), Ok(value));
            prop_assert_eq!(json.len(), format!("{value}").len());

            // From here on, everything is counted in units of `10^-fraction`.
            let exact = i128::from(whole) * 5_i128.pow(fraction);
            let size = json.trim_start_matches('-');
            let (before, after) = size.split_once('.').unwrap_or((size, ""));
            let left = fraction - u32::try_from(after.len()).expect("a short text");
            let digits: i128 = format!("{before}{after}").parse().expect("digits");
            let distance = |digits: i128| (digits * 10_i128.pow(left) - exact).abs();
            for other in [digits - 1, digits + 1] {
                let text = format!("{other}e-{}", after.len());
                if text.parse() == Ok(value.abs()) {
                    let is_even = digits % 2 == 0;
                    let order = distance(digits).cmp(&distance(other));
                    prop_assert!(order.is_lt() || order.is_eq() && is_even, "{json}, {text}");
                }
            }
        }
    }
}
