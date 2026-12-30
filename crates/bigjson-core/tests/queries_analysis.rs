//! What the editor gets of a query: colours, the error, the columns and the offers
//! (Queries reference, 2.2, 12 and 15), and the first query from the fields of a file.

use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use bigjson_core::cond::{self, STACK_BYTES};
use bigjson_core::kind::ContainerKind;
use bigjson_core::path::{FieldPath, FieldStep};
use bigjson_core::profile::{Field, Numbers, Profile, Scalar, SeenType, SeenValue};
use bigjson_core::query::{
    Analysis, Completion, CompletionKind, QueryError, TextSpan, TokenKind, analyze, compile,
    from_fields, is_all,
};
use bigjson_text::{Text, filter_bar, filters, queries};
use proptest::prelude::*;
use serde_json::{Map, Value};

/// Runs a test on a thread with the stack that a query needs.
fn with_a_stack(test: impl FnOnce() + Send) {
    thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(STACK_BYTES);
        let thread = thread.spawn_scoped(scope, test).expect("a thread");
        if let Err(panic) = thread.join() {
            std::panic::resume_unwind(panic);
        }
    });
}

/// A field with the way to it: `[]` stands for the items of a list.
fn field(path: &[&str], presence: f64, types: &[SeenType]) -> Field {
    let step = |&name: &&str| match name {
        "[]" => FieldStep::Each,
        name => FieldStep::Key(name.to_owned()),
    };
    Field {
        path: FieldPath(path.iter().map(step).collect()),
        presence,
        types: types.iter().map(|seen| (*seen, 0.5)).collect(),
        values: Vec::new(),
        numbers: None,
        format: None,
    }
}

fn profile_of(fields: Vec<Field>) -> Profile {
    Profile {
        sampled: 1_000,
        fields,
        ..Profile::default()
    }
}

/// A profile with fields of these names, each a text.
fn named(names: &[&str]) -> Profile {
    let fields = names.iter();
    profile_of(
        fields
            .map(|name| field(&[name], 1.0, &[SeenType::String]))
            .collect(),
    )
}

#[test]
fn a_query_from_the_fields() {
    with_a_stack(|| {
        let mut nested = named(&["id", "user", "items"]);
        nested
            .fields
            .insert(2, field(&["user", "id"], 1.0, &[SeenType::String]));
        let price = field(&["items", "[]", "price"], 1.0, &[SeenType::Number]);
        nested.fields.push(price);
        for (profile, expected, columns) in [
            (named(&["id"]), "$.map(r => ({id: r.id}))", &["id"][..]),
            (
                named(&["id", "ts", "level"]),
                "$.map(r => ({id: r.id, ts: r.ts, level: r.level}))",
                &["id", "ts", "level"],
            ),
            (
                named(&["id", "user-agent", "__proto__", "in"]),
                "$.map(r => ({\n  id: r.id,\n  \"user-agent\": r[\"user-agent\"],\n  \
                 __proto__: r.__proto__,\n  in: r.in\n}))",
                &["id", "user-agent", "__proto__", "in"],
            ),
            (
                named(&["a\"b\\\n\r\n\u{1}'`${é}", "", "größe"]),
                "$.map(r => ({\"a\\\"b\\\\\\n\\r\\n\\u0001'`${é}\": \
                 r[\"a\\\"b\\\\\\n\\r\\n\\u0001'`${é}\"], \"\": r[\"\"], größe: r.größe}))",
                &["a\"b\\\n\r\n\u{1}'`${é}", "", "größe"],
            ),
            // A name with a dot is one name, and those of the language are names too.
            (
                named(&["a.b", "$line", "$"]),
                "$.map(r => ({\"a.b\": r[\"a.b\"], $line: r.$line, $: r.$}))",
                &["a.b", "$line", "$"],
            ),
            // Only the fields of the record itself.
            (
                nested,
                "$.map(r => ({id: r.id, user: r.user, items: r.items}))",
                &["id", "user", "items"],
            ),
        ] {
            let text = from_fields(&profile).expect("it has fields");
            assert_eq!(text, expected);
            let query = compile(&text).unwrap_or_else(|error| panic!("{text}: {error:?}"));
            let found = query.columns().expect("it has columns");
            let found: Vec<_> = found.iter().map(|column| column.name()).collect();
            assert_eq!(found, columns);
        }

        let many = |count: usize, length: usize| {
            let names: Vec<_> = (0..count)
                .map(|at| format!("{at:x>length$}", at = format!("n{at}")))
                .collect();
            named(&names.iter().map(String::as_str).collect::<Vec<_>>())
        };
        let text = from_fields(&many(1_000, 10)).expect("they fit");
        let query = compile(&text).unwrap_or_else(|error| panic!("{error:?}"));
        assert_eq!(query.columns().expect("it has columns").len(), 1_000);

        let not_known = queries::FIELDS_UNKNOWN.as_str();
        let items = field(&["[]", "a"], 1.0, &[SeenType::String]);
        for (profile, message) in [
            (Profile::default(), not_known),
            (profile_of(vec![items]), not_known),
            (many(1_001, 10), queries::TOO_MANY_FIELDS.as_str()),
            (many(1_000, 200), queries::FIELD_NAMES_TOO_LONG.as_str()),
        ] {
            let expected = QueryError {
                message: Text::data(message),
                span: None,
            };
            assert_eq!(from_fields(&profile), Err(expected));
        }
    });
}

/// The fields of the records that the reference, 1, has as its example, and some more.
fn events() -> Profile {
    use SeenType::{Array, Boolean, Integer, Null, Number, Object, String};
    let text = |text: &str| Scalar::String(text.to_owned());
    let number = |number: &str| Scalar::Number(number.to_owned());
    let with_values = |mut field: Field, values: &[(Scalar, f64)]| {
        let values = values.iter().cloned();
        field.values = values
            .map(|(value, share)| SeenValue { value, share })
            .collect();
        field
    };
    let mut latency = field(&["latency_ms"], 0.9996, &[Integer, String, Null]);
    latency.numbers = Some(Numbers {
        minimum: "-3".to_owned(),
        median: "40".to_owned(),
        p95: "800".to_owned(),
        maximum: "9e999".to_owned(),
        estimated: false,
    });
    profile_of(vec![
        field(&["id"], 1.0, &[Integer]),
        field(&["ts"], 1.0, &[String]),
        with_values(
            field(&["level"], 1.0, &[String]),
            &[
                (text("info"), 0.914),
                (text("error"), 0.031),
                (text("a\"'\\\n"), 0.01),
            ],
        ),
        field(&["user"], 0.5, &[Object]),
        field(&["user", "id"], 0.5, &[String]),
        field(&["user", "name"], 0.4, &[String, Null]),
        field(&["user-agent"], 0.5, &[String]),
        latency,
        with_values(
            field(&["code"], 0.0004, &[Integer]),
            &[
                (number("-5"), 0.5),
                (Scalar::Null, 0.25),
                (number("1e999"), 0.1),
                (Scalar::Boolean(true), 0.1),
                (text("low"), 0.05),
            ],
        ),
        field(&["items"], 0.1, &[Array]),
        field(&["items", "[]", "sku"], 1.0, &[String]),
        field(&["items", "[]", "qty"], 1.0, &[Integer]),
        field(&["items", "[]", "parts"], 1.0, &[Array]),
        field(&["items", "[]", "parts", "[]", "size"], 1.0, &[Number]),
        field(&["tags"], 0.5, &[Array]),
        with_values(
            field(&["tags", "[]"], 1.0, &[String]),
            &[(text("beta"), 1.5)],
        ),
        field(&["ok"], 0.5, &[Boolean]),
        field(&["mixed"], 0.5, &[Array, String]),
    ])
}

fn analysed(text: &str) -> Analysis {
    let end = text.encode_utf16().count();
    analyze(text, end, ContainerKind::List, false, Some(&events()))
}

fn offers(text: &str) -> Vec<Completion> {
    analysed(text).completions
}

fn labels(text: &str) -> Vec<String> {
    offers(text).into_iter().map(|offer| offer.label).collect()
}

/// The text with an offer put in.
fn taken(text: &str, offer: &Completion) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    let part = |units: &[u16]| String::from_utf16(units).expect("whole characters");
    let (before, behind) = (&units[..offer.replace.start], &units[offer.replace.end..]);
    part(before) + &offer.insert + &part(behind)
}

/// The text with the first offer put in.
fn accepted(text: &str) -> String {
    let offers = offers(text);
    let offer = offers.first();
    taken(text, offer.unwrap_or_else(|| panic!("{text}: no offer")))
}

