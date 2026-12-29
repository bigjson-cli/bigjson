//! Random conditions for the links of chains, and ways to break a record.
//!
//! `tests/stages_property.rs` takes this file in too. So nothing of the crate is used.

use proptest::prelude::*;
use proptest::sample::select;

/// The fields `a`, `b` and `c`, what is in them, and the record itself.
const PATHS: [&str; 23] = [
    "a",
    "a",
    "a",
    "a",
    "b",
    "b",
    "b",
    "c",
    "c",
    "a.b",
    "a[*]",
    "a[0]",
    "a[-1]",
    "b.b",
    "b[*]",
    "b[*].b",
    "b[1]",
    ".\"b\"",
    "c.b[*]",
    ".",
    "$record.a",
    "json(b).a",
    ".[0]",
];

const COMPARISONS: [&str; 7] = ["==", "!=", "=", ">", ">=", "<", "<="];

const TEXT_TESTS: [&str; 4] = ["contains", "icontains", "startswith", "endswith"];

const KINDS: [&str; 18] = [
    "string",
    "number",
    "integer",
    "boolean",
    "null",
    "array",
    "object",
    "email",
    "uuid",
    "date-time",
    "date",
    "ipv4",
    "url",
    "json",
    "int",
    "numeric",
    "empty",
    "unique",
];

const PATTERNS: [&str; 6] = ["/a/", "/^[1-9]/", "/( and |x)/i", "/b$/", "/[(/]/", "/./"];

/// Literals that need not be in a record.
const LITERALS: [&str; 14] = [
    "1",
    "2",
    "2.5",
    "-3",
    "\"a\"",
    "\"x and y\"",
    "'(b'",
    "\"\"",
    "null",
    "true",
    "false",
    "2026-12-15",
    "2026-12-14T23:59",
    "9007199254740993",
];

/// Tests that read no path. Of a broken record all are known, and of one that is too
/// large only those on `$line`, `$bytes` and `$key` that hold nothing else.
const ON_RECORD: [&str; 45] = [
    // Known of both.
    "$line > 5",
    "$line % 2 == 1",
    "$line in [1, 3, 101, 104]",
    "$line not in [2, 102]",
    "$line is integer",
    "- $line < -3",
    "$bytes > 30",
    "$bytes < 12",
    "$bytes > $line",
    "$bytes",
    "$key == \"a\"",
    "$key != \"a\"",
    "$key contains \"x\"",
    "$key matches /^a/",
    "len($key) == 1",
    "lower($key) in [\"a\", \"k and x\"]",
    "count($key, true) >= 0",
    "text($line) == \"3\"",
    "number($key) != 1",
    "json($key).a != $bytes",
    // Known of a broken record only.
    "$valid",
    "$valid == false",
    "$valid != ($line > 3)",
    "$raw contains \"a\"",
    "$raw icontains \"X\"",
    "$raw startswith \"{\"",
    "$raw matches /\\}$/",
    "$raw is json",
    "len($raw) > 20",
    "len($raw) == $bytes",
    "missing(json($raw).a)",
    "json($raw).a == 1",
    "any(json($raw), $index == 0 and $name == \"a\")",
    "sum(json($raw), 1) > 1",
    "\"a\"",
    "\"x and y\"",
    "(\"b\")",
    "/x|y/",
    "/ppp|\\(b/i",
    // A test in a test: the search in it counts too.
    "(\"a\" and $line > 2) == true",
    "any($key, \"a\")",
    // Without any field.
    "1 == 1",
    "1 + 1 > 2",
    "true",
    "null",
];

fn owned(texts: &'static [&'static str]) -> BoxedStrategy<String> {
    select(texts).prop_map(str::to_owned).boxed()
}

/// A path, or something that is made of one.
fn value(literal: BoxedStrategy<String>) -> BoxedStrategy<String> {
    let path = owned(&PATHS);
    let number = prop_oneof![owned(&["1", "2", "0", "2.5"]), literal];
    prop_oneof![
        12 => path.clone(),
        2 => (select(&["len", "type", "lower", "upper", "number", "text", "json"][..]), path.clone())
            .prop_map(|(function, path)| format!("{function}({path})")),
        2 => (path.clone(), select(&["+", "-", "*", "/", "%"][..]), number)
            .prop_map(|(path, operator, number)| format!("({path} {operator} {number})")),
        1 => path.clone().prop_map(|path| format!("(- {path})")),
        1 => path.clone().prop_map(|path| format!("sum({path}, . + 1)")),
        1 => path.clone().prop_map(|path| format!("({path})")),
        1 => path.clone().prop_map(|path| format!("({path} == 1 or $valid)")),
        1 => path.prop_map(|path| format!("({path} + $line)")),
    ]
    .boxed()
}

/// A test on an item of `any`, `all` or `count`.
fn on_item(literal: BoxedStrategy<String>) -> BoxedStrategy<String> {
    prop_oneof![
        4 => (select(&[".", ".", "b", "len(.)"][..]), select(&COMPARISONS[..]), literal)
            .prop_map(|(item, operator, literal)| format!("{item} {operator} {literal}")),
        2 => owned(&[
            "\"a\"", "/x/", ". is string", "missing(b) and $valid", "$line > 3 or (. == 1)",
            "not (b and .)", "$raw contains \"a\"", "true", ". == $record.a", "$index > 0",
            "$name == \"b\"", "any($record.b, . == 1)", "json(.).a == 1 or .[0] == 1",
        ]),
    ]
    .boxed()
}

