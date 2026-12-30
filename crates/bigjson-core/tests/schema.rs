//! What a check says of a record, by the cases of the Schema reference.

use std::sync::Arc;
use std::thread;

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::STACK_BYTES;
use bigjson_core::limits::VIOLATIONS_PER_RECORD_MAX;
use bigjson_core::path::PathStep;
use bigjson_core::schema::{Checked, Schema, Violations};
use serde_json::{Value, json};

fn cases() -> Vec<Value> {
    let cases = include_str!("schema/cases.json");
    let cases: Vec<Value> = serde_json::from_str(cases).expect("the cases are JSON");
    let is_a_check = |case: &Value| case["says"].is_string();
    cases.into_iter().filter(is_a_check).collect()
}

/// Runs something on a thread with the stack that a check needs.
fn on_a_thread(run: impl FnOnce() + Send + 'static) {
    let thread = thread::Builder::new().stack_size(STACK_BYTES);
    let done = thread.spawn(run).expect("a thread").join();
    if let Err(panic) = done {
        std::panic::resume_unwind(panic);
    }
}

fn explain(schema: &Schema, record: &str, most: usize) -> Checked {
    let checked = schema.explain(
        record.as_bytes(),
        most,
        &mut u64::MAX.clone(),
        &Cancel::new(),
    );
    checked.expect("nobody stops it")
}

/// An answer in the form of the cases.
fn as_a_case(checked: &Checked) -> Value {
    let Violations {
        kinds,
        has_others,
        first,
    } = match checked {
        Checked::Fits => return json!({ "says": "fits" }),
        Checked::Broken => return json!({ "says": "broken" }),
        Checked::Untested => return json!({ "says": "untested" }),
        Checked::Breaks(violations) => violations,
    };
    let step = |step: &PathStep| match step {
        PathStep::Key(name) => json!(name),
        PathStep::Position(position) => json!(position),
    };
    let first: Vec<Value> = first
        .iter()
        .map(|one| {
            let path: Vec<Value> = one.path.iter().map(step).collect();
            json!({ "path": path, "message": one.message })
        })
        .collect();
    json!({ "says": "breaks", "kinds": kinds, "others": has_others, "violations": first })
}

/// What a case says of its record.
fn expected(case: &Value) -> Value {
    let mut expected = json!({ "says": case["says"] });
    if case["says"] == "breaks" {
        for field in ["kinds", "others", "violations"] {
            expected[field] = case[field].clone();
        }
    }
    expected
}

fn schema_of(case: &Value) -> Schema {
    let text = case["schema"].as_str().expect("a text");
    Schema::read(text).unwrap_or_else(|error| panic!("{}: {error}", case["note"]))
}

fn record_of(case: &Value) -> &str {
    case["record"].as_str().expect("a text")
}

#[test]
fn every_case_of_the_reference() {
    on_a_thread(|| {
        let cases = cases();
        assert_eq!(cases.len(), 742);
        let mut wrong = Vec::new();
        for case in &cases {
            let schema = schema_of(case);
            let said = as_a_case(&explain(
                &schema,
                record_of(case),
                VIOLATIONS_PER_RECORD_MAX,
            ));
            if said != expected(case) {
                let place = format!("{}: {}", case["group"], case["note"]);
                wrong.push(format!("{place}\n  {said}\n  and not {}", expected(case)));
            }
            // The plain check says the same, and describes nothing.
            let plain = schema.check(record_of(case).as_bytes(), &Cancel::new());
            let mut without = expected(case);
            if without["says"] == "breaks" {
                without["violations"] = json!([]);
            }
            if as_a_case(&plain.expect("nobody stops it")) != without {
                wrong.push(format!("{}: {}: check", case["group"], case["note"]));
            }
        }
        assert!(
            wrong.is_empty(),
            "{} are wrong:\n{}",
            wrong.len(),
            wrong.join("\n")
        );
    });
}

#[test]
fn a_schema_is_used_by_many_threads() {
    let cases = Arc::new(cases());
    let schemas: Arc<Vec<Schema>> = Arc::new(cases.iter().map(schema_of).collect());
    let threads: Vec<_> = (0..8)
        .map(|number| {
            let (cases, schemas) = (Arc::clone(&cases), Arc::clone(&schemas));
            let run = move || {
                // Each begins at another one, so different records meet in one schema.
                for at in 0..cases.len() {
                    let at = (at + number * cases.len() / 8) % cases.len();
                    let (case, schema) = (&cases[at], &schemas[at]);
                    let said = explain(schema, record_of(case), VIOLATIONS_PER_RECORD_MAX);
                    assert_eq!(as_a_case(&said), expected(case), "{}", case["note"]);
                }
            };
            let thread = thread::Builder::new().stack_size(STACK_BYTES);
            thread.spawn(run).expect("a thread")
        })
        .collect();
    for thread in threads {
        thread.join().expect("the same answers");
    }
}

