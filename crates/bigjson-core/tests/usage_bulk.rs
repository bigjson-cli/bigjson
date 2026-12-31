//! Bulk changes as the server uses them, and all changes of a file for the writer.

mod overlay_support;

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::Container as _;
use bigjson_core::doc::Containers;
use bigjson_core::error::{Error, ErrorCode};
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::FileKind;
use bigjson_core::limits::{
    BULK_CHANGES_MAX, CHANGE_TEXT_MAX_BYTES, CHANGE_TEXT_MAX_CHARS, CURRENT_SPLICES_MAX,
    PENDING_MAX_BYTES, TESTED_RECORD_MAX_BYTES,
};
use bigjson_core::overlay::changes::{
    Action, Changes, NewChange, Place, Refused, Step, Trial, Tried, What,
};
use bigjson_core::overlay::{Frozen, Look, Mark};
use bigjson_core::path::{ContainerPath, PathStep};
use bigjson_core::record::RecordId;
use bigjson_core::source::{Identity, ReadAt};
use bigjson_core::span::Span;

use overlay_support::{
    Opened, chunks, deleted, document, document_of, edited, edits, field, find, insert, item, key,
    lines, lines_of, named, now, opened, records, remove_all, rename, rename_all, rename_nth,
    replace, saved, seen, set, set_all, set_of, untouched,
};

fn code(refused: Result<impl std::fmt::Debug, Refused>) -> ErrorCode {
    match refused {
        Err(Refused::File(error)) => error.code(),
        other => panic!("refused in another way, or not at all: {other:?}"),
    }
}

// ------------------------------------------------------------------ bulk changes

#[test]
fn a_bulk_change_applies_to_its_set() {
    let line = |n: usize| format!("{{\"n\":{n},\"a\":{{\"b\":{n}}}}}");
    let text: String = (0..20).map(|n| line(n) + "\n").collect();
    let third: Vec<usize> = (0..20).step_by(3).collect();
    for (action, make) in [
        (
            set_all("a.b", "[true]"),
            (|n| edited(&format!("{{\"n\":{n},\"a\":{{\"b\":[true]}}}}")))
                as fn(usize) -> overlay_support::Seen,
        ),
        (remove_all("a"), |n| edited(&format!("{{\"n\":{n}}}"))),
        (rename_all("n", "number"), |n| {
            edited(&format!("{{\"number\":{n},\"a\":{{\"b\":{n}}}}}"))
        }),
        (Action::Delete, |n| {
            deleted(&format!("{{\"n\":{n},\"a\":{{\"b\":{n}}}}}"))
        }),
    ] {
        let mut open = lines(&text);
        let root = open.root();
        let before = open.changes.overlay();
        open.bulk(&root, &third, action.clone());
        let expected: Vec<_> = (0..20)
            .map(|n| {
                if n % 3 == 0 {
                    make(n)
                } else {
                    untouched(&line(n))
                }
            })
            .collect();
        assert_eq!(open.seen(&root), expected, "{action:?}");
        // The list says it as it was given.
        let entry = open.changes.list().next().expect("it is in the list");
        assert_eq!((entry.seq, entry.record, entry.number), (1, None, None));
        assert_eq!(*entry.container, ContainerPath::File);
        let What::Bulk {
            action: shown,
            label,
            count,
        } = entry.what
        else {
            panic!("it is a bulk change");
        };
        assert_eq!((shown, label, count), (&action, "a > 1", 7));
        // These differ from before, and no other ones.
        let overlay = open.changes.overlay();
        let numbers: Vec<u64> = third.iter().map(|at| *at as u64 + 1).collect();
        assert_eq!(
            named(&root, &*overlay.differs_from(&before, &root)),
            numbers
        );
        let ids = |most| {
            let ids = overlay.touched_since(&before, &root, most, &Cancel::new());
            ids.expect("the file can be read")
        };
        assert_eq!(ids(7).map(|ids| ids.len()), Some(7));
        assert_eq!(ids(6), None);
    }
}

/// Each read of a record goes through all bulk changes.
#[test]
fn the_thousandth_bulk_change() {
    let mut open = lines("{\"a\":0,\"b\":{\"c\":1}}\n{\"a\":1}\n");
    let root = open.root();
    for n in 1..=BULK_CHANGES_MAX {
        let action = match n % 3 {
            0 => set_all("a", &n.to_string()),
            1 => rename_all("b", "d"),
            _ => rename_all("d", "b"),
        };
        open.bulk(&root, &[0], action);
    }
    assert_eq!(open.changes.count(), 1_000);
    let started = Instant::now();
    let record = records(&root)[0];
    let now = now(&open.changes.overlay(), &root, &record).expect("it is edited");
    println!(
        "one look through 1,000 bulk changes: {:?}",
        started.elapsed()
    );
    assert_eq!(
        overlay_support::written(&now.text),
        "{\"a\":999,\"d\":{\"c\":1}}"
    );
    let set = set_of(&root, &[0], &[]);
    let refused = open.try_bulk(&root, set.clone(), Action::Delete);
    assert!(matches!(refused, Err(Refused::TooManyBulk)), "{refused:?}");
    // Others can still be made, and one more when one has gone.
    open.change(&root, 0, set_one("a", "7"));
    assert!(open.undo() && open.undo());
    open.try_bulk(&root, set, Action::Delete)
        .expect("there is room");
}

fn set_one(name: &str, text: &str) -> NewChange {
    set(&[key(name)], text)
}

#[test]
fn later_changes_see_a_bulk_change() {
    let mut open = lines("{\"a\":1}\n{\"a\":2}\n");
    let root = open.root();
    let first = open.bulk(&root, &[0, 1], set_all("a", "{\"x\":[1,2]}"));
    open.change(&root, 8, set(&[key("a"), key("x"), item(1)], "9"));
    let rename = open.bulk(&root, &[0, 1], rename_all("a", "b"));
    let expected = [
        edited("{\"b\":{\"x\":[1,2]}}"),
        edited("{\"b\":{\"x\":[1,9]}}"),
    ];
    assert_eq!(open.seen(&root), expected);
    assert_eq!(
        open.saved(),
        "{\"b\":{\"x\":[1,2]}}\n{\"b\":{\"x\":[1,9]}}\n"
    );
    // Without the rename the others stay as they are.
    open.revert(rename);
    assert_eq!(open.seen(&root)[1], edited("{\"a\":{\"x\":[1,9]}}"));
    // The single change was made in what the first has brought. So it rests.
    open.revert(first);
    assert_eq!(
        open.seen(&root),
        [untouched("{\"a\":1}"), untouched("{\"a\":2}")]
    );
    assert_eq!(open.changes.count(), 1);
    assert!(open.undo() && open.undo());
    assert_eq!(open.seen(&root), expected);
}

/// The size of a record that is one byte too large, or fits.
fn large_line(size: u64) -> String {
    let around = "{\"a\":1,\"p\":\"\"}";
    let long = "p".repeat(usize::try_from(size).expect("a size") - around.len());
    format!("{{\"a\":1,\"p\":\"{long}\"}}")
}

#[test]
fn broken_and_too_large_records_stay() {
    let mut text = b"{\"a\":1,}\n{\"a\":\"\xff\"}\n\n".to_vec();
    text.extend(large_line(TESTED_RECORD_MAX_BYTES + 1).into_bytes());
    text.push(b'\n');
    text.extend(large_line(TESTED_RECORD_MAX_BYTES).into_bytes());
    text.extend(b"\n{\"a\":1}\n");
    let mut open = lines_of(Arc::new(text));
    let root = open.root();
    let marks = |open: &Opened| -> Vec<Option<Mark>> {
        let overlay = open.changes.overlay();
        let laid = overlay.over(&root);
        let records = records(&root);
        let of = |record| {
            let look = bigjson_core::overlay::Look::Beginning;
            let now = laid.now(record, look, &Cancel::new());
            now.expect("it can be read").map(|now| now.mark)
        };
        let all: Vec<_> = records.iter().map(of).collect();
        let mut bits = Vec::new();
        for chunk in chunks(&root) {
            let marks = laid.marks(&chunk, &Cancel::new()).expect("marks");
            let here = records.iter().filter(|one| chunk.span.contains(one.start));
            let words = marks.map_or(Vec::new(), |marks| marks.touched.clone());
            bits.extend((0..here.count()).map(|at| {
                words
                    .get(at / 64)
                    .is_some_and(|word| word >> (at % 64) & 1 == 1)
            }));
        }
        assert_eq!(bits, all.iter().map(Option::is_some).collect::<Vec<_>>());
        all
    };
    let all = [0, 1, 2, 3, 4, 5];
    let edited = Some(Mark::Edited);
    open.bulk(&root, &all, set_all("a", "2"));
    assert_eq!(marks(&open), [None, None, None, None, edited, edited]);
    open.bulk(&root, &all, rename_all("a", "b"));
    open.bulk(&root, &all, remove_all("p"));
    assert_eq!(marks(&open), [None, None, None, None, edited, edited]);
    // One that would be larger than that afterwards stays, too. The one before is small now.
    let long = format!("\"{}\"", "x".repeat(1_000_000));
    for _ in 0..4 {
        assert!(open.undo() || open.changes.count() == 0);
    }
    open.bulk(&root, &all, set_all("q", &long));
    assert_eq!(marks(&open), [None, None, None, None, None, edited]);
    let gone = Some(Mark::Deleted);
    open.bulk(&root, &all, Action::Delete);
    assert_eq!(marks(&open), [gone; 6]);
    assert_eq!(open.changes.overlay().over(&root).deleted(), 6);
    let written = edits(&open.changes.overlay(), 2);
    let taken: u64 = written.iter().map(|edit| edit.splice.span.len()).sum();
    assert_eq!(taken, open.file.bytes().size());
}

/// The set of a file of lines, then the file grows: the last line goes on, or new ones come.
#[test]
fn a_set_outlives_growth() {
    let identity = Identity {
        size: 0,
        modified: std::time::SystemTime::UNIX_EPOCH,
        head: Default::default(),
        tail: Default::default(),
    };
    let text = "{\"a\":1}\n{\"a\":2}\n";
    let file = Arc::new(Lines::new(Arc::new(text.as_bytes().to_vec()), 0, None));
    let mut open = opened(Arc::clone(&file) as _, Containers::new(), FileKind::Jsonl);
    let root = open.root();
    open.bulk(&root, &[0, 1], set_all("a", "0"));
    open.bulk(&root, &[1], set_all("b", "0"));
    assert!(!open.changes.overlay().needs_last_record());
    let grown = format!("{text}{{\"a\":3}}\n{{\"a\":4}}");
    file.grow(Arc::new(grown.clone().into_bytes()), identity.clone());
    file.index(&Cancel::new()).expect("an index");
    let expected = [
        edited("{\"a\":0}"),
        edited("{\"a\":0,\"b\":0}"),
        untouched("{\"a\":3}"),
        untouched("{\"a\":4}"),
    ];
    assert_eq!(open.seen(&root), expected);
    assert_eq!(
        open.saved(),
        "{\"a\":0}\n{\"a\":0,\"b\":0}\n{\"a\":3}\n{\"a\":4}"
    );
    // Now the last line has no line end, so it can go on.
    let seq = open.bulk(&root, &[2], Action::Delete);
    assert!(!open.changes.overlay().needs_last_record());
    open.revert(seq);
    open.bulk(&root, &[0, 3], Action::Delete);
    assert!(open.changes.overlay().needs_last_record());
    assert!(open.undo());
    assert!(!open.changes.overlay().needs_last_record());
    let more = format!("{grown}0}}\n");
    file.grow(Arc::new(more.into_bytes()), identity);
    file.index(&Cancel::new()).expect("an index");
    let refused = open.changes.prepare(Step::Redo, &Cancel::new()).map(|_| ());
    assert_eq!(code(refused), ErrorCode::Changed);
}

#[test]
fn reverting_a_bulk_change_brings_its_records_back() {
    let text = "{\"a\":[1,2]}\n{\"a\":[3,4]}\n{\"a\":[5,6]}\n";
    let mut open = lines(text);
    let root = open.root();
    let list = open.inside(12, &[key("a")]);
    open.change(&root, 0, set(&[key("a"), item(0)], "7"));
    open.change(&list, find(text, "3"), NewChange::Delete);
    open.new_record(&list, None, insert("8"));
    let before = open.seen(&root);
    let of_list = open.seen(&list);
    let bulk = open.bulk(&root, &[0, 1, 2], Action::Delete);
    let texts: Vec<_> = before.iter().map(|(_, text)| deleted(text)).collect();
    assert_eq!(open.seen(&root), texts);
    assert_eq!(open.saved(), "");
    // Nothing is left of the list in it.
    assert!(
        open.seen(&list)
            .iter()
            .all(|(mark, _)| *mark == Some(Mark::Deleted))
    );
    assert!(open.new_ones(&list).is_empty());
    let refused = open.add(&root, Some(RecordId::File(0)), replace("1"));
    assert!(matches!(refused, Err(Refused::IsDeleted)), "{refused:?}");
    let refused = open.add(&list, Some(RecordId::File(find(text, "4"))), replace("1"));
    assert!(matches!(refused, Err(Refused::IsDeleted)), "{refused:?}");
    assert!(open.revert(bulk).is_bulk);
    assert_eq!(open.seen(&root), before);
    assert_eq!(open.seen(&list), of_list);
    assert_eq!(
        open.saved(),
        "{\"a\":[7,2]}\n{\"a\":[8,4]}\n{\"a\":[5,6]}\n"
    );
    assert!(open.undo() && open.undo());
    assert_eq!(open.seen(&root), before);
}

#[test]
fn a_bulk_change_shows_in_nested_lists() {
    let text = "{\"o\":{\"a\":1 , \"b\":2,\"c\":3},\"l\":[{\"p\":1},{\"p\":2}]}\n{}\n";
    let mut open = lines(text);
    let root = open.root();
    let object = open.inside(0, &[key("o")]);
    let list = open.inside(0, &[key("l")]);
    // Members that go are deleted records of their object.
    open.bulk(&root, &[0, 1], remove_all("o.b"));
    let expected = [untouched("1"), deleted("2"), untouched("3")];
    assert_eq!(open.seen(&object), expected);
    let refused = open.add(
        &object,
        Some(RecordId::File(find(text, "\"b\""))),
        replace("1"),
    );
    assert!(matches!(refused, Err(Refused::IsDeleted)), "{refused:?}");
    // The one behind them can go, too, and only one comma stays.
    open.change(&object, find(text, "\"c\""), NewChange::Delete);
    assert_eq!(
        open.seen(&root)[0].1.split_once(",\"l").expect("both").0,
        "{\"o\":{\"a\":1}"
    );
    assert!(open.undo());
    // A member that comes stands behind the last one, also when all others go.
    open.bulk(&root, &[0, 1], set_all("o.d", "4"));
    assert!(
        open.saved()
            .starts_with("{\"o\":{\"a\":1 , \"c\":3 , \"d\":4},")
    );
    open.bulk(&object, &[0, 2], Action::Delete);
    assert!(
        open.saved().starts_with("{\"o\":{\"d\":4},"),
        "{}",
        open.saved()
    );
    open.change(&root, 0, set(&[key("o"), key("d")], "5"));
    assert!(
        open.saved().starts_with("{\"o\":{\"d\":5},"),
        "{}",
        open.saved()
    );
    // From inside, and seen from outside.
    open.bulk(&list, &[0, 1], set_all("p", "0"));
    open.bulk(&root, &[0], rename_all("l[].p", "q"));
    assert_eq!(open.seen(&list), [edited("{\"q\":0}"), edited("{\"q\":0}")]);
    assert_eq!(
        open.saved(),
        "{\"o\":{\"d\":5},\"l\":[{\"q\":0},{\"q\":0}]}\n{}\n"
    );
    let overlay = open.changes.overlay();
    let line = now(&overlay, &root, &records(&root)[0]).expect("it is edited");
    for path in &line.changed {
        assert!(!path.is_empty(), "{:?}", line.changed);
    }
    // The way to a list whose name goes, and to one whose name is another one.
    open.bulk(&root, &[0], rename_all("l", "m"));
    let after = |open: &Opened, place: &Place| {
        let after = open
            .changes
            .overlay()
            .path_after(&place.path, Some(0), &Cancel::new());
        after.expect("the file can be read")
    };
    let steps = vec![key("m")];
    assert_eq!(
        after(&open, &list),
        Some(ContainerPath::Inside { record: 0, steps })
    );
    open.bulk(&root, &[0], remove_all("o"));
    assert_eq!(after(&open, &object), None);
    let refused = open.add(&object, None, insert("1"));
    assert!(
        matches!(refused, Err(Refused::IsDeleted) | Err(Refused::File(_))),
        "{refused:?}"
    );
}

/// The same text comes to many places. What was changed in one of them stays there, whatever
/// becomes of the others.
#[test]
fn a_change_stays_with_a_value_that_a_bulk_change_brought() {
    let text = "{\"items\":[{\"n\":1},{\"n\":2},{\"n\":3}]}\n";
    let mut open = lines(text);
    let root = open.root();
    let list = open.inside(0, &[key("items")]);
    let gone = open.change(&list, find(text, "{\"n\":1"), NewChange::Delete);
    open.bulk(&root, &[0], set_all("items[].v", "{\"x\":0}"));
    // It is the first one now.
    let path = [key("items"), item(0), key("v"), key("x")];
    open.change(&root, 0, set(&path, "9"));
    let with = |first: &str| {
        format!(
            "{{\"items\":[{first}{{\"n\":2,\"v\":{{\"x\":9}}}},{{\"n\":3,\"v\":{{\"x\":0}}}}]}}\n"
        )
    };
    assert_eq!(open.saved(), with(""));
    open.revert(gone);
    assert_eq!(open.saved(), with("{\"n\":1,\"v\":{\"x\":0}},"));
    // A new one before them.
    open.new_record(&list, None, insert("{\"n\":0}"));
    let last = open.change(&list, find(text, "{\"n\":3"), NewChange::Delete);
    open.revert(last);
    let first = "{\"n\":0},{\"n\":1,\"v\":{\"x\":0}},";
    assert_eq!(open.saved(), with(first));

    // A member that is there keeps its identity, and one that is added has that of its object.
    let mut open = lines("{\"a\":{\"b\":1}}\n");
    let root = open.root();
    let emptied = open.change(&root, 0, set(&[key("a")], "{}"));
    open.bulk(&root, &[0], set_all("a.b", "2"));
    open.change(&root, 0, set(&[key("a"), key("b")], "3"));
    assert_eq!(open.saved(), "{\"a\":{\"b\":3}}\n");
    open.revert(emptied);
    assert_eq!(open.saved(), "{\"a\":{\"b\":3}}\n");
    assert_eq!(open.changes.count(), 2);
}

