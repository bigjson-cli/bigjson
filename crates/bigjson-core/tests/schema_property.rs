//! Random schemas and records against another program, the crate `jsonschema` (called the
//! oracle), and against what a check must keep whatever a schema says.
//!
//! A run has 2,000 schemas; `PROPTEST_CASES` says another number. Where the oracle differs by
//! intention, the generator makes no such schema, and the Schema reference has a case for it:
//! see "Where the oracle differs" there, sections 5, 7 and 14.

use std::collections::BTreeSet;
use std::thread;

use bigjson_core::cancel::Cancel;
use bigjson_core::path::PathStep;
use bigjson_core::schema::{Checked, Schema, SchemaError, Violation};
use jsonschema::{Draft, PatternOptions, Validator};
use proptest::prelude::*;
use proptest::test_runner::{Config, TestCaseError, TestRunner};
use serde_json::{Map, Value, json};

// ------------------------------------------------------------------ choices

/// What a random schema is made from: numbers that are used up one after another. Behind their
/// end all choices are the first one, so a shorter list makes a smaller schema.
struct Choices<'a> {
    numbers: std::slice::Iter<'a, u32>,
}

impl<'a> Choices<'a> {
    fn new(numbers: &'a [u32]) -> Self {
        Self {
            numbers: numbers.iter(),
        }
    }

    /// A number below `end`.
    fn below(&mut self, end: usize) -> usize {
        self.numbers.next().map_or(0, |&number| number as usize) % end
    }

    fn one_in(&mut self, count: usize) -> bool {
        self.below(count) == count - 1
    }

    fn of<T: Clone>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())].clone()
    }
}

// ------------------------------------------------------------------ values

const NAMES: [&str; 4] = ["a", "b", "ab", "x~/"];

/// The formats in which both have the same rules (Schema reference, section 5).
const FORMATS: [&str; 5] = ["date", "ipv4", "ipv6", "json-pointer", "uuid"];

const TEXTS: [&str; 17] = [
    "",
    "a",
    "ab",
    "é😀",
    "aab",
    "2026-02-30",
    "2028-02-29",
    "127.0.0.1",
    "01.2.3.4",
    "::1",
    "1::2::3",
    "::ffff:192.0.2.1",
    "/a~1b",
    "/~2",
    "123e4567-e89b-12d3-a456-426614174000",
    "123E4567-E89B-02D3-0456-42661417400",
    "aa",
];

fn number(choices: &mut Choices<'_>) -> Value {
    if choices.one_in(2) {
        let quarters = i32::try_from(choices.below(24)).unwrap() - 4;
        json!(f64::from(quarters) / 4.0)
    } else {
        json!(i64::try_from(choices.below(6)).unwrap() - 2)
    }
}

/// Any value, at most so deep.
fn value(choices: &mut Choices<'_>, depth: usize) -> Value {
    match choices.below(if depth == 0 { 6 } else { 10 }) {
        0 => Value::Null,
        1 => json!(choices.one_in(2)),
        2 | 3 => number(choices),
        4 | 5 => json!(choices.of(&TEXTS)),
        6 | 7 => {
            let count = choices.below(4);
            (0..count).map(|_| value(choices, depth - 1)).collect()
        }
        _ => {
            let count = choices.below(4);
            let member = |_| (choices.of(&NAMES).to_owned(), value(choices, depth - 1));
            Value::Object((0..count).map(member).collect())
        }
    }
}

/// A value that was made to fit a schema, or nearly. `root` is the whole one.
fn near(choices: &mut Choices<'_>, root: &Value, schema: &Value, depth: usize) -> Value {
    let Some(words) = schema.as_object().filter(|_| !choices.one_in(6)) else {
        return value(choices, depth);
    };
    if let Some(only) = words.get("const").filter(|_| choices.one_in(2)) {
        return only.clone();
    }
    let some = words.get("enum").and_then(Value::as_array);
    if let Some(some) = some.filter(|some| !some.is_empty()) {
        return choices.of(some);
    }
    // One of the schemas that look at the same value.
    let mut joined: Vec<&Value> = Vec::new();
    if let Some(reference) = words.get("$ref").and_then(Value::as_str) {
        joined.extend(target(root, reference));
    }
    for list in ["allOf", "anyOf", "oneOf"] {
        joined.extend(
            words
                .get(list)
                .and_then(Value::as_array)
                .into_iter()
                .flatten(),
        );
    }
    joined.extend(
        ["if", "then", "else"]
            .iter()
            .filter_map(|word| words.get(*word)),
    );
    let schemas = words.get("dependentSchemas").and_then(Value::as_object);
    joined.extend(schemas.into_iter().flat_map(Map::values));
    if depth > 0 && !joined.is_empty() && choices.one_in(2) {
        let schema = choices.of(&joined);
        return near(choices, root, schema, depth - 1);
    }
    let below = |choices: &mut Choices<'_>, words: &[&str]| {
        let schemas: Vec<&Value> = words.iter().filter_map(|word| schema.get(*word)).collect();
        if schemas.is_empty() || depth == 0 {
            value(choices, depth.saturating_sub(1))
        } else {
            let schema = choices.of(&schemas);
            near(choices, root, schema, depth - 1)
        }
    };
    match kind_for(choices, words) {
        "array" => {
            let least = words.get("minItems").and_then(Value::as_u64).unwrap_or(0);
            let count = usize::try_from(least).unwrap() + choices.below(3);
            let first = words.get("prefixItems").and_then(Value::as_array);
            let item = |at: usize| match first.and_then(|first| first.get(at)) {
                Some(schema) if depth > 0 => near(choices, root, schema, depth - 1),
                _ => below(choices, &["items", "contains", "unevaluatedItems"]),
            };
            (0..count).map(item).collect()
        }
        "object" => {
            let mut names: BTreeSet<String> = BTreeSet::new();
            let required = words.get("required").and_then(Value::as_array);
            let required = required.into_iter().flatten().filter_map(Value::as_str);
            names.extend(required.map(str::to_owned));
            for _ in 0..choices.below(4) {
                names.insert(choices.of(&NAMES).to_owned());
            }
            let properties = words.get("properties").and_then(Value::as_object);
            let member = |name: String| {
                let known = properties.and_then(|known| known.get(&name));
                let value = match known {
                    Some(schema) if depth > 0 => near(choices, root, schema, depth - 1),
                    _ => below(choices, &["additionalProperties", "unevaluatedProperties"]),
                };
                (name, value)
            };
            Value::Object(names.into_iter().map(member).collect())
        }
        "string" => json!(choices.of(&TEXTS)),
        "boolean" => json!(choices.one_in(2)),
        "null" => Value::Null,
        _ => number(choices),
    }
}

