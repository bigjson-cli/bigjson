//! Tests on text such as "is this an email address". Conditions, the field
//! profile and Schema check all use these, so they never disagree (design spec,
//! section 9; Conditions reference, sections 6.2, 14.7 and 14.8).
//!
//! The kind `json` of the filter language is not here: it is
//! [`scan::validate`](crate::scan::validate).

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
        let _ = text;
        todo!("package 1c")
    }
}

/// Whether the day exists in the Gregorian calendar, which is applied to all
/// years (Conditions reference, section 14.7). Months and days count from 1; 0
/// and numbers that are too large give `false`. The formats use it, and `cond`
/// uses it for date literals and for texts that are read as moments.
#[must_use]
pub fn day_exists(year: u32, month: u32, day: u32) -> bool {
    let _ = (year, month, day);
    todo!("package 1c")
}