#[test]
fn new_records_are_in_a_set_too() {
    let mut open = document("[1 ,2]");
    let root = open.root();
    let one = open.new_record(&root, None, insert("{\"a\":1}"));
    let two = open.new_record(&root, Some(one), insert("{\"a\":2}"));
    let three = open.new_record(&root, Some(RecordId::File(1)), insert("{\"a\":3}"));
    let set = set_of(&root, &[1], &[one, three]);
    let applied = open.try_bulk(&root, set, set_all("a", "0")).expect("made");
    let bulk = applied.seq.expect("a number");
    let new = |open: &Opened| -> Vec<String> {
        open.new_ones(&root)
            .into_iter()
            .map(|(_, text)| text)
            .collect()
    };
    assert_eq!(new(&open), ["{\"a\":0}", "{\"a\":2}", "{\"a\":0}"]);
    open.add(&root, Some(three), set_one("a", "[5]"))
        .expect("made");
    let set = set_of(&root, &[0], &[two, three]);
    open.try_bulk(&root, set, Action::Delete).expect("made");
    assert_eq!(new(&open), ["{\"a\":0}"]);
    assert_eq!(open.saved(), "[{\"a\":0} ,2]");
    assert!(open.undo());
    assert_eq!(new(&open), ["{\"a\":0}", "{\"a\":2}", "{\"a\":[5]}"]);
    // The change of the third one stands on its value, whoever has set it.
    open.revert(bulk);
    assert_eq!(new(&open), ["{\"a\":1}", "{\"a\":2}", "{\"a\":[5]}"]);
    assert_eq!(open.saved(), "[{\"a\":1} ,{\"a\":2} ,1 ,{\"a\":[5]} ,2]");
}

#[test]
fn one_bulk_change_is_one_step() {
    let mut open = lines("{\"a\":1}\n{\"a\":2}\n{\"b\":3}\n");
    let root = open.root();
    let before = open.seen(&root);
    let seq = open.bulk(&root, &[0, 1, 2], set_all("a", "0"));
    let after = open.seen(&root);
    let mut step = |step: Step| open.step(step).expect("it can be made");
    assert!(step(Step::Undo).is_bulk);
    assert!(step(Step::Redo).is_bulk);
    assert!(step(Step::Revert(seq)).is_bulk);
    assert!(step(Step::Undo).is_bulk);
    assert!(step(Step::Discard).is_bulk);
    assert!(step(Step::Undo).is_bulk);
    assert_eq!(open.seen(&root), after);
    assert_eq!(open.changes.count(), 1);
    open.change(&root, 0, set_one("a", "5"));
    assert!(!open.step(Step::Undo).expect("undone").is_bulk);
    assert!(open.undo());
    assert_eq!(open.seen(&root), before);
    assert!(!open.step(Step::Discard).expect("nothing").is_changed);
}

#[test]
fn a_bulk_change_that_cannot_be_made() {
    let text = "{\"a\":{\"b\":[1]}}\n{\"a\":2}\n";
    let mut open = lines(text);
    let root = open.root();
    let list = open.inside(0, &[key("a"), key("b")]);
    let all = set_of(&root, &[0, 1], &[]);
    let refused = open.try_bulk(&root, all.clone(), set_all("a", "{\"b\":}"));
    assert!(matches!(refused, Err(Refused::NotJson(_))), "{refused:?}");
    // With its quotes it has the largest size, and one byte more.
    let long = |more: usize| {
        format!(
            "\"{}\"",
            "x".repeat(CHANGE_TEXT_MAX_BYTES as usize - 2 + more)
        )
    };
    let refused = open.try_bulk(&root, all.clone(), set_all("a", &long(1)));
    assert_eq!(code(refused), ErrorCode::TooLarge);
    let name = |more: usize| "n".repeat(CHANGE_TEXT_MAX_BYTES as usize + more);
    let refused = open.try_bulk(&root, all.clone(), rename_all("a", &name(1)));
    assert_eq!(code(refused), ErrorCode::TooLarge);
    // No record, no change.
    let nothing = open.try_bulk(&root, set_of(&root, &[], &[]), Action::Delete);
    assert!(!nothing.expect("nothing happens").is_changed);
    assert_eq!((open.changes.count(), open.changes.can_undo()), (0, false));
    open.bulk(&root, &[0, 1], rename_all("a", &name(0)));
    assert!(open.undo());
    open.bulk(&root, &[0, 1], set_all("a", &long(0)));
    // The list was in the value that is another one now.
    let inside = set_of(&list, &[0], &[]);
    let refused = open.try_bulk(&list, inside.clone(), Action::Delete);
    assert_eq!(code(refused), ErrorCode::ContainerGone);
    assert!(open.undo());
    open.bulk(&root, &[0], Action::Delete);
    let refused = open.try_bulk(&list, inside, Action::Delete);
    assert!(matches!(refused, Err(Refused::IsDeleted)), "{refused:?}");
    // One that is marked deleted cannot be deleted twice.
    let seq = open.bulk(&root, &[0, 1], Action::Delete);
    assert_eq!(open.changes.overlay().over(&root).deleted(), 2);
    let entry = open.changes.list().last().expect("it is in the list");
    assert!(
        matches!(entry.what, What::Bulk { count: 1, .. }),
        "{entry:?}"
    );
    open.revert(seq);
    open.change(&root, find(text, "{\"a\":2"), NewChange::Delete);
    let nothing = open.try_bulk(&root, all, Action::Delete);
    assert!(!nothing.expect("nothing happens").is_changed);
    // A signal that is set before.
    let cancel = Cancel::new();
    cancel.cancel();
    let set = set_of(&root, &[0], &[]);
    let step = Step::Bulk {
        at: root,
        set,
        action: Action::Delete,
        label: "".into(),
    };
    let refused = open.changes.prepare(step, &cancel).map(|_| ());
    assert_eq!(code(refused), ErrorCode::Cancelled);
}

/// The text is one for all records. It stays as typed, but for a line end.
#[test]
fn a_text_is_put_in_as_it_was_typed() {
    let mut open = document("[\n  {\"a\": 1},\n  {\"a\": 2}\n]\n");
    let root = open.root();
    open.bulk(&root, &[0], set_all("a", " { \"x\" : 1.0 } "));
    open.bulk(
        &root,
        &[1],
        set_all("a", "{\n  \"x\": 1.0,\r\n  \"y\": \"\\n \"\n}"),
    );
    let expected = "[\n  {\"a\": { \"x\" : 1.0 }},\n  {\"a\": {\"x\":1.0,\"y\":\"\\n \"}}\n]\n";
    assert_eq!(open.saved(), expected);
}

/// At the start as behind a record: that of the record beside it, as it looks now.
#[test]
fn a_new_record_takes_the_spacing_of_a_bulk_change() {
    let mut open = document("[{\"a\": 1},{\"a\": 2}]");
    let root = open.root();
    let new = "{\"b\" : [1 ,2]}";
    open.bulk(&root, &[0], set_all(".", "{\"c\":1}"));
    for after in [None, Some(RecordId::File(1))] {
        open.new_record(&root, after, insert(new));
    }
    let expected = "[{\"b\":[1,2]},{\"c\":1},{\"b\":[1,2]},{\"a\": 2}]";
    assert_eq!(open.saved(), expected);
}

/// `1` in the place of a value that is broken makes a line whole, so what stands beside it can
/// be renamed. When the line breaks again, the name stays the new one.
#[test]
fn a_rename_stays_in_a_line_that_breaks_again() {
    let bytes = b"{\"l\":[\"\xff\"],\"b\":1,\"c\":2}\n".to_vec();
    let mut open = lines_of(Arc::new(bytes));
    let (root, list) = (open.root(), open.inside(0, &[key("l")]));
    let mended = open.change(&list, 6, replace("0"));
    open.change(&root, 0, rename(&[key("b")], "d"));
    open.revert(mended);
    let line = now(&open.changes.overlay(), &root, &records(&root)[0]);
    let text = line.expect("it is edited").text;
    let text = text.read_span(Span::new(0, text.size())).expect("a text");
    assert_eq!(text, b"{\"l\":[\"\xff\"],\"d\":1,\"c\":2}");
    assert!(open.undo());
    assert_eq!(open.saved(), "{\"l\":[0],\"d\":1,\"c\":2}\n");
}

// ------------------------------------------------------------- memory and time

/// The bytes that this process holds, and the most that it ever held.
#[cfg(target_os = "linux")]
fn held(what: &str) -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").expect("Linux has it");
    let line = status.lines().find_map(|line| line.strip_prefix(what));
    let number = line.and_then(|line| line.split_whitespace().next());
    let kib: u64 = number.and_then(|kib| kib.parse().ok()).expect("a number");
    kib * 1024
}

/// What this process holds. What was the most so far is forgotten.
#[cfg(target_os = "linux")]
fn held_from_now() -> u64 {
    std::fs::write("/proc/self/clear_refs", "5").expect("Linux takes it");
    held("VmRSS:")
}

/// Runs only its own test, in a process of its own: other tests take memory, too.
#[cfg(target_os = "linux")]
fn alone(test: &str) -> bool {
    const ALONE: &str = "BIGJSON_TEST_ALONE";
    if std::env::var_os(ALONE).is_some() {
        return true;
    }
    let program = std::env::current_exe().expect("this program has a path");
    let output = std::process::Command::new(program)
        .args(["--exact", test, "--nocapture"])
        .env(ALONE, "1")
        .output()
        .expect("the test starts once more");
    let text = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{text}\n{errors}");
    assert!(text.contains("1 passed"), "{text}");
    print!("{text}");
    false
}

const MILLION: usize = 1_000_000;

/// All records of a container, or every so many of them.
fn every(at: &Place, step: usize) -> Frozen {
    let chunks = chunks(at);
    let end = at.container.progress().records + 1;
    let next = chunks
        .iter()
        .skip(1)
        .map(|chunk| chunk.first.expect("known"));
    let ends: Vec<u64> = next.chain([end]).collect();
    let all = chunks.iter().zip(ends).map(|(chunk, end)| {
        let count = u32::try_from(end - chunk.first.expect("known")).expect("a chunk");
        (*chunk, count, (0..count).step_by(step).collect())
    });
    Frozen::from_positions(all.collect(), Vec::new())
}

#[cfg(target_os = "linux")]
#[test]
fn a_bulk_change_takes_little_memory() {
    if !alone("a_bulk_change_takes_little_memory") {
        return;
    }
    let mut open = lines(&"{\"a\":1}\n".repeat(MILLION));
    let root = open.root();
    // The first one brings the code into memory.
    let small = set_of(&open.inside(0, &[]), &[0], &[]);
    let first = open.inside(0, &[]);
    open.try_bulk(&first, small, set_all("", "2"))
        .expect("made");
    let before_bytes = open.step(Step::Undo).expect("undone").bytes;
    let before = held("VmRSS:");
    let mut said = 0;
    for n in 0..40 {
        // As from the server, each comes with a set of its own.
        let set = every(&root, 3);
        assert_eq!(set.count(), MILLION as u64 / 3 + 1);
        let action = set_all("a", &n.to_string());
        said = open.try_bulk(&root, set, action).expect("made").bytes;
        assert!(open.changes.overlay().size_after(8_000_000) > 7_900_000);
    }
    let taken = held("VmRSS:").saturating_sub(before);
    let of_one = (said - before_bytes) / 40;
    println!("one bulk change says that it holds {of_one} bytes; 40 took {taken}");
    assert!((MILLION as u64 / 8..1 << 20).contains(&of_one), "{of_one}");
    let ratio = (said - before_bytes) as f64 / taken as f64;
    assert!(
        (1.0 / 1.5..1.5).contains(&ratio),
        "{said} said, {taken} held"
    );
}

/// Changes on top of a bulk change are made again when it goes. What that costs grows with
/// their number.
#[test]
fn many_changes_on_a_bulk_change_are_reverted() {
    let reads = |count: usize| {
        let line = "{\"a\":{\"b\":1}}\n";
        let bytes = Counting::new(line.repeat(count).into_bytes());
        let mut open = lines_of(Arc::clone(&bytes) as _);
        let root = open.root();
        let every: Vec<usize> = (0..count).collect();
        let bulk = open.bulk(&root, &every, set_all("a.c", "2"));
        for at in 0..count {
            open.change(
                &root,
                (at * line.len()) as u64,
                set(&[key("a"), key("b")], "3"),
            );
        }
        let before = bytes.reads.load(Ordering::Relaxed);
        open.revert(bulk);
        assert_eq!(open.saved(), "{\"a\":{\"b\":3}}\n".repeat(count));
        assert!(open.undo());
        assert_eq!(open.saved(), "{\"a\":{\"b\":3,\"c\":2}}\n".repeat(count));
        bytes.reads.load(Ordering::Relaxed) - before
    };
    let (few, many) = (reads(500), reads(4_000));
    assert!(many < 10 * few, "{few} and {many} reads");
}

/// New records are in memory, so a bulk change can only bring so much to them.
#[test]
fn new_records_cannot_take_all_memory() {
    let long = format!("\"{}\"", "x".repeat(CHANGE_TEXT_MAX_BYTES as usize - 2));
    // Each gets a text of so many bytes.
    let size = CHANGE_TEXT_MAX_BYTES + "{\"a\":}".len() as u64;
    let fits = PENDING_MAX_BYTES / size;
    let mut open = lines("0\n");
    let root = open.root();
    let mut ids = Vec::new();
    for _ in 0..=fits {
        ids.push(open.new_record(&root, None, insert("{\"a\":1}")));
    }
    let too_many = set_of(&root, &[], &ids);
    let refused = open.try_bulk(&root, too_many, set_all("a", &long));
    assert!(matches!(refused, Err(Refused::NoRoom)), "{refused:?}");
    assert_eq!(open.new_ones(&root)[0].1, "{\"a\":1}");
    let fitting = set_of(&root, &[], &ids[1..]);
    let bytes = open
        .try_bulk(&root, fitting, set_all("a", &long))
        .expect("made")
        .bytes;
    assert!(bytes > fits * CHANGE_TEXT_MAX_BYTES, "{bytes}");
}

/// A record in a list, with so many items.
fn many_items(count: usize) -> String {
    let items = "{\"a\":1},".repeat(count - 1);
    format!("[[{items}{{\"a\":1}}]]")
}

/// So many places can change in one record. With one more, a bulk change leaves it alone.
#[test]
fn a_record_with_a_million_places() {
    for more in [0, 1] {
        let text = many_items(CURRENT_SPLICES_MAX + more);
        let mut open = document(&text);
        let root = open.root();
        open.bulk(&root, &[0], set_all("[].a", "2"));
        let changed = text.replace('1', "2");
        let expected = if more == 0 { &changed } else { &text };
        assert!(open.saved() == *expected, "{more} above the limit");
    }
}

/// In a list of a record there can be more of them, because each item is a record there. Only
/// the record around it cannot be opened.
#[test]
fn a_list_with_a_million_changed_items() {
    for more in [0, 1] {
        let count = CURRENT_SPLICES_MAX + more;
        let text = many_items(count);
        let mut open = document(&text);
        let (root, inner) = (open.root(), open.inside(1, &[]));
        open.try_bulk(&inner, every(&inner, 1), set_all("a", "2"))
            .expect("made");
        assert!(
            open.saved() == text.replace('1', "2"),
            "{more} above the limit"
        );
        let overlay = open.changes.overlay();
        let record = records(&root)[0];
        let whole = overlay
            .over(&root)
            .now(&record, Look::Whole, &Cancel::new());
        let places = whole.map(|now| now.map(|now| now.text.splices().len()));
        if more == 0 {
            assert_eq!(places.expect("it can be opened"), Some(count));
        } else {
            let refused = places.map_err(|error| error.code());
            assert_eq!(refused, Err(ErrorCode::TooLarge));
        }
        // That it is touched is known all the same, and a row can be drawn.
        let marks = overlay.over(&root).marks(&chunks(&root)[0], &Cancel::new());
        assert_eq!(marks.expect("marks").expect("it is touched").touched, [1]);
        let row = overlay
            .over(&root)
            .now(&record, Look::Beginning, &Cancel::new());
        let row = row.expect("it can be drawn").expect("it is edited").text;
        let start = row.read_span(Span::new(0, 9)).expect("a text");
        assert_eq!(start, b"[{\"a\":2},");
    }
}

