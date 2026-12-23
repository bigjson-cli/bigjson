//! Texts that are read as moments (Conditions reference, sections 2.5, 5.3 and
//! 14.7).

/// Whether a day exists: `formats::day_exists`, or what stands in for it.
pub(super) type DayExists = fn(year: u32, month: u32, day: u32) -> bool;

/// The moment that the whole text names, in milliseconds since 1970, UTC.
/// `None` when the text does not have the form of a date literal, or when there
/// is no such day or time. No time means 00:00, and no zone means UTC.
pub(super) fn moment(text: &str, day_exists: DayExists) -> Option<i64> {
    let mut rest = Reader(text.as_bytes());
    let (year, month, day) = (rest.digits(4)?, rest.after(b'-')?, rest.after(b'-')?);
    if !day_exists(year, month, day) {
        return None;
    }
    let midnight = days_since_1970(year, month, day) * 86_400_000;
    if rest.0.is_empty() {
        return Some(midnight);
    }

    rest.one_of(b"Tt")?;
    let (hour, minute) = (rest.digits(2)?, rest.after(b':')?);
    let mut second = 0;
    let mut millisecond = 0;
    if rest.0.first() == Some(&b':') {
        second = rest.after(b':')?;
        if rest.0.first() == Some(&b'.') {
            millisecond = rest.fraction()?;
        }
    }
    let midnight_after = (hour, minute, second, millisecond) == (24, 0, 0, 0);
    if minute > 59 || second > 59 || (hour > 23 && !midnight_after) {
        return None;
    }
    let time = (i64::from(hour * 60 + minute) * 60 + i64::from(second)) * 1000;
    let time = time + i64::from(millisecond);
    Some(midnight + time - rest.zone()?)
}

/// What is left of the text.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    /// A number of exactly `count` ASCII digits.
    fn digits(&mut self, count: usize) -> Option<u32> {
        let (digits, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        digits.iter().try_fold(0, |value, byte| {
            byte.is_ascii_digit()
                .then(|| value * 10 + u32::from(byte - b'0'))
        })
    }

    /// Two digits after this sign.
    fn after(&mut self, sign: u8) -> Option<u32> {
        self.one_of(&[sign])?;
        self.digits(2)
    }

    fn one_of(&mut self, signs: &[u8]) -> Option<u8> {
        let (first, rest) = self.0.split_first()?;
        self.0 = rest;
        signs.contains(first).then_some(*first)
    }

    /// Whole milliseconds after the point; more digits are cut off.
    fn fraction(&mut self) -> Option<u32> {
        self.one_of(b".")?;
        let length = self
            .0
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        let (digits, rest) = self.0.split_at(length);
        self.0 = rest;
        let digit = |at: usize| digits.get(at).map_or(0, |byte| u32::from(byte - b'0'));
        (length > 0).then(|| digit(0) * 100 + digit(1) * 10 + digit(2))
    }

    /// The zone at the end, as milliseconds to take away.
    fn zone(&mut self) -> Option<i64> {
        if self.0.is_empty() {
            return Some(0);
        }
        let sign = match self.one_of(b"Zz+-")? {
            b'+' => 1,
            b'-' => -1,
            _ => return self.0.is_empty().then_some(0),
        };
        let (hours, minutes) = (self.digits(2)?, self.after(b':')?);
        (self.0.is_empty() && hours < 24 && minutes < 60)
            .then(|| sign * i64::from(hours * 60 + minutes) * 60_000)
    }
}

/// Days from 1 January 1970 to a day that exists, in the Gregorian calendar.
fn days_since_1970(year: u32, month: u32, day: u32) -> i64 {
    // Years begin in March here, so that a leap day is the last day of a year.
    let (year, month) = if month > 2 {
        (i64::from(year), i64::from(month) - 3)
    } else {
        (i64::from(year) - 1, i64::from(month) + 9)
    };
    let leap_days = year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400);
    let days_before_month = (month * 153 + 2) / 5;
    year * 365 + leap_days + days_before_month + i64::from(day) - 1 - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cond::stand_in::day_exists;

    fn at(text: &str) -> Option<i64> {
        moment(text, day_exists)
    }

    #[test]
    fn a_text_names_a_moment() {
        assert_eq!(at("1970-01-01"), Some(0));
        assert_eq!(at("1969-12-31T23:59:59.999Z"), Some(-1));
        assert_eq!(at("2026-12-15"), Some(1_797_292_800_000));
        assert_eq!(at("0000-03-01"), Some(-62_162_035_200_000));
        assert_eq!(at("2026-12-15T08:30"), at("2026-12-15t08:30:00.0z"));
        assert_eq!(at("2026-12-15T17:00+07:00"), at("2026-12-15T10:00"));
        assert_eq!(at("2026-12-15T00:30-23:59"), at("2026-12-16T00:29"));
        assert_eq!(at("2026-12-31T24:00:00"), at("2027-01-01"));
        assert_eq!(at("2028-02-29T24:00"), at("2028-03-01"));
        assert_eq!(
            at("1970-01-01T00:00:00.1239999"),
            Some(123),
            "whole milliseconds"
        );
    }

    #[test]
    fn other_texts_name_none() {
        for text in [
            "",
            "yesterday",
            "2026-12-1",
            "2026-12-15 ",
            " 2026-12-15",
            "2026-12-15T",
            "2026-12-15Z",
            "2026-12-15T08",
            "2026-12-15T08:30:00.",
            "2026-12-15T08:30:00Zx",
            "2026-12-15T08:30+0700",
            "2026-13-01",
            "2026-00-01",
            "2026-02-29",
            "2026-12-15T24:01",
            "2026-12-15T24:00:00.001",
            "2026-12-15T25:00",
            "2026-12-15T08:60",
            "2026-12-15T08:30:60",
            "2026-12-15T08:30+24:00",
            "2026-12-15T08:30+07:60",
            "２026-12-15",
        ] {
            assert_eq!(at(text), None, "{text}");
        }
    }
}