/// The violations of a record that breaks a schema.
fn violations(schema: &Schema, record: &str, most: usize) -> Violations {
    match explain(schema, record, most) {
        Checked::Breaks(violations) => violations,
        other => panic!("{other:?}"),
    }
}

#[test]
fn no_more_violations_than_asked_for() {
    on_a_thread(|| {
        let schema = json!({ "items": { "type": "string", "enum": ["a"] }, "maxItems": 3 });
        let schema = Schema::read(&schema.to_string()).expect("a schema");
        let record = json!(vec![1; 49]).to_string();
        let all = violations(&schema, &record, 100);
        assert_eq!(all.first.len(), 50);
        assert_eq!(all.kinds, [". · maxItems", ". · type"]);
        for most in [0, 1, 20] {
            let some = violations(&schema, &record, most);
            assert_eq!(some.first, all.first[..most], "{most}");
            assert_eq!(some.kinds, all.kinds, "{most}");
            assert!(!some.has_others);
        }
    });
}

/// One schema with records, and whether each fits.
fn says(schema: &Value, records: &[(Value, bool)]) {
    let read = Schema::read(&schema.to_string()).expect("a schema");
    for (record, fits) in records {
        let said = explain(&read, &record.to_string(), 20);
        assert_eq!(said == Checked::Fits, *fits, "{record}: {said:?}\n{schema}");
        assert!(matches!(said, Checked::Fits | Checked::Breaks(_)));
    }
}

/// Section 3.5 of the reference, sentence by sentence.
#[test]
fn a_dynamic_reference_leads_to_the_outermost_schema_on_the_way() {
    on_a_thread(|| {
        // A schema that names what it does not know, as a type does in a program.
        let list = json!({
            "$id": "list", "items": { "$dynamicRef": "#item" },
            "$defs": { "any": { "$dynamicAnchor": "item" } }
        });
        let of = |id: &str, item: &str| {
            json!({
                "$id": id, "$ref": "list",
                "$defs": { "item": { "$dynamicAnchor": "item", "type": item } }
            })
        };
        // The way is what was entered to reach the place, and not left again: the lists of
        // `texts` and `numbers` are the same schema, and each knows its own items.
        let both = json!({
            "$id": "https://example.com/both",
            "properties": {
                "texts": { "$ref": "texts" }, "numbers": { "$ref": "numbers" },
                "all": { "allOf": [{ "$ref": "texts" }, { "$ref": "numbers" }] },
                "plain": { "$ref": "list" }
            },
            "$defs": { "l": list, "t": of("texts", "string"), "n": of("numbers", "number") }
        });
        says(
            &both,
            &[
                (json!({ "texts": ["a"], "numbers": [1] }), true),
                (json!({ "texts": [1] }), false),
                (json!({ "numbers": ["a"] }), false),
                (json!({ "plain": [1, "a", null] }), true),
                (json!({ "all": [] }), true),
                (json!({ "all": [1] }), false),
                (json!({ "all": ["a"] }), false),
            ],
        );

        // The outermost wins, not the nearest: `outer` leads to `middle`, which has one too.
        let three = json!({
            "$id": "https://example.com/outer", "$ref": "middle",
            "$defs": {
                "own": { "$dynamicAnchor": "item", "type": "null" },
                "m": of("middle", "string"), "l": list
            }
        });
        says(&three, &[(json!([null]), true), (json!(["a"]), false)]);

        // A resource on the way without such an anchor is passed over.
        let gap = json!({
            "$id": "https://example.com/outer", "$ref": "middle",
            "$defs": { "m": of("middle", "string"), "l": list }
        });
        says(&gap, &[(json!([null]), false), (json!(["a"]), true)]);

        // The resource that the address names has only an ordinary anchor of this name: it is
        // a `$ref`, whatever stands on the way.
        let ordinary = json!({
            "$id": "https://example.com/r", "items": { "$dynamicRef": "other#item" },
            "$defs": {
                "own": { "$dynamicAnchor": "item", "type": "string" },
                "o": { "$id": "other", "$defs": { "i": { "$anchor": "item", "type": "number" } } }
            }
        });
        says(&ordinary, &[(json!([1]), true), (json!(["a"]), false)]);

        // With an address of another resource the way is asked all the same.
        let far = json!({
            "$id": "https://example.com/r", "items": { "$dynamicRef": "other#item" },
            "$defs": {
                "own": { "$dynamicAnchor": "item", "type": "string" },
                "o": {
                    "$id": "other",
                    "$defs": { "i": { "$dynamicAnchor": "item", "type": "number" } }
                }
            }
        });
        says(&far, &[(json!([1]), false), (json!(["a"]), true)]);

        // Nothing on the way has one: the schema that it names.
        let alone = json!({
            "$id": "https://example.com/r", "items": { "$dynamicRef": "other#item" },
            "$defs": {
                "o": {
                    "$id": "other",
                    "$defs": { "i": { "$dynamicAnchor": "item", "type": "number" } }
                }
            }
        });
        says(&alone, &[(json!([1]), true), (json!(["a"]), false)]);
    });
}

