//! How a caller uses `formats`.

use bigjson_core::formats::{Format, day_exists};

#[test]
#[ignore = "package 1c"]
fn test_a_text() {
    let fits = [
        (Format::Email, "ada@example.com"),
        (Format::Uuid, "00000000-0000-0000-0000-00000000000A"),
        (Format::DateTime, "2026-12-15T08:30:60Z"),
        (Format::Date, "2028-02-29"),
        (Format::Ipv4, "255.0.10.1"),
        (Format::Url, "https://example.com/a"),
        (Format::Int, "+05"),
        (Format::Numeric, ".5e3"),
    ];
    for (format, text) in fits {
        assert!(format.matches(text), "{} {text}", format.name());
        assert!(!format.matches(""), "{} and the empty text", format.name());
        assert!(
            !format.matches(&format!("{text}\n")),
            "the whole text must fit"
        );
    }
    let does_not_fit = [
        (Format::Email, "ada@example"),
        (Format::DateTime, "2026-12-15T08:30Z"),
        (Format::DateTime, "2026-12-15T08:30:00+24:00"),
        (Format::Date, "2026-02-29"),
        (Format::Ipv4, "01.2.3.4"),
        (Format::Int, "٣"),
    ];
    for (format, text) in does_not_fit {
        assert!(!format.matches(text), "{} {text}", format.name());
    }
}

#[test]
#[ignore = "package 1c"]
fn test_a_day() {
    assert!(day_exists(2000, 2, 29));
    assert!(!day_exists(1900, 2, 29));
    assert!(day_exists(2026, 12, 31));
    assert!(!day_exists(2026, 13, 1));
    assert!(!day_exists(2026, 4, 31));
    assert!(!day_exists(2026, 4, 0));
}
