//! What a query gives must not depend on where a value comes from, and must agree with
//! what a condition says (Queries reference, sections 4, 6 and 9).

use std::fmt::Write as _;

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{Content, MetaField, Subject, compile as condition};
use bigjson_core::pass::Candidate;
use bigjson_core::query::{Outputs, compile};
use bigjson_core::save::{Made, Maker};
use bigjson_core::table::{Form, Format, Missing};
use bigjson_core::truth::Truth;
use proptest::prelude::*;
use serde_json::{Value, json};

#[path = "../src/cond/plain.rs"]
#[allow(dead_code, reason = "the tests of conditions use all of it")]
mod plain_conditions;

use plain_conditions::{LINE, Sample, fixed_samples, samples};

/// The outputs of a query, each on a line. One that is not there is `"?"`.
fn outputs(query: &str, record: &str) -> String {
    let made = made(query, record);
    made.unwrap_or_else(|made| panic!("{made:?}: {query}"))
}

/// The same, or how the run has ended otherwise.
fn made(query: &str, record: &str) -> Result<String, Made> {
    let read = compile(query).unwrap_or_else(|error| panic!("{query}: {error:?}"));
    let missing = Missing::write("\"?\"").expect("it is JSON");
    let maker = Outputs::new(
        std::sync::Arc::new(read),
        Form::new(Format::Jsonl, missing, Vec::new()),
    );
    let candidate = Candidate {
        text: Some(record.as_bytes()),
        bytes: record.len() as u64,
        number: Some(LINE),
        key: None,
    };
    let mut out = Vec::new();
    let made = maker.make(&candidate, &mut out, &Cancel::new());
    match made.expect("nothing stops it") {
        Made::Outputs(_) => Ok(String::from_utf8(out).expect("UTF-8")),
        other => Err(other),
    }
}

/// A condition as a filter, as a step, and as a method on a list that holds the record (Queries
/// reference, 17.1).
fn is_the_same_everywhere(sample: &Sample) -> Result<(), TestCaseError> {
    let Sample {
        condition: text,
        record,
        expected,
    } = sample;
    let ways = [
        format!("$.filter({text})"),
        // What the record is to the first one, a value is to this one.
        format!("$.map(it => it).filter({text})"),
        format!("$.map(it => [it].filter({text})).flatMap(it => it)"),
        format!("$.map(it => [it].some({text}) ? it : [])"),
        format!("$.map(it => [it].every({text}) ? it : [])"),
        // Not `??`: the record that is found can be `null`.
        format!("$.map(it => [it].find({text}) == undefined ? [] : it)"),
    ];
    let filter = condition(text).expect("it compiles");
    // A method looks at the compact JSON of the record.
    let whole = made("$.map(it => it)", record);
    let is_compact = whole.as_ref().is_ok_and(|whole| whole.trim_end() == record);
    let searches = filter.reads().meta.contains(&MetaField::Raw);
    for (at, query) in ways.iter().enumerate() {
        let found = made(query, record);
        if expected.is_none() || whole.is_err() {
            prop_assert_eq!(found, Err(Made::Broken), "{} on {}", query, record);
        } else if at == 0 || is_compact || !searches {
            let nothing = if at < 3 { "" } else { "[]\n" };
            let kept = if *expected == Some(true) {
                whole.as_deref().unwrap_or_default()
            } else {
                nothing
            };
            prop_assert_eq!(found, Ok(kept.to_owned()), "{} on {}", query, record);
        }
    }
    Ok(())
}

#[test]
fn the_fixed_conditions_say_the_same_everywhere() {
    let null = Sample {
        condition: ". not in []".to_owned(),
        record: "null".to_owned(),
        expected: Some(true),
    };
    for sample in fixed_samples().into_iter().chain([null]) {
        is_the_same_everywhere(&sample).unwrap_or_else(|error| panic!("{error}"));
    }
}

/// What can be asked of a value, which `@` stands for.
const QUESTIONS: &[&str] = &[
    "@",
    "@.a == 1",
    "@.a.b != \"a\"",
    "missing(@.a) or @.\"a b\" is number",
    "len(@) > 1",
    "len(@.a) == 1",
    "any(@, . == 1 or $name == \"b\")",
    "count(@, exists(.a)) == sum(@, number(.length))",
    "exists(@[0].b)",
    "exists(@[0][1])",
    "@ is empty",
    "@ is unique",
    "@ is integer",
    "@[*] == 1",
    "@[*].a is not null",
    "@[-1] != null",
    "text(@) contains \"1\"",
    "json(@).a == 1 or exists(json(@)[0])",
    "@ + 1 > 1",
    "@ == @",
    "@.a == @.b",
    "lower(@) == @",
];

