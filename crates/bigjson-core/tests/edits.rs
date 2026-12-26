//! The cases of edits of a text, which the demo server runs, too, and what a table cannot
//! hold.
//!
//! `edits/cases.json` is a list of `{name, record, do, path, text?, to?, after}`. The name
//! begins with its group, which is a test here. `after` equal to `record` means that nothing
//! changes. For `respace`, `record` is the old text and `text` the new one; `lineStart` is
//! what stands before the old text on its line, and without it the record is a line of a
//! file; `style` is what [`Style::of`] finds: `"line"`, `"wide"`, or
//! `{indent, base, lineEnd}`.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::field_path;
use bigjson_core::error::Error;
use bigjson_core::limits::{CURRENT_SPLICES_MAX, TESTED_RECORD_MAX_BYTES};
use bigjson_core::overlay::Splice;
use bigjson_core::overlay::text::{Act, Style, act, is_same_but_for_space, name_text, respaced};
use bigjson_core::path::{FieldPath, FieldStep};
use bigjson_core::scan::{JsonError, JsonFault, decode_string};
use serde_json::Value;

fn cases() -> Vec<Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/edits/cases.json");
    let text = fs::read_to_string(path).expect("the file is there");
    serde_json::from_str(&text).expect("it is a JSON array")
}

/// Each has a test of its name.
const GROUPS: [&str; 17] = [
    "a_line_keeps_its_habit",
    "a_name_with_escapes_is_found",
    "a_new_value_with_line_ends_is_one_line",
    "a_path_with_brackets_takes_each_item",
    "a_position_counts_from_both_ends",
    "a_pretty_text_is_indented_like_its_place",
    "digits_and_escapes_stay",
    "only_spacing_is_no_change",
    "remove_leaves_items",
    "remove_takes_one_comma",
    "rename_drops_the_other",
    "rename_takes_all_of_doubled_names",
    "rename_to_itself_changes_nothing",
    "set_adds_a_member_at_the_end",
    "set_goes_to_the_last_of_doubled_names",
    "set_replaces_only_the_value",
    "what_is_not_one_value_stays",
];

#[test]
fn every_case_is_in_a_known_form() {
    let mut names = BTreeSet::new();
    let mut groups = BTreeSet::new();
    for case in cases() {
        let case = case.as_object().expect("a case is an object");
        let name = case["name"].as_str().expect("a name").to_owned();
        let (group, _) = name.split_once(": ").expect("a group");
        groups.insert(group.to_owned());
        let found: BTreeSet<_> = case.keys().map(String::as_str).collect();
        let mut wanted = BTreeSet::from(["name", "record", "do", "path", "after"]);
        match case["do"].as_str() {
            Some("set") => wanted.extend(["text"]),
            Some("remove") => {}
            Some("rename") => wanted.extend(["to"]),
            Some("respace") => {
                wanted.extend(["text"]);
                wanted.extend(
                    ["lineStart", "style"]
                        .iter()
                        .filter(|key| found.contains(*key)),
                );
                assert_eq!(case["path"], ".", "{name}");
            }
            other => panic!("{name}: {other:?}"),
        }
        assert_eq!(found, wanted, "{name}");
        for (key, value) in case {
            assert!(key == "style" || value.is_string(), "{name}: {key}");
        }
        assert!(names.insert(name.clone()), "{name} is there twice");
    }
    assert_eq!(groups, GROUPS.map(str::to_owned).into());
    assert!(names.len() >= 130, "{}", names.len());
}

/// The record with its splices.
fn written_out(record: &[u8], splices: &[Splice]) -> Vec<u8> {
    let (mut text, mut at) = (Vec::new(), 0);
    for splice in splices {
        let span = splice.span.range();
        text.extend_from_slice(&record[at..span.start]);
        text.extend_from_slice(&splice.text);
        at = span.end;
    }
    text.extend_from_slice(&record[at..]);
    text
}

fn path(text: &str) -> FieldPath {
    field_path(text).unwrap_or_else(|error| panic!("{text}: {error}"))
}

fn acted(record: &str, at: &str, what: Act<'_>) -> Result<Vec<Splice>, Error> {
    act(record.as_bytes(), &path(at), what, &Cancel::new())
}

/// Runs the cases of a group and says all that are wrong.
fn run(group: &str) {
    let mut wrong = String::new();
    let mut count = 0;
    for case in cases() {
        let text = |key: &str| case[key].as_str().expect("a text");
        let Some(name) = text("name").strip_prefix(group) else {
            continue;
        };
        count += 1;
        let (record, after) = (text("record"), text("after"));
        let what = match text("do") {
            "set" => Act::Set(text("text").as_bytes()),
            "remove" => Act::Remove,
            "rename" => Act::Rename(text("to")),
            other => panic!("{other}"),
        };
        let splices = acted(record, text("path"), what).expect("nothing stops it");
        let found = written_out(record.as_bytes(), &splices);
        let found = String::from_utf8(found).expect("it is UTF-8");
        if found != after || splices.is_empty() != (after == record) {
            wrong +=
                &format!("{name}\n  record   {record}\n  expected {after}\n  found    {found}\n");
        }
    }
    assert!(count > 0, "no case of {group}");
    assert!(wrong.is_empty(), "{group}\n{wrong}");
}

