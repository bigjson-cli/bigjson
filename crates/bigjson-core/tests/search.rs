//! The search of the page: a link of a chain that is no condition.

use bigjson_core::cond::{
    ChainError, Condition, Content, Highlight, Link, MetaField, Subject, TextSpan, compile,
    compile_chain,
};
use bigjson_core::error::ErrorCode;
use bigjson_core::limits::{KIB, TESTED_RECORD_MAX_BYTES};
use bigjson_core::truth::Truth;
use proptest::prelude::*;
use proptest::sample::select;

fn search(text: &str) -> Link<'_> {
    Link {
        text,
        is_rest: false,
        is_search: true,
        search_in: None,
    }
}

fn filter(text: &str) -> Link<'_> {
    Link {
        text,
        is_rest: false,
        is_search: false,
        search_in: None,
    }
}

fn chain(links: &[Link<'_>]) -> Condition {
    compile_chain(links).unwrap_or_else(|error| panic!("{links:?}: {error}"))
}

fn test(condition: &Condition, record: &[u8]) -> Truth {
    let truth = condition.test(&Subject {
        content: Content::Text(record),
        number: Some(1),
        key: None,
    });
    assert!(!(condition.cannot_match(record) && truth == Truth::True));
    truth
}

#[test]
fn the_search_reads_as_the_user_does() {
    for (text, record, is_found) in [
        ("TIMED", r#"{"msg":"it timed out"}"#, true),
        ("it TIMED", r#"{"msg":"it timed out"}"#, true),
        // It is no regular expression, and no condition.
        ("a.c", r#"{"a":"abc"}"#, false),
        ("a.c", r#"{"a":"xA.Cx"}"#, true),
        ("(a|b)*", r#"{"a":"(a|b)*"}"#, true),
        ("a # b", r#"{"a":"a # b"}"#, true),
        ("msg == 1", r#"{"msg":1}"#, false),
        ("/x/", r#"{"a":"x"}"#, false),
        ("/x/", r#"{"a":"\/x/"}"#, true),
        // With the escapes read.
        ("é", r#"{"a":"\u00e9"}"#, true),
        ("É", r#"{"a":"\u00E9"}"#, true),
        ("é", r#"{"a":"É"}"#, true),
        ("caf\u{e9} 😀!", r#"{"a":"Caf\u00e9 \ud83d\ude00!"}"#, true),
        ("a\nb", r#"{"a":"a\nb"}"#, true),
        ("a\tB", r#"{"a":"a\tb"}"#, true),
        ("\u{8}\u{c}\r", r#"{"a":"\b\f\r"}"#, true),
        ("say \"hi\"", r#"{"a":"say \"hi\""}"#, true),
        (r"C:\new", r#"{"a":"C:\\new"}"#, true),
        ("\u{fffd}x", r#"{"a":"\ud83dx"}"#, true),
        // As it is written.
        (r"a\nb", r#"{"a":"a\nb"}"#, true),
        (r"\u00E9", r#"{"a":"\u00e9"}"#, true),
        (r"C:\\new", r#"{"a":"C:\\new"}"#, true),
        // Not across the two: each text is looked through by itself.
        ("\\n\u{e9}", r#"{"a":"\n\u00e9"}"#, false),
        // Numbers, names, signs.
        ("12", r#"{"n":1234}"#, true),
        ("USER", r#"{"user_id":1}"#, true),
        (r#""n":1"#, r#"{"n":12}"#, true),
        ("n: 1", r#"{"n":1}"#, false),
        ("true", r#"{"ok":true}"#, true),
        // Blanks count.
        ("a  b", r#"{"a":"a b"}"#, false),
        (" b", r#"{"a":"ab"}"#, false),
        // Letter by letter.
        ("ß", r#"{"a":"SS"}"#, false),
        ("STRASSE", r#"{"a":"straße"}"#, false),
        // Records that are not valid.
        ("panic", "Panic: at main.rs", true),
        ("é", r#"{"a":"\u00e9"#, true),
        ("e", "", false),
        ("\u{fffd}", "", false),
    ] {
        let found = test(&chain(&[search(text)]), record.as_bytes());
        assert_eq!(found, Truth::from(is_found), "{text:?} in {record}");
    }
    // Not UTF-8.
    let odd = chain(&[search("x\u{fffd}Y")]);
    assert_eq!(test(&odd, b"{\"a\":\"x\xffy\"}"), Truth::True);
}

/// A record that is a text keeps its quotes, and what is no escape is left alone.
#[test]
fn only_escapes_are_read() {
    for (text, record, is_found) in [
        ("\"a\nb\"", r#""a\nb""#, true),
        ("\"\n", r#""\n""#, true),
        ("\n\"", r#""\n""#, true),
        // Too few digits, or none.
        ("\\u12\n", r"\u12\n", true),
        ("\\users\n", r"\users\n", true),
        ("\\u12é4\n", r"\u12é4\n", true),
        ("\\u+123\n", r"\u+123\n", true),
        // Another character behind the sign.
        ("aqb", r"a\qb", true),
        ("aéb", r"a\éb", true),
        ("Ã", r"a\éb", false),
        ("a😀\n", r"a\😀\n", true),
        // The sign at the end, and two of them.
        ("\n\\", r"\n\", true),
        (r"a\nb", r"a\\nb", true),
        ("a\\\nb", r"a\\\nb", true),
        // Halves of pairs: two, then one that is whole.
        (
            "\u{fffd}\u{fffd}😀\u{fffd}",
            r"\ud83d\ud83d\ud83d\ude00\ude00",
            true,
        ),
        ("\u{fffd}\n\u{fffd}", r"\ud83d\n\ude00", true),
    ] {
        let found = test(&chain(&[search(text)]), record.as_bytes());
        assert_eq!(found, Truth::from(is_found), "{text:?} in {record}");
    }
}

/// Texts in which something is found often, and signs that a pattern would read.
fn pieces() -> impl Strategy<Value = String> {
    let piece = select(vec![
        "a", "B", "b", "é", "É", "x", "1", "2", ".", "*", "(", "[", "|", "^", "$", "#", " ", "-",
        "😀", "ß", "K", "\u{212a}", "\"", ":", ",", "/",
    ]);
    prop::collection::vec(piece, 1..4).prop_map(|pieces| pieces.concat())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn a_search_and_a_filter_are_one_and(
        text in pieces(),
        values in prop::collection::vec(prop::collection::vec(pieces(), 1..6), 1..8),
        condition in select(vec![
            "a == 1 or b", "$bytes > 12", "exists(b)", "\"b\"", "not (a matches /x/)", "$valid",
            "a contains \"b\" or b == null",
        ]),
        is_broken in any::<bool>(),
    ) {
        let pattern: String = text
            .chars()
            .flat_map(|character| {
                let is_sign = character.is_ascii_punctuation();
                is_sign.then_some('\\').into_iter().chain([character])
            })
            .collect();
        let as_one = compile(&format!("/{pattern}/i and ({condition})")).expect("it compiles");
        let both = chain(&[search(&text), filter(condition)]);
        let turned = chain(&[filter(condition), search(&text)]);
        for value in values {
            let value: String = value.concat().replace('"', "'");
            let end = if is_broken { "" } else { "}" };
            for record in [
                format!("{{\"a\":\"{value}\"{end}"),
                format!("{{\"b\":\"{value}\",\"a\":1{end}"),
                format!("{{\"{value}\":[]{end}"),
            ] {
                let expected = test(&as_one, record.as_bytes());
                prop_assert_eq!(test(&both, record.as_bytes()), expected, "{:?} {}", text, record);
                prop_assert_eq!(test(&turned, record.as_bytes()), expected, "{:?} {}", text, record);
            }
        }
    }

    /// Whatever stands on the screen is found by itself, in any letter case, in each way
    /// to write it.
    #[test]
    fn a_text_is_found_however_it_is_written(
        text in "[ -~é😀Ω\n\t]{1,12}",
        ways in prop::collection::vec(0..3_u8, 12),
    ) {
        let mut written = String::from("{\"a\":\"");
        for (character, way) in text.chars().zip(ways.iter().cycle()) {
            let needs = character < ' ' || matches!(character, '"' | '\\');
            if *way == 0 || needs {
                for unit in character.encode_utf16(&mut [0; 2]) {
                    written += &format!("\\u{unit:04x}");
                }
            } else {
                written.push(character);
            }
        }
        written += "\"}";
        let value: serde_json::Value = serde_json::from_str(&written).expect("JSON");
        prop_assert_eq!(value["a"].as_str(), Some(&*text));
        for text in [text.to_uppercase(), text.to_lowercase(), text] {
            let found = test(&chain(&[search(&text)]), written.as_bytes());
            prop_assert_eq!(found, Truth::True, "{:?} in {}", text, written);
        }
    }
}

#[test]
fn a_record_that_is_too_large() {
    let subject = Subject {
        content: Content::TooLarge {
            bytes: TESTED_RECORD_MAX_BYTES + 1,
        },
        number: Some(1),
        key: None,
    };
    let truth = |links: &[Link<'_>]| chain(links).test(&subject);
    assert_eq!(truth(&[search("x")]), Truth::Unknown);
    assert_eq!(truth(&[search("x"), filter("$line == 1")]), Truth::Unknown);
    assert_eq!(truth(&[search("x"), filter("$line == 2")]), Truth::False);
}

/// A member of an object, tested with its key.
fn test_member(links: &[Link<'_>], key: &str, content: Content<'_>) -> Truth {
    let condition = chain(links);
    let truth = condition.test(&Subject {
        content,
        number: Some(1),
        key: Some(key),
    });
    if let Content::Text(value) = content {
        assert!(!(condition.cannot_match(value) && truth == Truth::True));
    }
    truth
}

/// The key is here as `$key` has it, with its escapes read.
#[test]
fn a_member_is_found_by_its_key_or_its_value() {
    for (text, key, value, is_found) in [
        ("ORDER", "my orders", "1", true),
        ("order", "x", r#"{"Order":1}"#, true),
        ("order", "order", r#""order""#, true),
        ("order", "x", "1", false),
        ("order", "", "1", false),
        ("order", "", r#""order""#, true),
        // Each on its own.
        ("ab", "a", "b", false),
        ("a1", "a", "1", false),
        ("\"a\"", "a", "1", false),
        ("a\":1", "a", "1", false),
        // Its escapes are read once, and never again.
        ("a\nb", "a\nb", "1", true),
        (r"a\nb", r"a\nb", "1", true),
        ("a\nb", r"a\nb", "1", false),
        (r"\u00e9", "é", "1", false),
        // Any letter case, letter by letter.
        ("É", "café", "1", true),
        ("ΟΔΟΣ", "η οδος", "1", true),
        ("οδοσ", "ΟΔΟς", "1", true),
        ("I", "istanbul", "1", true),
        ("i", "İstanbul", "1", false),
        ("İ", "istanbul", "1", false),
        ("I", "ırmak", "1", false),
        ("STRASSE", "straße", "1", false),
        // A value that is broken or empty.
        ("order", "orders", "[1,", true),
        ("order", "orders", "", true),
        ("order", "x", "[1,", false),
        // It is no regular expression, and blanks count.
        ("a.c", "abc", "1", false),
        (" b", "a b", "1", true),
        (" b", "ab", "1", false),
    ] {
        let found = test_member(&[search(text)], key, Content::Text(value.as_bytes()));
        assert_eq!(found, Truth::from(is_found), "{text:?} in {key:?}: {value}");
    }
}

/// Only the search looks at the key. A text of a filter does not.
#[test]
fn several_links_on_a_member() {
    let value = Content::Text(br#"{"a":1,"b":"two"}"#);
    let truth = |links: &[Link<'_>]| test_member(links, "Orders", value);
    for (links, is_found) in [
        (&[search("order"), filter("a == 1")][..], true),
        (&[filter("a == 1"), search("order")], true),
        (&[search("order"), filter("a == 2")], false),
        (&[search("order"), search("TWO")], true),
        (&[search("order"), search("three")], false),
        (&[search("order"), filter("\"two\"")], true),
        (&[search("order"), filter("\"Orders\"")], false),
        (&[search("order"), filter("$key == \"Orders\"")], true),
        (
            &[search("order"), filter("$raw contains \"Orders\"")],
            false,
        ),
    ] {
        assert_eq!(truth(links), Truth::from(is_found), "{links:?}");
    }
    let rest = Link {
        is_rest: true,
        ..filter("a == 2")
    };
    assert_eq!(truth(&[search("order"), rest]), Truth::True);
}

/// Its key is known, and its value is not.
#[test]
fn a_member_that_is_too_large() {
    let large = Content::TooLarge {
        bytes: TESTED_RECORD_MAX_BYTES + 1,
    };
    let truth = |links: &[Link<'_>]| test_member(links, "records", large);
    for (links, expected) in [
        (&[search("RECORD")][..], Truth::True),
        (&[search("meta")], Truth::Unknown),
        (&[search("record"), filter("$line == 1")], Truth::True),
        (&[search("record"), filter("$line == 2")], Truth::False),
        (&[search("record"), filter("a == 1")], Truth::Unknown),
        (&[search("record"), search("meta")], Truth::Unknown),
        (&[search("meta"), filter("$key == \"x\"")], Truth::False),
        // As before for a filter.
        (&[filter("\"record\"")], Truth::Unknown),
    ] {
        assert_eq!(truth(links), expected, "{links:?}");
    }
}

#[test]
fn the_marks_of_both() {
    let text = |text: &str, ignore_case| Highlight::Text {
        text: text.to_owned(),
        ignore_case,
    };
    let contains = "msg contains \"x\"";
    let both = [text("Q.", true), text("x", false)];
    assert_eq!(chain(&[search("Q."), filter(contains)]).highlights(), both);
    // The search comes first wherever it stands, and once.
    assert_eq!(
        chain(&[filter(contains), search("Q.")]).highlights(),
        &both[..1]
    );
    assert_eq!(chain(&[search("Q.")]).highlights(), &both[..1]);
    // Those of a link between them are left out, as before.
    let three = [search("Q."), filter("\"no\""), filter(contains)];
    assert_eq!(chain(&three).highlights(), both);
}

#[test]
fn a_search_reads_the_text_of_the_record_and_its_key() {
    let condition = chain(&[search("x")]);
    assert_eq!(condition.reads().meta, [MetaField::Raw, MetaField::Key]);
    assert!(condition.reads().fields.is_empty());
    // It needs no valid record, and does not ask whether it is one.
    let tested = condition
        .test_within(
            &Subject {
                content: Content::Text(b"{x"),
                number: None,
                key: None,
            },
            &bigjson_core::cancel::Cancel::new(),
        )
        .expect("nothing stops it");
    assert_eq!((tested.truth, tested.valid), (Truth::True, None));
}

#[test]
fn a_long_search_is_refused() {
    let longest = 256 * usize::try_from(KIB).expect("it is small");
    // Digits have no other case. A record that holds all of it takes minutes in a debug build.
    let mut text = "7".repeat(longest);
    assert_eq!(test(&chain(&[search(&text)]), b"[7]"), Truth::False);
    text.push('7');
    let refused = compile_chain(&[filter("a"), search(&text)]).err();
    let ChainError { link, error } = refused.expect("it is too long");
    let of_a_pattern = compile(&format!("/{text}/")).err().expect("it is too long");
    assert_eq!(link, 1);
    assert_eq!(error.to_string(), of_a_pattern.to_string());
    assert_eq!(error.code(), ErrorCode::Regex);
    assert_eq!(error.span(), TextSpan { start: 0, end: 0 });
}

/// The limit for regular expressions is that of the filter alone.
#[test]
fn a_search_takes_no_place_of_an_expression() {
    let most = vec!["a matches /x/"; 100].join(" or ");
    let condition = chain(&[search("x"), filter(&most)]);
    assert_eq!(test(&condition, br#"{"a":"x"}"#), Truth::True);
}
