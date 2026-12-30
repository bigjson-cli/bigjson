//! What a check takes at most: steps, values, nesting, memory, and the length of what it says
//! (Schema reference, section 10).
//!
//! Work is counted in steps and not in time: `explain` takes them off what it is given. Only a
//! check that does not end at all is given up after a while.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Display;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::STACK_BYTES;
use bigjson_core::limits::{
    KINDS_PER_RECORD_MAX, SCHEMA_CHECK_MAX_DEPTH, SCHEMA_MAX_BYTES, SCHEMA_MAX_STEPS,
    SCHEMA_REGEX_FORMAT_STEPS, SCHEMA_SEARCH_MAX_UNITS, SCHEMA_STEPS_PER_VALUE, SCHEMA_VALUES_MAX,
    TESTED_RECORD_MAX_BYTES, VIOLATION_KIND_MAX_BYTES, VIOLATION_KINDS_MAX,
    VIOLATION_MESSAGE_MAX_CHARS, VIOLATION_PATH_MAX_BYTES,
};
use bigjson_core::path::PathStep;
use bigjson_core::schema::{Checked, KindTable, OTHER_KINDS, Schema, Violations};
use serde_json::{Value, json};

/// The allocator of the shipped program. With the one of musl, two tests here take longer than
/// they may.
#[cfg(target_env = "musl")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Runs something on a thread with three quarters of the stack that a check needs: a pass and a
/// window have something on it already when they ask.
fn on_a_thread<T: Send + 'static>(run: impl FnOnce() -> T + Send + 'static) -> T {
    // Only for what never ends: how much work it is, the steps say. A build without optimization
    // takes ten times as long, a machine can be slow, and other tests run beside it.
    const GIVEN_UP_AFTER: Duration =
        Duration::from_secs(if cfg!(debug_assertions) { 200 } else { 60 });
    let (done, ended) = mpsc::channel();
    let thread = thread::Builder::new().stack_size(STACK_BYTES / 4 * 3);
    let thread = thread.spawn(move || {
        let made = run();
        // Nobody listens any more when it was given up.
        let _ = done.send(());
        made
    });
    let thread = thread.expect("a thread");
    if ended.recv_timeout(GIVEN_UP_AFTER) == Err(mpsc::RecvTimeoutError::Timeout) {
        panic!("it was not done after {GIVEN_UP_AFTER:?}");
    }
    match thread.join() {
        Ok(made) => made,
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

fn read(schema: impl Display) -> Schema {
    let text = schema.to_string();
    assert!(text.len() as u64 <= SCHEMA_MAX_BYTES, "{}", text.len());
    Schema::read(&text).expect("a schema")
}

/// The answer, and the steps that it took.
fn counted(schema: &Schema, record: &str) -> (Checked, u64) {
    let mut left = u64::MAX;
    let checked = schema.explain(record.as_bytes(), 20, &mut left, &Cancel::new());
    (checked.expect("nobody stops it"), u64::MAX - left)
}

fn check(schema: impl Display, record: impl Into<String>) -> Checked {
    let (schema, record) = (read(schema), record.into());
    on_a_thread(move || counted(&schema, &record).0)
}

/// `[one,one,…]`.
fn list(count: usize, one: impl Fn(usize) -> String) -> String {
    let all: Vec<String> = (0..count).map(one).collect();
    format!("[{}]", all.join(","))
}

/// Arrays inside one another: `[[[…]]]`.
fn nested(depth: usize) -> String {
    "[".repeat(depth) + &"]".repeat(depth)
}

/// All steps that a record with so many values may take.
fn allowed(values: usize) -> u64 {
    SCHEMA_MAX_STEPS + SCHEMA_STEPS_PER_VALUE * values as u64
}

// ------------------------------------------------------------------ steps

#[test]
fn a_record_has_a_most_of_steps() {
    // 100 numbers against an `enum` of so many, none of them equal; and some more steps, one
    // for each schema that takes everything.
    const ITEMS: usize = 100;
    let entries = usize::try_from(allowed(ITEMS + 1)).unwrap() / ITEMS - 2;
    let steps = 1 + ITEMS * (1 + entries);
    let rest = usize::try_from(allowed(ITEMS + 1)).unwrap() - steps;
    let schema = |more: usize| {
        let entries = list(entries, |_| "null".to_owned());
        let more = list(more, |_| "true".to_owned());
        // The numbers come last: each of them breaks the schema, and the check goes on.
        format!(r#"{{"items":{{"enum":{entries}}},"allOf":{more}}}"#)
    };
    let record = list(ITEMS, |_| "1".to_owned());
    for (more, is_tested) in [(rest, true), (rest + 1, false)] {
        let (schema, record) = (read(schema(more)), record.clone());
        let (said, steps) = on_a_thread(move || counted(&schema, &record));
        assert_eq!(
            matches!(said, Checked::Breaks(_)),
            is_tested,
            "{more}: {steps}"
        );
        assert_eq!(said == Checked::Untested, !is_tested);
        assert_eq!(steps, allowed(ITEMS + 1));
    }
}

#[test]
fn what_is_left_for_several_records_goes_down() {
    let schema = read(json!({ "items": { "type": "number" } }));
    let explain = |record: &str, left: &mut u64| {
        let said = schema.explain(record.as_bytes(), 20, left, &Cancel::new());
        said.expect("nobody stops it")
    };
    let mut left = 10;
    assert_eq!(explain("[1,2,3]", &mut left), Checked::Fits);
    assert_eq!(left, 6);
    assert_eq!(explain("[1,2,3,4,5]", &mut left), Checked::Fits);
    assert_eq!(left, 0);
    assert_eq!(explain("[]", &mut left), Checked::Untested);
    assert_eq!(left, 0);
    // What is no JSON takes no steps.
    assert_eq!(explain("[", &mut left), Checked::Broken);
    let mut left = 3;
    assert_eq!(explain("[1,2,3]", &mut left), Checked::Untested);
    assert_eq!(left, 0);
}

/// Section 10 of the reference, sentence by sentence.
#[test]
fn a_step_is_what_the_reference_says() {
    const KIB: usize = 1_024;
    let object = json!({ "a": 1, "b": 2 });
    let long = "x".repeat(8 * KIB);
    // A text of the same length that differs at its end.
    let other = "x".repeat(8 * KIB - 1) + "y";
    let escaped = "x".repeat(8 * KIB - 2) + "\n";
    let inside = json!({ "a": [1, { "b": "c" }] });
    let hundred: Vec<usize> = (0..100).collect();
    let schemas = [
        // Each schema that looks at a value.
        (json!({}), json!(1), 1),
        (
            json!({ "allOf": [true, { "not": false }] }),
            json!(1),
            1 + 3,
        ),
        (json!({ "items": true }), json!([1, 2, 3]), 1 + 3),
        // Each entry of an `enum`, up to the one that is equal.
        (json!({ "enum": [null, 1, 2, 3] }), json!(2), 1 + 3),
        (json!({ "enum": [null, 1, 2, 3] }), json!([]), 1 + 4),
        // Each name of the object is a text that is gone through, and each name of these.
        (json!({ "minProperties": 1 }), object.clone(), 1 + 2),
        (
            json!({ "required": ["a", "x", "y"] }),
            object.clone(),
            1 + 2 + 3,
        ),
        (
            json!({ "dependentRequired": { "a": ["x", "y"], "z": ["a", "b"] } }),
            object.clone(),
            1 + 2 + (1 + 2) + 1,
        ),
        (
            json!({ "dependentSchemas": { "a": true, "z": true } }),
            object.clone(),
            1 + 2 + 2 + 1,
        ),
        // A regular expression on a name. The searches of a record have units of their own, and
        // ten of these are one more step here.
        (
            json!({ "patternProperties": { "x": true, "y": true } }),
            object.clone(),
            1 + 2 + 2 * 2 + 1,
        ),
        // `false` is a schema, too.
        (
            json!({ "additionalProperties": false }),
            object.clone(),
            1 + 2 + 2,
        ),
        (json!({ "propertyNames": false }), object, 1 + 2 + 2),
        (json!({ "unevaluatedItems": false }), json!([1, 2]), 1 + 2),
        // 20 for an item, and the text of the array; it is counted first, 8 in a step.
        (
            json!({ "uniqueItems": true }),
            json!(hundred),
            1 + 12 + 100 * 20 + 4,
        ),
        (json!({ "uniqueItems": true }), json!([long]), 1 + 20 + 128),
        // Each KiB of a text, for each that reads it.
        (json!({ "minLength": 1 }), json!(long), 1 + 9),
        (json!({ "const": other }), json!(long), 1 + 9 + 8),
        // With an escape on either side both are gone through again.
        (json!({ "const": other }), json!(escaped), 1 + 9 + 8 + 16),
        // Values inside others, one by one: the array with its two items, the object with its
        // name on either side and its text, which is read on both.
        (
            json!({ "const": inside }),
            inside.clone(),
            1 + 1 + 2 + 1 + 1 + 2 + 1 + 2 + 1,
        ),
    ];
    for (schema, record, steps) in schemas {
        let read = read(&schema);
        // The second time everything that is made once is there.
        for turn in 0..2 {
            let (said, taken) = counted(&read, &record.to_string());
            assert_ne!(said, Checked::Untested);
            assert_eq!(taken, steps, "turn {turn}: {schema}");
        }
    }
    // Items with much in them are more work than 20 steps.
    let items = json!([vec![1; 1_000]]);
    let (_, steps) = counted(&read(json!({ "uniqueItems": true })), &items.to_string());
    assert!(steps > 1_000, "{steps}");
}

/// A search or a comparison that runs out of steps has no answer, also when nothing is asked
/// behind it.
#[test]
fn work_that_is_given_up_says_nothing() {
    let text = json!(format!("{}ax", "ab".repeat(100_000))).to_string();
    let items = list(1_000, |number| number.to_string());
    // More work than 20 steps for each of the two.
    let large = json!([vec![1; 2_000], vec![2; 2_000]]).to_string();
    for (schema, record) in [
        (json!({ "uniqueItems": true }), &large),
        (json!({ "pattern": "[a-z]{1,200}x$" }), &text),
        (json!({ "not": { "pattern": "[a-z]{1,200}x$" } }), &text),
        (json!({ "uniqueItems": true }), &items),
        (json!({ "not": { "uniqueItems": true } }), &items),
    ] {
        let read = read(&schema);
        let (said, steps) = counted(&read, record);
        assert_eq!(said == Checked::Fits, schema.get("not").is_none());
        assert_ne!(said, Checked::Untested);
        assert!(steps > 100, "{steps}");
        for less in [1, steps / 2] {
            let mut left = steps - less;
            let said = read.explain(record.as_bytes(), 20, &mut left, &Cancel::new());
            assert_eq!((said.unwrap(), left), (Checked::Untested, 0), "{schema}");
        }
    }
}

/// 28 levels, each with two references to the next one.
fn multiplied(level: impl Fn(Value, Value) -> Value, last: &Value) -> String {
    const LEVELS: usize = 28;
    let mut definitions = serde_json::Map::new();
    for number in 0..LEVELS {
        let next = json!({ "$ref": format!("#/$defs/a{}", number + 1) });
        definitions.insert(format!("a{number}"), level(next.clone(), next));
    }
    definitions.insert(format!("a{LEVELS}"), last.clone());
    json!({ "items": { "$ref": "#/$defs/a0" }, "$defs": definitions }).to_string()
}

/// Schemas that look at one value 2^28 times.
fn multiplying() -> Vec<(&'static str, String)> {
    let all = json!({ "properties": { "a": true, "b": true } });
    vec![
        (
            "anyOf",
            multiplied(|a, b| json!({ "anyOf": [a, b] }), &json!(false)),
        ),
        ("allOf", multiplied(|a, b| json!({ "allOf": [a, b] }), &all)),
        (
            "oneOf",
            multiplied(|a, b| json!({ "oneOf": [a, b] }), &json!(false)),
        ),
        (
            "not",
            multiplied(|a, b| json!({ "not": { "not": a }, "allOf": [b] }), &all),
        ),
        ("if", multiplied(|a, b| json!({ "if": a, "then": b }), &all)),
        (
            "dependentSchemas",
            multiplied(
                |a, b| json!({ "dependentSchemas": { "a": a, "b": b } }),
                &all,
            ),
        ),
        (
            "unevaluatedProperties around them",
            json!({
                "items": {
                    "unevaluatedProperties": false,
                    "allOf": [{ "$ref": "#/$defs/all/items" }]
                },
                "$defs": {
                    "all": serde_json::from_str::<Value>(
                        &multiplied(|a, b| json!({ "anyOf": [a, b] }), &all)
                            .replace("#/$defs/", "#/$defs/all/$defs/")
                    ).unwrap()
                }
            })
            .to_string(),
        ),
        (
            "unevaluatedProperties on each level",
            multiplied(
                |a, b| json!({ "allOf": [a, b], "unevaluatedProperties": false }),
                &all,
            ),
        ),
    ]
}

const MULTIPLIED: &str = r#"[{"a":1,"b":2}]"#;

#[test]
fn steps_are_counted_for_each_record() {
    let run = |(name, schema): (&'static str, String)| {
        let schema = read(&schema);
        on_a_thread(move || {
            let (said, steps) = counted(&schema, MULTIPLIED);
            assert_eq!((said, steps), (Checked::Untested, allowed(4)), "{name}");
            let (said, steps) = counted(&schema, "[]");
            assert_eq!(said, Checked::Fits, "{name}");
            assert!(steps < 100, "{name}: {steps}");
        });
    };
    thread::scope(|scope| {
        for one in multiplying() {
            scope.spawn(move || run(one));
        }
    });
}

#[test]
fn large_records_get_more_steps() {
    // Nine schemas for each number: only with the steps for its values is it tested.
    let count = if cfg!(debug_assertions) {
        1_300_000
    } else {
        3_900_000
    };
    let rest = [true; 7];
    let schema = json!({ "items": { "type": "integer", "minimum": 0, "allOf": rest } });
    let schema = read(schema);
    let record = list(count, |number| (number % 7).to_string());
    let (said, steps) = on_a_thread(move || counted(&schema, &record));
    assert_eq!(said, Checked::Fits);
    assert!(
        steps > SCHEMA_MAX_STEPS && steps < allowed(count),
        "{steps}"
    );
}

/// What a schema has looked at is noted while it looks: so `unevaluatedProperties` on each of
/// many levels makes no level ask the next one twice.
#[test]
fn what_is_left_is_known_after_one_look() {
    let mut schema = json!({ "properties": { "a": true } });
    for _ in 0..60 {
        schema = json!({ "allOf": [schema], "unevaluatedProperties": false });
    }
    let (said, steps) = counted(&read(schema), r#"{"a":1}"#);
    assert_eq!(said, Checked::Fits);
    assert!(steps < 1_000, "{steps}");
}

#[test]
fn a_text_is_compiled_a_few_times() {
    let schema = read(json!({ "items": { "format": "regex" } }));
    // The other steps are far fewer than those for the values.
    let most = usize::try_from(SCHEMA_MAX_STEPS / SCHEMA_REGEX_FORMAT_STEPS).unwrap();
    let record = |count: usize| list(count, |number| format!("\"a{number}\""));
    let (said, steps) = counted(&schema, &record(most));
    assert_eq!(said, Checked::Fits);
    assert!(steps >= most as u64 * SCHEMA_REGEX_FORMAT_STEPS);
    assert_eq!(counted(&schema, &record(most + 1)).0, Checked::Untested);
    // Any other format is a look at a text.
    let schema = read(json!({ "items": { "format": "email" } }));
    assert!(counted(&schema, &record(most + 1)).1 < 100);
}

// ------------------------------------------------------------------ searches

/// Letters that nobody can foretell, always the same ones.
fn letters(count: usize, of: &str, mut seed: u64) -> String {
    let of: Vec<char> = of.chars().collect();
    let mut letter = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        of[usize::try_from(seed >> 20).unwrap() % of.len()]
    };
    (0..count).map(|_| letter()).collect()
}

/// What earlier records have left behind changes neither the answer nor the steps.
#[test]
fn a_record_takes_the_same_work_each_time() {
    let ends = ["[\\pL--a-z]{150}#", "b[a-z]{30}q", "a[a-z ]*b\\w{14}#"];
    let many: Vec<Value> = (0..9)
        .map(
            |number| json!({ "pattern": format!("(?s)a.*b[a-z]{{{}}}q|{}", 26 + number, ends[0]) }),
        )
        .collect();
    let long = json!(letters(97 << 10, "ab", 88_172_645_463_325_252)).to_string();
    let short: Vec<String> = (0..300).map(|seed| letters(600, "ab ", seed + 1)).collect();
    let short = json!(short).to_string();
    let cases = [
        (json!({ "allOf": many }), &long),
        (json!({ "pattern": ends[2] }), &long),
        (json!({ "items": { "pattern": ends[2] } }), &short),
        (json!({ "items": { "pattern": ends[1] } }), &short),
        (
            json!({ "items": { "allOf": [{ "pattern": ends[2] }, { "pattern": ends[1] }] } }),
            &short,
        ),
    ];
    for (schema, record) in cases {
        // All that is used up shows how much was done.
        let work = |schema: &Schema, record: &str| counted(schema, record);
        let fresh = read(&schema);
        let first = work(&fresh, record);
        for turn in 0..3 {
            assert_eq!(work(&fresh, record), first, "turn {turn}: {schema}");
        }
        // After another text, and on several threads at once.
        for other in [&long, &short] {
            work(&fresh, other);
            assert_eq!(work(&fresh, record), first, "{schema}");
        }
        thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| assert_eq!(work(&fresh, record), first, "{schema}"));
            }
        });
        assert_eq!(work(&read(&schema), record), first, "{schema}");
    }
}

