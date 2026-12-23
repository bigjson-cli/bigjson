//! `scan` against `serde_json` on generated texts, and the places of faults.

mod generated;

use bigjson_core::kind::ValueKind;
use bigjson_core::scan::{JsonError, JsonFault, decode_string, validate};
use generated::{deep_json, spaces};
use proptest::prelude::*;

fn cases(cases: u32) -> ProptestConfig {
    ProptestConfig {
        cases,
        ..ProptestConfig::default()
    }
}

/// Why `serde_json` refuses a text that the JSON standard allows, or `None`.
fn stricter_than_the_standard(error: &serde_json::Error) -> Option<&'static str> {
    let message = error.to_string();
    [
        // RFC 8259, section 6: a reader may limit the range of numbers, but
        // `1e999` is written as the grammar asks.
        "number out of range",
        // RFC 8259, section 8.2: the grammar allows a string with half a
        // surrogate pair, such as `"\ud800"`.
        "lone leading surrogate in hex escape",
        "unexpected end of hex escape",
    ]
    .into_iter()
    .find(|reason| message.starts_with(reason))
}

proptest! {
    #![proptest_config(cases(2_000))]

    #[test]
    fn agrees_with_serde_json(value in deep_json(), spaces in spaces()) {
        for text in [value.compact(), value.spaced(&spaces)] {
            prop_assert!(serde_json::from_str::<serde_json::Value>(&text).is_ok());
            let found = validate(text.as_bytes());
            prop_assert!(found.is_ok(), "{found:?}");
            let span = found.expect("it was just checked").span;
            prop_assert_eq!(&text[span.range()], text.trim_matches([' ', '\t', '\r', '\n']));
        }
    }
}