/// A type that the words of a schema ask about.
fn kind_for(choices: &mut Choices<'_>, words: &Map<String, Value>) -> &'static str {
    const KINDS: [&str; 7] = [
        "number", "integer", "string", "array", "object", "boolean", "null",
    ];
    let named = match words.get("type") {
        Some(Value::String(name)) => Some(name.as_str()),
        Some(Value::Array(names)) => choices.of(names).as_str().map(|name| {
            let place = KINDS.iter().position(|kind| *kind == name);
            KINDS[place.expect("a type")]
        }),
        _ => None,
    };
    if let Some(kind) = named.and_then(|name| KINDS.into_iter().find(|kind| *kind == name)) {
        return kind;
    }
    let mut asked = Vec::new();
    for word in words.keys() {
        asked.extend(match word.as_str() {
            "minLength" | "maxLength" | "pattern" | "format" => Some("string"),
            "minimum" | "maximum" | "exclusiveMinimum" | "exclusiveMaximum" | "multipleOf" => {
                Some("number")
            }
            "items" | "prefixItems" | "contains" | "minItems" | "maxItems" | "uniqueItems"
            | "unevaluatedItems" => Some("array"),
            "properties"
            | "patternProperties"
            | "additionalProperties"
            | "propertyNames"
            | "required"
            | "dependentRequired"
            | "dependentSchemas"
            | "minProperties"
            | "maxProperties"
            | "unevaluatedProperties" => Some("object"),
            _ => None,
        });
    }
    if asked.is_empty() {
        choices.of(&KINDS)
    } else {
        choices.of(&asked)
    }
}

// ------------------------------------------------------------------ schemas

/// Where a `$ref` can lead. Each of these is there in all three resources, so it can be drawn
/// anywhere.
const REFERENCES: [&str; 9] = [
    "#/$defs/a",
    "#/$defs/b",
    "#n",
    "#d",
    "i",
    "https://example.com/r/j",
    "root#/$defs/a",
    "j#n",
    "#/$defs/x~0~1",
];

/// The same for `$dynamicRef`: the name is a `$dynamicAnchor` in each resource. The last two
/// work like `$ref`.
const DYNAMIC: [&str; 5] = ["#d", "i#d", "j#d", "#n", "#/$defs/b"];

fn schemas(choices: &mut Choices<'_>, depth: usize) -> Value {
    let count = 1 + choices.below(3);
    (0..count).map(|_| schema(choices, depth)).collect()
}

fn named(choices: &mut Choices<'_>, depth: usize) -> Value {
    let count = choices.below(4);
    let member = |_| (choices.of(&NAMES).to_owned(), schema(choices, depth));
    Value::Object((0..count).map(member).collect())
}

fn some_names(choices: &mut Choices<'_>) -> Value {
    let names = NAMES.iter().filter(|_| choices.one_in(3));
    names.map(|name| json!(name)).collect()
}

/// One in twelve is `true` or `false`.
fn schema(choices: &mut Choices<'_>, depth: usize) -> Value {
    if choices.one_in(12) {
        return json!(!choices.one_in(3));
    }
    let count = 1 + choices.below(4);
    let mut words = Map::new();
    for _ in 0..count {
        add_keyword(choices, depth, &mut words);
    }
    Value::Object(words)
}

/// Adds a keyword, each with the same chance; one that needs a second one brings it.
fn add_keyword(choices: &mut Choices<'_>, depth: usize, words: &mut Map<String, Value>) {
    const TYPES: [&str; 7] = [
        "string", "number", "integer", "boolean", "null", "array", "object",
    ];
    const PLAIN: [&str; 19] = [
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
        "minProperties",
        "maxProperties",
        "required",
        "dependentRequired",
    ];
    const DEEP: [&str; 19] = [
        "properties",
        "patternProperties",
        "additionalProperties",
        "propertyNames",
        "dependentSchemas",
        "items",
        "prefixItems",
        "contains",
        "minContains",
        "maxContains",
        "allOf",
        "anyOf",
        "oneOf",
        "not",
        "if",
        "unevaluatedItems",
        "unevaluatedProperties",
        "$ref",
        "$dynamicRef",
    ];
    let all = PLAIN.len() + if depth == 0 { 0 } else { DEEP.len() };
    let drawn = choices.below(all);
    let word = *PLAIN.iter().chain(&DEEP).nth(drawn).expect("a keyword");
    let inside = depth.saturating_sub(1);
    let made = match word {
        "type" if choices.one_in(2) => {
            let first = choices.below(TYPES.len());
            let second = (first + 1 + choices.below(TYPES.len() - 1)) % TYPES.len();
            json!([TYPES[first], TYPES[second]])
        }
        "type" => json!(choices.of(&TYPES)),
        "enum" => {
            let count = 1 + choices.below(3);
            (0..count).map(|_| value(choices, 2)).collect()
        }
        "const" => value(choices, 2),
        "format" => json!(choices.of(&FORMATS)),
        "pattern" => json!(choices.of(&["^a", "b$", "^$", "a{2}"])),
        "minimum" | "maximum" | "exclusiveMinimum" | "exclusiveMaximum" => number(choices),
        "multipleOf" => json!(choices.of(&[1.0, 0.5, 0.25, 2.0, 0.1])),
        "uniqueItems" => json!(!choices.one_in(4)),
        "required" => some_names(choices),
        "dependentRequired" => {
            let count = 1 + choices.below(2);
            let member = |_| (choices.of(&NAMES).to_owned(), some_names(choices));
            Value::Object((0..count).map(member).collect())
        }
        "properties" | "dependentSchemas" => named(choices, inside),
        "patternProperties" => json!({
            "^a": schema(choices, inside), "b": schema(choices, inside)
        }),
        "prefixItems" | "allOf" | "anyOf" | "oneOf" => schemas(choices, inside),
        "minContains" | "maxContains" => {
            words.insert("contains".to_owned(), schema(choices, inside));
            json!(choices.below(3))
        }
        "if" => {
            for next in ["then", "else"] {
                if !choices.one_in(3) {
                    words.insert(next.to_owned(), schema(choices, inside));
                }
            }
            schema(choices, inside)
        }
        "$ref" => json!(choices.of(&REFERENCES)),
        "$dynamicRef" => json!(choices.of(&DYNAMIC)),
        "minLength" | "maxLength" | "minItems" | "maxItems" | "minProperties" | "maxProperties" => {
            json!(choices.below(4))
        }
        _ => schema(choices, inside),
    };
    words.insert(word.to_owned(), made);
}

/// Three resources, one inside the whole and one inside that. Each has the same names, which
/// mean another schema in each.
fn whole_schema(choices: &mut Choices<'_>) -> Value {
    let object = |schema: Value| match schema {
        Value::Object(words) => words,
        // `false` as an object that can have a name.
        Value::Bool(false) => Map::from_iter([("not".to_owned(), json!({}))]),
        _ => Map::new(),
    };
    let resource = |choices: &mut Choices<'_>, id: &str, depth: usize| {
        let mut words = object(schema(choices, depth));
        words.insert("$id".to_owned(), json!(id));
        let mut with_anchor = object(schema(choices, 1));
        with_anchor.insert("$anchor".to_owned(), json!("n"));
        let mut definitions = Map::new();
        definitions.insert("a".to_owned(), schema(choices, 1));
        definitions.insert("b".to_owned(), Value::Object(with_anchor));
        definitions.insert("x~/".to_owned(), schema(choices, 1));
        // The dynamic anchor is that of the resource itself, or of a schema in it.
        if choices.one_in(3) {
            words.insert("$dynamicAnchor".to_owned(), json!("d"));
        } else {
            let mut dynamic = object(schema(choices, 1));
            dynamic.insert("$dynamicAnchor".to_owned(), json!("d"));
            definitions.insert("d".to_owned(), Value::Object(dynamic));
        }
        (words, definitions)
    };
    let (mut root, mut in_root) = resource(choices, "https://example.com/r/root", 3);
    let (mut i, mut in_i) = resource(choices, "i", 2);
    let (mut j, in_j) = resource(choices, "j", 2);
    j.insert("$defs".to_owned(), Value::Object(in_j));
    in_i.insert("j".to_owned(), Value::Object(j));
    i.insert("$defs".to_owned(), Value::Object(in_i));
    in_root.insert("i".to_owned(), Value::Object(i));
    root.insert("$defs".to_owned(), Value::Object(in_root));
    Value::Object(root)
}

