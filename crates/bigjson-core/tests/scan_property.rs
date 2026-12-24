//! `scan` against `serde_json` on generated texts, and the places of faults.

mod generated;

use bigjson_core::kind::ValueKind;
use bigjson_core::limits::ONE_LINE_MAX_BYTES;
use bigjson_core::path::PathStep;
use bigjson_core::scan::{
    Child, JsonError, JsonFault, Picker, Spacing, Value, children, decode_string, one_line,
    validate,
};
use bigjson_core::span::Span;
use generated::{Json, container, decoded, deep_json, json, spaces};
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

fn key(name: &str) -> PathStep {
    PathStep::Key(name.to_owned())
}

/// The value at a path, by the rules of `Picker`. `serde_json` too keeps the
/// last of two members with the same name.
fn at_path<'a>(value: &'a serde_json::Value, path: &[PathStep]) -> Option<&'a serde_json::Value> {
    path.iter().try_fold(value, |value, step| match step {
        PathStep::Key(name) => value.as_object()?.get(name),
        PathStep::Position(position) => value.as_array()?.get(usize::try_from(*position).ok()?),
    })
}

/// A path that follows the value where it can. `choices` decide which way.
fn path_into(value: &Json, choices: &[(u8, bool)]) -> Vec<PathStep> {
    let nothing = Json::Scalar("null".to_owned());
    let mut value = value;
    let mut path = Vec::new();
    for &(choice, exists) in choices {
        let choice = usize::from(choice);
        match value {
            Json::List(items) if exists && !items.is_empty() => {
                let position = choice % items.len();
                path.push(PathStep::Position(position as u64));
                value = &items[position];
            }
            Json::Object(members) if exists && !members.is_empty() => {
                let (name, inner) = &members[choice % members.len()];
                path.push(key(&decoded(name)));
                value = inner;
            }
            _ => {
                path.push(if choice % 2 == 0 {
                    PathStep::Position(choice as u64)
                } else {
                    key("a")
                });
                value = &nothing;
            }
        }
    }
    path
}

/// Names that repeat often, some of them with escapes, and what they stand for.
const NAMES: [(&str, &str); 9] = [
    ("a", "a"),
    ("\\u0061", "a"),
    ("b", "b"),
    ("aa", "aa"),
    ("a\\u0061", "aa"),
    ("a name", "a name"),
    ("a\\u0020name", "a name"),
    ("\\\\u0061", "\\u0061"),
    ("é", "é"),
];

/// The text of an object with up to `levels` levels of objects and arrays.
fn object(levels: u32) -> impl Strategy<Value = String> {
    let scalar = prop::sample::select(vec!["1", "\"a\"", "null", "{}", "[]", "\"]}\\\"\""]);
    let inner = scalar.prop_map(str::to_owned).prop_recursive(levels - 1, 40, 6, |inner| {
        prop_oneof![
            3 => members(inner.clone()),
            1 => prop::collection::vec(inner, 0..4).prop_map(|items| format!("[{}]", items.join(" , "))),
        ]
    });
    members(inner)
}

fn members(value: impl Strategy<Value = String>) -> impl Strategy<Value = String> {
    let member = (prop::sample::select(&NAMES[..]), value)
        .prop_map(|((written, _), value)| format!("\"{written}\": {value}"));
    prop::collection::vec(member, 0..8).prop_map(|members| format!("{{{}}}", members.join(",")))
}

fn small_step() -> impl Strategy<Value = PathStep> {
    prop_oneof![
        4 => prop::sample::select(&NAMES[..]).prop_map(|(_, name)| key(name)),
        1 => (0_u64..4).prop_map(PathStep::Position),
    ]
}