const ON_A_LIST: [&str; 12] = [
    "map(f)",
    "filter(condition)",
    "flatMap(f)",
    "some(condition)",
    "every(condition)",
    "find(condition)",
    "reduce(f, start)",
    "includes(x)",
    "at(i)",
    "slice(from, to)",
    "concat(x, …)",
    "join(s)",
];
const ON_A_TEXT: [&str; 11] = [
    "includes(x)",
    "at(i)",
    "slice(from, to)",
    "startsWith(x)",
    "endsWith(x)",
    "toLowerCase()",
    "toUpperCase()",
    "trim()",
    "split(s)",
    "replaceAll(a, b)",
    "padStart(n, s)",
];
const ON_BOTH: [&str; 20] = [
    "map(f)",
    "filter(condition)",
    "flatMap(f)",
    "some(condition)",
    "every(condition)",
    "find(condition)",
    "reduce(f, start)",
    "includes(x)",
    "at(i)",
    "slice(from, to)",
    "concat(x, …)",
    "join(s)",
    "startsWith(x)",
    "endsWith(x)",
    "toLowerCase()",
    "toUpperCase()",
    "trim()",
    "split(s)",
    "replaceAll(a, b)",
    "padStart(n, s)",
];
const FUNCTIONS: [&str; 17] = [
    "Number(x)",
    "String(x)",
    "Object.keys(o)",
    "Object.values(o)",
    "Object.entries(o)",
    "Object.fromEntries(l)",
    "JSON.parse(s)",
    "JSON.stringify(x)",
    "Array.isArray(x)",
    "Math.floor(n)",
    "Math.ceil(n)",
    "Math.round(n)",
    "Math.trunc(n)",
    "Math.abs(n)",
    "Math.min(n, …)",
    "Math.max(n, …)",
    "is(x, \"kind\")",
];
const RECORD: [&str; 11] = [
    "id",
    "ts",
    "level",
    "user",
    "user-agent",
    "latency_ms",
    "code",
    "items",
    "tags",
    "ok",
    "mixed",
];
const ITEM: [&str; 3] = ["sku", "qty", "parts"];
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