// ------------------------------------------------------------------ references

/// The three resources, by their names.
fn resources(root: &Value) -> [(&'static str, &Value); 3] {
    let i = &root["$defs"]["i"];
    [("root", root), ("i", i), ("j", &i["$defs"]["j"])]
}

/// Where a reference of [`REFERENCES`] or [`DYNAMIC`] leads by itself, from the resource with
/// the name `from`. A plain second reading of section 3 of the reference for these alone.
fn target_from<'r>(root: &'r Value, from: &str, reference: &str) -> (&'static str, &'r Value) {
    let (address, fragment) = reference.split_once('#').unwrap_or((reference, ""));
    let name = match address.rsplit('/').next().unwrap_or_default() {
        "" => from,
        name => name,
    };
    let all = resources(root);
    let (name, resource) = *all.iter().find(|(id, _)| *id == name).expect("a resource");
    let definitions = &resource["$defs"];
    let found = match fragment {
        "" => resource,
        "n" => &definitions["b"],
        "d" if resource.get("$dynamicAnchor").is_some() => resource,
        "d" => &definitions["d"],
        pointer => root_pointer(resource, pointer),
    };
    (name, found)
}

fn root_pointer<'r>(resource: &'r Value, pointer: &str) -> &'r Value {
    resource.pointer(pointer).expect("it is there")
}

fn target<'r>(root: &'r Value, reference: &str) -> Option<&'r Value> {
    Some(target_from(root, "root", reference).1)
}

/// The schemas directly in one that look at the same value, and where they stand.
fn same_value<'r>(
    root: &'r Value,
    at: (&'static str, &'r Value),
) -> Vec<(&'static str, &'r Value)> {
    let (from, schema) = at;
    let mut next = Vec::new();
    for word in ["$ref", "$dynamicRef"] {
        if let Some(reference) = schema.get(word).and_then(Value::as_str) {
            next.push(target_from(root, from, reference));
        }
    }
    let mut inside: Vec<&Value> = Vec::new();
    for word in ["allOf", "anyOf", "oneOf"] {
        inside.extend(
            schema
                .get(word)
                .and_then(Value::as_array)
                .into_iter()
                .flatten(),
        );
    }
    inside.extend(schema.get("not"));
    if let Some(test) = schema.get("if") {
        inside.push(test);
        inside.extend(schema.get("then"));
        inside.extend(schema.get("else"));
    }
    let schemas = schema.get("dependentSchemas").and_then(Value::as_object);
    inside.extend(schemas.into_iter().flat_map(Map::values));
    next.extend(inside.into_iter().map(|schema| (from, schema)));
    next
}

