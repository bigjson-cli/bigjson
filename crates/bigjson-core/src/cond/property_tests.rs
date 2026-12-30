//! Property tests of the whole engine, with the stand-in for the other modules.

use proptest::prelude::*;

use super::eval;
use super::outside::{Core, Outside};
use super::pattern::COMPILED;
use super::plain::{LINE, Sample, fixed_samples, samples};
use super::stand_in::StandIn;
use super::{Content, Subject, analyze, analyze_with, compile, facts, parse, program};
use crate::cancel::Cancel;
use crate::kind::ContainerKind;
use crate::path::{FieldPath, FieldStep};
use crate::profile::{Field, Profile, Scalar, SeenType, SeenValue};
use crate::truth::Truth;

fn check(sample: &Sample) -> Result<(), TestCaseError> {
    let tree = parse::<StandIn>(&sample.condition);
    prop_assert!(tree.is_ok(), "{}: {:?}", sample.condition, tree.err());
    let program = program::program::<StandIn>(&tree.expect("it compiles"));
    let subject = Subject {
        content: Content::Text(sample.record.as_bytes()),
        number: Some(LINE),
        key: None,
    };
    let found = eval::test::<StandIn>(&program, &subject, &Cancel::new());
    let found = found.expect("it goes on").truth;
    let expected = sample.expected.map_or(Truth::Unknown, Truth::from);
    prop_assert_eq!(found, expected, "{} on {}", sample.condition, sample.record);
    Ok(())
}

