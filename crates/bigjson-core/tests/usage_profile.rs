//! How a caller uses `profile`: take the profile of a list and of an object.

mod generated;
mod overlay_support;

use std::sync::{Arc, Mutex};

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{LongRecords, Walk};
use bigjson_core::doc::Containers;
use bigjson_core::formats::Format;
use bigjson_core::jsonl::Lines;
use bigjson_core::limits::{LISTED_MEMBERS_MAX, MIB, SAMPLE_AFTER_INDEX_UNDER_BYTES};
use bigjson_core::overlay::Frozen;
use bigjson_core::overlay::changes::{Action, NewChange};
use bigjson_core::profile::{
    Field, Member, Numbers, Profile, Scalar, SeenType, SeenValue, Shape, profile, profile_of_table,
    profile_over,
};
use bigjson_core::record::RecordId;
use overlay_support::{Opened, insert, records, rename, rename_all, replace, set, set_all};
use proptest::prelude::*;

fn profile_of(text: &str) -> Profile {
    let bytes = Arc::new(text.as_bytes().to_vec());
    let root = Containers::new().document(bytes, 0).expect("it opens");
    profile(&*root, &Cancel::new()).expect("it reads")
}

fn field<'a>(profile: &'a Profile, path: &str) -> &'a Field {
    profile
        .fields
        .iter()
        .find(|field| field.path.to_string() == path)
        .expect("it is listed")
}

fn value(value: Scalar, share: f64) -> SeenValue {
    SeenValue { value, share }
}

#[test]
fn profile_a_list() {
    let profile = profile_of(
        r#"[
            {"level": "info", "ms": 10, "items": [{"id": 1}, {"id": 2, "x": null}]},
            {"level": "warn", "ms": 2.50, "items": []},
            {"level": "info", "ms": 30, "mail": "ada@example.com"},
            {"level": "info", "ms": 20}
        ]"#,
    );
    assert_eq!(
        (profile.sampled, profile.whole, profile.provisional),
        (4, true, false)
    );
    assert_eq!(profile.members, None);
    let paths: Vec<_> = profile
        .fields
        .iter()
        .map(|field| field.path.to_string())
        .collect();
    assert_eq!(
        paths,
        ["level", "ms", "items", "items[].id", "items[].x", "mail"]
    );

    let level = field(&profile, "level");
    assert_eq!(level.presence, 1.0);
    assert_eq!(level.types, [(SeenType::String, 1.0)]);
    let text = |text: &str| Scalar::String(text.to_owned());
    assert_eq!(
        level.values,
        [value(text("info"), 0.75), value(text("warn"), 0.25)]
    );
    assert_eq!((&level.numbers, level.format), (&None, None));

    let ms = field(&profile, "ms");
    assert_eq!(ms.types, [(SeenType::Number, 1.0)]);
    let expected = Numbers {
        minimum: "2.50".to_owned(),
        median: "20".to_owned(),
        p95: "30".to_owned(),
        maximum: "30".to_owned(),
        estimated: false,
    };
    assert_eq!(ms.numbers, Some(expected));

    // Inside an array the share is one of the objects around the field.
    assert_eq!(field(&profile, "items").presence, 0.5);
    assert_eq!(
        field(&profile, "items[].id").types,
        [(SeenType::Integer, 1.0)]
    );
    let x = field(&profile, "items[].x");
    assert_eq!(
        (x.presence, &x.values[..]),
        (0.5, &[value(Scalar::Null, 0.5)][..])
    );
    assert_eq!(field(&profile, "mail").format, Some((Format::Email, 1.0)));
}