/// A bulk change over the record around such a list has to be worked out together with those
/// over the list. So it leaves the record alone when these have too many records, and when it
/// was there before, the list takes only so many.
#[test]
fn a_million_items_in_a_changed_record() {
    for more in [0, 1] {
        let count = CURRENT_SPLICES_MAX + more;
        let text = many_items(count);
        let mut open = document(&text);
        let (root, inner) = (open.root(), open.inside(1, &[]));
        let all = every(&inner, 1);
        open.try_bulk(&inner, all.clone(), Action::Delete)
            .expect("made");
        open.bulk(&root, &[0], set_all("", "3"));
        assert_eq!(open.saved(), ["[3]", "[[]]"][more]);
        let overlay = open.changes.overlay();
        let row = overlay
            .over(&root)
            .now(&records(&root)[0], Look::Beginning, &Cancel::new());
        let row = row.expect("it can be drawn").expect("it is edited").text;
        let start = row.read_span(Span::new(0, 1)).expect("a text");
        assert_eq!(start, [b"3", b"["][more]);
        let applied = open.try_bulk(&root, set_of(&root, &[0], &[]), Action::Delete);
        assert_eq!(applied.expect("made").seq, Some(3));
        assert_eq!(open.saved(), "[]");

        assert!(open.undo() && open.undo() && open.undo());
        open.bulk(&root, &[0], set_all("[0].b", "4"));
        let made = open.try_bulk(&inner, all, Action::Delete);
        if more == 0 {
            made.expect("made");
            assert_eq!(open.saved(), "[[]]");
        } else {
            assert_eq!(code(made), ErrorCode::TooLarge);
        }
        if more == 0 {
            continue;
        }

        // What came later does not count: without the first one there is room for the second.
        assert!(open.undo());
        let first = open.try_bulk(&inner, every(&inner, 1), set_all("a", "2"));
        open.bulk(&root, &[0], set_all("[0].b", "4"));
        let third = open.try_bulk(&inner, every(&inner, 1), set_all("c", "5"));
        third.expect("the one before it does nothing");
        assert!(
            open.saved()
                .starts_with("[[{\"a\":2,\"c\":5},{\"a\":2,\"c\":5},")
        );
        open.revert(first.expect("made").seq.expect("it is one"));
        assert!(
            open.saved()
                .starts_with("[[{\"a\":1,\"b\":4,\"c\":5},{\"a\":1,\"c\":5},")
        );
    }
}

/// The records that differ are named one by one up to a number that the caller gives. When a
/// single bulk change has more, nothing is read to find that out.
#[test]
fn so_many_records_are_named() {
    let bytes = Counting::new("{\"a\":1}\n".repeat(100_000).into_bytes());
    let mut open = lines_of(Arc::clone(&bytes) as _);
    let root = open.root();
    let before = open.changes.overlay();
    let named = |open: &Opened, most| {
        let overlay = open.changes.overlay();
        let ids = overlay.touched_since(&before, &root, most, &Cancel::new());
        ids.expect("the file can be read").map(|ids| ids.len())
    };
    open.bulk(&root, &[0, 1], set_all("a", "2"));
    open.bulk(&root, &[1, 2, 3], set_all("a", "3"));
    assert_eq!(named(&open, 4), Some(4));
    assert_eq!(named(&open, 3), None);
    open.try_bulk(&root, every(&root, 1), set_all("a", "4"))
        .expect("made");
    let read = bytes.read_bytes.load(Ordering::Relaxed);
    assert_eq!(named(&open, 99_999), None);
    assert_eq!(bytes.read_bytes.load(Ordering::Relaxed), read);
    assert_eq!(named(&open, 100_000), Some(100_000));
}

/// A member on the screen is renamed alone, also when a bulk change has hidden another one with its
/// name. By a path, a new name is for all members with the old one, and which there are depends on
/// the bulk changes before it.
#[test]
fn a_doubled_name_that_comes_back_keeps_its_name() {
    for (text, saved) in [
        ("{\"a\":1,\"a\":2}", "{\"a\":1,\"b\":2}"),
        ("[{\"a\":1,\"a\":2}]", "[{\"a\":1,\"b\":2}]"),
    ] {
        let mut open = document(text);
        let object = if text.starts_with('[') {
            open.inside(1, &[])
        } else {
            open.root()
        };
        let deleted = open.bulk(&object, &[0], Action::Delete);
        let second = records(&object)[1].start;
        open.change(&object, second, rename(&[], "b"));
        open.revert(deleted);
        assert_eq!(open.saved(), saved);
    }
    let mut open = document("[{\"a\":1,\"a\":2}]");
    let (root, object) = (open.root(), open.inside(1, &[]));
    let deleted = open.bulk(&object, &[0], Action::Delete);
    open.change(&root, 1, rename(&[key("a")], "b"));
    open.revert(deleted);
    assert_eq!(open.saved(), "[{\"b\":1,\"b\":2}]");
}

/// When a change is taken back, an earlier one can delete what a later one has in its set. It
/// is deleted once all the same.
#[test]
fn deleted_records_count_once() {
    let mut open = lines("{\"a\":1,\"b\":2,\"d\":3}\n");
    let (root, object) = (open.root(), open.inside(0, &[]));
    let renamed = open.bulk(&root, &[0], rename_all("a", "c"));
    open.bulk(&root, &[0], remove_all("a"));
    open.change(&root, 0, set(&[key("d")], "4"));
    open.bulk(&object, &[0, 1], Action::Delete);
    let count = |open: &Opened| open.changes.overlay().over(&object).deleted();
    assert_eq!(count(&open), 2);
    open.revert(renamed);
    assert_eq!(count(&open), 2);
    assert_eq!(open.saved(), "{\"d\":4}\n");
}

/// Which of the deleted members are in the set of a later change is read from the file. Whoever
/// holds a lock is told that before.
#[test]
fn how_many_are_deleted_is_not_known_before_it_is_read() {
    let bytes = Counting::new(b"{\"a\":1,\"b\":2,\"d\":3}\n".to_vec());
    let mut open = lines_of(Arc::clone(&bytes) as _);
    let (root, object) = (open.root(), open.inside(0, &[]));
    let renamed = open.bulk(&root, &[0], rename_all("a", "c"));
    open.bulk(&root, &[0], remove_all("a"));
    open.change(&root, 0, set(&[key("d")], "4"));
    open.bulk(&object, &[0, 1], Action::Delete);
    open.revert(renamed);
    let laid = open.changes.overlay().over(&object);
    assert!(!laid.is_known(), "the record around it is not read");
    laid.inserted(&Cancel::new()).expect("it reads");
    let reads = || bytes.reads.load(Ordering::Relaxed);
    let before = reads();
    assert!(!laid.is_known());
    assert_eq!(reads(), before, "the question itself reads");
    assert_eq!(laid.deleted(), 2);
    assert!(reads() > before, "nothing had to be read");
    let before = reads();
    assert!(laid.is_known());
    assert_eq!((laid.deleted(), reads()), (2, before));
}

/// A bulk change puts the same object in place of a value, or as a new member when that value
/// goes, or beside it. A member of the object that has got another name keeps it.
#[test]
fn a_rename_stays_with_its_member() {
    let mut open = lines("{\"a\":1}\n");
    let root = open.root();
    let renamed = open.bulk(&root, &[0], rename_all("a", "c"));
    open.bulk(&root, &[0], set_all("c", "{\"m\":2}"));
    open.change(&root, 0, rename(&[key("c"), key("m")], "k"));
    open.revert(renamed);
    assert_eq!(open.saved(), "{\"a\":1,\"c\":{\"k\":2}}\n");

    let mut open = lines("{\"a\":1}\n");
    let root = open.root();
    let added = open.bulk(&root, &[0], set_all("c", "0"));
    open.bulk(&root, &[0], set_all("c", "{\"m\":2}"));
    open.change(&root, 0, rename(&[key("c"), key("m")], "k"));
    open.revert(added);
    assert_eq!(open.saved(), "{\"a\":1,\"c\":{\"k\":2}}\n");
}

/// What one bulk change adds, one over a list further out takes away again. Then nothing is
/// marked, whichever container somebody looks at.
#[test]
fn what_comes_and_goes_is_not_marked() {
    let mut open = lines("[[{}]]\n");
    let (root, outer) = (open.root(), open.inside(0, &[]));
    let inner = open.inside(0, &[item(0)]);
    open.bulk(&inner, &[0], set_all("a", "1"));
    assert_eq!(open.seen(&root), [edited("[[{\"a\":1}]]")]);
    open.bulk(&outer, &[0], remove_all("[0].a"));
    for (at, text) in [(&root, "[[{}]]"), (&outer, "[{}]"), (&inner, "{}")] {
        assert_eq!(open.seen(at), [untouched(text)]);
    }
}

/// A list that is deleted looks as it did before that. When it is deleted earlier than
/// before, because another change was taken back, a bulk change that came later does nothing in
/// it, neither to records of the file nor to new ones.
#[test]
fn a_bulk_change_in_a_deleted_list_rests() {
    let mut open = lines("{\"a\":[{\"v\":1}]}\n");
    let (root, object) = (open.root(), open.inside(0, &[]));
    let list = open.inside(0, &[key("a")]);
    open.new_record(&list, None, insert("{\"v\":2}"));
    let member = records(&object)[0].start;
    let renamed = open.change(&object, member, rename(&[], "b"));
    open.bulk(&root, &[0], remove_all("a"));
    let new = RecordId::Inserted {
        after: None,
        sequence: 1,
    };
    let both = set_of(&list, &[0], &[new]);
    open.try_bulk(&list, both, set_all("v", "3")).expect("made");
    assert_eq!(open.saved(), "{\"b\":[{\"v\":3},{\"v\":3}]}\n");
    open.revert(renamed);
    assert_eq!(open.saved(), "{}\n");
    assert_eq!(open.seen(&object), [deleted("[{\"v\":2},{\"v\":1}]")]);
}

/// The same when the list goes with a member that a bulk change takes out, and somebody looks at
/// the list itself.
#[test]
fn a_bulk_change_in_a_list_that_goes_earlier_rests() {
    let mut open = lines("{\"a\":{\"v\":1},\"d\":2}\n");
    let (root, object) = (open.root(), open.inside(0, &[]));
    let list = open.inside(0, &[key("a")]);
    let member = records(&object)[0].start;
    let renamed = open.change(&object, member, rename(&[], "b"));
    open.bulk(&root, &[0], remove_all("a"));
    // After this one the record is worked out for good.
    open.change(&root, 0, set(&[key("d")], "4"));
    open.bulk(&list, &[0], set_all("", "3"));
    assert_eq!(open.saved(), "{\"b\":{\"v\":3},\"d\":4}\n");
    open.revert(renamed);
    assert_eq!(open.saved(), "{\"d\":4}\n");
    assert_eq!(open.seen(&list), [deleted("1")]);
}

/// Makes the first change of a line and what `more` adds, takes the first one back, and gives
/// the text that is saved.
fn without_the_first(text: &str, more: impl Fn(&mut Opened, &Place) -> u64) -> String {
    let mut open = lines(&format!("{text}\n"));
    let root = open.root();
    let first = more(&mut open, &root);
    open.revert(first);
    open.saved().trim_end().to_owned()
}

/// A value has a name of its own and one for each change that has put its text there. An edit
/// stays with it, whichever of them are left when an earlier change is taken back. Here the
/// value replaced another one, and then it is a new member.
#[test]
fn an_edit_stays_with_a_value_that_gets_new() {
    let saved = without_the_first("{\"cost\":1}", |open, root| {
        let first = open.bulk(root, &[0], set_all("price", "0"));
        open.bulk(root, &[0], set_all("price", "1"));
        open.change(root, 0, set(&[key("price")], "5"));
        first
    });
    assert_eq!(saved, "{\"cost\":1,\"price\":5}");
}

/// It was a new member, and then it takes the place of a value.
#[test]
fn an_edit_stays_with_a_value_that_was_new() {
    let saved = without_the_first("{\"price\":1}", |open, root| {
        let first = open.bulk(root, &[0], remove_all("price"));
        open.bulk(root, &[0], set_all("price", "0"));
        open.change(root, 0, set(&[key("price")], "5"));
        open.change(root, 0, set(&[key("price")], "6"));
        first
    });
    assert_eq!(saved, "{\"price\":6}");
}

