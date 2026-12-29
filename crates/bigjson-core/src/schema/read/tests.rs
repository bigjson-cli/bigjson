//! What the tree holds of each keyword, and how much is looked at for it.

use serde_json::{Value, json};

use super::*;

fn tree(schema: &Value) -> Tree {
    tree_of(&schema.to_string())
}

fn tree_of(text: &str) -> Tree {
    read(text).unwrap_or_else(|error| panic!("{error}: {text:.200}"))
}

impl Tree {
    fn written(&self, at: ItemId) -> &str {
        std::str::from_utf8(self.json(at)).expect("it is text")
    }

    /// The `const` of a schema: the tests tell schemas apart by it.
    fn mark(&self, id: NodeId) -> &str {
        self.node(id).only.map_or("", |at| self.written(at))
    }
}

#[test]
fn a_schema_can_be_a_word() {
    for (text, is_never) in [("true", false), (" false\n", true), ("{}", false)] {
        let tree = tree_of(text);
        assert_eq!((tree.nodes.len(), tree.node(0).is_never), (1, is_never));
    }
}

#[test]
fn what_all_values_are_asked() {
    let text = r#"{"type":["null","integer","null"],"const":{"a":[1.50,"b"]},"enum":[2, "c",[3]]}"#;
    let tree = tree_of(text);
    let node = tree.node(0);
    let names: Vec<_> = Types::NAMES
        .into_iter()
        .filter(|name| node.types.has(name))
        .collect();
    assert_eq!(names, ["integer", "null"]);
    assert!(!node.types.has("text"));
    assert_eq!(tree.mark(0), r#"{"a":[1.50,"b"]}"#);
    let choices = node.choices.as_deref().expect("an `enum`");
    let written: Vec<_> = choices.iter().map(|&at| tree.written(at)).collect();
    assert_eq!(written, ["2", r#""c""#, "[3]"]);
    // Each number is there once, also those deep inside.
    assert_eq!(tree.numbers.len(), 3);
    for (at, number) in &tree.numbers {
        assert_eq!(*number, Number::written(tree.written(*at)));
        assert_eq!(tree.number(*at), Some(*number));
    }
    assert_eq!(tree.number(choices[1]), None);

    let empty = tree_of(r#"{"enum":[]}"#);
    assert_eq!(empty.node(0).choices.as_deref(), Some(&[][..]));
    assert!(empty.node(0).types.is_empty());
    assert!(tree_of("{}").node(0).choices.is_none());
}

/// References can lead into data, and into what is inside of that. Each level would keep all
/// numbers below it again: 500 levels around 200,000 numbers are 6 GB.
#[test]
fn a_number_is_kept_once() {
    let levels = 30;
    let data = r#"{"const":[7,"#.repeat(levels) + "1,2,3" + &"]}".repeat(levels);
    let leads = |level: usize| format!(r##"{{"$ref":"#/x{}"}}"##, "/const/1".repeat(level));
    let down: Vec<String> = (0..levels).map(leads).collect();
    let up: Vec<String> = down.iter().rev().cloned().collect();
    for ways in [down, up] {
        let tree = tree_of(&format!(r#"{{"allOf":[{}],"x":{data}}}"#, ways.join(",")));
        assert_eq!(tree.nodes.len(), 1 + 2 * levels);
        assert_eq!(tree.numbers.len(), levels + 3);
        for (at, item) in (0..).zip(tree.tape.items()) {
            let is_number = item.kind == ValueKind::Number;
            assert_eq!(tree.number(at).is_some(), is_number, "{at}");
        }
    }
}

#[test]
fn what_texts_and_numbers_are_asked() {
    let tree = tree_of(
        r#"{"format":"date","minLength":2e0,"maxLength":1e400,"pattern":"\u0061+",
            "exclusiveMaximum":4,"maximum":3.0,"exclusiveMinimum":2,"minimum":-1,"multipleOf":0.10}"#,
    );
    let texts = tree.node(0).texts.as_ref().expect("texts");
    assert_eq!(texts.format, TextFormat::named("date"));
    assert_eq!(
        (texts.min_length, texts.max_length),
        (Some(2), Some(9_007_199_254_740_991))
    );
    let pattern = texts.pattern.as_ref().expect("a pattern");
    assert_eq!(tree.written(pattern.at), r#""\u0061+""#);
    assert_eq!(format!("{:?}", pattern.pattern), "/a+/");
    let numbers = tree.node(0).numbers.as_ref().expect("numbers");
    let bounds = numbers.bounds.iter();
    let bounds: Vec<_> = bounds
        .map(|one| (one.side, tree.written(one.at), one.number))
        .collect();
    let number = Number::written;
    let sides = [
        (Side::Least, "-1", number("-1")),
        (Side::Above, "2", number("2")),
        (Side::Most, "3.0", number("3")),
        (Side::Below, "4", number("4")),
    ];
    assert_eq!(bounds, sides);
    let step = numbers.step.as_ref().expect("a step");
    assert_eq!(
        (tree.written(step.at), step.number),
        ("0.10", Decimal::written("0.10"))
    );

    // What is not known asks nothing.
    let other = tree_of(r#"{"format":"color","x":1}"#);
    let node = other.node(0);
    assert!(node.texts.is_none() && node.numbers.is_none());
    assert!(node.arrays.is_none() && node.objects.is_none() && node.joins.is_none());
}

#[test]
fn what_arrays_are_asked() {
    let tree = tree(&json!({
        "minItems": 1, "maxItems": 2, "uniqueItems": true, "prefixItems": [{"const": 1}, {"const": 2}],
        "items": {"const": 3}, "contains": {"const": 4}, "minContains": 5, "maxContains": 6,
    }));
    let arrays = tree.node(0).arrays.as_ref().expect("arrays");
    assert_eq!((arrays.min_items, arrays.max_items), (Some(1), Some(2)));
    assert_eq!(
        (arrays.min_contains, arrays.max_contains),
        (Some(5), Some(6))
    );
    assert!(arrays.are_unique);
    let first: Vec<_> = arrays.first.iter().map(|&id| tree.mark(id)).collect();
    assert_eq!(first, ["1", "2"]);
    let single = [arrays.items, arrays.contains].map(|id| tree.mark(id.expect("a schema")));
    assert_eq!(single, ["3", "4"]);
    let not_unique = tree_of(r#"{"uniqueItems":false}"#);
    assert!(
        !not_unique
            .node(0)
            .arrays
            .as_ref()
            .expect("arrays")
            .are_unique
    );
}

#[test]
fn what_objects_are_asked() {
    // Names that are there twice count once, with the last value, where that stands.
    let tree = tree_of(
        r#"{"minProperties":1,"maxProperties":2,"required":["b","a","b"],
            "dependentRequired":{"z":["y"],"c":["d","e"],"z":["x","w"]},
            "properties":{"a":{"const":0},"b":{"const":1},"\u0061":{"const":2}},
            "patternProperties":{"^z":{"const":0},"^c":{"const":3},"^z":{"const":4}},
            "additionalProperties":{"const":5},"propertyNames":{"const":6},
            "dependentSchemas":{"z":{"const":7},"c":{"const":8}}}"#,
    );
    let objects = tree.node(0).objects.as_ref().expect("objects");
    assert_eq!(
        (objects.min_properties, objects.max_properties),
        (Some(1), Some(2))
    );
    assert_eq!(*objects.required, ["b".into(), "a".into(), "b".into()]);
    let with = objects.required_with.iter();
    let with: Vec<_> = with
        .map(|(name, others)| (&**name, others.join(" ")))
        .collect();
    assert_eq!(with, [("c", "d e".to_owned()), ("z", "x w".to_owned())]);
    let properties = objects.properties.as_ref().expect("`properties`");
    assert_eq!(properties.len(), 2);
    assert_eq!(tree.mark(properties["a"]), "2");
    assert_eq!(tree.mark(properties["b"]), "1");
    let patterns = objects.patterns.iter();
    let patterns: Vec<_> = patterns
        .map(|(one, id)| {
            let name = tree.tape.name(&tree.text, one.at);
            assert_eq!(format!("{:?}", one.pattern), format!("/{name}/"));
            (name, tree.mark(*id))
        })
        .collect();
    assert_eq!(patterns, [("^c".into(), "3"), ("^z".into(), "4")]);
    let single = [objects.others, objects.names].map(|id| tree.mark(id.expect("a schema")));
    assert_eq!(single, ["5", "6"]);
    let schemas = objects.schemas.iter();
    let schemas: Vec<_> = schemas
        .map(|(name, id)| (&**name, tree.mark(*id)))
        .collect();
    assert_eq!(schemas, [("z", "7"), ("c", "8")]);
    assert_eq!(tree.nodes.len(), 1 + 2 + 2 + 2 + 2);
}

#[test]
fn what_joins_schemas() {
    let tree = tree(&json!({
        "allOf": [{"const": 1}, {"const": 2}], "anyOf": [{"const": 3}], "oneOf": [{"const": 4}],
        "not": {"const": 5}, "if": {"const": 6}, "then": {"const": 7}, "else": {"const": 8},
        "unevaluatedItems": {"const": 9}, "unevaluatedProperties": {"const": 10},
        "$ref": "#/$defs/a", "$dynamicRef": "#/$defs/b",
        "$defs": {"a": {"const": 11}, "b": {"const": 12}},
    }));
    let joins = tree.node(0).joins.as_ref().expect("joins");
    let marks = |ids: &[NodeId]| ids.iter().map(|&id| tree.mark(id)).collect::<Vec<_>>();
    assert_eq!(marks(&joins.all), ["1", "2"]);
    assert_eq!(marks(&joins.any), ["3"]);
    assert_eq!(marks(&joins.one), ["4"]);
    let when = joins.when.expect("an `if`");
    assert_eq!(
        marks(&[when.test, when.then.unwrap(), when.otherwise.unwrap()]),
        ["6", "7", "8"]
    );
    let dynamic = joins.dynamic.expect("a `$dynamicRef`");
    assert_eq!(dynamic.name, None);
    let single = [
        joins.not,
        joins.other_items,
        joins.other_members,
        joins.to,
        Some(dynamic.to),
    ];
    assert_eq!(
        marks(&single.map(Option::unwrap)),
        ["5", "9", "10", "11", "12"]
    );
    // One place is one node.
    assert_eq!(tree.nodes.len(), 13);
    // `then` alone asks nothing.
    assert!(tree_of(r#"{"then":{},"else":{}}"#).node(0).joins.is_none());
}

/// Views on several threads share one.
#[test]
fn a_schema_goes_to_other_threads() {
    fn is_shared<T: Send + Sync>() {}
    is_shared::<crate::schema::Schema>();
}

/// The outermost resource on the way is found by two numbers.
#[test]
fn dynamic_anchors_are_found_by_resource() {
    let tree = tree(&json!({
        "$id": "https://example.com/root.json",
        "$dynamicAnchor": "a", "const": 0, "$ref": "list.json",
        "$defs": {
            "list": {"$id": "list.json", "items": {"$dynamicRef": "#a"},
                "$defs": {"x": {"$dynamicAnchor": "a", "const": 1}, "y": {"$dynamicAnchor": "b"}}},
            "plain": {"$id": "plain.json", "$anchor": "a", "const": 2, "items": {"$dynamicRef": "#a"}},
            // The dynamic one counts, though another stands before it.
            "both": {"$id": "both.json", "items": {"$dynamicRef": "#a"},
                "$defs": {"x": {"$anchor": "a", "const": 3}, "y": {"$dynamicAnchor": "a", "const": 4}}},
        },
    }));
    let list = tree
        .node(0)
        .joins
        .as_ref()
        .and_then(|joins| joins.to)
        .expect("a `$ref`");
    let dynamic = |id: NodeId| {
        let items = tree
            .node(id)
            .arrays
            .as_ref()
            .and_then(|arrays| arrays.items);
        let joins = tree.node(items.expect("items")).joins.as_ref();
        joins
            .and_then(|joins| joins.dynamic)
            .expect("a `$dynamicRef`")
    };
    let one = dynamic(list);
    assert_eq!(tree.mark(one.to), "1");
    let name = one.name.expect("a dynamic name");
    let resource = tree.node(list).resource;
    assert_ne!(resource, 0);
    assert_eq!(tree.dynamic(resource, name), Some(one.to));
    assert_eq!(tree.dynamic(0, name), Some(0));
    let by_mark = |mark: &str| {
        let ids = 0..NodeId::try_from(tree.nodes.len()).unwrap();
        ids.into_iter()
            .find(|&id| tree.mark(id) == mark)
            .expect("it is there")
    };
    let plain = by_mark("2");
    assert_eq!(
        dynamic(plain),
        Dynamic {
            to: plain,
            name: None
        }
    );
    assert_eq!(tree.dynamic(tree.node(plain).resource, name), None);
    let both = tree.node(by_mark("4")).resource;
    let both = (0..)
        .find(|&id| tree.node(id).resource == both)
        .expect("its root");
    assert_eq!(
        dynamic(both),
        Dynamic {
            to: by_mark("4"),
            name: Some(name)
        }
    );
    // `$ref` takes the first one, whatever it is.
    let first = tree_of(
        r##"{"$ref":"#a","allOf":[{"$anchor":"a","const":1},{"$dynamicAnchor":"a","const":2}]}"##,
    );
    let joins = first.node(0).joins.as_ref().expect("joins");
    assert_eq!(first.mark(joins.to.expect("a `$ref`")), "1");
}

/// The lookups are counted, so that no time decides.
#[test]
fn many_references_are_read_in_bounded_time() {
    let references = |place: &str| vec![format!(r##"{{"$ref":"#/{place}"}}"##); 20_000].join(",");
    let names: Vec<String> = (0..35_000).map(|n| format!(r#""n{n}":true"#)).collect();
    let by_name = format!(
        r#"{{"$defs":{{{}}},"allOf":[{}]}}"#,
        names.join(","),
        references("$defs/n34999")
    );
    let by_position = format!(
        r#"{{"x":[{}],"allOf":[{}]}}"#,
        vec!["true"; 100_000].join(","),
        references("x/99999")
    );
    // The largest that is gone through each time.
    let small = format!(
        r#"{{"x":[{}],"allOf":[{}]}}"#,
        ["true"; 8].join(","),
        references("x/7")
    );
    for text in [by_name, by_position, small] {
        LOOKUPS.set(0);
        let tree = tree_of(&text);
        let (lookups, values) = (LOOKUPS.get(), tree.tape.len());
        assert!(lookups >= 20_000, "{lookups}");
        assert!(lookups <= 10 * values, "{lookups} for {values} values");
    }
}

/// Names that are resolved against a long one do not copy it: 30,000 times 500 KB would
/// be 15 GB.
#[test]
fn names_below_a_long_one_are_short_work() {
    let inner: Vec<String> = (0..30_000).map(|n| format!(r#"{{"$id":"{n}"}}"#)).collect();
    let last = r#"{"$ref":"29999","const":1}"#;
    for (long, last) in [
        ("a".repeat(500_000) + "/", last),
        ("a/".repeat(250_000), last),
    ] {
        let text = format!(
            r#"{{"$id":"x:{long}","allOf":[{},{last}]}}"#,
            inner.join(",")
        );
        assert_eq!(tree_of(&text).nodes.len(), 30_002);
    }
}

#[test]
fn a_name_in_a_message_is_cut() {
    let cut = |name: &str| short_name(name);
    let long = |count: usize| "é".repeat(count);
    assert_eq!(cut(&long(58)), format!("\"{}\"", long(58)));
    assert_eq!(cut(&long(59)), format!("\"{}…", long(59)));
    assert_eq!(cut(&long(1_000)), format!("\"{}…", long(59)));
    // Never inside an escape.
    assert_eq!(cut(&(long(57) + "\"")), format!("\"{}\\\"…", long(57)));
    assert_eq!(cut(&(long(58) + "\"")), format!("\"{}…", long(58)));
    assert_eq!(
        cut(&(long(53) + "\u{1}b")),
        format!("\"{}\\u0001…", long(53))
    );
    assert_eq!(cut(&(long(54) + "\u{1}b")), format!("\"{}…", long(54)));
    assert_eq!(cut("a\nb\u{1f}\\"), r#""a\nb\u001f\\""#);
    // A character behind the last place counts as one, whatever it becomes in quotes.
    assert_eq!(cut(&(long(56) + "\\\\")), format!("\"{}\\\\…", long(56)));
}

#[test]
fn percents_are_read_as_bytes() {
    let cases = [
        ("a%20b", "a b"),
        ("%C3%A9", "é"),
        ("%c3%a9", "é"),
        ("%", "%"),
        ("%2", "%2"),
        ("%2G", "%2G"),
        ("%+1", "%+1"),
        ("%%41", "%A"),
        ("%FF", "\u{fffd}"),
        ("é%41", "éA"),
    ];
    for (text, decoded) in cases {
        assert_eq!(without_percents(text), decoded, "{text}");
    }
}

/// An outline names each expression that is compiled, and those that are only data.
#[test]
fn an_outline_has_what_is_compiled() {
    let text = r#"{"pattern":"a","\u0070attern":"b\n","patternProperties":{"c":{"pattern":"d"}},
        "enum":[{"pattern":"e"}],"properties":{"pattern":{"pattern":5}}}"#;
    let found = outline(text).expect("it is JSON");
    assert_eq!(found.patterns, ["a", "b\n", "c", "d", "e"]);
    assert_eq!(found.values, 12);
    // One that is too long is refused before it is compiled.
    let longest = "a".repeat(usize::try_from(SCHEMA_PATTERN_MAX_BYTES).unwrap());
    let text = format!(r#"{{"pattern":"{longest}","patternProperties":{{"{longest}a":{{}}}}}}"#);
    assert_eq!(outline(&text).expect("it is JSON").patterns, [longest]);
    assert!(matches!(outline("{"), Err(SchemaError::NotJson { .. })));
}