/// All schemas of a whole one, each with the resource that it stands in.
fn all_schemas(root: &Value) -> Vec<(&'static str, &Value)> {
    const LISTS: [&str; 4] = ["prefixItems", "allOf", "anyOf", "oneOf"];
    const NAMED: [&str; 4] = [
        "properties",
        "patternProperties",
        "dependentSchemas",
        "$defs",
    ];
    const SINGLE: [&str; 10] = [
        "items",
        "contains",
        "additionalProperties",
        "propertyNames",
        "not",
        "if",
        "then",
        "else",
        "unevaluatedItems",
        "unevaluatedProperties",
    ];
    let mut all = vec![("root", root)];
    let mut at = 0;
    while let Some(&(from, schema)) = all.get(at) {
        at += 1;
        let mut inside: Vec<&Value> = SINGLE.iter().filter_map(|word| schema.get(*word)).collect();
        for word in LISTS {
            inside.extend(
                schema
                    .get(word)
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten(),
            );
        }
        for word in NAMED {
            let named = schema.get(word).and_then(Value::as_object);
            inside.extend(named.into_iter().flat_map(Map::values));
        }
        all.extend(inside.into_iter().map(|schema| {
            let from = match schema.get("$id").and_then(Value::as_str) {
                Some("i") => "i",
                Some("j") => "j",
                _ => from,
            };
            (from, schema)
        }));
    }
    all
}

/// Whether a schema comes back to itself and looks at the same value again (section 3.6).
fn leads_back(root: &Value) -> bool {
    fn goes(
        root: &Value,
        at: (&'static str, &Value),
        way: &mut Vec<*const Value>,
        done: &mut BTreeSet<*const Value>,
    ) -> bool {
        let place = std::ptr::from_ref(at.1);
        if way.contains(&place) {
            return true;
        }
        if !done.insert(place) {
            return false;
        }
        way.push(place);
        let next = same_value(root, at);
        let is_back = next.into_iter().any(|next| goes(root, next, way, done));
        way.pop();
        is_back
    }
    let mut done = BTreeSet::new();
    let all = all_schemas(root);
    all.into_iter()
        .any(|at| goes(root, at, &mut Vec::new(), &mut done))
}

// ------------------------------------------------------------------ the oracle

fn oracle(schema: &Value) -> Result<Validator, String> {
    let options = jsonschema::options()
        .with_draft(Draft::Draft202012)
        .offline()
        .should_validate_formats(true)
        .with_pattern_options(PatternOptions::regex());
    options.build(schema).map_err(|error| error.to_string())
}

fn number_of_cases() -> u32 {
    let asked = std::env::var("PROPTEST_CASES").ok();
    asked.map_or(2_000, |number| number.parse().expect("a number"))
}

/// Runs a test on random numbers, on a thread with room for the recursion of the oracle.
fn on_random(test: fn(&[u32]) -> Result<(), TestCaseError>) {
    let run = move || {
        let config = Config {
            cases: number_of_cases(),
            failure_persistence: None,
            ..Config::default()
        };
        let mut runner = TestRunner::new(config);
        let numbers = prop::collection::vec(any::<u32>(), 0..700);
        if let Err(error) = runner.run(&numbers, |numbers| test(&numbers)) {
            panic!("{error}");
        }
    };
    let thread = thread::Builder::new().stack_size(64 << 20);
    let done = thread.spawn(run).expect("a thread").join();
    if let Err(panic) = done {
        std::panic::resume_unwind(panic);
    }
}

/// A schema with six records: three of them made to fit it nearly.
fn drawn(numbers: &[u32]) -> (Value, Vec<Value>) {
    let mut choices = Choices::new(numbers);
    // The records first: their numbers are at another place in each list.
    let any: Vec<Value> = (0..3).map(|_| value(&mut choices, 3)).collect();
    let schema = whole_schema(&mut choices);
    // Behind the end of the list they would all be the same.
    let mut again = Choices::new(numbers);
    let near = (0..3).map(|_| near(&mut again, &schema, &schema, 5));
    let records = near.chain(any).collect();
    (schema, records)
}

fn explain(schema: &Schema, record: &str, most: usize) -> Checked {
    let steps = &mut u64::MAX.clone();
    let checked = schema.explain(record.as_bytes(), most, steps, &Cancel::new());
    checked.expect("nobody stops it")
}

// ------------------------------------------------------------------ a plain reader

/// What the oracle cannot read or counts in another way. The generator puts a mark in its
/// place, and the text gets this.
const NUMBERS: [(i64, &str); 7] = [
    (900_001, "1e400"),
    (900_002, "9007199254740993"),
    (900_003, "9007199254740992"),
    (900_004, "9007199254740992.0"),
    (900_005, "1e-300"),
    (900_006, "0.01"),
    (900_007, "123456789012345678901234567890.5"),
];
const HALVES: [(&str, &str); 3] = [
    ("HALF ONE", "\\ud83d"),
    ("HALF TWO", "\\ude00"),
    ("HALF THREE", "\\ufffd"),
];

/// The text of a value with marks.
fn unmarked(value: &Value) -> String {
    with_meant(value.to_string())
}

fn with_meant(mut text: String) -> String {
    for (mark, meant) in NUMBERS {
        text = text.replace(&mark.to_string(), meant);
    }
    for (mark, meant) in HALVES {
        text = text.replace(mark, meant);
    }
    text
}

/// A number as it is written.
fn written(value: &Value) -> Option<String> {
    let number = value.as_number()?.to_string();
    let mark = NUMBERS.iter().find(|(mark, _)| mark.to_string() == number);
    Some(mark.map_or(number, |(_, meant)| (*meant).to_owned()))
}

/// What a text says: half a pair is U+FFFD.
fn said(text: &str) -> String {
    let marks = HALVES.iter();
    marks.fold(text.to_owned(), |text, (mark, _)| {
        text.replace(mark, "\u{fffd}")
    })
}

/// Section 6 of the reference on the digits: the digits without zeros at both ends, and the
/// power of ten.
fn digits(number: &str) -> (String, i32) {
    let number = number.trim_start_matches('-');
    let (number, power) = number.split_once('e').unwrap_or((number, "0"));
    let (before, after) = number.split_once('.').unwrap_or((number, ""));
    let all = format!("{before}{after}");
    let short = all.trim_end_matches('0');
    let power: i32 = power.parse().unwrap();
    let power = power + i32::try_from(all.len() - short.len()).unwrap()
        - i32::try_from(after.len()).unwrap();
    (short.trim_start_matches('0').to_owned(), power)
}

fn is_whole(number: &str) -> bool {
    let (digits, power) = digits(number);
    digits.is_empty() || power >= 0
}

fn is_multiple(value: &str, step: &str) -> bool {
    let ((a, p), (b, q)) = (digits(value), digits(step));
    if a.is_empty() {
        return true;
    }
    if a.len() > 30 || b.len() > 30 {
        let times = value.parse::<f64>().unwrap() / step.parse::<f64>().unwrap();
        return times.is_infinite() || times.fract() == 0.0;
    }
    // A division as it is done on paper, one digit after another.
    let zeros = usize::try_from(p - q);
    let step: u128 = b.parse().unwrap();
    zeros.is_ok_and(|zeros| {
        let all = a.bytes().chain(std::iter::repeat_n(b'0', zeros));
        all.fold(0, |rest, digit| {
            (rest * 10 + u128::from(digit - b'0')) % step
        }) == 0
    })
}

fn order(a: &str, b: &str) -> std::cmp::Ordering {
    let exact = |number: &str| {
        let (digits, power) = digits(number);
        let sign = if number.starts_with('-') { "-" } else { "" };
        let zeros = "0".repeat(usize::try_from(power).ok().filter(|&zeros| zeros < 25)?);
        let whole: i128 = format!("{sign}0{digits}{zeros}").parse().ok()?;
        (i128::from(i64::MIN)..=i128::from(u64::MAX))
            .contains(&whole)
            .then_some(whole)
    };
    match (exact(a), exact(b)) {
        (Some(a), Some(b)) => a.cmp(&b),
        _ => a
            .parse::<f64>()
            .unwrap()
            .partial_cmp(&b.parse().unwrap())
            .unwrap(),
    }
}

fn is_same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(_), Value::Number(_)) => {
            order(&written(a).unwrap(), &written(b).unwrap()).is_eq()
        }
        (Value::String(a), Value::String(b)) => said(a) == said(b),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| is_same(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(name, a)| b.get(name).is_some_and(|b| is_same(a, b)))
        }
        _ => a == b,
    }
}