/// Where that value has come from makes no difference: it stands in the file, or a single change or
/// a bulk change has brought it. The edit stays with the text of the bulk change that was edited.
#[test]
fn an_edit_stays_wherever_the_replaced_value_came_from() {
    let of_item = |name: &str| [item(0), key(name)];
    let sets = |open: &mut Opened, root: &Place, path: &str, text: &str| {
        open.bulk(root, &[0], set_all(path, text))
    };
    type Bring<'a> = &'a dyn Fn(&mut Opened, &Place);
    let brings: [(&str, Bring<'_>); 3] = [
        ("[{\"n\":1,\"n\":2}]", &|_, _| ()),
        ("[0]", &|open, root| {
            open.change(root, 0, set(&[item(0)], "{\"n\":1,\"n\":2}"));
        }),
        ("[0]", &|open, root| {
            open.bulk(root, &[0], set_all("[0]", "{\"n\":1,\"n\":2}"));
        }),
    ];
    let edits: [(&[NewChange], &str); 5] = [
        (&[rename_nth(&of_item("n"), "a", 1)], "\"a\":{\"x\":1}"),
        (&[set(&of_item("n"), "5")], "\"n\":5"),
        (
            &[
                rename_nth(&of_item("n"), "a", 1),
                set(&[item(0), key("a"), key("x")], "5"),
            ],
            "\"a\":{\"x\":5}",
        ),
        (
            &[
                set(&[item(0), key("n"), key("x")], "5"),
                rename_nth(&of_item("n"), "a", 1),
            ],
            "\"a\":{\"x\":5}",
        ),
        (
            &[rename(&[item(0), key("n"), key("x")], "n")],
            "\"n\":{\"n\":1}",
        ),
    ];
    for (at, (text, bring)) in brings.iter().enumerate() {
        for (edit, (changes, member)) in edits.iter().enumerate() {
            let mut open = lines(&format!("{text}\n"));
            let root = open.root();
            bring(&mut open, &root);
            let gone = sets(&mut open, &root, "[0]", "{}");
            sets(&mut open, &root, "[].n", "{\"x\":1}");
            for change in *changes {
                open.change(&root, 0, change.clone());
            }
            let before = format!("[{{{member}}}]\n");
            assert_eq!(open.saved(), before, "{at} {edit}");
            open.revert(gone);
            // Of two members with one name a bulk change sets the last one, and that was edited.
            let after = format!("[{{\"n\":1,{member}}}]\n");
            assert_eq!(open.saved(), after, "{at} {edit}");
            assert_eq!(resting(&open), [], "{at} {edit}");
            assert!(open.undo());
            assert_eq!(open.saved(), before, "{at} {edit}");
            assert!(open.redo());
            assert_eq!(open.saved(), after, "{at} {edit}");
        }
    }
}

/// The same when the new member was set once more, and its first text goes as well.
#[test]
fn an_edit_stays_with_a_member_that_was_set_twice() {
    for is_brought in [false, true] {
        let text = if is_brought { "[0]" } else { "[{\"n\":1}]" };
        let mut open = lines(&format!("{text}\n"));
        let root = open.root();
        let bulk =
            |open: &mut Opened, path: &str, text: &str| open.bulk(&root, &[0], set_all(path, text));
        if is_brought {
            bulk(&mut open, "[0]", "{\"n\":1}");
        }
        let empty = bulk(&mut open, "[0]", "{}");
        let first = bulk(&mut open, "[].n", "1");
        bulk(&mut open, "[].n", "2");
        open.change(&root, 0, set(&[item(0), key("n")], "5"));
        for seq in [first, empty] {
            open.revert(seq);
            assert_eq!(open.saved(), "[{\"n\":5}]\n", "{is_brought}");
            assert_eq!(resting(&open), [], "{is_brought}");
        }
    }
}

/// The same when two bulk changes have set the new member, and the first of them goes as well.
#[test]
fn an_edit_stays_with_a_member_that_was_new_twice() {
    let mut open = lines("{\"price\":1}\n");
    let root = open.root();
    let removed = open.bulk(&root, &[0], remove_all("price"));
    let first = open.bulk(&root, &[0], set_all("price", "0"));
    open.bulk(&root, &[0], set_all("price", "2"));
    open.change(&root, 0, set(&[key("price")], "5"));
    for seq in [removed, first] {
        open.revert(seq);
        assert_eq!(open.saved(), "{\"price\":5}\n");
        assert_eq!(resting(&open), []);
    }
}

/// The value whose place it took is there again, under another name.
#[test]
fn an_edit_stays_when_the_old_value_is_back() {
    for is_bulk in [false, true] {
        let saved = without_the_first("{\"cost\":1}", |open, root| {
            let first = if is_bulk {
                open.bulk(root, &[0], rename_all("cost", "price"))
            } else {
                open.change(root, 0, rename(&[key("cost")], "price"))
            };
            open.bulk(root, &[0], set_all("price", "0"));
            open.change(root, 0, set(&[key("price")], "5"));
            first
        });
        assert_eq!(saved, "{\"cost\":1,\"price\":5}");
    }
}

/// An edit that goes elsewhere takes the one after it along.
#[test]
fn an_edit_stays_with_the_one_before_it() {
    let mut open = lines("{\"a\":1}\n");
    let root = open.root();
    let renamed = open.change(&root, 0, rename(&[key("a")], "b"));
    let brought = open.bulk(&root, &[0], set_all("b", "0"));
    open.change(&root, 0, set(&[key("b")], "2"));
    open.revert(renamed);
    assert_eq!(open.saved(), "{\"a\":1,\"b\":2}\n");
    open.change(&root, 0, set(&[key("b")], "3"));
    open.revert(brought);
    assert_eq!(open.saved(), "{\"a\":3}\n");
}

/// The same inside of what a bulk change has brought into an object that has several names: any
/// of them can be the one that is left.
#[test]
fn an_edit_stays_inside_of_what_was_brought() {
    let inside = [key("p"), key("q"), key("v")];
    for goes in [0, 1] {
        let saved = without_the_first("{\"c\":1}", |open, root| {
            let both = ["{\"q\":0}", "{\"q\": 0, \"r\": 0}"];
            let both = both.map(|text| open.bulk(root, &[0], set_all("p", text)));
            open.bulk(root, &[0], set_all("p.q", "{\"v\":1}"));
            open.change(root, 0, set(&inside, "5"));
            open.change(root, 0, rename(&inside, "w"));
            both[goes]
        });
        let left = ["{\"q\": {\"w\":5}, \"r\": 0}", "{\"q\":{\"w\":5}}"][goes];
        assert_eq!(saved, format!("{{\"c\":1,\"p\":{left}}}"));
    }
}

/// And when the object had taken the place of one that is somewhere else then.
#[test]
fn an_edit_stays_inside_when_the_old_object_is_back() {
    let saved = without_the_first("{\"b\":{\"w\":1}}", |open, root| {
        let first = open.change(root, 0, rename(&[key("b")], "a"));
        open.bulk(root, &[0], set_all("a", "{}"));
        open.bulk(root, &[0], set_all("a.v", "{\"x\":1}"));
        open.change(root, 0, set(&[key("a"), key("v"), key("x")], "5"));
        first
    });
    assert_eq!(saved, "{\"b\":{\"w\":1},\"a\":{\"v\":{\"x\":5}}}");
}

/// Two members of one object had the same name, one after the other, and a bulk change has set each
/// of them when it was its turn. An edit belongs to the one that was edited, and never goes to the
/// other one.
#[test]
fn an_edit_never_goes_to_another_member() {
    let edited = |bulks: &[Action], edit: NewChange| {
        let text = "{\"n\":1,\"o\":{}}\n";
        let mut open = lines(text);
        let (root, object) = (open.root(), open.inside(0, &[]));
        let gone = open.change(&object, find(text, "\"n\""), NewChange::Delete);
        open.change(&object, find(text, "\"o\""), rename(&[], "n"));
        for bulk in bulks {
            open.bulk(&root, &[0], bulk.clone());
        }
        let edit = open.change(&root, 0, edit);
        open.revert(gone);
        let rests = resting(&open).contains(&edit);
        let saved = open.saved();
        assert!(open.undo() && open.redo());
        assert_eq!(open.saved(), saved);
        (saved.trim_end().to_owned(), rests)
    };
    let null = || set_all("n", "null");
    let object = || set_all("n", "{\"x\":1}");
    let is = |saved: &str, rests| (saved.to_owned(), rests);
    // The member is there, by its name of before.
    let nine = || set_one("n", "9");
    assert_eq!(edited(&[null()], nine()), is("{\"n\":null,\"o\":9}", false));
    let two = [set_all("n", "2"), null()];
    assert_eq!(edited(&two, nine()), is("{\"n\":null,\"o\":9}", false));
    let renamed = rename(&[key("n")], "p");
    assert_eq!(
        edited(&[null()], renamed),
        is("{\"n\":null,\"p\":{}}", false)
    );
    // What was edited in the new text is in it no more, however deep it was.
    let inside = |path: &[&str]| {
        let path: Vec<PathStep> = path.iter().map(|name| key(name)).collect();
        set(&path, "9")
    };
    let saved = is("{\"n\":{\"x\":1},\"o\":{}}", true);
    assert_eq!(edited(&[object()], inside(&["n", "x"])), saved);
    let added = [object(), set_all("n.y", "{\"z\":2}")];
    let saved = is("{\"n\":{\"x\":1,\"y\":{\"z\":2}},\"o\":{}}", true);
    assert_eq!(edited(&added, inside(&["n", "y", "z"])), saved);
    assert_eq!(edited(&added, inside(&["n", "y"])), saved);
    let deeper = [set_all("n", "{\"x\":{}}"), set_all("n.x.y", "{\"z\":2}")];
    let saved = is("{\"n\":{\"x\":{\"y\":{\"z\":2}}},\"o\":{}}", true);
    assert_eq!(edited(&deeper, inside(&["n", "x", "y", "z"])), saved);
    let replaced = [object(), set_all("n.x", "{\"z\":2}")];
    let saved = is("{\"n\":{\"x\":{\"z\":2}},\"o\":{}}", true);
    assert_eq!(edited(&replaced, inside(&["n", "x", "z"])), saved);
    assert_eq!(edited(&replaced, inside(&["n", "x"])), saved);
}

/// The other member can also be one that an earlier bulk change has added.
#[test]
fn an_edit_never_goes_to_a_member_that_was_added() {
    for (new, path, expected, is_there) in [
        ("null", &["n"][..], "{\"o\":9,\"n\":null}", true),
        (
            "{\"x\":1}",
            &["n", "x"],
            "{\"o\":{},\"n\":{\"x\":1}}",
            false,
        ),
    ] {
        let text = "{\"o\":{}}\n";
        let mut open = lines(text);
        let (root, object) = (open.root(), open.inside(0, &[]));
        open.bulk(&root, &[0], set_all("n", "0"));
        let gone = open.bulk(&root, &[0], remove_all("n"));
        open.change(&object, find(text, "\"o\""), rename(&[], "n"));
        open.bulk(&root, &[0], set_all("n", new));
        let path: Vec<PathStep> = path.iter().map(|name| key(name)).collect();
        let edit = open.change(&root, 0, set(&path, "9"));
        open.revert(gone);
        assert_eq!(open.saved().trim_end(), expected);
        assert_eq!(resting(&open).contains(&edit), !is_there);
    }
}

/// Each bulk change sets a value in the text of the one before. A step that looks at all of them
/// looks at each once, and not at all the ways that lead to it: these would be more than anybody
/// can wait for.
#[test]
fn many_bulk_changes_inside_of_each_other_are_compared_once() {
    let (told, hears) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for levels in [60, 900] {
            let mut open = lines("{\"n\":{\"x\":0},\"z\":1}\n");
            let root = open.root();
            let first = open.change(&root, 0, set_one("z", "2"));
            let mut path = String::from("n");
            for _ in 0..levels {
                open.bulk(&root, &[0], set_all(&path, "{\"x\":0}"));
                path += ".x";
            }
            let way: Vec<PathStep> = path.split('.').map(key).collect();
            let edit = open.change(&root, 0, set(&way, "5"));
            open.revert(first);
            let (before, behind) = ("{\"x\":".repeat(levels), "}".repeat(levels));
            let expected = format!("{{\"n\":{before}5{behind},\"z\":1}}\n");
            let is_right = open.saved() == expected && !resting(&open).contains(&edit);
            told.send((levels, is_right)).expect("somebody waits");
        }
    });
    for levels in [60, 900] {
        let said = hears.recv_timeout(std::time::Duration::from_secs(60));
        assert_eq!(said, Ok((levels, true)));
    }
}

/// A value keeps not all of its names. When the text that was edited stands somewhere else, and its
/// name is among those that are lost, the edit rests, and does not go to the first value.
#[test]
fn an_edit_of_a_value_with_many_texts_never_goes_to_another_one() {
    // A record of the file, a new one, and a new item that is changed from the record around it.
    for (kind, is_single) in [
        (0, false),
        (0, true),
        (1, false),
        (1, true),
        (2, false),
        (2, true),
    ] {
        let mut open = lines(["{\"cost\":1}\n", "0\n", "{\"l\":[]}\n"][kind]);
        let root = open.root();
        let new = match kind {
            0 => RecordId::File(0),
            1 => open.new_record(&root, Some(RecordId::File(0)), insert("{\"cost\":1}")),
            _ => {
                let list = open.inside(0, &[key("l")]);
                open.new_record(&list, None, insert("{\"cost\":1}"));
                RecordId::File(0)
            }
        };
        let way = |name: &str| match kind {
            2 => vec![key("l"), item(0), key(name)],
            _ => vec![key(name)],
        };
        let set_of_all = match new {
            RecordId::File(_) => set_of(&root, &[0], &[]),
            new @ RecordId::Inserted { .. } => set_of(&root, &[], &[new]),
        };
        let bulk = |open: &mut Opened, text: &str| {
            let action = set_all(if kind == 2 { "l[].price" } else { "price" }, text);
            let made = open.try_bulk(&root, set_of_all.clone(), action);
            made.expect("made").seq.expect("a number")
        };
        let look = |open: &Opened, expected: &str, rests: &[u64]| {
            let text = match new {
                RecordId::File(_) => open.seen(&root)[0].1.clone(),
                RecordId::Inserted { .. } => open.new_ones(&root)[0].1.clone(),
            };
            let expected = if kind == 2 {
                format!("{{\"l\":[{expected}]}}")
            } else {
                expected.to_owned()
            };
            assert_eq!(text, expected, "{kind} {is_single}");
            assert_eq!(resting(open), rests, "{kind} {is_single}");
        };
        let renamed = open.change_new(&root, new, rename(&way("cost"), "price"));
        let mut earlier = vec![renamed];
        let first = bulk(&mut open, "0");
        for text in 100..132 {
            let text = text.to_string();
            earlier.push(if is_single {
                open.change_new(&root, new, set(&way("price"), &text))
            } else {
                bulk(&mut open, &text)
            });
        }
        let edit = open.change_new(&root, new, set(&way("price"), "5"));
        let (last, others) = earlier.split_last().expect("some");
        let (last_one, others) = others.split_last().expect("some");
        for seq in others {
            open.revert(*seq);
            look(&open, "{\"cost\":1,\"price\":5}", &[]);
        }
        // The last text stands on that of the first bulk change alone, whose name it does not
        // know. A single change rests then, too, and a bulk change is made in any case.
        open.revert(*last_one);
        let price = if is_single { "0" } else { "131" };
        let rests = [*last, edit];
        let expected = format!("{{\"cost\":1,\"price\":{price}}}");
        look(&open, &expected, &rests[usize::from(!is_single)..]);
        open.revert(*last);
        look(&open, "{\"cost\":1,\"price\":0}", &[edit]);
        // Also when the first value is edited itself.
        open.change_new(&root, new, set(&way("cost"), "7"));
        look(&open, "{\"cost\":7,\"price\":0}", &[edit]);
        assert!(open.undo());
        // Without that text the first value is the only one that is left.
        open.revert(first);
        look(&open, "{\"cost\":5}", &[]);
    }
}

/// A member that came later is no text that the value had, however often it was set.
#[test]
fn an_edit_of_a_value_with_many_texts_does_not_rest_for_a_later_member() {
    for times in [1, 2] {
        let mut open = lines("{\"a\":1}\n");
        let root = open.root();
        let texts: Vec<u64> = (100..133)
            .map(|text| open.bulk(&root, &[0], set_all("a", &text.to_string())))
            .collect();
        for text in 0..times {
            open.bulk(&root, &[0], set_all("late", &text.to_string()));
        }
        open.change(&root, 0, set_one("a", "5"));
        for seq in texts {
            open.revert(seq);
        }
        assert_eq!(
            open.saved(),
            format!("{{\"a\":5,\"late\":{}}}\n", times - 1)
        );
        assert_eq!(resting(&open), []);
    }
}

/// A text has one name for each name of the object that got it. When these are so many that some
/// are lost, the text is still found by the one that is left, and the edit stays with it. Each bulk
/// change gives an item or a member one more: with 31 texts it has 32, with 32 it would have 33,
/// and with 63 it would have 64.
#[test]
fn an_edit_stays_in_an_object_with_many_texts() {
    for (text, object, member, before, behind) in [
        ("[0]", "[0]", "[0].n", "[", "]"),
        ("{\"o\":0}", "o", "o.n", "{\"o\":", "}"),
    ] {
        for case in (0..160).chain(240..264) {
            let (earlier, is_renamed, was_there) = (case / 4, case % 2 == 1, case % 4 > 1);
            let mut open = lines(&format!("{text}\n"));
            let root = open.root();
            let mut brings = |text: &str| open.bulk(&root, &[0], set_all(object, text));
            for text in 0..earlier {
                brings(&(100 + text).to_string());
            }
            brings("{\"n\":1}");
            let gone = brings(if was_there { "{\"n\":3}" } else { "{}" });
            open.bulk(&root, &[0], set_all(member, "2"));
            let step = if object == "o" { key("o") } else { item(0) };
            let way = [step, key("n")];
            let (edit, edited) = if is_renamed {
                (rename(&way, "a"), "{\"a\":2}")
            } else {
                (set(&way, "5"), "{\"n\":5}")
            };
            open.change(&root, 0, edit);
            let expected = format!("{before}{edited}{behind}\n");
            assert_eq!(open.saved(), expected);
            open.revert(gone);
            assert_eq!(open.saved(), expected, "{text} {case}");
            assert_eq!(resting(&open), [], "{text} {case}");
        }
    }
}

/// The same when the text that was edited goes, and the one before it is there again.
#[test]
fn an_edit_stays_with_an_older_text_in_an_object_with_many_texts() {
    for earlier in 0..40 {
        let mut open = lines("[0]\n");
        let root = open.root();
        for text in 0..earlier {
            open.bulk(&root, &[0], set_all("[0]", &(100 + text).to_string()));
        }
        open.bulk(&root, &[0], set_all("[0]", "{}"));
        open.bulk(&root, &[0], set_all("[0].n", "1"));
        let gone = open.bulk(&root, &[0], set_all("[0].n", "2"));
        open.change(&root, 0, set(&[item(0), key("n")], "5"));
        open.revert(gone);
        assert_eq!(open.saved(), "[{\"n\":5}]\n", "{earlier}");
        assert_eq!(resting(&open), [], "{earlier}");
    }
}

/// The texts of an item go to the one before it when a new item goes. The edit stays with the item
/// that was edited.
#[test]
fn an_edit_stays_with_an_item_whose_texts_went_to_its_neighbour() {
    for case in 0..80 {
        let (earlier, has_member) = (case / 2, case % 2 == 1);
        let mut open = lines("[8,9]\n");
        let root = open.root();
        let list = open.inside(0, &[]);
        let last = RecordId::File(records(&list)[1].start);
        open.new_record(&list, Some(last), insert("7"));
        let inserted = open.changes.list().last().expect("it is there").seq;
        for text in 0..=earlier {
            let text = format!("{{\"b\":{text}}}");
            open.bulk(&root, &[0], set_all("[-2]", &text));
        }
        let mut brought = format!("{{\"b\":{earlier}}}");
        if has_member {
            // It stands in the text, which has two parts then.
            open.bulk(&root, &[0], set_all("[].n", "1"));
            brought = format!("{{\"b\":{earlier},\"n\":1}}");
        }
        let edit = open.change(&root, 0, set(&[item(1)], "5"));
        assert_eq!(open.saved(), "[8,5,7]\n");
        open.revert(inserted);
        assert_eq!(open.saved(), format!("[{brought},5]\n"), "{case}");
        assert!(!resting(&open).contains(&edit), "{case}");
    }
}

/// The text goes from one member to another, and the object around it has lost most of its texts.
/// The edit goes with the text, and not to the member whose place that had taken.
#[test]
fn an_edit_goes_with_its_text_in_an_object_with_many_texts() {
    for has_later in [false, true] {
        let mut open = lines("[{\"o\":0}]\n");
        let root = open.root();
        let bulk =
            |open: &mut Opened, path: &str, text: &str| open.bulk(&root, &[0], set_all(path, text));
        let texts = ["{\"o\":0}", "101", "{}", "103", "104", "{\"o\":5}"];
        let around = texts.map(|text| bulk(&mut open, "[0]", text));
        bulk(&mut open, "[0].o", "{}");
        bulk(&mut open, "[0].o", "{ }");
        bulk(&mut open, "[0].o.z", "1");
        let way = |name: &str| [item(0), key("o"), key(name)];
        open.change(&root, 0, set(&way("z"), "3"));
        let renamed = open.change(&root, 0, rename(&way("z"), "n"));
        bulk(&mut open, "[0].o.n", "20");
        open.change(&root, 0, set(&way("n"), "5"));
        // A later text lies on the one that was edited.
        if has_later {
            bulk(&mut open, "[0].o.n", "21");
        }
        for seq in [renamed, around[1], around[5], around[4], around[3]] {
            open.revert(seq);
        }
        let shown = if has_later { 21 } else { 5 };
        assert_eq!(
            open.saved(),
            format!("[{{\"o\":{{\"z\":3,\"n\":{shown}}}}}]\n")
        );
        assert_eq!(resting(&open), []);
    }
}

/// An item that came with a text began under several names, and any of them can be the one that is
/// left: here the object around its list is a new member then.
#[test]
fn an_edit_stays_in_an_item_whose_object_is_a_new_member() {
    let saved = without_the_first("{\"b\":1}", |open, root| {
        let first = open.change(root, 0, rename(&[key("b")], "a"));
        open.bulk(root, &[0], set_all("a", "{}"));
        open.bulk(root, &[0], set_all("a.l", "[0]"));
        open.bulk(root, &[0], set_all("a.l[0]", "{\"n\":1}"));
        let way = [key("a"), key("l"), item(0), key("n")];
        open.change(root, 0, set(&way, "5"));
        first
    });
    assert_eq!(saved, "{\"b\":1,\"a\":{\"l\":[{\"n\":5}]}}");
}

/// The same when the text of the neighbour has a member that a bulk change sets, too.
#[test]
fn an_edit_stays_with_an_item_beside_one_with_a_set_member() {
    for (earlier, is_set) in (0..40).flat_map(|n| [(n, false), (n, true)]) {
        let mut open = lines("[8,9]\n");
        let root = open.root();
        let list = open.inside(0, &[]);
        let last = RecordId::File(records(&list)[1].start);
        open.new_record(&list, Some(last), insert("7"));
        let inserted = open.changes.list().last().expect("it is there").seq;
        if is_set {
            open.bulk(&root, &[0], set_all("[1]", "5"));
        }
        for text in 0..earlier {
            open.bulk(&root, &[0], set_all("[-2]", &(100 + text).to_string()));
        }
        open.bulk(&root, &[0], set_all("[-2]", "{\"n\":1}"));
        open.bulk(&root, &[0], set_all("[].n", "2"));
        open.change(&root, 0, set(&[item(1)], "9999"));
        open.revert(inserted);
        assert_eq!(open.saved(), "[{\"n\":2},9999]\n", "{earlier}");
        assert_eq!(resting(&open), [], "{earlier}");
    }
}

