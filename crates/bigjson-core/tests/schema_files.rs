//! The cases of the schema check (Schema reference, section 14): the file itself.
//!
//! The file is a copy of the one beside the reference. What runs the cases stands in
//! tests of their own.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::PathBuf;

use bigjson_core::limits::VIOLATIONS_PER_RECORD_MAX;
use bigjson_core::scan::validate;
use serde_json::{Map, Value, json};

type Case = Map<String, Value>;

/// Every keyword of the standard that asks something of a value ("Decided in the plan" of
/// phase 4, point 2).
const KEYWORDS: [&str; 44] = [
    "type",
    "enum",
    "const",
    "format",
    "minLength",
    "maxLength",
    "pattern",
    "minimum",
    "exclusiveMinimum",
    "maximum",
    "exclusiveMaximum",
    "multipleOf",
    "minItems",
    "maxItems",
    "uniqueItems",
    "prefixItems",
    "items",
    "contains",
    "minContains",
    "maxContains",
    "minProperties",
    "maxProperties",
    "required",
    "dependentRequired",
    "properties",
    "patternProperties",
    "additionalProperties",
    "propertyNames",
    "dependentSchemas",
    "$ref",
    "$dynamicRef",
    "allOf",
    "anyOf",
    "oneOf",
    "not",
    "if",
    "then",
    "else",
    "unevaluatedItems",
    "unevaluatedProperties",
    "$id",
    "$anchor",
    "$dynamicAnchor",
    "$defs",
];

/// Those of them that no kind ends with: what breaks is found by a schema inside them.
const WITHOUT_A_KIND: [&str; 15] = [
    "prefixItems",
    "items",
    "properties",
    "patternProperties",
    "dependentSchemas",
    "$ref",
    "$dynamicRef",
    "allOf",
    "if",
    "then",
    "else",
    "$id",
    "$anchor",
    "$dynamicAnchor",
    "$defs",
];

const FORMATS: [&str; 17] = [
    "email",
    "uuid",
    "date-time",
    "date",
    "ipv4",
    "time",
    "duration",
    "hostname",
    "ipv6",
    "uri",
    "uri-reference",
    "iri",
    "iri-reference",
    "uri-template",
    "json-pointer",
    "relative-json-pointer",
    "regex",
];

fn here(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn cases() -> Vec<Case> {
    let text = fs::read_to_string(here("tests/schema/cases.json")).expect("the file is there");
    serde_json::from_str(&text).expect("it is an array of objects")
}

fn text<'c>(case: &'c Case, name: &str) -> &'c str {
    case[name].as_str().expect("a text")
}

fn has_names(value: &Value, names: &[&str]) -> bool {
    let object = value.as_object();
    object.is_some_and(|all| {
        all.len() == names.len() && names.iter().all(|name| all.contains_key(*name))
    })
}

fn are_texts(value: &Value) -> bool {
    let items = value.as_array();
    items.is_some_and(|items| items.iter().all(Value::is_string))
}

/// `user.email · format`.
fn is_kind(kind: &Value) -> bool {
    let parts = kind.as_str().and_then(|kind| kind.rsplit_once(" · "));
    parts.is_some_and(|(place, word)| {
        !place.is_empty()
            && place.len() <= 256
            && (word == "not allowed" || KEYWORDS.contains(&word))
            && !WITHOUT_A_KIND.contains(&word)
    })
}

fn is_violation(violation: &Value) -> bool {
    has_names(violation, &["path", "message"])
        && violation["path"].as_array().is_some_and(|path| {
            path.iter()
                .all(|step| step.is_string() || step.as_u64().is_some())
        })
        && violation["message"]
            .as_str()
            .is_some_and(|message| (1..=400).contains(&message.chars().count()))
}

