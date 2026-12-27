//! The value of `--size`: a number and a unit, such as `1.5GB` or `10MiB`.

/// The units and their bytes. `KB`, `MB`, `GB` are powers of 1000; `KiB`,
/// `MiB`, `GiB` are powers of 1024.
const UNITS: [(&str, u64); 6] = [
    ("KiB", 1 << 10),
    ("MiB", 1 << 20),
    ("GiB", 1 << 30),
    ("KB", 1_000),
    ("MB", 1_000_000),
    ("GB", 1_000_000_000),
];

/// The most digits after the point.
const MOST_DECIMALS: usize = 9;

/// A size as `parse` reads it, such as `10GB`.
pub fn text(bytes: u64) -> String {
    // The largest unit of which it is a whole number, those of 1000 first.
    let is_whole = |(_, unit): &&(&str, u64)| bytes >= *unit && bytes.is_multiple_of(*unit);
    match UNITS.iter().rev().find(is_whole) {
        Some((name, unit)) => format!("{}{name}", bytes / unit),
        None => format!("{}.{:03}KB", bytes / 1000, bytes % 1000),
    }
}

/// The number of bytes that `text` names. A part of a byte is dropped.
pub fn parse(text: &str) -> Result<u64, String> {
    let wrong = || {
        "a size is a number and one of KB, MB, GB, KiB, MiB, GiB, such as 1.5GB or 10MiB".to_owned()
    };
    let (number, unit) = UNITS
        .iter()
        .find_map(|&(name, bytes)| Some((text.strip_suffix(name)?, bytes)))
        .ok_or_else(wrong)?;
    let (whole, decimals) = match number.split_once('.') {
        Some((whole, decimals)) if !decimals.is_empty() => (whole, decimals),
        Some(_) => return Err(wrong()),
        None => (number, ""),
    };
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    if whole.is_empty() || !digits(whole) || !digits(decimals) || decimals.len() > MOST_DECIMALS {
        return Err(wrong());
    }
    let too_large = || "the size is too large".to_owned();
    let whole: u64 = whole.parse().map_err(|_| too_large())?;
    // At most nine digits times 2^30 fits into a u64.
    let part = decimals.parse::<u64>().unwrap_or(0) * unit / 10_u64.pow(decimals.len() as u32);
    whole
        .checked_mul(unit)
        .and_then(|bytes| bytes.checked_add(part))
        .ok_or_else(too_large)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_of_1000_and_of_1024() {
        assert_eq!(parse("7KB"), Ok(7_000));
        assert_eq!(parse("7MB"), Ok(7_000_000));
        assert_eq!(parse("7GB"), Ok(7_000_000_000));
        assert_eq!(parse("7KiB"), Ok(7 * 1024));
        assert_eq!(parse("7MiB"), Ok(7 * 1024 * 1024));
        assert_eq!(parse("1GiB"), Ok(1_073_741_824));
        assert_eq!(parse("1.5KB"), Ok(1_500));
        assert_eq!(parse("0.999999999GiB"), Ok(1_073_741_822));
        assert_eq!(parse("0KB"), Ok(0));
    }

    #[test]
    fn a_size_is_written_as_it_is_read() {
        assert_eq!(text(10_000_000_000), "10GB");
        assert_eq!(text(60_000_000), "60MB");
        assert_eq!(text(1 << 30), "1GiB");
        for bytes in [0, 1, 999, 1_000, 1_500_000, 1_234_567, 1 << 20, 1 << 31] {
            assert_eq!(parse(&text(bytes)), Ok(bytes), "{}", text(bytes));
        }
    }
}
