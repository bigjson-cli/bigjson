//! What is read as a schema and what is refused (Schema reference, sections 2, 3, 7, 10 and
//! 11), and what it takes at most.

use bigjson_core::limits::{
    SCHEMA_PATTERN_MAX_BYTES, SCHEMA_PATTERNS_MAX, SCHEMA_PATTERNS_MAX_BYTES,
};
use bigjson_core::schema::{Schema, SchemaError};
use serde_json::{Value, json};

const PATTERN_BYTES: usize = SCHEMA_PATTERN_MAX_BYTES as usize;
const PATTERNS_BYTES: usize = SCHEMA_PATTERNS_MAX_BYTES as usize;

/// The code and the sentence of a refusal; `None` when it is read.
fn refusal(text: &str) -> Option<(&'static str, String)> {
    let error = Schema::read(text).err()?;
    let code = match error {
        SchemaError::NotJson { .. } | SchemaError::NotASchema { .. } => "schema",
        SchemaError::Outside { .. } => "schema_ref",
    };
    assert_eq!(error.to_string(), error.text().as_str());
    Some((code, error.to_string()))
}

fn is_read(schema: &Value) {
    assert_eq!(refusal(&schema.to_string()), None, "{schema}");
}

/// It is refused as no valid schema, for this reason.
#[track_caller]
fn is_refused(schema: &Value, reason: &str) {
    let refused = refusal(&schema.to_string());
    let sentence = format!("Not a valid schema: {reason}");
    assert_eq!(refused, Some(("schema", sentence)));
}

fn cases() -> Vec<Value> {
    serde_json::from_str(include_str!("schema/cases.json")).expect("the cases are JSON")
}

/// Sentences of the reference with a word that `plain.txt` does not have yet: "uses". Until it
/// has it, the other word stands in the catalogue. When both say the same this fails, and it
/// can go.
const WAITING: [[&str; 2]; 2] = [
    [" uses look-around such as ", " has look-around such as "],
    [
        " uses back-references such as ",
        " has back-references such as ",
    ],
];