/// The names, and then what can stand behind them wherever a value can.
fn values<'a>(names: &[&'a str]) -> Vec<&'a str> {
    [names, &["$line", "$bytes"], &FUNCTIONS].concat()
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table")]
fn every_place_has_its_offers() {
    with_a_stack(|| {
        let kinds = KINDS.map(|kind| format!("\"{kind}\""));
        let kinds: Vec<_> = kinds.iter().map(String::as_str).collect();
        let starts = [
            queries::START_FROM_FIELDS.as_str(),
            "$.map(r => ",
            "$.filter(",
        ];
        let steps = ["map(", "filter(", "flatMap("];
        let levels = ["\"info\"", "\"error\"", r#""a\"'\\\n""#];
        let nothing: Vec<&str> = Vec::new();
        for (text, expected) in [
            // The text is empty.
            ("", starts.to_vec()),
            (" \n// a\n", starts.to_vec()),
            ("$", starts[1..].to_vec()),
            // Behind `$.`, or a step and a dot.
            ("$.", steps.to_vec()),
            ("$ // a\n .", steps.to_vec()),
            ("$.map(r => r.id).", steps.to_vec()),
            ("$.map(r => r.id).filter((.)).fl", vec!["flatMap("]),
            // Behind a value and a dot.
            ("$.map(r => r.", RECORD.to_vec()),
            ("$.map(r => r?.", RECORD.to_vec()),
            ("$.map(r => r.user.", vec!["id", "name"]),
            ("$.map(r => r.ts.", ON_A_TEXT.to_vec()),
            ("$.map(r => r.tags.", ON_A_LIST.to_vec()),
            ("$.map(r => r.mixed.", ON_BOTH.to_vec()),
            ("$.map(r => r.id.", nothing.clone()),
            ("$.map(r => r.none.", ON_BOTH.to_vec()),
            // Inside of `["`.
            ("$.map(r => r[\"", RECORD.to_vec()),
            ("$.map(r => r.user?.['", vec!["id", "name"]),
            ("$.map(r => r.id[\"", nothing.clone()),
            // Where a value can stand.
            ("$.map(r => ", values(&["r"])),
            (
                "$.map(r => r.items.map((i, at) => ",
                values(&["i", "at", "r"]),
            ),
            (
                "$.map(r => r.items.reduce((sum, i, at) => sum + ",
                values(&["sum", "i", "at", "r"]),
            ),
            ("$.map(r => r.items.map(r => ", values(&["r"])),
            ("$.map(r => r.items.map(i => i.qty).at(", values(&["r"])),
            ("$.map(r => r.items.reduce((a, i) => a, ", values(&["r"])),
            ("$.map(r => ({a: r.id, b: ", values(&["r"])),
            ("$.map(r => ({...", values(&["r"])),
            ("$.map(r => [r.id, ", values(&["r"])),
            ("$.map(r => [...", values(&["r"])),
            ("$.map(r => `a ${", values(&["r"])),
            // The `}` ends the `${`, whatever is open in it.
            ("$.map(r => [`${(r.a} b`, ", values(&["r"])),
            ("$.map(r => r.ok ? ", values(&["r"])),
            ("$.map(r => r.ok ? 1 : ", values(&["r"])),
            ("$.map(r => (", values(&["r"])),
            ("$.map(r => !", values(&["r"])),
            ("$.map(r => \"a\" in ", values(&["r"])),
            ("$.map(r => r.items[", values(&["r"])),
            ("$.map(r => r.items?.[", values(&["r"])),
            ("$.map(r => r.id - ", values(&["r"])),
            ("$.map(r => r.id + -", values(&["r"])),
            ("$.map(r => r.id && !", values(&["r"])),
            ("$.map(r => Math.max(r.id, ", values(&["r"])),
            ("$.map(r => /a/.test(", values(&["r"])),
            ("$.map(r => is(", values(&["r"])),
            ("$.map(r => r.ts.slice(1, ", values(&["r"])),
            // Behind a comparison with a member that is known.
            (
                "$.map(r => r.level == ",
                [&levels[..], &values(&["r"])].concat(),
            ),
            (
                "$.map(r => r.ok && r[\"level\"] !== ",
                [&levels[..], &values(&["r"])].concat(),
            ),
            (
                "$.map(r => r.tags.map(t => t != ",
                [&["\"beta\""][..], &values(&["t", "r"])].concat(),
            ),
            (
                "$.map(r => r.code == ",
                [&["-5", "null", "true", "\"low\""][..], &values(&["r"])].concat(),
            ),
            (
                "$.map(r => r.latency_ms == ",
                [&["-3", "40", "800"][..], &values(&["r"])].concat(),
            ),
            ("$.map(r => r.latency_ms == \"", nothing.clone()),
            ("$.map(r => r.level == \"", levels.to_vec()),
            ("$.map(r => r.code == \"", vec!["\"low\""]),
            ("$.map(r => 1 + r.code == ", values(&["r"])),
            ("$.map(r => !r.code == ", values(&["r"])),
            ("$.map(r => r.level > ", values(&["r"])),
            ("$.map(r => r.user == ", values(&["r"])),
            // The second argument of `is(`.
            ("$.map(r => is(r.ts, ", kinds.clone()),
            ("$.map(r => is([r.ts, 1], \"", kinds),
            // The first argument of a method that takes a function.
            ("$.map(", vec!["x => "]),
            ("$.map(r => r).flatMap(", vec!["x => "]),
            ("$.map(r => r.items.map(", vec!["x => "]),
            ("$.map(x => x.items.map(", vec!["y => "]),
            (
                "$.map(x => x.items.map(y => y.parts.flatMap(",
                vec!["z => "],
            ),
            (
                "$.map(x => x.items.map(y => y.parts.flatMap(z => z.a.map(",
                nothing.clone(),
            ),
            ("$.map(y => y.items.reduce(", vec!["(x, z) => "]),
            // Behind the name of a group of functions, and behind a pattern.
            ("$.map(r => Object.", FUNCTIONS[2..6].to_vec()),
            (
                "$.map(r => Math.m",
                vec!["Math.min(n, …)", "Math.max(n, …)"],
            ),
            ("$.map(r => /a/i.", vec!["test(s)"]),
        ] {
            assert_eq!(labels(text), expected, "{text}");
        }

        // Nothing fits, or it would be a mistake.
        for text in [
            // A comment, a text, a number, a pattern.
            "// a",
            "$.map(r => r.a // r.",
            "$.map(r => /* r.",
            "$.map(r => \"us",
            "$.map(r => ({\"us",
            "$.map(r => 12",
            "$.map(r => 1a",
            "$.map(r => /us",
            "$.map(r => /us/i",
            "$.map(r => `us",
            "$.map(r => `${r.id} us",
            "$.map(r => `${r.id}",
            "$.map(r => `\\q us",
            "$.map(r => r.level == \"info\"",
            // Behind a value.
            "$.map(r => r ",
            "$.map(r => r.items[0]",
            "$.map(r => (r.a) ",
            // The names of a function and of members, and other arguments.
            "$.map((",
            "$.map(r => r.items.map((",
            "$.map(r => r.items.map((i, ",
            "$.map(r => {",
            "$.map(r => ({",
            "$.map(r => ({a: 1, ",
            "$.map(r => r.items.map(i => i, ",
            "$.map(r => r.ts.trim(",
            "$.map(r => r.ts.at(1, ",
            "$.map(r => is(r.ts, \"int\", ",
            "$.map(r => (r, ",
            "$.map(r => r.a[0, ",
            "$.map(r => Math.floor(...",
            // Outside of a function.
            "$.map(r => r.a, ",
            "$ + ",
            "Math.max(",
            "r.",
            "[",
            "\"",
            "$?.",
            // What the language does not have.
            "$.sort(",
            "$.map(r => is.",
            "$.map(r => Math?.",
            "$.map(r => $.",
            "$.map(r => r.a = ",
            "$.map(r => typeof ",
            "$.map(r => # ",
            "$.map(r => + .",
            // A sign that does not fit what stands before it.
            "$.map(r => r.a !",
            "$.map(r => (r.a) !",
            "$.map(r => * ",
            "$.map(r => (== ",
            "$.map(r => r.a + && ",
            "$.map(r => in ",
            // A name is missing behind the dot.
            "$.map(r => r.[",
            "$.map(r => r.[\"",
            "$.map(r => r.[1, ",
            "$.map(r => r.(",
            "$.map(r => r?.(",
            "$.map(r => r.!",
            "$.map(r => r.-",
        ] {
            assert_eq!(labels(text), nothing, "{text}");
        }
    });
}

/// A `!` behind a value is half of a `!=`, and a name is missing behind a `.` or stands
/// there already.
#[test]
fn nothing_is_offered_where_nothing_fits() {
    with_a_stack(|| {
        for value in [
            "r.a",
            "r.level",
            "r.items[0]",
            "r?.a",
            "(r.a)",
            "r",
            "\"a\"",
            "1",
        ] {
            for typed in ["", "r", "$l", "Ma"] {
                for behind in [" ", " !", " ! ", "!"] {
                    let text = format!("$.map(r => {value}{behind}{typed}");
                    let expected: [&str; 0] = [];
                    assert_eq!(labels(&text), expected, "{text}");
                }
            }
        }
        for behind in [
            ".[", ".[r", ".[\"", ".[\"le", ".[ ", ".[0, ", "?.a.[", ".items.[",
        ] {
            let text = format!("$.map(r => r{behind}");
            assert!(labels(&text).is_empty(), "{text}: {:?}", labels(&text));
        }
        // What is behind the whole sign, or behind a sign before a value, is offered.
        let levels = labels("$.map(r => r.level != ");
        assert_eq!(levels, labels("$.map(r => r.level !="));
        assert_eq!(levels.first().map(String::as_str), Some("\"info\""));
        assert!(levels.iter().any(|label| label == "r"));
        for text in ["$.map(r => !", "$.map(r => r.a && !", "$.map(r => r?.["] {
            assert!(labels(text).iter().any(|label| label == "r"), "{text}");
        }
    });
}

#[test]
fn what_is_put_in_is_what_is_meant() {
    with_a_stack(|| {
        for (text, expected) in [
            ("$", "$.map(r => "),
            ("$.ma", "$.map("),
            ("$.map(r => r.US", "$.map(r => r.user"),
            ("$.map(r => r[\"user", "$.map(r => r[\"user-agent\"]"),
            ("$.map(r => r['us", "$.map(r => r['user']"),
            ("$.map(r => r.ts.tr", "$.map(r => r.ts.trim()"),
            ("$.map(r => r.ts.sl", "$.map(r => r.ts.slice("),
            ("$.map(r => Math.fl", "$.map(r => Math.floor("),
            ("$.map(r => math.fl", "$.map(r => math.flatMap("),
            ("$.map(r => ma", "$.map(r => Math.floor("),
            ("$.map(r => $b", "$.map(r => $bytes"),
            ("$.map(rec => 1 + re", "$.map(rec => 1 + rec"),
            (
                "$.map(r => r.level == er",
                "$.map(r => r.level == \"error\"",
            ),
            (
                "$.map(r => r.level == \"er",
                "$.map(r => r.level == \"error\"",
            ),
            ("$.map(r => r.level == 'a", r"$.map(r => r.level == 'a"),
            (
                "$.map(r => is(r.ts, \"da",
                "$.map(r => is(r.ts, \"date-time\"",
            ),
            (
                "$.map(r => is(r.ts, 'time",
                "$.map(r => is(r.ts, 'date-time'",
            ),
            (
                "$.map(r => is(r.ts, da",
                "$.map(r => is(r.ts, \"date-time\"",
            ),
            // Places count UTF-16 units.
            (
                "/* 😀 */ $.map(r => \"😀\" + r.us",
                "/* 😀 */ $.map(r => \"😀\" + r.user",
            ),
        ] {
            let expected = if text.ends_with("'a") {
                // Its quote is that of the user.
                "$.map(r => r.level == 'a\"\\'\\\\\\n'"
            } else {
                expected
            };
            assert_eq!(accepted(text), expected, "{text}");
        }
        let offers = offers("");
        assert_eq!(Ok(&offers[0].insert), from_fields(&events()).as_ref());

        // Only the text before the cursor counts, and only that is replaced.
        let text = "$.map(r => r.us + 1)";
        let place = |offer: &Completion| (offer.replace.start, offer.replace.end);
        let profile = events();
        let at = |cursor: usize| analyze(text, cursor, ContainerKind::List, false, Some(&profile));
        let found = at(15).completions;
        assert_eq!(
            (found[0].label.as_str(), place(&found[0])),
            ("user", (13, 15))
        );
        assert_eq!(taken(text, &found[0]), "$.map(r => r.user + 1)");
        assert_eq!(at(14).completions[0].replace.end, 14);
        assert_eq!(at(usize::MAX).completions, []);
        let half = analyze("$.map(r => '😀", 13, ContainerKind::List, false, None);
        assert_eq!(half.completions, []);
    });
}

#[test]
fn an_offer_says_what_it_is() {
    with_a_stack(|| {
        // The page finds the query from the fields by this: the other offers of a whole query
        // are what they insert.
        let says = offers("")
            .into_iter()
            .map(|offer| offer.label != offer.insert);
        assert_eq!(says.collect::<Vec<_>>(), [true, false, false]);
        let described = |text: &str| -> Vec<_> {
            let offers = offers(text).into_iter();
            offers
                .map(|offer| (offer.label, offer.kind, offer.detail))
                .collect()
        };
        let one = |label: &str, kind: CompletionKind, detail: &str| {
            (label.to_owned(), kind, detail.to_owned())
        };
        use CompletionKind::{Field, Function, Method, Query, Record, Type, Value};
        assert_eq!(
            described("")[0],
            one(queries::START_FROM_FIELDS.as_str(), Query, "")
        );
        assert_eq!(described("$.fi"), [one("filter(", Method, "")]);
        assert_eq!(
            described("$.map(r => r.lev"),
            [one(
                "level",
                Field,
                &format!("{} · 100%", filters::TYPE_STR)
            )]
        );
        assert_eq!(
            described("$.map(r => r.lat"),
            [one(
                "latency_ms",
                Field,
                &format!("{} · ≈>99.9%", filters::TYPE_MIX)
            )]
        );
        assert_eq!(
            described("$.map(r => r.ts.tri"),
            [one("trim()", Method, "")]
        );
        assert_eq!(
            described("$.map(r => isx || i"),
            [one("is(x, \"kind\")", Function, "")]
        );
        assert_eq!(
            described(
                "$.map(r => ({a: r.level, b: {}, c: [1].filter(.), d: 1, e: r.none, ...r.user})).map(x => x."
            ),
            [
                one("a", Field, &format!("{} · 100%", filters::TYPE_STR)),
                one("b", Field, filters::TYPE_OBJ.as_str()),
                one("c", Field, ""),
                one("d", Field, ""),
                one("e", Field, ""),
                one("id", Field, &format!("{} · ≈50%", filters::TYPE_STR)),
                one("name", Field, &format!("{} · ≈40%", filters::TYPE_STR)),
            ]
        );
        assert_eq!(
            described("$.map(rr => rr.items.reduce((ra, rb, rc) => r")[..4],
            [
                one("ra", Field, queries::NAME_RESULT.as_str()),
                one("rb", Field, queries::NAME_ITEM.as_str()),
                one("rc", Field, queries::NAME_POSITION.as_str()),
                one("rr", Field, queries::NAME_RECORD.as_str()),
            ]
        );
        assert_eq!(
            described("$.map(r => $l"),
            [one("$line", Record, filter_bar::RECORD_NUMBER.as_str())]
        );
        assert_eq!(
            described("$.map(r => r.level == inf"),
            [one("\"info\"", Value, "≈91.4%")]
        );
        assert_eq!(
            described("$.map(r => is(r, uu"),
            [one("\"uuid\"", Type, "")]
        );
        assert_eq!(described("$.map(")[0].1, Query);

        let whole = Profile {
            whole: true,
            ..events()
        };
        let text = "$.map(r => r.ok";
        let exact = analyze(&text[..14], 14, ContainerKind::List, false, Some(&whole));
        assert_eq!(
            exact.completions[0].detail,
            format!("{} · 50%", filters::TYPE_BOOL)
        );

        // The name of the member, and an analysis without a profile.
        let bare = |text: &str, container| -> Vec<_> {
            let found = analyze(text, text.len(), container, false, None).completions;
            found.into_iter().map(|offer| offer.label).collect()
        };
        assert_eq!(
            bare("$.map(r => $", ContainerKind::Object),
            ["$line", "$bytes", "$key"]
        );
        assert_eq!(
            bare("$.map(r => $", ContainerKind::List),
            ["$line", "$bytes"]
        );
        assert_eq!(bare("", ContainerKind::List), ["$.map(r => ", "$.filter("]);
        assert_eq!(bare("$.map(r => r.", ContainerKind::List), ON_BOTH);
        assert_eq!(
            bare("$.map(r => ({a: 1})).map(x => x.", ContainerKind::List),
            ["a"]
        );
    });
}

#[test]
fn the_typed_part_filters() {
    with_a_stack(|| {
        let names = [
            "agent",
            "user_agent",
            "user-agent",
            "userAgent",
            "AGENTS",
            "useragent",
        ];
        let profile = named(&names);
        let labels = |typed: &str| -> Vec<_> {
            let text = format!("$.map(r => r.{typed}");
            let found = analyze(
                &text,
                text.len(),
                ContainerKind::List,
                false,
                Some(&profile),
            );
            found
                .completions
                .into_iter()
                .map(|offer| offer.label)
                .collect()
        };
        assert_eq!(
            labels("ag"),
            ["agent", "AGENTS", "user_agent", "user-agent", "userAgent"]
        );
        // The one that is typed is left out.
        assert_eq!(
            labels("agent"),
            ["AGENTS", "user_agent", "user-agent", "userAgent"]
        );
        assert_eq!(labels("AGENT")[0], "agent");
        assert_eq!(labels("serag"), Vec::<String>::new());

        let many: Vec<_> = (0..300).map(|at| format!("a_b{at}")).collect();
        let many = named(&many.iter().map(String::as_str).collect::<Vec<_>>());
        for (text, first) in [("$.map(r => r.", "a_b0"), ("$.map(r => r.b2", "a_b2")] {
            let found = analyze(text, text.len(), ContainerKind::List, false, Some(&many));
            assert_eq!(found.completions.len(), 100);
            assert_eq!(found.completions[0].label, first);
        }
        // Those that begin with it, and of the others as many as there is room for.
        let both: Vec<_> = (0..180)
            .map(|at| {
                if at % 3 == 0 {
                    format!("b{at}")
                } else {
                    format!("a_b{at}")
                }
            })
            .collect();
        let both = named(&both.iter().map(String::as_str).collect::<Vec<_>>());
        let text = "$.map(r => r.b";
        let found = analyze(text, text.len(), ContainerKind::List, false, Some(&both));
        let found: Vec<_> = found.completions.iter().map(|offer| &offer.label).collect();
        assert_eq!(
            (found.len(), found[59].as_str(), found[60].as_str()),
            (100, "b177", "a_b1")
        );
    });
}

#[test]
fn offers_follow_the_steps() {
    with_a_stack(|| {
        assert_eq!(
            labels("$.map(r => ({a: r.user})).map(x => x.a."),
            ["id", "name"]
        );
    });
}

#[test]
fn items_of_a_list() {
    with_a_stack(|| {
        let text = "$.flatMap(r => r.items.filter(qty > 1).map(i => i.";
        assert_eq!(labels(text), ITEM);
    });
}

#[test]
fn what_is_known_of_a_value() {
    with_a_stack(|| {
        let user = &["id", "name"][..];
        for (text, expected) in [
            // The name of a step, behind filters and behind other steps.
            ("$.filter(ok).filter(ok).map(x => x.", &RECORD[..]),
            ("$.map(r => r).map(x => x.", &ON_BOTH),
            ("$.flatMap(r => r.items).map(x => x.", &ON_BOTH),
            ("$.map(r => ({a: r.user})).filter(a).map(x => x.", &["a"]),
            ("$.map(r => ((({a: r.user})))).map(x => (x).a.", user),
            // An object: its last value counts, and the members of others in it.
            (
                "$.map(r => ({u: r.id, r, 'u': r.user, \"b c\": 1})).map(x => x.",
                &["u", "r", "b c"],
            ),
            (
                "$.map(r => ({u: r.id, r, 'u': r.user, \"b c\": 1})).map(x => x.u.",
                user,
            ),
            ("$.map(r => ({r})).map(x => x.r.user.", user),
            (
                "$.map(r => ({...r.user, id: r.user, ...1})).map(x => x.",
                user,
            ),
            ("$.map(r => ({...r.user, id: r.user})).map(x => x.id.", user),
            // The last one is that of the spread.
            (
                "$.map(r => ({id: r.user, ...r.user})).map(x => x.id.",
                &ON_A_TEXT,
            ),
            ("$.map(r => ({a: {b: r.user}})).map(x => x.a.b.", user),
            ("$.map(r => ({a: r.id + r.user})).map(x => x.a.", &ON_BOTH),
            (
                "$.map(r => ({a: r.ok ? r.user : r.user})).map(x => x.a.",
                &ON_BOTH,
            ),
            ("$.map(r => ({a: `${r.a}`, b: r.user})).map(x => x.b.", user),
            // Lists and their items.
            ("$.map(r => r.items.map((x, i) => x.", &ITEM),
            ("$.map(r => r.items.map((x, i) => i.", &ON_BOTH),
            ("$.map(r => r.items.map(i => i.parts.map(p => p.", &["size"]),
            ("$.map(r => r.items.reduce((sum, i) => i.", &ITEM),
            ("$.map(r => r.items.reduce((sum, i) => sum.", &ON_BOTH),
            ("$.map(r => r.items.find(ok).", &ITEM),
            ("$.map(r => r.items.at(-1).", &ITEM),
            (
                "$.map(r => r.items.slice(1, 2).concat(r.tags).at(0).",
                &ITEM,
            ),
            (
                "$.map(r => r.items.map(i => ({n: i.parts})).find(n).",
                &["n"],
            ),
            (
                "$.map(r => r.items.map(i => ({n: i.parts})).find(n).n.at(0).",
                &["size"],
            ),
            ("$.map(r => r.tags.at(0).", &ON_A_TEXT),
            ("$.map(r => r.ts.slice(1).", &ON_A_TEXT),
            ("$.map(r => r.items.filter(ok).", &ON_A_LIST),
            // An inner name hides an outer one.
            ("$.map(r => r.items.map(r => r.", &ITEM),
            ("$.map(r => r.items.map(r => r.sku).at(r.", &RECORD),
            // In brackets, and what is no more than close to it.
            ("$.map(r => r[\"user\"].", user),
            ("$.map(r => r[`user`].", user),
            ("$.map(r => r?.[\"items\"].at(0).", &ITEM),
            ("$.map(r => r[r.user].", &ON_BOTH),
            ("$.map(r => r.items[0].", &ON_BOTH),
            ("$.map(r => (r.user).", user),
            ("$.map(r => (r.id, r.user).", &ON_BOTH),
            ("$.map(r => String(r.user).", &ON_BOTH),
            ("$.map(r => \"a\".", &ON_BOTH),
            ("$.map(r => 1 .", &ON_BOTH),
            ("$.map(r => `${r.user}`.", &ON_BOTH),
            ("$.map(r => [r.user].", &ON_BOTH),
            ("$.map(r => r /* a. */ . /* b */ user // c.\n .", user),
            ("$.map(r => r.items.map(i => `${i.", &ITEM),
        ] {
            assert_eq!(labels(text), expected, "{text}");
        }
    });
}

#[test]
fn members_come_before_methods() {
    with_a_stack(|| {
        use SeenType::{Object, String};
        let profile = profile_of(vec![
            field(&["both"], 1.0, &[String, Object]),
            field(&["both", "zone"], 1.0, &[String]),
            field(&["both", "trim_at"], 1.0, &[String]),
        ]);
        let labels = |text: &str| -> Vec<_> {
            let found = analyze(text, text.len(), ContainerKind::List, false, Some(&profile));
            let offers = found.completions.into_iter();
            offers.map(|offer| offer.label).collect()
        };
        let expected = [&["zone", "trim_at"][..], &ON_A_TEXT].concat();
        assert_eq!(labels("$.map(r => r.both."), expected);
        assert_eq!(labels("$.map(r => r.both.tr"), ["trim_at", "trim()"]);
    });
}

#[test]
fn names_that_look_alike_are_told_apart() {
    with_a_stack(|| {
        use SeenType::{Object, String};
        // The same length, and the same first and last letters.
        let [a, b, c] = [
            "prefix__a__suffix__",
            "prefix__b__suffix__",
            "prefix__c__suffix__",
        ];
        let profile = profile_of(vec![
            field(&[a], 1.0, &[Object]),
            field(&[a, "of_a"], 1.0, &[String]),
            field(&[b], 1.0, &[Object]),
            field(&[b, "of_b"], 1.0, &[String]),
        ]);
        let labels = |name: &str| -> Vec<_> {
            let text = format!("$.map(r => r.{name}.");
            let found = analyze(
                &text,
                text.len(),
                ContainerKind::List,
                false,
                Some(&profile),
            );
            let offers = found.completions.into_iter();
            offers.map(|offer| offer.label).collect()
        };
        assert_eq!(labels(a), ["of_a"]);
        assert_eq!(labels(b), ["of_b"]);
        // Nothing is known of it.
        assert_eq!(labels(c), ON_BOTH);
    });
}

#[test]
fn signs_stand_for_what_turns_a_text() {
    with_a_stack(|| {
        let name = "a\u{202e}b\u{7}\u{2066}";
        let mut profile = named(&[name]);
        profile.fields[0].values = vec![SeenValue {
            value: Scalar::String("x\u{200f}\u{85}y".to_owned()),
            share: 1.0,
        }];
        let first = |text: &str| {
            let found = analyze(text, text.len(), ContainerKind::List, false, Some(&profile));
            let offer = found.completions.into_iter().next().expect("an offer");
            (offer.label, offer.insert)
        };
        // What is put in is the name as it is.
        let shown = "a\u{fffd}b\u{2407}\u{fffd}".to_owned();
        let quoted = "\"a\u{202e}b\\u0007\u{2066}\"";
        assert_eq!(first("$.map(r => r."), (shown, format!("[{quoted}]")));
        assert_eq!(
            first(&format!("$.map(r => r[{quoted}] == ")),
            (
                "\"x\u{fffd}\u{fffd}y\"".to_owned(),
                "\"x\u{200f}\u{85}y\"".to_owned()
            )
        );
        let error = |text: &str| {
            analysed(text)
                .error
                .expect("it is wrong")
                .message
                .to_string()
        };
        assert_eq!(
            error("$.map(r => \u{202e})"),
            queries::unexpected("\u{fffd}").as_str()
        );
        assert_eq!(
            error("$.map(r => \u{61c})"),
            queries::unexpected("\u{fffd}").as_str()
        );
        assert_eq!(
            error("$.map(r => \u{200b})"),
            queries::unexpected("\u{200b}").as_str()
        );
    });
}

#[test]
fn a_text_that_is_too_long_is_not_read() {
    with_a_stack(|| {
        for text in ["r.".repeat(200_000), " ".repeat(256 * 1024 + 1)] {
            let text = format!("$.map(r => r.a + {text}");
            for is_table in [false, true] {
                let end = text.len();
                let profile = events();
                let found = analyze(&text, end, ContainerKind::List, is_table, Some(&profile));
                let error = QueryError {
                    message: queries::TOO_LONG.clone(),
                    span: None,
                };
                let expected = Analysis {
                    tokens: Vec::new(),
                    error: Some(error),
                    completions: Vec::new(),
                    columns: None,
                    whole: false,
                };
                assert_eq!(found, expected);
            }
        }
        // The longest one is read.
        let text = format!("{}$.", " ".repeat(256 * 1024 - 2));
        assert_eq!(labels(&text).len(), 3);
    });
}

#[test]
fn a_name_that_is_no_word() {
    with_a_stack(|| {
        for (text, expected) in [
            ("$.map(r => r.us", "$.map(r => r[\"user-agent\"]"),
            ("$.map(r => r . us", "$.map(r => r [\"user-agent\"]"),
            ("$.map(r => r?.us", "$.map(r => r?.[\"user-agent\"]"),
        ] {
            let found = offers(text);
            let offer = found.iter().find(|offer| offer.label == "user-agent");
            let result = taken(text, offer.expect("it is offered"));
            assert_eq!(result, expected);
            assert!(compile(&format!("{result})")).is_ok());
        }
    });
}

// --------------------------------------------------------------- in a condition

/// The offers are those of the filter bar, with what is known at the place.
#[test]
fn a_condition_has_the_offers_of_conditions() {
    let bar = |text: &str| -> Vec<_> {
        let found = cond::analyze(text, text.len(), ContainerKind::List, Some(&events()));
        found
            .completions
            .into_iter()
            .map(|offer| offer.label)
            .collect()
    };
    let first = |text: &str, count: usize| -> Vec<String> {
        let mut labels = labels(text);
        labels.truncate(count);
        labels
    };
    with_a_stack(|| {
        // A step at the record.
        for text in [
            "",
            "le",
            "level",
            "level ",
            "level == ",
            "level == \"er",
            "ok and us",
            "items[*].q",
            "latency_ms > ",
            "$l",
            "any(items, ",
            "any(items, pa",
            "ts is da",
            "(",
            "$record.us",
        ] {
            assert!(!bar(text).is_empty(), "{text}");
            for before in ["$.filter(", "$.filter(ok).filter( ok) /* é */.filter("] {
                assert_eq!(
                    labels(&format!("{before}{text}")),
                    bar(text),
                    "{before}{text}"
                );
            }
        }
        for (text, expected) in [
            // The names, the inner ones first, and what is known of the item.
            (
                "$.map(r => r.items.filter(",
                &["r", "sku", "qty", "parts"][..],
            ),
            (
                "$.map(r => r.items.map((x, i) => x.parts.some(",
                &["x", "i", "r", "size"],
            ),
            (
                "$.map(r => r.items.map(r => r.parts.some(",
                &["r", "size", "exists(path)"],
            ),
            (
                "$.map(r => r.items.slice(1).filter(ok).find(",
                &["r", "sku"],
            ),
            ("$.map(r => r.user.some(", &["r", "exists(path)"]),
            // What the step before gave.
            (
                "$.map(r => ({a: r.user, b: {c: 1}, l: r.items})).filter(",
                &["a", "a.id", "a.name", "b", "b.c", "l", "l[].sku"],
            ),
            ("$.map(r => ({a: r.user})).filter(a.", &["a.id", "a.name"]),
            (
                "$.map(r => ({a: r.level})).filter(a == ",
                &["\"info\"", "\"error\""],
            ),
            (
                "$.map(r => ({a: r.items.map(x => ({p: x.sku}))})).filter(any(a, ",
                &["p"],
            ),
            ("$.flatMap(r => r.items).filter(", &["exists(path)"]),
            // Behind a name and behind `$record`.
            ("$.map(r => r.items.filter(qty > r.la", &["r.latency_ms"]),
            // An inner name hides an outer one, and what is known of that.
            (
                "$.map(r => r.items.map(r => r.parts.some(r.",
                &["r.sku", "r.qty", "r.parts"],
            ),
            (
                "$.map(r => r.items.filter(sku == r.level or r.level == ",
                &["\"info\""],
            ),
            (
                "$.map(r => r.id).filter($record.us",
                &["$record.user", "$record.user.id"],
            ),
        ] {
            assert_eq!(first(text, expected.len()), expected, "{text}");
        }
        let has = |text: &str, label: &str| labels(text).iter().any(|offer| offer == label);
        for (text, record, index) in [
            ("$.filter(", false, false),
            ("$.filter(ok).filter(", false, false),
            ("$.map(r => r).filter(", true, false),
            ("$.map(r => r).filter(ok).filter(", true, false),
            ("$.map(r => r.items.filter(", true, true),
        ] {
            assert_eq!(has(text, "$record."), record, "{text}");
            assert_eq!(has(text, "$index"), index, "{text}");
        }
        // Outside of a function, and behind what has no condition.
        for text in ["r.filter(", "$.some(", "$.map(r.l.filter(", "filter(le"] {
            assert_eq!(labels(text), Vec::<String>::new(), "{text}");
        }

        let details = |text: &str| -> Vec<_> {
            let offers = offers(text).into_iter();
            offers.map(|offer| (offer.kind, offer.detail)).collect()
        };
        let name = |detail: &str| (CompletionKind::Field, detail.to_owned());
        assert_eq!(
            details("$.map(r => r.items.reduce((sum, x, at) => x.parts.filter(")[..4],
            [
                name(queries::NAME_RESULT.as_str()),
                name(queries::NAME_ITEM.as_str()),
                name(queries::NAME_POSITION.as_str()),
                name(queries::NAME_RECORD.as_str()),
            ]
        );
        assert_eq!(
            details("$.map(r => ({a: {b: [1].map(x => ({c: x}))}, d: 1})).filter(")[..4],
            [
                name(filters::TYPE_OBJ.as_str()),
                name(filters::TYPE_ARR.as_str()),
                name(""),
                name(""),
            ]
        );
        for (text, expected) in [
            // Places count from the start of the query, in UTF-16 units.
            (
                "/* 😀 */ $.map(r => r.items.some(\"é\" == sku or sk",
                "/* 😀 */ $.map(r => r.items.some(\"é\" == sku or sku ",
            ),
            ("$.filter(level == er", "$.filter(level == \"error\""),
        ] {
            assert_eq!(accepted(text), expected);
        }
        // Never more than a place has.
        let many: Vec<_> = (0..300).map(|at| format!("f{at}")).collect();
        let many = named(&many.iter().map(String::as_str).collect::<Vec<_>>());
        let found = analyze("$.filter(", 9, ContainerKind::List, false, Some(&many));
        assert_eq!(found.completions.len(), 100);
    });
}

// --------------------------------------------------------------- random queries

/// Writes sound queries, from a row of numbers.
struct Writer<'a> {
    numbers: std::slice::Iter<'a, u16>,
}

