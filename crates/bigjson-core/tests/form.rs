//! The tree of a filter, through the public interface. What a tree writes is the same
//! filter: the page writes texts from it, and the texts here are written as there.

use std::fs;
use std::path::PathBuf;
use std::thread;

use bigjson_core::cond::{
    Condition, Content, Form, OperandKind, Part, STACK_BYTES, Subject, TextSpan, analyze, compile,
    form,
};
use bigjson_core::kind::ContainerKind;
use bigjson_core::limits::{CONDITION_MAX_DEPTH, FORM_NODES_MAX, TESTED_RECORD_MAX_BYTES};
use bigjson_core::truth::Truth;
use proptest::prelude::*;
use proptest::sample::select;
use serde_json::Value;

// Its records hold the results too, which another test looks at.
#[allow(dead_code)]
#[path = "../src/cond/plain.rs"]
mod plain;

/// Half of what a thread that reads conditions has.
const HALF_THE_STACK: usize = STACK_BYTES / 2;

/// The part of a text at a place in UTF-16 units.
fn at(text: &str, span: TextSpan) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    String::from_utf16(&units[span.start..span.end]).expect("whole characters")
}

fn word(is: OperandKind) -> &'static str {
    match is {
        OperandKind::Text => "text",
        OperandKind::Number => "number",
        OperandKind::Boolean => "bool",
        OperandKind::Null => "null",
        OperandKind::Date => "date",
        OperandKind::Pattern => "pattern",
        OperandKind::Kind => "kind",
        OperandKind::Field => "field",
    }
}

/// The shape of a tree as the cases have it (Conditions reference, section 17.2).
fn shape(text: &str, node: &Form) -> String {
    let not = if node.not { "not " } else { "" };
    let what = match &node.part {
        Part::Level { or, nodes } => {
            let nodes: Vec<_> = nodes.iter().map(|node| shape(text, node)).collect();
            let join = if *or { "or" } else { "and" };
            format!("{join}[{}]", nodes.join(", "))
        }
        Part::Row { field, op, right } => {
            let right = right.iter();
            let right = right.map(|value| format!(" {} {}", word(value.is), at(text, value.span)));
            let right: Vec<_> = right.collect();
            format!("{{{} {op}{}}}", at(text, *field), right.join(","))
        }
        Part::Code => format!("<{}>", at(text, node.span)),
    };
    format!("{not}{what}")
}

/// The texts without quotes, in their order.
fn texts(node: &Form) -> Vec<String> {
    match &node.part {
        Part::Level { nodes, .. } => nodes.iter().flat_map(texts).collect(),
        Part::Row { right, .. } => right
            .iter()
            .filter_map(|value| value.text.clone())
            .collect(),
        Part::Code => Vec::new(),
    }
}

/// What the page writes from a tree.
fn written(text: &str, top: &Form) -> String {
    let inside = written_level(text, top, usize::from(top.not));
    if top.not {
        format!("not (\n  {inside}\n)")
    } else {
        inside
    }
}

fn written_level(text: &str, level: &Form, depth: usize) -> String {
    let Part::Level { or, nodes } = &level.part else {
        panic!("a level is asked for");
    };
    let pad = "  ".repeat(depth);
    let join = if *or { "or" } else { "and" };
    let nodes: Vec<_> = nodes
        .iter()
        .map(|node| match &node.part {
            Part::Level { .. } => {
                let not = if node.not { "not " } else { "" };
                let inside = written_level(text, node, depth + 1);
                format!("{not}(\n{pad}  {inside}\n{pad})")
            }
            Part::Row { field, op, right } => {
                let field = at(text, *field);
                let right: Vec<_> = right.iter().map(|value| at(text, value.span)).collect();
                let right = right.join(", ");
                let row = match *op {
                    "exists" | "missing" => format!("{op}({field})"),
                    "in" | "not in" => format!("{field} {op} [{right}]"),
                    _ => format!("{field} {op} {right}"),
                };
                if node.not {
                    format!("not ({row})")
                } else {
                    row
                }
            }
            Part::Code => {
                let code = at(text, node.span);
                if node.not {
                    format!("not ({code})")
                } else {
                    code
                }
            }
        })
        .collect();
    nodes.join(&format!("\n{pad}{join} "))
}

fn shape_of(text: &str) -> Option<String> {
    form(text).map(|form| shape(text, &form))
}