/// A check as the reference says it, word by word, without a thought for time.
struct Plain<'r> {
    root: &'r Value,
    /// The resources on the way.
    way: Vec<&'static str>,
    /// How many schemas may still be asked: one can double the work at each level.
    left: usize,
}

/// The items or names that were looked at.
type Seen = BTreeSet<String>;

impl<'r> Plain<'r> {
    /// Whether the value fits, and what was looked at if so. `None` when it does not end.
    fn fits(&mut self, at: (&'static str, &'r Value), value: &Value) -> Option<(bool, Seen)> {
        if self.way.len() > 60 {
            return None;
        }
        self.left = self.left.checked_sub(1)?;
        self.way.push(at.0);
        let said = self.asked(at, value);
        self.way.pop();
        said
    }

    fn asked(&mut self, at: (&'static str, &'r Value), value: &Value) -> Option<(bool, Seen)> {
        let (from, schema) = at;
        let Some(words) = schema.as_object() else {
            return Some((schema == &json!(true), Seen::new()));
        };
        let word = |name: &str| words.get(name);
        let count = |name: &str| word(name).and_then(Value::as_u64);
        let list = |name: &str| word(name).and_then(Value::as_array).into_iter().flatten();
        let object = |name: &str| word(name).and_then(Value::as_object).into_iter().flatten();
        let (mut fits, mut seen) = (true, Seen::new());

        if let Some(types) = word("type") {
            let has = |name: &str| match types {
                Value::Array(all) => all.iter().any(|one| one == name),
                one => one == name,
            };
            fits &= match value {
                Value::Null => has("null"),
                Value::Bool(_) => has("boolean"),
                Value::Number(_) => {
                    has("number") || has("integer") && is_whole(&written(value).unwrap())
                }
                Value::String(_) => has("string"),
                Value::Array(_) => has("array"),
                Value::Object(_) => has("object"),
            };
        }
        if word("enum").is_some() {
            fits &= list("enum").any(|one| is_same(one, value));
        }
        fits &= word("const").is_none_or(|one| is_same(one, value));

        if let Some(number) = written(value) {
            let compared =
                |name: &str| word(name).map(|limit| order(&number, &written(limit).unwrap()));
            fits &= compared("minimum").is_none_or(|order| order.is_ge());
            fits &= compared("exclusiveMinimum").is_none_or(|order| order.is_gt());
            fits &= compared("maximum").is_none_or(|order| order.is_le());
            fits &= compared("exclusiveMaximum").is_none_or(|order| order.is_lt());
            let step = word("multipleOf").map(|step| written(step).unwrap());
            fits &= step.is_none_or(|step| is_multiple(&number, &step));
        }
        if let Value::String(text) = value {
            let text = said(text);
            let length = text.chars().count() as u64;
            fits &= count("minLength").is_none_or(|least| length >= least);
            fits &= count("maxLength").is_none_or(|most| length <= most);
            fits &= word("pattern").is_none_or(|pattern| finds(pattern.as_str().unwrap(), &text));
        }
        if let Value::Array(items) = value {
            let length = items.len() as u64;
            fits &= count("minItems").is_none_or(|least| length >= least);
            fits &= count("maxItems").is_none_or(|most| length <= most);
            if word("uniqueItems") == Some(&json!(true)) {
                let twice = |at: usize| items[..at].iter().any(|one| is_same(one, &items[at]));
                fits &= !(0..items.len()).any(twice);
            }
            let first: Vec<&'r Value> = list("prefixItems").collect();
            for (place, item) in items.iter().enumerate() {
                if let Some(schema) = first.get(place).copied().or(word("items")) {
                    seen.insert(place.to_string());
                    fits &= self.fits((from, schema), item)?.0;
                }
            }
            if let Some(schema) = word("contains") {
                let mut found = 0;
                for (place, item) in items.iter().enumerate() {
                    if self.fits((from, schema), item)?.0 {
                        found += 1;
                        seen.insert(place.to_string());
                    }
                }
                fits &= found >= count("minContains").unwrap_or(1);
                fits &= count("maxContains").is_none_or(|most| found <= most);
            }
        }
        if let Value::Object(members) = value {
            let length = members.len() as u64;
            let has = |name: &Value| members.contains_key(name.as_str().unwrap());
            fits &= count("minProperties").is_none_or(|least| length >= least);
            fits &= count("maxProperties").is_none_or(|most| length <= most);
            fits &= list("required").all(has);
            for (name, others) in object("dependentRequired") {
                let others = others.as_array().unwrap();
                fits &= !members.contains_key(name) || others.iter().all(has);
            }
            for (name, member) in members {
                let mut asked: Vec<&'r Value> = Vec::new();
                asked.extend(
                    object("properties")
                        .find(|(known, _)| *known == name)
                        .map(|one| one.1),
                );
                let patterns =
                    object("patternProperties").filter(|(source, _)| finds(source, name));
                asked.extend(patterns.map(|one| one.1));
                if asked.is_empty() {
                    asked.extend(word("additionalProperties"));
                }
                for schema in asked {
                    seen.insert(name.clone());
                    fits &= self.fits((from, schema), member)?.0;
                }
                if let Some(schema) = word("propertyNames") {
                    fits &= self.fits((from, schema), &json!(name))?.0;
                }
            }
        }

        // Those that look at the same value.
        let mut all: Vec<(&'static str, &'r Value)> = Vec::new();
        if let Value::Object(members) = value {
            let schemas =
                object("dependentSchemas").filter(|(name, _)| members.contains_key(*name));
            all.extend(schemas.map(|(_, schema)| (from, schema)));
        }
        if let Some(reference) = word("$ref") {
            all.push(target_from(self.root, from, reference.as_str().unwrap()));
        }
        if let Some(reference) = word("$dynamicRef").and_then(Value::as_str) {
            // Each resource has the anchor `d`, so the first one on the way is meant.
            let is_dynamic = reference.ends_with("#d");
            all.push(if is_dynamic {
                target_from(self.root, self.way[0], "#d")
            } else {
                target_from(self.root, from, reference)
            });
        }
        all.extend(list("allOf").map(|schema| (from, schema)));
        if let Some(schema) = word("if") {
            let (is_so, looked) = self.fits((from, schema), value)?;
            seen.extend(if is_so { looked } else { Seen::new() });
            let next = word(if is_so { "then" } else { "else" });
            all.extend(next.map(|schema| (from, schema)));
        }
        for schema in all {
            let (is_one, looked) = self.fits(schema, value)?;
            fits &= is_one;
            seen.extend(if is_one { looked } else { Seen::new() });
        }
        for name in ["anyOf", "oneOf"] {
            if word(name).is_none() {
                continue;
            }
            let mut found = 0;
            for schema in list(name) {
                let (is_one, looked) = self.fits((from, schema), value)?;
                if is_one {
                    found += 1;
                    seen.extend(looked);
                }
            }
            fits &= found == 1 || name == "anyOf" && found > 1;
        }
        if let Some(schema) = word("not") {
            fits &= !self.fits((from, schema), value)?.0;
        }

        // What nothing has looked at.
        let rest: Vec<(String, &Value)> = match value {
            Value::Array(items) => {
                let items = items.iter().enumerate();
                items
                    .map(|(place, item)| (place.to_string(), item))
                    .collect()
            }
            Value::Object(members) => members
                .iter()
                .map(|(name, value)| (name.clone(), value))
                .collect(),
            _ => Vec::new(),
        };
        let name = if value.is_array() {
            "unevaluatedItems"
        } else {
            "unevaluatedProperties"
        };
        if let Some(schema) = word(name) {
            for (place, inside) in rest {
                if seen.insert(place) {
                    fits &= self.fits((from, schema), inside)?.0;
                }
            }
        }
        Some((fits, seen))
    }
}