impl Writer<'_> {
    /// 0 when the numbers are used up, which ends every value soon.
    fn pick(&mut self, count: u16) -> u16 {
        self.numbers.next().map_or(0, |number| number % count)
    }

    fn query(&mut self) -> String {
        let mut text = "$".to_owned();
        for _ in 0..=self.pick(3) {
            if self.pick(4) == 3 {
                text += &format!(".filter({})", self.condition(2, &[]));
                continue;
            }
            let step = ["map", "flatMap"][usize::from(self.pick(2))];
            let body = self.value(3, &mut vec!["r"]);
            text += &format!(".{step}(r => ({body}))");
        }
        text
    }

    fn condition(&mut self, depth: usize, names: &[&'static str]) -> String {
        let count = u16::try_from(names.len()).expect("a few");
        let name = match self.pick(count + 1) {
            0 => "",
            at => names[usize::from(at) - 1],
        };
        let tests = ["level == \"info\"", "exists(.id)", "items[0].qty in [1, 2]"];
        match self.pick(if depth == 0 { 4 } else { 7 }) {
            0 => tests[usize::from(self.pick(3))].to_owned(),
            1 => format!("{name}.user.\"user-agent\" matches /a[/)]b/i"),
            2 => format!("$line > 1 and {name}.level is not \"a\"")
                .replace("is not \"a\"", "is not string"),
            3 => format!("{name}.code + 1 == $record.latency_ms"),
            4 => {
                let [a, b] = [(); 2].map(|()| self.condition(depth - 1, names));
                format!("({a}) or not ({b})")
            }
            5 => format!("any({name}.items, {})", self.condition(depth - 1, names)),
            _ => format!(
                "text(sum(items, qty)) contains \")\" or ({})",
                self.condition(depth - 1, names)
            ),
        }
    }

    fn value(&mut self, depth: usize, names: &mut Vec<&'static str>) -> String {
        let name = |writer: &mut Self, names: &[&'static str]| {
            let count = u16::try_from(names.len()).expect("a few");
            names[usize::from(writer.pick(count))]
        };
        if depth == 0 {
            return name(self, names).to_owned();
        }
        let depth = depth - 1;
        match self.pick(18) {
            16 => format!(
                "{}.items.some({})",
                name(self, names),
                self.condition(2, names)
            ),
            17 => {
                let list = format!("{}.items", name(self, names));
                format!("{list}.filter({}).length", self.condition(2, names))
            }
            0 => name(self, names).to_owned(),
            1 => format!("{}.user.id", name(self, names)),
            2 => format!("{}[\"user-agent\"]", name(self, names)),
            3 => format!("{}?.level == {}", name(self, names), self.value(0, names)),
            4 => {
                let operator = ["+", "&&", "<", "%"][usize::from(self.pick(4))];
                let [a, b] = [(); 2].map(|()| self.value(depth, names));
                format!("({a}) {operator} ({b})")
            }
            5 => {
                let [a, b, c] = [(); 3].map(|()| self.value(depth, names));
                format!("(({a}) ? {b} : {c})")
            }
            6 => {
                let [a, b] = [(); 2].map(|()| self.value(depth, names));
                format!("({{a: {a}, \"b-c\": {b}, ...r}})")
            }
            7 => format!("[{}, ...r.items]", self.value(depth, names)),
            8 => format!("is({}, \"date-time\")", self.value(depth, names)),
            9 => format!("Math.max(1, {})", self.value(depth, names)),
            10 => format!("/a[/]b/i.test({})", self.value(depth, names)),
            11 => format!("(!{})", self.value(depth, names)),
            12 => format!("`a ${{{}}} b`", self.value(depth, names)),
            13 => format!("r.ts.slice(1, {}).trim()", self.value(depth, names)),
            place => {
                let list = format!("{}.items", name(self, names));
                names.extend(["i", "n"]);
                let body = self.value(depth, names);
                names.truncate(names.len() - 2);
                if place == 14 {
                    format!("{list}.map((i, n) => ({body}))")
                } else {
                    format!("{list}.reduce((i, n) => ({body}), $line)")
                }
            }
        }
    }
}

