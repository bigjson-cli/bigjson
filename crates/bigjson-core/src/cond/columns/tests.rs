use bigjson_text::filters;

use super::chunks::{Asked, TestChunk};
use super::sets::Sets;
use super::{Plan, field_path};
use crate::cancel::Cancel;
use crate::column::Column;
use crate::cond::facts::facts;
use crate::cond::lexer::tokens;
use crate::cond::needs::Needs;
use crate::cond::outside::{Core, Outside as _};
use crate::cond::parser::{Around, parse_within};
use crate::cond::program::program;
use crate::cond::tree::Tree;
use crate::cond::{Condition, ConditionError, compile, parse};
use crate::error::Error;
use crate::path::{FieldPath, FieldStep};
use crate::truth::Truth;

fn condition(text: &str) -> Condition {
    compile(text).unwrap_or_else(|error| panic!("{text}: {error}"))
}

/// The rest of a condition, as a stage has it.
fn rest_of(text: &str) -> Condition {
    let tree = parse::<Core>(text).unwrap_or_else(|error| panic!("{text}: {error}"));
    made_of(&Tree::Rest(Box::new(tree)))
}

fn made_of(tree: &Tree) -> Condition {
    let (reads, highlights) = facts(tree);
    Condition {
        program: program::<Core>(tree),
        reads,
        highlights,
        needs: Needs::new(tree),
    }
}

/// The paths of some fields, separated by spaces.
fn fields(texts: &str) -> Vec<FieldPath> {
    let paths = texts.split(' ').map(field_path);
    paths.map(|path| path.expect("it is a path")).collect()
}

/// The fields that serve a condition, by their places.
fn served(text: &str, by: &str) -> Option<Vec<usize>> {
    let plan = condition(text).plan(&fields(by));
    plan.as_ref().map(Plan::fields).map(<[_]>::to_vec)
}

#[test]
fn what_an_index_serves() {
    for (text, field) in [
        ("level == \"a\"", 0),
        ("level matches /a/", 0),
        ("any(tags, . == \"a\")", 1),
        ("user.id is uuid", 2),
        ("tags[-1] == \"a\"", 1),
        ("len(user) > 2", 2),
        ("tags[*] == \"a\"", 1),
        ("tags[0] == \"a\"", 1),
        ("any(tags, \"a\")", 1),
        ("any(tags, $line > 5 and $valid)", 1),
        ("level == $bytes", 0),
        ("(level == \"a\") == true", 0),
        ("1 == 2 or -(level + 1) in [3]", 0),
        ("not missing(user.a.b[3][*].c)", 2),
        ("level", 0),
        ("$record.level == \"a\"", 0),
        ("sum(tags, . + $index) > 1", 1),
        ("any(user, $name == \"a\")", 2),
        ("json(level).a == 1", 0),
        ("any(json(level), b == 1)", 0),
        ("text(level) == \"1\"", 0),
        ("any(tags, . == $record.tags[0])", 1),
        // Only the record inside of the call is read.
        ("any(text(5), . == $record.user)", 2),
    ] {
        assert_eq!(served(text, "level tags user"), Some(vec![field]), "{text}");
    }
    let of_record = "any(tags, . == $record.level) or sum(tags, len($record.user)) > 1";
    assert_eq!(served(of_record, "level tags user"), Some(vec![0, 1, 2]));
    let both = served("user.id == 1 and $line > 3 or level", "level tags user");
    assert_eq!(both, Some(vec![0, 2]), "going up");
}

#[test]
fn what_no_index_serves() {
    for text in [
        "\"a\"",
        "/a/",
        "$raw contains \"a\"",
        "msg == \"a\"",
        ". == 1",
        "$line > 5",
        "$key == \"a\"",
        "$valid",
        "1 == 1",
        "Level == 1",
        "levels == 1",
        "users.id == 1",
        "level == $key",
        "level == $raw",
        "any(tags, $raw contains \"a\")",
        "any(tags, $key == \"a\")",
        // `$record` inside of a call is the record, and not the item.
        "any(tags, . == $record.msg)",
        "sum(tags, $record.msg) == 1",
        "any(tags, any(., . == $record.msg))",
        "any(tags, len($record) == 1)",
        "json($raw).level == 1",
        "any(tags, json($record.msg).level == 1)",
        "(\"a\") == true and (level == 1 and \"a\") == true",
    ] {
        assert_eq!(served(text, "level tags user"), None, "{text}");
    }
    assert!(condition("level == 1").plan(&[]).is_none());
    // Fields that lead to no single value of a record.
    let each = FieldPath(vec![FieldStep::Key("a".to_owned()), FieldStep::Each]);
    let last = FieldPath(vec![
        FieldStep::Key("a".to_owned()),
        FieldStep::Position(-1),
    ]);
    assert!(
        condition("a[*] == 1 or a[-1] == 1")
            .plan(&[each, last])
            .is_none()
    );
}