#[test]
fn the_fixed_samples_equal_a_plain_evaluation() {
    for sample in fixed_samples() {
        check(&sample).unwrap_or_else(|error| panic!("{error}"));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn equals_a_plain_evaluation(sample in samples()) {
        check(&sample)?;
    }
}

/// The text of a value, written in ways that the plain evaluator does not write.
fn odd_values() -> impl Strategy<Value = String> {
    let scalar = prop::sample::select(
        &[
            "null",
            "true",
            "false",
            "0",
            "-0",
            "1",
            "1.0",
            "1E0",
            "10e-1",
            "-2.50",
            "9007199254740993",
            "18446744073709551615",
            "1e400",
            "-1e-400",
            "\"\"",
            "\"a\"",
            "\"\\u0061\"",
            "\"\\u00e9\\ud83d\\ude00\"",
            "\"é😀\"",
            "\"\\ud800\"",
            "\"\\udc00\\ud800\\ud83d\\ude00\\ud83d\\u0061\"",
            "\"\u{fffd}\"",
            "\"\\\\u0061\"",
            "\"\\/\\b\\f\\n\\r\\t\\\"\"",
            "\"]},:[{\"",
            "\"2026-12-15\"",
            "\" [1, 2] \"",
        ][..],
    );
    let name = prop::sample::select(
        &[
            "\"a\"",
            "\"\\u0061\"",
            "\"b\"",
            "\"\\u0062\"",
            "\"c\"",
            "\"a b\"",
            "\"a\\u0020b\"",
            "\"a\\\\\"",
            "\"A\"",
            "\"\"",
        ][..],
    );
    let space = || prop::sample::select(&["", "", "", " ", "\t", "\r\n", "  \n"][..]);
    scalar
        .prop_map(str::to_owned)
        .prop_recursive(5, 40, 5, move |inner| {
            let value = (space(), inner, space())
                .prop_map(|(before, value, after)| format!("{before}{value}{after}"));
            let member = (space(), name.clone(), space(), value.clone())
                .prop_map(|(before, name, after, value)| format!("{before}{name}{after}:{value}"));
            prop_oneof![
                3 => prop::collection::vec(value, 1..5).prop_map(|items| format!("[{}]", items.join(","))),
                4 => prop::collection::vec(member, 1..6)
                    .prop_map(|members| format!("{{{}}}", members.join(","))),
                1 => prop::sample::select(&["[]", "{}", "[ ]", "{\n}"][..]).prop_map(str::to_owned),
            ]
        })
}

/// Records as a file can hold them: most are valid, others are cut off or have a
/// wrong byte somewhere.
fn odd_records() -> impl Strategy<Value = Vec<u8>> {
    let place = any::<prop::sample::Index>;
    let wrong = prop::sample::select(&b"\0\x1f\n \"\\,:[]{}01.-et\x80\xc3\xff"[..]);
    let change = prop_oneof![
        6 => Just(None),
        1 => place().prop_map(|at| Some((at, None))),
        2 => (place(), wrong).prop_map(|(at, byte)| Some((at, Some(byte)))),
    ];
    (odd_values(), change).prop_map(|(text, change)| {
        let mut record = text.into_bytes();
        match change {
            None => {}
            Some((at, None)) => record.truncate(at.index(record.len())),
            Some((at, Some(byte))) => {
                let at = at.index(record.len());
                record[at] = byte;
            }
        }
        record
    })
}

/// What is the same for the real modules and for the stand-in.
fn result<O: Outside>(condition: &str, subject: &Subject<'_>) -> Truth {
    let tree = parse::<O>(condition).unwrap_or_else(|error| panic!("{condition}: {error}"));
    let found = eval::test::<O>(&program::program::<O>(&tree), subject, &Cancel::new());
    found.expect("it goes on").truth
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    #[test]
    fn the_real_modules_answer_as_the_stand_in(
        sample in samples(),
        record in odd_records(),
        number in prop::option::of(1_u64..9),
        key in prop::sample::select(&[None, Some(""), Some("a"), Some("é")][..]),
    ) {
        let subject = Subject { content: Content::Text(&record), number, key };
        let fixed = [
            "$valid",
            "a.b.c == 1 or a.b[1].c != 1",
            "a[*].b == 1 or b[*][-1] is string",
            "a.\"a b\" is unique or .\"a\\\\\" is empty",
            ". is json or a is json or a[*] is json",
            "any(., any(., \"a\")) or .\"\" contains \"a\"",
            "len(a) > 1 or len(b[*]) == 2 or $raw is json",
            "json($raw) == . and json($raw).a == a",
            "json(a) == 1 or json(a[*]).b == 1 or json(text(.)) == . or json(a)[1] == 2",
            "sum(., 1) > 2 or any(., $name == \"a\" and $index > 0) or text(.) contains \"a\"",
            "any(b, . == $record.a) or any(json(a), . == 1) or number(a) == 1",
            "a == b or a[0] == b[0] or c in [1, \"a\", null]",
            "a matches /^.$/ or $key == a or \"\u{fffd}\"",
        ];
        for condition in fixed.into_iter().chain([&sample.condition[..]]) {
            prop_assert_eq!(
                result::<Core>(condition, &subject),
                result::<StandIn>(condition, &subject),
                "{} on {}",
                condition,
                String::from_utf8_lossy(&record)
            );
        }
    }
}

#[test]
fn a_pattern_is_compiled_once() {
    let text = "a matches /x/i and /(/ and /y/ and ";
    let before = COMPILED.get();
    let analysis = analyze_with::<StandIn>(text, text.len(), ContainerKind::List, None);
    assert!(!analysis.completions.is_empty());
    assert_eq!(COMPILED.get() - before, 3);
}

/// With a search through all fields for each field, this needs minutes.
#[test]
fn many_fields_are_compiled_quickly() {
    let start = std::time::Instant::now();
    let fields: Vec<_> = (0..100_000).map(|at| format!("f{at}")).collect();
    let text = format!("{0} or {0}", fields.join(" or "));
    let tree = parse::<StandIn>(&text).expect("it compiles");
    // The list of the fields ends at its limit, but every field is tested.
    assert!(facts::facts(&tree).0.more);
    let program = program::program::<StandIn>(&tree);
    assert_eq!(program.scope.paths.len(), fields.len());
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
}

/// With a comparison of each member of a record with the names of all fields, and
/// of each path with them when the `Picker` is made, this needs minutes. The time
/// is checked after each record, so that the test fails and does not hang.
#[test]
fn many_fields_are_shared_out_quickly() {
    const NAMES: usize = 10_000;
    let start = std::time::Instant::now();
    let check = |done: usize| {
        let time = start.elapsed();
        assert!(time.as_secs() < 30, "{time:?} for {done} records");
    };
    let fields: Vec<_> = (0..NAMES).map(|at| format!("f{at}")).collect();
    let condition = compile(&fields.join(" or ")).expect("it compiles");
    check(0);
    let members: Vec<_> = (0..NAMES).map(|at| format!("\"g{at}\":1")).collect();
    let record = format!("{{{}}}", members.join(","));
    for done in 1..=20 {
        let subject = Subject {
            content: Content::Text(record.as_bytes()),
            number: None,
            key: None,
        };
        assert_eq!(condition.test(&subject), Truth::False);
        check(done);
    }
}

/// Pieces of conditions, joined without any order.
fn pieces() -> impl Strategy<Value = String> {
    let piece = prop::sample::select(
        &[
            "a",
            "a",
            ".",
            ".",
            "[",
            "]",
            "(",
            ")",
            ",",
            "*",
            "-",
            "-",
            "+",
            "/",
            "%",
            " ",
            " ",
            " ",
            "\"",
            "'",
            "\\",
            "any(",
            "items",
            "len",
            "is",
            "not",
            "in",
            "and",
            "or",
            "==",
            "!=",
            "<",
            "&&",
            "&",
            "!",
            "$",
            "$line",
            "$key",
            "$record",
            "$index",
            "$name",
            "sum(a,",
            "json(a).",
            "text(",
            "number(",
            "$record.items,",
            "date-time",
            "date",
            "1",
            "2.5",
            "1e",
            "2026-12-15",
            "T08:30",
            ":00",
            "+07:00",
            "true",
            "null",
            "matches",
            "contains",
            "/x/i",
            "é",
            "😀",
            "\u{a0}",
            "\n",
            "#",
            "string",
            "\\u12",
            "\\ud800",
        ][..],
    );
    // Some pieces stand there so often that they nest deeper than a condition may.
    let opening = prop::sample::select(
        &[
            "any(items,",
            "any(a[*],",
            "count(",
            "json(",
            "sum($record.a,",
            "(",
            "not ",
            "-",
            "a[",
            "a in [",
        ][..],
    );
    let nested = (opening, 100_usize..400).prop_map(|(piece, times)| piece.repeat(times));
    let piece = prop_oneof![40 => piece.prop_map(str::to_owned), 1 => nested];
    prop::collection::vec(piece, 0..14).prop_map(|pieces| pieces.concat())
}

fn profile() -> Profile {
    let field = |path: Vec<FieldStep>| Field {
        path: FieldPath(path),
        presence: 0.5,
        types: vec![(SeenType::String, 1.0)],
        values: vec![SeenValue {
            value: Scalar::String("x\"é".to_owned()),
            share: 0.5,
        }],
        numbers: None,
        format: None,
    };
    let key = |name: &str| FieldStep::Key(name.to_owned());
    Profile {
        fields: vec![
            field(vec![key("a")]),
            field(vec![key("a"), key("a b")]),
            field(vec![key("items"), FieldStep::Each]),
            field(vec![key("items"), FieldStep::Each, key("a")]),
        ],
        ..Profile::default()
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(5_000))]

    #[test]
    fn it_never_fails(
        text in prop_oneof![4 => pieces(), 1 => any::<String>()],
        cursor in prop_oneof![0_usize..40, 0_usize..6_000],
        in_object: bool,
        record in odd_records(),
    ) {
        let container = if in_object { ContainerKind::Object } else { ContainerKind::List };
        let profile = profile();
        let length = text.encode_utf16().count();
        let analysis = analyze(&text, cursor, container, Some(&profile));

        let mut end = 0;
        for token in &analysis.tokens {
            prop_assert!(end <= token.span.start && token.span.start < token.span.end);
            end = token.span.end;
        }
        prop_assert!(end <= length);

        let compiled = compile(&text);
        if let Ok(condition) = &compiled {
            for content in [Content::Text(&record), Content::TooLarge { bytes: 1 }] {
                let _ = condition.test(&Subject { content, number: None, key: Some("a") });
            }
        }
        if analysis.tokens.is_empty() {
            prop_assert_eq!(&analysis.error, &None);
        } else {
            prop_assert_eq!(&analysis.error, &compiled.err());
        }
        if let Some(error) = &analysis.error {
            let span = error.span();
            prop_assert!(span.start <= span.end && span.end <= length);
        }
        for offer in &analysis.completions {
            prop_assert!(offer.replace.start <= offer.replace.end);
            prop_assert!(offer.replace.end <= cursor.min(length));
        }
    }
}
