//! A JSON Schema made from the sample of a profile (Schema reference, section 12).

mod generated;
mod overlay_support;

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::doc::Containers;
use bigjson_core::jsonl::Lines;
use bigjson_core::limits::{SAMPLE_RECORD_MAX_VALUES, SCHEMA_MAX_BYTES};
use bigjson_core::overlay::changes::NewChange;
use bigjson_core::profile::{Inferred, Profile, profile, profile_over};
use bigjson_core::record::RecordId;
use bigjson_core::scan::validate;
use bigjson_core::schema::Schema;
use overlay_support::{insert, key, lines, set};
use proptest::prelude::*;
use serde_json::{Value, json};

/// The size of a schema (the limit of the schema itself comes with the engine).
const MOST: usize = 1 << 20;

fn of_lines(text: &str) -> Profile {
    let file = Lines::new(Arc::new(text.as_bytes().to_vec()), 0, None);
    profile(&file, &Cancel::new()).expect("it reads")
}

fn of_records<T: AsRef<str>>(records: impl IntoIterator<Item = T>) -> Profile {
    let mut text = String::new();
    for record in records {
        text.push_str(record.as_ref());
        text.push('\n');
    }
    of_lines(&text)
}

fn schema_of(profile: &Profile) -> String {
    let inferred = profile.shape.to_schema(MOST);
    assert!(!inferred.is_partly, "{}", inferred.text);
    inferred.text
}

/// The members of a schema, without `$schema`, as compact JSON: written as
/// `JSON.stringify(schema, null, 2)` writes the whole.
fn expected(members: &str) -> String {
    let comma = if members.is_empty() { "" } else { "," };
    pretty(&format!(
        "{{\"$schema\":\"https://json-schema.org/draft/2020-12/schema\"{comma}{members}}}"
    ))
}

/// Writes JSON again with two blanks for each level, the order of the members
/// kept, and each text as `serde_json` writes it.
fn pretty(text: &str) -> String {
    let bytes = text.as_bytes();
    let (mut out, mut depth, mut at) = (String::new(), 0_usize, 0);
    let line = |out: &mut String, depth: usize| {
        let _ = write!(out, "\n{}", "  ".repeat(depth));
    };
    while at < bytes.len() {
        let byte = bytes[at];
        match byte {
            b'"' => {
                let mut end = at + 1;
                while bytes[end] != b'"' {
                    end += 1 + usize::from(bytes[end] == b'\\');
                }
                let read: String = serde_json::from_str(&text[at..=end]).expect("a text");
                out.push_str(&serde_json::to_string(&read).expect("a text"));
                at = end;
            }
            b'{' | b'[' => {
                out.push(char::from(byte));
                depth += 1;
                let next = bytes[at + 1..]
                    .iter()
                    .find(|byte| !byte.is_ascii_whitespace());
                if !matches!(next, Some(b'}' | b']')) {
                    line(&mut out, depth);
                }
            }
            b'}' | b']' => {
                depth -= 1;
                if !out.ends_with(['{', '[']) {
                    line(&mut out, depth);
                }
                out.push(char::from(byte));
            }
            b',' => {
                out.push(',');
                line(&mut out, depth);
            }
            b':' => out.push_str(": "),
            byte if byte.is_ascii_whitespace() => {}
            byte => out.push(char::from(byte)),
        }
        at += 1;
    }
    out
}

/// The schema of records that are objects with the one field `f`.
fn of_field(values: impl IntoIterator<Item = String>) -> String {
    let records = values.into_iter().map(|value| format!("{{\"f\":{value}}}"));
    schema_of(&of_records(records))
}

fn one_field(schema: &str) -> String {
    expected(&format!(
        r#""type":"object","properties":{{"f":{schema}}},"required":["f"]"#
    ))
}

fn repeated(value: &str, times: usize) -> impl Iterator<Item = String> + '_ {
    std::iter::repeat_n(value.to_owned(), times)
}