/// A condition inside of a query can read a name, of which no index knows anything.
#[test]
fn a_name_of_a_query_is_no_field() {
    let served = |text: &str| {
        let around = Around {
            names: &["r"],
            ..Around::default()
        };
        let end = (text.len(), text.len());
        let tree = parse_within(text, &tokens(text), end, around, Core::DAY_EXISTS);
        let tree = tree.unwrap_or_else(|mistake| panic!("{text}: {}", mistake.message));
        super::plan::plan(&program::<Core>(&tree), &fields("a r")).map(|plan| plan.fields)
    };
    assert_eq!(served("a == .r"), Some(vec![0, 1]));
    for text in ["a == r", "a == r.r", "any(a, . == r.r)"] {
        assert_eq!(served(text), None, "{text}");
    }
}

#[test]
fn a_part_is_enough() {
    for text in [
        "level == \"a\" and msg == \"b\"",
        "level == \"a\" or msg == \"b\"",
        "not (\"x\" or not (level == \"a\"))",
    ] {
        assert_eq!(served(text, "tags level"), Some(vec![1]), "{text}");
    }
    assert_eq!(
        served("level == tags and tags == msg", "tags level msg"),
        Some(vec![0, 1, 2])
    );
    // Only what a test can be answered from.
    assert_eq!(
        served("level == 1 and tags == msg", "tags level"),
        Some(vec![1])
    );
}

#[test]
fn two_fields_in_one_test() {
    assert_eq!(served("a < b", "a b"), Some(vec![0, 1]));
    assert_eq!(served("a < b", "a c"), None);
    assert_eq!(served("a < b", "c b"), None);
    assert_eq!(
        served("any(a, . == 1 or $line == 1) == b.c", "b a"),
        Some(vec![0, 1])
    );
}

#[test]
fn the_longest_field_wins() {
    for (by, place) in [
        ("user user.id user.i", 1),
        ("user.id user.i user", 0),
        ("user.i user user.id", 2),
        ("user.id.x user user.i", 1),
    ] {
        assert_eq!(served("user.id == 1", by), Some(vec![place]), "{by}");
    }
}

#[test]
fn a_path_is_read_as_the_field_list_writes_it() {
    let key = |name: &str| FieldStep::Key(name.to_owned());
    for (text, path) in [
        ("user.id", vec![key("user"), key("id")]),
        (
            "items[].price",
            vec![key("items"), FieldStep::Each, key("price")],
        ),
        (".\"user-agent\"", vec![key("user-agent")]),
        (
            "items[0][-1]",
            vec![
                key("items"),
                FieldStep::Position(0),
                FieldStep::Position(-1),
            ],
        ),
        (".and", vec![key("and")]),
        ("a.\"b c\".\"\"", vec![key("a"), key("b c"), key("")]),
        ("date-time", vec![key("date-time")]),
        (".", vec![]),
        // A path does not begin with a bracket: the dot is the record itself.
        (".[]", vec![FieldStep::Each]),
        (".[].id", vec![FieldStep::Each, key("id")]),
        (
            ".[][].\"b c\"",
            vec![FieldStep::Each, FieldStep::Each, key("b c")],
        ),
        (".[0].and", vec![FieldStep::Position(0), key("and")]),
        (".[-1]", vec![FieldStep::Position(-1)]),
    ] {
        let read = field_path(text).unwrap_or_else(|error| panic!("{text}: {error}"));
        assert_eq!(read, FieldPath(path), "{text}");
        let written = read.to_string();
        assert_eq!(field_path(&written), Ok(read), "{text}");
        if text != "date-time" {
            assert_eq!(written, text);
        }
    }
    assert_eq!(field_path(" a "), field_path("a"));
    assert_eq!(
        field_path(" a ").map(|path| path.to_string()),
        Ok("a".to_owned())
    );

    for text in [
        "a ==",
        "a b",
        "\"a\"",
        "",
        "  ",
        "(a)",
        "5",
        "and",
        "a.",
        "a[",
        "len(a)",
        "$line",
        "$record",
        "$record.a",
        "json(a).b",
        "a and b",
        "-a",
        "a[1.5]",
        "user-agent",
        "😀 é",
    ] {
        let error = field_path(text).expect_err(text);
        assert_eq!(
            error.to_string(),
            filters::EXPECTED_FIELD_PATH.to_string(),
            "{text}"
        );
        assert!(matches!(error, ConditionError::Syntax { .. }));
        let span = error.span();
        assert_eq!(
            (span.start, span.end),
            (0, text.encode_utf16().count()),
            "{text}"
        );
    }
}

// -------------------------------------------------------------------- deciding

/// The places of the records that match and of those that are open, after a
/// comparison of both with the full test.
fn decided(text: &str, chunk: &TestChunk) -> (Vec<usize>, Vec<usize>) {
    decided_by(&condition(text), text, chunk)
}

