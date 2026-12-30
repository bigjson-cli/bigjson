//! The cases of the filter language (Conditions reference, section 17).
//!
//! The file is a copy of the one beside the reference. Every case runs through
//! `cond` as a caller uses it.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::PathBuf;

use bigjson_core::cond::{Content, Subject, compile};
use serde_json::Value;

fn here(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn cases() -> Vec<Value> {
    let text = fs::read_to_string(here("tests/conditions/cases.json")).expect("the file is there");
    serde_json::from_str(&text).expect("it is a JSON array")
}

#[test]
fn the_copy_is_the_same_as_the_original() {
    let copy = fs::read(here("tests/conditions/cases.json")).expect("the copy is there");
    let original = here("../../docs/superpowers/specs/2026-12-23-bigjson-conditions-cases.json");
    let original = fs::read(original).expect("the original is there");
    assert!(
        copy == original,
        "copy the file from docs/superpowers/specs/ again"
    );
}

#[test]
fn every_case_has_the_fields_of_the_reference() {
    let names = HashSet::from(["condition", "record", "expect", "note", "preview", "tree"]);
    for (at, case) in cases().iter().enumerate() {
        let case = case
            .as_object()
            .unwrap_or_else(|| panic!("case {at} is an object"));
        let found: HashSet<_> = case.keys().map(String::as_str).collect();
        assert_eq!(found, names, "case {at}");
        for name in ["condition", "record", "note"] {
            assert!(case[name].is_string(), "case {at}: {name} is a text");
        }
        assert!(
            case["preview"].is_boolean(),
            "case {at}: preview is true or false"
        );
        let expect = &case["expect"];
        assert!(
            expect.is_boolean() || expect == "error",
            "case {at}: expect is {expect}"
        );
        // `form.rs` compares them.
        let is_tree = if expect == "error" {
            case["tree"].is_null()
        } else {
            case["tree"].is_string()
        };
        assert!(is_tree, "case {at}: tree is {}", case["tree"]);
    }
}

#[test]
fn the_number_of_cases_is_that_of_the_reference() {
    let mut counts = BTreeMap::new();
    for case in cases() {
        *counts
            .entry((case["expect"].to_string(), case["preview"] == true))
            .or_insert(0) += 1;
    }
    let expected = [
        (("\"error\"".to_owned(), false), 7),
        (("\"error\"".to_owned(), true), 64),
        (("false".to_owned(), false), 66),
        (("false".to_owned(), true), 97),
        (("true".to_owned(), false), 139),
        (("true".to_owned(), true), 133),
    ];
    assert_eq!(counts, BTreeMap::from(expected));
    assert_eq!(counts.values().sum::<i32>(), 506);
}

#[test]
fn every_case_gives_its_result() {
    let mut wrong = Vec::new();
    let mut counts = BTreeMap::new();
    for case in cases() {
        let text = |name: &str| case[name].as_str().expect("a text");
        let (condition, record) = (text("condition"), text("record"));
        let found = match compile(condition) {
            Err(_) => Value::from("error"),
            Ok(condition) => {
                let record = Subject {
                    content: Content::Text(record.as_bytes()),
                    number: Some(1),
                    key: None,
                };
                Value::from(condition.test(&record).is_true())
            }
        };
        let expected = &case["expect"];
        if found != *expected {
            wrong.push(format!(
                "{condition}\n  on {record}\n  expected {expected}, found {found}"
            ));
        }
        *counts.entry(found.to_string()).or_insert(0) += 1;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let expected = [("\"error\"", 71), ("false", 163), ("true", 272)];
    let expected = expected.map(|(result, count)| (result.to_owned(), count));
    assert_eq!(counts, BTreeMap::from(expected));
}