fn cases() -> Vec<Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conditions/cases.json");
    let text = fs::read_to_string(path).expect("the file is there");
    serde_json::from_str(&text).expect("it is a JSON array")
}

/// The records of the reference beside those that are written here.
fn records() -> Vec<Vec<u8>> {
    let fixed: [&[u8]; 9] = [
        br#"{"a":1,"b":"x","tags":["a","b"],"and":true,"msg":"a b"}"#,
        "{\"a\":\"x\",\"é\":2,\"𝒳\":\"😀\",\"tags\":[],\"a b\":null}".as_bytes(),
        br#"{"a":{"and":1,"b":[1,-2,{"a":"x"}]},"b":"{\"c\":1}","tags":["x",1,null]}"#,
        br#"{"a":[1,2,3],"tags":{"a":{"or":2}},"msg":"2026-12-15"}"#,
        b"{}",
        br#"[1,{"a":2},"x"]"#,
        br#"{"a":1,"b":"#,
        b"{\"a\":\"\xff x\"}",
        b"",
    ];
    fixed.into_iter().map(<[u8]>::to_vec).collect()
}

/// Every record of the list, and one that is too large to read.
fn truths(condition: &Condition, records: &[Vec<u8>]) -> Vec<Truth> {
    let texts = records.iter().map(|record| Content::Text(record));
    let too_large = Content::TooLarge {
        bytes: TESTED_RECORD_MAX_BYTES + 1,
    };
    let contents = texts.chain([too_large]);
    let subject = |(number, content)| Subject {
        content,
        number: Some(number),
        key: Some("a"),
    };
    let subjects = (1..).zip(contents).map(subject);
    subjects.map(|subject| condition.test(&subject)).collect()
}

/// Whether the tree of a text writes the same filter. `records` are tested with both.
fn check(text: &str, records: &[Vec<u8>]) -> Result<(), TestCaseError> {
    let Some(tree) = form(text) else {
        return Err(TestCaseError::fail(format!("{text:?} has no tree")));
    };
    let anew = written(text, &tree);
    let Some(again) = form(&anew) else {
        return Err(TestCaseError::fail(format!(
            "{text:?}: no tree of {anew:?}"
        )));
    };
    prop_assert_eq!(
        shape(text, &tree),
        shape(&anew, &again),
        "{:?}: {}",
        text,
        anew
    );
    prop_assert_eq!(texts(&tree), texts(&again), "{:?}: {}", text, anew);
    let [before, after] = [text, &anew].map(|text| compile(text).expect("it has a tree"));
    let [before, after] = [&before, &after].map(|condition| truths(condition, records));
    prop_assert_eq!(before, after, "{:?}: {}", text, anew);
    check_places(text, &tree)
}

/// Whether each node stands where its place says: what stands there is that node alone.
fn check_places(text: &str, node: &Form) -> Result<(), TestCaseError> {
    // The top with one node stands where that node does.
    if let Part::Level { nodes, .. } = &node.part
        && let [only] = &nodes[..]
    {
        prop_assert_eq!(node.span, only.span, "{:?}", text);
        return check_places(text, only);
    }
    let part = at(text, node.span);
    let Some(alone) = form(&part) else {
        return Err(TestCaseError::fail(format!(
            "{text:?}: no tree of {part:?}"
        )));
    };
    let (mut expected, found) = (shape(text, node), shape(&part, &alone));
    if node.part == Part::Code {
        // Its place leaves out the `not`.
        expected = format!("<{part}>");
    }
    if !matches!(node.part, Part::Level { .. }) {
        expected = format!("and[{expected}]");
    }
    prop_assert_eq!(expected, found, "{:?} in {:?}", part, text);
    if let Part::Level { nodes, .. } = &node.part {
        let mut end = node.span.start;
        for node in nodes {
            prop_assert!(node.span.start >= end, "{:?} in {:?}", node, text);
            end = node.span.end;
            check_places(text, node)?;
        }
        prop_assert!(end <= node.span.end, "{:?}", text);
    }
    Ok(())
}