fn decided_by(condition: &Condition, text: &str, chunk: &TestChunk) -> (Vec<usize>, Vec<usize>) {
    let decided = chunk.decide(condition);
    let decided = decided.unwrap_or_else(|| panic!("{text}: no plan"));
    let decided = decided.unwrap_or_else(|error| panic!("{text}: {error}"));
    if let Some(mistake) = chunk.first_mistake(condition, &decided) {
        panic!("{text}: {mistake}");
    }
    let places = |bits: &[u64]| {
        let all = 0..chunk.len();
        all.filter(|at| bits[at / 64] >> (at % 64) & 1 == 1)
            .collect()
    };
    (places(&decided.matches), places(&decided.open))
}

#[test]
fn a_broken_record_is_unknown_and_not_missing() {
    let chunk = TestChunk::of(
        &["{}", "{\"a\":", "{\"a\":1}", "", "{\"a\":2}", "{\"a\":1}}"],
        "a",
    );
    for (text, matches) in [
        ("missing(a)", vec![0]),
        ("not (a == 1)", vec![0, 4]),
        ("a != 1", vec![0, 4]),
        ("not exists(a)", vec![0]),
        ("a not in [1]", vec![0, 4]),
        ("a > 0", vec![2, 4]),
        ("not (a > 0)", vec![0]),
        ("a == $line or missing(a)", vec![0]),
        ("not (a == 1 and $valid == true)", vec![0, 1, 3, 4, 5]),
        ("$valid == false or a == 1", vec![1, 2, 3, 5]),
        ("$valid == false and a != 1", vec![]),
        ("$bytes > 5 and not $valid or a == 5", vec![5]),
    ] {
        assert_eq!(decided(text, &chunk), (matches, vec![]), "{text}");
    }
    // What a search finds in a broken record, only that record can tell.
    assert_eq!(
        decided("a == 1 or \"a\"", &chunk),
        (vec![2], vec![0, 1, 3, 4, 5])
    );
}

/// What a call reads of the record comes from an index too, and never from the item.
#[test]
fn a_call_that_reads_the_record() {
    let texts = [
        r#"{"items":[{"owner":"x"},{"owner":"y"}],"user":"y"}"#,
        r#"{"items":[{"owner":"x","user":"x"}],"user":"z"}"#,
        r#"{"items":{"p":{"owner":"z"}},"user":"z"}"#,
        r#"{"items":[{"owner":null}]}"#,
        r#"{"items":[{"#,
    ];
    let same = "any(items, owner == $record.user)";
    let chunk = TestChunk::of(&texts, "items user");
    assert_eq!(decided(same, &chunk), (vec![0, 2], vec![]));
    let named = "any(items, $name == \"p\" and $record.user == \"z\")";
    assert_eq!(decided(named, &chunk), (vec![2], vec![]));
    let sum = "sum(items, len($record.user)) == 2 and $line > 0";
    assert_eq!(decided(sum, &chunk), (vec![0], vec![]));

    // One index alone cannot tell.
    for by in ["items", "user"] {
        let chunk = TestChunk::of(&texts, by);
        assert!(chunk.decide(&condition(same)).is_none(), "{by}");
        let or = format!("{same} or exists({by}.none)");
        assert_eq!(decided(&or, &chunk), (vec![], vec![0, 1, 2, 3]), "{by}");
    }
}

#[test]
fn an_unread_record_is_open() {
    let texts = [
        r#"{"level":"a"}"#,
        r#"{"level":"a"}"#,
        r#"{"level":"b"}"#,
        "{",
    ];
    let texts = texts.map(|text| text.as_bytes().to_vec()).to_vec();
    let chunk = TestChunk::new(texts, &[1], fields("level"));
    for (text, matches) in [
        ("level == \"a\"", vec![0]),
        ("level != \"a\"", vec![2]),
        ("level == \"gone\"", vec![]),
        ("$bytes > 5 and exists(level)", vec![0, 2]),
        ("$bytes > 5 or level == \"a\"", vec![0, 2]),
        ("$bytes < 5 and level == \"a\"", vec![]),
        ("$line == 102 or level == \"gone\"", vec![]),
    ] {
        assert_eq!(decided(text, &chunk), (matches, vec![1]), "{text}");
    }
}