/// Puts behind a text what the reader misses, until it is a query.
fn ended(text: &str) -> Result<String, QueryError> {
    let mut text = text.to_owned();
    for _ in 0..100 {
        let Err(error) = compile(&text) else {
            return Ok(text);
        };
        // The place is that behind the last token.
        let end = text.trim_end().encode_utf16().count();
        let is_at_the_end = error.span.is_some_and(|span| span.start == end);
        let missing = error.message.as_str().strip_prefix("Missing \"");
        if let Some(missing) = missing.and_then(|rest| rest.strip_suffix('"'))
            && is_at_the_end
        {
            text += missing;
        } else if error.message.as_str().starts_with("Expected a function") && is_at_the_end {
            let is_reduce = text.trim_end().ends_with("reduce(");
            text += if is_reduce { "(t, u) => 1" } else { "u => 1" };
        } else if error.message.as_str().starts_with("Expected a type") && is_at_the_end {
            text += " string";
        } else if ["Expected a value", "Expected a field or a value"]
            .iter()
            .any(|start| error.message.as_str().starts_with(start))
            && is_at_the_end
        {
            // In a condition a path stands wherever a value does.
            let with_a_path = compile(&format!("{text} .a")).err();
            let is_wrong = with_a_path
                .is_some_and(|error| error.message.as_str().starts_with("Expected a value"));
            text += match (text.trim_end().ends_with("matches"), is_wrong) {
                (true, _) => " /a/",
                (_, true) => " 1",
                (_, false) => " .a",
            };
        } else if error.message.as_str().ends_with("needs a field name") {
            // Behind `exists(` every operand is offered (Conditions reference, 13.2).
            return Ok(text);
        } else if text.ends_with("$record.") {
            text += "a";
        } else if error.message.as_str().starts_with("Expected a list") && is_at_the_end {
            text += " [1]";
        } else if error.message.as_str().contains(" is written ") && text.ends_with(')') {
            // The call that was ended just now needs one argument more.
            text.pop();
            text += ", \"int\")";
        } else {
            return Err(error);
        }
    }
    panic!("it has no end: {text}");
}