/// A search that runs out of its units has no answer, and "it finds nothing" is one: here it
/// would make the record fit.
#[test]
fn searches_that_are_given_up_say_nothing() {
    let pattern = |number: usize| {
        let number = 100 + number;
        json!({ "pattern": format!("(?s)a.*b[a-z]{{30}}q|[\\pL--a-z]{{110}}{number}") })
    };
    let text = json!(letters(20_000, "ab", 88_172_645_463_325_252)).to_string();
    let run = |is_not: bool| {
        let one = |number| {
            let pattern = pattern(number);
            if is_not {
                json!({ "not": pattern })
            } else {
                pattern
            }
        };
        let all: Vec<Value> = (0..95).map(one).collect();
        let (schema, record) = (read(json!({ "allOf": all })), text.clone());
        let (said, steps) = on_a_thread(move || counted(&schema, &record));
        assert_eq!(said, Checked::Untested, "under not: {is_not}");
        // Not the steps were used up, but the units of the searches: ten for one of these.
        assert!(
            (SCHEMA_SEARCH_MAX_UNITS / 10..allowed(1) + 10_000).contains(&steps),
            "{steps}"
        );
    };
    thread::scope(|scope| {
        scope.spawn(|| run(true));
        scope.spawn(|| run(false));
    });
}