#[test]
fn every_case_has_its_tree() {
    let mut wrong = Vec::new();
    let mut trees = 0;
    let records = records();
    for case in cases() {
        let condition = case["condition"].as_str().expect("a text");
        let found = shape_of(condition);
        trees += usize::from(found.is_some());
        let expected = case.get("tree").unwrap_or(&Value::Bool(false));
        if Value::from(found.clone()) != *expected {
            wrong.push(format!(
                "{condition}\n  expected {expected}\n  found {found:?}"
            ));
        }
        assert_eq!(found.is_none(), case["expect"] == "error", "{condition}");
        if found.is_some() {
            check(condition, &records).unwrap_or_else(|error| panic!("{error}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(trees, 435);
}

// ---------------------------------------------------------------- random filters

/// Stands for a blank that may be missing, and for one that must be there.
const MAYBE: char = '\u{1}';
const BLANK: char = '\u{2}';

fn one_of(texts: &'static [&'static str]) -> BoxedStrategy<String> {
    select(texts).prop_map(str::to_owned).boxed()
}

fn paths() -> BoxedStrategy<String> {
    let first = one_of(&[
        "a",
        "a",
        "b",
        "tags",
        "msg",
        "é",
        "𝒳",
        "_x1",
        ".a",
        ".and",
        ".not",
        ".true",
        ".len",
        ".\"a b\"",
        ".'a b'",
        ".\"😀\"",
        "$record",
        ".",
    ]);
    let step = one_of(&[
        ".a",
        ".b",
        ".and",
        ".or",
        ".in",
        ".is",
        ".null",
        ".any",
        ".\"a b\"",
        ".\"\\u0061\"",
        ".\"x and y\"",
        ".𝒳",
        "[0]",
        "[*]",
        "[]",
        "[-1]",
        "[\u{1}-\u{1}2\u{1}]",
        "[\u{1}*\u{1}]",
    ]);
    (first, prop::collection::vec(step, 0..3))
        .prop_map(|(first, steps)| {
            let mut path = first;
            for step in steps {
                // Behind `.` alone only a bracket can follow.
                if path != "." || step.starts_with('[') {
                    path += &step;
                }
            }
            path
        })
        .boxed()
}

fn literals() -> BoxedStrategy<String> {
    one_of(&[
        "1",
        "0",
        "2.50",
        "1e2",
        "-1",
        "-\u{1}2",
        "\"x\"",
        "'a'",
        "\"\"",
        "\"a and b\"",
        "\"(\"",
        "\"😀 or\"",
        "\"\\\"]\"",
        "'\\''",
        "\"\\u00e9\\ud83d\\ude00\"",
        "true",
        "FALSE",
        "null",
        "Null",
        "2026-12-15",
        "2026-12-15T10:00:00Z",
    ])
}

fn patterns() -> BoxedStrategy<String> {
    one_of(&["/x/", "/A|b/i", "/[/)]/", "/\\/ and (😀)/", "//"])
}

fn dollar_names() -> BoxedStrategy<String> {
    one_of(&["$line", "$bytes", "$valid", "$raw", "$key", "$LINE"])
}

fn operands(condition: BoxedStrategy<String>) -> BoxedStrategy<String> {
    let simple = prop_oneof![6 => paths(), 4 => literals(), 2 => dollar_names(), 1 => patterns()];
    let of_one = || {
        select(vec![
            "len", "type", "lower", "UPPER", "number", "text", "json",
        ])
    };
    simple
        .prop_recursive(2, 6, 2, move |inner| {
            let calculation = (
                inner.clone(),
                select(vec!["+", "-", "*", "/", "%"]),
                inner.clone(),
            )
                .prop_map(|(left, sign, right)| format!("{left}{BLANK}{sign}{BLANK}{right}"));
            prop_oneof![
                4 => (of_one(), paths())
                    .prop_map(|(name, path)| format!("{name}{MAYBE}({MAYBE}{path}{MAYBE})")),
                1 => (of_one(), inner.clone())
                    .prop_map(|(name, value)| format!("{name}({MAYBE}{value}{MAYBE})")),
                1 => paths().prop_map(|path| format!("json({path}).c[0]")),
                1 => (paths(), inner.clone())
                    .prop_map(|(path, value)| format!("sum({path},{MAYBE}{value})")),
                2 => (paths(), condition.clone())
                    .prop_map(|(path, test)| format!("count({path}{MAYBE},{MAYBE}{test})")),
                2 => calculation,
                1 => inner.clone().prop_map(|value| format!("({MAYBE}{value}{MAYBE})")),
                1 => paths().prop_map(|path| format!("-{MAYBE}{path}")),
                1 => condition.clone().prop_map(|test| format!("({test})")),
            ]
        })
        .boxed()
}

fn tests(condition: BoxedStrategy<String>) -> BoxedStrategy<String> {
    let operand = || operands(condition.clone());
    let sign = select(vec!["==", "=", "!=", ">", ">=", "<", "<="]);
    let word = select(vec!["contains", "ICONTAINS", "startswith", "endswith"]);
    let kind = one_of(&["string", "number", "date-time", "Empty", "null", "json"]);
    let list = prop::collection::vec(literals(), 0..4)
        .prop_map(|list| list.join(&format!("{MAYBE},{MAYBE}")));
    let blank = BLANK;
    prop_oneof![
        6 => (operand(), sign, operand())
            .prop_map(|(left, sign, right)| format!("{left}{MAYBE}{sign}{MAYBE}{right}")),
        3 => (operand(), word, operand())
            .prop_map(move |(left, word, right)| format!("{left}{blank}{word}{blank}{right}")),
        3 => (operand(), any::<bool>(), list).prop_map(move |(left, not, list)| {
            let not = if not { format!("not{blank}") } else { String::new() };
            format!("{left}{blank}{not}in{MAYBE}[{MAYBE}{list}{MAYBE}]")
        }),
        2 => (operand(), any::<bool>(), kind).prop_map(move |(left, not, kind)| {
            let not = if not { format!("not{blank}") } else { String::new() };
            format!("{left}{blank}is{blank}{not}{kind}")
        }),
        2 => (operand(), patterns())
            .prop_map(move |(left, pattern)| format!("{left}{blank}matches{MAYBE}{pattern}")),
        2 => (select(vec!["exists", "missing", "Exists"]), paths())
            .prop_map(|(name, path)| format!("{name}{MAYBE}({MAYBE}{path}{MAYBE})")),
        1 => (select(vec!["any", "all"]), paths(), condition.clone())
            .prop_map(|(name, path, test)| format!("{name}({path},{MAYBE}{test})")),
        2 => operand(),
    ]
    .boxed()
}

/// A filter as somebody could type it, without parentheses that no one needs and with them.
fn filters() -> BoxedStrategy<String> {
    let simple = tests(paths());
    let part = simple.prop_recursive(4, 40, 4, |inner| {
        let join = select(vec![
            "\u{2}and\u{2}",
            "\u{2}OR\u{2}",
            "\u{2}or\u{2}",
            "\u{1}&&\u{1}",
            "\u{1}||\u{1}",
        ]);
        let joined = (
            inner.clone(),
            prop::collection::vec((join, inner.clone()), 1..4),
        )
            .prop_map(|(first, others)| {
                let others = others.into_iter();
                others.fold(first, |text, (join, other)| text + join + &other)
            });
        let joined = joined.boxed();
        prop_oneof![
            4 => joined.clone(),
            3 => joined.prop_map(|joined| format!("({joined})")),
            2 => inner.clone().prop_map(|inner| format!("({MAYBE}{inner}{MAYBE})")),
            1 => inner.clone().prop_map(|inner| format!("(({inner}){MAYBE})")),
            2 => inner.clone().prop_map(|inner| format!("not{BLANK}{inner}")),
            2 => inner.clone().prop_map(|inner| format!("!{MAYBE}{inner}")),
            2 => inner.clone().prop_map(|inner| format!("not{MAYBE}({inner})")),
            1 => inner.clone().prop_map(|inner| format!("!not{BLANK}({inner})")),
            1 => tests(inner),
        ]
    });
    let blank = select(vec![
        "", " ", "", " ", "  ", "\t", "\n", "\r\n", "\u{a0}", "\u{3000}", "\u{feff}", "\u{2028}",
    ]);
    let blanks = prop::collection::vec(blank, 1..12);
    let around = select(vec!["", "", " ", "\n", "\u{feff}"]);
    (part, blanks, around.clone(), around)
        .prop_map(|(text, blanks, before, after)| {
            let mut blanks = blanks.iter().cycle();
            let mut filled = before.to_owned();
            for character in text.chars() {
                if character != MAYBE && character != BLANK {
                    filled.push(character);
                    continue;
                }
                let blank = blanks.next().expect("it goes on for ever");
                let is_needed = character == BLANK && blank.is_empty();
                filled += if is_needed { " " } else { blank };
            }
            filled + after
        })
        .prop_filter("it does not compile", |text| {
            let is_filter = compile(text).is_ok();
            // One that is none has no tree either.
            assert!(is_filter || form(text).is_none(), "{text:?}");
            is_filter
        })
        .boxed()
}

fn count_of_cases(count: u32) -> ProptestConfig {
    let cases = std::env::var("PROPTEST_CASES").ok();
    ProptestConfig {
        cases: cases.and_then(|cases| cases.parse().ok()).unwrap_or(count),
        max_local_rejects: 10_000_000,
        ..ProptestConfig::default()
    }
}

proptest! {
    #![proptest_config(count_of_cases(10_000))]

    #[test]
    fn what_the_tree_writes_is_the_same_filter(text in filters()) {
        check(&text, &records())?;
    }
}

proptest! {
    #![proptest_config(count_of_cases(2_000))]

    /// The filters and records of the plain evaluation, which knows the result.
    #[test]
    fn what_the_tree_writes_has_the_known_result(sample in plain::samples()) {
        let mut records = records();
        records.push(sample.record.clone().into_bytes());
        check(&sample.condition, &records)?;
        let tree = form(&sample.condition).expect("it has a tree");
        let anew = compile(&written(&sample.condition, &tree)).expect("it compiles");
        let found = anew.test(&Subject {
            content: Content::Text(sample.record.as_bytes()),
            number: Some(plain::LINE),
            key: None,
        });
        prop_assert_eq!(found, sample.expected.map_or(Truth::Unknown, Truth::from));
    }
}

/// The random test is worth nothing when its filters are all alike.
#[test]
fn the_random_filters_have_everything() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;

    let mut runner = TestRunner::deterministic();
    let filters = filters();
    let mut seen = std::collections::BTreeMap::new();
    for _ in 0..2_000 {
        let text = filters.new_tree(&mut runner).expect("a filter").current();
        let shape = shape_of(&text).expect("a tree");
        for part in [
            "not {",
            "not <",
            "not and[",
            "not or[",
            "[or[",
            "[and[",
            "<",
            " exists}",
            " missing}",
            " in}",
            " not in ",
            " is not kind ",
            " matches pattern ",
            "text ",
            "number -",
            "bool ",
            "null ",
            "date ",
            " field ",
            "{len(",
            "{.and",
            "😀",
            "𝒳",
            "{$",
            "{a[",
            " icontains ",
        ] {
            *seen.entry(part).or_insert(0) += usize::from(shape.contains(part));
        }
        for part in ["&&", "||", "!", "((", "\u{3000}", "- ", "not not", "= "] {
            *seen.entry(part).or_insert(0) += usize::from(text.contains(part));
        }
    }
    for (part, count) in &seen {
        assert!(*count >= 5, "{part}: {count} of {seen:#?}");
    }
}

// ------------------------------------------------------------------ single points

#[test]
fn each_row_and_each_code() {
    for (text, expected) in [
        ("(a + 1) * 2 > 3", "and[<(a + 1) * 2 > 3>]"),
        ("1 == a", "and[<1 == a>]"),
        ("a[-1] == -2", "and[{a[-1] == number -2}]"),
        (
            "count(tags, . == \"a\") >= 2",
            "and[<count(tags, . == \"a\") >= 2>]",
        ),
        ("len(tags) == 0", "and[{len(tags) == number 0}]"),
        ("json(b).c == 1", "and[<json(b).c == 1>]"),
        ("$line > 2", "and[{$line > number 2}]"),
        ("b not in [null]", "and[{b not in null null}]"),
        ("a in []", "and[{a in}]"),
        // Beside them.
        (
            "a in [1, -2, \"x, y\"]",
            "and[{a in number 1, number -2, text \"x, y\"}]",
        ),
        ("exists(a.b)", "and[{a.b exists}]"),
        ("missing ( $record.a )", "and[{$record.a missing}]"),
        ("exists(json(a).b)", "and[<exists(json(a).b)>]"),
        ("exists(a) == true", "and[<exists(a) == true>]"),
        ("a == exists(b)", "and[<a == exists(b)>]"),
        ("a IS NOT String", "and[{a is not kind String}]"),
        (
            "a matches /x and y/i",
            "and[{a matches pattern /x and y/i}]",
        ),
        ("a = b.c", "and[{a == field b.c}]"),
        ("a > lower(b)", "and[{a > field lower(b)}]"),
        ("a > len(lower(b))", "and[<a > len(lower(b))>]"),
        ("a - 1 > 2", "and[<a - 1 > 2>]"),
        ("a[0] * 2 > 2", "and[<a[0] * 2 > 2>]"),
        ("a[0] - 2 > 2", "and[<a[0] - 2 > 2>]"),
        ("$line - 1 > 2", "and[<$line - 1 > 2>]"),
        ("a == 1 + 2", "and[<a == 1 + 2>]"),
        ("a == -b", "and[<a == -b>]"),
        // The last of several is not the value.
        ("a == -1 + 2", "and[<a == -1 + 2>]"),
        ("a == 1 + \"x\"", "and[<a == 1 + \"x\">]"),
        ("a == 1 + true", "and[<a == 1 + true>]"),
        ("a == 1 + null", "and[<a == 1 + null>]"),
        ("a == 1 + /x/", "and[<a == 1 + /x/>]"),
        ("a == 1 + 2026-12-15", "and[<a == 1 + 2026-12-15>]"),
        ("a == - \"x\"", "and[<a == - \"x\">]"),
        (
            "len(a) + 1 == len(b) - 1",
            "and[<len(a) + 1 == len(b) - 1>]",
        ),
        ("a == count(b, c)", "and[<a == count(b, c)>]"),
        ("a == - 1", "and[{a == number - 1}]"),
        ("a == (1)", "and[<a == (1)>]"),
        ("(a) == 1", "and[<(a) == 1>]"),
        ("(a) == (b)", "and[<(a) == (b)>]"),
        ("a", "and[<a>]"),
        ("\"a and b\"", "and[<\"a and b\">]"),
        ("any(a, b or c)", "and[<any(a, b or c)>]"),
        (". == .and", "and[{. == field .and}]"),
        (".\"a == b\" != 'c'", "and[{.\"a == b\" != text 'c'}]"),
    ] {
        assert_eq!(shape_of(text).as_deref(), Some(expected), "{text}");
    }
}

#[test]
fn levels_are_joined_when_their_parentheses_change_nothing() {
    for (text, expected) in [
        ("a or b and c", "or[<a>, and[<b>, <c>]]"),
        ("(a or b) and c", "and[or[<a>, <b>], <c>]"),
        ("a and (b and (c and d))", "and[<a>, <b>, <c>, <d>]"),
        ("a or not (b or c)", "or[<a>, not or[<b>, <c>]]"),
        ("a or not not (b or c)", "or[<a>, <b>, <c>]"),
        ("not (a and b)", "not and[<a>, <b>]"),
        ("not (not (a || b))", "or[<a>, <b>]"),
        (
            "a = 1 and not (b in [\"x\", -2] or c + 1 > 2)",
            "and[{a == number 1}, not or[{b in text \"x\", number -2}, <c + 1 > 2>]]",
        ),
        ("((a))&&!((b))", "and[<a>, not <b>]"),
    ] {
        assert_eq!(shape_of(text).as_deref(), Some(expected), "{text}");
    }
}

#[test]
fn the_not_of_a_test() {
    let one = |text: &str| {
        let top = form(text).expect("a tree");
        let Part::Level { nodes, .. } = top.part else {
            panic!("the top is a level");
        };
        assert!(!top.not && nodes.len() == 1, "{text}");
        let node = nodes[0].clone();
        (node.not, shape(text, &node), at(text, node.span))
    };
    let told = |not, shape: &str, place: &str| (not, shape.to_owned(), place.to_owned());
    assert_eq!(
        one(" not (tags[*] == \"a\") "),
        told(
            true,
            "not {tags[*] == text \"a\"}",
            "not (tags[*] == \"a\")"
        )
    );
    assert_eq!(one("not not a"), told(false, "<a>", "a"));
    assert_eq!(one("!(a)"), told(true, "not <a>", "a"));
    assert_eq!(one("(not ((a)))"), told(true, "not <a>", "a"));
    assert_eq!(
        one("not (not a > 1)"),
        told(false, "{a > number 1}", "not (not a > 1)")
    );
}

/// Rows and values stand at the places of the tokens that the editor gets.
#[test]
fn places_count_in_utf16() {
    let text = "𝒳 == \"😀😀\" and é.\"😀\"[0] in [\"𝒳\", 7]";
    let tokens = analyze(text, 0, ContainerKind::List, None).tokens;
    let form = form(text).expect("a tree");
    let Part::Level { nodes, .. } = &form.part else {
        panic!("the top is a level");
    };
    let span = |first: usize, last: usize| TextSpan {
        start: tokens[first].span.start,
        end: tokens[last].span.end,
    };
    // The tokens: name, sign, text, `and`, name, dot, text, `[`, 0, `]`, `in`, `[`, text,
    // comma, 7, `]`.
    assert_eq!(form.span, span(0, 15));
    assert_eq!([nodes[0].span, nodes[1].span], [span(0, 2), span(4, 15)]);
    let mut found = Vec::new();
    for node in nodes {
        let Part::Row { field, right, .. } = &node.part else {
            panic!("a row");
        };
        found.push(*field);
        found.extend(right.iter().map(|value| value.span));
    }
    let expected = [
        span(0, 0),
        span(2, 2),
        span(4, 9),
        span(12, 12),
        span(14, 14),
    ];
    assert_eq!(found, expected);
    // A name of two units, and quotes around two characters of two.
    assert_eq!(expected[1], TextSpan { start: 6, end: 12 });
}

#[test]
fn a_text_comes_without_its_quotes() {
    let text = r#"a in ["x\"y", 'it\'s', "\u00e9\ud83d\ude00", 1, null] or b == "" or c == d"#;
    let form = form(text).expect("a tree");
    assert_eq!(texts(&form), ["x\"y", "it's", "é😀", ""]);
}

#[test]
fn five_hundred_nodes() {
    let rows = |count: usize| vec!["a == 1"; count].join(" or ");
    assert_eq!(FORM_NODES_MAX, 500);
    // The level is one of them.
    let most = form(&rows(FORM_NODES_MAX - 1)).expect("a tree");
    let Part::Level { nodes, .. } = most.part else {
        panic!("the top is a level");
    };
    assert_eq!(nodes.len(), FORM_NODES_MAX - 1);
    let more = rows(FORM_NODES_MAX);
    assert!(compile(&more).is_ok() && form(&more).is_none());
    // Levels count wherever they stand.
    let pairs = |count: usize| vec!["(a and b)"; count].join(" or ");
    assert!(form(&pairs(166)).is_some(), "499 nodes");
    assert!(form(&pairs(167)).is_none(), "502 nodes");
}

#[test]
fn a_text_with_an_error_has_none() {
    let mut errors = 0;
    for case in cases() {
        if case["expect"] == "error" {
            let condition = case["condition"].as_str().expect("a text");
            assert_eq!(form(condition), None, "{condition}");
            errors += 1;
        }
    }
    assert_eq!(errors, 71);
    for text in [
        "", "  \n", "a ==", "(a", "a) or (b", "a == \"", "a or", "a . b",
    ] {
        assert_eq!(form(text), None, "{text:?}");
    }
}

#[test]
fn deep_parentheses() {
    let test = || {
        let pairs = |count: usize| format!("{}a == 1{}", "(".repeat(count), ")".repeat(count));
        for count in [190, CONDITION_MAX_DEPTH] {
            let text = pairs(count);
            assert_eq!(shape_of(&text).as_deref(), Some("and[{a == number 1}]"));
        }
        assert_eq!(form(&pairs(CONDITION_MAX_DEPTH + 1)), None);
        // Levels that stay, one in the other.
        let levels = CONDITION_MAX_DEPTH / 2;
        let text = format!("{}a{}", "a or (b and (".repeat(levels), "))".repeat(levels));
        assert!(form(&text).is_some());
        let turned = format!("{}a{}", "not (b or ".repeat(levels), ")".repeat(levels));
        assert!(form(&turned).is_some());
        assert_eq!(form(&("a or ".repeat(10_000) + "a")), None);
        assert!(compile(&("a or ".repeat(10_000) + "a")).is_ok());
    };
    let thread = thread::Builder::new().stack_size(HALF_THE_STACK);
    let thread = thread.spawn(test).expect("a thread starts");
    thread.join().expect("the test passes");
}