/// A broken record is a sure match of a rest when the condition reads a field. One that
/// was not read stays open.
#[test]
fn a_rest_is_decided_from_columns() {
    let texts = [
        r#"{"level":"a"}"#,
        r#"{"level":"a"}"#,
        r#"{"level":"b"}"#,
        "{",
        "{}",
    ];
    let texts = texts.map(|text| text.as_bytes().to_vec()).to_vec();
    let chunk = TestChunk::new(texts, &[1], fields("level"));
    for (text, matches) in [
        ("level == \"a\"", vec![2, 3, 4]),
        ("level != \"a\"", vec![0, 3]),
        ("not (level == \"a\")", vec![0, 3]),
        ("level == \"gone\"", vec![0, 2, 3, 4]),
        ("$bytes > 5 and level == \"a\"", vec![2, 3, 4]),
        ("$valid == false or level == \"a\"", vec![2, 4]),
    ] {
        let found = decided_by(&rest_of(text), text, &chunk);
        assert_eq!(found, (matches, vec![1]), "{text}");
    }
    // Only a broken record itself can tell what a search finds in it.
    let text = "level == \"b\" or \"a\"";
    let found = decided_by(&rest_of(text), text, &chunk);
    assert_eq!(found, (vec![], vec![0, 1, 3, 4]));
}