const TEXTS: &[&str] = &[
    "",
    "a",
    "b",
    "ab",
    "aba",
    "é",
    "😀a",
    " a ",
    "\u{feff}x\n",
    "\"\\\t\u{1}",
    "7",
    "-2.5",
    "+5",
    ".5",
    "5.",
    "007",
    "1e400",
    "null",
    "[1,2]",
    "{\"a\":[1]}",
    "true",
    "2026-12-15",
    "2026-02-30",
    "2026-12-15T08:30:00Z",
    "user@example.com",
    "10.0.0.1",
    "https://example.com/a",
    "123e4567-e89b-12d3-a456-426614174000",
    "İ",
    "ß",
];

/// Numbers as they are written when they are calculated.
const NUMBERS: &[&str] = &[
    "0",
    "1",
    "2",
    "-1",
    "-2",
    "3",
    "0.5",
    "-2.5",
    "2.5",
    "1e+21",
    "1e-7",
    "9007199254740993",
    "18446744073709551615",
    "-9223372036854775808",
    "36893488147419103000",
];

fn text() -> impl Strategy<Value = String> {
    prop::sample::select(TEXTS).prop_map(|text| Value::from(text).to_string())
}

fn number() -> impl Strategy<Value = String> {
    prop::sample::select(NUMBERS).prop_map(str::to_owned)
}

fn scalar() -> impl Strategy<Value = String> {
    prop_oneof![
        3 => text(),
        3 => number(),
        2 => prop::sample::select(&["null", "true", "false", "\"\"", "0"][..]).prop_map(str::to_owned),
    ]
}

/// Lists and objects of values, as JSON. `name` gives names, which can come twice only when
/// `twice` is set.
fn nested(
    scalar: BoxedStrategy<String>,
    names: &'static [&'static str],
    twice: bool,
) -> BoxedStrategy<String> {
    scalar
        .prop_recursive(3, 20, 4, move |inner| {
            let list = prop::collection::vec(inner.clone(), 0..4);
            let member = (prop::sample::select(names), inner);
            let object = prop::collection::vec(member, 0..4);
            prop_oneof![
                list.prop_map(|items| format!("[{}]", items.join(","))),
                object.prop_map(move |members| {
                    let mut seen = Vec::new();
                    let mut made = String::from("{");
                    for (name, value) in members {
                        if twice || !seen.contains(&name) {
                            let comma = if seen.is_empty() { "" } else { "," };
                            let _ = write!(made, "{comma}{name}:{value}");
                            seen.push(name);
                        }
                    }
                    made + "}"
                }),
            ]
        })
        .boxed()
}

/// A value that is written as a query writes what it makes.
fn plain() -> BoxedStrategy<String> {
    let names = &["\"a\"", "\"b\"", "\"é\"", "\"length\"", "\"0\"", "\"a b\""];
    // By themselves scalars are rare in `nested`, and half of the language is about them.
    prop_oneof![scalar(), nested(scalar().boxed(), names, false)].boxed()
}

/// A value in all the ways that JSON allows.
fn wild() -> BoxedStrategy<String> {
    let numbers = prop::sample::select(
        &[
            "1.0",
            "1e2",
            "100",
            "-0",
            "0.0",
            "1e400",
            "1e500",
            "-1e400",
            "9007199254740992.5",
            "9007199254740992",
            "1.50",
        ][..],
    );
    let texts = prop::sample::select(
        &[
            "\"\\u0061\"",
            "\"\\ud800\"",
            "\"\u{fffd}\"",
            "\"\\ud83d\\ude00a\"",
            "\"\\/\"",
        ][..],
    );
    let scalar = prop_oneof![
        3 => scalar(),
        1 => numbers.prop_map(str::to_owned),
        1 => texts.prop_map(str::to_owned),
    ];
    let names = &["\"a\"", "\"\\u0061\"", "\"b\"", "\"é\"", "\"length\""];
    nested(scalar.boxed(), names, true)
}