/// Expressions as people write them, on as many texts as a long record has.
#[test]
fn usual_expressions_are_no_much_work() {
    const TEXTS: usize = 75_000;
    let name = |number: usize| {
        let seed = number as u64 + 1;
        format!(
            "\"{} {}\"",
            letters(12, "abcdeé", seed),
            letters(14, "xyzäö-", seed)
        )
    };
    let word = |number: usize| format!("\"{}\"", letters(20, "abcdefgé_7", number as u64 + 1));
    let mail = |number: usize| format!("\"user.{number}@mail.example.com\"");
    let cases: [(&str, String); 4] = [
        (r"^[\p{L} '-]{1,100}$", list(TEXTS, name)),
        (r"^\w{1,50}$", list(TEXTS, word)),
        ("^.{1,255}$", list(TEXTS, name)),
        (r"^[\w.+-]+@[\w-]+(\.[\w-]+)+$", list(TEXTS, mail)),
    ];
    for (pattern, record) in cases {
        let schema = read(json!({ "items": { "pattern": pattern } }));
        let said = on_a_thread(move || counted(&schema, &record).0);
        assert_eq!(said, Checked::Fits, "{pattern}");
    }
}

// ------------------------------------------------------------------ values, bytes, nesting

#[test]
fn a_record_has_a_most_of_values() {
    let schema = Arc::new(read("{}"));
    for (count, said) in [
        // The array is a value, too.
        (SCHEMA_VALUES_MAX - 1, Checked::Fits),
        (SCHEMA_VALUES_MAX, Checked::Untested),
    ] {
        let (schema, record) = (Arc::clone(&schema), list(count, |_| "1".to_owned()));
        assert_eq!(
            on_a_thread(move || counted(&schema, &record).0),
            said,
            "{count}"
        );
    }
}