/// The four expressions of the generator, and its two names of `patternProperties`.
fn finds(source: &str, text: &str) -> bool {
    match source {
        "^a" => text.starts_with('a'),
        "b$" => text.ends_with('b'),
        "^$" => text.is_empty(),
        "a{2}" => text.contains("aa"),
        "b" => text.contains('b'),
        other => panic!("{other}"),
    }
}

/// Puts marks in the place of some numbers, and of some texts where they are data. Takes out
/// what the plain reader does not know: formats.
fn mark(choices: &mut Choices<'_>, value: &mut Value, is_data: bool) {
    const WITH_NUMBER: [&str; 6] = [
        "const",
        "minimum",
        "maximum",
        "exclusiveMinimum",
        "exclusiveMaximum",
        "multipleOf",
    ];
    match value {
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| mark(choices, item, is_data)),
        Value::Object(members) => {
            members.remove("format");
            for (name, value) in members.iter_mut() {
                let name = name.as_str();
                let is_inside = value.is_array() || value.is_object();
                if is_data || is_inside || WITH_NUMBER.contains(&name) {
                    mark(choices, value, is_data || name == "enum" || name == "const");
                }
            }
        }
        Value::Number(_) if choices.one_in(2) => *value = json!(choices.of(&NUMBERS).0),
        Value::String(_) if is_data && choices.one_in(3) => *value = json!(choices.of(&HALVES).0),
        _ => {}
    }
}

// ------------------------------------------------------------------ the tests