macro_rules! groups {
    ($run:ident: $($group:ident)*) => {
        $(
            #[test]
            fn $group() {
                $run(stringify!($group));
            }
        )*
    };
}

groups! { run:
    a_name_with_escapes_is_found
    a_path_with_brackets_takes_each_item
    a_position_counts_from_both_ends
    remove_leaves_items
    remove_takes_one_comma
    rename_drops_the_other
    rename_takes_all_of_doubled_names
    rename_to_itself_changes_nothing
    set_adds_a_member_at_the_end
    set_goes_to_the_last_of_doubled_names
    set_replaces_only_the_value
}

#[test]
fn what_is_not_one_value_stays() {
    run("what_is_not_one_value_stays");
    let acts = [Act::Set(b"0"), Act::Remove, Act::Rename("b")];
    for record in [
        &b"{\"a\":1,\"b\":\"\xff\"}"[..],
        b"{\"a\":1}\xff",
        b"\xef\xbb\xbf{\"a\":1}",
    ] {
        for what in acts {
            let splices = act(record, &path("a"), what, &Cancel::new());
            assert_eq!(splices.expect("nothing stops it"), [], "{record:?}");
        }
    }
}

#[test]
fn a_position_far_from_the_end_is_nothing() {
    for position in [i64::MIN, i64::MIN + 1, i64::MAX, -2, 1] {
        let path = FieldPath(vec![FieldStep::Position(position)]);
        let splices = act(b"[1]", &path, Act::Set(b"0"), &Cancel::new());
        assert_eq!(splices.expect("nothing stops it"), [], "{position}");
    }
}