/// Nearly the same value, or the same one. No name comes twice by this, and all numbers are
/// written as before.
fn nearly(json: &str, change: usize) -> String {
    let changes = [
        ("\"a\"", "\"c\""),
        ("\"b\"", "\"d\""),
        ("\"a\":", "\"e\":"),
        ("\"é\"", "\"ê\""),
        ("null", "false"),
        ("true", "false"),
        ("2.5", "3.5"),
    ];
    match changes.get(change) {
        Some((from, to)) => json.replacen(from, to, 1),
        None => json.to_owned(),
    }
}

/// Two values, often nearly equal.
fn pair(value: fn() -> BoxedStrategy<String>) -> BoxedStrategy<(String, String)> {
    let near = (value(), 0..10_usize).prop_map(|(x, change)| {
        let y = nearly(&x, change);
        (x, y)
    });
    prop_oneof![near, (value(), value())].boxed()
}

/// JSON as a value of a query: the texts of [`plain`] have no escape that a query does not
/// know.
fn literal(json: &str) -> String {
    format!("({json})")
}

/// Every method, function and operator on `X`, some with `Y`.
const BODIES: &[&str] = &[
    "X",
    "[X]",
    "({a: X, b: Y, a: Y})",
    "({...X, ...Y})",
    "[...X, ...Y]",
    "`<${X}|${Y}>`",
    "!X",
    "-X",
    "X + Y",
    "X - Y",
    "X * Y",
    "X / Y",
    "X % Y",
    "X + Y + X",
    "X == Y",
    "X != Y",
    "X === X",
    "X !== Y",
    "X < Y",
    "X <= Y",
    "X > Y",
    "X >= Y",
    "X in Y",
    "\"a\" in X",
    "X && Y",
    "X || Y",
    "X ?? Y",
    "X ? 1 : 2",
    "X.a",
    "X[\"a b\"]",
    "X.a.b",
    "X?.b",
    "X.length",
    "X[0]",
    "X[1]",
    "X[Y]",
    "X[-1]",
    "X[0][0]",
    "X.a[1]",
    "X.map(x => x)",
    "X.map((x, i) => [i, x])",
    "X.map(x => x.a)",
    "[Y].map(y => X.filter(. == y))[0]",
    "[Y].map(y => X.filter(a == y.a and exists(y.a) or . == y[0]))[0]",
    "X.filter($index > 0)",
    "X.filter(any(., $index == 0 and $name != \"a\") or . is integer)",
    "X.filter(text(.) contains \"1\" or len(.) == 2)",
    "X.filter(\"a\" or /1/)",
    "[X, Y].filter(\"\\\"a\\\"\" or . is empty)",
    "[X, Y].map(y => y == undefined ? 0 : y).filter(missing(.a) or .a)",
    "X.flatMap(x => x)",
    "X.flatMap(x => [x, Y])",
    "X.some(. == 1)",
    "X.some(.)",
    "[Y].map(y => X.every(. != y))[0]",
    "[Y].map(y => X.find(. == y))[0]",
    "X.find($index == 1)",
    "X.reduce((a, x) => [a].filter(. != x), Y)",
    "X.reduce((a, x) => a + x)",
    "X.reduce((a, x, i) => [a, x, i])",
    "X.reduce((a, x, i) => [a, i], Y)",
    "X.includes(Y)",
    "X.includes(\"a\")",
    "X.at(0)",
    "X.at(-1)",
    "X.at(Y)",
    "X.slice()",
    "X.slice(1)",
    "X.slice(-2, -1)",
    "X.slice(Y)",
    "X.slice(0, Y)",
    "X.concat(Y)",
    "X.concat(Y, [Y], X)",
    "X.join()",
    "X.join(\"-\")",
    "X.join(Y)",
    "X.startsWith(\"a\")",
    "X.startsWith(Y)",
    "X.endsWith(\"a\")",
    "X.endsWith(Y)",
    "X.toLowerCase()",
    "X.toUpperCase()",
    "X.trim()",
    "X.split(\"\")",
    "X.split(\"a\")",
    "X.split(Y)",
    "X.replaceAll(\"a\", Y)",
    "X.replaceAll(\"\", \"-\")",
    "X.replaceAll(Y, \"$&\")",
    "X.padStart(6)",
    "X.padStart(6, Y)",
    "X.padStart(1, \"😀\")",
    "Number(X)",
    "String(X)",
    "Object.keys(X)",
    "Object.values(X)",
    "Object.entries(X)",
    "Object.fromEntries(X)",
    "Object.fromEntries(Object.entries(X))",
    "Object.fromEntries([[X, Y]])",
    "JSON.parse(X)",
    "JSON.stringify(X)",
    "Array.isArray(X)",
    "Math.floor(X)",
    "Math.ceil(X)",
    "Math.round(X)",
    "Math.trunc(X)",
    "Math.abs(X)",
    "Math.min(X, Y)",
    "Math.max(X, Y, 1)",
    "/a|1/.test(X)",
    "is(X, \"string\")",
    "is(X, \"number\")",
    "is(X, \"integer\")",
    "is(X, \"boolean\")",
    "is(X, \"null\")",
    "is(X, \"array\")",
    "is(X, \"object\")",
    "is(X, \"json\")",
    "is(X, \"numeric\")",
    "is(X, \"empty\")",
    "is(X, \"unique\")",
    "is(X, \"date\")",
];

