//! Generated conditions on generated records, through the public interface: the
//! engine with the real `scan` and `formats` against a slow evaluator that uses
//! nothing of the crate.

use std::thread;
use std::time::Instant;

use bigjson_core::cond::{Content, STACK_BYTES, Subject, analyze, compile};
use bigjson_core::kind::ContainerKind;
use bigjson_core::truth::Truth;
use proptest::prelude::*;
use proptest::sample::select;

#[path = "../src/cond/plain.rs"]
mod plain;

use plain::{LINE, Sample, fixed_samples, samples};

/// Half of what a thread that tests conditions has.
const HALF_THE_STACK: usize = STACK_BYTES / 2;

/// Wide enough for a slow machine, and far below what a square of the lengths
/// here would need.
const SECONDS_MAX: u64 = 60;

fn result(condition: &str, record: &[u8]) -> Truth {
    let start: String = condition.chars().take(80).collect();
    let compiled = compile(condition).unwrap_or_else(|error| panic!("{start}: {error}"));
    compiled.test(&Subject {
        content: Content::Text(record),
        number: Some(LINE),
        key: None,
    })
}

fn check(sample: &Sample) -> Result<(), TestCaseError> {
    let condition = compile(&sample.condition);
    let condition =
        condition.map_err(|error| TestCaseError::fail(format!("{}: {error}", sample.condition)))?;
    let found = condition.test(&Subject {
        content: Content::Text(sample.record.as_bytes()),
        number: Some(LINE),
        key: None,
    });
    let expected = sample.expected.map_or(Truth::Unknown, Truth::from);
    prop_assert_eq!(found, expected, "{} on {}", sample.condition, sample.record);
    Ok(())
}

#[test]
fn the_fixed_samples_equal_a_plain_evaluation_from_outside() {
    for sample in fixed_samples() {
        check(&sample).unwrap_or_else(|error| panic!("{error}"));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn equals_a_plain_evaluation_from_outside(sample in samples()) {
        check(&sample)?;
    }
}

/// Conditions in which a text can be needed, and some in which it only looks so.
fn conditions_on_texts() -> impl Strategy<Value = String> {
    let left = select(vec![
        "a", "b", "b.a", "a[*]", "b[*].a", ".", "a[-1]", "$raw", "$raw", "$key", "lower(a)",
        "type(a)",
    ]);
    let operator = select(vec![
        "==",
        "==",
        "!=",
        ">",
        "contains",
        "contains",
        "startswith",
        "endswith",
        "icontains",
    ]);
    let text = select(vec![
        r#""x""#,
        r#""xy""#,
        r#""é""#,
        r#""x\"y""#,
        r#""\n""#,
        r#""""#,
        r#""\ufffd""#,
        r#""a""#,
        r#""\\""#,
        r#""ab""#,
        r#""x\ufffd""#,
        r#""string""#,
        r#"("y")"#,
    ]);
    let test = (left, operator, text.clone())
        .prop_map(|(left, operator, text)| format!("{left} {operator} {text}"));
    let leaf = prop_oneof![
        8 => test,
        3 => text.clone().prop_map(str::to_owned),
        1 => text.prop_map(|text| format!("a in [{}]", text.trim_matches(['(', ')']))),
        1 => select(vec!["$valid", "missing(a)", "b", "a matches /x/"]).prop_map(str::to_owned),
    ];
    leaf.prop_recursive(3, 12, 3, |inner| {
        let joined = |operator: &'static str| {
            let parts = prop::collection::vec(inner.clone(), 2..4);
            parts.prop_map(move |parts| format!("({})", parts.join(operator)))
        };
        let call = (
            select(vec!["any", "all", "count"]),
            select(vec!["a", "b", "."]),
            inner.clone(),
        )
            .prop_map(|(name, array, inner)| format!("{name}({array}, {inner})"));
        prop_oneof![
            3 => joined(" and "),
            3 => joined(" or "),
            1 => inner.clone().prop_map(|inner| format!("not ({inner})")),
            1 => inner.clone().prop_map(|inner| format!("({inner}) == true")),
            1 => call,
        ]
    })
}

