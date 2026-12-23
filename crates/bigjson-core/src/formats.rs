//! Tests on text such as "is this an email address". Conditions, the field
//! profile and Schema check all use these, so they never disagree (design spec,
//! section 9; Conditions reference, sections 6.2, 14.7 and 14.8).
//!
//! The kind `json` of the filter language is not here: it is
//! [`scan::validate`](crate::scan::validate).

use std::sync::LazyLock;

use regex::Regex;

/// A format that a text can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    /// `email`.
    Email,
    /// `uuid`: version and variant are not checked.
    Uuid,
    /// `date-time`: with seconds and a zone, on a day that exists.
    DateTime,
    /// `date`: a day that exists.
    Date,
    /// `ipv4`: four numbers without leading zeros.
    Ipv4,
    /// `url`.
    Url,
    /// `int`: digits with an optional sign.
    Int,
    /// `numeric`: a decimal number, also `.5` and `5.`.
    Numeric,
}

impl Format {
    /// All formats, in the order in which the filter language offers them.
    pub const ALL: [Self; 8] = [
        Self::Email,
        Self::Uuid,
        Self::DateTime,
        Self::Date,
        Self::Ipv4,
        Self::Url,
        Self::Int,
        Self::Numeric,
    ];

    /// The name in the filter language and, for the first five, in a JSON
    /// Schema.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Email => "email",
            Self::Uuid => "uuid",
            Self::DateTime => "date-time",
            Self::Date => "date",
            Self::Ipv4 => "ipv4",
            Self::Url => "url",
            Self::Int => "int",
            Self::Numeric => "numeric",
        }
    }

    /// Whether the whole of `text` has this format, by the expressions of the
    /// Conditions reference: section 6.2, with 14.7 for `date` and `date-time`
    /// and 14.8 for `ipv4`. `\d` means the ten ASCII digits, and "ignoring case"
    /// covers ASCII letters only. The empty text has no format.
    #[must_use]
    pub fn matches(self, text: &str) -> bool {
        match self {
            Self::Email => EMAIL.is_match(text),
            Self::Uuid => UUID.is_match(text),
            Self::DateTime => DATE_TIME.is_match(text) && starts_with_a_day(text),
            Self::Date => DATE.is_match(text) && starts_with_a_day(text),
            Self::Ipv4 => IPV4.is_match(text),
            Self::Url => URL.is_match(text),
            Self::Int => INT.is_match(text),
            Self::Numeric => NUMERIC.is_match(text),
        }
    }
}

/// Whether the day exists in the Gregorian calendar, which is applied to all
/// years (Conditions reference, section 14.7). Months and days count from 1; 0
/// and numbers that are too large give `false`. The formats use it, and `cond`
/// uses it for date literals and for texts that are read as moments.
#[must_use]
pub fn day_exists(year: u32, month: u32, day: u32) -> bool {
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    (1..=days).contains(&day)
}

/// Whether the `YYYY-MM-DD` at the start of `text` is a day. The caller has
/// checked its form.
fn starts_with_a_day(text: &str) -> bool {
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<u32>().ok();
    match (number(0, 4), number(5, 7), number(8, 10)) {
        (Some(year), Some(month), Some(day)) => day_exists(year, month, day),
        _ => false,
    }
}

// The classes are written out, so that `\d`, `\s` and "ignoring case" mean what
// the Conditions reference says and not what Unicode says.

/// What `\s` matches in JavaScript, to be put into a class.
macro_rules! space {
    () => {
        r"\t\n\x0B\x0C\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}"
    };
}

/// An expression that is made once.
macro_rules! expression {
    ($name:ident, $($text:expr),+) => {
        static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(concat!($($text),+)).expect("the expression is valid"));
    };
}

expression!(
    EMAIL,
    "^[^",
    space!(),
    r#"@"(),:;<>\[\]\\]+@[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?"#,
    r"(?:\.[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?)+$"
);
expression!(
    UUID,
    r"^[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}$"
);
expression!(DATE, r"^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])$");
expression!(
    DATE_TIME,
    r"^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])",
    r"[Tt]([01][0-9]|2[0-3]):[0-5][0-9]:([0-5][0-9]|60)(\.[0-9]+)?",
    r"([Zz]|[+-]([01][0-9]|2[0-3]):[0-5][0-9])$"
);
expression!(
    IPV4,
    r"^(?:(?:25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9]?[0-9])\.){3}",
    r"(?:25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9]?[0-9])$"
);
expression!(
    URL,
    r"^[A-Za-z][A-Za-z0-9+.-]*://[^",
    space!(),
    r"/?#]+[^",
    space!(),
    r"]*$"
);
expression!(INT, r"^[+-]?[0-9]+$");
expression!(
    NUMERIC,
    r"^[+-]?([0-9]+(\.[0-9]*)?|\.[0-9]+)([eE][+-]?[0-9]+)?$"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ascii_digits_count() {
        assert!(!Format::Int.matches("١٢٣"));
        assert!(!Format::Numeric.matches("١٢٣"));
    }

    #[test]
    fn a_date_must_exist() {
        assert!(Format::Date.matches("2028-02-29"));
        assert!(!Format::Date.matches("2026-02-29"));
        assert!(!Format::Date.matches("2026-02-30"));
    }

    #[test]
    fn a_zone_has_limits() {
        assert!(Format::DateTime.matches("2026-12-15T08:30:00+23:59"));
        assert!(!Format::DateTime.matches("2026-12-15T08:30:00+24:00"));
        assert!(Format::DateTime.matches("2026-12-15T08:30:60Z"));
    }

    #[test]
    fn an_address_has_no_leading_zeros() {
        assert!(Format::Ipv4.matches("0.0.0.0"));
        assert!(!Format::Ipv4.matches("01.2.3.4"));
        assert!(!Format::Ipv4.matches("1.2.3.4."));
        assert!(!Format::Ipv4.matches("256.1.1.1"));
    }

    #[test]
    fn space_is_that_of_javascript() {
        assert!(!Format::Email.matches("a\u{FEFF}@example.com"));
        assert!(Format::Email.matches("a\u{0085}@example.com"));
    }
}