/// What stands behind the last `${` that has no `}`.
fn in_the_template(text: &str) -> &str {
    let is_open = |inside: &&str| {
        let mut depth = 0;
        inside.chars().all(|character| {
            depth += i32::from(character == '{') - i32::from(character == '}');
            depth >= 0
        })
    };
    let mut insides = text.rmatch_indices("${").map(|(at, _)| &text[at + 2..]);
    insides.find(is_open).expect("the place is in a template")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn an_offer_can_be_taken(numbers in prop::collection::vec(any::<u16>(), 0..24)) {
        let query = Writer { numbers: numbers.iter() }.query();
        let mut result = Ok(());
        with_a_stack(|| result = check_offers(&query));
        result?;
    }
}

fn check_offers(query: &str) -> Result<(), TestCaseError> {
    let error = compile(query).err();
    prop_assert_eq!(&error, &None, "{}", query);
    let profile = events();
    for (cut, _) in query.char_indices() {
        let before = &query[..cut];
        let analysis = analyze(before, cut, ContainerKind::List, false, Some(&profile));
        for offer in &analysis.completions {
            let text = taken(before, offer);
            if compile(&text)
                .is_err_and(|error| error.message.as_str() == queries::MISSING_BACKQUOTE.as_str())
            {
                // An open template hides every other error. What stands in it is looked at
                // alone, with names for those that hold there.
                let alone = format!("$.map(r => r.a.map((i, n) => ({}", in_the_template(&text));
                let ended = ended(&alone);
                prop_assert!(ended.is_ok(), "{} at {}: {:?}", text, before, ended);
                continue;
            }
            let ended = ended(&text);
            prop_assert!(ended.is_ok(), "{} at {}: {:?}", text, before, ended);
        }
    }
    Ok(())
}