/// Records with the texts of [`conditions_on_texts`], written in several ways,
/// whole and damaged.
fn records_with_texts() -> impl Strategy<Value = Vec<u8>> {
    let text = select(vec![
        r#""x""#,
        r#""\u0078""#,
        r#""xy""#,
        r#""é""#,
        r#""\u00e9""#,
        r#""x\"y""#,
        r#""AB""#,
        r#""\n""#,
        r#""\ufffd""#,
        r#""\ud800""#,
        "\"\u{fffd}\"",
        r#""""#,
        r#""z""#,
        r#""X""#,
        "1",
        "null",
        r#"["x"]"#,
        r#"[{"a":"y"},"ab"]"#,
        r#"{"a":"xy"}"#,
    ]);
    let record = (text.clone(), text).prop_map(|(a, b)| format!(r#"{{"a": {a},"b":{b}}}"#));
    let damage = prop::option::weighted(
        0.3,
        (any::<prop::sample::Index>(), select(b"\xff]\\x".to_vec())),
    );
    (record, damage).prop_map(|(record, damage)| {
        let mut record = record.into_bytes();
        if let Some((at, byte)) = damage {
            let at = at.index(record.len());
            record[at] = byte;
        }
        record
    })
}

fn check_skipping(condition: &str, record: &[u8]) -> Result<(), TestCaseError> {
    let compiled =
        compile(condition).map_err(|error| TestCaseError::fail(format!("{condition}: {error}")))?;
    let truth = compiled.test(&Subject {
        content: Content::Text(record),
        number: Some(LINE),
        key: Some("ab"),
    });
    let shown = String::from_utf8_lossy(record);
    prop_assert!(
        !(compiled.cannot_match(record) && truth == Truth::True),
        "{condition} on {shown}"
    );
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(20_000))]

    #[test]
    fn skipping_never_changes_a_result(
        condition in conditions_on_texts(),
        record in records_with_texts(),
    ) {
        check_skipping(&condition, &record)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn skipping_never_changes_a_result_of_any_condition(sample in samples()) {
        check_skipping(&sample.condition, sample.record.as_bytes())?;
    }
}

/// More values than the engine holds at once, which is 1,024 outside its own
/// unit tests.
#[test]
fn long_fans_are_tested_to_their_last_value() {
    let start = Instant::now();
    let list = |values: &mut dyn Iterator<Item = u32>| {
        let values: Vec<_> = values.map(|value| value.to_string()).collect();
        format!("[{}]", values.join(","))
    };
    let even = list(&mut (0..3_000).map(|at| 2 * at));
    let odd = list(&mut (0..3_000).map(|at| 2 * at + 1));
    let record = format!(r#"{{"even":{even},"odd":{odd},"few":[0,1]}}"#);
    for (condition, expected) in [
        ("even[*] == odd[*]", false),
        ("even[*] == odd[*] - 5999", true),
        ("odd[*] - even[*] == 5999", true),
        ("odd[*] - even[*] == 6001", false),
        ("even[*] + few[*] == 5999", true),
        ("few[*] + even[*] == 6000", false),
        ("even[*] not in [5998]", false),
        ("count(even[*] + few[*], true) == 6000", true),
        ("count(even, . >= 5000) == 500", true),
        ("even[-1] == 5998 and odd[-3000] == 1", true),
        ("even is unique and odd is unique", true),
    ] {
        let found = result(condition, record.as_bytes());
        assert_eq!(found, Truth::from(expected), "{condition}");
    }
    assert!(
        start.elapsed().as_secs() < SECONDS_MAX,
        "{:?}",
        start.elapsed()
    );
}

/// Records that are nested as deep as their size allows, whole and cut off.
#[test]
fn deep_records_need_no_stack() {
    let deep = |open: &str, inner: &str, close: &str, levels: usize| {
        format!("{}{inner}{}", open.repeat(levels), close.repeat(levels))
    };
    let levels = 200_000;
    let arrays = |inner: &str| deep("[", inner, "]", levels);
    let objects = |inner: &str| deep("{\"a\":", inner, "}", levels);
    let pair = |left: &str, right: &str| format!(r#"{{"a":{left},"b":{right}}}"#);
    let cases = [
        ("a == b", pair(&arrays("1"), &arrays("1.0")), Some(true)),
        ("a == b", pair(&arrays("1"), &arrays("2")), Some(false)),
        ("a == b", pair(&objects("1"), &objects("1.0")), Some(true)),
        ("a != b", pair(&objects("1"), &arrays("1")), Some(true)),
        (
            "a in [1] or a contains 1",
            pair(&arrays(""), "1"),
            Some(false),
        ),
        ("a.a.a[*] == 1", pair(&objects("[1]"), "1"), Some(false)),
        ("a[*][*][-1] is array", pair(&arrays(""), "1"), Some(true)),
        ("any(a, \"zz\")", pair(&arrays(""), "1"), Some(false)),
        ("len(a) == 1", pair(&objects("1"), "1"), Some(true)),
        (
            ". is unique",
            format!("[{0},{0}]", objects("1")),
            Some(false),
        ),
        (
            "a is json and a is string",
            format!(r#"{{"a":"{}"}}"#, arrays("")),
            Some(true),
        ),
        ("a or missing(a)", "[".repeat(levels), None),
        ("a or missing(a)", "{\"a\":".repeat(levels), None),
        ("a or missing(a)", arrays("]"), None),
    ];
    let test = move || {
        let start = Instant::now();
        for (condition, record, expected) in cases {
            let expected = expected.map_or(Truth::Unknown, Truth::from);
            assert_eq!(
                result(condition, record.as_bytes()),
                expected,
                "{condition}"
            );
        }
        assert!(
            start.elapsed().as_secs() < SECONDS_MAX,
            "{:?}",
            start.elapsed()
        );
    };
    let thread = thread::Builder::new().stack_size(HALF_THE_STACK);
    let thread = thread.spawn(test).expect("a thread starts");
    thread.join().expect("the test passes");
}

/// Each way to nest, as deep as a condition may be: compiled, analysed, and tested
/// on records of the same shape.
#[test]
fn the_worst_nesting_fits_the_stack() {
    // What stands before and after, and how many levels it adds.
    let ways = [
        ("(", ")", 1),
        ("not (", ")", 2),
        ("- (", ")", 2),
        ("any(., ", ")", 1),
        ("any(., 1 + count(., ", ") > 0)", 2),
        ("any(., not (true == (", ")))", 4),
        ("lower(type(", "))", 2),
        ("len(.) + len(.) * (", ")", 1),
        ("1 + 1 * count(., ", ")", 1),
        ("any(., false or true and ", ")", 1),
        ("any(., missing(.a) or (false or ", "))", 2),
        ("json(", ").a", 1),
        ("sum(., ", ")", 1),
        ("any(json(", "), true)", 2),
        ("any(., $record.a == sum(., ", "))", 2),
        ("text(number(", "))", 2),
    ];
    let record = format!("{}1{}", "[".repeat(300), "]".repeat(300));
    let test = move || {
        for (open, close, levels) in ways {
            let nested = |times: usize| {
                let (open, close) = (open.repeat(times), close.repeat(times));
                format!("{open}a == 1{close}")
            };
            // Some ways need one level for what is inside.
            let times = (0..=200 / levels)
                .rev()
                .find(|&times| compile(&nested(times)).is_ok())
                .expect("without nesting it compiles");
            assert!(times >= 200 / levels - 1, "{open}: only {times} times");
            let text = nested(times);
            let analysis = analyze(&text, text.len(), ContainerKind::List, None);
            assert_eq!(analysis.error, None, "{open}");
            let _ = result(&text, record.as_bytes());
            assert_eq!(result(&nested(times), b"["), Truth::Unknown, "{open}");
        }
    };
    let thread = thread::Builder::new().stack_size(HALF_THE_STACK);
    let thread = thread.spawn(test).expect("a thread starts");
    thread.join().expect("the test passes");
}

/// One name after the other, one text, and one number, each as long as a record
/// can make them.
#[test]
fn wide_records_are_tested_in_linear_time() {
    let start = Instant::now();
    let many = 200_000;
    let members: Vec<_> = (0..many)
        .map(|at| format!(r#""\u0061{at}":{at}"#))
        .collect();
    let names = format!("{{{}}}", members.join(","));
    let same = format!("{{{}\"a\":2}}", "\"a\":1,\"\\u0061\":[1],".repeat(many));
    let digits = format!(r#"{{"a":{}}}"#, "9".repeat(4 * many));
    let escapes = format!(r#"{{"a":"{}"}}"#, "\\ud800".repeat(many));
    for (condition, record, expected) in [
        ("len(.) == 200000 and a199999 == 199999", &names, true),
        ("a == 2 and len(.) == 1", &same, true),
        ("a[0] == 1 or a.b == 1", &same, false),
        ("a > 1e308 and a is integer", &digits, true),
        ("a + 1 != 0", &digits, false),
        ("len(a) == 200000 and a is not unique", &escapes, true),
    ] {
        let found = result(condition, record.as_bytes());
        assert_eq!(found, Truth::from(expected), "{condition}");
    }
    assert!(
        start.elapsed().as_secs() < SECONDS_MAX,
        "{:?}",
        start.elapsed()
    );
}

/// A figure of this process in bytes, as Linux counts it.
#[cfg(target_os = "linux")]
fn memory(name: &str) -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").expect("Linux has it");
    let line = status.lines().find_map(|line| line.strip_prefix(name));
    let number = line.and_then(|line| line.trim_start_matches(':').split_whitespace().next());
    let kib: u64 = number.and_then(|kib| kib.parse().ok()).expect("a number");
    kib * 1024
}

/// Each text with an escape is decoded into a copy. No more than a few of them
/// may be there at once, however many operands name the field. The tests beside
/// this one need far less than what is left.
#[cfg(target_os = "linux")]
fn holds_few_copies(condition: &str) {
    const TEXT_BYTES: usize = 4 << 20;
    const ADDED_MAX: u64 = 300 << 20;
    let record = format!(r#"{{"a":"\n{}"}}"#, "x".repeat(TEXT_BYTES));
    let before = memory("VmRSS");
    assert_eq!(result(condition, record.as_bytes()), Truth::False);
    let added = memory("VmHWM").saturating_sub(before);
    assert!(added < ADDED_MAX, "{added} bytes");
}

#[cfg(target_os = "linux")]
#[test]
fn a_calculation_holds_no_text() {
    holds_few_copies(&format!("{} == 1", ["a"; 200].join(" + ")));
}

#[cfg(target_os = "linux")]
#[test]
fn nested_comparisons_hold_few_texts() {
    let (open, close) = ("a == (".repeat(190), ")".repeat(190));
    holds_few_copies(&format!("{open}a{close}"));
}