/// A record without the text of a rest is in it. The links before it still tell.
#[test]
fn a_rest_lets_nothing_be_skipped() {
    let link = |text: &str| parse::<Core>(text).expect("it compiles");
    let rest = |text: &str| Tree::Rest(Box::new(link(text)));
    let is_skipped = |tree: &Tree, record: &str| made_of(tree).cannot_match(record.as_bytes());
    for record in [r#"{"a":"x"}"#, r#"{"a":"z"}"#, "{}", "", "no JSON"] {
        assert!(!is_skipped(&rest(r#"a == "x""#), record), "{record}");
    }
    let chain = Tree::And(vec![link(r#"a == "x""#), rest(r#"b == "y""#)]);
    assert!(is_skipped(&chain, r#"{"a":"z"}"#));
    assert!(!is_skipped(&chain, r#"{"a":"x"}"#));
    let chain = Tree::And(vec![rest(r#"a == "x""#), link(r#"b == "y""#)]);
    assert!(is_skipped(&chain, r#"{"a":"x"}"#));
    assert!(!is_skipped(&chain, r#"{"b":"y"}"#));
}

#[test]
fn false_is_not_unknown() {
    let texts = [
        "{\"a\":null}",
        "{\"a\":",
        "{\"a\":null,\"c\":1}",
        "{\"a\":\"ppp",
        "oops",
    ];
    let chunk = TestChunk::of(&texts, "a");
    let (matches, open) = decided("not (a[*].b and \"ppp\")", &chunk);
    assert_eq!((matches, open), (vec![0, 2], vec![1, 3, 4]));
    let (matches, open) = decided("not (not (a[*].b) or not \"ppp\")", &chunk);
    assert_eq!((matches, open), (vec![], vec![]), "unknown or false");
    let (matches, open) = decided("not (a[*].b or \"ppp\")", &chunk);
    assert_eq!((matches, open), (vec![], vec![0, 2]));

    // The same for the early end of `or`: every valid record is true on the left.
    let chunk = TestChunk::of(&["{\"a\":1}", "ppp", "oops", "{\"a\":2}"], "a");
    for text in ["exists(a) or \"ppp\"", "not (missing(a) and not \"ppp\")"] {
        assert_eq!(decided(text, &chunk), (vec![0, 3], vec![1, 2]), "{text}");
    }
}

#[test]
fn line_numbers_when_they_are_known() {
    let text = "$line % 2 == 1 and level == \"a\"";
    let texts = [
        r#"{"level":"a"}"#,
        r#"{"level":"a"}"#,
        r#"{"level":"b"}"#,
        "{",
        r#"{"level":"a"}"#,
    ];
    let mut chunk = TestChunk::of(&texts, "level");
    assert_eq!(decided(text, &chunk), (vec![0, 4], vec![]));
    let one = "level == \"a\" and $line in [102, 103]";
    assert_eq!(decided(one, &chunk), (vec![1], vec![]));
    let together = "(level == \"a\") == ($line > 102)";
    assert_eq!(decided(together, &chunk), (vec![4], vec![]));
    chunk.knows_number = false;
    assert_eq!(decided(text, &chunk), (vec![], vec![0, 1, 4]));
    assert_eq!(decided(together, &chunk), (vec![], vec![0, 1, 2, 4]));
    assert_eq!(
        decided("$line == 104 or level == \"b\"", &chunk),
        (vec![2], vec![0, 1, 3, 4])
    );
}

#[test]
fn a_summary_speaks_only_of_the_field_itself() {
    // Another record that keeps the summary from knowing nothing at all.
    for (field, value, other, text) in [
        ("tags", "[9]", "3", "tags[*] > 5"),
        ("tags", "[\"a\"]", "\"b\"", "tags[0] == \"a\""),
        ("user", r#"{"id":"x"}"#, "\"y\"", "user.id == \"x\""),
        ("level", "\"A\"", "\"B\"", "lower(level) == \"a\""),
        ("x", "\"abc\"", "1", "len(x) > 2"),
        ("x", "5", "1", "x + 1 > 5"),
        ("x", "\"5\"", "\"y\"", "number(x) == 5"),
        ("x", "5", "1", "text(x) == \"5\""),
        ("x", "\"5\"", "\"y\"", "json(x) == 5"),
        ("x", "\"{\\\"a\\\":5}\"", "\"y\"", "json(x).a == 5"),
        ("x", "[2,3]", "1", "sum(x, .) == 5"),
        (
            "ts",
            "\"2026-12-15T00:00Z\"",
            "\"2026-12-16\"",
            "ts in [2026-12-15]",
        ),
        (
            "ts",
            "\"2026-12-15T00:00Z\"",
            "\"2026-12-16\"",
            "ts == 2026-12-15",
        ),
        ("tags", "[9]", "3", "5 < tags[*]"),
        ("tags", "[9]", "3", "tags[-1] in [9]"),
        ("tags", "[9]", "3", "tags contains 9"),
        ("x", "-5", "1", "-x > 4"),
        ("x", "5", "\"5\"", "type(x) == \"number\""),
        ("x", "\"b\"", "\"c\"", "x > \"a\" and x < \"c\""),
        ("x", "[1]", "1", "not (x == 1) and (x == 1) == false"),
        ("user", r#"{"id":[{"a":7}]}"#, "2", "any(user.id, a == 7)"),
    ] {
        let record = |value: &str| format!("{{\"{field}\":{value}}}");
        let texts = [record(value), record(other), "{".to_owned()];
        let chunk = TestChunk::of(&texts.each_ref().map(|text| &text[..]), field);
        assert_eq!(decided(text, &chunk), (vec![0], vec![]), "{text}");
        assert!(chunk.asked().contains(&Asked::Column(0)), "{text}");
    }
}

#[test]
fn a_value_too_long_to_keep_is_never_decided() {
    let escaped = format!("\"{}\"", "\\u0061".repeat(200));
    let plain = format!("\"{}\"", "a".repeat(200));
    let digits = format!("1{}", "0".repeat(1_100));
    let date = "\"2026-12-15\"";
    let long_date = "\"2026-12-15T00:00:00.".to_owned() + &"0".repeat(1_100) + "Z\"";
    let equal = format!("x == {plain}");
    let listed = format!("x in [1, {plain}]");
    let differs = format!("x != {plain}");
    for (values, long, text, matches) in [
        (["\"b\"", "\"c\""], &escaped, &equal[..], vec![]),
        (["\"b\"", "\"c\""], &escaped, &listed, vec![]),
        (["\"b\"", "\"c\""], &escaped, &differs, vec![0, 1]),
        ([&plain[..], "\"c\""], &escaped, &equal, vec![0]),
        (["1", "2"], &digits, "x > 5", vec![]),
        (["1", "6"], &digits, "x > 5", vec![1]),
        (["1", "2"], &digits, "x < 5", vec![0, 1]),
        ([date, date], &long_date, "x >= 2026-12-15", vec![0, 1]),
        (
            [date, date],
            &long_date,
            "x >= 2026-12-14 and x < 2026-12-16",
            vec![0, 1],
        ),
        ([date, date], &long_date, "x < 2026-12-15", vec![]),
        ([date, date], &long_date, "x in [2026-12-14]", vec![]),
    ] {
        let chunk = TestChunk::of_values(&[values[0], long, values[1]]);
        assert!(long.len() > crate::limits::FIELD_VALUE_MAX_BYTES, "{text}");
        let matches: Vec<_> = matches.into_iter().map(|at| 2 * at).collect();
        assert_eq!(decided(text, &chunk), (matches, vec![1]), "{text}");
    }
    // Asked record by record.
    let long = format!("{{\"a\":{digits},\"b\":1}}");
    let chunk = TestChunk::of(&["{\"a\":1,\"b\":1}", &long, "{\"b\":3}"], "a b");
    for (text, matches) in [
        ("a != b", vec![2]),
        ("missing(a) == ($line > 0)", vec![2]),
        ("a + $line > 5", vec![0]),
        ("a > $bytes", vec![]),
    ] {
        assert_eq!(decided(text, &chunk), (matches, vec![1]), "{text}");
    }
}

#[test]
fn any_on_an_indexed_list_opens_nothing() {
    let texts = [
        r#"{"tags":["x","x"]}"#,
        r#"{"tags":["y","ax"]}"#,
        r#"{"tags":[]}"#,
        r#"{"tags":"x"}"#,
        r#"{"other":"x"}"#,
        r#"{"tags":["x""#,
    ];
    let chunk = TestChunk::of(&texts, "tags");
    for (text, matches) in [
        ("any(tags, \"x\")", vec![0, 1]),
        ("any(tags, /x/)", vec![0, 1]),
        ("all(tags, . != \"x\")", vec![1, 2]),
        ("count(tags, \"x\") > 1", vec![0]),
        ("any(tags, any($valid, true) or \"y\")", vec![1]),
    ] {
        assert_eq!(decided(text, &chunk), (matches, vec![]), "{text}");
    }
    for text in [
        "any(tags, $raw contains \"x\")",
        "all(tags, $raw contains \"x\")",
        "count(tags, any($raw, \"x\") or $raw contains \"x\") > 1",
    ] {
        let both = format!("{text} or exists(tags) and missing(tags)");
        assert_eq!(
            decided(&both, &chunk),
            (vec![], vec![0, 1, 2, 3, 4]),
            "{text}"
        );
    }
}

#[test]
fn a_field_without_the_chunk_opens_only_itself() {
    let record = |level: &str, day: u32| format!(r#"{{"level":"{level}","ts":"2026-12-{day}"}}"#);
    let texts = [
        record("a", 16),
        record("b", 16),
        record("a", 14),
        "{".to_owned(),
    ];
    let mut chunk = TestChunk::of(&texts.each_ref().map(|text| &text[..]), "level ts");
    let text = "level == \"a\" and ts > 2026-12-15";
    assert_eq!(decided(text, &chunk), (vec![0], vec![]));
    chunk.columns[1] = None;
    assert_eq!(decided(text, &chunk), (vec![], vec![0, 2]));
    assert_eq!(
        decided("level < ts or level == \"b\"", &chunk),
        (vec![1], vec![0, 2])
    );
    chunk.columns[0] = None;
    assert_eq!(decided(text, &chunk), (vec![], vec![0, 1, 2]));
}

#[test]
fn a_summary_saves_the_column() {
    let dates = ["\"2026-12-15\"", "\"2026-12-15T10:00Z\"", "\"2026-12-16\""];
    let around = "x >= 2026-12-15 and x < 2026-12-17";
    let numbers = ["1", "2.5", "-3"];
    for (values, text, all) in [
        (numbers, "x > 3", false),
        (numbers, "3 < x", false),
        (numbers, "x < -3.5", false),
        (numbers, "x == 7", false),
        (numbers, "x == \"1\"", false),
        (numbers, "x in [\"1\", null, 7, 2026-12-15]", false),
        (numbers, "x in []", false),
        (numbers, "x != 7", true),
        (numbers, "x not in [7, true]", true),
        (numbers, "x > -4", true),
        (numbers, "x == 2026-12-15", false),
        (numbers, "x >= 2026-12-15", false),
        (dates, around, true),
        (dates, "2026-12-14 < x", true),
        (dates, "x > 2026-12-16", false),
        (dates, "x < 2026-12-15", false),
        (dates, "x == 2026-12-17", false),
        (dates, "x != 2026-12-17", true),
        (dates, "x > 5", false),
    ] {
        let chunk = TestChunk::of_values(&values);
        let expected = if all { vec![0, 1, 2] } else { vec![] };
        assert_eq!(decided(text, &chunk), (expected, vec![]), "{text}");
        let asked = chunk.asked();
        assert!(
            !asked.is_empty() && !asked.contains(&Asked::Column(0)),
            "{text}: {asked:?}"
        );
    }
    let record = |value: &str| format!("{{\"x\":{value}}}");
    for other in ["{}", "{\"x\":5}", "{\"x\":\"2026-02-30\"}", "{\"x\":null}"] {
        let texts = [&record(dates[0])[..], &record(dates[1]), other];
        let chunk = TestChunk::of(&texts, "x");
        assert_eq!(decided(around, &chunk), (vec![0, 1], vec![]), "{other}");
        assert!(chunk.asked().contains(&Asked::Column(0)), "{other}");
    }
    for (other, text) in [
        ("{}", "x > 0"),
        ("{\"x\":\"7\"}", "x > 0"),
        ("{\"x\":null}", "x < 9"),
        ("{\"x\":[7]}", "x >= 0"),
    ] {
        let chunk = TestChunk::of(&["{\"x\":1}", "{\"x\":2.5}", other], "x");
        assert_eq!(decided(text, &chunk), (vec![0, 1], vec![]), "{other}");
        assert!(chunk.asked().contains(&Asked::Column(0)), "{other}");
    }
    // Broken records say nothing about the others.
    let chunk = TestChunk::of(&["{", &record(dates[0])], "x");
    assert_eq!(decided(around, &chunk), (vec![1], vec![]));
    assert!(!chunk.asked().contains(&Asked::Column(0)));
}

#[test]
fn borders() {
    let chunks = [
        vec!["1", "2", "3"],
        vec!["2"],
        vec!["2", "2.0", "\"2\""],
        vec!["9007199254740992", "9007199254740993"],
        vec!["9007199254740993"],
        vec!["18446744073709551615", "18446744073709551616"],
        vec!["1e400", "-1e400"],
        vec!["1e400"],
        vec!["-0", "0"],
        vec!["\"2026-12-15\"", "\"2026-12-16T12:00Z\"", "\"2026-12-17\""],
        vec!["\"2026-12-16\"", "\"2026-12-16T07:00+07:00\""],
        vec!["\"2026-12-16\"", "7"],
    ];
    let borders = [
        "1",
        "2",
        "3",
        "0",
        "-0",
        "1e400",
        "-1e400",
        "1e999",
        "9007199254740991",
        "9007199254740992",
        "9007199254740993",
        "9007199254740994",
        "18446744073709551614",
        "18446744073709551615",
        "18446744073709551616",
        "2026-12-15",
        "2026-12-16",
        "2026-12-17",
        "2026-12-15T23:59:59.999",
        "2026-12-16T00:00:00.001",
    ];
    for values in &chunks {
        let chunk = TestChunk::of_values(values);
        for border in borders {
            for operator in [">", ">=", "<", "<=", "==", "!="] {
                // Both are compared with the full test.
                let found = decided(&format!("x {operator} {border}"), &chunk);
                assert_eq!(found.1, Vec::<usize>::new(), "x {operator} {border}");
                decided(&format!("{border} {operator} x"), &chunk);
            }
            decided(&format!("x in [{border}]"), &chunk);
            decided(&format!("x not in [5, {border}]"), &chunk);
        }
    }
}

#[test]
fn it_can_be_stopped() {
    for text in ["x == 1", "exists(x)", "x > $line", "x + x == 2 or \"a\""] {
        let mut chunk = TestChunk::of_values(&["1", "2"]);
        let cancel = Cancel::new();
        chunk.stops = Some(cancel.clone());
        let condition = condition(text);
        let plan = condition.plan(&chunk.fields).expect("it is served");
        let stopped = condition.on_columns(&plan, &chunk, &cancel);
        assert!(
            matches!(stopped, Err(Error::Cancelled)),
            "{text}: {stopped:?}"
        );
        assert_eq!(chunk.asked().len(), 1, "{text}: no other question");
    }
}

#[test]
fn sets_join_as_the_tables_say() {
    let results = [Truth::True, Truth::False, Truth::Unknown];
    // A set of results for each of 7 records, one bit for each result.
    let set = |bits: usize| {
        let has = |result: usize| u64::from(bits >> result & 1 == 1);
        Sets {
            can_be_true: vec![has(0)],
            can_be_false: vec![has(1)],
            can_be_unknown: vec![has(2)],
        }
    };
    let members = |bits: usize| {
        let all = results.into_iter().enumerate();
        all.filter(move |(at, _)| bits >> at & 1 == 1)
            .map(|(_, truth)| truth)
    };
    let bits_of = |truths: Vec<Truth>| {
        let has = |(at, truth)| usize::from(truths.contains(truth)) << at;
        results.iter().enumerate().map(has).sum::<usize>()
    };
    for a in 1..8 {
        let not = bits_of(members(a).map(|truth| !truth).collect());
        assert_eq!(set(a).negated(), set(not), "not {a:03b}");
        let rest = bits_of(members(a).map(|truth| (!truth.is_true()).into()).collect());
        assert_eq!(set(a).rest(), set(rest), "the rest of {a:03b}");
        for b in 1..8 {
            let pairs = |join: fn(Truth, Truth) -> Truth| {
                let pairs = members(a).flat_map(|a| members(b).map(move |b| join(a, b)));
                bits_of(pairs.collect())
            };
            assert_eq!(
                set(a).and(&set(b)),
                set(pairs(Truth::and)),
                "{a:03b} and {b:03b}"
            );
            assert_eq!(
                set(a).or(&set(b)),
                set(pairs(Truth::or)),
                "{a:03b} or {b:03b}"
            );
        }
    }
}

#[test]
fn a_plan_of_another_condition_is_a_fault() {
    let chunk = TestChunk::of(&["{\"a\":1}"], "a b");
    for (planned, asked) in [
        ("a == 1 and a == 2", "a == 1"),
        ("a == 1 and a == 2", "a == 1 or a == 2"),
        ("a == 1 and a == 2", "a == 1 and a == 2 and a == 3"),
        ("a == 1", "a == b"),
        ("a == 1", "not (a == 1)"),
    ] {
        let plan = condition(planned)
            .plan(&chunk.fields)
            .expect("it is served");
        let found = condition(asked).on_columns(&plan, &chunk, &Cancel::new());
        assert!(
            matches!(found, Err(Error::Fault)),
            "{planned}, {asked}: {found:?}"
        );
    }
}

#[test]
fn a_column_of_another_chunk_is_not_used() {
    let mut chunk = TestChunk::of_values(&["1", "2", "7"]);
    for values in [
        &["1", "2"][..],
        &["1", "1", "1", "1"],
        &["1", "2", "3", "4"],
        &[],
    ] {
        chunk.columns = TestChunk::of_values(values).columns;
        // The second and the third ask the summary first.
        for text in ["exists(x)", "x == 7", "x < 0"] {
            assert_eq!(
                decided(text, &chunk),
                (vec![], vec![0, 1, 2]),
                "{text}, {values:?}"
            );
        }
    }
}

/// The number of a text needs one byte up to 253 different texts, and then two or four.
#[test]
fn many_different_values_are_decided() {
    for (different, count) in [(300, 700), (70_000, 72_000)] {
        let record = |at: usize| {
            // Not in the order of the records, and the last ones come again.
            let value = at * 7_919 % different;
            match at % 100 {
                7 => format!("{{\"b\":{value}}}"),
                8 => format!("{{\"a\":{value}"),
                _ => format!("{{\"a\":{value},\"b\":{}}}", at * 31 % different),
            }
        };
        let texts: Vec<_> = (0..count).map(record).collect();
        let texts: Vec<_> = texts.iter().map(|text| &text[..]).collect();
        let chunk = TestChunk::of(&texts, "a b");
        let values = chunk.different_values();
        assert!(
            values.iter().all(|&found| found > different * 9 / 10),
            "{values:?}"
        );
        for text in [
            format!("a > {}", different / 3),
            "a > b".to_owned(),
            "a + 101 > $line".to_owned(),
        ] {
            let (matches, open) = decided(&text, &chunk);
            assert!(open.is_empty(), "{text}");
            assert!(
                matches.len() > count / 10 && matches.len() < count * 9 / 10,
                "{text}"
            );
        }
    }
}

/// A seal keeps such columns away. Without one the answer is wrong, and nothing worse.
#[test]
fn texts_that_are_no_json_do_not_panic() {
    let texts = [
        "5+80",
        "- 7",
        "-",
        "1e",
        "1..2",
        "7é",
        "t",
        "nope",
        "\"\\\"",
        "\"\\u00\"",
        "\"a\"b\"",
        "[5+80]",
        "[,]",
        "[}]",
        "[\"]",
        "{\"a\"}",
        "{:}",
        "{\"a\":5+80}",
        "{{}",
        "[[]",
        "[:-]",
    ];
    let mut bytes = vec![0];
    bytes.extend(
        u32::try_from(texts.len())
            .expect("it is small")
            .to_le_bytes(),
    );
    for text in texts {
        bytes.extend(
            u16::try_from(text.len())
                .expect("it is short")
                .to_le_bytes(),
        );
    }
    bytes.extend(texts.concat().bytes());
    let count = u32::try_from(texts.len()).expect("it is small");
    let column = Column::read(count, &bytes).expect("it has the form of a column");
    let mut chunk = TestChunk::of_values(&vec!["1"; texts.len()]);
    // One that never decides by itself.
    let long = format!("\"{}\"", "a".repeat(2_000));
    let mut values = vec!["1"; texts.len()];
    values[0] = &long;
    let summary = TestChunk::of_values(&values)
        .columns
        .remove(0)
        .expect("it is there")
        .0;
    chunk.columns = vec![Some((summary, column))];
    for text in [
        "x > 0",
        "x == x",
        "x + 1 > 2",
        "-x < 5",
        "x is unique",
        "x is integer",
        "x is json",
        "x is empty",
        "len(x) > 1",
        "lower(x) == \"a\"",
        "x.a == 5",
        "x[0] > 1",
        "x[-1] == x[*]",
        "any(x, . == 5 or a > 1 or \"5\")",
        "x contains 5",
        "x matches /a/",
        "x == 1",
        "x >= 2026-12-15",
    ] {
        let decided = chunk.decide(&condition(text)).expect("it is served");
        assert!(decided.is_ok(), "{text}");
    }
}

/// The thread of a test has half of the stack that threads with conditions have.
#[test]
fn a_condition_as_deep_as_the_limit_is_decided() {
    let nested = |open: &str, inner: &str, close: &str, levels: usize| {
        format!("{}{inner}{}", open.repeat(levels), close.repeat(levels))
    };
    let chunk = TestChunk::of_values(&["1", "2", "[[1]]"]);
    for (text, matches) in [
        (nested("(", "x == 1", ")", 200), vec![0]),
        (nested("(true == (", "x == 1", "))", 100), vec![0]),
        (nested("(exists(x) and (", "x == 1", "))", 100), vec![0]),
        (nested("not (", "x == 1", ")", 100), vec![0]),
        (nested("-", "x == 1", "", 200), vec![0]),
    ] {
        assert_eq!(decided(&text, &chunk), (matches, vec![]), "{text}");
    }
    let deep = nested("[", "1", "]", 200);
    let chunk = TestChunk::of_values(&["1", &deep]);
    let calls = format!("any(x, {})", nested("any(., ", ". == 1", ")", 199));
    assert_eq!(decided(&calls, &chunk), (vec![1], vec![]));
}
