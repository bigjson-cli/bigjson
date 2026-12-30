//! The cases of the query language (Queries reference, section 17): the file itself.
//!
//! The file is a copy of the one beside the reference. What runs the cases stands in
//! tests of their own.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::PathBuf;

use serde_json::{Map, Value};

const FIELDS: [&str; 13] = [
    "query", "records", "format", "missing", "guard", "excel", "expect", "skipped", "failed",
    "error", "columns", "note", "js",
];

fn here(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn cases() -> Vec<Map<String, Value>> {
    let text = fs::read_to_string(here("tests/queries/cases.json")).expect("the file is there");
    serde_json::from_str(&text).expect("it is an array of objects")
}

fn is_text(value: &Value) -> bool {
    value.is_string()
}

fn are_texts(value: &Value) -> bool {
    value
        .as_array()
        .is_some_and(|items| items.iter().all(is_text))
}

/// Whether a field holds what the table of the reference says.
fn is_right(name: &str, value: &Value) -> bool {
    match name {
        "query" | "expect" | "note" => is_text(value),
        "records" | "columns" => are_texts(value),
        "format" => ["jsonl", "json", "csv", "tsv"]
            .iter()
            .any(|one| value == one),
        "missing" => {
            let json = |text: &str| serde_json::from_str::<Value>(text).is_ok();
            value == "omit"
                || value.as_object().is_some_and(|object| {
                    object.len() == 1 && object["value"].as_str().is_some_and(json)
                })
        }
        "guard" | "excel" | "js" => value.is_boolean(),
        "skipped" | "failed" => value.as_u64().is_some_and(|count| count > 0),
        "error" => value.as_object().is_some_and(|error| {
            let names: HashSet<_> = error.keys().map(String::as_str).collect();
            let is_whole = names == HashSet::from(["message", "start", "end"]);
            error["message"].is_string() && (is_whole || names == HashSet::from(["message"]))
        }),
        _ => false,
    }
}

#[test]
fn the_copy_of_the_query_cases_is_the_same() {
    let copy = fs::read(here("tests/queries/cases.json")).expect("the copy is there");
    let original = here("../../docs/superpowers/specs/2026-12-25-bigjson-queries-cases.json");
    let original = fs::read(original).expect("the original is there");
    assert!(
        copy == original,
        "copy the file from docs/superpowers/specs/ again"
    );
}

#[test]
fn every_query_case_has_the_fields_of_the_reference() {
    let mut seen = HashSet::new();
    for (at, case) in cases().iter().enumerate() {
        for (name, value) in case {
            assert!(FIELDS.contains(&name.as_str()), "case {at}: {name}");
            assert!(is_right(name, value), "case {at}: {name} is {value}");
        }
        for name in ["query", "records", "note", "js"] {
            assert!(case.contains_key(name), "case {at} has no {name}");
        }
        let has = |name: &str| case.contains_key(name);
        assert!(has("expect") != has("error"), "case {at}: one of the two");
        if let Some(error) = case.get("error") {
            for name in ["skipped", "failed", "columns"] {
                assert!(!has(name), "case {at}: {name} beside an error");
            }
            // Places count UTF-16 units, and lie between two characters.
            let query = case["query"].as_str().expect("a text");
            if let (Some(start), Some(end)) = (error.get("start"), error.get("end")) {
                let (start, end) = (start.as_u64(), end.as_u64());
                assert!(start <= end, "case {at}: from {start:?} to {end:?}");
                let mut places = HashSet::from([Some(0)]);
                let mut place = 0;
                for character in query.chars() {
                    place += character.len_utf16() as u64;
                    places.insert(Some(place));
                }
                assert!(places.contains(&start), "case {at}: start is {start:?}");
                assert!(places.contains(&end), "case {at}: end is {end:?}");
            }
        }
        if case["js"] == true {
            let is_plain = !has("error")
                && case.get("format").is_none_or(|format| format == "jsonl")
                && case.get("missing").is_none_or(|missing| missing == "omit")
                && !["skipped", "failed", "guard", "excel", "columns"]
                    .iter()
                    .any(|name| has(name));
            assert!(is_plain, "case {at} is not one for JavaScript");
        }
        let mut same = case.clone();
        same.retain(|name, _| !["note", "js", "expect", "error", "columns"].contains(&&**name));
        let same = serde_json::to_string(&same).expect("JSON");
        assert!(seen.insert(same), "case {at} is there twice");
    }
}

/// The numbers stand here and in the table of the reference, section 17, as for the
/// cases of conditions: whoever adds a case changes both.
#[test]
fn the_number_of_query_cases_is_that_of_the_reference() {
    let mut counts = BTreeMap::new();
    for case in cases() {
        let kind = if case.contains_key("error") {
            "error"
        } else {
            case.get("format")
                .and_then(Value::as_str)
                .unwrap_or("jsonl")
        };
        *counts
            .entry((kind.to_owned(), case["js"] == true))
            .or_insert(0) += 1;
    }
    let expected = [
        ("csv", false, 64),
        ("error", false, 350),
        ("json", false, 9),
        ("jsonl", false, 390),
        ("jsonl", true, 259),
        ("tsv", false, 9),
    ];
    let expected = expected.map(|(kind, js, count)| ((kind.to_owned(), js), count));
    assert_eq!(counts, BTreeMap::from(expected));
    assert_eq!(counts.values().sum::<i32>(), 1_081);
}