// ------------------------------------------------------------------- long texts

/// The most that a test waits.
const PATIENCE: Duration = Duration::from_secs(60);

#[test]
fn a_long_text_fits_the_stack() {
    let size = 256 * 1024;
    let filled = |before: &str, part: &str, after: &str| {
        let count = (size - before.len() - after.len()) / part.len();
        format!("{before}{}{after}", part.repeat(count))
    };
    let nested =
        |count: usize, part: &str, after: &str| format!("$.map(r=>{}{after}", part.repeat(count));
    for (name, text, expected) in [
        ("sum", filled("$.map(a=>a", "+a", "+"), Some("a")),
        (
            "sum of members",
            filled("$.map(r=>r.id", "+r.id", "+r.us"),
            Some("user"),
        ),
        ("members", filled("$.map(r=>r", ".a", "."), Some("map(f)")),
        ("items", filled("$.map(r=>r", "[0]", "."), Some("map(f)")),
        ("open parentheses", filled("", "(", ""), None),
        (
            "open parentheses in a function",
            filled("$.map(r=>", "(", ""),
            Some("r"),
        ),
        ("open lists", filled("$.map(r=>", "[", "r."), Some("id")),
        (
            "open templates",
            filled("$.map(r=>", "`${", "r."),
            Some("id"),
        ),
        (
            "closed parentheses",
            {
                let count = size / 2 - 10;
                format!("$.map(r=>{}r{}.", "(".repeat(count), ")".repeat(count))
            },
            Some("id"),
        ),
        (
            "filters",
            filled("$", ".filter(.)", ".map(r=>r."),
            Some("id"),
        ),
        (
            "objects",
            filled("$", ".map(r=>({a:r,b:r.a}))", ".map(r=>r.b."),
            Some("a"),
        ),
        (
            "objects without an end",
            filled("$", ".map(r=>({b:r.b}))", ".map(r=>r.b."),
            // Nobody has followed it to its start, so nothing is said of it.
            None,
        ),
        ("functions", filled("$.map(r=>", "r.map(r=>", "r."), None),
        (
            "functions with other names",
            filled("$.map(r=>", "r.map(q=>", "r."),
            Some("id"),
        ),
        (
            "members of an object",
            filled("$.map(r=>({", "a:r.id,", "})).map(x=>x.a."),
            None,
        ),
        (
            "doubled spreads",
            nested(1, "({...r,...r})", ")").replace("({...r,...r})", &{
                let mut object = "...r".to_owned();
                for _ in 0..12 {
                    object = format!("...{{{object}}},...{{{object}}}");
                }
                format!("({{{object}}})")
            }) + ".map(x=>x.",
            Some("id"),
        ),
        (
            "steps with doubled spreads",
            filled("$", ".map(r=>({...r,...r}))", ".map(r=>r."),
            None,
        ),
        ("names", filled("$.map((", "a,", "a)=>a."), None),
    ] {
        assert!(text.len() <= size, "{name}");
        let (send, receive) = mpsc::channel();
        let thread = thread::Builder::new().stack_size(STACK_BYTES);
        let thread = thread
            .spawn(move || {
                let started = Instant::now();
                let analysis = analysed(&text);
                // Nobody waits any more when this fails.
                let _ = send.send((analysis, started.elapsed()));
            })
            .expect("a thread");
        let answer = receive.recv_timeout(PATIENCE);
        let (analysis, time) = answer.unwrap_or_else(|_| panic!("no answer to {name}"));
        thread.join().expect("it has answered");
        println!("{name}: {time:?}");
        let first = analysis.completions.first();
        assert_eq!(first.map(|offer| offer.label.as_str()), expected, "{name}");
        assert!(!analysis.tokens.is_empty(), "{name}");
    }
}

// --------------------------------------------------------- colours, errors, columns

fn cases() -> Vec<Map<String, Value>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/queries/cases.json");
    let text = fs::read_to_string(path).expect("the file is there");
    let cases: Value = serde_json::from_str(&text).expect("it is JSON");
    let cases = cases.as_array().expect("an array");
    let case = |case: &Value| case.as_object().expect("an object").clone();
    cases.iter().map(case).collect()
}

#[test]
fn an_unfinished_text_has_colours() {
    let cases = cases();
    let profile = events();
    let threads = 4;
    // Each cut is an analysis of its own.
    thread::scope(|scope| {
        for part in 0..threads {
            let (cases, profile) = (&cases, &profile);
            let thread = thread::Builder::new().stack_size(STACK_BYTES);
            let check = move || {
                for case in cases.iter().skip(part).step_by(threads) {
                    let query = case["query"].as_str().expect("a text");
                    // The long ones are cut at some places only.
                    let apart = query.len() / 1_000 + 1;
                    let apart = if query.len() > 20_000 {
                        query.len() / 4
                    } else {
                        apart
                    };
                    for (cut, _) in query.char_indices().step_by(apart) {
                        has_colours(&query[..cut], profile);
                    }
                    has_colours(query, profile);
                }
            };
            thread.spawn_scoped(scope, check).expect("a thread");
        }
    });
}

/// The tokens lie in order inside of the text, and only white space lies between them.
fn has_colours(text: &str, profile: &Profile) {
    let units: Vec<u16> = text.encode_utf16().collect();
    let analysis = analyze(
        text,
        units.len(),
        ContainerKind::Object,
        true,
        Some(profile),
    );
    if text.len() > 256 * 1024 {
        assert_eq!(analysis.tokens, []);
        return;
    }
    let mut at = 0;
    let is_space = |from: usize, to: usize| {
        let between = String::from_utf16(&units[from..to]).expect("whole characters");
        between
            .chars()
            .all(|character| character.is_whitespace() || character == '\u{feff}')
    };
    for token in &analysis.tokens {
        assert!(
            token.span.start >= at && token.span.end > token.span.start,
            "{text}"
        );
        assert!(is_space(at, token.span.start), "{text}");
        at = token.span.end;
    }
    assert!(is_space(at, units.len()), "{text}");
}

#[test]
fn every_token_has_its_colour() {
    use TokenKind::{
        Boolean, Comment, Dot, Error, Field, Function, Keyword, Kind, Meta, Name, Null, Number,
        Operator, Punctuation, Regex, String,
    };
    with_a_stack(|| {
        for (text, expected) in [
            ("$.map(r", &[Meta, Dot, Function, Punctuation, Name][..]),
            ("r?.a.true", &[Name, Dot, Field, Dot, Field]),
            (
                "r./* a */map /* b */ (",
                &[Name, Dot, Comment, Function, Comment, Punctuation],
            ),
            ("// a", &[Comment]),
            (
                "{a: b, in: c, $: 1, d}",
                &[
                    Punctuation,
                    Field,
                    Punctuation,
                    Name,
                    Punctuation,
                    Field,
                    Punctuation,
                    Name,
                    Punctuation,
                    Field,
                    Punctuation,
                    Number,
                    Punctuation,
                    Name,
                    Punctuation,
                ],
            ),
            // The innermost bracket is no `{`.
            ("[a: 1", &[Punctuation, Name, Punctuation, Number]),
            (
                "{a ? b : c",
                &[Punctuation, Name, Operator, Name, Punctuation, Name],
            ),
            ("$line $key $a", &[Meta, Meta, Meta]),
            ("true false null undefined", &[Boolean, Boolean, Null, Null]),
            (
                "in typeof instanceof return",
                &[Keyword, Keyword, Keyword, Keyword],
            ),
            (
                "is Number String JSON Object Array Math max",
                &[
                    Function, Function, Function, Function, Function, Function, Function, Name,
                ],
            ),
            (
                "\"a\" 'b' /c/i",
                &[String, String, Operator, Name, Operator, Name],
            ),
            ("(/c/i", &[Punctuation, Regex]),
            (
                "`a${1}b`",
                &[String, Punctuation, Number, Punctuation, String],
            ),
            ("a = ; ...", &[Name, Operator, Punctuation, Operator]),
            ("1.5.2 # \"a", &[Error, Error, Error]),
            ("a `b${c", &[Name, Error]),
            ("\"a\\q\"", &[Error]),
            // A pattern behind a bad one is not looked at.
            ("[/(/, /)/", &[Punctuation, Error, Punctuation, Regex]),
            // A condition has the colours of conditions, between the brackets of a call.
            (
                "a.filter(in (b.c, 'd') == $line and len(/e/i) is not JSON) / c",
                &[
                    Name,
                    Dot,
                    Function,
                    Punctuation,
                    Keyword,
                    Punctuation,
                    Field,
                    Dot,
                    Field,
                    Punctuation,
                    String,
                    Punctuation,
                    Operator,
                    Meta,
                    Keyword,
                    Function,
                    Punctuation,
                    Regex,
                    Punctuation,
                    Keyword,
                    Keyword,
                    Kind,
                    Punctuation,
                    Operator,
                    Name,
                ],
            ),
            ("a.some(", &[Name, Dot, Function, Punctuation]),
            ("a.some()", &[Name, Dot, Function, Punctuation, Punctuation]),
            // Also behind the old form, which is read as conditions have it.
            (
                "a.some(x => x.y)",
                &[
                    Name,
                    Dot,
                    Function,
                    Punctuation,
                    Field,
                    Operator,
                    Operator,
                    Field,
                    Dot,
                    Field,
                    Punctuation,
                ],
            ),
            // No comments in it.
            (
                "a.find(b // 2",
                &[Name, Dot, Function, Punctuation, Field, Operator, Error],
            ),
            (
                "a.every(/(/ or /)/) + /b/",
                &[
                    Name,
                    Dot,
                    Function,
                    Punctuation,
                    Error,
                    Keyword,
                    Regex,
                    Punctuation,
                    Operator,
                    Regex,
                ],
            ),
        ] {
            let kinds: Vec<_> = analysed(text)
                .tokens
                .iter()
                .map(|token| token.kind)
                .collect();
            assert_eq!(kinds, expected, "{text}");
        }
        let tokens = analysed("\"😀\" a").tokens;
        assert_eq!(tokens[1].span, TextSpan { start: 5, end: 6 });
    });
}

