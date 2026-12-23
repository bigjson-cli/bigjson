//! JSON text, written as `JSON.stringify` writes it.

use std::fmt::Write;

/// Appends `value` as a JSON string, with its quotes.
pub fn push_str(out: &mut String, value: &str) {
    out.push('"');
    push_escaped(out, value);
    out.push('"');
}

/// Appends the inside of a JSON string. Only `"`, `\` and the control
/// characters below U+0020 are escaped; all other characters stay as they are.
pub fn push_escaped(out: &mut String, value: &str) {
    let mut plain = 0;
    for (at, byte) in value.bytes().enumerate() {
        if byte >= 0x20 && byte != b'"' && byte != b'\\' {
            continue;
        }
        out.push_str(&value[plain..at]);
        plain = at + 1;
        match byte {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            0x08 => out.push_str("\\b"),
            0x0c => out.push_str("\\f"),
            _ => {
                // Writing to a String cannot fail.
                let _ = write!(out, "\\u{byte:04x}");
            }
        }
    }
    out.push_str(&value[plain..]);
}

/// Appends a whole number.
pub fn push_int(out: &mut String, value: i64) {
    let _ = write!(out, "{value}");
}

/// Appends a number that may have decimals. Rust and JavaScript both print the
/// shortest digits that give the same number back. They differ only for -0 and
/// for values outside 1e-6 to 1e21, which the recipe does not make.
pub fn push_number(out: &mut String, value: f64) {
    if !value.is_finite() {
        out.push_str("null");
    } else if value == 0.0 {
        out.push('0');
    } else {
        debug_assert!((1e-6..1e21).contains(&value.abs()));
        let _ = write!(out, "{value}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(write: impl FnOnce(&mut String)) -> String {
        let mut out = String::new();
        write(&mut out);
        out
    }

    #[test]
    fn strings_are_escaped_and_other_characters_are_kept() {
        let value = "a\"b\\c\n\r\t\u{8}\u{c}\u{1}\u{1f}\u{7f}é/ Hà Nội";
        let got = text(|out| push_str(out, value));
        assert_eq!(
            got,
            "\"a\\\"b\\\\c\\n\\r\\t\\b\\f\\u0001\\u001f\u{7f}é/ Hà Nội\""
        );
        assert_eq!(serde_json::from_str::<String>(&got).unwrap(), value);
        assert_eq!(text(|out| push_str(out, "")), "\"\"");
    }

    #[test]
    fn numbers_look_as_in_javascript() {
        let number = |value| text(|out| push_number(out, value));
        assert_eq!(number(89.0), "89");
        assert_eq!(number(29.9), "29.9");
        assert_eq!(number(29.9 * 3.0), "89.69999999999999");
        assert_eq!(number(0.0), "0");
        assert_eq!(number(-0.0), "0");
        assert_eq!(number(f64::NAN), "null");
        assert_eq!(text(|out| push_int(out, -42)), "-42");
    }
}