/// The smallest part between `and`, `or` and `not`.
fn test(literal: &BoxedStrategy<String>) -> BoxedStrategy<String> {
    let value = value(literal.clone());
    let comparison = || select(&COMPARISONS[..]);
    let list = prop::collection::vec(literal.clone(), 0..4);
    let calls = (
        select(&["any", "all"][..]),
        owned(&PATHS),
        on_item(literal.clone()),
    );
    let counts = (
        owned(&PATHS),
        on_item(literal.clone()),
        comparison(),
        0..3_u8,
    );
    let on_field = prop_oneof![
        // A record without the literal is skipped.
        4 => (owned(&PATHS), literal.clone())
            .prop_map(|(path, literal)| format!("{path} == {literal}")),
        12 => (value.clone(), comparison(), literal.clone())
            .prop_map(|(value, operator, literal)| format!("{value} {operator} {literal}")),
        2 => (literal.clone(), comparison(), value.clone())
            .prop_map(|(literal, operator, value)| format!("{literal} {operator} {value}")),
        3 => (value.clone(), select(&["in", "not in"][..]), list)
            .prop_map(|(value, operator, list)| format!("{value} {operator} [{}]", list.join(", "))),
        3 => (value.clone(), select(&TEXT_TESTS[..]), literal.clone())
            .prop_map(|(value, operator, literal)| format!("{value} {operator} {literal}")),
        1 => (value.clone(), select(&PATTERNS[..]))
            .prop_map(|(value, pattern)| format!("{value} matches {pattern}")),
        3 => (value.clone(), select(&["is", "is not"][..]), select(&KINDS[..]))
            .prop_map(|(value, operator, kind)| format!("{value} {operator} {kind}")),
        2 => (select(&["exists", "missing"][..]), owned(&PATHS))
            .prop_map(|(function, path)| format!("{function}({path})")),
        1 => value.clone(),
        2 => calls.prop_map(|(function, path, test)| format!("{function}({path}, {test})")),
        1 => counts.prop_map(|(path, test, operator, count)| {
            format!("count({path}, {test}) {operator} {count}")
        }),
        1 => (value.clone(), comparison(), value.clone())
            .prop_map(|(left, operator, right)| format!("{left} {operator} {right}")),
        1 => (value, comparison(), select(&["$line", "$bytes", "$valid", "$raw", "$key"][..]))
            .prop_map(|(value, operator, meta)| format!("{value} {operator} {meta}")),
    ];
    prop_oneof![3 => on_field, 2 => owned(&ON_RECORD)].boxed()
}

/// A condition with up to three levels of `and`, `or` and `not` around its tests.
/// `literals` are written as a condition writes them, and mostly taken.
pub(super) fn conditions(literals: Vec<String>) -> BoxedStrategy<String> {
    let literal = if literals.is_empty() {
        owned(&LITERALS)
    } else {
        prop_oneof![4 => select(literals), 1 => owned(&LITERALS)].boxed()
    };
    let test = test(&literal);
    let nested = test.clone().prop_recursive(3, 10, 3, |inner| {
        let joined = |operators: &'static [&'static str]| {
            let parts = prop::collection::vec(inner.clone(), 2..4);
            (parts, select(operators), any::<bool>()).prop_map(|(parts, operator, is_group)| {
                let joined = parts.join(operator);
                if is_group {
                    format!("({joined})")
                } else {
                    joined
                }
            })
        };
        prop_oneof![
            3 => joined(&[" and ", " AND ", " && "]),
            3 => joined(&[" or ", " Or ", "||"]),
            2 => (select(&["not ", "!", "not not ", "! not "][..]), inner.clone())
                .prop_map(|(not, inner)| format!("{not}({inner})")),
            // Only the first test is under `not`.
            1 => inner.prop_map(|inner| format!("not {inner}")),
        ]
    });
    prop_oneof![2 => test, 3 => nested].boxed()
}

/// How many ways there are to break a record. The first seven give one reason of the
/// design spec each, in its order; the last one is a line with blanks.
pub(super) const WAYS: usize = 8;

/// Breaks an object. Most of what stands in it stays in the text.
pub(super) fn broken(object: &str, way: usize) -> Vec<u8> {
    let open = &object[..object.len() - 1];
    let comma = if open.len() > 1 { "," } else { "" };
    let mut text = match way {
        0 => String::new(),
        1 => format!("{open}{comma}\"d\":\"?\"}}"),
        2 => open.to_owned(),
        3 => format!("ppp {object}"),
        4 => format!("{open}{comma}\"d\":\"\\q\"}}"),
        5 => format!("{open}{comma}\"d\":\"x\u{1}\"}}"),
        6 => format!("{object} {object}"),
        _ => " \t ".to_owned(),
    }
    .into_bytes();
    if way == 1 {
        let at = text.len() - 3;
        text[at] = 0xff;
    }
    text
}
