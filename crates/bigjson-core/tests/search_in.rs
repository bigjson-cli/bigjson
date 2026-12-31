//! The search of the page in one value of each record.

use bigjson_core::cond::{
    Condition, Content, Highlight, Link, MetaField, SearchIn, Subject, TextSpan, compile_chain,
};
use bigjson_core::error::ErrorCode;
use bigjson_core::limits::TESTED_RECORD_MAX_BYTES;
use bigjson_core::truth::Truth;
use proptest::prelude::*;
use proptest::sample::select;

const LARGE: Content<'_> = Content::TooLarge {
    bytes: TESTED_RECORD_MAX_BYTES + 1,
};

fn filter(text: &str) -> Link<'_> {
    Link {
        text,
        is_rest: false,
        is_search: false,
        search_in: None,
    }
}

fn at<'a>(path: &'a str, text: &'a str) -> Link<'a> {
    Link {
        is_search: true,
        search_in: Some(SearchIn::Path(path)),
        ..filter(text)
    }
}

fn of_key<'a>(key: &'a str, text: &'a str) -> Link<'a> {
    Link {
        search_in: Some(SearchIn::Key(key)),
        ..at("", text)
    }
}

fn chain(links: &[Link<'_>]) -> Condition {
    compile_chain(links).unwrap_or_else(|error| panic!("{links:?}: {error}"))
}

fn test(links: &[Link<'_>], key: Option<&str>, content: Content<'_>) -> Truth {
    let condition = chain(links);
    let truth = condition.test(&Subject {
        content,
        number: Some(1),
        key,
    });
    if let Content::Text(text) = content {
        assert!(!(condition.cannot_match(text) && truth == Truth::True));
    }
    truth
}

fn is_found(links: &[Link<'_>], record: &str) -> bool {
    test(links, None, Content::Text(record.as_bytes())).is_true()
}

#[test]
fn only_the_value_at_the_path_is_searched() {
    for (path, text, record, expected) in [
        ("colour", "RED", r#"{"colour":"dark red"}"#, true),
        ("colour", "red", r#"{"colour":"blue","title":"red"}"#, false),
        // Its own name does not count, and a longer one is another field.
        ("colour", "colour", r#"{"colour":"red"}"#, false),
        ("colour", "red", r#"{"colours":"red"}"#, false),
        (
            "stock.berlin",
            "12",
            r#"{"stock":{"berlin":5123,"rome":7}}"#,
            true,
        ),
        (
            "stock.berlin",
            "7",
            r#"{"stock":{"berlin":5123,"rome":7}}"#,
            false,
        ),
        (r#"."a.b""#, "x", r#"{"a.b":"x"}"#, true),
        ("tags[0]", "x", r#"{"tags":["x","y"]}"#, true),
        ("tags[0]", "y", r#"{"tags":["x","y"]}"#, false),
        ("tags[-1]", "y", r#"{"tags":["x","y"]}"#, true),
        // Any item.
        (
            "items[*].title",
            "cup",
            r#"{"items":[{"title":"a"},{"title":"Cup"}]}"#,
            true,
        ),
        (
            "items[*].title",
            "cup",
            r#"{"items":[{"title":"a"},{"name":"cup"}]}"#,
            false,
        ),
        ("items[*].title", "cup", r#"{"items":[]}"#, false),
        ("items[*]", "title", r#"{"items":[{"title":"a"}]}"#, true),
        // No match goes from one item into the next.
        ("items[*]", "1,2", r#"{"items":[1,2]}"#, false),
        ("items", "1,2", r#"{"items":[1,2]}"#, true),
        // A list and an object as a whole, with the names inside.
        ("a", "BERLIN", r#"{"a":{"berlin":1}}"#, true),
        ("a", "two", r#"{"a":["one",["two"]]}"#, true),
        ("a", "\"b\": 1", r#"{"a":{"b": 1}}"#, true),
        // Every other value, as it is written.
        ("a", "1.50", r#"{"a":1.50}"#, true),
        ("a", "1E3", r#"{"a":1e3}"#, true),
        ("a", "nul", r#"{"a":null}"#, true),
        ("a", "TRUE", r#"{"a":true}"#, true),
        ("a", "\"red\"", r#"{"a":"red"}"#, true),
        // No value.
        ("a", "null", r#"{"b":null}"#, false),
        ("a.b", "x", r#"{"a":"x"}"#, false),
        ("a", "x", r#""x""#, false),
        // The record itself.
        (".", "x", r#""x""#, true),
        (".[1]", "x", r#"["a","x"]"#, true),
        // The last one of a name counts, as in a filter.
        ("a", "old", r#"{"a":"old","a":"new"}"#, false),
        ("a", "new", r#"{"a":"old","a":"new"}"#, true),
        // No condition, and no regular expression.
        ("a", "b.d", r#"{"a":"bcd"}"#, false),
        ("a", " x", r#"{"a":"y x"}"#, true),
        ("a", " x", r#"{"a":"yx"}"#, false),
    ] {
        let found = is_found(&[at(path, text)], record);
        assert_eq!(found, expected, "{text:?} in {path} of {record}");
    }
}

#[test]
fn escapes_count_both_ways() {
    for (path, text, record, expected) in [
        ("a", "É", r#"{"a":"caf\u00e9"}"#, true),
        ("a", r"\U00E9", r#"{"a":"caf\u00e9"}"#, true),
        ("a", "a\nb", r#"{"a":"a\nb"}"#, true),
        ("a", r"a\nb", r#"{"a":"a\nb"}"#, true),
        ("a", "say \"hi\"", r#"{"a":"say \"hi\""}"#, true),
        ("a", "😀", r#"{"a":"\ud83d\ude00"}"#, true),
        ("a", "é", r#"{"a":{"\u00e9":1}}"#, true),
        ("a", "é", r#"{"a":"x","b":"\u00e9"}"#, false),
        // An escape anywhere else hides nothing.
        ("a", "x", r#"{"b":"\n","a":"X"}"#, true),
        // The name of the field has the escape.
        ("é", "x", r#"{"\u00e9":"x"}"#, true),
    ] {
        let found = is_found(&[at(path, text)], record);
        assert_eq!(found, expected, "{text:?} in {path} of {record}");
    }
}

#[test]
fn a_record_that_cannot_be_read() {
    for broken in [
        &br#"{"a":"red""#[..],
        br#"{"a":"red"} x"#,
        b"red",
        b"",
        b"{\"a\":\"red\xff\"}",
    ] {
        let content = Content::Text(broken);
        for link in [at("a", "red"), at(".", "red"), of_key("k", "red")] {
            let truth = test(&[link], Some("k"), content);
            assert!(!truth.is_true(), "{link:?}: {}", broken.escape_ascii());
        }
    }
    let truth = |links: &[Link<'_>]| test(links, Some("k"), LARGE);
    assert_eq!(truth(&[at("a", "x")]), Truth::Unknown);
    assert_eq!(truth(&[at("a", "x"), filter("$line == 1")]), Truth::Unknown);
    assert_eq!(truth(&[at("a", "x"), filter("$line == 2")]), Truth::False);
    assert_eq!(truth(&[of_key("k", "x")]), Truth::Unknown);
    // Another member is none, whatever its value is.
    assert_eq!(truth(&[of_key("other", "x")]), Truth::False);
}

#[test]
fn one_member_by_its_key() {
    for (key, text, name, value, expected) in [
        ("meta", "red", Some("meta"), r#"{"a":"Red"}"#, true),
        ("meta", "red", Some("other"), r#"{"a":"red"}"#, false),
        ("meta", "red", Some("Meta"), r#""red""#, false),
        // Only in the value.
        ("meta", "meta", Some("meta"), "1", false),
        ("meta", "12", Some("meta"), "123", true),
        ("a.b", "x", Some("a.b"), r#""x""#, true),
        ("", "x", Some(""), r#""x""#, true),
        ("é", "É", Some("é"), r#""\u00e9""#, true),
        // An item of a list has no key.
        ("meta", "x", None, r#""x""#, false),
        ("", "x", None, r#""x""#, false),
    ] {
        let content = Content::Text(value.as_bytes());
        let found = test(&[of_key(key, text)], name, content).is_true();
        assert_eq!(found, expected, "{text:?} of {key:?}: {name:?} {value}");
    }
    // A path is one of the value, and the key does not matter for it.
    let member = Content::Text(br#"{"a":"x","b":1}"#);
    assert_eq!(test(&[at("a", "x")], Some("k"), member), Truth::True);
    assert_eq!(test(&[at("b", "k")], Some("k"), member), Truth::False);
}

#[test]
fn beside_other_links() {
    let record = r#"{"a":"red","b":"blue","n":5}"#;
    let whole = |text| Link {
        search_in: None,
        ..at("", text)
    };
    for (links, expected) in [
        (&[at("a", "red"), filter("n == 5")][..], true),
        (&[filter("n == 5"), at("a", "red")], true),
        (&[at("a", "red"), filter("n == 6")], false),
        (&[at("a", "blue"), filter("n == 5")], false),
        (&[at("a", "red"), at("b", "BLUE")], true),
        (&[at("a", "red"), at("b", "red")], false),
        (&[whole("blue"), at("a", "red")], true),
        (&[at("a", "blue"), whole("blue")], false),
    ] {
        assert_eq!(is_found(links, record), expected, "{links:?}");
    }
    let marks = chain(&[at("a", "red"), whole("b"), filter("n > 1")]);
    let text = |text: &str| Highlight::Text {
        text: text.to_owned(),
        ignore_case: true,
    };
    assert_eq!(marks.highlights(), [text("red"), text("b")]);
}

#[test]
fn what_it_reads() {
    let reads = |link| {
        let condition = chain(&[link]);
        let reads = condition.reads();
        let fields = reads.fields.iter().map(ToString::to_string);
        (fields.collect::<Vec<_>>(), reads.meta.clone())
    };
    assert_eq!(reads(at("a.b", "x")), (vec!["a.b".to_owned()], vec![]));
    assert_eq!(
        reads(of_key("a", "x")),
        (vec![".".to_owned()], vec![MetaField::Key])
    );
}

#[test]
fn a_path_that_cannot_be_read() {
    for path in [
        "",
        " ",
        "a ==",
        "a == 1",
        "\"x\"",
        "$key",
        "$record.a",
        "len(a)",
        "a and b",
    ] {
        let error = compile_chain(&[filter("n == 5"), at(path, "x")]).err();
        let error = error.unwrap_or_else(|| panic!("{path:?} is read"));
        assert_eq!(error.link, 1, "{path:?}");
        assert_eq!(error.error.code(), ErrorCode::Filter, "{path:?}");
        let end = path.len();
        assert_eq!(error.error.span(), TextSpan { start: 0, end }, "{path:?}");
    }
    // Any name is a key.
    chain(&[of_key("a ==", "x")]);
    // It is of the search alone.
    let odd = Link {
        is_search: false,
        ..at("a ==", "n == 5")
    };
    assert!(is_found(&[odd], r#"{"n":5}"#));
}

proptest! {
    /// Whatever is around the value, the search finds what it finds in the value alone.
    #[test]
    fn it_is_the_search_of_the_value(
        value in select(vec![
            r#""red""#, r#""r\u0065d""#, "5", "null", r#"{"red":[1]}"#, r#"["Red","\n"]"#, r#""""#,
        ]),
        other in select(vec!["1", r#""red""#, r#""\n""#, r#"{"a":"red"}"#]),
        text in select(vec!["red", "RED", "\n", "5", "nul", "1", "\"", "a", "e"]),
        is_first in any::<bool>(),
    ) {
        let record = if is_first {
            format!(r#"{{"a": {value} ,"b":{other}}}"#)
        } else {
            format!(r#"{{"b":{other}, "a" :{value}}}"#)
        };
        let alone = [Link { search_in: None, ..at("", text) }];
        prop_assert_eq!(is_found(&[at("a", text)], &record), is_found(&alone, value));
    }
}