#[test]
fn every_refusal_of_the_reference() {
    let mut count = 0;
    let mut waited = [false; WAITING.len()];
    let mut wrong = Vec::new();
    for case in cases().iter().filter(|case| case["refused"].is_object()) {
        count += 1;
        let text = case["schema"].as_str().expect("a text");
        let refused = &case["refused"];
        let mut message = refused["message"].as_str().expect("a sentence").to_owned();
        for ([word, instead], waited) in WAITING.iter().zip(&mut waited) {
            *waited |= message.contains(word);
            message = message.replace(word, instead);
        }
        let given = refusal(text);
        let is_equal = given
            .as_ref()
            .is_some_and(|(code, said)| refused["code"] == *code && *said == message);
        if !is_equal {
            wrong.push(format!("{}: {given:?}, not {message}", case["note"]));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!((count, waited), (143, [true; WAITING.len()]));
}

#[test]
fn every_other_case_is_read() {
    let mut count = 0;
    let mut wrong = Vec::new();
    for case in cases() {
        // Those that show an inferred schema have that one.
        let schema = case.get("schema").or(case.get("inferred"));
        let schema = schema.and_then(Value::as_str).expect("a schema");
        if case.get("refused").is_none() {
            count += 1;
            wrong.extend(refusal(schema).map(|(_, said)| format!("{}: {said}", case["note"])));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(count, 784);
}

/// `inner` below so many keywords `not`.
fn below(levels: usize, inner: &str) -> String {
    format!(
        "{}{inner}{}",
        r#"{"not":"#.repeat(levels),
        "}".repeat(levels)
    )
}

#[test]
fn a_place_is_named() {
    let wrong = |text: &str| refusal(text).expect("it is refused").1;
    let said = |place: &str| format!("Not a valid schema: {place} must be a whole number from 0");
    let name = "a/b~c \"d\"\u{202e}%é";
    let fault = json!({ "properties": { name: { "allOf": [true, { "minLength": "1" }] } } });
    assert_eq!(
        wrong(&below(6, &fault.to_string())),
        said("#/not/not/not/not/not/not/properties/a~1b~0c \"d\"\u{202e}%é/allOf/1/minLength")
    );
    // Cut after 200 bytes: `#` and 49 times `/not` are 197.
    assert_eq!(
        wrong(&below(1_000, r#"{"minLength":"1"}"#)),
        said(&format!("#{}/no…", "/not".repeat(49)))
    );
    // Whole at 200, cut at 201, and never inside a character.
    let named = |name: &str| wrong(&json!({ "$defs": { name: 5 } }).to_string());
    let schema = |place: &str| format!("Not a valid schema: #/$defs/{place} must be a schema");
    let room = 200 - "#/$defs/".len();
    assert_eq!(named(&"a".repeat(room)), schema(&"a".repeat(room)));
    let longer = format!("{}…", "a".repeat(room));
    assert_eq!(named(&"a".repeat(room + 1)), schema(&longer));
    let across = format!("{}é", "a".repeat(room - 1));
    assert_eq!(
        named(&across),
        schema(&format!("{}…", "a".repeat(room - 1)))
    );
    // Of a name that is there twice it is the last one.
    let twice = r#"{"$defs":{"a":5},"$defs":{"a":true,"b":true,"a":{"type":"x"}}}"#;
    assert_eq!(
        wrong(twice),
        r##"Not a valid schema: #/$defs/a/type names the unknown type "x""##
    );
    assert_eq!(
        refusal(r#"{"$defs":{"a":5},"$defs":{"a":5,"a":true}}"#),
        None
    );
}

#[test]
fn a_reference_finds_its_way() {
    // Each leads to the text `target`, which is no schema: so the place says where it led.
    let target = "target";
    let leads_to = |schema: Value, place: &str| {
        is_refused(&schema, &format!("{place} must be a schema"));
    };
    leads_to(
        json!({"$ref": "#/a~1b~0c%25", "a/b~c%": target}),
        "#/a~1b~0c%",
    );
    leads_to(json!({"$ref": "#/%C3%A9%2Fx", "é": {"x": target}}), "#/é/x");
    leads_to(json!({"$ref": "#/a%2", "a%2": target}), "#/a%2");
    leads_to(json!({"$ref": "#/a%+1", "a%+1": target}), "#/a%+1");
    leads_to(json!({"$ref": "#/~01", "~1": target}), "#/~01");
    leads_to(json!({"$ref": "#/", "": target}), "#/");
    leads_to(json!({"$ref": "#/x/2", "x": [0, 1, target]}), "#/x/2");
    leads_to(json!({"$ref": "#/x/02", "x": {"02": target}}), "#/x/02");
    let long: Vec<Value> = (0..20)
        .map(|n| json!(if n == 13 { target } else { "" }))
        .collect();
    leads_to(json!({"$ref": "#/x/13", "x": long}), "#/x/13");

    // In the resource of the reference, and through others.
    let inner = json!({"$id": "in/b", "$ref": "#/x", "x": target});
    leads_to(json!({"$defs": {"a": inner}, "x": true}), "#/$defs/a/x");
    let other = json!({"$id": "in/b", "x": target});
    leads_to(
        json!({"$ref": "in/b#/x", "$defs": {"a": other}}),
        "#/$defs/a/x",
    );
    let around = json!({
        "$id": "https://example.com/a/root.json",
        "$defs": {
            "a": {
                "$id": "../b/one.json",
                "$defs": {"c": {"$id": "two.json", "x": target}, "d": {"$ref": "./x/../two.json#/x"}},
            },
        },
    });
    leads_to(around, "#/$defs/a/$defs/c/x");
    // What only a reference finds belongs to the resource around it.
    let unnamed = json!({
        "$ref": "#/$defs/a/own",
        "$defs": {"a": {"$id": "a", "own": {"$id": "b", "$ref": "#/x"}, "x": target}},
    });
    leads_to(unnamed, "#/$defs/a/x");

    for schema in [
        json!({"$ref": "#a", "$defs": {"x": {"$anchor": "a"}}}),
        json!({"$ref": "#a", "$defs": {"x": {"$dynamicAnchor": "a"}}}),
        json!({"$ref": "#é%20b", "$defs": {"x": {"$anchor": "é b"}}}),
        json!({"$ref": "b#a", "$defs": {"x": {"$id": "b", "items": {"$anchor": "a"}}}}),
        json!({"properties": {"a": {"$ref": "#"}}}),
        json!({"$id": "https://example.com/a", "properties": {"a": {"$ref": "a"}}}),
        json!({"$id": "https://example.com/a#b", "properties": {"a": {"$ref": "a#"}}}),
    ] {
        is_read(&schema);
    }
    for schema in [
        json!({"$ref": "#a", "$defs": {"x": {"$id": "b", "$anchor": "a"}}}),
        json!({"$ref": "#a", "x": {"$anchor": "a"}}),
        json!({"$ref": "#a", "const": {"$anchor": "a"}}),
        json!({"$ref": "#a", "properties": {"$anchor": true}}),
        json!({"$ref": "#/x/+1", "x": [true, true]}),
        json!({"$ref": "#/x/-", "x": [true]}),
        json!({"$ref": "#/x/99999999999999999999999", "x": [true]}),
        json!({"$ref": "#/x/a", "x": 5}),
        json!({"$ref": "#//x", "x": true}),
    ] {
        is_refused(&schema, "#/$ref leads to nothing");
    }
    for reference in ["b", ".", "x/..", "/a", "a?b"] {
        let schema = json!({"$ref": reference, "$defs": {"a": {"const": {"$id": "b"}}}});
        let sentence = format!("References to other files or URLs are not followed: {reference}");
        assert_eq!(refusal(&schema.to_string()), Some(("schema_ref", sentence)));
    }
}

/// A resource can have a name that is no text at all. No address finds it.
#[test]
fn a_name_of_nothing_is_not_found() {
    for id in [".", "x/..", "x/../y/.."] {
        let outside = json!({"$ref": id, "$defs": {"a": {"$id": id}}});
        assert_eq!(
            refusal(&outside.to_string()).map(|(code, _)| code),
            Some("schema_ref")
        );
        // It is a resource all the same.
        let own = json!({"$defs": {"a": {"$id": id, "$ref": "#/x", "x": 1}}, "x": true});
        is_refused(&own, "#/$defs/a/x must be a schema");
    }
}

/// What a reference finds in another place has no anchor, also when it is read before.
#[test]
fn an_anchor_in_another_place_says_nothing() {
    for word in ["$anchor", "$dynamicAnchor"] {
        let schema = json!({"allOf": [{"$ref": "#/x"}, {"$ref": "#a"}], "x": {word: "a"}});
        is_refused(&schema, "#/allOf/1/$ref leads to nothing");
    }
}

/// Of a key that is there twice a reference finds the last one, in small and in large objects.
#[test]
fn a_reference_finds_the_last_of_two_keys() {
    for others in [1, 40] {
        let others: Vec<String> = (0..others).map(|n| format!(r#""{n}":0"#)).collect();
        let others = others.join(",");
        let text = format!(r##"{{"$ref":"#/x/a","x":{{"a":true,{others},"a":{{"type":"b"}}}}}}"##);
        let said = refusal(&text).expect("it is refused").1;
        assert!(
            said.ends_with(r##"#/x/a/type names the unknown type "b""##),
            "{said}"
        );
    }
}

/// Of two with one name or one anchor the first in the text is meant, however deep it is.
#[test]
fn the_first_of_two_names_is_meant() {
    let deep = |inner: Value| json!({"not": {"not": inner}});
    let first = json!({"$id": "b", "x": 1});
    let second = json!({"$id": "b", "x": true});
    let named = json!({"allOf": [deep(first), second, {"$ref": "b#/x"}]});
    is_refused(&named, "#/allOf/0/not/not/x must be a schema");

    // The first one leads back to the reference, the second one does not.
    let words =
        ["$anchor", "$dynamicAnchor"].map(|word| ["$ref", "$dynamicRef"].map(|by| (word, by)));
    for (word, by) in words.into_iter().flatten() {
        let first = json!({word: "a", "not": {by: "#a"}});
        let anchored = json!({"$defs": {"a": deep(first), "b": {word: "a"}}});
        is_refused(&anchored, "#/$defs/a/not/not leads back to itself");
        let first = json!({word: "a", "not": {by: "#a"}});
        let anchored = json!({"$defs": {"a": first, "b": deep(json!({word: "a"}))}});
        is_refused(&anchored, "#/$defs/a leads back to itself");
    }
}

#[test]
fn a_schema_that_leads_back_to_itself() {
    let circles = [
        json!({"$defs": {"a": {"$ref": "#/$defs/a"}}}),
        json!({"$defs": {"a": {"$dynamicRef": "#/$defs/a"}}}),
        json!({"$defs": {"a": {"allOf": [true, {"$ref": "#/$defs/a"}]}}}),
        json!({"$defs": {"a": {"anyOf": [true, {"$ref": "#/$defs/a"}]}}}),
        json!({"$defs": {"a": {"oneOf": [true, {"$ref": "#/$defs/a"}]}}}),
        json!({"$defs": {"a": {"not": {"$ref": "#/$defs/a"}}}}),
        json!({"$defs": {"a": {"if": {"$ref": "#/$defs/a"}}}}),
        json!({"$defs": {"a": {"if": true, "then": {"$ref": "#/$defs/a"}}}}),
        json!({"$defs": {"a": {"if": true, "else": {"$ref": "#/$defs/a"}}}}),
        json!({"$defs": {"a": {"dependentSchemas": {"x": {"$ref": "#/$defs/a"}}}}}),
    ];
    for circle in circles {
        is_refused(&circle, "#/$defs/a leads back to itself");
    }
    // Behind all other lists.
    let last = json!({"$defs": {"a": {
        "allOf": [true, true], "anyOf": [true, true, true], "oneOf": [true],
        "dependentSchemas": {"x": true, "y": {"$ref": "#/$defs/a"}},
    }}});
    is_refused(&last, "#/$defs/a leads back to itself");
    // The first in the text, not the one that is found first.
    let long = json!({
        "$ref": "#/$defs/c",
        "$defs": {"a": true, "b": {"$ref": "#/$defs/d"}, "c": {"$ref": "#/$defs/b"}, "d": {"$ref": "#/$defs/c"}},
    });
    is_refused(&long, "#/$defs/b leads back to itself");

    for through in [
        json!({"properties": {"a": {"$ref": "#"}}}),
        json!({"patternProperties": {"a": {"$ref": "#"}}}),
        json!({"additionalProperties": {"$ref": "#"}}),
        json!({"propertyNames": {"$ref": "#"}}),
        json!({"prefixItems": [{"$ref": "#"}]}),
        json!({"items": {"$ref": "#"}}),
        json!({"contains": {"$ref": "#"}}),
        json!({"unevaluatedItems": {"$ref": "#"}}),
        json!({"unevaluatedProperties": {"$ref": "#"}}),
        json!({"$defs": {"a": {"$ref": "#"}}}),
        // Without `if` they ask nothing.
        json!({"then": {"$ref": "#"}, "else": {"$ref": "#"}}),
        // Two ways to one schema are no circle.
        json!({"allOf": [{"$ref": "#/$defs/a"}, {"$ref": "#/$defs/a"}], "$defs": {"a": true}}),
    ] {
        is_read(&through);
    }
}

#[test]
fn patterns_are_bounded() {
    let too_many = |place: &str| {
        format!("{place} is one regular expression too many: a schema has at most 100")
    };
    // Alone, in `patternProperties`, and both together.
    let alone = |count: usize| json!({"allOf": vec![json!({"pattern": "a"}); count]});
    is_read(&alone(SCHEMA_PATTERNS_MAX));
    is_refused(
        &alone(SCHEMA_PATTERNS_MAX + 1),
        &too_many("#/allOf/100/pattern"),
    );
    let names = |count: usize| {
        let names = (0..count).map(|n| (format!("{n:03}"), json!(true)));
        json!({"patternProperties": names.collect::<serde_json::Map<_, _>>()})
    };
    is_read(&names(SCHEMA_PATTERNS_MAX));
    is_refused(
        &names(SCHEMA_PATTERNS_MAX + 1),
        &too_many("#/patternProperties/100"),
    );
    let both = |count: usize| json!({"allOf": [names(count), alone(50)]});
    is_read(&both(50));
    is_refused(&both(51), &too_many("#/allOf/1/allOf/49/pattern"));

    // One of them: the letters are plain, so the filter would take many more.
    let one = |bytes: usize| json!({"pattern": "a".repeat(bytes)});
    is_read(&one(PATTERN_BYTES));
    let large = "is a regular expression that is too large";
    is_refused(&one(PATTERN_BYTES + 1), &format!("#/pattern {large}"));
    let bytes = "é".repeat(PATTERN_BYTES / 2);
    is_read(&json!({"pattern": bytes}));
    is_refused(
        &json!({"pattern": bytes + "a"}),
        &format!("#/pattern {large}"),
    );

    // All together.
    let all = |last: usize| {
        let whole = "a".repeat(PATTERN_BYTES - 1);
        json!({"allOf": [{"pattern": whole}, {"patternProperties": {whole: true}}, {"pattern": "a".repeat(last)}]})
    };
    is_read(&all(PATTERNS_BYTES - 2 * (PATTERN_BYTES - 1)));
    let reason = "is one regular expression too many: together they have at most 16,384 bytes";
    let longer = all(PATTERNS_BYTES - 2 * (PATTERN_BYTES - 1) + 1);
    is_refused(&longer, &format!("#/allOf/2/pattern {reason}"));
}

#[test]
fn a_schema_is_read_without_recursion() {
    const STACK: usize = 256 * 1024;
    /// Built and dropped on a small stack.
    fn on_a_small_stack(text: String) -> Option<(&'static str, String)> {
        let thread = std::thread::Builder::new().stack_size(STACK);
        let thread = thread.spawn(move || {
            assert!(Schema::outline(&text).is_ok());
            refusal(&text)
        });
        thread
            .expect("a thread")
            .join()
            .expect("the stack is enough")
    }
    for levels in [5_000, 170_000] {
        assert_eq!(on_a_small_stack(below(levels, "true")), None);
        // Through references, one after another, and through a pointer as long as it is deep.
        let steps = (0..levels / 4).map(|n| format!(r##""{n}":{{"$ref":"#/$defs/{}"}}"##, n + 1));
        let steps: Vec<String> = steps.collect();
        let chain = format!(
            r##"{{"$defs":{{{},"{}":true}}}}"##,
            steps.join(","),
            levels / 4
        );
        assert_eq!(on_a_small_stack(chain), None);
        let deep = below(levels, r#"{"x":true}"#);
        let pointer = format!("#{}/x", "/not".repeat(levels));
        let through = format!(r#"{{"$ref":"{pointer}",{}"#, &deep[1..]);
        assert_eq!(on_a_small_stack(through), None);
        // A fault at the bottom.
        let said = on_a_small_stack(below(levels, "5"))
            .expect("it is refused")
            .1;
        assert!(said.ends_with("… must be a schema"), "{said}");
    }
}

/// Memory, as only Linux tells it without `unsafe` code.
#[cfg(target_os = "linux")]
mod memory {
    use std::hint::black_box;
    use std::process::Command;
    use std::time::Instant;

    use bigjson_core::limits::{MIB, SCHEMA_MAX_BYTES, SCHEMA_VALUE_BYTES};
    use bigjson_core::schema::{Outline, Schema};

    use super::{PATTERNS_BYTES, SCHEMA_PATTERNS_MAX};

    /// Set in the processes that a test starts: which text is to be read.
    const SHAPE: &str = "BIGJSON_TEST_SCHEMA_SHAPE";

    /// Shapes with few values and much text: names are kept, and the parts of an address are
    /// needed for a while. The guess for the values alone does not hold them.
    const LONG: [&str; 5] = [
        "one long name",
        "long names",
        "a long path",
        "a path of slashes",
        "a path of points",
    ];

    /// What a byte of the text takes at most in these.
    const TEXT_BYTE: u64 = 24;

    /// The memory of this process now, and the most that it ever was, in bytes.
    fn memory(which: &str) -> u64 {
        let status = std::fs::read_to_string("/proc/self/status").expect("Linux has it");
        let line = status.lines().find_map(|line| line.strip_prefix(which));
        let kib = line.and_then(|line| line.trim().strip_suffix(" kB")?.parse::<u64>().ok());
        kib.expect("a number") * 1024
    }

    /// `open`, as many of `one` as fit into 1 MiB, and `close`.
    fn filled(open: &str, one: impl Fn(usize) -> String, close: &str) -> String {
        let most = usize::try_from(SCHEMA_MAX_BYTES).unwrap() - close.len();
        let mut text = String::with_capacity(most + close.len());
        text.push_str(open);
        for number in 0.. {
            let one = one(number);
            if text.len() + one.len() + 1 > most {
                break;
            }
            if number > 0 {
                text.push(',');
            }
            text.push_str(&one);
        }
        text + close
    }

    fn all_of(one: &str) -> String {
        filled(r#"{"allOf":["#, |_| one.to_owned(), "]}")
    }

    /// Schemas in one another, each in the keyword of the one around it.
    fn deep(word: &str, levels: usize) -> String {
        let open = format!(r#"{{"{word}":"#).repeat(levels);
        format!("{open}true{}", "}".repeat(levels))
    }

    fn properties(count: usize) -> String {
        let names: Vec<String> = (0..count).map(|n| format!(r#""{n:x}":true"#)).collect();
        let names = names.join(",");
        format!(r##"{{"properties":{{{names}}},"items":{{"$ref":"#/properties/a"}}}}"##)
    }

    fn definitions(one: &str) -> String {
        filled(r#"{"$defs":{"#, |n| format!(r#""{n:x}":{one}"#), "}}")
    }

    /// A name, and what makes the text.
    type Shape = (&'static str, fn() -> String);

    /// Texts of 1 MiB that take much memory in one way each.
    const SHAPES: [Shape; 51] = [
        ("empty objects", || all_of("{}")),
        ("true", || all_of("true")),
        ("minLength", || all_of(r#"{"minLength":1}"#)),
        ("minimum", || all_of(r#"{"minimum":1}"#)),
        ("multipleOf", || all_of(r#"{"multipleOf":1}"#)),
        ("minItems", || all_of(r#"{"minItems":1}"#)),
        ("maxProperties", || all_of(r#"{"maxProperties":1}"#)),
        ("required", || all_of(r#"{"required":["a"]}"#)),
        ("needs", || all_of(r#"{"dependentRequired":{"a":["b"]}}"#)),
        ("properties", || all_of(r#"{"properties":{"a":{}}}"#)),
        ("no properties", || all_of(r#"{"properties":{}}"#)),
        ("schemas", || all_of(r#"{"dependentSchemas":{"a":{}}}"#)),
        ("not", || all_of(r#"{"not":{}}"#)),
        ("not in not", || all_of(r#"{"not":{"not":true}}"#)),
        ("references", || {
            filled(
                r#"{"x":true,"allOf":["#,
                |_| r##"{"$ref":"#/x"}"##.to_owned(),
                "]}",
            )
        }),
        ("anchors", || {
            filled(
                r#"{"allOf":["#,
                |n| format!(r#"{{"$dynamicAnchor":"{n:x}"}}"#),
                "]}",
            )
        }),
        ("names", || {
            filled(r#"{"allOf":["#, |n| format!(r#"{{"$id":"{n:x}"}}"#), "]}")
        }),
        ("definitions", || definitions("{}")),
        ("definitions true", || definitions("true")),
        ("wide properties", || {
            filled(r#"{"properties":{"#, |n| format!(r#""{n:x}":{{}}"#), "}}")
        }),
        ("numbers in enum", || {
            filled(r#"{"enum":["#, |_| "1".to_owned(), "]}")
        }),
        ("lists in enum", || {
            filled(r#"{"enum":["#, |_| "[1]".to_owned(), "]}")
        }),
        ("deep lists in enum", || {
            let levels = 500_000;
            format!(
                r#"{{"enum":[{}{}]}}"#,
                "[".repeat(levels),
                "]".repeat(levels)
            )
        }),
        ("many enums", || all_of(r#"{"enum":[]}"#)),
        ("many const", || all_of(r#"{"const":1}"#)),
        ("texts in required", || {
            filled(r#"{"required":["#, |_| r#""""#.to_owned(), "]}")
        }),
        ("unknown", || filled(r#"{"x":["#, |_| "1".to_owned(), "]}")),
        ("all at once", || {
            all_of(
                r#"{"type":"object","required":["a"],"minLength":1,"minimum":1,"minItems":1,"not":{}}"#,
            )
        }),
        // A reference goes through each of the objects.
        ("small tables", || {
            let levels = 130_000;
            let deep = format!("{}true{}", r#"{"a":"#.repeat(levels), "}".repeat(levels));
            format!(r##"{{"$ref":"#/x{}","x":{deep}}}"##, "/a".repeat(levels))
        }),
        ("large tables", || {
            let one = r#"{"1":1,"2":1,"3":1,"4":1,"5":1,"6":1,"7":1,"8":1,"9":true}"#;
            filled(r#"{"x":["#, |_| one.to_owned(), "]") + ","
        }),
        ("if", || all_of(r#"{"if":true}"#)),
        ("properties true", || all_of(r#"{"properties":{"a":true}}"#)),
        ("ids with members", || {
            filled(
                r#"{"allOf":["#,
                |n| format!(r#"{{"$id":"{n:x}","not":{{}}}}"#),
                "]}",
            )
        }),
        // The way through each of these is as long as there are schemas.
        ("deep not", || super::below(130_000, "true")),
        ("deep lists", || {
            let levels = 80_000;
            let ends = "]}".repeat(levels);
            format!("{}true{ends}", r#"{"allOf":["#.repeat(levels))
        }),
        ("a chain of references", || {
            let step = |n| format!(r##""{n:x}":{{"$ref":"#/$defs/{:x}"}}"##, n + 1);
            let steps: Vec<String> = (0..30_000).map(step).collect();
            let last = steps.len();
            format!(r#"{{"$defs":{{{},"{last:x}":true}}}}"#, steps.join(","))
        }),
        ("deep additionalProperties", || {
            deep("additionalProperties", 41_000)
        }),
        ("deep propertyNames", || deep("propertyNames", 55_000)),
        ("deep items", || deep("items", 95_000)),
        ("deep if", || deep("if", 130_000)),
        // So many names that a map has just doubled, and a table for a reference beside it.
        ("28,673 names and a reference", || properties(28_673)),
        ("57,345 names and a reference", || properties(57_345)),
        ("40,000 anchors", || {
            let one = |n| format!(r#"{{"$dynamicAnchor":"{n:x}"}}"#);
            let all: Vec<String> = (0..40_000).map(one).collect();
            format!(
                r##"{{"allOf":[{},{{"$dynamicRef":"#a"}}]}}"##,
                all.join(",")
            )
        }),
        ("28,673 names", || {
            let one = |n| format!(r#"{{"$id":"{n:x}","$anchor":"a"}}"#);
            let all: Vec<String> = (0..28_673).map(one).collect();
            format!(r#"{{"allOf":[{}]}}"#, all.join(","))
        }),
        ("names and references in one", || {
            // Each object has 9 names, and a reference goes through it.
            let one = |n: usize| {
                let names: Vec<String> = (0..8).map(|m| format!(r#""{m}":true"#)).collect();
                let names = names.join(",");
                format!(r##"{{"properties":{{{names},"r":{{"$ref":"#/x/{n}/properties/0"}}}}}}"##)
            };
            let all: Vec<String> = (0..7_000).map(one).collect();
            format!(
                r##"{{"$ref":"#/x/0","x":[{}],"items":{{"$ref":"#/y"}},"y":{{"allOf":[{}]}}}}"##,
                all.join(","),
                (1..7_000)
                    .map(|n| format!(r##"{{"$ref":"#/x/{n}"}}"##))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        }),
        ("a path of slashes", || {
            format!(r#"{{"$id":"{}"}}"#, "/".repeat(1_048_000))
        }),
        ("a path of points", || {
            format!(r#"{{"$id":"{}"}}"#, "../".repeat(340_000))
        }),
        ("names in required", || {
            filled(r#"{"required":["#, |n| format!(r#""{n:x}""#), "]}")
        }),
        ("one long name", || {
            definitions(&format!(r#"{{"{}":1}}"#, "n".repeat(1_000)))
        }),
        ("long names", || {
            filled(
                r#"{"required":["#,
                |_| format!(r#""{}""#, "n".repeat(100)),
                "]}",
            )
        }),
        ("a long path", || {
            let path = "a/".repeat(500_000);
            format!(r#"{{"$id":"{path}"}}"#)
        }),
    ];

    fn shape(name: &str) -> String {
        let text = (SHAPES
            .iter()
            .find(|shape| shape.0 == name)
            .expect("a shape")
            .1)();
        if name != "large tables" {
            return text;
        }
        // Half of the room goes to references through each of the objects.
        let objects = filled_half(&text);
        let count = objects.matches("true").count();
        let references = (0..count).map(|n| format!(r##"{{"$ref":"#/x/{n}/9"}}"##));
        let references: Vec<String> = references.collect();
        format!(r#"{objects}],"allOf":[{}]}}"#, references.join(","))
    }

    /// The first two thirds of a list of objects, without its end.
    fn filled_half(text: &str) -> String {
        let end = text[..text.len() * 2 / 3].rfind("},").expect("an object") + 1;
        text[..end].to_owned()
    }

    /// Runs `test` of this file again in a process of its own, with one shape.
    fn alone(test: &str, shape: &str) {
        let program = std::env::current_exe().expect("a path");
        let mut command = Command::new(program);
        command
            .args([test, "--exact", "--nocapture"])
            .env(SHAPE, shape);
        let output = command.output().expect("it starts");
        let said = String::from_utf8_lossy(&output.stdout);
        let line = said.lines().find_map(|line| line.split_once("measured: "));
        println!("{shape}: {}", line.map_or("", |(_, line)| line));
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{shape}: {errors}");
    }

    #[test]
    fn an_outline_is_above_the_memory() {
        const NAME: &str = "memory::an_outline_is_above_the_memory";
        let Ok(name) = std::env::var(SHAPE) else {
            let run = |shapes: &[Shape]| {
                shapes.iter().for_each(|(name, _)| alone(NAME, name));
            };
            std::thread::scope(|scope| {
                for shapes in SHAPES.chunks(SHAPES.len().div_ceil(4)) {
                    scope.spawn(|| run(shapes));
                }
            });
            return;
        };
        let text = shape(&name);
        assert!(text.len() as u64 <= SCHEMA_MAX_BYTES, "{}", text.len());
        let Outline { patterns, values } = Schema::outline(&text).expect("it is JSON");
        assert_eq!(patterns.len(), 0);
        let mut room = values * SCHEMA_VALUE_BYTES;
        if LONG.contains(&name.as_str()) {
            room += text.len() as u64 * TEXT_BYTE;
        }
        let before = memory("VmRSS:");
        let start = Instant::now();
        let schema = Schema::read(&text);
        let time = start.elapsed();
        let most = memory("VmHWM:").saturating_sub(before);
        let kept = memory("VmRSS:").saturating_sub(before);
        assert!(schema.is_ok(), "{:?}", schema.err());
        black_box(&schema);
        let each = |bytes: u64| bytes / values;
        println!(
            "measured: {} values, most {} MB ({} each), kept {} MB ({} each), {time:?}",
            values,
            most / 1_000_000,
            each(most),
            kept / 1_000_000,
            each(kept),
        );
        assert!(most < room, "{name}: {most} bytes, and {room} were guessed");
    }

    /// 100 expressions that take long to compile, and those that would never end.
    #[test]
    fn an_outline_compiles_nothing() {
        const NAME: &str = "memory::an_outline_compiles_nothing";
        if std::env::var(SHAPE).is_err() {
            alone(NAME, "patterns");
            return;
        }
        let each = PATTERNS_BYTES / SCHEMA_PATTERNS_MAX;
        let pattern = r"\pL{50}\W{9}"
            .repeat(each)
            .get(..12 * (each / 12))
            .unwrap()
            .to_owned();
        let one = serde_json::json!({ "pattern": pattern }).to_string();
        let named = serde_json::json!({ "patternProperties": { &pattern: true } }).to_string();
        let mut all = vec![one; SCHEMA_PATTERNS_MAX - 1];
        all.push(named);
        let text = format!(r#"{{"allOf":[{}]}}"#, all.join(","));
        let before = memory("VmRSS:");
        let outline = Schema::outline(&text).expect("it is JSON");
        let added = memory("VmHWM:").saturating_sub(before);
        assert_eq!(outline.patterns, vec![pattern; SCHEMA_PATTERNS_MAX]);
        assert!(added < 16 * MIB, "{added} bytes");
        println!("measured: {added} bytes");
    }

    #[test]
    fn a_pattern_is_not_built_before_its_length_is_known() {
        const NAME: &str = "memory::a_pattern_is_not_built_before_its_length_is_known";
        if std::env::var(SHAPE).is_err() {
            alone(NAME, "pattern");
            return;
        }
        let pattern = r"\W1".repeat(87_000);
        let text = serde_json::json!({ "pattern": pattern }).to_string();
        let before = memory("VmRSS:");
        let said = super::refusal(&text).expect("it is refused").1;
        let added = memory("VmHWM:").saturating_sub(before);
        assert!(said.ends_with("#/pattern is a regular expression that is too large"));
        assert!(added < 16 * MIB, "{added} bytes");
        println!("measured: {added} bytes");
    }
}
