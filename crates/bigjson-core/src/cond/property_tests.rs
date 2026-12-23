//! Property tests of the whole engine, with the stand-in for the other modules.

use proptest::prelude::*;

use super::eval;
use super::pattern::COMPILED;
use super::plain::{LINE, Sample, fixed_samples, samples};
use super::stand_in::StandIn;
use super::{Content, Subject, analyze_with, facts, parse, program};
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
    let found = eval::test::<StandIn>(&program, &subject);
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
    assert_eq!(facts::facts(&tree).0.fields.len(), fields.len());
    let program = program::program::<StandIn>(&tree);
    assert_eq!(program.scope.paths.len(), fields.len());
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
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
    ) {
        let container = if in_object { ContainerKind::Object } else { ContainerKind::List };
        let profile = profile();
        let length = text.encode_utf16().count();
        let analysis = analyze_with::<StandIn>(&text, cursor, container, Some(&profile));

        let mut end = 0;
        for token in &analysis.tokens {
            prop_assert!(end <= token.span.start && token.span.start < token.span.end);
            end = token.span.end;
        }
        prop_assert!(end <= length);

        let compiled = parse::<StandIn>(&text);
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