/// Each member and item handed on by a function, so that the outside is made.
fn made_anew(value: &str) -> String {
    format!(
        "(Array.isArray({value}) ? {value}.map(x => x) \
         : is({value}, \"object\") ? ({{...{value}}}) : {value})"
    )
}

/// `PROPTEST_CASES`, or a number that takes a few seconds in a debug build.
fn cases() -> u32 {
    let cases = std::env::var("PROPTEST_CASES").ok();
    cases.and_then(|cases| cases.parse().ok()).unwrap_or(100)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases()))]

    #[test]
    fn raw_and_made_values_are_one(
        (x, y) in pair(plain),
        bodies in prop::collection::vec(prop::sample::select(BODIES), 16),
    ) {
        let record = json!({ "x": "X", "y": "Y", "tx": x, "ty": y }).to_string();
        let record = record
            .replacen("\"x\":\"X\"", &format!("\"x\":{x}"), 1)
            .replacen("\"y\":\"Y\"", &format!("\"y\":{y}"), 1);
        let ways = [
            ("r.x".to_owned(), "r.y".to_owned()),
            ("JSON.parse(r.tx)".to_owned(), "JSON.parse(r.ty)".to_owned()),
            (literal(&x), literal(&y)),
            (made_anew("r.x"), made_anew("r.y")),
            ("r.x".to_owned(), literal(&y)),
            (literal(&x), "r.y".to_owned()),
        ];
        // Half of the operators ask this, so it is tried on every value.
        for body in bodies.into_iter().chain(["!X"]) {
            let mut all = ways.iter().map(|(x, y)| {
                let named = format!("$.map(r => [{x}, {y}]).map(v => ({}))",
                    body.replace('X', "v[0]").replace('Y', "v[1]"));
                let direct = format!("$.map(r => ({}))", body.replace('X', "\u{1}")
                    .replace('Y', &format!("({y})")).replace('\u{1}', &format!("({x})")));
                (outputs(&direct, &record), outputs(&named, &record), direct)
            });
            let (expected, named, _) = all.next().expect("there is one");
            prop_assert_eq!(&expected, &named, "{} with a name", body);
            for (direct, named, query) in all {
                prop_assert_eq!(&expected, &direct, "{} of {} and {}: {}", body, x, y, query);
                prop_assert_eq!(&expected, &named, "{} with names of {} and {}", body, x, y);
            }
        }
    }

    #[test]
    fn a_condition_says_the_same_everywhere(sample in samples()) {
        is_the_same_everywhere(&sample)?;
    }

    /// A value can be the item or that of a name around it, and be of the file or be made.
    #[test]
    fn a_condition_asks_every_value_in_the_same_way(
        a in prop::option::weighted(0.9, wild()),
        questions in prop::collection::vec(prop::sample::select(QUESTIONS), 8),
    ) {
        let record = a.map_or_else(|| "{}".to_owned(), |a| format!("{{\"a\":{a}}}"));
        // What is made has each name once, so it is compared with what is made.
        let anew = "JSON.parse(JSON.stringify(".to_owned() + &made_anew("r.a") + "))";
        for question in questions {
            let of_item = question.replace("@.", ".").replace('@', ".");
            let of_name = question.replace('@', "v");
            for ways in [&["r.a", "[r.a][0]"][..], &[&anew, &made_anew("r.a")]] {
                let mut answers = Vec::new();
                for way in ways {
                    answers.push(outputs(&format!("$.map(r => [{way}].some({of_item}))"), &record));
                    answers.push(outputs(&format!("$.map(r => {way}).map(v => [0].some({of_name}))"), &record));
                    answers.push(outputs(&format!("$.map(r => [{way}].map(v => [0, 1].every({of_name}))[0])"), &record));
                    let step = format!("$.map(r => {way}).filter({of_item}).map(v => 1)");
                    answers.push(format!("{}\n", !outputs(&step, &record).is_empty()));
                }
                let first = &answers[0];
                prop_assert!(answers.iter().all(|answer| answer == first), "{} on {}: {:?}", question, record, answers);
            }
        }
    }

    #[test]
    fn equal_as_conditions_say((a, b) in pair(wild), is_there in prop::bool::weighted(0.9), way in 0..4) {
        // Often written in another way.
        let b = match way {
            0 => b.replace("1.0", "1").replace("\\u0061", "a").replace(',', " , "),
            // The names in another order.
            1 => serde_json::from_str::<Value>(&b).map_or(b, |value| value.to_string()),
            _ => b,
        };
        let a = is_there.then_some(a);
        let member = a.as_ref().map(|a| format!("\"a\":{a},")).unwrap_or_default();
        let record = format!("{{{member}\"b\":{b}}}");
        let subject = Subject { content: Content::Text(record.as_bytes()), number: None, key: None };
        let says = |text: &str| condition(text).expect("it compiles").test(&subject) == Truth::True;
        let expected = says("a == b");
        let anew = (made_anew("r.a"), made_anew("r.b"));
        for (left, right) in [("r.a", "r.b"), (&anew.0, "r.b"), ("r.a", &anew.1), (&anew.0, &anew.1)] {
            for (operator, expected) in [("==", expected), ("!=", !expected)] {
                let query = format!("$.map(r => {left} {operator} {right})");
                prop_assert_eq!(outputs(&query, &record), format!("{expected}\n"), "{} on {}", query, record);
            }
        }
        // A value that is not there equals nothing, but for the word that asks for it.
        prop_assert!(!says("c == d") && says("c != d"));
        let asks = "$.map(r => [r.c == r.d, r.c != r.d, r.c == undefined, undefined != r.b])";
        prop_assert_eq!(outputs(asks, &record), "[false,true,true,true]\n");
        for operator in ["<", "<=", ">", ">="] {
            let expected = says(&format!("a {operator} b"));
            let query = format!("$.map(r => r.a {operator} r.b)");
            // Conditions compare what looks like a date as a text too.
            prop_assert_eq!(outputs(&query, &record), format!("{expected}\n"), "{} on {}", query, record);
        }
    }

    #[test]
    fn kinds_as_conditions_say(a in prop::option::weighted(0.9, wild())) {
        const KINDS: [&str; 18] = [
            "string", "number", "integer", "boolean", "null", "array", "object", "email", "uuid",
            "date-time", "date", "ipv4", "url", "json", "int", "numeric", "empty", "unique",
        ];
        let record = a.map_or_else(|| "{}".to_owned(), |a| format!("{{\"a\":{a}}}"));
        let subject = Subject { content: Content::Text(record.as_bytes()), number: None, key: None };
        for kind in KINDS {
            let condition = condition(&format!("a is {kind}")).expect("it compiles");
            let expected = condition.test(&subject) == Truth::True;
            for value in ["r.a", &made_anew("r.a")] {
                let query = format!("$.map(r => is({value}, \"{kind}\"))");
                prop_assert_eq!(outputs(&query, &record), format!("{expected}\n"), "{} on {}", query, record);
            }
        }
    }

    /// What the picker finds in a record, and what is read from a value step by step.
    #[test]
    fn links_lead_to_the_same(
        a in wild(),
        links in prop::collection::vec(
            prop::sample::select(&[".a", ".b", "[\"é\"]", "[0]", "[1]", ".length"][..]), 1..4),
    ) {
        let record = format!("{{\"a\":{a}}}");
        // Most links lead to nothing after the first, so each beginning is asked for.
        for count in 1..=links.len() {
            let links = links[..count].concat();
            let picked = outputs(&format!("$.map(r => r.a{links})"), &record);
            let read = outputs(&format!("$.map(r => [r.a]).map(l => l[0]{links})"), &record);
            prop_assert_eq!(picked, read, "{} of {}", links, a);
        }
    }
}