/// What a case gives, after its fields were compared with the table of the reference.
fn form(case: &Case) -> Result<&str, String> {
    let is = |right: bool, what: &str| if right { Ok(()) } else { Err(what.to_owned()) };
    let mut fields: HashSet<&str> = case.keys().map(String::as_str).collect();
    let is_marked = fields.remove("demo");
    is(!is_marked || case["demo"] == false, "`demo` is only false")?;
    let only = |names: &[&str]| {
        let right = names.iter().copied().collect::<HashSet<_>>() == fields;
        is(right, &format!("the fields are {fields:?}"))
    };
    is(
        ["group", "note"]
            .iter()
            .all(|name| case.get(*name).is_some_and(Value::is_string)),
        "`group` and `note` are texts",
    )?;
    if case.contains_key("inferred") {
        only(&["group", "note", "records", "inferred"])?;
        is(case["group"] == "inference", "the group is inference")?;
        is(are_texts(&case["records"]), "`records` are texts")?;
        let schema = case["inferred"].as_str().unwrap_or_default();
        let schema: Value = serde_json::from_str(schema).map_err(|error| error.to_string())?;
        is(schema["$schema"].is_string(), "`inferred` is a schema")?;
        return Ok("inferred");
    }
    is(case["schema"].is_string(), "`schema` is a text")?;
    if case.contains_key("refused") {
        only(&["group", "note", "schema", "refused"])?;
        let refused = &case["refused"];
        is(has_names(refused, &["code", "message"]), "`refused`")?;
        let message = refused["message"].as_str().unwrap_or_default();
        let starts = match refused["code"].as_str() {
            Some("schema") => ["Not valid JSON: ", "Not a valid schema: "].as_slice(),
            Some("schema_ref") => &["References to other files or URLs are not followed: "],
            _ => &[],
        };
        let is_known = starts.iter().any(|start| {
            message
                .strip_prefix(start)
                .is_some_and(|rest| !rest.is_empty())
        });
        is(is_known, "the code has another sentence")?;
        let is_json = validate(text(case, "schema").as_bytes()).is_ok();
        let says_json = !message.starts_with("Not valid JSON: ");
        is(is_json == says_json, "whether the schema is JSON")?;
        return Ok("refused");
    }
    is(case["record"].is_string(), "`record` is a text")?;
    let says = text(case, "says");
    let is_json = validate(text(case, "record").as_bytes()).is_ok();
    is(is_json != (says == "broken"), "whether the record is JSON")?;
    if says != "breaks" {
        only(&["group", "note", "schema", "record", "says"])?;
        let is_known = ["fits", "broken", "untested"].contains(&says);
        return is(is_known, "`says`").map(|()| says);
    }
    only(&[
        "group",
        "note",
        "schema",
        "record",
        "says",
        "kinds",
        "others",
        "violations",
    ])?;
    let kinds = case["kinds"].as_array().ok_or("`kinds` is a list")?;
    is(kinds.iter().all(is_kind), "a kind")?;
    let different: HashSet<_> = kinds.iter().map(Value::as_str).collect();
    is(different.len() == kinds.len(), "a kind is there twice")?;
    let others = case["others"].as_bool().ok_or("`others`")?;
    is(others || !kinds.is_empty(), "there is no kind")?;
    let violations = case["violations"].as_array().ok_or("`violations`")?;
    let is_some = (1..=VIOLATIONS_PER_RECORD_MAX).contains(&violations.len());
    is(is_some, "the number of violations")?;
    is(violations.iter().all(is_violation), "a violation")?;
    is(
        violations.len() >= kinds.len().min(VIOLATIONS_PER_RECORD_MAX),
        "a kind without a violation",
    )?;
    // Each path leads to a value. A number that is too large for serde_json is left out.
    if let Ok(record) = serde_json::from_str::<Value>(text(case, "record")) {
        for violation in violations {
            let steps = violation["path"].as_array().expect("a list");
            let end =
                steps
                    .iter()
                    .try_fold(&record, |here, step| match (step.as_str(), step.as_u64()) {
                        (Some(key), _) => here.get(key),
                        (_, Some(at)) => here.get(usize::try_from(at).ok()?),
                        _ => None,
                    });
            is(end.is_some(), "a path leads to nothing")?;
        }
    }
    Ok("breaks")
}