/// All texts of an item are taken back, and beside its list a member had come and gone. The edit is
/// on the first value then.
#[test]
fn an_edit_stays_with_an_item_whose_texts_are_all_taken_back() {
    for count in 0..30 {
        let mut open = lines("{\"l\":[0,0]}\n");
        let root = open.root();
        open.bulk(&root, &[0], set_all("c", "1"));
        let texts = (0..count).map(|text| set_all("l[0]", &(100 + text).to_string()));
        let texts: Vec<u64> = texts.map(|action| open.bulk(&root, &[0], action)).collect();
        open.change(&root, 0, set(&[key("l"), item(0)], "9999"));
        open.bulk(&root, &[0], remove_all("c"));
        for seq in texts {
            open.revert(seq);
        }
        assert_eq!(open.saved(), "{\"l\":[9999,0]}\n", "{count}");
        assert_eq!(resting(&open), [], "{count}");
    }
}

/// An edit that found nothing to change when it was made again is left out of the file, and it is
/// marked, also when its value can be found in what is there now. Undo, redo and a discard take
/// the mark along.
#[test]
fn an_edit_that_was_not_made_again_is_marked() {
    for (text, path, way) in [
        ("{\"b\":0}", "b", vec![key("b")]),
        ("{\"l\":[0,0]}", "l[0]", vec![key("l"), item(0)]),
    ] {
        let mut open = lines(&format!("{text}\n"));
        let root = open.root();
        let added = open.bulk(&root, &[0], set_all("c", "1"));
        let texts: Vec<u64> = (100..131)
            .map(|text| open.bulk(&root, &[0], set_all(path, &text.to_string())))
            .collect();
        let edit = open.change(&root, 0, set(&way, "9999"));
        open.bulk(&root, &[0], remove_all("c"));
        let written = open.saved();
        assert!(written.contains("9999"), "{written}");
        assert_eq!(resting(&open), []);
        let (last, others) = texts.split_last().expect("some");
        for seq in others {
            open.revert(*seq);
        }
        assert_eq!((open.saved(), resting(&open)), (written.clone(), vec![]));
        open.revert(*last);
        let without = format!("{text}\n");
        let is_left_out = |open: &Opened| {
            assert_eq!(open.saved(), without);
            assert_eq!(resting(open), [edit]);
            // Whoever saves looks at a copy.
            let copy = open.changes.copy();
            let rests = copy.resting(&[edit], &Cancel::new());
            assert!(rests.expect("the file can be read").contains(&edit));
        };
        is_left_out(&open);
        assert!(open.undo());
        assert_eq!((open.saved(), resting(&open)), (written.clone(), vec![]));
        assert!(open.redo());
        is_left_out(&open);
        let discarded = open.step(Step::Discard).expect("discarded");
        assert!(discarded.is_changed);
        assert_eq!(resting(&open), []);
        assert!(open.undo());
        is_left_out(&open);
        // Without the member that came and went the value is found again.
        open.revert(added);
        assert!(open.saved().contains("9999"), "{}", open.saved());
        assert_eq!(resting(&open), []);
        assert!(open.undo());
        is_left_out(&open);
        // The edit itself goes with its mark, and comes back with it.
        open.revert(edit);
        assert_eq!(resting(&open), []);
        assert!(open.undo());
        is_left_out(&open);
    }
}

/// A deletion wants its member to be gone, so it does not rest when that is gone already.
#[test]
fn a_deletion_of_what_is_gone_already_is_not_marked() {
    let text = "{\"a\":1,\"b\":2}\n";
    let mut open = lines(text);
    let (root, object) = (open.root(), open.inside(0, &[]));
    let renamed = open.change(&root, 0, rename(&[key("a")], "o"));
    open.bulk(&root, &[0], rename_all("a", "b"));
    let deleted = open.change(&object, find(text, "\"b\""), NewChange::Delete);
    assert_eq!(open.saved(), "{\"o\":1}\n");
    open.revert(renamed);
    // The bulk change has taken the old `b` out.
    assert_eq!(open.saved(), "{\"b\":1}\n");
    assert!(!resting(&open).contains(&deleted));
}

/// And one that stands in the file is not marked, also when the name is lost by which it was made.
#[test]
fn an_edit_that_stands_in_the_file_is_not_marked() {
    for texts in 25..40 {
        let mut open = lines("{\"o\":0,\"b\":{\"n\":1}}\n");
        let root = open.root();
        let bulk =
            |open: &mut Opened, path: &str, text: &str| open.bulk(&root, &[0], set_all(path, text));
        let mut made: Vec<u64> = (0..texts)
            .map(|text| bulk(&mut open, "b", &(1_000 + text).to_string()))
            .collect();
        made.push(bulk(&mut open, "b", "{\"o\":{\"n\":3}}"));
        made.push(bulk(&mut open, "b", "{\"n\":1,\"z\":2}"));
        made.push(bulk(&mut open, "b.n", "{}"));
        open.change(&root, 0, set(&[key("b"), key("n")], "9999"));
        for seq in made
            .iter()
            .rev()
            .skip(3)
            .step_by(3)
            .chain([&made[made.len() - 1]])
        {
            open.revert(*seq);
        }
        assert!(open.saved().contains("9999"), "{texts}: {}", open.saved());
        assert_eq!(resting(&open), [], "{texts}");
    }
}

/// At the limit of the names, and beyond it, an edit is written, or it rests and says so. Each of
/// these has once gone wrong.
#[test]
fn an_edit_at_the_limit_of_the_names_is_written_or_rests() {
    // By hand a member takes the name of one that is gone, and that one is there again.
    for texts in [5, 29, 30, 31, 32, 33, 63] {
        let mut open = lines("{\"b\":0}\n");
        let root = open.root();
        for text in 0..texts {
            open.bulk(&root, &[0], set_all("b", &(1_000 + text).to_string()));
        }
        open.bulk(&root, &[0], set_all("a", "1"));
        let removed = open.bulk(&root, &[0], remove_all("a"));
        open.change(&root, 0, rename(&[key("b")], "a"));
        open.bulk(&root, &[0], set_all("a", "77"));
        open.change(&root, 0, set_one("a", "9999"));
        open.revert(removed);
        assert_eq!(open.saved(), "{\"b\":9999,\"a\":77}\n", "{texts}");
        assert_eq!(resting(&open), [], "{texts}");
    }
    let of_item = |texts: &[(&str, &str)], way: &[PathStep], back: &[usize]| {
        let mut open = lines("[{\"o\":0}]\n");
        let root = open.root();
        let made = texts.iter().map(|(path, text)| (*path, *text));
        let made: Vec<u64> = made
            .map(|(path, text)| open.bulk(&root, &[0], set_all(path, text)))
            .collect();
        open.change(&root, 0, set(way, "9999"));
        for at in back {
            open.revert(made[*at]);
        }
        (open.saved(), resting(&open))
    };
    let texts = [
        ("[0]", "{}"),
        ("[0]", "101"),
        ("[0]", "{\"o\":2}"),
        ("[0]", "{}"),
        ("[0]", "{\"o\":4}"),
        ("[0]", "{}"),
        ("[0].o", "{\"n\":4,\"z\":0}"),
        ("[0].o.n", "20"),
        ("[0].o.n", "77"),
    ];
    let way = |name: &str| [item(0), key("o"), key(name)];
    let expected = "[{\"o\":{\"n\":9999,\"z\":0}}]\n".to_owned();
    assert_eq!(of_item(&texts, &way("n"), &[8, 5]), (expected, Vec::new()));
    let texts = [
        ("[0]", "{}"),
        ("[0]", "102"),
        ("[0]", "{\"o\":5}"),
        ("[0].o", "{}"),
        ("[0].o", "{\"z\":1}"),
        ("[0].o.z", "20"),
        ("[0].o.z", "77"),
    ];
    let expected = "[{\"o\":{\"z\":9999}}]\n".to_owned();
    assert_eq!(of_item(&texts, &way("z"), &[4]), (expected, Vec::new()));
}

/// The member that comes back began in an older text than the one that was edited.
#[test]
fn an_edit_stays_with_a_member_that_an_older_text_had() {
    let mut open = lines("{\"p\":0}\n");
    let root = open.root();
    open.change(&root, 0, set_one("p", "{\"o\":0}"));
    open.bulk(&root, &[0], set_all("p.o", "{\"x\":0}"));
    let removed = open.bulk(&root, &[0], remove_all("p.o.x"));
    open.bulk(&root, &[0], set_all("p.o.x", "1"));
    open.bulk(&root, &[0], set_all("p.o.x", "2"));
    open.change(&root, 0, set(&[key("p"), key("o"), key("x")], "5"));
    open.revert(removed);
    assert_eq!(open.saved(), "{\"p\":{\"o\":{\"x\":5}}}\n");
    assert_eq!(resting(&open), []);
}

/// Which changes rest is found out for each at its own place, also when a value has so many names
/// that some are lost.
#[test]
fn many_edits_of_values_with_many_texts_are_looked_up() {
    let count = 3_000;
    let items = vec!["0"; count].join(",");
    let mut open = lines(&format!("[{items}]\n"));
    let root = open.root();
    for text in 100..133 {
        open.bulk(&root, &[0], set_all("[]", &text.to_string()));
    }
    for at in 0..count {
        open.change(&root, 0, set(&[item(at as u64)], "5"));
    }
    let started = std::time::Instant::now();
    assert_eq!(resting(&open), []);
    let taken = started.elapsed();
    assert!(taken < std::time::Duration::from_secs(1), "{taken:?}");
}

/// A single change on top of a bulk change makes that what the bulk change has made is there for
/// good. What this takes the place of was seen before: when another program has changed those
/// bytes meanwhile, it is said, and not hidden behind the new ones.
#[test]
fn a_change_on_top_does_not_hide_what_others_did() {
    let far = " ".repeat(3_000);
    let text = format!("{{\"a\":1,{far}\"b\":2}}\n");
    let bytes = Counting::new(text.into_bytes());
    let mut open = lines_of(Arc::clone(&bytes) as _);
    let root = open.root();
    open.change(&root, 0, set_one("a", "5"));
    open.bulk(&root, &[0], set_all("a", "6"));
    bytes.bytes.lock().expect("no thread has failed")[5] = b'7';
    let refused = open.add(&root, Some(RecordId::File(0)), set_one("b", "3"));
    assert_eq!(code(refused), ErrorCode::Changed);
    bytes.bytes.lock().expect("no thread has failed")[5] = b'1';
    open.change(&root, 0, set_one("b", "3"));
    assert_eq!(open.saved(), format!("{{\"a\":6,{far}\"b\":3}}\n"));
}

/// A member that came, and that was changed, and that a bulk change takes out again: the record
/// is what it was, and has no mark.
#[test]
fn a_record_that_is_itself_again_has_no_mark() {
    let mut open = lines("{\"a\":1}\n");
    let root = open.root();
    open.bulk(&root, &[0], set_all("b", "2"));
    open.change(&root, 0, set_one("b", "3"));
    assert_eq!(open.seen(&root), [edited("{\"a\":1,\"b\":3}")]);
    open.bulk(&root, &[0], remove_all("b"));
    assert_eq!(open.seen(&root), [untouched("{\"a\":1}")]);
}

/// Two bulk changes over the same items are not twice as many items.
#[test]
fn items_with_two_bulk_changes_count_once() {
    let mut open = document(&many_items(CURRENT_SPLICES_MAX * 3 / 5));
    let (root, inner) = (open.root(), open.inside(1, &[]));
    for text in ["2", "3"] {
        open.try_bulk(&inner, every(&inner, 1), set_all("a", text))
            .expect("made");
    }
    open.bulk(&root, &[0], set_all("", "4"));
    assert_eq!(open.saved(), "[4]");
}

/// Nothing in a list that is gone has a way to it, whatever took the list away.
#[test]
fn a_list_that_is_gone_has_no_ways() {
    let mut open = lines("{\"a\":[[1]]}\n");
    let (root, a) = (open.root(), open.inside(0, &[key("a")]));
    let item = RecordId::File(records(&a)[0].start);
    let way = |open: &Opened| {
        let overlay = open.changes.overlay();
        let way = overlay.path_in_file(&a, item, &[], &Cancel::new());
        way.expect("the file can be read").is_some()
    };
    assert!(way(&open));
    open.bulk(&root, &[0], set_all("a", "2"));
    assert!(!way(&open));
    assert!(open.undo() && way(&open));
    open.bulk(&root, &[0], Action::Delete);
    assert!(!way(&open));
    assert!(open.undo() && way(&open));
    open.change(&root, 0, NewChange::Delete);
    assert!(!way(&open));
}

/// A change can come to rest behind a bulk change that was made before it. It is there again
/// when that one goes.
#[test]
fn a_change_behind_an_earlier_bulk_change_comes_back() {
    let text = "{\"x\":{\"z\":1}}\n";
    let mut open = lines(text);
    let root = open.root();
    let renamed = open.bulk(&root, &[0], rename_all("x", "y"));
    let hides = open.bulk(&root, &[0], set_all("x", "9"));
    open.change(&root, 0, set(&[key("y"), key("z")], "7"));
    assert_eq!(open.saved(), "{\"y\":{\"z\":7},\"x\":9}\n");
    open.revert(renamed);
    assert_eq!(open.saved(), "{\"x\":9}\n");
    open.revert(hides);
    assert_eq!(open.saved(), "{\"x\":{\"z\":7}}\n");
}

/// What is too much for one look is not collected first: it ends where the limit is.
#[test]
fn a_look_ends_at_the_limit() {
    let bytes = Counting::new(many_items(5 * CURRENT_SPLICES_MAX / 2).into_bytes());
    let mut open = document_of(Arc::clone(&bytes) as _);
    let (root, inner) = (open.root(), open.inside(1, &[]));
    open.try_bulk(&inner, every(&inner, 1), set_all("a", "2"))
        .expect("made");
    let overlay = open.changes.overlay();
    let record = records(&root)[0];
    let before = bytes.read_bytes.load(Ordering::Relaxed);
    let whole = overlay
        .over(&root)
        .now(&record, Look::Whole, &Cancel::new());
    let refused = whole.map(|_| ()).map_err(|error| error.code());
    assert_eq!(refused, Err(ErrorCode::TooLarge));
    let read = bytes.read_bytes.load(Ordering::Relaxed) - before;
    assert!(read < bytes.size() * 7 / 10, "{read} of {}", bytes.size());
}

/// To rename a member on the screen, all names around it are looked at that are still there.
#[test]
fn a_member_among_a_million_deleted_ones_is_renamed() {
    for more in [0, 1] {
        let count = CURRENT_SPLICES_MAX + more;
        let text = format!("{{{}\"b\":2}}", "\"a\":1,".repeat(count));
        let mut open = document(&text);
        let root = open.root();
        let all = every(&root, 1);
        let b = text.len() as u64 - 6;
        // All but the last one.
        let chunk = chunks(&root);
        assert_eq!(chunk.len(), 2);
        let first = chunk[1].first.expect("known") as u32 - 1;
        let sets = vec![
            (chunk[0], first, (0..first).collect()),
            (
                chunk[1],
                count as u32 + 1 - first,
                (0..count as u32 - first).collect(),
            ),
        ];
        let set = Frozen::from_positions(sets, Vec::new());
        assert_eq!(set.count() + 1, all.count());
        open.try_bulk(&root, set, Action::Delete).expect("made");
        // The name is free.
        let renamed = open.add(&root, Some(RecordId::File(b)), rename(&[], "a"));
        if more == 0 {
            renamed.expect("the change is made");
            assert_eq!(open.saved(), "{\"a\":2}");
        } else {
            assert_eq!(code(renamed), ErrorCode::TooLarge);
        }
    }
}

/// Counts its reads, and can have other bytes from some moment on.
struct Counting {
    bytes: Mutex<Vec<u8>>,
    size: u64,
    reads: AtomicU64,
    read_bytes: AtomicU64,
}

impl Counting {
    fn new(bytes: Vec<u8>) -> Arc<Self> {
        Arc::new(Self {
            size: bytes.len() as u64,
            bytes: Mutex::new(bytes),
            reads: AtomicU64::new(0),
            read_bytes: AtomicU64::new(0),
        })
    }
}

impl ReadAt for Counting {
    fn size(&self) -> u64 {
        self.size
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let wanted = buffer.len() as u64;
        self.read_bytes.fetch_add(wanted, Ordering::Relaxed);
        let bytes = self.bytes.lock().expect("no thread has failed");
        bytes.read_at(offset, buffer)
    }
}

/// Of the record around a list that bulk changes have in their set, all is worked out once
/// for all that ask.
#[test]
fn a_record_around_a_list_is_read_once() {
    let items: Vec<String> = (1..=2_000).map(|n| format!("{{\"n\":{n}}}")).collect();
    let text = format!("{{\"items\":[{}]}}\n", items.join(","));
    let bytes = Counting::new(text.into_bytes());
    let mut open = lines_of(Arc::clone(&bytes) as _);
    let (root, list) = (open.root(), open.inside(0, &[key("items")]));
    open.bulk(&root, &[0], set_all("items[].n", "0"));
    let overlay = open.changes.overlay();
    let laid = overlay.over(&list);
    let records = records(&list);
    let look = bigjson_core::overlay::Look::Whole;
    let before = bytes.read_bytes.load(Ordering::Relaxed);
    std::thread::scope(|scope| {
        for part in records.chunks(500) {
            let laid = &laid;
            scope.spawn(move || {
                for record in part {
                    let now = laid.now(record, look, &Cancel::new());
                    let now = now.expect("it can be read").expect("it is edited");
                    assert_eq!(now.text.splices().len(), 1);
                }
            });
        }
    });
    let read = bytes.read_bytes.load(Ordering::Relaxed) - before;
    // Each look reads its own item a few times, to say what has changed in it. Four threads
    // that come at once can each have read all before one of them was done.
    let size = bytes.size();
    assert!(read < 40 * size, "{read} of {size}");
}

