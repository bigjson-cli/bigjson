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

use serde_json::Value;

fn cases() -> Vec<Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/edits/cases.json");
    let text = fs::read_to_string(path).expect("the file is there");
    serde_json::from_str(&text).expect("it is a JSON array")
}

/// Each has a test of its name.
const GROUPS: [&str; 16] = [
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