/// The value at a path, found with [`children`] level by level.
fn plain_search(text: &[u8], path: &[PathStep]) -> Option<Value> {
    path.iter()
        .try_fold(validate(text).expect("it is valid"), |value, step| {
            let start = value.span.start;
            let inner = &text[value.span.range()];
            let mut children = children(inner).map(|child| child.expect("it is valid"));
            let child = match step {
                PathStep::Key(name) => children
                    .filter(|child| {
                        child
                            .key
                            .is_some_and(|key| decode_string(&inner[key.range()]) == *name)
                    })
                    .last(),
                PathStep::Position(at) if value.kind == ValueKind::Array => {
                    children.nth(usize::try_from(*at).expect("it is small"))
                }
                PathStep::Position(_) => None,
            }?;
            let span = Span::new(child.value.span.start + start, child.value.span.end + start);
            Some(Value {
                span,
                kind: child.value.kind,
            })
        })
}

fn text_of(text: &str, value: Value) -> &str {
    &text[value.span.range()]
}

proptest! {
    #[test]
    fn picking_equals_reading_the_value(
        value in prop_oneof![container(), json()],
        spaces in spaces(),
        choices in prop::collection::vec(
            prop::collection::vec((any::<u8>(), prop::bool::weighted(0.9)), 0..5),
            0..=5,
        ),
    ) {
        let text = value.spaced(&spaces);
        let parsed = value.parsed();
        let paths: Vec<_> = choices.iter().map(|choices| path_into(&value, choices)).collect();
        let mut found = vec![None; 3];
        Picker::new(&paths).pick(text.as_bytes(), &mut found).expect("it is valid");
        prop_assert_eq!(found.len(), paths.len());
        for (path, found) in paths.iter().zip(found) {
            let found: Option<serde_json::Value> = found
                .map(|value| serde_json::from_str(text_of(&text, value)).expect("it is valid"));
            prop_assert_eq!(found.as_ref(), at_path(&parsed, path), "{:?}", path);
        }
    }

    #[test]
    fn picking_equals_a_plain_search(
        text in object(3),
        paths in prop::collection::vec(prop::collection::vec(small_step(), 0..4), 0..20),
        many in any::<bool>(),
    ) {
        // With many names at one place, they are looked up in another way.
        let others = (0..if many { 50 } else { 0 }).map(|at| vec![key(&format!("other {at}"))]);
        let paths: Vec<_> = paths.into_iter().chain(others).collect();
        let mut found = Vec::new();
        Picker::new(&paths).pick(text.as_bytes(), &mut found).expect("it is valid");
        let expected: Vec<_> = paths.iter().map(|path| plain_search(text.as_bytes(), path)).collect();
        prop_assert_eq!(found, expected, "{:?}", paths);
    }

    #[test]
    fn children_cover_the_text(value in container(), spaces in spaces()) {
        let text = value.spaced(&spaces);
        let found: Vec<Child> = children(text.as_bytes())
            .collect::<Result<_, _>>()
            .expect("it is valid");
        // Written without white space, each child is what the tree holds, and
        // between two children nothing but white space, `,` and `:` is left.
        let expected: Vec<(Option<&str>, &Json)> = match &value {
            Json::List(items) => items.iter().map(|item| (None, item)).collect(),
            Json::Object(members) => members
                .iter()
                .map(|(name, value)| (Some(name.as_str()), value))
                .collect(),
            Json::Scalar(_) => unreachable!("it is a container"),
        };
        prop_assert_eq!(found.len(), expected.len());
        let mut between = String::new();
        let mut end = 0;
        for (child, (name, value)) in found.iter().zip(expected) {
            prop_assert_eq!(child.key.map(|key| &text[key.range()]), name);
            let written = text_of(&text, child.value);
            prop_assert_eq!(validate(written.as_bytes()).map(|value| value.kind), Ok(child.value.kind));
            prop_assert_eq!(
                serde_json::from_str::<serde_json::Value>(written).expect("it is valid"),
                value.parsed()
            );
            for span in child.key.into_iter().chain([child.value.span]) {
                between.push_str(&text[end..span.range().start]);
                end = span.range().end;
            }
        }
        between.push_str(&text[end..]);
        prop_assert!(between.chars().all(|c| "[]{},: \t\r\n".contains(c)), "{between}");
    }

    #[test]
    fn one_line_equals_compact_json(value in json(), spaces in spaces()) {
        let compact = value.compact();
        prop_assume!(compact.len() as u64 <= ONE_LINE_MAX_BYTES);
        let line = one_line(value.spaced(&spaces).as_bytes(), Spacing::Remove);
        prop_assert_eq!(line.text, compact);
        prop_assert!(!line.cut);
    }

    #[test]
    fn a_one_line_text_never_breaks_the_rules(
        bytes in prop::collection::vec(
            prop_oneof![any::<u8>(), prop::sample::select(b"\"\\ \r\n\xc3".to_vec())],
            0..6_000,
        ),
        remove in any::<bool>(),
    ) {
        let spacing = if remove { Spacing::Remove } else { Spacing::Keep };
        let line = one_line(&bytes, spacing);
        prop_assert!(line.text.len() as u64 <= ONE_LINE_MAX_BYTES);
        prop_assert!(!line.text.contains(['\n', '\r']));
        if !remove {
            let whole = String::from_utf8_lossy(&bytes)
                .replace("\r\n", " ")
                .replace(['\n', '\r'], " ");
            prop_assert!(whole.starts_with(&line.text));
            let left_out = &whole[line.text.len()..];
            prop_assert_eq!(line.cut, !left_out.trim_matches([' ', '\t']).is_empty());
        }
    }
}