#[test]
fn profile_an_object() {
    let profile = profile_of(r#"{"v": 2, "orders": [{"id": 1}, {"id": 2}]}"#);
    let member = |start, name: &str, seen, children| Member {
        start,
        name: name.to_owned(),
        seen,
        children,
    };
    assert_eq!(
        profile.members,
        Some(vec![
            member(1, "v", SeenType::Integer, None),
            member(9, "orders", SeenType::Array, Some(2)),
        ])
    );
    // The fields are those of the members' values: the items of `orders`.
    let paths: Vec<_> = profile
        .fields
        .iter()
        .map(|field| field.path.to_string())
        .collect();
    assert_eq!(paths, [".[].id"]);
}

/// Of the records of a file as they look now.
fn now(file: &Opened) -> Profile {
    let laid = file.changes.overlay().over(&file.root());
    profile_over(&*file.file, &*laid, &Cancel::new()).expect("it reads")
}

fn of_saved(file: &Opened, is_document: bool) -> Profile {
    let bytes = file.saved().into_bytes();
    if is_document {
        return profile_of(std::str::from_utf8(&bytes).expect("UTF-8"));
    }
    profile(&Lines::new(Arc::new(bytes), 0, None), &Cancel::new()).expect("it reads")
}

fn paths(profile: &Profile) -> Vec<String> {
    let paths = profile.fields.iter();
    paths.map(|field| field.path.to_string()).collect()
}

#[test]
fn the_profile_counts_what_is_there() {
    // A small file: all of it is read, and the new ones with it.
    let line = |number: usize| format!("{{\"a\":{number},\"b\":\"t\"}}\n");
    let text: String = (0..10).map(line).collect();
    let mut file = overlay_support::lines(&(text + "[1\n"));
    let root = file.root();
    let starts: Vec<u64> = records(&root).iter().map(|record| record.start).collect();
    let before = now(&file);
    assert_eq!((before.sampled, before.whole), (11, true));
    assert_eq!(before, of_saved(&file, false));
    assert_eq!(paths(&before), ["a", "b"]);

    file.bulk(&root, &[0, 1, 2, 3, 4], rename_all("b", "c"));
    let renamed = now(&file);
    assert_eq!(paths(&renamed), ["a", "c", "b"]);
    assert_eq!(field(&renamed, "c").presence, 0.5);
    file.bulk(&root, &[5, 6], Action::Delete);
    // The broken one is mended.
    file.change(&root, starts[10], replace("{\"a\":10}"));
    let after = |at| Some(RecordId::File(at));
    file.new_record(&root, after(starts[3]), insert("{\"d\":[1]}"));
    file.new_record(&root, None, insert("{\"d\":[2]}"));
    let changed = now(&file);
    assert_eq!((changed.sampled, changed.whole), (11, true));
    assert_eq!(field(&changed, "a").presence, 9.0 / 11.0);
    assert_eq!(field(&changed, "b").presence, 3.0 / 11.0);
    assert_eq!(field(&changed, "d").presence, 2.0 / 11.0);
    let texts = |profile: &Profile| {
        let all = profile.suggestions.iter();
        all.map(|one| one.text.clone()).collect::<Vec<_>>()
    };
    assert!(texts(&before).contains(&"$valid == false".to_owned()));
    assert!(!texts(&changed).contains(&"$valid == false".to_owned()));

    // A large one: a sample. The new ones are not in it.
    let filler = "f".repeat(2_000);
    let line = |number: usize| format!("{{\"a\":{number},\"f\":\"{filler}\"}}\n");
    let mut text = String::new();
    for number in 0.. {
        text += &line(number);
        if text.len() as u64 > SAMPLE_AFTER_INDEX_UNDER_BYTES {
            break;
        }
    }
    let mut file = overlay_support::lines(&text);
    let root = file.root();
    let count = records(&root).len();
    let before = now(&file);
    assert!(!before.whole && before.sampled < count as u64);
    file.new_record(&root, None, insert("{\"new\":1}"));
    assert_eq!(now(&file), before);
    // Every second record is marked deleted: half of the sample is there.
    let every_second: Vec<usize> = (0..count).step_by(2).collect();
    file.bulk(&root, &every_second, Action::Delete);
    let all: Vec<usize> = (0..count).collect();
    file.bulk(&root, &all, rename_all("a", "b"));
    let changed = now(&file);
    assert!(!changed.whole);
    assert!(changed.sampled.abs_diff(before.sampled / 2) < 200);
    assert_eq!(paths(&changed), ["b", "f"]);
    assert_eq!(field(&changed, "b").presence, 1.0);
}

/// All records of a file are in the sample, and with the new ones there are more than it can
/// hold.
#[test]
fn more_new_records_than_a_sample_has() {
    let mut file = overlay_support::lines(&"[1]\n".repeat(20_000));
    let root = file.root();
    let was = now(&file);
    assert_eq!((was.sampled, was.whole), (20_000, true));
    file.new_record(&root, None, insert("{\"a\":1}"));
    let found = now(&file);
    assert_eq!((found.sampled, found.whole), (20_000, false));
    assert_eq!(paths(&found), paths(&was));
    // One of the others goes, so there is room again.
    file.change(&root, 0, NewChange::Delete);
    let found = now(&file);
    assert_eq!((found.sampled, found.whole), (20_000, true));
    assert_eq!(paths(&found).last().expect("a path"), "a");
}

#[test]
fn the_members_are_those_of_now() {
    let text = r#"{"a":1,"b":[1,2],"c":"x","d":{"e":1},"n":12}"#;
    let mut file = overlay_support::document(text);
    let root = file.root();
    let start = |name: &str| overlay_support::find(text, name);
    file.change(&root, start("\"a\""), rename(&[], "new"));
    file.change(
        &root,
        start("\"b\""),
        set(&[overlay_support::item(0)], "[7,8]"),
    );
    file.change(&root, start("\"c\""), replace("[1,2,3]"));
    file.change(&root, start("\"d\""), NewChange::Delete);
    file.change(&root, start("\"n\""), replace("1.5"));
    let members = now(&file).members.expect("an object");
    let member = |name: &str, new: &str, seen, children| Member {
        start: start(name),
        name: new.to_owned(),
        seen,
        children,
    };
    let expected = [
        member("\"a\"", "new", SeenType::Integer, None),
        member("\"b\"", "b", SeenType::Array, Some(2)),
        member("\"c\"", "c", SeenType::Array, Some(3)),
        member("\"n\"", "n", SeenType::Number, None),
    ];
    assert_eq!(members, expected);

    // A long new name is cut as a row cuts it.
    file.change(&root, start("\"n\""), rename(&[], &"é".repeat(3_000)));
    let members = now(&file).members.expect("an object");
    let mut saved = of_saved(&file, true).members.expect("an object");
    assert_eq!(members[3].name.len(), 4_096 + "…".len());
    for (saved, now) in saved.iter_mut().zip(&members) {
        saved.start = now.start;
    }
    assert_eq!(members, saved);

    // One more than are listed, until one is marked deleted.
    let members: Vec<_> = (0..=LISTED_MEMBERS_MAX)
        .map(|at| format!("\"m{at}\":{at}"))
        .collect();
    let mut file = overlay_support::document(&format!("{{{}}}", members.join(",")));
    let root = file.root();
    file.change(&root, 1, replace("{\"x\":1}"));
    assert_eq!(now(&file).members, None);
    file.change(&root, 1, NewChange::Delete);
    let members = now(&file).members.expect("they are few enough");
    assert_eq!(
        (members.len(), &members[0].name[..]),
        (LISTED_MEMBERS_MAX, "m1")
    );
}

/// Without what depends on the order of the records: the new ones come last in a sample. Of
/// equal numbers the spelling of the first counts, and so does the first of values that are as
/// frequent as others.
fn sorted(mut profile: Profile) -> Profile {
    profile.fields.sort_by_key(|field| field.path.to_string());
    for field in &mut profile.fields {
        for value in &mut field.values {
            value.value = Scalar::Null;
        }
        field.types.sort_by_key(|(seen, _)| format!("{seen:?}"));
        field.numbers = None;
    }
    profile.suggestions.clear();
    // Its order is that of the sample: see `unordered`.
    profile.shape = Shape::default();
    for member in profile.members.iter_mut().flatten() {
        member.start = 0;
    }
    profile
}

/// The schema of a profile, its lists put in one order: the order of types, texts and names
/// depends on that of the records, as above.
fn unordered(profile: &Profile) -> serde_json::Value {
    fn sort(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Array(list) => list.sort_by_key(ToString::to_string),
            serde_json::Value::Object(members) => members.values_mut().for_each(sort),
            _ => {}
        }
    }
    let text = profile.shape.to_schema(1 << 20).text;
    let mut schema = serde_json::from_str(&text).expect("JSON");
    sort(&mut schema);
    schema
}