#[test]
fn a_record_has_a_most_of_bytes() {
    let schema = Arc::new(read("{}"));
    let most = usize::try_from(TESTED_RECORD_MAX_BYTES).unwrap();
    for (bytes, said) in [(most, Checked::Fits), (most + 1, Checked::Untested)] {
        let (schema, record) = (Arc::clone(&schema), "1".to_owned() + &" ".repeat(bytes - 1));
        assert_eq!(
            on_a_thread(move || counted(&schema, &record).0),
            said,
            "{bytes}"
        );
    }
}

#[test]
fn nesting_is_bounded() {
    let inside = |depth: usize| r#"{"items":"#.repeat(depth - 1) + "{}" + &"}".repeat(depth - 1);
    let most = SCHEMA_CHECK_MAX_DEPTH;
    assert_eq!(check(inside(most), nested(most)), Checked::Fits);
    assert_eq!(check(inside(most + 1), nested(most + 1)), Checked::Untested);
    // The record ends before the schema does.
    assert_eq!(check(inside(most + 1), nested(most)), Checked::Fits);
    assert_eq!(check(inside(5_000), nested(most - 1)), Checked::Fits);

    // A tree: two schemas for each level.
    let tree = json!({ "items": { "$ref": "#" } });
    assert_eq!(check(&tree, nested(most / 2)), Checked::Fits);
    assert_eq!(check(&tree, nested(most / 2 + 1)), Checked::Untested);

    let deep = nested(200_000);
    assert_eq!(check("{}", &deep), Checked::Fits);
    assert_eq!(check(&tree, &deep), Checked::Untested);
    // Two values are compared without the call stack.
    let only = format!(r#"{{"const":{deep},"enum":[{deep}]}}"#);
    assert_eq!(check(&only, &deep), Checked::Fits);
    assert!(matches!(check(&only, nested(199_999)), Checked::Breaks(_)));
}

/// What leads from one schema into the next one, each as deep as schemas can be.
#[test]
fn every_keyword_can_be_nested() {
    let most = SCHEMA_CHECK_MAX_DEPTH;
    let object = r#"{"a":"#.repeat(most) + "1" + &"}".repeat(most);
    // One more: a schema for the items of an empty array looks at nothing.
    let array = nested(most + 1);
    // Before and behind the schema inside, and the record.
    let shapes: [(&str, &str, &str); 16] = [
        (r#"{"items":"#, "}", &array),
        (r#"{"prefixItems":["#, "]}", &array),
        (r#"{"contains":"#, "}", &array),
        (r#"{"unevaluatedItems":"#, "}", &array),
        (r#"{"properties":{"a":"#, "}}", &object),
        (r#"{"patternProperties":{"a":"#, "}}", &object),
        (r#"{"additionalProperties":"#, "}", &object),
        (r#"{"unevaluatedProperties":"#, "}", &object),
        (r#"{"dependentSchemas":{"a":"#, "}}", r#"{"a":1}"#),
        (r#"{"allOf":["#, "]}", "1"),
        (r#"{"anyOf":["#, "]}", "1"),
        (r#"{"oneOf":["#, "]}", "1"),
        (r#"{"not":"#, "}", "1"),
        (r#"{"if":"#, "}", "1"),
        (r#"{"if":true,"then":"#, "}", "1"),
        (r#"{"unevaluatedProperties":true,"allOf":["#, "]}", "{}"),
    ];
    for (open, close, record) in shapes {
        for (depth, is_tested) in [(most, true), (most + 1, false)] {
            // 100 of the regular expression would be too many: only its last levels have it.
            let patterns = if open.contains("patternProperties") {
                100
            } else {
                depth - 1
            };
            let plain = depth - 1 - patterns.min(depth - 1);
            let schema = r#"{"properties":{"a":"#.repeat(plain)
                + &open.repeat(depth - 1 - plain)
                + "true"
                + &close.repeat(depth - 1 - plain)
                + &"}}".repeat(plain);
            let said = check(&schema, record);
            assert_eq!(said != Checked::Untested, is_tested, "{open} {depth}");
        }
    }

    // A name is looked at in a check of its own, and that one is as deep as it stands.
    for (depth, is_tested) in [(most, true), (most + 1, false)] {
        let inside = r#"{"allOf":["#.repeat(depth - 2) + "true" + &"]}".repeat(depth - 2);
        let schema = format!(r#"{{"propertyNames":{inside}}}"#);
        let said = check(&schema, r#"{"a":1}"#);
        assert_eq!(
            said != Checked::Untested,
            is_tested,
            "propertyNames {depth}"
        );
    }
}

// ------------------------------------------------------------------ what is said

fn violations(schema: impl Display, record: impl Into<String>) -> Violations {
    match check(schema, record) {
        Checked::Breaks(violations) => violations,
        other => panic!("{other:?}"),
    }
}

#[test]
fn kinds_are_bounded() {
    let required = |count: usize| {
        let names: Vec<String> = (0..count).map(|number| format!("k{number}")).collect();
        json!({ "required": names })
    };
    let most = KINDS_PER_RECORD_MAX;
    for count in [most, most + 1, 20_000] {
        let said = violations(required(count), "{}");
        assert_eq!(said.kinds.len(), count.min(most));
        assert_eq!(said.has_others, count > most, "{count}");
        assert_eq!(said.kinds[most - 1], format!("k{} · required", most - 1));
        assert_eq!(said.first.len(), 20);
    }
    // One that is known already is not one of the others.
    let mut twice = required(most);
    twice["allOf"] = json!([required(most)]);
    assert!(!violations(twice, "{}").has_others);

    // The place of a kind, and not its keyword, has a most of bytes.
    let longest = "k".repeat(VIOLATION_KIND_MAX_BYTES);
    let said = violations(json!({ "required": [longest] }), "{}");
    assert_eq!(said.kinds, [format!("{longest} · required")]);
    assert!(!said.has_others);
    for name in ["k".repeat(VIOLATION_KIND_MAX_BYTES + 1), "k".repeat(300)] {
        let said = violations(json!({ "required": [name] }), "{}");
        assert_eq!((said.kinds.len(), said.has_others), (0, true));
        assert_eq!(said.first.len(), 1);
    }
    // A place gets longer with each name on the way: stars count, too.
    let stars = |count: usize| {
        let open = r#"{"additionalProperties":"#.repeat(count);
        open + r#"{"type":"null"}"# + &"}".repeat(count)
    };
    let record = |count: usize| r#"{"a":"#.repeat(count) + "1" + &"}".repeat(count);
    for (count, has_others) in [(128, false), (129, true)] {
        let said = violations(stars(count), record(count));
        assert_eq!(said.has_others, has_others, "{count}");
        assert_eq!(said.kinds.len(), usize::from(!has_others), "{count}");
    }
}

#[test]
fn messages_and_paths_are_cut() {
    let long = "\u{202E}\"<b>é".repeat(120_000);
    assert!(long.len() > 1 << 20);
    let half = &long[..long.floor_char_boundary(600_000)];
    // Every message that quotes a value or a name.
    for (schema, record) in [
        (json!({ "const": half }), json!(1)),
        (json!({ "enum": [half, 1, 2, 3, 4, 5] }), json!(0)),
        (json!({ "required": [half] }), json!({})),
        (
            json!({ "dependentRequired": { "a": [half] } }),
            json!({ "a": 1 }),
        ),
        (
            json!({ "dependentRequired": { half: ["a"] } }),
            json!({ half: 1 }),
        ),
        (
            json!({ "additionalProperties": false }),
            json!({ long.clone(): 1 }),
        ),
        (
            json!({ "unevaluatedProperties": false }),
            json!({ long.clone(): 1 }),
        ),
        (
            json!({ "propertyNames": false }),
            json!({ long.clone(): 1 }),
        ),
        (
            json!({ "pattern": format!("^{}$", "é".repeat(3_000)) }),
            json!(long),
        ),
    ] {
        let said = violations(&schema, record.to_string());
        let message = &said.first[0].message;
        let length = message.chars().count();
        assert!(length <= VIOLATION_MESSAGE_MAX_CHARS, "{length}");
        assert!(message.contains('…'), "{message}");
        // What stands before the cut is no half of an escape.
        let before = message.split('…').next().unwrap();
        let backslashes = before
            .chars()
            .rev()
            .take_while(|&sign| sign == '\\')
            .count();
        assert_eq!(backslashes % 2, 0, "{message}");
        // A name of 1 MiB is no part of the path: it ends before.
        assert_eq!(said.first[0].path, []);
    }
    let pattern = json!({ "pattern": "é".repeat(3_000) });
    let said = violations(pattern, "\"\"");
    let length = said.first[0].message.chars().count();
    assert_eq!(length, VIOLATION_MESSAGE_MAX_CHARS);

    // 900 names of 10 bytes inside one another.
    const DEPTH: usize = 900;
    let name = "abcdefghij";
    let schema = r#"{"additionalProperties":"#.repeat(DEPTH) + "false" + &"}".repeat(DEPTH);
    let record = format!(r#"{{"{name}":"#).repeat(DEPTH) + "1" + &"}".repeat(DEPTH);
    let path = violations(schema, record).first.remove(0).path;
    let whole = VIOLATION_PATH_MAX_BYTES / name.len();
    assert!(whole < DEPTH);
    assert_eq!(path, vec![PathStep::Key(name.to_owned()); whole]);
    // Exactly as long as a path can be, and one byte more.
    for (length, steps) in [
        (VIOLATION_PATH_MAX_BYTES, 1),
        (VIOLATION_PATH_MAX_BYTES + 1, 0),
    ] {
        let record = json!({ "x".repeat(length): 1 }).to_string();
        let said = violations(
            json!({ "additionalProperties": { "type": "null" } }),
            record,
        );
        assert_eq!(said.first[0].path.len(), steps, "{length}");
    }
}

#[test]
fn the_table_of_kinds_is_bounded() {
    const THREADS: usize = 8;
    const NAMES: usize = 5_000;
    let table = Arc::new(KindTable::default());
    let start = Arc::new(Barrier::new(THREADS));
    let threads: Vec<_> = (0..THREADS)
        .map(|thread| {
            let (table, start) = (Arc::clone(&table), Arc::clone(&start));
            thread::spawn(move || {
                start.wait();
                // Each begins at another name, and asks for each one twice.
                let names = (0..2 * NAMES).map(|at| (at + thread * NAMES / THREADS) % NAMES);
                names
                    .map(|name| (name, table.number(&format!("k{name}"))))
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    let mut numbers: HashMap<usize, u32> = HashMap::new();
    let mut had_none = 0;
    for thread in threads {
        for (name, number) in thread.join().expect("it ends") {
            if number == OTHER_KINDS {
                had_none += 1;
            } else {
                // A name keeps its number, whoever asks.
                assert_eq!(*numbers.entry(name).or_insert(number), number, "k{name}");
            }
        }
    }
    let most = u32::try_from(VIOLATION_KINDS_MAX).unwrap();
    let given: BTreeSet<u32> = numbers.values().copied().collect();
    assert_eq!(numbers.len(), VIOLATION_KINDS_MAX);
    assert_eq!(given, (1..=most).collect(), "each once");
    // One that has a number was never told anything else.
    let without = NAMES - VIOLATION_KINDS_MAX;
    assert_eq!(had_none, without * THREADS * 2);
    let names = table.names();
    assert_eq!(names.len(), VIOLATION_KINDS_MAX);
    for (name, number) in numbers {
        assert_eq!(names[&number], format!("k{name}"));
    }
}

/// Threads that ask for a new name at the same moment get one number.
#[test]
fn a_kind_has_one_number_for_all_threads() {
    const THREADS: usize = 4;
    const TABLES: usize = 20;
    let tables: Vec<KindTable> = (0..TABLES).map(|_| KindTable::default()).collect();
    let tables = &tables;
    // Those that sleep at a barrier wake one after another. These stay awake.
    let arrived = &AtomicUsize::new(0);
    let ask = || {
        let mut given = Vec::new();
        for turn in 0..TABLES * VIOLATION_KINDS_MAX {
            let name = format!("k{turn}");
            arrived.fetch_add(1, Ordering::SeqCst);
            while arrived.load(Ordering::SeqCst) < THREADS * (turn + 1) {
                thread::yield_now();
            }
            given.push(tables[turn / VIOLATION_KINDS_MAX].number(&name));
        }
        given
    };
    let expected = 1..=u32::try_from(VIOLATION_KINDS_MAX).unwrap();
    let expected: Vec<u32> = (0..TABLES).flat_map(|_| expected.clone()).collect();
    thread::scope(|scope| {
        let threads: Vec<_> = (0..THREADS).map(|_| scope.spawn(ask)).collect();
        for thread in threads {
            assert!(thread.join().expect("it ends") == expected);
        }
    });
}

/// Threads that find new names while there is room for a part of them.
#[test]
fn a_table_that_gets_full_gives_no_number_too_many() {
    const THREADS: usize = 4;
    const ROOM: usize = 2;
    for _ in 0..100 {
        let table = KindTable::default();
        for name in 0..VIOLATION_KINDS_MAX - ROOM {
            table.number(&format!("k{name}"));
        }
        let start = Barrier::new(THREADS);
        thread::scope(|scope| {
            for thread in 0..THREADS {
                let (table, start) = (&table, &start);
                scope.spawn(move || {
                    let name = format!("of thread {thread}");
                    start.wait();
                    let number = table.number(&name);
                    assert!(number as usize <= VIOLATION_KINDS_MAX, "{number}");
                });
            }
        });
        assert_eq!(table.names().len(), VIOLATION_KINDS_MAX);
    }
}

// ------------------------------------------------------------------ long lists, long texts

/// How many values the longest records have. More of them mean more steps, and no other steps, so
/// a build without optimization gets fewer.
const MANY: usize = if cfg!(debug_assertions) {
    100_000
} else {
    3_000_000
};

/// Lists in a schema of nearly 1 MiB, on a record with many values: each entry is a step, so
/// the record is given up soon.
#[test]
fn long_lists_in_a_schema_are_counted() {
    let numbers = Arc::new(list(MANY, |number| (number % 7).to_string()));
    let objects = Arc::new(list(MANY / 2, |_| r#"{"a":1}"#.to_owned()));
    let wide: Vec<String> = (0..400_000).map(|name| format!("\"k{name}\":1")).collect();
    let wide = Arc::new(format!("{{{}}}", wide.join(",")));
    let texts = |count: usize| list(count, |number| format!("\"{number}\""));
    let named = |count: usize, value: &str| {
        let all: Vec<String> = (0..count)
            .map(|name| format!("\"{name}\":{value}"))
            .collect();
        format!("{{{}}}", all.join(","))
    };
    let patterns: Vec<String> = (0..100).map(|name| format!("\"z{name}$\":{{}}")).collect();
    let cases = [
        (
            "enum",
            list(150_000, |number| (number + 100).to_string()),
            &numbers,
        ),
        ("enum", texts(100_000), &numbers),
        ("required", texts(100_000), &objects),
        (
            "dependentRequired",
            format!(r#"{{"a":{}}}"#, texts(100_000)),
            &objects,
        ),
        ("dependentRequired", named(80_000, "[]"), &objects),
        ("dependentSchemas", named(80_000, "true"), &objects),
        ("anyOf", list(150_000, |_| "false".to_owned()), &numbers),
    ];
    let mut cases: Vec<_> = cases
        .into_iter()
        .map(|(word, value, record)| (word, format!(r#"{{"items":{{"{word}":{value}}}}}"#), record))
        .collect();
    let patterns = format!(r#"{{"patternProperties":{{{}}}}}"#, patterns.join(","));
    cases.push(("patternProperties", patterns, &wide));
    // These are all different, and there are more of them than the steps allow.
    let different = Arc::new(list(1_100_000, |number| number.to_string()));
    let unique = r#"{"uniqueItems":true}"#.to_owned();
    cases.push(("uniqueItems", unique, &different));
    // One kind over and over: a violation that is known already takes no long time.
    let few: Vec<String> = (0..500).map(|number| format!("k{number}")).collect();
    let few = json!({ "items": { "required": few } }).to_string();
    cases.push(("required", few, &objects));
    for (word, schema, record) in cases {
        let (schema, record) = (read(&schema), Arc::clone(record));
        let (said, steps) = on_a_thread(move || counted(&schema, &record));
        assert_eq!(said, Checked::Untested, "{word}");
        assert!(steps <= allowed(SCHEMA_VALUES_MAX), "{word}: {steps}");
    }
}

/// The number of the schema is worked out once, when it is read.
#[test]
fn a_long_step_is_read_once() {
    let step = format!("1{}", "0".repeat(999_998));
    let schema = read(format!(r#"{{"items":{{"multipleOf":{step}}}}}"#));
    let record = list(300_000, |_| "0".to_owned());
    let (said, steps) = on_a_thread(move || counted(&schema, &record));
    assert_eq!(said, Checked::Fits);
    assert!(steps < 700_000, "{steps}");
}

#[test]
fn long_numbers_in_a_record_are_counted() {
    const LENGTH: usize = 1 << 20;
    const STEPS: u64 = 16_384;
    let one = "1".repeat(LENGTH);
    let few = Arc::new(list(3, |_| one.clone()));
    let choices: Vec<usize> = (0..1_000).collect();
    let some = &choices[..10];
    // Each of these reads the number once.
    for (schema, reads) in [
        (json!({ "type": "number" }), 0),
        (json!({ "type": "integer" }), 1),
        (json!({ "minimum": 1, "maximum": 2 }), 1),
        (json!({ "multipleOf": 0.5 }), 1),
        (json!({ "enum": some }), 1),
        (
            json!({ "type": "integer", "minimum": 1, "multipleOf": 3 }),
            3,
        ),
        (json!({ "const": 2 }), 1),
    ] {
        let schema = read(json!({ "items": schema }));
        let record = Arc::clone(&few);
        let (said, steps) = on_a_thread(move || counted(&schema, &record));
        assert_ne!(said, Checked::Untested);
        assert_eq!(steps / STEPS, 3 * reads, "{steps}");
    }
    let count = if cfg!(debug_assertions) { 6 } else { 60 };
    let many = list(count, |_| one.clone());
    let schema = read(json!({
        "items": { "type": "integer", "minimum": 1, "multipleOf": 3, "enum": choices }
    }));
    let (said, steps) = on_a_thread(move || counted(&schema, &many));
    assert!(matches!(said, Checked::Breaks(_)));
    assert!(
        steps >= count as u64 * 4 * STEPS && steps <= allowed(count + 1),
        "{steps}"
    );
}

/// Texts are counted by their length, whatever asks for them.
#[test]
fn long_texts_are_counted() {
    const LENGTH: usize = 4 << 20;
    let text = json!("a".repeat(LENGTH)).to_string();
    let escaped = format!("\"{}\"", "\\u0061".repeat(LENGTH / 6));
    let unlike = json!("b".repeat(LENGTH)).to_string();
    let within = |record: &str| format!("[{record}]");
    for (schema, record) in [
        (json!({ "maxLength": 1 }), &text),
        (json!({ "format": "email" }), &text),
        (json!({ "pattern": "b" }), &text),
        (json!({ "enum": ["a"] }), &escaped),
        (json!({ "const": "a" }), &unlike),
    ] {
        let (schema, record) = (read(schema), record.clone());
        let (said, steps) = on_a_thread(move || counted(&schema, &record));
        assert!(matches!(said, Checked::Breaks(_)));
        assert!((4_096..100_000).contains(&steps), "{steps}");
    }
    // The text of a list whose items are compared, and a name.
    let schema = read(json!({ "uniqueItems": true }));
    let (said, steps) = counted(&schema, &within(&text));
    assert_eq!(said, Checked::Fits);
    assert!(steps >= 4_096, "{steps}");
    let schema = read(json!({ "maxProperties": 1 }));
    let (said, steps) = counted(&schema, &format!("{{{text}:1}}"));
    assert_eq!(said, Checked::Fits);
    assert!(steps >= 4_096, "{steps}");
}

/// A format is much slower than any other look at a text. Each text of the longest record can
/// be looked at once, and not a hundred times.
#[test]
fn formats_are_counted_by_what_they_take() {
    // Not the whole length: a build without optimization takes long for it.
    const PART: u64 = 16;
    let length = usize::try_from(TESTED_RECORD_MAX_BYTES / PART).unwrap();
    let text = json!(format!("a:{}", "b".repeat(length))).to_string();
    for (format, least) in [
        ("uri", 20),
        ("iri-reference", 20),
        ("email", 20),
        ("time", 20),
    ] {
        let schema = read(json!({ "format": format }));
        let (said, steps) = counted(&schema, &text);
        assert_ne!(said, Checked::Untested);
        assert!(steps * PART < SCHEMA_MAX_STEPS, "{format}: {steps}");
        assert!(steps * PART * least > SCHEMA_MAX_STEPS, "{format}: {steps}");
    }
}

/// What the reference does not count and a schema can repeat: the walk over a long array, over
/// many keys, and over the schemas on the way.
#[test]
fn walks_are_counted() {
    const COUNT: usize = 100_000;
    let long = list(COUNT, |_| "1".to_owned());
    let (_, steps) = counted(&read(json!({ "minItems": 1 })), &long);
    assert!(steps as usize >= COUNT / 10, "{steps}");
    let keys: Vec<String> = (0..COUNT).map(|name| format!("\"{name}\":1")).collect();
    let wide = format!("{{{}}}", keys.join(","));
    let (_, steps) = counted(&read(json!({ "minProperties": 1 })), &wide);
    assert!(steps as usize >= COUNT, "{steps}");

    // 800 resources inside one another, none of them with the anchor that is looked for but
    // the last one.
    const RESOURCES: usize = 800;
    let mut definitions = serde_json::Map::new();
    for number in 0..RESOURCES {
        let next = format!("r{}", number + 1);
        definitions.insert(
            format!("{number}"),
            json!({ "$id": format!("r{number}"), "$ref": next }),
        );
    }
    let last = json!({
        "$id": format!("r{RESOURCES}"), "items": { "$dynamicRef": "far#it" }
    });
    definitions.insert("last".to_owned(), last);
    let far = json!({ "$id": "far", "$defs": { "it": { "$dynamicAnchor": "it" } } });
    definitions.insert("far".to_owned(), far);
    let schema = json!({ "$id": "https://example.com/r", "$ref": "r0", "$defs": definitions });
    let schema = read(schema);
    let record = list(1_000, |_| "1".to_owned());
    let (said, steps) = on_a_thread(move || counted(&schema, &record));
    assert_eq!(said, Checked::Fits);
    assert!(steps as usize >= 1_000 * RESOURCES / 10, "{steps}");
}

/// Memory, as only Linux tells it without `unsafe` code.
#[cfg(target_os = "linux")]
mod memory {
    use std::process::Command;

    use bigjson_core::limits::MIB;

    use super::*;

    /// Set in the process that a test starts: it is the one that measures.
    const ALONE: &str = "BIGJSON_TEST_SCHEMA_ALONE";

    /// Whether this is the process of its own, in which nothing else runs. If not, that one is
    /// started, and has to end well.
    fn is_alone(name: &str) -> bool {
        if std::env::var_os(ALONE).is_some() {
            return true;
        }
        let program = std::env::current_exe().expect("this program");
        let output = Command::new(program)
            .args(["--exact", name, "--nocapture"])
            .env(ALONE, "1")
            // The allocator of Linux keeps large blocks otherwise, to give them out again.
            .env("MALLOC_MMAP_THRESHOLD_", "65536")
            // As the shipped program sets it at its start: what is freed goes back at once.
            .env("MIMALLOC_PURGE_DELAY", "0")
            .output()
            .expect("it runs");
        let said = String::from_utf8_lossy(&output.stdout);
        let errors = String::from_utf8_lossy(&output.stderr);
        for line in said.lines().filter(|line| line.contains("measured")) {
            println!("{line}");
        }
        assert!(output.status.success(), "{said}{errors}");
        assert!(said.contains("1 passed"), "{said}");
        false
    }

    /// The memory of this process now, or the most that it ever was, in bytes.
    fn memory(which: &str) -> u64 {
        let status = std::fs::read_to_string("/proc/self/status").expect("Linux has it");
        let line = status.lines().find_map(|line| line.strip_prefix(which));
        let kib = line.and_then(|line| line.trim().strip_suffix(" kB")?.parse::<u64>().ok());
        kib.expect("a number") * 1_024
    }

    /// The answer, by how much the memory grew meanwhile, and how much of it is kept.
    fn measured(schema: Schema, record: String) -> (Checked, u64, u64) {
        on_a_thread(move || {
            // A first check brings what is made once for each thread.
            assert_eq!(counted(&schema, "[]").0, Checked::Fits);
            let before = memory("VmRSS:");
            let said = counted(&schema, &record).0;
            let most = memory("VmHWM:").saturating_sub(before);
            assert_eq!(counted(&schema, "[]").0, Checked::Fits);
            let kept = memory("VmRSS:").saturating_sub(before);
            println!("measured: {} MiB, kept {} KiB", most / MIB, kept / 1_024);
            (said, most, kept)
        })
    }

    #[test]
    fn a_schema_that_multiplies_is_stopped() {
        if !is_alone("memory::a_schema_that_multiplies_is_stopped") {
            return;
        }
        let schemas: Vec<_> = multiplying();
        let schemas: Vec<_> = schemas
            .into_iter()
            .map(|(name, text)| (name, read(text)))
            .collect();
        let before = memory("VmRSS:");
        // All at once, and together they stay below.
        let threads: Vec<_> = schemas
            .into_iter()
            .map(|(name, schema)| {
                let run = move || on_a_thread(move || (name, counted(&schema, MULTIPLIED).0));
                thread::spawn(run)
            })
            .collect();
        for thread in threads {
            let (name, said) = thread.join().expect("it ends");
            assert_eq!(said, Checked::Untested, "{name}");
        }
        let most = memory("VmHWM:").saturating_sub(before);
        println!("measured: {} MiB", most / MIB);
        assert!(most < 64 * MIB, "{most}");
    }

    #[test]
    fn the_room_of_a_large_record_is_given_back() {
        if !is_alone("memory::the_room_of_a_large_record_is_given_back") {
            return;
        }
        let record = list(SCHEMA_VALUES_MAX - 1, |_| "1".to_owned());
        let (said, most, kept) = measured(read("{}"), record);
        assert_eq!(said, Checked::Fits);
        assert!(most > 64 * MIB, "24 bytes for each value: {most}");
        assert!(kept < MIB, "{kept}");
    }

    #[test]
    fn unique_items_have_a_most_of_memory() {
        if !is_alone("memory::unique_items_have_a_most_of_memory") {
            return;
        }
        let schema = r#"{"uniqueItems":true}"#;
        for (count, one, says) in [
            (900_000, "", Checked::Fits),
            (400_000, "[", Checked::Fits),
            // More than the steps allow: no table is made for them.
            (3_900_000, "", Checked::Untested),
        ] {
            let close = one.replace('[', "]");
            let record = list(count, |number| format!("{one}{number}{close}"));
            let (said, most, kept) = measured(read(schema), record);
            assert_eq!(said, says, "{count}");
            assert!(most < 256 * MIB, "{count}: {most}");
            // 24 bytes for each value, and for a moment half as much again. With the allocator
            // of the shipped program it was 175 MiB, and 210 with a table.
            let limit = if cfg!(target_env = "musl") { 192 } else { 160 };
            assert!(
                says == Checked::Fits || most < limit * MIB,
                "{count}: {most}"
            );
            assert!(kept < 2 * MIB, "{count}: {kept}");
        }
    }
}