#[test]
fn random_schemas_agree_with_the_oracle() {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    static READ: AtomicUsize = AtomicUsize::new(0);
    static CIRCLES: AtomicUsize = AtomicUsize::new(0);
    static FITS: AtomicUsize = AtomicUsize::new(0);
    static BREAKS: AtomicUsize = AtomicUsize::new(0);
    static UNTESTED: AtomicUsize = AtomicUsize::new(0);
    on_random(|numbers| {
        let (schema, records) = drawn(numbers);
        let read = Schema::read(&schema.to_string());
        if leads_back(&schema) {
            let refused = read.err().map(|error| error.to_string());
            let is_right = refused.is_some_and(|said| said.ends_with(" leads back to itself"));
            prop_assert!(is_right, "{schema}");
            CIRCLES.fetch_add(1, Relaxed);
            return Ok(());
        }
        let read = match read {
            Ok(read) => read,
            Err(error) => return Err(TestCaseError::fail(format!("{error}\n{schema}"))),
        };
        let oracle = match oracle(&schema) {
            Ok(oracle) => oracle,
            Err(error) => return Err(TestCaseError::fail(format!("oracle: {error}\n{schema}"))),
        };
        READ.fetch_add(1, Relaxed);
        for record in records {
            let said = explain(&read, &record.to_string(), 20);
            if said == Checked::Untested {
                // A circle that only `$dynamicRef` closes: the oracle never ends there.
                prop_assert!(schema.to_string().contains("$dynamicRef"), "{schema}");
                UNTESTED.fetch_add(1, Relaxed);
                continue;
            }
            let fits = oracle.is_valid(&record);
            let counted = if fits { &FITS } else { &BREAKS };
            counted.fetch_add(1, Relaxed);
            let is_same = match said {
                Checked::Fits => fits,
                Checked::Breaks(_) => !fits,
                _ => false,
            };
            prop_assert!(
                is_same,
                "the oracle says {fits}: {said:?}\n{schema}\n{record}"
            );
        }
        Ok(())
    });
    let count = |of: &AtomicUsize| of.load(Relaxed);
    println!(
        "{} schemas, {} circles; {} records fit, {} break, {} untested",
        count(&READ),
        count(&CIRCLES),
        count(&FITS),
        count(&BREAKS),
        count(&UNTESTED)
    );
    // The generator would be worth nothing if nearly all were of one sort.
    let all = count(&FITS) + count(&BREAKS);
    assert!(count(&FITS) * 10 > all && count(&BREAKS) * 10 > all);
    assert!(count(&READ) > count(&CIRCLES) && count(&UNTESTED) * 20 < all);
}

/// What no other program reads or counts as bigjson does: numbers above every double and just
/// beside each other, small steps, half pairs, and names that are there twice.
#[test]
fn random_schemas_agree_with_a_plain_reader() {
    on_random(|numbers| {
        let mut choices = Choices::new(numbers);
        let (mut schema, mut records) = drawn(numbers);
        if leads_back(&schema) {
            return Ok(());
        }
        let plain = |schema: &Value, record: &Value| {
            let mut reader = Plain {
                root: schema,
                way: Vec::new(),
                left: 20_000,
            };
            Some(reader.fits(("root", schema), record)?.0)
        };
        // Without marks the reader itself is checked by the oracle.
        let mut nothing = Choices::new(&[]);
        mark(&mut nothing, &mut schema, false);
        let oracle = oracle(&schema).map_err(TestCaseError::fail)?;
        for record in &records {
            if let Some(fits) = plain(&schema, record) {
                prop_assert_eq!(oracle.is_valid(record), fits, "{}\n{}", schema, record);
            }
        }
        mark(&mut choices, &mut schema, false);
        let text = unmarked(&schema);
        let read = Schema::read(&text).map_err(|error| TestCaseError::fail(error.to_string()))?;
        for record in &mut records {
            mark(&mut choices, record, true);
            let Some(fits) = plain(&schema, record) else {
                continue;
            };
            let mut spaced = String::new();
            respaced(&mut choices, record, &mut spaced);
            for record in [unmarked(record), with_meant(spaced)] {
                let said = explain(&read, &record, 20);
                prop_assert_ne!(&said, &Checked::Untested);
                prop_assert_eq!(said == Checked::Fits, fits, "{}\n{}", text, record);
            }
        }
        Ok(())
    });
}

/// Values that are wrong for each keyword.
fn spoiled(choices: &mut Choices<'_>) -> (&'static str, Value) {
    let word = choices.of(&[
        "type",
        "type",
        "enum",
        "format",
        "minLength",
        "maxItems",
        "minContains",
        "maxProperties",
        "pattern",
        "minimum",
        "exclusiveMaximum",
        "multipleOf",
        "uniqueItems",
        "required",
        "dependentRequired",
        "properties",
        "patternProperties",
        "dependentSchemas",
        "$defs",
        "allOf",
        "anyOf",
        "oneOf",
        "prefixItems",
        "items",
        "contains",
        "additionalProperties",
        "propertyNames",
        "not",
        "if",
        "then",
        "unevaluatedItems",
        "unevaluatedProperties",
        "$ref",
        "$dynamicRef",
        "$anchor",
        "$id",
    ]);
    let wrong = match word {
        "type" => vec![json!("text"), json!([]), json!(5), json!(["string", 1])],
        "enum" => vec![json!(5), json!({})],
        "format" | "$anchor" | "$id" => vec![json!(5), json!([])],
        "pattern" => vec![json!(5), json!("("), json!("(?=a)")],
        "minLength" | "maxItems" | "minContains" | "maxProperties" => {
            vec![json!(-1), json!(1.5), json!("1"), json!(null)]
        }
        "minimum" | "exclusiveMaximum" => vec![json!("1"), json!(true)],
        "multipleOf" => vec![json!(0), json!(-1), json!("1")],
        "uniqueItems" => vec![json!(1), json!("true")],
        "required" => vec![json!("a"), json!([1]), json!(true)],
        "dependentRequired" => vec![json!([]), json!({ "a": "b" }), json!({ "a": [1] })],
        "properties" | "dependentSchemas" | "$defs" => vec![json!([]), json!({ "a": 5 })],
        "patternProperties" => vec![json!([]), json!({ "a": 5 }), json!({ "(": {} })],
        "allOf" | "anyOf" | "oneOf" | "prefixItems" => {
            vec![json!([]), json!({}), json!([5]), json!(true)]
        }
        "$ref" | "$dynamicRef" => vec![
            json!(5),
            json!("#/$defs/none"),
            json!("#none"),
            json!("other.json"),
            json!("https://example.com/none"),
        ],
        _ => vec![json!(5), json!("a"), json!(null), json!([{}])],
    };
    (word, choices.of(&wrong))
}

