//! A number by its digits, for `multipleOf` (Schema reference, section 6).

/// Up to so many digits a number is kept exactly. The Schema reference fixes it: both engines
/// have the same.
const DIGITS_MAX: usize = 30;

/// `digits` times ten to the power of `power`, without its sign.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Decimal {
    /// Without the zeros at both ends; 0 for the number 0. `None` when there are more than
    /// [`DIGITS_MAX`].
    pub(crate) digits: Option<u128>,
    pub(crate) power: i64,
    /// The nearest double, with the sign.
    pub(crate) double: f64,
    is_negative: bool,
}

impl Decimal {
    /// Reads a number as JSON writes it.
    pub(crate) fn written(text: &str) -> Self {
        let unsigned = text.strip_prefix('-');
        let (mantissa, exponent) = {
            let text = unsigned.unwrap_or(text);
            text.split_once(['e', 'E']).unwrap_or((text, "0"))
        };
        let (before, after) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let all = || before.bytes().chain(after.bytes());
        let length = before.len() + after.len();
        let zeros =
            |digits: &mut dyn Iterator<Item = u8>| digits.take_while(|&b| b == b'0').count();
        let leading = zeros(&mut all());
        let number = Self {
            digits: Some(0),
            power: 0,
            double: text.parse().unwrap_or(f64::NAN),
            is_negative: unsigned.is_some(),
        };
        if leading == length {
            return number;
        }
        let trailing = zeros(&mut after.bytes().rev().chain(before.bytes().rev()));
        let kept = length - leading - trailing;
        let digits = (kept <= DIGITS_MAX).then(|| {
            let digits = all().skip(leading).take(kept);
            digits.fold(0, |value, byte| {
                value * 10 + u128::from(byte.wrapping_sub(b'0'))
            })
        });
        let exponent = exponent.parse().unwrap_or(if exponent.starts_with('-') {
            i64::MIN
        } else {
            i64::MAX
        });
        let count = |number: usize| i64::try_from(number).unwrap_or(i64::MAX);
        Self {
            digits,
            power: exponent
                .saturating_sub(count(after.len()))
                .saturating_add(count(trailing)),
            ..number
        }
    }

    /// Whether it is above 0, by its digits: `1e-400` is, though its double is 0.
    pub(crate) fn is_above_zero(self) -> bool {
        !self.is_negative && self.digits != Some(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_its_digits_and_a_power() {
        let cases: [(&str, Option<u128>, i64); 14] = [
            ("1.50e3", Some(15), 2),
            ("0.1", Some(1), -1),
            ("-0.3", Some(3), -1),
            ("0010", Some(1), 1),
            ("100", Some(1), 2),
            ("0.0e5", Some(0), 0),
            ("-0", Some(0), 0),
            ("1E+2", Some(1), 2),
            ("20.0500e-1", Some(2_005), -3),
            ("1e400", Some(1), 400),
            ("1e99999999999999999999", Some(1), i64::MAX),
            ("1.5e-99999999999999999999", Some(15), i64::MIN),
            (
                "12345678901234567890123456789.5",
                Some(123_456_789_012_345_678_901_234_567_895),
                -1,
            ),
            ("123456789012345678901234567890.5", None, -1),
        ];
        for (text, digits, power) in cases {
            let number = Decimal::written(text);
            assert_eq!((number.digits, number.power), (digits, power), "{text}");
        }
        let largest = "9".repeat(DIGITS_MAX);
        assert_eq!(Decimal::written(&largest).digits, largest.parse().ok());
        assert_eq!(Decimal::written(&format!("{largest}1")).digits, None);
        // The zeros at both ends do not count.
        let spaced = format!("0.000{largest}000");
        assert_eq!(Decimal::written(&spaced).digits, largest.parse().ok());
    }

    #[test]
    fn above_zero_is_told_by_the_digits() {
        for above in ["1", "0.1", "1e-400", &"1".repeat(40)] {
            assert!(Decimal::written(above).is_above_zero(), "{above}");
        }
        for other in [
            "0",
            "-0",
            "0.0e5",
            "-1",
            "-1e-400",
            &format!("-{}", "1".repeat(40)),
        ] {
            assert!(!Decimal::written(other).is_above_zero(), "{other}");
        }
    }
}