proptest! {
    #![proptest_config(cases(5_000))]

    #[test]
    fn agrees_with_serde_json_on_damaged_text(
        value in deep_json(),
        spaces in spaces(),
        at in any::<prop::sample::Index>(),
        damage in 0..3,
        byte in prop_oneof![
            any::<u8>(),
            prop::sample::select(br#"[]{},:"\0123456789+-.eEtfnuldD "#.to_vec()),
        ],
    ) {
        let mut text = value.spaced(&spaces).into_bytes();
        let at = at.index(text.len());
        match damage {
            0 => { text.remove(at); }
            1 => text.insert(at, byte),
            _ => text[at] = byte,
        }
        let ours = validate(&text);
        match serde_json::from_slice::<serde_json::Value>(&text) {
            Ok(_) => prop_assert!(ours.is_ok(), "{ours:?}"),
            Err(error) if ours.is_ok() => {
                prop_assert!(stricter_than_the_standard(&error).is_some(), "{error}");
            }
            Err(_) => {}
        }
    }
}

fn fault(text: &[u8]) -> (JsonFault, u64) {
    let JsonError { fault, offset } = validate(text).expect_err("it is broken");
    (fault, offset)
}

#[test]
fn each_fault_has_its_place() {
    assert_eq!(fault(b""), (JsonFault::Empty, 0));
    assert_eq!(fault(b"\"a\xff\""), (JsonFault::NotUtf8, 2));
    assert_eq!(fault(b"{\"a\":"), (JsonFault::Incomplete, 5));
    assert_eq!(fault(b"[1,]"), (JsonFault::Unexpected, 3));
    assert_eq!(fault(br#""\q""#), (JsonFault::Escape, 1));
    assert_eq!(fault(b"\"ab\n\""), (JsonFault::Control, 3));
    assert_eq!(fault(b"1 2"), (JsonFault::Trailing, 2));
}

#[test]
fn faults_at_the_borders_of_characters_and_words() {
    // Outside a string, bytes that are not UTF-8 win over the character.
    assert_eq!(fault(b"[\xff]"), (JsonFault::NotUtf8, 1));
    assert_eq!(fault("[é]".as_bytes()), (JsonFault::Unexpected, 1));
    assert_eq!(fault(b"1 \xc3"), (JsonFault::NotUtf8, 2));
    assert_eq!(fault("1 é".as_bytes()), (JsonFault::Trailing, 2));
    // A sequence that is broken off by a quote, one that is too long for its
    // character, and half a surrogate pair in UTF-8.
    assert_eq!(fault(b"\"a\xc3\""), (JsonFault::NotUtf8, 2));
    assert_eq!(fault(b"\"\xc0\x80\""), (JsonFault::NotUtf8, 1));
    assert_eq!(fault(b"\"\xed\xa0\x80\""), (JsonFault::NotUtf8, 1));
    // More text could complete the character, the escape or the word.
    assert_eq!(fault(b"\"a\xc3"), (JsonFault::Incomplete, 3));
    assert_eq!(fault(br#""\u00"#), (JsonFault::Incomplete, 5));
    assert_eq!(fault(b"[tru"), (JsonFault::Incomplete, 4));
    assert_eq!(fault(b"-"), (JsonFault::Incomplete, 1));
    assert_eq!(fault(br#""\u00x0""#), (JsonFault::Escape, 1));
    assert_eq!(fault(b"[trux]"), (JsonFault::Unexpected, 4));
    assert_eq!(fault(b"True"), (JsonFault::Unexpected, 0));
    assert_eq!(fault(b"truex"), (JsonFault::Unexpected, 4));
    assert_eq!(fault(b"[1}"), (JsonFault::Unexpected, 2));
    assert_eq!(fault(b"{1:2}"), (JsonFault::Unexpected, 1));
    assert_eq!(fault(b"{\"a\" 2}"), (JsonFault::Unexpected, 5));
}

#[test]
fn half_a_surrogate_is_valid() {
    let text = br#""\ud800""#;
    assert!(validate(text).is_ok());
    assert_eq!(decode_string(text), "\u{fffd}");
}

#[test]
fn escapes_are_decoded() {
    assert_eq!(
        decode_string(br#""\"\\\/\b\f\n\r\t\u00e9""#),
        "\"\\/\u{8}\u{c}\n\r\té"
    );
    // A pair, a low half alone, a high half before another character.
    assert_eq!(decode_string(br#""\uD83D\ude00""#), "😀");
    assert_eq!(decode_string(br#""\ude00x""#), "\u{fffd}x");
    assert_eq!(decode_string(br#""\ud83d\u0041""#), "\u{fffd}A");
    assert_eq!(decode_string(br#""\ud83d\ud83d\ude00""#), "\u{fffd}😀");
    assert!(matches!(
        decode_string("\"é\"".as_bytes()),
        std::borrow::Cow::Borrowed("é")
    ));
}

#[test]
fn deep_nesting_needs_no_stack() {
    let run = || {
        let depth = 10_000_000;
        let mut text = vec![b'['; depth];
        text.resize(2 * depth, b']');
        validate(&text).map(|value| value.kind)
    };
    let thread = std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(run)
        .expect("a thread starts");
    assert_eq!(thread.join().expect("no crash"), Ok(ValueKind::Array));
}

#[test]
fn numbers_follow_the_standard() {
    for text in ["-0", "1e400", "0.5", "1E+2", "-1.0e-2"] {
        assert!(validate(text.as_bytes()).is_ok(), "{text}");
    }
    assert_eq!(fault(b"01"), (JsonFault::Unexpected, 1));
    assert_eq!(fault(b".5"), (JsonFault::Unexpected, 0));
    assert_eq!(fault(b"5."), (JsonFault::Incomplete, 2));
    assert_eq!(fault(b"[5.]"), (JsonFault::Unexpected, 3));
    assert_eq!(fault(b"+1"), (JsonFault::Unexpected, 0));
    assert_eq!(fault(b"0x1"), (JsonFault::Unexpected, 1));
}