#[test]
fn the_last_of_two_names_counts() {
    let mut found = Vec::new();
    let picker = Picker::new(&[vec![key("a"), key("b")], vec![key("a")]]);
    let text = r#"{"a":{"b":1},"a":2}"#;
    picker
        .pick(text.as_bytes(), &mut found)
        .expect("it is valid");
    assert_eq!(found[0], None);
    assert_eq!(found[1].map(|value| text_of(text, value)), Some("2"));
}

#[test]
fn names_are_compared_decoded() {
    let mut found = Vec::new();
    let text = r#"{"\u0061":1}"#;
    Picker::new(&[vec![key("a")]])
        .pick(text.as_bytes(), &mut found)
        .expect("it is valid");
    assert_eq!(found[0].map(|value| text_of(text, value)), Some("1"));
}

#[test]
fn children_end_with_the_fault() {
    let mut children = children(b"[1, 2 x]");
    let spans: Vec<_> = children
        .by_ref()
        .take(2)
        .map(|child| child.expect("it comes before the fault").value.span.start)
        .collect();
    assert_eq!(spans, [1, 4]);
    let error = JsonError {
        fault: JsonFault::Unexpected,
        offset: 6,
    };
    assert_eq!(children.next(), Some(Err(error)));
    assert_eq!(children.next(), None);
}

#[test]
fn a_value_without_children_is_checked_too() {
    let faults = |text: &[u8]| {
        children(text)
            .map(|child| child.err().map(|error| error.fault))
            .collect::<Vec<_>>()
    };
    assert_eq!(faults(b"5 x"), [Some(JsonFault::Trailing)]);
    assert_eq!(faults(b"[1] x"), [None, Some(JsonFault::Trailing)]);
    assert_eq!(faults(b""), [Some(JsonFault::Empty)]);
}

#[test]
fn one_line_is_cut_between_characters() {
    let text = format!("\"{}\"", "é".repeat(5_000));
    let line = one_line(text.as_bytes(), Spacing::Remove);
    assert!(line.text.len() as u64 <= ONE_LINE_MAX_BYTES);
    assert!(text.starts_with(&line.text));
    assert!(line.cut);
    // White space that is left out at the end is no cut.
    let full = "x".repeat(ONE_LINE_MAX_BYTES as usize);
    for spacing in [Spacing::Remove, Spacing::Keep] {
        assert!(!one_line(format!("{full} \n ").as_bytes(), spacing).cut);
        assert!(one_line(format!("{full} \n x").as_bytes(), spacing).cut);
    }
}