// ------------------------------------------------------------- for the writer

#[test]
fn every_edit_comes_once_in_order() {
    // Lines, a list and an object as the file, each with all kinds of changes in nested
    // containers.
    let line = "{\"a\":1,\"l\":[1,{\"b\":2},3]}";
    let text = [line; 4].join("\n") + "\n";
    let mut open = lines(&text);
    let root = open.root();
    let start = |n: usize| (n * (line.len() + 1)) as u64;
    let list = open.inside(start(1), &[key("l")]);
    open.change(&root, start(0), set_one("a", "9"));
    open.bulk(&root, &[0, 1, 2], set_all("c", "true"));
    let new = open.new_record(&root, Some(RecordId::File(start(0))), insert("[0]"));
    open.new_record(&root, Some(new), insert("[1]"));
    open.new_record(&root, None, insert("[2]"));
    open.change(&list, start(1) + 14, set_one("b", "7"));
    open.new_record(&list, None, insert("0"));
    open.bulk(&list, &[0, 2], Action::Delete);
    open.change(&root, start(2), NewChange::Delete);
    open.bulk(&root, &[1, 3], rename_all("a", "z"));
    let expected = "[2]\n{\"a\":9,\"l\":[1,{\"b\":2},3],\"c\":true}\n[0]\n[1]\n\
                    {\"z\":1,\"l\":[0,{\"b\":7}],\"c\":true}\n\
                    {\"z\":1,\"l\":[1,{\"b\":2},3]}\n";
    for threads in [1, 2, 5] {
        let file = open.file.bytes();
        let all = saved(&open.changes.overlay(), &*file, threads);
        assert_eq!(all, expected, "{threads} threads");
    }
    // Each new record is named where it starts.
    let mut ids = Vec::new();
    for edit in edits(&open.changes.overlay(), 1) {
        for (id, offset) in &edit.records {
            let text = String::from_utf8_lossy(&edit.splice.text[*offset as usize..]).into_owned();
            ids.push((id.to_string(), text.chars().take(3).collect::<String>()));
        }
    }
    let named = |id: &str, text: &str| (id.to_owned(), text.to_owned());
    let second = start(1) + 11;
    assert!(second > 0);
    assert_eq!(
        ids,
        [
            named("start+3", "[2]"),
            named("0+1", "[0]"),
            named("0+2", "[1]"),
            named("start+4", "0"),
        ]
    );

    let text = "{ \"x\": [ [1], [2] ], \"y\": {\"k\":1, \"k\":2}, \"z\": 3 }";
    let mut open = document(text);
    let root = open.root();
    let (x, y) = (open.inside(2, &[]), open.inside(find(text, "\"y\""), &[]));
    open.bulk(&x, &[0, 1], set_all("", "[5, 6]"));
    open.bulk(&y, &[1], set_all("", "0"));
    open.bulk(&root, &[1], remove_all("k"));
    open.change(&root, find(text, "\"z\""), rename(&[], "w"));
    open.new_record(&x, Some(RecordId::File(find(text, "[2]"))), insert("[7]"));
    assert_eq!(
        open.saved(),
        "{ \"x\": [ [5, 6], [5, 6], [7] ], \"y\": {}, \"w\": 3 }"
    );
    open.bulk(&root, &[2], Action::Delete);
    assert_eq!(
        open.saved(),
        "{ \"x\": [ [5, 6], [5, 6], [7] ], \"y\": {} }"
    );
}

#[test]
fn an_item_goes_with_one_comma() {
    let list = "[\n  1,\n  {\"a\": 2},\n  3,\n  4\n]\n";
    let object = "{\n  \"a\": 1,\n  \"b\": 2,\n  \"c\": 3,\n  \"d\": 4\n}\n";
    for (text, items) in [
        (list, ["1", "{\"a\": 2}", "3", "4"]),
        (object, ["\"a\": 1", "\"b\": 2", "\"c\": 3", "\"d\": 4"]),
    ] {
        let brackets = (&text[..1], &text[text.len() - 2..]);
        for gone in 0..16_usize {
            let places: Vec<usize> = (0..4).filter(|at| gone >> at & 1 == 1).collect();
            let left = (0..4).filter(|at| !places.contains(at));
            let left: Vec<&str> = left.map(|at| items[at]).collect();
            let expected = if left.is_empty() {
                format!("{}{}", brackets.0, brackets.1)
            } else {
                format!("{}\n  {}\n{}", brackets.0, left.join(",\n  "), brackets.1)
            };
            // One by one in both orders, all at once, and half and half.
            for way in 0..4 {
                let mut open = document(text);
                let root = open.root();
                let starts: Vec<u64> = records(&root).iter().map(|one| one.start).collect();
                let (single, bulk): (Vec<usize>, Vec<usize>) = match way {
                    0 | 1 => (places.clone(), Vec::new()),
                    2 => (Vec::new(), places.clone()),
                    _ => places.iter().partition(|at| **at % 2 == 0),
                };
                let mut single = single;
                if way == 1 {
                    single.reverse();
                }
                if !bulk.is_empty() {
                    open.bulk(&root, &bulk, Action::Delete);
                }
                for at in single {
                    open.change(&root, starts[at], NewChange::Delete);
                }
                assert_eq!(open.saved(), expected, "{places:?} in way {way}");
                assert_eq!(
                    open.changes.overlay().over(&root).deleted(),
                    places.len() as u64
                );
            }
        }
    }
}

#[test]
fn a_line_is_new_like_its_neighbour() {
    // Two kinds of line ends, and none at the end.
    let text = "1\r\n2\n3\r\n4";
    let four = find(text, "4");
    let mut open = lines(text);
    let root = open.root();
    let one = open.new_record(&root, Some(RecordId::File(0)), insert("10"));
    open.new_record(&root, Some(one), insert("11"));
    open.new_record(&root, Some(RecordId::File(3)), insert("20"));
    open.new_record(&root, None, insert("0"));
    assert_eq!(open.saved(), "0\r\n1\r\n10\r\n11\r\n2\n20\n3\r\n4");
    let last = open.new_record(&root, Some(RecordId::File(four)), insert("40"));
    assert_eq!(open.saved(), "0\r\n1\r\n10\r\n11\r\n2\n20\n3\r\n4\r\n40");
    open.change(&root, four, NewChange::Delete);
    assert_eq!(open.saved(), "0\r\n1\r\n10\r\n11\r\n2\n20\n3\r\n40");
    open.add(&root, Some(last), NewChange::Delete)
        .expect("made");
    assert_eq!(open.saved(), "0\r\n1\r\n10\r\n11\r\n2\n20\n3");
    open.bulk(&root, &[1, 2], Action::Delete);
    assert_eq!(open.saved(), "0\r\n1\r\n10\r\n11\r\n20");

    // With a line end at the end there is one afterwards, too.
    for (gone, expected) in [
        (vec![2], "1\r\n2\n"),
        (vec![0], "2\n3\r\n"),
        (vec![1, 2], "1\r\n"),
        (vec![0, 1, 2], ""),
    ] {
        let mut open = lines("1\r\n2\n3\r\n");
        let root = open.root();
        open.bulk(&root, &gone, Action::Delete);
        assert_eq!(open.saved(), expected, "{gone:?}");
        let new = open.new_record(&root, Some(RecordId::File(5)), insert("5"));
        assert_eq!(open.saved(), format!("{expected}5\r\n"), "{gone:?}");
        open.add(&root, Some(new), NewChange::Delete).expect("made");
        assert_eq!(open.saved(), expected);
    }
    // A single line without a line end, no line at all, and lines without a byte.
    let mut open = lines("1");
    let root = open.root();
    open.new_record(&root, None, insert("0"));
    open.new_record(&root, Some(RecordId::File(0)), insert("2"));
    assert_eq!(open.saved(), "0\n1\n2");
    let mut open = lines("");
    let root = open.root();
    let first = open.new_record(&root, None, insert("0"));
    open.new_record(&root, Some(first), insert("1"));
    assert_eq!(open.saved(), "0\n1");
    let mut open = lines("\n\n1\n");
    let root = open.root();
    open.change(&root, 0, replace("7"));
    open.new_record(&root, None, insert("6"));
    open.new_record(&root, Some(RecordId::File(0)), insert("8"));
    assert_eq!(open.saved(), "6\n7\n8\n\n1\n");
    open.bulk(&root, &[0, 1], Action::Delete);
    assert_eq!(open.saved(), "6\n8\n1\n");
    // Behind a byte-order mark.
    let bytes = "\u{feff}1\n2\n".as_bytes().to_vec();
    let file = Lines::new(Arc::new(bytes), 3, None);
    let mut open = opened(Arc::new(file), Containers::new(), FileKind::Jsonl);
    let root = open.root();
    open.change(&root, 3, NewChange::Delete);
    open.new_record(&root, None, insert("0"));
    assert_eq!(open.saved(), "\u{feff}0\n2\n");
    open.bulk(&root, &[1], Action::Delete);
    assert!(open.undo() && open.undo());
    open.bulk(&root, &[1], Action::Delete);
    assert_eq!(open.saved(), "\u{feff}");
}