#[test]
fn the_copy_is_equal() {
    let copy = fs::read(here("tests/schema/cases.json")).expect("the copy is there");
    let original = here("../../docs/superpowers/specs/2026-12-26-bigjson-schema-cases.json");
    let original = fs::read(original).expect("the original is there");
    assert!(
        copy == original,
        "copy the file from docs/superpowers/specs/ again"
    );
}

/// The numbers stand here and in the table of the reference, section 14: whoever adds a
/// case changes both.
#[test]
fn the_cases_have_their_form() {
    let mut seen = HashSet::new();
    let mut counts = BTreeMap::new();
    let mut left_out = BTreeMap::new();
    for (at, case) in cases().iter().enumerate() {
        let what = form(case).unwrap_or_else(|wrong| panic!("case {at}: {wrong}"));
        *counts.entry(what.to_owned()).or_insert(0) += 1;
        if case.contains_key("demo") {
            *left_out.entry(text(case, "group").to_owned()).or_insert(0) += 1;
        }
        let asked = json!([case.get("schema"), case.get("record"), case.get("records")]);
        assert!(seen.insert(asked.to_string()), "case {at} is there twice");
    }
    let named = |all: &[(&str, i32)]| -> BTreeMap<String, i32> {
        all.iter()
            .map(|&(name, count)| (name.to_owned(), count))
            .collect()
    };
    let expected = [
        ("fits", 341),
        ("breaks", 376),
        ("broken", 7),
        ("untested", 4),
        ("refused", 143),
        ("inferred", 40),
    ];
    assert_eq!(counts, named(&expected));
    assert_eq!(counts.values().sum::<i32>(), 911);
    // The groups that section 13 of the reference names.
    let expected = [("not JSON", 10), ("regular expressions", 1)];
    assert_eq!(left_out, named(&expected), "what the demo leaves out");
}

/// Whether this keyword stands anywhere in the schema, as the name of a member.
fn uses(schema: &Value, keyword: &str) -> bool {
    match schema {
        Value::Object(members) => members
            .iter()
            .any(|(name, value)| name == keyword || uses(value, keyword)),
        Value::Array(items) => items.iter().any(|item| uses(item, keyword)),
        _ => false,
    }
}

#[test]
fn every_keyword_has_cases() {
    let cases = cases();
    // One that serde_json cannot read has a number that is too large, and is left out.
    let read: Vec<(Value, &Case)> = cases
        .iter()
        .filter(|case| case.contains_key("says"))
        .filter_map(|case| Some((serde_json::from_str(text(case, "schema")).ok()?, case)))
        .collect();
    for keyword in KEYWORDS {
        let ending = format!(" · {keyword}");
        let is_there = |says: &str| {
            read.iter().any(|(schema, case)| {
                let is_of_it = says == "fits"
                    || WITHOUT_A_KIND.contains(&keyword)
                    || case
                        .get("kinds")
                        .and_then(Value::as_array)
                        .is_some_and(|kinds| {
                            let mut kinds = kinds.iter().filter_map(Value::as_str);
                            kinds.any(|kind| kind.ends_with(&ending))
                        });
                text(case, "group") == keyword
                    && text(case, "says") == says
                    && uses(schema, keyword)
                    && is_of_it
            })
        };
        assert!(is_there("fits"), "no case fits {keyword}");
        assert!(is_there("breaks"), "no case breaks {keyword}");
    }
    for format in FORMATS {
        let group = format!("format {format}");
        let of_it = cases.iter().filter(|case| text(case, "group") == group);
        let of_it: Vec<&str> = of_it.map(|case| text(case, "says")).collect();
        assert!(of_it.len() >= 10, "{format} has {} texts", of_it.len());
        assert!(of_it.contains(&"fits"), "no text has the format {format}");
        assert!(of_it.contains(&"breaks"), "each text has {format}");
    }
}