/// The way goes through names, conditions and branches like through any other schema.
#[test]
fn every_keyword_leads_a_dynamic_reference() {
    on_a_thread(|| {
        let inner = json!({
            "$id": "inner", "$dynamicRef": "#it",
            "$defs": { "any": { "$dynamicAnchor": "it" } }
        });
        let schema = |keyword: &str, value: Value| {
            let mut schema = json!({
                "$id": "https://example.com/r",
                "$defs": {
                    "i": inner, "own": { "$dynamicAnchor": "it", "maxLength": 1, "minProperties": 1 }
                }
            });
            schema[keyword] = value;
            schema
        };
        let to = json!({ "$ref": "inner" });
        for (keyword, value, fits, breaks) in [
            (
                "propertyNames",
                to.clone(),
                json!({ "a": 1 }),
                json!({ "ab": 1 }),
            ),
            ("anyOf", json!([to, false]), json!("a"), json!("ab")),
            ("oneOf", json!([to, false]), json!("a"), json!("ab")),
            ("not", to.clone(), json!("ab"), json!("a")),
            ("contains", to.clone(), json!(["ab", "a"]), json!(["ab"])),
            ("prefixItems", json!([to]), json!(["a"]), json!(["ab"])),
            ("unevaluatedItems", to.clone(), json!(["a"]), json!(["ab"])),
            (
                "unevaluatedProperties",
                to.clone(),
                json!({ "x": "a" }),
                json!({ "x": "ab" }),
            ),
            (
                "additionalProperties",
                to.clone(),
                json!({ "x": "a" }),
                json!({ "x": "ab" }),
            ),
            (
                "patternProperties",
                json!({ "x": to }),
                json!({ "x": "a" }),
                json!({ "x": "ab" }),
            ),
            (
                "dependentSchemas",
                json!({ "": to }),
                json!({ "x": 1 }),
                json!(null),
            ),
            (
                "allOf",
                json!([{ "$ref": "#/$defs/i" }]),
                json!("a"),
                json!("ab"),
            ),
        ] {
            let records = [(fits, true), (breaks, false)];
            // Nothing breaks the one with a key that is not there.
            let count = if keyword == "dependentSchemas" { 1 } else { 2 };
            says(&schema(keyword, value), &records[..count]);
        }
        // Each name is looked at in a check of its own, and the way is still there afterwards.
        let behind = json!({
            "$id": "https://example.com/r", "$ref": "middle",
            "$defs": {
                "own": { "$dynamicAnchor": "it", "maxProperties": 1, "maxLength": 1 },
                "m": {
                    "$id": "middle", "propertyNames": { "$dynamicRef": "#it" },
                    "dependentSchemas": { "a": { "$dynamicRef": "#it" } },
                    "$defs": { "any": { "$dynamicAnchor": "it" } }
                }
            }
        });
        let records = [
            (json!({ "a": 1 }), true),
            (json!({ "b": 1, "c": 2 }), true),
            (json!({ "a": 1, "b": 2 }), false),
            (json!({ "ab": 1 }), false),
        ];
        says(&behind, &records);
        // `if` with an answer on either side.
        let mut when = schema("if", to.clone());
        when["then"] = json!({ "const": "a" });
        when["else"] = json!({ "const": "bc" });
        let records = [("a", true), ("b", false), ("bc", true), ("cd", false)];
        says(&when, &records.map(|(text, fits)| (json!(text), fits)));
    });
}