/// The most that the edits hold at a time, of so many lines that are all changed.
#[cfg(target_os = "linux")]
fn most_held(line: &str, action: &Action, count: usize) -> u64 {
    let mut open = lines(&line.repeat(count));
    let root = open.root();
    open.try_bulk(&root, every(&root, 1), action.clone())
        .expect("made");
    let threads = NonZeroUsize::new(4).expect("some");
    let mut edits = open.changes.overlay().edits(threads);
    let before = held_from_now();
    let (mut number, mut out) = (0, 0);
    while let Some(edit) = edits.next(&Cancel::new()).expect("the file can be read") {
        number += 1;
        out += edit.splice.span.len();
        // The writer is slower than all threads together.
        if number % 100_000 == 1 {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    let most = held("VmHWM:").saturating_sub(before);
    println!("{action:?}: {number} edits held at most {most} bytes");
    if *action == Action::Delete {
        // All lines side by side are one part of the file.
        assert_eq!((number, out), (1, (count * line.len()) as u64));
    } else {
        assert_eq!(number, count);
    }
    most
}

#[cfg(target_os = "linux")]
const EDITS_MOST: u64 = 64 << 20;

#[cfg(target_os = "linux")]
#[test]
fn edits_need_little_memory() {
    if !alone("edits_need_little_memory") {
        return;
    }
    let line =
        "{\"id\":1234567,\"user\":{\"plan\":\"free\",\"name\":\"somebody\"},\"n\":[1,2,3,4]}\n";
    let most = most_held(line, &set_all("user.plan", "\"pro\""), MILLION);
    assert!(most <= EDITS_MOST, "{most}");
}

/// In a chunk there can be more than a million lines, and each edit takes more than its line.
#[cfg(target_os = "linux")]
#[test]
fn edits_of_short_lines_need_little_memory() {
    if !alone("edits_of_short_lines_need_little_memory") {
        return;
    }
    let most = most_held("{}\n", &set_all("a", "1"), 3 * MILLION);
    assert!(most <= EDITS_MOST, "{most}");
    let most = most_held("[1]\n", &Action::Delete, 2 * MILLION);
    assert!(most <= EDITS_MOST, "{most}");
}

/// The same for the items of a list, when another bulk change is over the record around them.
#[cfg(target_os = "linux")]
#[test]
fn edits_of_many_items_need_little_memory() {
    if !alone("edits_of_many_items_need_little_memory") {
        return;
    }
    let mut open = document(&many_items(3 * MILLION));
    let (root, inner) = (open.root(), open.inside(1, &[]));
    open.try_bulk(&inner, every(&inner, 1), set_all("a", "2"))
        .expect("made");
    open.bulk(&root, &[0], set_all("[0].b", "4"));
    let overlay = open.changes.overlay();
    let mut edits = overlay.edits(NonZeroUsize::new(2).expect("some"));
    let before = held_from_now();
    let mut count = 0;
    while edits.next(&Cancel::new()).expect("a file").is_some() {
        count += 1;
    }
    assert_eq!(count, 3 * MILLION);
    let most = held("VmHWM:").saturating_sub(before);
    println!("{most}");
    assert!(most <= 2 * EDITS_MOST, "{most}");
}

/// A list grows when many of its items get a long text. That stands in memory once. A bulk
/// change over the record around it does not read all of them to find out that the record is
/// too large for it.
#[cfg(target_os = "linux")]
#[test]
fn a_record_that_grows_is_not_read() {
    if !alone("a_record_that_grows_is_not_read") {
        return;
    }
    let long = format!("\"{}\"", "p".repeat(1_000_000));
    // The value of a member, and a member more.
    for (name, start) in [("a", "[{\"a\":\"pp"), ("b", "[{\"a\":1,\"b\":\"pp")] {
        let mut open = document(&many_items(400));
        let (root, inner) = (open.root(), open.inside(1, &[]));
        open.try_bulk(&inner, every(&inner, 1), set_all(name, &long))
            .expect("made");
        open.bulk(&root, &[0], set_all("[0].a", "4"));
        let before = held_from_now();
        let overlay = open.changes.overlay();
        let row = overlay
            .over(&root)
            .now(&records(&root)[0], Look::Beginning, &Cancel::new());
        let row = row.expect("it can be drawn").expect("it is edited").text;
        assert!(row.size() > 400_000_000);
        let beginning = row.read_span(Span::new(0, start.len() as u64));
        assert_eq!(beginning.expect("a text"), start.as_bytes());
        let most = held("VmHWM:").saturating_sub(before);
        println!("{most}");
        assert!(most <= EDITS_MOST, "{most}");
    }
}

/// Opens the text that is written, follows the ways there, and finds what the overlay has
/// shown.
#[test]
fn places_are_found_after_a_save() {
    let text = "[{\"a\":[[1],[2],[3]]},{\"b\":{\"c\":[4]}},{\"d\":[5]},7]";
    let mut open = document(text);
    let root = open.root();
    let starts: Vec<u64> = records(&root).iter().map(|one| one.start).collect();
    let a = open.inside(starts[0], &[key("a")]);
    let a3 = open.inside(starts[0], &[key("a"), item(2)]);
    let c = open.inside(starts[1], &[key("b"), key("c")]);
    let d = open.inside(starts[2], &[key("d")]);
    let places = [&a, &a3, &c, &d];
    open.new_record(&root, None, insert("0"));
    open.bulk(&a, &[0], Action::Delete);
    open.new_record(&a, Some(RecordId::File(find(text, "[2]"))), insert("[9]"));
    open.new_record(&a, None, insert("[8]"));
    open.change(&root, starts[1], rename(&[key("b")], "e"));
    open.bulk(&root, &[0, 1], rename_all("e.c", "f"));
    open.change(&root, starts[2], NewChange::Delete);
    let expected = "[0,{\"a\":[[8],[2],[9],[3]]},{\"e\":{\"f\":[4]}},7]";
    assert_eq!(open.saved(), expected);
    let overlay = open.changes.overlay();
    let new = document(expected);
    let new_starts: Vec<u64> = records(&new.root()).iter().map(|one| one.start).collect();
    // Where each record is now that is still there.
    let firsts = [
        Some(new_starts[1]),
        Some(new_starts[1]),
        Some(new_starts[2]),
        None,
    ];
    let mut found = Vec::new();
    for (place, first) in places.iter().zip(firsts) {
        let after = overlay.path_after(&place.path, first, &Cancel::new());
        let after = after.expect("the file can be read");
        assert_eq!(after.is_some(), first.is_some(), "{:?}", place.path);
        let Some(ContainerPath::Inside { record, steps }) = after else {
            continue;
        };
        let after = new.inside(record, &steps);
        let shown: Vec<String> = seen(&overlay, place)
            .into_iter()
            .filter(|(mark, _)| *mark != Some(Mark::Deleted))
            .map(|(_, text)| text)
            .collect();
        let all: Vec<String> = new.seen(&after).into_iter().map(|(_, text)| text).collect();
        assert!(
            shown.iter().all(|text| all.contains(text)),
            "{shown:?} in {all:?}"
        );
        found.push(all);
    }
    assert_eq!(
        found,
        [vec!["[8]", "[2]", "[9]", "[3]"], vec!["3"], vec!["4"]]
    );
    assert_eq!(
        overlay
            .path_after(&ContainerPath::File, None, &Cancel::new())
            .expect("the file"),
        Some(ContainerPath::File)
    );

    // The other way round: what is shown, and where it is in the file.
    let in_file = |record: usize, steps: &[PathStep]| {
        let id = RecordId::File(starts[record]);
        let path = overlay.path_in_file(&root, id, steps, &Cancel::new());
        path.expect("the file can be read")
    };
    assert_eq!(in_file(0, &[key("a"), item(3)]), Some(a3.path.clone()));
    assert_eq!(in_file(1, &[key("e"), key("f")]), Some(c.path.clone()));
    assert_eq!(in_file(0, &[key("a")]), Some(a.path.clone()));
    // New ones, a value that is no list, one that is not there, and a deleted record.
    for steps in [&[key("a"), item(0)][..], &[key("a"), item(2)], &[key("x")]] {
        assert_eq!(in_file(0, steps), None);
    }
    assert_eq!(in_file(0, &[key("a"), item(3), item(0)]), None);
    assert_eq!(in_file(1, &[key("b")]), None);
    assert_eq!(in_file(2, &[key("d")]), None);
    // From a list on the screen.
    let id = RecordId::File(find(text, "[3]"));
    let path = overlay.path_in_file(&a, id, &[], &Cancel::new());
    assert_eq!(path.expect("the file can be read"), Some(a3.path.clone()));
    let id = RecordId::File(find(text, "[2]") + 1);
    let refused = overlay.path_in_file(&a, id, &[], &Cancel::new());
    assert_eq!(refused.map_err(|error| error.code()), Err(ErrorCode::BadId));
    // A way that would lead to another one of doubled names is none.
    let text = "[{\"x\":[1],\"x\":[2]}]";
    let mut open = document(text);
    let (root, object) = (open.root(), open.inside(1, &[]));
    let x = [key("x")];
    let first = |open: &Opened| {
        let overlay = open.changes.overlay();
        let path = overlay.path_in_file(&root, RecordId::File(1), &x, &Cancel::new());
        path.expect("the file can be read")
    };
    let steps = x.to_vec();
    assert_eq!(
        first(&open),
        Some(ContainerPath::Inside { record: 1, steps })
    );
    open.change(&object, find(text, "\"x\":[2"), NewChange::Delete);
    assert_eq!(first(&open), None);
}

#[test]
fn edits_know_what_was_seen() {
    let text = "{\"a\":1}\n{\"a\":2}\n{\"a\":3}\n";
    let long = " ".repeat(2_000);
    let text = text.replace('\n', &format!("{long}\n"));
    let bytes = Counting::new(text.clone().into_bytes());
    let mut open = lines_of(Arc::clone(&bytes) as _);
    let root = open.root();
    let line = (text.len() / 3) as u64;
    open.change(&root, 0, set_one("a", "9"));
    let seen = |open: &Opened| -> Vec<bool> {
        let all = edits(&open.changes.overlay(), 1);
        for seen in all.iter().filter_map(|edit| edit.seen.as_ref()) {
            assert!(seen.span.len() <= bigjson_core::limits::SEEN_MAX_BYTES);
        }
        all.iter().map(|edit| edit.seen.is_some()).collect()
    };
    assert_eq!(seen(&open), [true]);
    // What a bulk change makes of the bytes that are there has seen nothing.
    open.bulk(&root, &[1, 2], set_all("a", "8"));
    assert_eq!(seen(&open), [true, false, false]);
    // One that takes the place of a single change goes on asking for its bytes.
    open.bulk(&root, &[0, 1], set_all("a", "7"));
    assert_eq!(seen(&open), [true, false, false]);
    // And one with a single change on top.
    open.change(&root, line, set_one("a", "6"));
    assert_eq!(seen(&open), [true, true, false]);
    let write = |at: u64, byte: u8| {
        bytes.bytes.lock().expect("no thread has failed")[at as usize] = byte;
    };
    // Where a bulk change takes the place of what was seen, it is compared before.
    write(10, b'\t');
    let overlay = open.changes.overlay();
    let next = |threads| {
        let mut edits = overlay.edits(NonZeroUsize::new(threads).expect("some"));
        edits
            .next(&Cancel::new())
            .map(|_| ())
            .map_err(|error| error.code())
    };
    assert_eq!(next(1), Err(ErrorCode::Changed));
    assert_eq!(next(3), Err(ErrorCode::Changed));
    write(10, b' ');
    assert_eq!(next(1), Ok(()));
    // Two lines side by side go as one: both are looked at.
    assert!(open.undo() && open.undo());
    open.change(&root, line, NewChange::Delete);
    open.change(&root, 2 * line, NewChange::Delete);
    assert_eq!(seen(&open), [true, true]);
    write(2 * line + 10, b'x');
    let mut all = open.changes.overlay().edits(NonZeroUsize::MIN);
    assert!(all.next(&Cancel::new()).is_ok());
    let refused = all.next(&Cancel::new()).map_err(|error| error.code());
    assert_eq!(refused, Err(ErrorCode::Changed));
}

/// A document that ends in a syntax error: what stands behind its last good record is copied.
#[test]
fn a_fault_stays_in_the_saved_file() {
    let text = "[1, {\"a\":[2, 3, x], \"b\":4";
    for (deleted, expected) in [
        (vec![], "[1,9, {\"a\":[2, 3, x], \"b\":4"),
        (vec![0], "[9, {\"a\":[2, 3, x], \"b\":4"),
    ] {
        let mut open = document(text);
        let root = open.root();
        assert_eq!(records(&root).len(), 1);
        if !deleted.is_empty() {
            open.bulk(&root, &deleted, Action::Delete);
        }
        open.new_record(&root, Some(RecordId::File(1)), insert("9"));
        assert_eq!(open.saved(), expected);
    }
    let mut open = document("[1, 2, 3 4]");
    let root = open.root();
    open.bulk(&root, &[1, 2], Action::Delete);
    assert_eq!(open.saved(), "[1 4]");
    assert!(open.undo());
    open.bulk(&root, &[0, 1], Action::Delete);
    assert_eq!(open.saved(), "[3 4]");
}

/// As long as the index of a document is in a record, nobody knows its end. It shows its bulk
/// changes all the same.
#[test]
fn a_record_whose_end_is_not_known_shows_bulk_changes() {
    let text = format!("[[{{\"a\":1}},[5]{}],[4]]", ",7".repeat(1 << 20));
    let bytes = Counting::new(text.into_bytes());
    let containers = Containers::new();
    let file = containers
        .document(Arc::clone(&bytes) as _, 0)
        .expect("a document");
    let mut open = Opened {
        changes: Changes::new(Arc::clone(&file), FileKind::Json),
        containers,
        file,
    };
    open.file.index(&Cancel::new()).expect("an index");
    let root = open.root();
    let list = open.inside(1, &[]);
    open.bulk(&list, &[0], set_all("a", "2"));
    let record = bigjson_core::container::Record {
        start: 1,
        number: bigjson_core::record::RecordNumber::Exact(1),
        key: None,
        text_start: 1,
        text_end: None,
    };
    let overlay = open.changes.overlay();
    let now = now(&overlay, &root, &record).expect("it is edited");
    let start = now.text.read_span(Span::new(0, 11)).expect("a text");
    assert_eq!(start, b"[{\"a\":2},[5");
    assert_eq!(now.changed, [vec![item(0), key("a")]]);
    // One over the document itself, whose set names the record.
    assert!(open.undo());
    open.bulk(&root, &[0], set_all("[1]", "6"));
    let overlay = open.changes.overlay();
    let now = overlay_support::now(&overlay, &root, &record).expect("it is edited");
    let start = now.text.read_span(Span::new(0, 11)).expect("a text");
    assert_eq!(start, b"[{\"a\":1},6,");
}

/// The threads that this process has with the name of those of `edits`.
#[cfg(target_os = "linux")]
fn threads() -> usize {
    let tasks = std::fs::read_dir("/proc/self/task").expect("Linux has it");
    let names =
        tasks.filter_map(|task| std::fs::read_to_string(task.ok()?.path().join("comm")).ok());
    names.filter(|name| name.trim() == "edits").count()
}

/// All of them have ended. A thread that was joined stands in the list for a moment longer: the
/// system takes it out only after it has told the one who waits.
#[cfg(target_os = "linux")]
fn no_threads_are_left() {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while threads() > 0 {
        assert!(std::time::Instant::now() < until, "{} are left", threads());
        std::thread::yield_now();
    }
}

#[cfg(target_os = "linux")]
#[test]
fn edits_can_be_stopped() {
    if !alone("edits_can_be_stopped") {
        return;
    }
    let mut open = lines(&"{\"a\":1}\n".repeat(4 * MILLION));
    let root = open.root();
    open.try_bulk(&root, every(&root, 1), set_all("a", "2"))
        .expect("made");
    let overlay = open.changes.overlay();
    for count in [1, 4] {
        let mut edits = overlay.edits(NonZeroUsize::new(count).expect("some"));
        let cancel = Cancel::new();
        for _ in 0..1_000 {
            assert!(edits.next(&cancel).expect("the file can be read").is_some());
        }
        assert!(threads() <= count);
        assert_eq!(threads() > 0, count > 1, "one works where it is asked");
        cancel.cancel();
        let stopped = edits.next(&cancel).map_err(|error| error.code());
        assert_eq!(stopped, Err(ErrorCode::Cancelled));
        // It goes on where it was when somebody asks again.
        assert!(
            edits
                .next(&Cancel::new())
                .expect("the file can be read")
                .is_some()
        );
        // They wait for room now, and all of them end with it.
        drop(edits);
        no_threads_are_left();
    }
    // One that nobody ever asked has started nothing.
    drop(overlay.edits(NonZeroUsize::new(4).expect("some")));
    assert_eq!(threads(), 0);
}

/// So many chunks are worked out ahead of the writer, and no more, however slow it is.
#[test]
fn threads_do_not_run_ahead() {
    const CHUNK: u64 = bigjson_core::limits::CHUNK_BYTES;
    let line = "{\"a\":1234567}\n";
    let count = 12 * CHUNK as usize / line.len();
    let bytes = Counting::new(line.repeat(count).into_bytes());
    let mut open = lines_of(Arc::clone(&bytes) as _);
    let root = open.root();
    // Hardly anything is found, so there is always room for it.
    let some = every(&root, 100_000);
    open.try_bulk(&root, some, set_all("a", "2")).expect("made");
    let overlay = open.changes.overlay();
    let before = bytes.read_bytes.load(Ordering::Relaxed);
    let mut edits = overlay.edits(NonZeroUsize::new(2).expect("some"));
    let mut taken = 0;
    while let Some(edit) = edits.next(&Cancel::new()).expect("a file") {
        // Whenever the threads come this far, the test looks a while later, too.
        std::thread::sleep(std::time::Duration::from_millis(30));
        taken += 1;
        let read = bytes.read_bytes.load(Ordering::Relaxed) - before;
        // The chunk of this edit, four ahead of it, and a little for the borders.
        let most = edit.splice.span.end.next_multiple_of(CHUNK) + 4 * CHUNK + CHUNK / 2;
        assert!(read <= most, "{read} at edit {taken}, and not {most}");
    }
    assert!(taken >= 12, "{taken}");
}

/// Only a few long records are in memory at a time. A thread that has one of these places does
/// not wait for the writer: that can wait for one who needs the place.
#[test]
fn long_records_do_not_stop_the_edits() {
    /// The first long line can only be read when so many others were read to their end.
    struct FirstIsLast {
        bytes: Vec<u8>,
        period: u64,
        ends: Mutex<u64>,
        moved: std::sync::Condvar,
        cancel: Cancel,
    }
    impl ReadAt for FirstIsLast {
        fn size(&self) -> u64 {
            self.bytes.len() as u64
        }

        fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
            if std::thread::current().name() == Some("edits") {
                let mut ends = self.ends.lock().expect("no thread has failed");
                let end = offset + buffer.len() as u64;
                // A walk begins with the line end before its chunk, which does not count.
                let first = offset + 1;
                if first > self.period && end / self.period > first / self.period {
                    *ends += 1;
                    self.moved.notify_all();
                }
                let step = std::time::Duration::from_millis(20);
                while offset < self.period && *ends < PLACES && !self.cancel.is_cancelled() {
                    let waited = self.moved.wait_timeout(ends, step);
                    ends = waited.expect("no thread has failed").0;
                }
            }
            self.bytes.read_at(offset, buffer)
        }
    }
    const PLACES: u64 = bigjson_core::limits::LONG_RECORDS_AT_ONCE as u64;
    const THREADS: usize = 6;
    // Two chunks each: short lines, and a long one that begins in the first of them. With so many
    // threads there is room for two new texts ahead of the writer, and not for three.
    let period = 2 * usize::try_from(bigjson_core::limits::CHUNK_BYTES).expect("it fits");
    let short = "{\"a\":1}\n".repeat(2);
    let around = "{\"a\":1,\"p\":\"\"}\n";
    let long = "p".repeat(period - short.len() - around.len());
    let part = format!("{short}{{\"a\":1,\"p\":\"{long}\"}}\n");
    assert_eq!(part.len(), period);
    let cancel = Cancel::new();
    let bytes = Arc::new(FirstIsLast {
        bytes: part.repeat(THREADS).into_bytes(),
        period: period as u64,
        ends: Mutex::new(0),
        moved: std::sync::Condvar::new(),
        cancel: cancel.clone(),
    });
    let mut open = lines_of(bytes);
    let root = open.root();
    let text = format!("\"{}\"", "n".repeat((1 << 20) - 2));
    open.try_bulk(&root, every(&root, 1), set_all("a", &text))
        .expect("made");
    let overlay = open.changes.overlay();
    // If they wait for each other, somebody ends it.
    let (end, ended) = std::sync::mpsc::channel::<()>();
    let signal = cancel.clone();
    let watch = std::thread::spawn(move || {
        let _ = ended.recv_timeout(std::time::Duration::from_secs(60));
        signal.cancel();
    });
    let mut edits = overlay.edits(NonZeroUsize::new(THREADS).expect("some"));
    let mut count = 0;
    let found = loop {
        match edits.next(&cancel) {
            Ok(Some(_)) => count += 1,
            Ok(None) => break Ok(count),
            Err(error) => break Err(error.code()),
        }
    };
    drop(end);
    watch.join().expect("it only waits");
    assert_eq!(found, Ok(3 * THREADS));
}

/// The writer waits for a thread that waits for the disk. When it is stopped, it does not wait
/// any longer.
#[test]
fn a_writer_that_waits_can_be_stopped() {
    struct Gate {
        bytes: Vec<u8>,
        /// Threads of the edits wait as long as it is closed, and this many do.
        is_closed: Mutex<bool>,
        opens: std::sync::Condvar,
        waiting: AtomicU64,
    }
    impl ReadAt for Gate {
        fn size(&self) -> u64 {
            self.bytes.len() as u64
        }

        fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
            if std::thread::current().name() == Some("edits") {
                self.waiting.fetch_add(1, Ordering::SeqCst);
                let closed = self.is_closed.lock().expect("no thread has failed");
                let opened = self.opens.wait_while(closed, |is_closed| *is_closed);
                drop(opened.expect("no thread has failed"));
            }
            self.bytes.read_at(offset, buffer)
        }
    }
    const PATIENCE: std::time::Duration = std::time::Duration::from_secs(60);
    let bytes = Arc::new(Gate {
        bytes: "{\"a\":1}\n".repeat(2 * MILLION).into_bytes(),
        is_closed: Mutex::new(true),
        opens: std::sync::Condvar::new(),
        waiting: AtomicU64::new(0),
    });
    let mut open = lines_of(Arc::clone(&bytes) as _);
    let root = open.root();
    open.try_bulk(&root, every(&root, 1), set_all("a", "2"))
        .expect("made");
    let overlay = open.changes.overlay();
    let cancel = Cancel::new();
    let (tell, told) = std::sync::mpsc::channel();
    let answer = std::thread::scope(|scope| {
        let signal = cancel.clone();
        scope.spawn(move || {
            let mut edits = overlay.edits(NonZeroUsize::new(2).expect("some"));
            let next = edits.next(&signal);
            let _ = tell.send(next.map(|_| ()).map_err(|error| error.code()));
        });
        let started = Instant::now();
        while bytes.waiting.load(Ordering::SeqCst) == 0 && started.elapsed() < PATIENCE {
            std::thread::yield_now();
        }
        cancel.cancel();
        let answer = told.recv_timeout(PATIENCE);
        // Also when the test has failed, so that it ends.
        *bytes.is_closed.lock().expect("no thread has failed") = false;
        bytes.opens.notify_all();
        answer
    });
    assert!(
        bytes.waiting.load(Ordering::SeqCst) > 0,
        "no thread has read"
    );
    assert_eq!(
        answer.expect("an answer in time"),
        Err(ErrorCode::Cancelled)
    );
}

#[test]
fn the_size_after_a_save() {
    let text = "{\"a\":1,\"b\":[1,2]}\r\n{\"a\":2}\r\n3";
    let mut open = lines(text);
    let root = open.root();
    let list = open.inside(0, &[key("b")]);
    let size = |open: &Opened| open.changes.overlay().size_after(text.len() as u64);
    assert_eq!(size(&open), text.len() as u64);
    open.change(&root, 0, set_one("a", "\"longer\""));
    open.new_record(&root, None, insert("[4,5]"));
    open.change(&list, 12, NewChange::Delete);
    open.change(&root, find(text, "3"), NewChange::Delete);
    assert_eq!(size(&open), open.saved().len() as u64);

    let line = "{\"n\":1234567,\"plan\":\"free\"}\n";
    let text = line.repeat(10_000);
    for action in [
        set_all("plan", "\"enterprise\""),
        set_all("more", "[1,2,3]"),
        remove_all("plan"),
        rename_all("n", "a longer name"),
        Action::Delete,
    ] {
        let mut open = lines(&text);
        let root = open.root();
        open.try_bulk(&root, every(&root, 2), action.clone())
            .expect("made");
        let said = open.changes.overlay().size_after(text.len() as u64);
        let written = open.saved().len() as u64;
        assert!(
            said.abs_diff(written) <= written / 100,
            "{said} for {written}: {action:?}"
        );
    }
}

/// What is left is a file without a value. The user has asked for it.
#[test]
fn the_only_value_can_be_deleted() {
    for is_bulk in [false, true] {
        for (mut open, start, left) in [
            (document(" 7\n"), 1, " \n"),
            (lines("7\n"), 0, ""),
            (lines("7"), 0, ""),
        ] {
            let root = open.root();
            if is_bulk {
                open.bulk(&root, &[0], Action::Delete);
            } else {
                open.change(&root, start, NewChange::Delete);
            }
            assert_eq!(open.saved(), left);
            assert_eq!(open.seen(&root), [deleted("7")]);
            assert!(open.undo());
            assert_eq!(open.changes.overlay().over(&root).deleted(), 0);
        }
    }
}