#[test]
fn random_schemas_refuse_alike() {
    on_random(|numbers| {
        let mut choices = Choices::new(numbers);
        let (word, wrong) = spoiled(&mut choices);
        let mut schema = whole_schema(&mut choices);
        if leads_back(&schema) {
            return Ok(());
        }
        // Not in the whole schema alone, but always where another one leads: the oracle does
        // not look at all that nothing uses.
        let place = ["/items", "/properties/ab", "/allOf/0/not", ""];
        let place = choices.of(&place);
        for (word, value) in [
            ("items", json!({})),
            ("properties", json!({ "ab": {} })),
            ("allOf", json!([{ "not": {} }])),
        ] {
            schema[word] = value;
        }
        let spoiled = schema.pointer_mut(place).expect("it is there");
        spoiled[word] = wrong;
        if word == "then" {
            spoiled["if"] = json!({});
        }
        let ours = Schema::read(&schema.to_string()).err();
        prop_assert!(ours.is_some(), "it is read\n{schema}");
        let is_outside = matches!(ours, Some(SchemaError::Outside { .. }));
        let leads_outside = ["other.json", "https://example.com/none"]
            .iter()
            .any(|one| schema.pointer(place).unwrap()[word] == **one);
        prop_assert_eq!(is_outside, leads_outside, "{}", schema);
        let theirs = oracle(&schema).err();
        prop_assert!(
            theirs.is_some(),
            "the oracle reads it; we: {ours:?}\n{schema}"
        );
        Ok(())
    });
}

/// The path of a violation leads to a value, and that one is what the message says.
fn is_at_its_place(record: &Value, violation: &Violation) -> Result<(), TestCaseError> {
    let mut here = record;
    for step in &violation.path {
        let next = match step {
            PathStep::Key(name) => here.get(name),
            PathStep::Position(position) => here.get(usize::try_from(*position).unwrap()),
        };
        prop_assert!(next.is_some(), "{violation:?} in {record}");
        here = next.unwrap();
    }
    if let Some((_, actual)) = violation.message.split_once(", got ") {
        let kind = match here {
            Value::Null => "null",
            Value::Bool(_) => "boolean",
            Value::Number(_) => "number",
            Value::String(_) => "string",
            Value::Array(_) => "array",
            Value::Object(_) => "object",
        };
        prop_assert_eq!(actual, kind, "{:?} in {}", violation, record);
    }
    if let Some(name) = violation.message.strip_prefix("missing key ") {
        let name = name.split(", because").next().unwrap();
        let name: String = serde_json::from_str(name).unwrap();
        prop_assert!(here.is_object() && here.get(name).is_none());
    }
    Ok(())
}

#[test]
fn kinds_do_not_depend_on_most() {
    on_random(|numbers| {
        let (schema, records) = drawn(numbers);
        let Ok(read) = Schema::read(&schema.to_string()) else {
            return Ok(());
        };
        for value in records {
            let record = value.to_string();
            let few = read.check(record.as_bytes(), &Cancel::new()).unwrap();
            let many = explain(&read, &record, 20);
            match (few, many) {
                (Checked::Breaks(few), Checked::Breaks(many)) => {
                    prop_assert_eq!(&few.kinds, &many.kinds);
                    prop_assert_eq!(few.has_others, many.has_others);
                    prop_assert!(!many.kinds.is_empty() || many.has_others);
                    prop_assert!(few.first.is_empty() && !many.first.is_empty());
                    let kinds: BTreeSet<_> = many.kinds.iter().collect();
                    prop_assert_eq!(kinds.len(), many.kinds.len(), "each once");
                    for violation in many.first {
                        is_at_its_place(&value, &violation)?;
                    }
                }
                (few, many) => prop_assert_eq!(few, many),
            }
        }
        Ok(())
    });
}

/// Writes a value with white space, with escapes that are not needed, and with members that a
/// later one of the same name hides.
fn respaced(choices: &mut Choices<'_>, value: &Value, out: &mut String) {
    let space = |choices: &mut Choices<'_>, out: &mut String| {
        out.push_str(choices.of(&["", "", " ", "\n\t", "\r\n  "]));
    };
    let text = |choices: &mut Choices<'_>, text: &str, out: &mut String| {
        out.push('"');
        let is_marked = text.starts_with("HALF");
        for letter in text.chars() {
            if !is_marked && choices.one_in(3) {
                let mut units = [0; 2];
                for unit in letter.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{unit:04X}"));
                }
            } else if letter == '/' && choices.one_in(2) {
                out.push_str("\\/");
            } else {
                out.push(letter);
            }
        }
        out.push('"');
    };
    space(choices, out);
    match value {
        Value::String(value) => text(choices, value, out),
        Value::Array(items) => {
            out.push('[');
            for (at, item) in items.iter().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                respaced(choices, item, out);
            }
            space(choices, out);
            out.push(']');
        }
        Value::Object(members) => {
            out.push('{');
            let hidden = if choices.one_in(3) {
                members.keys().next()
            } else {
                None
            };
            let hidden = hidden.map(|name| (name, json!([{ "a": "hidden" }])));
            let hidden = hidden.iter().map(|(name, value)| (*name, value));
            for (at, (name, value)) in hidden.chain(members).enumerate() {
                if at > 0 {
                    out.push(',');
                }
                space(choices, out);
                text(choices, name, out);
                space(choices, out);
                out.push(':');
                respaced(choices, value, out);
            }
            space(choices, out);
            out.push('}');
        }
        plain => out.push_str(&plain.to_string()),
    }
    space(choices, out);
}

#[test]
fn a_check_is_the_same_on_any_spacing() {
    on_random(|numbers| {
        let (schema, records) = drawn(numbers);
        let Ok(read) = Schema::read(&schema.to_string()) else {
            return Ok(());
        };
        let mut choices = Choices::new(numbers);
        for record in records {
            let mut other = String::new();
            respaced(&mut choices, &record, &mut other);
            prop_assert_eq!(&serde_json::from_str::<Value>(&other).unwrap(), &record);
            let plain = explain(&read, &record.to_string(), 20);
            prop_assert_eq!(plain, explain(&read, &other, 20), "{}\n{}", schema, other);
        }
        Ok(())
    });
}