proptest! {
    #[test]
    fn the_profile_is_that_of_the_saved_file(
        records in prop::collection::vec(generated::json(), 1..12),
        texts in prop::collection::vec(generated::json(), 6),
        kind in 0..3_usize,
        steps in prop::collection::vec((0..7_u8, any::<prop::sample::Index>()), 0..12),
    ) {
        let records: Vec<String> = records.iter().map(|record| record.compact()).collect();
        let member = |(at, text): (usize, &String)| format!("\"m{at}\":{text}");
        let mut file = match kind {
            0 => overlay_support::lines(&(records.join("\n") + "\n")),
            1 => overlay_support::document(&format!("[{}]", records.join(","))),
            _ => {
                let members: Vec<_> = records.iter().enumerate().map(member).collect();
                overlay_support::document(&format!("{{{}}}", members.join(",")))
            }
        };
        let root = file.root();
        let starts: Vec<u64> = overlay_support::records(&root).iter().map(|one| one.start).collect();
        for ((what, at), text) in steps.iter().zip(texts.iter().cycle()) {
            let (at, text) = (at.index(starts.len()), text.compact());
            let record = Some(RecordId::File(starts[at]));
            // Some are refused, as an edit of a record that is marked deleted.
            let _ = match what {
                0 | 1 => file.add(&root, record, replace(&text)),
                2 => file.add(&root, record, NewChange::Delete),
                3 => file.add(&root, record, insert(&text)),
                4 if kind == 2 => file.add(&root, record, rename(&[], "renamed")),
                4 => file.add(&root, None, insert(&text)),
                5 => {
                    let set = overlay_support::set_of(&root, &[at, 0], &[]);
                    file.try_bulk(&root, set, set_all("a", &text))
                }
                _ => {
                    let set = overlay_support::set_of(&root, &[at], &[]);
                    file.try_bulk(&root, set, Action::Delete)
                }
            };
        }
        let (found, saved) = (now(&file), of_saved(&file, kind > 0));
        prop_assert_eq!(unordered(&found), unordered(&saved));
        prop_assert_eq!(sorted(found), sorted(saved));
    }
}