#[test]
fn a_name_is_written_as_json() {
    for (name, text) in [
        ("", r#""""#),
        ("a b", r#""a b""#),
        ("\"\\/", r#""\"\\/""#),
        ("\u{8}\t\n\u{c}\r", r#""\b\t\n\f\r""#),
        ("\0\u{b}\u{1f}\u{7f}", "\"\\u0000\\u000b\\u001f\u{7f}\""),
        ("é\u{2028}\u{202e}😀", "\"é\u{2028}\u{202e}😀\""),
    ] {
        assert_eq!(name_text(name), text);
        assert_eq!(decode_string(text.as_bytes()), name);
        assert_eq!(serde_json::from_str::<String>(text).expect("JSON"), name);
    }
}

/// A record with 1,000,000 items on the path, and one with one more.
fn at_the_limit(what: Act<'_>, len: usize) {
    let max = CURRENT_SPLICES_MAX;
    let most = vec![r#"{"a":1}"#; max].join(",");
    let above = format!(r#"{most},{{"a":1}}"#);
    let count = |record: &str| acted(record, "x[].a", what).map(|found| found.len());
    let found = acted(&format!(r#"{{"x":[{most}]}}"#), "x[].a", what);
    let found = found.expect("as many as there may be");
    assert_eq!(found.len(), max);
    assert_eq!(found[max - 1].text.len(), len);
    let found = count(&format!(r#"{{"x":[{above}]}}"#));
    assert!(
        matches!(found, Err(Error::TooLarge { bytes, limit })
            if (bytes, limit) == (max as u64 + 1, max as u64)),
        "{found:?}"
    );
    // Only the last of two with one name counts.
    let hidden = format!(r#"{{"x":[{above}],"x":[{{"a":1}}]}}"#);
    assert_eq!(count(&hidden).expect("one is left"), 1);
    // What is not valid stays as it is, however much is in it.
    let broken = format!(r#"{{"x":[{above}]"#);
    assert_eq!(count(&broken).expect("it is broken"), 0);
}

#[test]
fn a_set_has_at_most_so_many_splices() {
    at_the_limit(Act::Set(b"2"), 1);
}

#[test]
fn a_remove_has_at_most_so_many_splices() {
    at_the_limit(Act::Remove, 0);
}

#[test]
fn a_rename_has_at_most_so_many_splices() {
    at_the_limit(Act::Rename("b"), 3);
}

/// One object can need as many.
#[test]
fn an_object_has_at_most_so_many_splices() {
    let count = |count: usize| {
        let others = r#""b":1,"c":2,"#.repeat(count);
        let record = format!(r#"{{{others}"a":3}}"#);
        acted(&record, "a", Act::Rename("c")).map(|found| found.len())
    };
    let max = CURRENT_SPLICES_MAX;
    assert_eq!(count(max - 1).expect("as many as there may be"), max);
    assert!(matches!(count(max), Err(Error::TooLarge { .. })));
}

#[test]
fn added_members_share_their_text() {
    let record = format!(
        r#"{{"l":[{}]}}"#,
        vec![r#"{"a": 1}, {"b":1}"#; 100].join(",")
    );
    let found = acted(&record, "l[].x", Act::Set(b"[0]")).expect("it is done");
    assert_eq!(found.len(), 200);
    for (at, splice) in found.iter().enumerate() {
        assert!(Arc::ptr_eq(&splice.text, &found[at % 2].text), "{at}");
    }
    let found = acted(&record, "l[].a", Act::Set(b"[0]")).expect("it is done");
    let replaced = found.iter().filter(|splice| !splice.span.is_empty());
    let texts: BTreeSet<_> = replaced.map(|splice| splice.text.as_ptr()).collect();
    assert_eq!(texts.len(), 1);
}

/// A value of 1 MiB, put into objects of which each is spaced in another way.
#[test]
fn the_texts_of_added_members_have_a_limit() {
    let object = |spaces: usize| format!("{{{}}}", " ".repeat(spaces));
    let record = |count: usize| {
        let objects: Vec<_> = (0..count).map(object).collect();
        format!(r#"{{"l":[{}]}}"#, objects.join(","))
    };
    // With `"a":` and the spaces, 64 of them are one byte below the limit.
    let spaces: usize = (0..64).sum();
    let max = usize::try_from(TESTED_RECORD_MAX_BYTES).expect("it fits");
    let len = (max - spaces) / 64 - 4;
    let value = format!("\"{}\"", "x".repeat(len - 2)).into_bytes();
    let taken = 64 * (len + 4) + spaces;
    assert!(taken <= max && max < taken + 64);
    let texts = |record: &str| {
        let found = acted(record, "l[].a", Act::Set(&value))?;
        Ok::<_, Error>(found.iter().map(|splice| splice.text.len()).sum::<usize>())
    };
    assert_eq!(texts(&record(64)).expect("there is room"), taken);
    let found = texts(&record(65));
    assert!(
        matches!(found, Err(Error::TooLarge { bytes, limit })
            if bytes == (taken + len + 4 + 64) as u64 && limit == TESTED_RECORD_MAX_BYTES),
        "{found:?}"
    );
    // The same spacing costs nothing more.
    let many = format!(r#"{{"l":[{}]}}"#, vec!["{}"; 1_000].join(","));
    assert_eq!(texts(&many).expect("one text"), 1_000 * (len + 4));
}

/// So many objects, each spaced in another way.
fn objects(count: usize) -> String {
    let objects: Vec<_> = (0..count)
        .map(|at| format!("{{{}}}", " ".repeat(at)))
        .collect();
    objects.join(",")
}

/// A text of 1 MiB as JSON.
fn mebibyte() -> Vec<u8> {
    format!("\"{}\"", "x".repeat((1 << 20) - 2)).into_bytes()
}

/// The place that finds no room is behind the last one of its list, and another list follows.
#[test]
fn a_place_without_room_is_not_forgotten() {
    let record = format!(r#"{{"x":[{{"l":[{}]}},{{"l":[{{}}]}}]}}"#, objects(64));
    let found = acted(&record, "x[].l[].a", Act::Set(&mebibyte())).map(|found| found.len());
    assert!(matches!(found, Err(Error::TooLarge { .. })), "{found:?}");
}

/// The texts of a member that does not count take no room from the one that does.
#[test]
fn hidden_members_take_no_room() {
    let value = mebibyte();
    let count = |record: &str| acted(record, "l[].a", Act::Set(&value)).map(|found| found.len());
    let lists = |hidden: &str, last: &str| format!(r#"{{"l":[{hidden}],"l":[{last}]}}"#);
    let hidden = objects(63);
    assert_eq!(count(&lists(&hidden, r#"{"q":1}"#)).expect("one text"), 1);
    // The last list has all the room, and no more.
    assert_eq!(count(&lists(&hidden, &hidden)).expect("63 texts"), 63);
    let found = count(&lists(&hidden, &objects(64)));
    assert!(matches!(found, Err(Error::TooLarge { .. })), "{found:?}");
}

/// Texts from before a hidden member stay, and still count.
#[test]
fn what_came_before_a_hidden_member_keeps_its_room() {
    let value = mebibyte();
    let record = |last: &str| {
        let before = objects(40);
        let hidden = r#"{"b":1 }, {"b" :1}"#;
        format!(r#"{{"x":[{{"l":[{before}]}},{{"l":[{hidden}],"l":[{last}]}}]}}"#)
    };
    let count =
        |record: &str| acted(record, "x[].l[].a", Act::Set(&value)).map(|found| found.len());
    // These share the texts of before.
    assert_eq!(count(&record(&objects(40))).expect("40 texts"), 80);
    let others: Vec<_> = (0..24)
        .map(|at| format!("{{{}}}", "\t".repeat(at + 1)))
        .collect();
    assert_eq!(
        count(&record(&others[..23].join(","))).expect("63 texts"),
        63
    );
    let found = count(&record(&others.join(",")));
    assert!(matches!(found, Err(Error::TooLarge { .. })), "{found:?}");
}

/// Runs the cases of a group that space a text.
fn run_spacing(group: &str) {
    let mut wrong = String::new();
    let mut count = 0;
    for case in cases() {
        let text = |key: &str| case[key].as_str().expect("a text");
        let Some(name) = text("name").strip_prefix(group) else {
            continue;
        };
        count += 1;
        let (record, new, after) = (text("record"), text("text"), text("after"));
        let line_start = case.get("lineStart").map(|_| text("lineStart").as_bytes());
        let style = Style::of(record.as_bytes(), line_start);
        let found = if is_same_but_for_space(record.as_bytes(), new.as_bytes()) {
            record.to_owned()
        } else {
            let found = respaced(new, &style).expect("it is JSON");
            String::from_utf8(found).expect("it is UTF-8")
        };
        if found != after {
            wrong +=
                &format!("{name}\n  record   {record}\n  expected {after}\n  found    {found}\n");
        }
        let expected = match case.get("style") {
            None => style.clone(),
            Some(Value::String(word)) => {
                assert!(["line", "wide"].contains(&word.as_str()), "{name}: {word}");
                Style::Line {
                    is_wide: word == "wide",
                }
            }
            Some(style) => Style::Pretty {
                indent: style["indent"].as_str().expect("a text").to_owned(),
                base: style["base"].as_str().expect("a text").to_owned(),
                line_end: match style["lineEnd"].as_str() {
                    Some("\r\n") => "\r\n",
                    Some("\n") => "\n",
                    other => panic!("{name}: {other:?}"),
                },
            },
        };
        if style != expected {
            wrong += &format!("{name}\n  expected {expected:?}\n  found    {style:?}\n");
        }
    }
    assert!(count > 0, "no case of {group}");
    assert!(wrong.is_empty(), "{group}\n{wrong}");
}

groups! { run_spacing:
    a_line_keeps_its_habit
    a_new_value_with_line_ends_is_one_line
    a_pretty_text_is_indented_like_its_place
    digits_and_escapes_stay
    only_spacing_is_no_change
}

#[test]
fn a_new_text_must_be_json() {
    let style = Style::Line { is_wide: false };
    for (text, fault, offset) in [
        ("", JsonFault::Empty, 0),
        (" \n", JsonFault::Empty, 2),
        ("{\"a\":", JsonFault::Incomplete, 5),
        ("[1,]", JsonFault::Unexpected, 3),
        ("1 2", JsonFault::Trailing, 2),
        ("\"a\nb\"", JsonFault::Control, 2),
        ("[1,\u{a0}2]", JsonFault::Unexpected, 3),
        ("\u{feff}1", JsonFault::Unexpected, 0),
    ] {
        assert_eq!(
            respaced(text, &style),
            Err(JsonError { fault, offset }),
            "{text}"
        );
    }
    // White space is four characters.
    assert_eq!(respaced(" [\t1\r,\n2 ] ", &style), Ok(b"[1,2]".to_vec()));
}

#[test]
fn a_pretty_text_has_a_largest_size() {
    let max = usize::try_from(TESTED_RECORD_MAX_BYTES).expect("it fits");
    let indented = |spaces: usize| {
        let style = Style::Pretty {
            indent: " ".repeat(spaces),
            base: String::new(),
            line_end: "\n",
        };
        respaced("[1]", &style).expect("it is JSON").len()
    };
    // Around the indent stand `[`, two line ends, `1` and `]`.
    assert_eq!(indented(max - 5), max);
    assert_eq!(indented(max - 4), "[1]".len());
}

/// With an indent for each level it would take 500 GB.
#[test]
fn a_deep_text_does_not_fill_the_memory() {
    let deep = format!("{}1,2{}", "[".repeat(500_000), "]".repeat(500_000));
    let mut style = Style::Pretty {
        indent: "  ".to_owned(),
        base: String::new(),
        line_end: "\n",
    };
    let found = respaced(&deep, &style).expect("it is JSON");
    assert_eq!(found, deep.replace(',', ", ").into_bytes());
    // Lines without an indent are no harm.
    if let Style::Pretty { indent, .. } = &mut style {
        indent.clear();
    }
    let found = respaced(&deep, &style).expect("it is JSON");
    assert_eq!(found.len(), deep.len() + 1_000_001);
}