/// What the reader says of a text, as an analysis has it.
fn expected(text: &str, is_table: bool) -> (Option<QueryError>, Option<Vec<String>>, bool) {
    if is_all(text) {
        return (None, None, false);
    }
    match compile(text) {
        Err(error) => (Some(error), None, false),
        Ok(query) => match query.columns() {
            Ok(columns) => {
                let names = columns.iter().map(|column| column.name()).collect();
                (None, Some(names), query.needs_whole_record())
            }
            Err(error) if is_table => (Some(error), None, false),
            Err(_) => (None, None, query.needs_whole_record()),
        },
    }
}

fn is_as_the_reader_has_it(text: &str) {
    for is_table in [false, true] {
        let found = analyze(text, 0, ContainerKind::List, is_table, None);
        let found = (found.error, found.columns, found.whole);
        let start: String = text.chars().take(200).collect();
        assert_eq!(found, expected(text, is_table), "{start} {is_table}");
    }
}

#[test]
fn the_error_is_that_of_the_reader() {
    with_a_stack(|| {
        for case in cases() {
            is_as_the_reader_has_it(case["query"].as_str().expect("a text"));
        }
        for text in ["", " \n", "$", "// a", "$ /* a */"] {
            for is_table in [false, true] {
                let found = analyze(text, 0, ContainerKind::List, is_table, Some(&events()));
                assert_eq!((found.error, found.columns), (None, None), "{text}");
            }
        }
    });
}

#[test]
fn patterns_are_as_the_reader_has_them() {
    with_a_stack(|| {
        let tested = |patterns: &[&str]| {
            let tests: Vec<_> = patterns
                .iter()
                .map(|one| format!("{one}.test(r.a)"))
                .collect();
            format!(
                "$.map(r => ({{é: [{}], \"a.b\": 1, a: {{b: 2}}}}))",
                tests.join(", ")
            )
        };
        let many = |count: usize| vec!["/a/i"; count];
        let (long, longer) = ("é".repeat(4_096), "é".repeat(4_097));
        let (long, longer) = (format!("/{long}/"), format!("/{longer}/z"));
        for text in [
            tested(&["/a|b/", "/\\pL[/]\\/{2}/imsx", "/é😀+/x"]),
            tested(&["/é/", "/(é/", "/b/", "/)/"]),
            tested(&["/é/g", "/a/ii", "/(?=a)/", "/(a)\\1/", "/\\w{999}{999}/"]),
            tested(&["/é/ii"]),
            tested(&["/(?=é)/m"]),
            tested(&["/(é)\\1/"]),
            tested(&["/\\w{999}{999}/x"]),
            tested(&many(16)),
            tested(&many(17)),
            tested(&[&many(16)[..], &["/(/"]].concat()),
            tested(&[&long]),
            tested(&[&longer]),
            tested(&[&long, "/é𝒳😀-ab/", "/é+b/smxi", "/€{2}/x", "/x/", "/é/i"]),
            tested(&["/(/", &longer]),
            // Those of conditions too.
            "$.filter(/é+/ or a matches /b/i).map(r => /é+/.test(r.a))".to_owned(),
            "$.filter(/é+/ or (a matches /(b/i)).map(r => /(é/.test(r.a))".to_owned(),
            format!(
                "$.filter({}/a/).map(r => /(/.test(r))",
                "/a/ and ".repeat(15)
            ),
            format!(
                "$.map(r => /b/.test(r)).filter({}/a/)",
                "/a/ and ".repeat(15)
            ),
            format!("$.map(r => r.l.some({longer}))"),
            "$.filter(r => /(/)".to_owned(),
            // Behind a pattern stands what the text says of the place.
            "$.map(r => [/é+/.test(r.a), x])".to_owned(),
            "$.map(r => /é+b/)".to_owned(),
            "$.map(r => ({/é+b/: 1}))".to_owned(),
            "$.map(r => /é+b/.exec(r))".to_owned(),
            "$.map(r => [/a/.test(r), `${/b+/.test(r)}".to_owned(),
            "$.map(r => [`${/(/.test(r)}".to_owned(),
            "$.map(r => r.a / 2 / 3)".to_owned(),
            "$.map(r => /a".to_owned(),
            "$ // a / b / c".to_owned(),
        ] {
            // The second time they are remembered.
            is_as_the_reader_has_it(&text);
            is_as_the_reader_has_it(&text);
        }
    });
}

/// The limit of a pattern is on what stands between its slashes, without the flags.
#[test]
fn a_pattern_near_its_limit_is_as_the_reader_has_it() {
    let text = |source: &str, flags: &str| {
        format!("$.map(r=>({{q:/{source}/{flags}.test(r.a),é:{{...r}}}}))")
    };
    with_a_stack(|| {
        for (letter, count) in [("a", 8_192), ("é", 4_096)] {
            for flags in ["", "i", "smxi"] {
                let text = text(&letter.repeat(count), flags);
                let found = analyze(&text, 0, ContainerKind::List, true, None);
                let columns = vec!["q".to_owned(), "é".to_owned()];
                assert_eq!(
                    (found.error, found.columns),
                    (None, Some(columns)),
                    "{flags}"
                );
            }
        }
    });
    // Each length with each set of flags.
    let threads = 4;
    thread::scope(|scope| {
        for part in 0..threads {
            let check = move || {
                for length in (8_180..=8_200).skip(part).step_by(threads) {
                    for set in 0..16_usize {
                        let flags = "smxi".chars().enumerate();
                        let flags = flags.filter(|(at, _)| set >> at & 1 == 1);
                        let flags: String = flags.map(|(_, flag)| flag).collect();
                        let odd = "a".repeat(length % 2);
                        for source in ["a".repeat(length), odd + &"é".repeat(length / 2)] {
                            is_as_the_reader_has_it(&text(&source, &flags));
                        }
                    }
                }
            };
            let thread = thread::Builder::new().stack_size(STACK_BYTES);
            thread.spawn_scoped(scope, check).expect("a thread");
        }
    });
}

#[test]
fn a_message_fits_the_page() {
    with_a_stack(|| {
        let name = "n".repeat(200_000);
        let error = |text: &str| analysed(text).error.expect("it is wrong");
        let found = error(&format!("$.map(r => {name})"));
        assert_eq!(found.message.as_str().chars().count(), 299);
        assert!(
            found.message.as_str().starts_with("Unknown name \"nnn"),
            "{found:?}"
        );
        assert!(found.message.as_str().ends_with("nnn\""), "{found:?}");
        assert!(found.message.as_str().contains('…'));
        assert_eq!(found.span.map(|span| span.end - span.start), Some(200_000));
        assert_eq!(
            error("$.map(r => \u{1})").message.as_str(),
            queries::unexpected("\u{2401}").as_str()
        );
        assert_eq!(
            error("$.map(r => \u{7f})").message.as_str(),
            queries::unexpected("\u{2421}").as_str()
        );
    });
}

#[test]
fn whole_records() {
    with_a_stack(|| {
        for (body, whole) in [
            ("r", false),
            ("({...r})", true),
            ("Object.keys(r)", true),
            ("r[r.x]", true),
            ("r == 1", true),
            ("({...r.a})", false),
            ("\"a\" in r", true),
            ("r.l.some(. == r)", true),
            ("r.l.some(. == r.a)", false),
        ] {
            let text = format!("$.map(r => {body})");
            assert_eq!(analysed(&text).whole, whole, "{text}");
        }
        // `false` when there is an error.
        assert!(!analysed("$.map(r => ({...r})").whole);
    });
}