/// A list in a record above 64 MiB: its items are changed, and the record around it is too
/// large for a change of its own.
#[test]
fn a_list_in_a_large_record_is_changed() {
    let long = "p".repeat(TESTED_RECORD_MAX_BYTES as usize);
    let text = format!(
        "[{{\"a\":1,\"l\":[{{\"b\":1}},{{\"b\":2}}],\"p\":\"{long}\",\"m\":[{{\"b\":3}}]}},{{\"a\":2}}]"
    );
    let bytes: Arc<dyn ReadAt> = Arc::new(text.clone().into_bytes());
    let mut open = document_of(bytes);
    let root = open.root();
    let list = open.inside(1, &[key("l")]);
    let last = open.inside(1, &[key("m")]);
    open.bulk(&root, &[0, 1], set_all("a", "0"));
    open.bulk(&list, &[1], set_all("c", "4"));
    open.bulk(&last, &[0], set_all("b", "5"));
    let expected = text
        .replace("{\"b\":2}", "{\"b\":2,\"c\":4}")
        .replace("{\"b\":3}", "{\"b\":5}")
        .replace("{\"a\":2}", "{\"a\":0}");
    assert!(open.saved() == expected, "the text is another one");
    assert_eq!(
        open.seen(&list),
        [untouched("{\"b\":1}"), edited("{\"b\":2,\"c\":4}")]
    );
    // A change in it stands on top of the one that leaves it alone. When the large value goes,
    // that one must not come back to life.
    open.change(&root, 1, set_one("p", "0"));
    let small = expected.replace(&format!("\"{long}\""), "0");
    assert_eq!(open.saved(), small);
    // A bulk change after that finds a small record.
    open.bulk(&root, &[0], set_all("a", "8"));
    assert_eq!(open.saved(), small.replacen("\"a\":1", "\"a\":8", 1));
    open.bulk(&root, &[0], Action::Delete);
    assert_eq!(open.saved(), "[{\"a\":0}]");
    // A large record that a bulk change deletes, with all that is in it.
    let changes = Changes::new(Arc::clone(&open.file), FileKind::Json);
    open.changes = changes;
    open.bulk(&list, &[0, 1], Action::Delete);
    open.bulk(&root, &[0], Action::Delete);
    assert_eq!(open.saved(), "[{\"a\":2}]");
}

/// What a bulk change leaves alone because it is too large is not read for it, and what lies in
/// it is not worked out together.
#[test]
fn a_large_record_costs_little() {
    const ITEMS: usize = 20_000;
    let long = "p".repeat(TESTED_RECORD_MAX_BYTES as usize);
    let items = vec!["{\"b\":1}"; ITEMS].join(",");
    let text = format!("[{{\"a\":1,\"l\":[{items}],\"p\":\"{long}\"}}]");
    let bytes = Counting::new(text.into_bytes());
    let mut open = document_of(Arc::clone(&bytes) as _);
    let (root, list) = (open.root(), open.inside(1, &[key("l")]));
    let record = records(&root)[0];
    open.bulk(&root, &[0], set_all("a", "2"));
    let look = |open: &Opened, look| {
        let overlay = open.changes.overlay();
        let now = overlay.over(&root).now(&record, look, &Cancel::new());
        now.expect("it can be read").is_some()
    };
    let before = bytes.read_bytes.load(Ordering::Relaxed);
    assert!(!look(&open, Look::Beginning));
    let read = bytes.read_bytes.load(Ordering::Relaxed) - before;
    assert!(read < 1 << 20, "{read}");
    let applied = open.try_bulk(&list, every(&list, 1), set_all("b", "3"));
    let before = applied.expect("made").bytes;
    // One item gets a change on top. The others go on being the work of the bulk change.
    let first = records(&list)[0].start;
    let applied = open.add(&list, Some(RecordId::File(first)), set_one("b", "4"));
    let more = applied.expect("made").bytes - before;
    assert!(more < 10_000, "{more}");
    assert!(look(&open, Look::Beginning));
}

#[test]
fn a_path_of_the_tests_is_what_it_says() {
    use bigjson_core::path::FieldStep;
    let steps = [
        FieldStep::Key("a".to_owned()),
        FieldStep::Each,
        FieldStep::Position(-1),
        FieldStep::Key("b".to_owned()),
    ];
    assert_eq!(field("a[][-1].b").0, steps);
    assert_eq!(field("").0, []);
}

/// The numbers of the changes that rest, in their order.
fn resting(open: &Opened) -> Vec<u64> {
    let all: Vec<u64> = open.changes.list().map(|entry| entry.seq).collect();
    let resting = open.changes.resting(&all, &Cancel::new());
    let resting = resting.expect("nothing stops it");
    all.into_iter()
        .filter(|seq| resting.contains(seq))
        .collect()
}

/// A change whose value or record is gone rests, and nothing is kept of it: undo and redo tell
/// it anew.
#[test]
fn a_change_without_its_target_is_told() {
    let text = "{\"a\":{\"b\":1},\"c\":[1,2]}\n{\"a\":2}\n{\"a\":3}\n";
    let mut open = lines(text);
    let root = open.root();
    let list = open.inside(0, &[key("c")]);
    let one = find(text, "1,2");
    // Of a value, a name and an item, each with a later change that takes it away.
    let value = open.change(&root, 0, set(&[key("a"), key("b")], "7"));
    let name = open.change(&root, 0, rename(&[key("a"), key("b")], "d"));
    let item = open.change(&list, one, replace("8"));
    let new = open.new_record(&list, None, insert("0"));
    let made = new_seq(&open);
    assert_eq!(resting(&open), []);
    let away = open.change(&root, 0, set(&[key("a")], "0"));
    assert_eq!(resting(&open), [value, name]);
    open.change(&list, one, NewChange::Delete);
    assert_eq!(resting(&open), [value, name, item]);
    open.add(&list, Some(new), NewChange::Delete)
        .expect("deleted");
    assert_eq!(resting(&open), [value, name, item, made]);
    // All of it is in a record that is deleted, and so is what has deleted the item.
    let last = open.change(&root, 0, NewChange::Delete);
    assert_eq!(
        resting(&open),
        (value..last).collect::<Vec<_>>(),
        "all but the last"
    );
    assert!(open.undo() && open.undo() && open.undo());
    assert_eq!(resting(&open), [value, name]);
    open.revert(away);
    assert_eq!(resting(&open), []);
    assert!(open.undo());
    assert_eq!(resting(&open), [value, name]);
    // A number that is not pending is none.
    let none = open.changes.resting(&[99, 0], &Cancel::new());
    assert_eq!(none.expect("nothing stops it").len(), 0);
}

fn new_seq(open: &Opened) -> u64 {
    open.changes.list().last().expect("a change").seq
}

/// A change that an earlier one has carried, when that is taken back.
#[test]
fn a_change_whose_ground_is_taken_back_is_told() {
    let mut open = lines("{\"a\":1}\n{\"a\":2}\n");
    let root = open.root();
    let ground = open.change(&root, 0, set(&[key("a")], "{\"b\":1}"));
    let on_it = open.change(&root, 0, set(&[key("a"), key("b")], "2"));
    open.revert(ground);
    assert_eq!(resting(&open), [on_it]);
    // Its value is there, and only its name is taken: that is no value that is gone.
    let mut open = lines("{\"a\":1,\"b\":2}\n");
    let root = open.root();
    let first = open.change(&root, 0, rename(&[key("b")], "c"));
    open.change(&root, 0, rename(&[key("a")], "b"));
    open.revert(first);
    assert_eq!(open.seen(&root), [untouched("{\"a\":1,\"b\":2}")]);
    assert_eq!(resting(&open), []);
}

/// A bulk change rests with its list, or with the last record of its set.
#[test]
fn a_bulk_change_without_its_records_is_told() {
    let text = "{\"a\":1,\"l\":[{\"x\":1},{\"x\":2}]}\n{\"a\":2}\n{\"a\":3}\n{\"a\":4}\n";
    let mut open = lines(text);
    let root = open.root();
    let starts: Vec<u64> = records(&root).iter().map(|record| record.start).collect();
    let new = open.new_record(&root, None, insert("{\"a\":0}"));
    let applied = open.try_bulk(&root, set_of(&root, &[1, 2], &[new]), set_all("a", "9"));
    let all = applied.expect("made").seq.expect("a number");
    let first = all - 1;
    open.change(&root, starts[1], NewChange::Delete);
    assert_eq!(resting(&open), []);
    let deletes = open.bulk(&root, &[2, 3], Action::Delete);
    // The new one is left.
    assert_eq!(resting(&open), []);
    let gone = open.change_new(&root, new, NewChange::Delete);
    assert_eq!(resting(&open), [first, all]);
    open.revert(gone);
    assert_eq!(resting(&open), []);
    assert!(open.undo());
    open.revert(deletes);
    assert_eq!(resting(&open), [first]);
    // One that deletes does so itself, and it rests when what it deletes was never made.
    let mut open = lines(text);
    let root = open.root();
    let new = open.new_record(&root, None, insert("1"));
    let made = new_seq(&open);
    let applied = open.try_bulk(&root, set_of(&root, &[], &[new]), Action::Delete);
    let delete = applied.expect("made").seq.expect("a number");
    assert_eq!(resting(&open), [made]);
    open.revert(made);
    assert_eq!(resting(&open), [delete]);
    // The list goes: with a value around it, with its record, and by a bulk change.
    let mut open = lines(text);
    let root = open.root();
    let list = open.inside(0, &[key("l")]);
    let inside = open.bulk(&list, &[0, 1], set_all("x", "5"));
    let ways: [&dyn Fn(&mut Opened) -> u64; 4] = [
        &|open| open.change(&root, 0, set(&[key("l")], "0")),
        &|open| open.change(&root, 0, NewChange::Delete),
        &|open| open.bulk(&root, &[0], remove_all("l")),
        &|open| open.bulk(&root, &[0], Action::Delete),
    ];
    for way in ways {
        assert_eq!(resting(&open), []);
        way(&mut open);
        assert_eq!(resting(&open), [inside]);
        assert!(open.undo());
    }
}

/// A file that cannot be read any more once `is_gone` is set.
struct Failing {
    bytes: Vec<u8>,
    is_gone: AtomicU64,
}

impl ReadAt for Failing {
    fn size(&self) -> u64 {
        self.bytes.len() as u64
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        if self.is_gone.load(Ordering::Relaxed) == 1 {
            return Err(Error::Changed);
        }
        self.bytes.read_at(offset, buffer)
    }
}

/// The list of changes comes also when the file cannot be read: what is not known does not
/// rest. Whoever goes away is not kept.
#[test]
fn what_cannot_be_read_does_not_rest() {
    let file = Arc::new(Failing {
        bytes: b"{\"a\":1}\n{\"a\":2}\n".to_vec(),
        is_gone: AtomicU64::new(0),
    });
    let mut open = lines_of(Arc::<Failing>::clone(&file));
    let root = open.root();
    let first = open.change(&root, 0, set(&[key("a")], "3"));
    open.change(&root, 0, replace("[]"));
    let second = open.change(&root, 8, set(&[key("a")], "3"));
    let removed = open.bulk(&root, &[1], remove_all("a"));
    assert_eq!(resting(&open), [first, second]);
    file.is_gone.store(1, Ordering::Relaxed);
    // What the bulk change makes of the second line, only the file tells.
    assert_eq!(resting(&open), [first]);
    assert_eq!(
        open.changes.list().last().map(|entry| entry.seq),
        Some(removed)
    );
    let cancel = Cancel::new();
    cancel.cancel();
    let stopped = open.changes.resting(&[first], &cancel);
    assert!(matches!(stopped, Err(Error::Cancelled)));
}

// ------------------------------------------------------------------ what it would do

fn tried(action: Action, record: &str) -> (Option<String>, Option<String>) {
    let trial = Trial::new(action).expect("a right action");
    let bytes = record.as_bytes().to_vec();
    let Tried { before, after } = trial.on(&bytes, &Cancel::new()).expect("it reads");
    (before, after)
}

#[test]
fn a_change_can_be_tried() {
    let cut = format!("\"{}…", "é".repeat(CHANGE_TEXT_MAX_CHARS - 1));
    let long = format!("\"{}\"", "é".repeat(CHANGE_TEXT_MAX_CHARS));
    let broken = "{\"a\":1,";
    for (action, record, before, after) in [
        (set_all("a", "7"), "{\"a\":1}", Some("1"), Some("7")),
        (set_all("a", " 0\n"), "{\"a\": 0 }", Some("0"), Some("0")),
        (
            set_all("a", "[1,\n2]"),
            "{\"a\":1}",
            Some("1"),
            Some("[1,2]"),
        ),
        (set_all("a", &long), "{}", None, Some(&*cut)),
        (set_all("a.b", "7"), "{\"a\":{}}", None, Some("7")),
        (set_all("a.b", "7"), "{\"a\":1}", None, None),
        (set_all("a.b", "7"), "{}", None, None),
        // The last one with a name counts, and a rename takes the name from all.
        (set_all("a", "7"), "{\"a\":1,\"a\":2}", Some("2"), Some("7")),
        (rename_all("a", "b"), "{\"a\":1,\"a\":2}", Some("2"), None),
        (rename_all("a", "a"), "{\"a\":1}", Some("1"), Some("1")),
        (remove_all("a"), "{\"a\":1}", Some("1"), None),
        (remove_all("a"), "{\"b\":1}", None, None),
        // An item is not taken out by its position.
        (remove_all("a[0]"), "{\"a\":[5]}", Some("5"), Some("5")),
        (set_all("a[-1]", "7"), "{\"a\":[5,6]}", Some("6"), Some("7")),
        (set_all("a[2]", "7"), "{\"a\":[5,6]}", None, None),
        // With `[]` the outermost array.
        (
            set_all("a[].b[]", "7"),
            "{\"a\":[{\"b\":[1,2]},3]}",
            Some("[{\"b\":[1,2]},3]"),
            Some("[{\"b\":[7,7]},3]"),
        ),
        (
            remove_all("a[].b"),
            "{\"a\":[{\"b\":1}]}",
            Some("[{\"b\":1}]"),
            Some("[{}]"),
        ),
        (set_all("[]", "7"), " [1,2] ", Some("[1,2]"), Some("[7,7]")),
        // The record itself.
        (
            set_all(".", "7"),
            " {\"a\":1} ",
            Some("{\"a\":1}"),
            Some("7"),
        ),
        (
            remove_all("."),
            "{\"a\":1}",
            Some("{\"a\":1}"),
            Some("{\"a\":1}"),
        ),
        (Action::Delete, " {\"a\":1} ", Some("{\"a\":1}"), None),
        // A broken record stays as it is, and there is no value in it. It can be deleted.
        (set_all("a", "7"), broken, None, None),
        (Action::Delete, broken, Some(broken), None),
    ] {
        let what = format!("{action:?} of {record}");
        let (was, is) = tried(action, record);
        assert_eq!((was.as_deref(), is.as_deref()), (before, after), "{what}");
    }
    let many = "x".repeat(CHANGE_TEXT_MAX_BYTES as usize);
    let refused = [
        set_all("a", "x"),
        set_all("a", ""),
        rename_all("a", &format!("{many}x")),
    ];
    for action in refused {
        assert!(Trial::new(action).is_err());
    }
    assert!(Trial::new(rename_all("a", &many)).is_ok());
}

/// One byte more than can be changed: it stays as it is. Its value is found all the same.
#[test]
fn a_large_record_can_be_tried() {
    let most = usize::try_from(TESTED_RECORD_MAX_BYTES).expect("it fits in memory");
    let record = |size: usize| {
        let rest = "{\"a\":[1,[2,3]],\"b\":\"\"}".len();
        format!("{{\"a\":[1,[2,3]],\"b\":\"{}\"}}", "x".repeat(size - rest))
    };
    // In an object of this size the first one counts, as on the screen.
    let twice = format!("{{\"n\":1,\"x\":\"{}\",\"n\":2}}", "x".repeat(most));
    let one = Some("1".to_owned());
    assert_eq!(tried(set_all("n", "7"), &twice), (one.clone(), one));
    for (size, is_large) in [(most, false), (most + 1, true)] {
        let text = record(size);
        for (path, value) in [
            ("a[-1][-2]", Some("2")),
            ("a[0]", Some("1")),
            ("a[-3]", None),
            ("a[0][-1]", None),
            ("a[1][0].c", None),
            ("c", None),
        ] {
            // The rules of a record that fits are tried above. Here only that it does.
            if !is_large && path != "a[-1][-2]" {
                continue;
            }
            let after = if is_large || value.is_none() {
                value
            } else {
                Some("7")
            };
            let (was, is) = tried(set_all(path, "7"), &text);
            assert_eq!(
                (was.as_deref(), is.as_deref()),
                (value, after),
                "{path}, {size}"
            );
        }
    }
}

/// The list has the beginning of a text, and all of it is there, too.
#[test]
fn an_entry_has_its_whole_text() {
    let long = "x".repeat(2 * CHANGE_TEXT_MAX_CHARS);
    let text = format!("{{\"b\": \"{long}\"}}");
    let mut file = lines("{\"a\":1}\n2\n");
    let at = file.root();
    file.change(&at, 0, set(&[key("a")], &text));
    file.change(&at, 0, rename(&[key("a")], &long));
    file.new_record(&at, Some(RecordId::File(0)), insert(&text));
    file.change(&at, 0, replace(&text));
    file.change(&at, 0, NewChange::Delete);
    file.bulk(&at, &[1], set_all("a", "1"));
    let spaced = text.replace(": ", ":");
    let texts: Vec<&str> = file
        .changes
        .list()
        .map(|entry| str::from_utf8(entry.text).expect("UTF-8"))
        .collect();
    // A new value on one line stays as typed.
    assert_eq!(texts, [&text, &long, &spaced, &spaced, "", ""]);
}
