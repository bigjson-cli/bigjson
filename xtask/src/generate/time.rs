//! Time stamps, written as `toISOString()` writes them. There is no date crate.

use std::fmt::Write;

/// Milliseconds in one day.
const DAY: i64 = 86_400_000;

/// Appends the UTC time `ms` milliseconds after the start of 1970, in the form
/// `2026-12-01T00:00:00.000Z`. A year after 9999 has a sign and six digits.
pub fn push_iso(out: &mut String, ms: i64) {
    let (year, month, day) = date(ms.div_euclid(DAY));
    let time = ms.rem_euclid(DAY);
    let (hour, minute) = (time / 3_600_000, time / 60_000 % 60);
    let (second, milli) = (time / 1000 % 60, time % 1000);
    // Writing to a String cannot fail.
    let _ = if (0..=9999).contains(&year) {
        write!(out, "{year:04}")
    } else {
        write!(out, "{year:+07}")
    };
    let _ = write!(
        out,
        "-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{milli:03}Z"
    );
}

/// The date (year, month, day) that is `days` days after 1970-01-01, in the
/// Gregorian calendar. The method is Howard Hinnant's `civil_from_days`: it
/// counts in eras of 400 years that begin on 1 March.
fn date(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468; // from 0000-03-01
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    // 0 is March.
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dates_are_those_of_javascript() {
        // Each expected text was printed by `new Date(ms).toISOString()`.
        let cases = [
            (0, "1970-01-01T00:00:00.000Z"),
            (-1, "1969-12-31T23:59:59.999Z"),
            (951_827_696_789, "2000-02-29T12:34:56.789Z"),
            (1_796_083_200_000, "2026-12-01T00:00:00.000Z"),
            (1_835_481_599_999, "2028-02-29T23:59:59.999Z"),
            (4_107_542_399_999, "2100-02-28T23:59:59.999Z"),
            (253_402_300_800_000, "+010000-01-01T00:00:00.000Z"),
        ];
        for (ms, expected) in cases {
            let mut out = String::new();
            push_iso(&mut out, ms);
            assert_eq!(out, expected, "{ms}");
        }
    }
}