/// A bulk change of long records, each of which has to be read to tell how it looks.
#[test]
fn long_records_are_sampled_as_they_look() {
    let long = format!("{{\"a\":1,\"f\":\"{}\"}}\n", "x".repeat(5 * MIB as usize));
    let mut file = overlay_support::lines(&long.repeat(3));
    let root = file.root();
    file.bulk(&root, &[0, 1, 2], set_all("b", "[1]"));
    file.bulk(&root, &[1], Action::Delete);
    let found = now(&file);
    assert_eq!((found.sampled, found.whole), (2, true));
    assert_eq!(sorted(found), sorted(of_saved(&file, false)));
}

// ------------------------------------------------------------- the columns of a table

fn of_table(file: &Opened) -> Profile {
    let laid = file.changes.overlay().over(&file.root());
    let how = Walk {
        cancel: &Cancel::new(),
        alone: &Mutex::new(()),
        long: &LongRecords::default(),
    };
    profile_of_table(&*file.file, &*laid, how).expect("it reads")
}

/// Of each 150 records the first 100 are sampled. What was changed on its own is known, and a
/// table must not lose it.
#[test]
fn a_table_knows_the_single_changes_outside_of_a_sample() {
    let line = |n: usize| format!("{{\"n\":{:05}}}\n", n + 10_000);
    let text: String = (0..30_000).map(line).collect();
    let start = |n: usize| (n * line(0).len()) as u64;
    let mut file = overlay_support::lines(&text);
    let root = file.root();
    assert_eq!(paths(&of_table(&file)), ["n"]);
    file.bulk(&root, &[141], set_all("bulk", "1"));
    file.change(&root, start(290), replace("{\"c\":1}"));
    file.change(&root, start(140), replace("{\"a\":1,\"x\":1}"));
    file.change(&root, start(140), rename(&[overlay_support::key("x")], "b"));
    file.change(&root, start(142), replace("{\"gone\":1}"));
    file.change(&root, start(142), NewChange::Delete);
    // Nothing in this one was changed.
    file.change(&root, start(143), NewChange::Delete);
    file.new_record(&root, None, insert("{\"new\":1}"));
    let profile = of_table(&file);
    assert_eq!(paths(&profile), ["n", "a", "b", "c", "new", "bulk"]);
    assert_eq!((profile.sampled, profile.whole), (20_000, false));
    assert_eq!(paths(&now(&file)), ["n"]);

    let laid = file.changes.overlay().over(&root);
    let alone = |most| {
        let records = laid.changed_alone(most, &Cancel::new()).expect("it reads");
        records.iter().map(|one| one.start).collect::<Vec<_>>()
    };
    // One that is deleted now was changed all the same, and has no fields.
    assert_eq!(alone(9), [start(140), start(142), start(290)]);
    assert_eq!(alone(1), [start(140)]);
    let cancel = Cancel::new();
    cancel.cancel();
    assert!(laid.changed_alone(9, &cancel).is_err());
}

