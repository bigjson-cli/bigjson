//! Stands in for `scan` and `formats` in the unit tests, on top of `serde_json`
//! and small tables.

use super::moment::DayExists;
use super::outside::Outside;

pub(super) struct StandIn;

impl Outside for StandIn {
    const DAY_EXISTS: DayExists = day_exists;
}

pub(super) fn day_exists(year: u32, month: u32, day: u32) -> bool {
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    (1..=days).contains(&day)
}
