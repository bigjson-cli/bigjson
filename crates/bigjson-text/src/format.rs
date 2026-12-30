//! How numbers, sizes, shares and times are written. `web/src/format.ts` does the same:
//! the tests of both sides read `tests/values.json`.

use crate::Text;

/// 1204 -> "1,204".
#[must_use]
pub fn number(value: u64) -> String {
    let digits = value.to_string();
    let mut written = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            written.push(',');
        }
        written.push(digit);
    }
    written
}

/// "1 record", "1,204 records".
#[must_use]
pub fn counted(value: u64, one: &str, other: &str) -> String {
    format!("{} {}", number(value), if value == 1 { one } else { other })
}

/// 3000000 -> "3 MB", 41300000 -> "41.3 MB". 1 KB has 1,000 bytes.
#[must_use]
#[expect(clippy::cast_precision_loss, reason = "sizes are below 2^53")]
pub fn bytes(value: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut size = value as f64;
    let mut unit = 0;
    // What would be written as 1000 is 1 of the next unit.
    while size >= 999.5 && unit < units.len() - 1 {
        size /= 1_000.0;
        unit += 1;
    }
    let digits = usize::from(size < 100.0 && unit > 0);
    let written = fixed(size, digits);
    let short = written.strip_suffix(".0").unwrap_or(&written);
    format!("{short} {}", units[unit])
}

/// A size and its limit for one sentence. When both would read the same, they are written
/// to the byte: "1,048,577 B" and "1,048,576 B".
#[must_use]
pub fn bytes_apart(one: u64, other: u64) -> (Text, Text) {
    let is_same = one != other && bytes(one) == bytes(other);
    let write = |value| {
        Text::made(if is_same {
            format!("{} B", number(value))
        } else {
            bytes(value)
        })
    };
    (write(one), write(other))
}

/// 0.0312 -> "3.1%". Never rounds a rare share down to 0 or up to 100.
#[must_use]
pub fn percent(share: f64) -> String {
    percent_with(share, 1)
}

/// The same with two decimals.
#[must_use]
pub fn percent2(share: f64) -> String {
    percent_with(share, 2)
}

/// The same without decimals.
#[must_use]
pub fn percent0(share: f64) -> String {
    percent_with(share, 0)
}

/// 1400 -> "1.4 s".
#[must_use]
#[expect(clippy::cast_precision_loss, reason = "times are below 2^53")]
pub fn seconds(milliseconds: u64) -> String {
    format!("{} s", fixed(milliseconds as f64 / 1_000.0, 1))
}

fn percent_with(share: f64, digits: usize) -> String {
    let percent = share * 100.0;
    if percent <= 0.0 {
        return "0%".to_owned();
    }
    if percent >= 100.0 {
        return "100%".to_owned();
    }
    let smallest = [1.0, 0.1, 0.01][digits];
    if percent < smallest {
        return format!("<{smallest}%");
    }
    if percent > 100.0 - smallest {
        return format!(">{}%", fixed(100.0 - smallest, digits));
    }
    let written = fixed(percent, digits);
    let short = if digits > 0 {
        written.trim_end_matches('0').trim_end_matches('.')
    } else {
        &written
    };
    format!("{short}%")
}

/// `toFixed` of JavaScript: of two numbers that are equally near, the larger one. Rust
/// takes the even one: 1.25 would be 1.2 here and 1.3 in the page.
fn fixed(value: f64, digits: usize) -> String {
    let long = format!("{value:.30}");
    let point = long.find('.').unwrap_or(long.len());
    let rest = long.get(point + 1 + digits..).unwrap_or("");
    let is_tie = rest.starts_with('5') && rest[1..].bytes().all(|digit| digit == b'0');
    if is_tie {
        let step = [0.5, 0.05, 0.005][digits];
        format!("{:.digits$}", value + step / 2.0)
    } else {
        format!("{value:.digits$}")
    }
}