/// The changes of a list belong to the record around it, and to its own records in the list.
#[test]
fn single_changes_of_a_list_in_a_record() {
    let text = "[{\"l\":[{\"a\":1},{\"a\":2},{\"a\":3}]},{\"m\":1}]";
    let mut file = overlay_support::document(text);
    let list = file.inside(1, &[overlay_support::key("l")]);
    let third = overlay_support::find(text, "{\"a\":3");
    file.change(&list, third, rename(&[overlay_support::key("a")], "b"));
    file.new_record(&list, None, insert("{}"));
    let overlay = file.changes.overlay();
    let alone = |place| {
        let records = overlay.over(place).changed_alone(9, &Cancel::new());
        let records = records.expect("it reads");
        records.iter().map(|one| one.start).collect::<Vec<_>>()
    };
    assert_eq!(alone(&list), [third]);
    assert_eq!(alone(&file.root()), [1]);
    file.change(&file.root(), 1, NewChange::Delete);
    let overlay = file.changes.overlay();
    let records = overlay.over(&list).changed_alone(9, &Cancel::new());
    assert!(records.expect("it reads").is_empty(), "the list is gone");
}

/// A bulk change can lie where nobody looks, too. It says which field it makes.
#[test]
fn a_table_knows_the_bulk_changes_outside_of_a_sample() {
    let text: String = (0..30_000)
        .map(|n| format!("{{\"n\":{:05}}}\n", n + 10_000))
        .collect();
    let mut file = overlay_support::lines(&text);
    let root = file.root();
    let (some, other, more) = ([140, 141], [141, 142], [140, 141, 142]);
    let mut then = |places: &[usize], action: Action, expected: &[&str]| {
        file.bulk(&root, places, action.clone());
        assert_eq!(paths(&of_table(&file)), expected, "{action:?}");
    };
    then(&some, set_all("reviewed", "true"), &["n", "reviewed"]);
    // Nothing new in the record itself: `n` is a number, and it stays the same field.
    then(&some, set_all("n.x", "1"), &["n", "reviewed"]);
    then(
        &some,
        rename_all("n", "a\"b"),
        &["n", "reviewed", ".\"a\\\"b\""],
    );
    // The same records: no one has the old name any more.
    then(
        &some,
        rename_all("reviewed", "seen"),
        &["n", ".\"a\\\"b\"", "seen"],
    );
    // One that keeps the name takes nothing out.
    then(
        &some,
        rename_all("seen", "seen"),
        &["n", ".\"a\\\"b\"", "seen"],
    );
    // Whether other ones hold all of them is not looked up, so the name stays.
    then(
        &other,
        rename_all("seen", "last"),
        &["n", ".\"a\\\"b\"", "seen", "last"],
    );
    then(
        &more,
        overlay_support::remove_all("last"),
        &["n", ".\"a\\\"b\"", "seen", "last"],
    );
    then(&more, Action::Delete, &["n", ".\"a\\\"b\"", "seen", "last"]);
    then(
        &some,
        set_all("", "{\"w\":1,\"v\":2}"),
        &["n", "last", "w", "v"],
    );
    // One that was undone is not there.
    assert!(file.undo());
    let expected = ["n", ".\"a\\\"b\"", "seen", "last"];
    assert_eq!(paths(&of_table(&file)), expected);
}