#[test]
fn one_type_or_all() {
    let mixed = |texts: usize| of_field(repeated("\"a\"", texts).chain(repeated("1", 100 - texts)));
    assert_eq!(mixed(99), one_field(r#"{"type":"string","enum":["a"]}"#));
    assert_eq!(mixed(98), one_field(r#"{"type":["string","integer"]}"#));
    // The more frequent first.
    let other = of_field(repeated("\"a\"", 2).chain(repeated("1", 3)));
    assert_eq!(other, one_field(r#"{"type":["integer","string"]}"#));
}

#[test]
fn whole_and_other_numbers() {
    let whole = of_field(repeated("1", 100));
    assert_eq!(whole, one_field(r#"{"type":"integer"}"#));
    let one = of_field(repeated("1", 99).chain(repeated("1.5", 1)));
    assert_eq!(one, one_field(r#"{"type":"number"}"#));
}

#[test]
fn required_means_in_all_of_them() {
    let records = |with: usize| {
        let has = repeated(r#"{"f":1}"#, with);
        schema_of(&of_records(has.chain(repeated("{}", 100 - with))))
    };
    assert_eq!(records(100), one_field(r#"{"type":"integer"}"#));
    let not = expected(r#""type":"object","properties":{"f":{"type":"integer"}}"#);
    assert_eq!(records(99), not);
    // Inside an object that only half of the records have, in each of those.
    let half = repeated(r#"{"o":{"f":1}}"#, 50).chain(repeated("{}", 50));
    let inside = expected(
        r#""type":"object","properties":{"o":{"type":"object",
        "properties":{"f":{"type":"integer"}},"required":["f"]}}"#,
    );
    assert_eq!(schema_of(&of_records(half)), inside);
}

#[test]
fn few_texts_are_an_enum() {
    let texts = |count: usize| (0..count).map(|n| format!("\"t{n}\""));
    let of_texts = |count: usize| of_field(texts(count));
    // In the order of the sample's values, not of the alphabet.
    let listed: Vec<_> = (0..12).map(|n| format!("\"t{n}\"")).collect();
    let listed = format!(r#"{{"type":"string","enum":[{}]}}"#, listed.join(","));
    assert_eq!(of_texts(12), one_field(&listed));
    assert_eq!(of_texts(13), one_field(r#"{"type":"string"}"#));
    let long = |chars: usize| {
        let long = format!("\"{}\"", "é".repeat(chars));
        of_field(texts(11).chain([long]))
    };
    assert!(long(200).contains("\"enum\""));
    assert_eq!(long(201), one_field(r#"{"type":"string"}"#));
    let numbers = of_field(["1".to_owned(), "2".to_owned()]);
    assert_eq!(numbers, one_field(r#"{"type":"integer"}"#));
    let booleans = of_field(["true".to_owned(), "false".to_owned()]);
    assert_eq!(booleans, one_field(r#"{"type":"boolean"}"#));
}

/// A type that is left out takes its keywords with it.
#[test]
fn a_type_that_is_left_out_has_no_keywords() {
    let rare = |value: &str| of_field(repeated("1", 99).chain([value.to_owned()]));
    let integer = one_field(r#"{"type":"integer"}"#);
    assert_eq!(rare(r#"{"x":1}"#), integer);
    assert_eq!(rare("[1]"), integer);
    // No `format` without `string`, whatever the one text is.
    assert_eq!(rare(r#""ada@example.com""#), integer);
    // No `enum` without `string`.
    let nulls = of_field(repeated("null", 99).chain(repeated("\"a\"", 1)));
    assert_eq!(nulls, one_field(r#"{"type":"null"}"#));
}

#[test]
fn the_record_itself_gets_no_enum_after_a_long_number() {
    let number = "1".repeat(5_000);
    // The number first: the texts come when its value is dropped.
    let records = [number].into_iter().chain(repeated("\"a\"", 99));
    assert_eq!(
        schema_of(&of_records(records)),
        expected(r#""type":"string""#)
    );
}

#[test]
fn only_three_formats_are_inferred() {
    for text in ["\"https://example.com/N\"", "\"N\""] {
        let values = (0..20).map(|n| text.replace('N', &n.to_string()));
        assert_eq!(
            of_field(values),
            one_field(r#"{"type":"string"}"#),
            "{text}"
        );
    }
}

#[test]
fn a_rare_number_does_not_take_the_enum_away() {
    // 100 numbers, all different, among 20,000 texts of two kinds: the field
    // list drops the values of the field at the 51st.
    let numbers = (0..100).map(|n| n.to_string());
    let texts = |n: usize| {
        if n.is_multiple_of(2) {
            "\"a\""
        } else {
            "\"b\""
        }
    };
    let before = (0..10).map(|n| texts(n).to_owned());
    let after = (10..19_000).map(|n| texts(n).to_owned());
    let values = before.chain(numbers).chain(after);
    let schema = of_field(values);
    assert_eq!(schema, one_field(r#"{"type":"string","enum":["a","b"]}"#));

    // The text that finds no place in the list is one of them.
    let numbers = (0..49).map(|n| n.to_string());
    let values = repeated("\"a\"", 1).chain(numbers);
    let values = values
        .chain(repeated("\"b\"", 1))
        .chain(repeated("\"a\"", 9_000));
    assert_eq!(
        of_field(values),
        one_field(r#"{"type":"string","enum":["a","b"]}"#)
    );

    // A number above 4 KiB drops the values too.
    let long = "1".repeat(5_000);
    let schema = of_field(repeated("\"a\"", 99).chain([long]));
    assert_eq!(schema, one_field(r#"{"type":"string","enum":["a"]}"#));
}

#[test]
fn a_rare_number_leaves_no_enum_of_too_many_texts() {
    let numbers: Vec<_> = (0..100).map(|n| n.to_string()).collect();
    // The 13th text comes when the values are dropped, and the 201st character.
    for late in ["\"t12\"".to_owned(), format!("\"{}\"", "x".repeat(201))] {
        let texts = (0..12).map(|n| format!("\"t{n}\""));
        let many = (0..19_000).map(|n| format!("\"t{}\"", n % 12));
        let values = texts.chain(numbers.clone()).chain(many).chain([late]);
        assert_eq!(of_field(values), one_field(r#"{"type":"string"}"#));
    }
    // A long text comes when there is room for more texts.
    let long = format!("\"{}\"", "x".repeat(201));
    let values = ["\"a\"".to_owned()].into_iter().chain(numbers.clone());
    let values = values.chain(repeated("\"a\"", 19_000)).chain([long]);
    assert_eq!(of_field(values), one_field(r#"{"type":"string"}"#));

    // And 13 that were seen before them.
    let texts = (0..19_000).map(|n| format!("\"t{}\"", n % 13));
    let values = texts
        .take(13)
        .chain(numbers)
        .chain(repeated("\"t1\"", 19_000));
    assert_eq!(of_field(values), one_field(r#"{"type":"string"}"#));
}

#[test]
fn texts_and_null() {
    let texts = (0..60).map(|n| format!("\"{}\"", ["a", "b", "c"][n % 3]));
    let schema = of_field(texts.chain(repeated("null", 40)));
    let wanted = r#"{"type":["string","null"],"enum":["a","b","c",null]}"#;
    assert_eq!(schema, one_field(wanted));
}

#[test]
fn a_format_from_99_percent_on() {
    let mails = |count: usize| (0..count).map(|n| format!("\"user{n}@example.com\""));
    let mixed = |count: usize| of_field(mails(count).chain(repeated("\"x\"", 100 - count)));
    let plain = one_field(r#"{"type":"string"}"#);
    assert_eq!(
        mixed(99),
        one_field(r#"{"type":"string","format":"email"}"#)
    );
    assert_eq!(mixed(98), plain);
    // Dates without time: not one of the three.
    let dates = (0..20).map(|n| format!("\"2026-12-{:02}\"", n + 1));
    assert_eq!(of_field(dates), plain);
    // Five different addresses are an `enum`, and no `format`.
    let few = of_field(mails(5));
    assert!(few.contains("\"enum\""), "{few}");
    assert!(!few.contains("format"), "{few}");
}

#[test]
fn lists_and_lists_of_lists() {
    let schema = of_field([r#"[{"a":1},2,[[3]]]"#.to_owned(), "[]".to_owned()]);
    let wanted = r#"{"type":"array","items":{"type":["object","integer","array"],
        "properties":{"a":{"type":"integer"}},"required":["a"],
        "items":{"type":"array","items":{"type":"integer"}}}}"#;
    assert_eq!(schema, one_field(wanted));
    let empty = of_field(repeated("[]", 3));
    assert_eq!(empty, one_field(r#"{"type":"array"}"#));
}

#[test]
fn names_are_quoted() {
    let names = ["a\"b", "\u{202e}", "</script>", "\u{0}"];
    let record: serde_json::Map<String, Value> = names
        .iter()
        .map(|&name| (name.to_owned(), json!(1)))
        .collect();
    let twice = r#"{"x":1,"x":2}"#;
    let found = of_records([Value::Object(record).to_string(), twice.to_owned()]);
    let schema = schema_of(&found);
    let read: Value = serde_json::from_str(&schema).expect("JSON");
    let properties = read["properties"].as_object().expect("properties");
    let mut read_names: Vec<_> = properties.keys().map(String::as_str).collect();
    read_names.sort_unstable();
    let mut wanted = names.to_vec();
    wanted.push("x");
    wanted.sort_unstable();
    assert_eq!(read_names, wanted);
    assert_eq!(schema.matches("\"x\":").count(), 1);
}

#[test]
fn a_name_twice_in_an_object_is_in_all_of_them() {
    let schema = schema_of(&of_records([r#"{"f":1,"f":2}"#, r#"{"f":3}"#]));
    assert_eq!(schema, one_field(r#"{"type":"integer"}"#));
}

#[test]
fn a_field_that_was_counted_nowhere_is_left_out() {
    // The first `a` does not count, so nothing is counted for `a.x`.
    let schema = schema_of(&of_records([r#"{"a":{"x":1},"a":{"y":2}}"#]));
    let wanted = r#""type":"object","properties":{"a":{"type":"object",
        "properties":{"y":{"type":"integer"}},"required":["y"]}},"required":["a"]"#;
    assert_eq!(schema, expected(wanted));
}

#[test]
fn an_object_container_describes_its_values() {
    let text = br#"{"one":{"a":1},"two":{"a":2}}"#.to_vec();
    let root = Containers::new()
        .document(Arc::new(text), 0)
        .expect("it opens");
    let found = profile(&*root, &Cancel::new()).expect("it reads");
    let wanted = r#""type":"object","properties":{"a":{"type":"integer"}},"required":["a"]"#;
    assert_eq!(schema_of(&found), expected(wanted));
}

#[test]
fn the_changes_are_in_it() {
    let mut file = lines("{\"f\":\"a\"}\n{\"f\":\"b\"}\n{\"f\":true,\"gone\":1}\n");
    let root = file.root();
    let records = overlay_support::records(&root);
    let record = |number: usize| RecordId::File(records[number].start);
    let first = record(0);
    file.add(&root, Some(first), set(&[key("f")], "7"))
        .expect("it is set");
    file.add(&root, Some(record(2)), NewChange::Delete)
        .expect("it is deleted");
    file.add(&root, None, insert("{\"f\":1,\"new\":true}"))
        .expect("it is inserted");
    let laid = file.changes.overlay().over(&file.root());
    let found = profile_over(&*file.file, &*laid, &Cancel::new()).expect("it reads");
    let wanted = r#""type":"object","properties":{"f":{"type":["integer","string"]},
        "new":{"type":"boolean"}},"required":["f"]"#;
    assert_eq!(schema_of(&found), expected(wanted));
}

#[test]
fn nothing_was_read() {
    assert_eq!(schema_of(&of_lines("")), expected(""));
    assert_eq!(schema_of(&of_lines("{\n{\"a\":1\n")), expected(""));
    let nothing = Profile::default().shape.to_schema(MOST);
    assert_eq!((nothing.text, nothing.is_partly), (expected(""), false));
    // No room at all: that is said.
    assert!(Profile::default().shape.to_schema(0).is_partly);
}

#[test]
fn what_the_field_list_leaves_out_is_said() {
    let names: Vec<_> = (0..1_001).map(|n| format!("\"n{n}\":1")).collect();
    let many = of_records([format!("{{\"o\":{{{}}}}}", names.join(","))]);
    assert!(many.partly);
    assert!(many.shape.to_schema(MOST).is_partly);

    let numbers = vec!["1"; usize::try_from(SAMPLE_RECORD_MAX_VALUES).expect("small")];
    let cut = of_records([format!("{{\"n\":[{}]}}", numbers.join(","))]);
    assert!(cut.partly);
    assert!(cut.shape.to_schema(MOST).is_partly);
}

/// The names of `properties` at all levels, and whether each name of `required`
/// is among them.
fn required_are_properties(schema: &Value) -> bool {
    let properties = schema["properties"].as_object();
    let required = schema["required"].as_array();
    let is_known = required.is_none_or(|required| {
        required.iter().all(|name| {
            let name = name.as_str().unwrap_or_default();
            properties.is_some_and(|properties| properties.contains_key(name))
        })
    });
    let inside = properties.map(|properties| properties.values().collect::<Vec<_>>());
    is_known
        && inside.into_iter().flatten().all(required_are_properties)
        && (schema["items"].is_null() || required_are_properties(&schema["items"]))
}

#[test]
fn a_wide_list_is_partly_described() {
    let members: Vec<_> = (0..5_000)
        .map(|n| format!("\"a_field_with_a_long_name_{n:05}\":{{\"inside\":1}}"))
        .collect();
    let found = of_records([format!("{{{}}}", members.join(","))]);

    for most in [MOST, 1_000, 0] {
        let Inferred { text, is_partly } = found.shape.to_schema(most);
        assert!(text.len() <= most, "{} of {most}", text.len());
        assert!(is_partly);
        if most == 0 {
            assert_eq!(text, "");
            continue;
        }
        let read: Value = serde_json::from_str(&text).expect("JSON");
        assert!(required_are_properties(&read), "{text}");
        let properties = read["properties"].as_object().expect("properties");
        assert!(!properties.is_empty());
        // The upper levels come first: while one of them is missing, no field
        // inside is there.
        let inside = properties
            .values()
            .filter(|field| field.get("properties").is_some());
        let inside = inside.count();
        if most == MOST {
            assert_eq!(properties.len(), 5_000);
            assert!((1..5_000).contains(&inside), "{inside}");
        } else {
            assert!(properties.len() < 5_000);
            assert_eq!(inside, 0);
        }
    }

    // With room for all, all are there.
    let whole = found.shape.to_schema(1 << 30);
    assert!(!whole.is_partly);
    let read: Value = serde_json::from_str(&whole.text).expect("JSON");
    assert_eq!(
        read["properties"].as_object().expect("properties").len(),
        5_000
    );
}

/// The limit holds to the byte, and the field that does not fit ends the list:
/// none behind it comes, however short.
#[test]
fn the_first_field_without_room_ends_the_list() {
    let found = of_records([r#"{"a":1,"long_name_of_a_field":1,"b":{"c":[1]}}"#]);
    let whole = found.shape.to_schema(MOST).text;
    assert!(!found.shape.to_schema(whole.len()).is_partly);
    let short = found.shape.to_schema(whole.len() - 1);
    assert!(short.is_partly);
    // The last field in level order is the items of `b.c`.
    assert!(!short.text.contains("\"items\""), "{}", short.text);
    assert!(short.text.contains("\"c\""), "{}", short.text);

    let only_a =
        expected(r#""type":"object","properties":{"a":{"type":"integer"}},"required":["a"]"#);
    let inferred = found.shape.to_schema(only_a.len());
    assert_eq!(inferred.text, only_a);
    let below = found.shape.to_schema(only_a.len() - 1);
    assert_eq!(below.text, expected(r#""type":"object""#));
    assert!(below.is_partly);
    // Not even the type of the record.
    let nothing = expected("");
    assert_eq!(found.shape.to_schema(nothing.len()).text, nothing);
    assert_eq!(found.shape.to_schema(nothing.len() - 1).text, "");
}

/// What is inferred is what the engine of the check reads: the keywords, the names and the
/// length, up to the size of a schema.
#[test]
fn what_is_inferred_can_be_read() {
    let most = usize::try_from(SCHEMA_MAX_BYTES).expect("small");
    let read = |found: &Profile| {
        let inferred = found.shape.to_schema(most);
        let read = Schema::read(&inferred.text);
        assert!(read.is_ok(), "{:?}: {:.2000}", read.err(), inferred.text);
        inferred
    };

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/schema/cases.json");
    let cases: Vec<Value> =
        serde_json::from_str(&fs::read_to_string(path).expect("the file is there"))
            .expect("an array");
    for case in cases.iter().filter(|case| case["group"] == "inference") {
        let records = case["records"].as_array().expect("records");
        read(&of_records(
            records
                .iter()
                .map(|record| record.as_str().expect("a text")),
        ));
    }

    // As large as a schema gets: names that fill it, and texts for an `enum`.
    let members: Vec<_> = (0..10_000)
        .map(|n| {
            let text = "é".repeat(200);
            format!("\"a_field_with_a_long_name_{n:05}\":{{\"inside\":\"{text}\"}}")
        })
        .collect();
    let wide = read(&of_records([format!("{{{}}}", members.join(","))]));
    assert!(wide.is_partly);
    assert!(wide.text.len() > most - 1_000, "{}", wide.text.len());
    assert!(wide.text.contains("\"enum\""));

    // As deep as the field list goes, and further.
    let deep = format!("{}1{}", "{\"a\":[".repeat(100), "]}".repeat(100));
    assert!(read(&of_records([deep])).is_partly);

    // Names and texts that are written with escapes, and one that looks like a keyword.
    let odd = r##"{"a\"b\\":"\u0000","$ref":"#","$defs":{"type":1},"":[null]}"##;
    read(&of_records([odd, "{", "[1,\"x\"]"]));
    // Nothing was read.
    read(&of_lines(""));
}

#[test]
fn the_cases_of_the_reference() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/schema/cases.json");
    let cases: Vec<Value> =
        serde_json::from_str(&fs::read_to_string(path).expect("the file is there"))
            .expect("an array");
    let mut seen = 0;
    for case in cases.iter().filter(|case| case["group"] == "inference") {
        let records = case["records"].as_array().expect("records");
        let records = records
            .iter()
            .map(|record| record.as_str().expect("a text"));
        let found = of_records(records);
        let wanted = case["inferred"].as_str().expect("a schema");
        assert_eq!(schema_of(&found), wanted, "{}", case["note"]);
        seen += 1;
    }
    assert_eq!(seen, 42);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn the_text_is_as_json_writes_it(records in prop::collection::vec(generated::json(), 0..8)) {
        let records: Vec<_> = records
            .into_iter()
            .map(|record| record.compact())
            .collect();
        let found = of_records(&records);
        let whole = found.shape.to_schema(MOST);
        let read: Result<Value, _> = serde_json::from_str(&whole.text);
        prop_assert!(read.is_ok(), "{}", whole.text);
        prop_assert_eq!(pretty(&whole.text), whole.text.clone());
        prop_assert!(validate(whole.text.as_bytes()).is_ok());
        prop_assert!(Schema::read(&whole.text).is_ok(), "{}", whole.text);
        for most in [whole.text.len() / 2, whole.text.len().saturating_sub(1)] {
            let short = found.shape.to_schema(most);
            prop_assert!(short.text.len() <= most);
            if !short.text.is_empty() {
                prop_assert_eq!(pretty(&short.text), short.text.clone());
                let read: Value = serde_json::from_str(&short.text).expect("JSON");
                prop_assert!(required_are_properties(&read), "{}", short.text);
            }
        }
    }
}
