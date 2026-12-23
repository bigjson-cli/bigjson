//! The cases of the filter language (Conditions reference, section 17).
//!
//! The file is a copy of the one beside the reference. Package 2a adds the test
//! that runs every case through `cond`.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::PathBuf;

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
    let names = HashSet::from(["condition", "record", "expect", "note", "preview"]);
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
        (("\"error\"".to_owned(), true), 36),
        (("false".to_owned(), false), 23),
        (("false".to_owned(), true), 89),
        (("true".to_owned(), false), 32),
        (("true".to_owned(), true), 132),
    ];
    assert_eq!(counts, BTreeMap::from(expected));
    assert_eq!(counts.values().sum::<i32>(), 319);
}