/// The later one has the same records in one chunk of the file, and not in all of them.
#[test]
fn a_table_keeps_a_field_that_was_taken_out_in_one_chunk() {
    let text: String = (0..30_000)
        .map(|n| format!("{{\"n\":\"{n:0150}\"}}\n"))
        .collect();
    let mut file = overlay_support::lines(&text);
    let root = file.root();
    assert!(overlay_support::chunks(&root).len() > 1);
    file.bulk(&root, &[140, 29_995], set_all("far", "1"));
    // A set can end before the other one does.
    let first = overlay_support::chunks(&root)[0];
    let next = overlay_support::chunks(&root)[1];
    let records = overlay_support::records(&root);
    let in_first = records.iter().filter(|one| one.start < next.span.start);
    let count = u32::try_from(in_first.count()).expect("small");
    let set = Frozen::from_positions(vec![(first, count, vec![140])], Vec::new());
    let made = file.try_bulk(&root, set, overlay_support::remove_all("far"));
    assert!(made.expect("it is made").is_changed);
    assert_eq!(paths(&of_table(&file)), ["n", "far"]);
}

/// The columns of a list, where a bulk change was made of the records around it. Only 20,000
/// of the items that it has touched are read.
#[test]
fn a_table_of_a_list_knows_the_bulk_changes_around_it() {
    let items = |name: &dyn Fn(usize) -> &'static str| -> String {
        let all: Vec<String> = (0..60_000)
            .map(|n| format!("{{\"{}\":{}}}", name(n), n + 10_000))
            .collect();
        all.join(",")
    };
    // Of each 300 items the first 100 are sampled, and these are far behind the first 20,000.
    let late = |n: usize| match n {
        45_200..45_260 => "l",
        _ => "n",
    };
    let text = format!(
        "[{{\"items\":[{}],\"other\":[1]}},{{\"items\":[]}}]",
        items(&late)
    );
    let mut file = overlay_support::document(&text);
    let root = file.root();
    let list = file.inside(1, &[overlay_support::key("items")]);
    let of_list = |file: &Opened| {
        let laid = file.changes.overlay().over(&list);
        let how = Walk {
            cancel: &Cancel::new(),
            alone: &Mutex::new(()),
            long: &LongRecords::default(),
        };
        paths(&profile_of_table(&*list.container, &*laid, how).expect("it reads"))
    };
    assert_eq!(of_list(&file), ["n"]);
    file.bulk(&root, &[0], rename_all("items[].l", "LATER"));
    file.bulk(&root, &[0], set_all("items[].seen", "1"));
    assert_eq!(of_list(&file), ["n", "seen", "LATER"]);
    // Neither those of another list, nor of another record, nor deeper ones.
    file.bulk(&root, &[0], set_all("other[].no", "1"));
    file.bulk(&root, &[1], set_all("items[].no", "1"));
    file.bulk(&root, &[0], set_all("items[].n.no", "1"));
    file.bulk(&root, &[0], set_all("no", "1"));
    assert_eq!(of_list(&file), ["n", "seen", "LATER"]);
    file.bulk(&root, &[0], rename_all("items[].LATER", "last"));
    assert_eq!(of_list(&file), ["n", "seen", "last"]);
    // The list has another name now, and the path to it is that of the file.
    file.bulk(&root, &[0], rename_all("items", "things"));
    file.bulk(&root, &[0], rename_all("things[].last", "end"));
    assert_eq!(of_list(&file).last().expect("a name"), "end");
}