/// What joined schemas have looked at, when some of them do not fit (reference, section 4,
/// row 23).
#[test]
fn a_schema_that_does_not_fit_has_looked_at_nothing() {
    on_a_thread(|| {
        let knows = |name: &str, kind: &str| json!({ "properties": { name: { "type": kind } } });
        // All that fit count, not only the first; one that does not is as if it were not there.
        for keyword in ["anyOf", "oneOf"] {
            let several = json!([knows("a", "string"), {
                "required": ["b"], "properties": { "b": { "type": "null" } }
            }]);
            let schema = json!({ keyword: several, "unevaluatedProperties": false });
            says(
                &schema,
                &[
                    (json!({ "a": "x" }), true),
                    (json!({ "a": "x", "b": null }), keyword == "anyOf"),
                    (json!({ "a": 1, "b": null }), false),
                    (json!({ "b": null }), keyword == "anyOf"),
                ],
            );
        }
        // Deep inside: what fits below a schema that does not fit counts for nothing.
        let deep = json!({
            "anyOf": [
                { "allOf": [knows("a", "string"), { "required": ["z"] }] },
                { "allOf": [knows("b", "string")] }
            ],
            "unevaluatedProperties": false
        });
        says(
            &deep,
            &[
                (json!({ "b": "x" }), true),
                (json!({ "a": "x" }), false),
                (json!({ "a": "x", "b": "x" }), false),
                (json!({ "a": "x", "z": 1 }), false),
            ],
        );
        // What stands below `not` never counts, whether it says yes or no.
        let not = json!({ "not": { "properties": { "a": true } }, "unevaluatedProperties": false });
        let read = Schema::read(&not.to_string()).expect("a schema");
        let said = violations(&read, r#"{"a":1}"#, 20);
        assert_eq!(said.kinds, [". · not", ". · unevaluatedProperties"]);
        // The third branch of a `oneOf` counts also when the first two fit already.
        let one = json!({
            "oneOf": [knows("a", "string"), knows("b", "string"), knows("c", "string")],
            "unevaluatedProperties": false
        });
        let read = Schema::read(&one.to_string()).expect("a schema");
        let said = violations(&read, r#"{"a":"","b":"","c":""}"#, 20);
        assert_eq!(said.kinds, [". · oneOf"]);
    });
}

/// The violations stand in the order of the check, which can go back in the record.
#[test]
fn a_path_leads_to_its_value_in_any_order() {
    let schema = json!({ "allOf": [
        { "items": { "items": { "type": "null" } } },
        { "items": { "properties": { "b": false }, "contains": false } }
    ] });
    let schema = Schema::read(&schema.to_string()).expect("a schema");
    let said = violations(&schema, r#"[[1],{"a":1,"b":2},[null,3]]"#, 20);
    let paths: Vec<_> = said.first.iter().map(|one| one.path.clone()).collect();
    let at = PathStep::Position;
    assert_eq!(
        paths,
        [
            vec![at(0), at(0)],
            vec![at(2), at(1)],
            vec![at(0)],
            vec![at(1), PathStep::Key("b".to_owned())],
            vec![at(2)],
        ]
    );
}

/// Small and large objects are gone through in two ways.
#[test]
fn a_key_that_comes_again_hides_the_one_before() {
    let schema = json!({ "additionalProperties": { "type": "number" }, "maxProperties": 1 });
    for count in [2, 8, 9, 50] {
        let mut limits = schema.clone();
        limits["maxProperties"] = json!(count);
        let read = Schema::read(&limits.to_string()).expect("a schema");
        let names: Vec<String> = (0..count).map(|name| format!("\"k{name}\":1")).collect();
        // The first and the second name are there before with a text.
        let record = format!(r#"{{"k1":"","\u006b0":"",{}}}"#, names.join(","));
        assert_eq!(explain(&read, &record, 20), Checked::Fits, "{count}");
        let record = format!(r#"{{{},"\u006b1":""}}"#, names.join(","));
        let said = violations(&read, &record, 20);
        assert_eq!(said.kinds, ["* · type"], "{count}");
        assert_eq!(said.first.len(), 1);
    }
}

/// Many names in a large object are looked up in another way than a few.
#[test]
fn every_name_is_found_in_a_large_object() {
    for count in [5, 40] {
        let names: Vec<String> = (0..count).map(|name| format!("k{name}")).collect();
        let members = names.iter().map(|name| (name.clone(), json!(1)));
        let record = Value::Object(members.collect()).to_string();
        for missing in [0, 7, 8, 9, 20] {
            let mut required = names.clone();
            required.insert(missing.min(count), "missing".to_owned());
            let schema = json!({ "required": required, "dependentRequired": { "k1": required } });
            let schema = Schema::read(&schema.to_string()).expect("a schema");
            let said = violations(&schema, &record, 100);
            let kinds = ["missing · required", "missing · dependentRequired"];
            assert_eq!(said.kinds, kinds, "{count} {missing}");
            assert_eq!(said.first.len(), 2);
        }
    }
}
