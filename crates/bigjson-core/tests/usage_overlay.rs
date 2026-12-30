//! Pending changes as the server uses them: single changes, and the steps that make them,
//! take them back and do them again.

#[path = "usage_overlay/model.rs"]
mod model;

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{
    Chunk, Chunks, Container, Direction, End, Extent, Found, Place as At, Progress, Query, Record,
    SyntaxError, Walk, Walked,
};
use bigjson_core::doc::Containers;
use bigjson_core::error::{Error, ErrorCode};
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::{ContainerKind, FileKind};
use bigjson_core::limits::{
    CHANGE_TEXT_MAX_BYTES, CHANGE_TEXT_MAX_CHARS, CHUNK_BYTES, DUPLICATE_MAX_BYTES,
    PENDING_CHANGES_MAX,
};
use bigjson_core::overlay::changes::{
    Action, Applied, Changes, Entry, NewChange, Overlay, Place, Refused, Step, What,
};
use bigjson_core::overlay::{Frozen, Look, Mark, Now, Splice};
use bigjson_core::path::{ContainerPath, PathStep};
use bigjson_core::record::{RecordId, RecordNumber};
use bigjson_core::source::{Identity, ReadAt};
use bigjson_core::span::Span;

/// An open file with its changes.
struct Opened {
    file: Arc<dyn Container>,
    containers: Containers,
    changes: Changes,
}

fn opened(file: Arc<dyn Container>, containers: Containers, kind: FileKind) -> Opened {
    file.index(&Cancel::new()).expect("an index");
    Opened {
        changes: Changes::new(Arc::clone(&file), kind),
        containers,
        file,
    }
}

fn lines(text: &str) -> Opened {
    let file = Lines::new(Arc::new(text.as_bytes().to_vec()), 0, None);
    opened(Arc::new(file), Containers::new(), FileKind::Jsonl)
}

fn document(text: &str) -> Opened {
    let containers = Containers::new();
    let bytes = Arc::new(text.as_bytes().to_vec());
    let file = containers.document(bytes, 0).expect("a document");
    opened(file, containers, FileKind::Json)
}

fn key(name: &str) -> PathStep {
    PathStep::Key(name.to_owned())
}

fn item(position: u64) -> PathStep {
    PathStep::Position(position)
}

fn set(path: &[PathStep], text: &str) -> NewChange {
    NewChange::Set {
        path: path.to_vec(),
        text: text.to_owned(),
    }
}

fn rename(path: &[PathStep], to: &str) -> NewChange {
    NewChange::Rename {
        path: path.to_vec(),
        to: to.to_owned(),
        nth: None,
    }
}

/// Only one of the members with this name, from 1.
fn rename_nth(path: &[PathStep], to: &str, nth: u64) -> NewChange {
    NewChange::Rename {
        path: path.to_vec(),
        to: to.to_owned(),
        nth: Some(nth),
    }
}

fn replace(text: &str) -> NewChange {
    NewChange::Replace {
        text: text.to_owned(),
    }
}

fn insert(text: &str) -> NewChange {
    NewChange::Insert {
        text: text.to_owned(),
    }
}

fn written(text: &dyn ReadAt) -> String {
    let whole = text.read_span(Span::new(0, text.size()));
    String::from_utf8(whole.expect("the text can be read")).expect("the text is UTF-8")
}

/// What stands there: its mark and its text.
type Seen = (Option<Mark>, String);

fn edited(text: &str) -> Seen {
    (Some(Mark::Edited), text.to_owned())
}

fn deleted(text: &str) -> Seen {
    (Some(Mark::Deleted), text.to_owned())
}

fn untouched(text: &str) -> Seen {
    (None, text.to_owned())
}

impl Opened {
    fn root(&self) -> Place {
        Place {
            path: ContainerPath::File,
            container: Arc::clone(&self.file),
        }
    }

    /// The container in the record at an offset.
    fn inside(&self, record: u64, steps: &[PathStep]) -> Place {
        let path = ContainerPath::Inside {
            record,
            steps: steps.to_vec(),
        };
        let opened = self.containers.open(&*self.file, &path, &Cancel::new());
        let container = opened.expect("a container");
        container.index(&Cancel::new()).expect("an index");
        Place { path, container }
    }

    fn step(&mut self, step: Step) -> Result<Applied, Refused> {
        let prepared = self.changes.prepare(step, &Cancel::new())?;
        let bytes = prepared.bytes();
        let applied = self.changes.apply(prepared);
        assert_eq!(applied.bytes, bytes);
        Ok(applied)
    }

    fn add(
        &mut self,
        at: &Place,
        record: Option<RecordId>,
        change: NewChange,
    ) -> Result<Applied, Refused> {
        self.step(Step::Add {
            at: at.clone(),
            record,
            change,
        })
    }

    /// Makes a change of a record of the file, which counts, and gives its number.
    fn change(&mut self, at: &Place, record: u64, change: NewChange) -> u64 {
        let applied = self.add(at, Some(RecordId::File(record)), change);
        let applied = applied.expect("the change is made");
        assert!(applied.is_changed && !applied.is_bulk);
        applied.seq.expect("it has a number")
    }

    /// The same for a new record, and gives its id.
    fn new_record(&mut self, at: &Place, record: Option<RecordId>, change: NewChange) -> RecordId {
        let applied = self.add(at, record, change).expect("the record is made");
        assert!(applied.is_changed);
        applied.id.expect("it has an id")
    }

    fn seen(&self, at: &Place) -> Vec<Seen> {
        seen(&self.changes.overlay(), at)
    }

    /// The whole file as it would be saved.
    fn saved(&self) -> String {
        let mut edits = self.changes.overlay().edits(NonZeroUsize::MIN);
        let file = written(&*self.file.bytes());
        let (mut text, mut at) = (String::new(), 0);
        while let Some(edit) = edits.next(&Cancel::new()).expect("the file can be read") {
            let Splice { span, text: new } = edit.splice;
            text += &file[at..span.start as usize];
            text += std::str::from_utf8(&new).expect("it is UTF-8");
            at = span.end as usize;
        }
        text + &file[at..]
    }

    /// The new records of a container.
    fn new_ones(&self, at: &Place) -> Vec<(String, String)> {
        new_ones(&self.changes.overlay(), at)
    }
}

fn new_ones(overlay: &Arc<Overlay>, at: &Place) -> Vec<(String, String)> {
    let laid = overlay.over(at);
    let one = |new: &bigjson_core::overlay::Inserted| {
        let after = match new.id {
            RecordId::Inserted { after, .. } => after,
            RecordId::File(_) => panic!("a new record is not in the file"),
        };
        assert_eq!(after, new.after);
        (new.id.to_string(), written(&new.text.to_vec()))
    };
    let all = laid.inserted(&Cancel::new()).expect("it reads");
    all.iter().map(one).collect()
}

fn records(at: &Place) -> Vec<Record> {
    let mut query = Query {
        from: At::Offset(0),
        direction: Direction::Forward,
        count: 1_000,
        inclusive: true,
    };
    let mut all: Vec<Record> = Vec::new();
    loop {
        let found = at.container.records(&query, &Cancel::new());
        let found = found.expect("records");
        all.extend(&found.records);
        match all.last() {
            Some(last) if found.end == End::More => query.from = At::Record(last.start),
            _ => return all,
        }
        query.inclusive = false;
    }
}

fn chunks(at: &Place) -> Vec<Chunk> {
    let known = at.container.chunks().known;
    (0..known)
        .map(|index| at.container.chunk(index).expect("a chunk"))
        .collect()
}

fn now(overlay: &Arc<Overlay>, at: &Place, record: &Record) -> Option<Now> {
    let now = overlay.over(at).now(record, Look::Whole, &Cancel::new());
    now.expect("the record can be read")
}

/// All records of the file in a container as they look now. What `marks` and `deleted` say
/// is compared with it.
fn seen(overlay: &Arc<Overlay>, at: &Place) -> Vec<Seen> {
    let laid = overlay.over(at);
    let bytes = at.container.bytes();
    let records = records(at);
    let all: Vec<Seen> = records
        .iter()
        .map(|record| match now(overlay, at, record) {
            Some(now) => (Some(now.mark), written(&now.text)),
            None => {
                let text = record.text().expect("the index is complete");
                let text = bytes.read_span(text).expect("the record can be read");
                (None, String::from_utf8(text).expect("it is UTF-8"))
            }
        })
        .collect();
    let mut marked = (Vec::new(), Vec::new());
    for chunk in chunks(at) {
        let marks = laid.marks(&chunk, &Cancel::new()).expect("marks");
        let of_chunk = records
            .iter()
            .filter(|record| chunk.span.start <= record.start && record.start < chunk.span.end);
        for position in 0..of_chunk.count() {
            let is_in = |words: &Vec<u64>| {
                let word = words.get(position / 64).copied().unwrap_or(0);
                word >> (position % 64) & 1 == 1
            };
            marked
                .0
                .push(marks.as_ref().is_some_and(|m| is_in(&m.touched)));
            marked
                .1
                .push(marks.as_ref().is_some_and(|m| is_in(&m.deleted)));
        }
    }
    let touched: Vec<bool> = all.iter().map(|(mark, _)| mark.is_some()).collect();
    let gone: Vec<bool> = all
        .iter()
        .map(|(mark, _)| *mark == Some(Mark::Deleted))
        .collect();
    assert_eq!(marked, (touched, gone.clone()));
    assert_eq!(
        laid.deleted(),
        gone.iter().filter(|gone| **gone).count() as u64
    );
    if laid.is_empty() {
        assert!(all.iter().all(|(mark, _)| mark.is_none()));
        assert!(laid.inserted(&Cancel::new()).expect("it reads").is_empty());
    }
    all
}

/// Where a part of the text starts.
fn find(text: &str, part: &str) -> u64 {
    text.find(part).expect("the text has it") as u64
}

fn code(refused: Result<Applied, Refused>) -> ErrorCode {
    match refused {
        Err(Refused::File(error)) => error.code(),
        Err(refused) => panic!("refused in another way: {refused:?}"),
        Ok(applied) => panic!("the change was made: {applied:?}"),
    }
}

// ------------------------------------------------------- one change after the other

#[test]
fn an_edit_shows_from_both_sides() {
    let text = "{\"a\":0}\n{\"list\":[10, {\"x\":1}, 30], \"b\": 2}\n";
    let mut open = lines(text);
    let (root, line) = (open.root(), find(text, "{\"list"));
    let list = open.inside(line, &[key("list")]);
    let middle = find(text, "{\"x\"");
    open.change(&list, middle, set(&[key("x")], "\"new\""));
    assert_eq!(
        open.seen(&list),
        [untouched("10"), edited("{\"x\":\"new\"}"), untouched("30")]
    );
    assert_eq!(
        open.seen(&root),
        [
            untouched("{\"a\":0}"),
            edited("{\"list\":[10, {\"x\":\"new\"}, 30], \"b\": 2}")
        ]
    );
    let overlay = open.changes.overlay();
    let from_line = now(&overlay, &root, &records(&root)[1]).expect("it is edited");
    assert_eq!(from_line.changed, [vec![key("list"), item(1), key("x")]]);
    assert_eq!(from_line.key, None);
    let from_list = now(&overlay, &list, &records(&list)[1]).expect("it is edited");
    assert_eq!(from_list.changed, [vec![key("x")]]);

    // The other way round, in the same line.
    open.change(&root, line, set(&[key("list"), item(2)], "[3]"));
    assert_eq!(open.seen(&list)[2], edited("[3]"));
    let overlay = open.changes.overlay();
    let from_list = now(&overlay, &list, &records(&list)[2]).expect("it is edited");
    assert_eq!(from_list.changed, [Vec::new()]);
    let from_line = now(&overlay, &root, &records(&root)[1]).expect("it is edited");
    let paths = [
        vec![key("list"), item(1), key("x")],
        vec![key("list"), item(2)],
    ];
    assert_eq!(from_line.changed, paths);

    // A list that nothing was done to.
    let mut other = lines("[1,[2]]\n[3,[4]]\n");
    let first = other.root();
    other.change(&first, 0, set(&[item(1), item(0)], "5"));
    assert_eq!(other.seen(&other.inside(0, &[item(1)])), [edited("5")]);
    let second = other.inside(8, &[item(1)]);
    assert!(other.changes.overlay().over(&second).is_empty());
    assert_eq!(other.seen(&second), [untouched("4")]);
}

#[test]
fn edits_of_edits_join() {
    let mut open = lines("{\"a\":1,\"b\":[1,2]}\n");
    let root = open.root();
    let mut expect = |change, text: &str| {
        open.change(&root, 0, change);
        assert_eq!(open.seen(&root), [edited(text)]);
    };
    expect(
        set(&[key("a")], "{\"x\":1,\"y\":[true]}"),
        "{\"a\":{\"x\":1,\"y\":[true]},\"b\":[1,2]}",
    );
    expect(
        set(&[key("a"), key("y"), item(0)], "null"),
        "{\"a\":{\"x\":1,\"y\":[null]},\"b\":[1,2]}",
    );
    expect(
        rename(&[key("a"), key("y")], "long name"),
        "{\"a\":{\"x\":1,\"long name\":[null]},\"b\":[1,2]}",
    );
    expect(
        rename(&[key("a")], "c"),
        "{\"c\":{\"x\":1,\"long name\":[null]},\"b\":[1,2]}",
    );
    expect(
        set(&[key("b"), item(1)], "9"),
        "{\"c\":{\"x\":1,\"long name\":[null]},\"b\":[1,9]}",
    );
    expect(set(&[key("c")], "0"), "{\"c\":0,\"b\":[1,9]}");
    expect(replace("{\"b\":[7,8]}"), "{\"b\":[7,8]}");
    expect(set(&[key("b"), item(0)], "6"), "{\"b\":[6,8]}");
    assert_eq!(open.changes.count(), 8);
}

#[test]
fn a_deleted_owner_closes_what_is_inside() {
    let text = "{\"a\":{\"list\":[1,2]}}\n{\"a\":{\"list\":[3,4]}}\n{\"a\":[5]}\n";
    let mut open = lines(text);
    let root = open.root();
    let (second, third) = (find(text, "{\"a\":{\"list\":[3"), find(text, "{\"a\":[5"));
    let steps = [key("a"), key("list")];
    let (one, two, three) = (
        open.inside(0, &steps),
        open.inside(second, &steps),
        open.inside(third, &[key("a")]),
    );
    open.change(&one, find(text, "1"), replace("10"));
    open.change(&root, 0, set(&[key("a")], "{\"list\":[1,2]}"));
    open.change(&root, second, NewChange::Delete);
    let overlay = open.changes.overlay();
    let after = |place: &Place| {
        let after = overlay.path_after(&place.path, None, &Cancel::new());
        after.expect("the file can be read")
    };
    assert_eq!(after(&one), None);
    assert_eq!(after(&two), None);
    assert!(after(&three).is_some());
    assert!(after(&root).is_some());
    // Nothing is there: every record is deleted.
    assert_eq!(open.seen(&one), [deleted("1"), deleted("2")]);
    assert_eq!(open.seen(&two), [deleted("3"), deleted("4")]);
    assert_eq!(open.seen(&three), [untouched("5")]);
    for change in [
        set(&[key("x")], "1"),
        replace("1"),
        NewChange::Delete,
        NewChange::Duplicate,
        insert("1"),
    ] {
        let record = Some(RecordId::File(find(text, "1")));
        let refused = open.add(&one, record, change);
        assert_eq!(code(refused), ErrorCode::ContainerGone);
    }
    let refused = open.add(&one, None, insert("1"));
    assert_eq!(code(refused), ErrorCode::ContainerGone);
    assert_eq!(open.changes.count(), 3);
}

#[test]
fn an_edit_of_a_deleted_record_is_refused() {
    let text = "{\"list\":[[1],2]}\n7\n";
    let mut open = lines(text);
    let root = open.root();
    let list = open.inside(0, &[key("list")]);
    let inner = open.inside(0, &[key("list"), item(0)]);
    let is_deleted = |refused: Result<Applied, Refused>| {
        assert!(matches!(refused, Err(Refused::IsDeleted)), "{refused:?}");
    };
    let changes = |path: &[PathStep]| {
        [
            set(path, "1"),
            rename(path, "x"),
            replace("1"),
            NewChange::Duplicate,
            NewChange::Delete,
        ]
    };
    // An item first, and then the line around it.
    let first = RecordId::File(find(text, "[1]"));
    open.add(&list, Some(first), NewChange::Delete)
        .expect("it is there");
    for change in changes(&[item(0)]) {
        is_deleted(open.add(&list, Some(first), change));
    }
    let one = RecordId::File(find(text, "1]"));
    is_deleted(open.add(&inner, Some(one), replace("5")));
    is_deleted(open.add(&inner, None, insert("5")));
    open.change(&root, 0, NewChange::Delete);
    for change in changes(&[key("list")]) {
        is_deleted(open.add(&root, Some(RecordId::File(0)), change));
    }
    let two = RecordId::File(find(text, "2]"));
    for change in changes(&[]) {
        is_deleted(open.add(&list, Some(two), change));
    }
    is_deleted(open.add(&list, Some(two), insert("3")));
    // It looks as it did when it was deleted.
    assert_eq!(
        open.seen(&root),
        [deleted("{\"list\":[2]}"), untouched("7")]
    );
    assert_eq!(open.seen(&list), [deleted("[1]"), deleted("2")]);
    // Beside a deleted record there is a place.
    let new = open.new_record(&root, Some(RecordId::File(0)), insert("8"));
    assert_eq!(open.new_ones(&root), [(new.to_string(), "8".to_owned())]);
}

#[test]
fn a_new_record_stands_at_its_place() {
    let text = "1\n2\n3\n";
    let mut open = lines(text);
    let root = open.root();
    let of_file = |offset| Some(RecordId::File(offset));
    let ids = |open: &Opened, at: &Place| -> Vec<(String, String)> { open.new_ones(at) };
    let pairs = |all: &[(&str, &str)]| -> Vec<(String, String)> {
        all.iter()
            .map(|(id, text)| ((*id).to_owned(), (*text).to_owned()))
            .collect()
    };
    let a = open.new_record(&root, of_file(2), insert("\"a\""));
    let b = open.new_record(&root, of_file(2), insert("\"b\""));
    open.new_record(&root, Some(a), insert("\"c\""));
    open.new_record(&root, None, insert("\"d\""));
    open.new_record(&root, None, insert("\"e\""));
    open.new_record(&root, of_file(0), insert("\"f\""));
    open.new_record(&root, Some(b), NewChange::Duplicate);
    let all = [
        ("start+5", "\"e\""),
        ("start+4", "\"d\""),
        ("0+6", "\"f\""),
        ("2+2", "\"b\""),
        ("2+7", "\"b\""),
        ("2+1", "\"a\""),
        ("2+3", "\"c\""),
    ];
    assert_eq!(ids(&open, &root), pairs(&all));
    assert_eq!(open.seen(&root), ["1", "2", "3"].map(untouched));

    // No number comes twice, also after undo.
    open.step(Step::Undo).expect("undone");
    open.step(Step::Undo).expect("undone");
    let next = open.new_record(&root, of_file(4), insert("\"g\""));
    assert_eq!(next.to_string(), "4+8");
    // One that is deleted is gone, and what follows it stays.
    open.add(&root, Some(a), NewChange::Delete)
        .expect("deleted");
    let left = [
        ("start+5", "\"e\""),
        ("start+4", "\"d\""),
        ("2+2", "\"b\""),
        ("2+3", "\"c\""),
        ("4+8", "\"g\""),
    ];
    assert_eq!(ids(&open, &root), pairs(&left));
    assert_eq!(
        code(open.add(&root, Some(a), replace("1"))),
        ErrorCode::BadId
    );
    open.step(Step::Undo).expect("undone");
    assert_eq!(ids(&open, &root)[3], pairs(&[("2+1", "\"a\"")])[0]);

    // In lists that are empty, and in the record around them.
    let mut open = document("{\"x\":[],\"y\":[ ]}");
    let (x, y) = (open.inside(1, &[]), open.inside(8, &[]));
    let root = open.root();
    let first = open.new_record(&x, None, insert("{\"a\": 1}"));
    assert_eq!(first.to_string(), "start+1");
    open.new_record(&y, None, insert("2"));
    open.new_record(&y, None, insert("3"));
    let last = open.new_record(&x, Some(first), insert("4"));
    assert_eq!(last.to_string(), "start+4");
    assert_eq!(
        open.new_ones(&x),
        pairs(&[("start+1", "{\"a\":1}"), ("start+4", "4")])
    );
    assert_eq!(
        open.seen(&root),
        [edited("[{\"a\":1},4]"), edited("[ 3,2 ]")]
    );
    assert_eq!(open.new_ones(&root), []);
}

#[test]
fn a_duplicate_is_a_copy_of_now() {
    let mut open = lines("{\"a\": 1}\n");
    let root = open.root();
    open.change(&root, 0, set(&[key("a")], "[2]"));
    let one = open.new_record(&root, Some(RecordId::File(0)), NewChange::Duplicate);
    open.add(&root, Some(one), set(&[key("a"), item(0)], "3"))
        .expect("a new record can be edited");
    let two = open.new_record(&root, Some(one), NewChange::Duplicate);
    // Later changes of the first do not reach its copy.
    open.change(&root, 0, replace("0"));
    open.add(&root, Some(one), rename(&[key("a")], "b"))
        .expect("a new record can be edited");
    let texts = [(one, "{\"b\": [3]}"), (two, "{\"a\": [3]}")];
    let texts = texts.map(|(id, text)| (id.to_string(), text.to_owned()));
    assert_eq!(open.new_ones(&root), texts);

    let most = usize::try_from(DUPLICATE_MAX_BYTES).expect("it fits");
    let text = format!(
        "\"{}\"\n\"{}\"\n",
        "x".repeat(most - 2),
        "x".repeat(most - 1)
    );
    let mut open = lines(&text);
    let root = open.root();
    let copy = open.new_record(&root, Some(RecordId::File(0)), NewChange::Duplicate);
    let next = RecordId::File(most as u64 + 1);
    let refused = open.add(&root, Some(next), NewChange::Duplicate);
    let Err(Refused::File(Error::TooLarge { bytes, limit })) = refused else {
        panic!("a copy that is too large: {refused:?}");
    };
    assert_eq!(
        (bytes, limit),
        (DUPLICATE_MAX_BYTES + 1, DUPLICATE_MAX_BYTES)
    );
    open.add(&root, Some(copy), NewChange::Duplicate)
        .expect("16 MiB are allowed");
}

#[test]
fn objects_take_no_new_record() {
    let mut open = document("{\"a\":[1]}");
    let root = open.root();
    for (record, change) in [
        (Some(RecordId::File(1)), insert("1")),
        (None, insert("1")),
        (Some(RecordId::File(1)), NewChange::Duplicate),
    ] {
        let refused = open.add(&root, record, change);
        assert!(matches!(refused, Err(Refused::IsObject)), "{refused:?}");
    }
    for text in ["7", " \"text\"", "null", " "] {
        let mut open = document(text);
        let root = open.root();
        let record = records(&root).first().map(Record::id);
        for (record, change) in [(None, insert("1")), (record, NewChange::Duplicate)] {
            let refused = open.add(&root, record, change);
            assert!(matches!(refused, Err(Refused::IsOneValue)), "{refused:?}");
        }
    }
    let mut open = document(" 7");
    let root = open.root();
    open.change(&root, 1, replace("[8]"));
    assert_eq!(open.seen(&root), [edited("[8]")]);
    // It is still one value.
    let refused = open.add(&root, None, insert("1"));
    assert!(matches!(refused, Err(Refused::IsOneValue)), "{refused:?}");
    // A line is a place for one, whatever it holds.
    let mut open = lines("7\n");
    let root = open.root();
    open.new_record(&root, None, insert("6"));
}

#[test]
fn a_member_can_be_renamed_and_deleted() {
    let text = "{\"a\": 1, \"b\": [2], \"\\u0063\": 3}";
    let mut open = document(text);
    let root = open.root();
    let (b, c) = (find(text, "\"b"), find(text, "\"\\u"));
    open.change(&root, 1, rename(&[], "new \"name\""));
    let overlay = open.changes.overlay();
    let member = now(&overlay, &root, &records(&root)[0]).expect("it is edited");
    assert_eq!(member.key.as_deref(), Some("new \"name\""));
    assert_eq!(member.mark, Mark::Edited);
    assert_eq!(written(&member.text), "1");
    assert_eq!(member.changed, Vec::<Vec<PathStep>>::new());
    for taken in ["b", "c"] {
        let refused = open.add(&root, Some(RecordId::File(1)), rename(&[], taken));
        assert!(matches!(refused, Err(Refused::NameTaken)), "{refused:?}");
    }
    // The old name is free now, and so is that of a deleted member.
    open.change(&root, b, rename(&[], "a"));
    open.change(&root, c, NewChange::Delete);
    open.change(&root, 1, rename(&[], "c"));
    open.change(&root, b, set(&[item(0)], "20"));
    open.change(&root, 1, replace("10"));
    let member = |index: usize| {
        let overlay = open.changes.overlay();
        now(&overlay, &root, &records(&root)[index]).expect("it is touched")
    };
    assert_eq!(member(0).key.as_deref(), Some("c"));
    assert_eq!(member(1).key.as_deref(), Some("a"));
    assert_eq!(member(2).key, None);
    assert_eq!(
        open.seen(&root),
        [edited("10"), edited("[20]"), deleted("3")]
    );
    // To its own name: nothing changes.
    let same = open.add(&root, Some(RecordId::File(1)), rename(&[], "c"));
    let same = same.expect("nothing is wrong with it");
    assert_eq!((same.is_changed, same.seq), (false, None));
    // An item has no name.
    let mut open = lines("[1]\n");
    let root = open.root();
    let refused = open.add(&root, Some(RecordId::File(0)), rename(&[], "x"));
    assert_eq!(code(refused), ErrorCode::BadId);
}

#[test]
fn a_broken_record_is_replaced_or_deleted() {
    let text = "{\"a\":1,}\n{\"a\":1}\n1 2\n\nx\n";
    let mut open = lines(text);
    let root = open.root();
    for change in [
        set(&[key("a")], "2"),
        rename(&[key("a")], "b"),
        NewChange::Duplicate,
    ] {
        let refused = open.add(&root, Some(RecordId::File(0)), change);
        assert!(matches!(refused, Err(Refused::IsBroken)), "{refused:?}");
    }
    open.change(&root, 0, replace("{\"a\":1}"));
    // Now it can be changed.
    open.change(&root, 0, set(&[key("a")], "2"));
    // Only white space goes, and still it is another text.
    open.change(&root, find(text, "1 2"), replace("12"));
    // An empty line is a record that is broken.
    let empty = find(text, "\nx");
    open.change(&root, empty, replace("[0]"));
    open.change(&root, find(text, "x"), NewChange::Delete);
    assert_eq!(
        open.seen(&root),
        [
            edited("{\"a\":2}"),
            untouched("{\"a\":1}"),
            edited("12"),
            edited("[0]"),
            deleted("x")
        ]
    );
    open.change(&root, empty, NewChange::Delete);
    assert_eq!(open.seen(&root)[3], deleted("[0]"));
}

#[test]
fn the_first_mebibyte() {
    let most = usize::try_from(CHANGE_TEXT_MAX_BYTES).expect("it fits");
    let text = |size: usize| format!("\"{}\"", "x".repeat(size - 2));
    let mut open = lines("{\"a\":1}\n");
    let root = open.root();
    let first = Some(RecordId::File(0));
    let too_large = |refused: Result<Applied, Refused>| match refused {
        Err(Refused::File(Error::TooLarge { bytes, limit })) => {
            assert_eq!((bytes, limit), (most as u64 + 1, most as u64));
        }
        other => panic!("it is taken, or refused in another way: {other:?}"),
    };
    let path = [key("a")];
    too_large(open.add(&root, first, set(&path, &text(most + 1))));
    too_large(open.add(&root, first, replace(&text(most + 1))));
    too_large(open.add(&root, first, insert(&text(most + 1))));
    too_large(open.add(&root, first, rename(&path, &"x".repeat(most + 1))));
    open.change(&root, 0, set(&path, &text(most)));
    open.change(&root, 0, rename(&path, &"x".repeat(most)));
    open.change(&root, 0, replace(&text(most)));
    open.new_record(&root, first, insert(&text(most)));
    let not_json = open.add(&root, first, replace("{\"a\" 1}"));
    let Err(Refused::NotJson(error)) = not_json else {
        panic!("it is not JSON: {not_json:?}");
    };
    assert_eq!(error.offset, 5);
}

#[test]
fn doubled_names_follow_the_rule() {
    let text = "{\"a\":1,\"b\":2,\"\\u0061\":3}";
    let mut open = lines(&format!("{text}\n"));
    let root = open.root();
    open.change(&root, 0, set(&[key("a")], "4"));
    assert_eq!(
        open.seen(&root),
        [edited("{\"a\":1,\"b\":2,\"\\u0061\":4}")]
    );
    open.change(&root, 0, rename(&[key("a")], "c"));
    let renamed = "{\"c\":1,\"b\":2,\"c\":4}";
    assert_eq!(open.seen(&root), [edited(renamed)]);
    let overlay = open.changes.overlay();
    let line = now(&overlay, &root, &records(&root)[0]).expect("it is edited");
    // Both ways lead to the last one.
    assert_eq!(line.changed, [[key("c")]]);
    let refused = open.add(&root, Some(RecordId::File(0)), rename(&[key("b")], "c"));
    assert!(matches!(refused, Err(Refused::NameTaken)), "{refused:?}");

    // The same object on the screen: only the one that was named gets it.
    let mut open = document(text);
    let root = open.root();
    open.change(&root, 1, rename(&[], "c"));
    let overlay = open.changes.overlay();
    let names = records(&root)
        .iter()
        .map(|record| now(&overlay, &root, record).and_then(|now| now.key))
        .collect::<Vec<_>>();
    assert_eq!(names, [Some("c".to_owned()), None, None]);
    // One that is deleted or gets another value is the one on the screen.
    open.change(&root, 1, replace("10"));
    open.change(&root, find(text, "\"\\u"), NewChange::Delete);
    assert_eq!(
        open.seen(&root),
        [edited("10"), untouched("2"), deleted("3")]
    );
}

/// Of members with one name only the one that is meant gets the new name.
#[test]
fn one_of_doubled_names_can_be_renamed() {
    let text = r#"{"a":1,"b":{"c":2,"c":3,"d":0},"a":4,"\u0061":5}"#;
    let one = |path: &[PathStep], nth| {
        let mut open = lines(text);
        let root = open.root();
        let seq = open.change(&root, 0, rename_nth(path, "x", nth));
        let now = open.seen(&root).remove(0).1;
        let entry = open.changes.list().next().expect("a change");
        let What::Rename { before, after, .. } = entry.what else {
            panic!("{entry:?}");
        };
        assert_eq!((before, after), (path_name(path), "x"));
        // And back again.
        assert!(open.undo() && open.redo());
        assert_eq!(open.seen(&root).remove(0).1, now);
        open.step(Step::Revert(seq)).expect("it is pending");
        assert_eq!(open.seen(&root), [untouched(text)]);
        now
    };
    fn path_name(path: &[PathStep]) -> &str {
        match path.last() {
            Some(PathStep::Key(name)) => name,
            _ => panic!("a name"),
        }
    }
    let a = [key("a")];
    assert_eq!(one(&a, 1), text.replacen("\"a\":1", "\"x\":1", 1));
    assert_eq!(one(&a, 2), text.replacen("\"a\":4", "\"x\":4", 1));
    assert_eq!(one(&a, 3), text.replacen("\"\\u0061\"", "\"x\"", 1));
    let c = [key("b"), key("c")];
    assert_eq!(one(&c, 1), text.replacen("\"c\":2", "\"x\":2", 1));
    assert_eq!(one(&c, 2), text.replacen("\"c\":3", "\"x\":3", 1));

    let mut open = lines(text);
    let root = open.root();
    let first = Some(RecordId::File(0));
    for (path, nth) in [
        (&a[..], 0),
        (&a, 4),
        (&a, u64::MAX),
        (&c, 3),
        (&[key("n")], 1),
    ] {
        let refused = open.add(&root, first, rename_nth(path, "x", nth));
        assert_eq!(code(refused), ErrorCode::BadId, "{path:?} {nth}");
    }
    // Any member that has the new name is in the way, and the own name changes nothing.
    let refused = open.add(&root, first, rename_nth(&a, "b", 2));
    assert!(matches!(refused, Err(Refused::NameTaken)));
    let same = open.add(&root, first, rename_nth(&a, "a", 2));
    assert!(!same.expect("nothing to do").is_changed);
    open.change(&root, 0, rename_nth(&a, "x", 2));
    let refused = open.add(&root, first, rename_nth(&a, "x", 1));
    assert!(matches!(refused, Err(Refused::NameTaken)));
}

/// A rename of one member belongs to its value, as every other change does.
#[test]
fn a_rename_of_one_member_stays_with_it() {
    let text = r#"{"a":1,"a":2,"a":3}"#;
    let a = [key("a")];
    let here: &[PathStep] = &[];
    // Its number is another one when the first is not renamed any more.
    let changes = [
        (here, rename_nth(&a, "b", 1)),
        (here, rename_nth(&a, "c", 1)),
    ];
    let after = edited(r#"{"a":1,"c":2,"a":3}"#);
    assert_eq!(reverted(text, &changes, 1).0, after);
    // A later change of the member, and one that renames all that have the name by then.
    let changes = [
        (here, rename_nth(&a, "b", 2)),
        (here, set(&[key("b")], "7")),
        (here, set(&a, "8")),
        (here, rename(&a, "c")),
    ];
    let after = edited(r#"{"c":1,"c":7,"c":8}"#);
    assert_eq!(reverted(text, &changes, 1).0, after);
    // A rename that would meet its new name rests.
    let changes = [
        (here, rename(&a, "b")),
        (here, rename_nth(&[key("b")], "a", 2)),
    ];
    assert_eq!(reverted(text, &changes, 1), (untouched(text), 1));
}

/// A member on the screen is told by its id.
#[test]
fn a_record_of_an_object_is_renamed_alone() {
    let text = r#"{"a":1,"b":2,"a":[3],"a":4}"#;
    let mut open = document(text);
    let root = open.root();
    let third = find(text, "\"a\":[3]");
    open.change(&root, third, replace("7"));
    let seq = open.change(&root, third, rename(&[], "x"));
    assert_eq!(open.saved(), r#"{"a":1,"b":2,"x":7,"a":4}"#);
    open.change(&root, 1, rename_nth(&[], "y", 1));
    assert_eq!(open.saved(), r#"{"y":1,"b":2,"x":7,"a":4}"#);
    let refused = open.add(&root, Some(RecordId::File(third)), rename(&[], "y"));
    assert!(matches!(refused, Err(Refused::NameTaken)));
    open.step(Step::Revert(seq)).expect("it is pending");
    assert_eq!(open.saved(), r#"{"y":1,"b":2,"a":7,"a":4}"#);
    // It is the first one with this name now, and no other number is.
    let refused = open.add(&root, Some(RecordId::File(third)), rename_nth(&[], "x", 2));
    assert_eq!(code(refused), ErrorCode::BadId);
    open.change(&root, third, rename_nth(&[], "x", 1));
    assert_eq!(open.saved(), r#"{"y":1,"b":2,"x":7,"a":4}"#);
}

#[test]
fn a_new_text_is_spaced_like_its_place() {
    let object = "{\"x\" : [1 ,\n2]}";
    // Each line has its own habit.
    let text = "{\"a\": 1, \"b\":2}\n{\"a\":1}\n[7]\n";
    let mut open = lines(text);
    let root = open.root();
    open.change(&root, 0, set(&[key("b")], object));
    open.change(&root, 16, set(&[key("a")], object));
    let (first, last) = (RecordId::File(0), RecordId::File(24));
    open.new_record(&root, Some(first), insert(object));
    open.new_record(&root, None, insert(object));
    open.new_record(&root, Some(last), insert(object));
    assert_eq!(
        open.seen(&root),
        [
            edited("{\"a\": 1, \"b\":{\"x\": [1, 2]}}"),
            edited("{\"a\":{\"x\":[1,2]}}"),
            untouched("[7]")
        ]
    );
    let texts: Vec<String> = open.new_ones(&root).into_iter().map(|new| new.1).collect();
    let wide = "{\"x\": [1, 2]}";
    assert_eq!(texts, [wide, wide, "{\"x\":[1,2]}"]);
    // A number tells nothing, but the line does.
    let mut open = lines("{\"l\": [1, 2]}\n");
    let list = open.inside(0, &[key("l")]);
    open.change(&list, 7, replace(object));
    assert_eq!(open.seen(&list)[0], edited(wide));

    // A document: like the neighbours, at the depth of the value.
    let text = "{\n  \"list\": [\n    {\n      \"a\": 1\n    },\n    7\n  ],\n  \"x\": []\n}\n";
    let mut open = document(text);
    let root = open.root();
    let list = open.inside(find(text, "\"list"), &[]);
    let record = find(text, "{\n      ");
    open.change(&list, record, set(&[key("a")], object));
    let object_inside = "{\n        \"x\": [\n          1,\n          2\n        ]\n      }";
    let after = format!("{{\n      \"a\": {object_inside}\n    }}");
    assert_eq!(open.seen(&list)[0], edited(&after));
    open.new_record(&list, Some(RecordId::File(record)), insert(object));
    open.change(&list, find(text, "7"), replace("{\"y\":0}"));
    let new = "{\n      \"x\": [\n        1,\n        2\n      ]\n    }";
    assert_eq!(open.new_ones(&list)[0].1, new);
    let last = "{\n      \"y\": 0\n    }";
    assert_eq!(open.seen(&list)[1], edited(last));
    let around = format!("[\n    {after},\n    {new},\n    {last}\n  ]");
    assert_eq!(open.seen(&root)[0], edited(&around));

    // Each record on a line of its own, and nothing more: there are no levels to take over.
    let flat_text = "[\n{\"a\":1},\n7\n]";
    let mut flat = document(flat_text);
    let flat_root = flat.root();
    flat.change(&flat_root, find(flat_text, "7"), replace(object));
    assert_eq!(flat.seen(&flat_root)[1], edited("{\"x\":[1,2]}"));

    // Only the spacing is another one: that is no change.
    let same = "[ {\"a\":{\"x\":[1,2]}} , {\"x\":[1,2]} , {\"y\":0} ]";
    let place = Some(RecordId::File(find(text, "\"list")));
    let nothing = open.add(&root, place, replace(same)).expect("no fault");
    assert_eq!((nothing.is_changed, nothing.seq), (false, None));
    let nothing = open.add(&root, place, set(&[item(2), key("y")], " 0 "));
    assert!(!nothing.expect("no fault").is_changed);
    assert_eq!(open.changes.count(), 3);
}

/// Only a new value with line ends takes the spacing of its place (design spec, section 10).
#[test]
fn a_new_value_on_one_line_stays_as_typed() {
    let typed = " {\"x\" : [1 ,2]} ";
    let after = "{\"x\" : [1 ,2]}";
    let mut open = lines("{\"a\":1}\n");
    let root = open.root();
    open.change(&root, 0, set(&[key("a")], typed));
    assert_eq!(open.seen(&root)[0], edited(&format!("{{\"a\":{after}}}")));

    let text = "{\n  \"list\": [\n    {\n      \"a\": 1\n    }\n  ]\n}\n";
    let mut open = document(text);
    let root = open.root();
    let place = find(text, "\"list");
    open.change(&root, place, set(&[item(0), key("a")], typed));
    let shown = format!("[\n    {{\n      \"a\": {after}\n    }}\n  ]");
    assert_eq!(open.seen(&root)[0], edited(&shown));
    // A lone carriage return is a line end, too: in a file of lines the value is on one line then.
    for typed in [
        "{\"x\" :\r[1 ,2]}",
        "{\"x\" :\r\n[1 ,2]}",
        "{\"x\" :\n[1 ,2]}",
    ] {
        let mut open = lines("{\"a\":1}\n");
        let root = open.root();
        open.change(&root, 0, set(&[key("a")], typed));
        assert_eq!(
            open.seen(&root)[0],
            edited("{\"a\":{\"x\":[1,2]}}"),
            "{typed:?}"
        );
    }
    // No JSON is refused as before, and only another spacing is no change.
    let refused = open.add(
        &root,
        Some(RecordId::File(place)),
        set(&[item(0), key("a")], "{x"),
    );
    assert!(matches!(refused, Err(Refused::NotJson(_))));
    let same = set(&[item(0), key("a")], "{\"x\":[1,2]}");
    let nothing = open.add(&root, Some(RecordId::File(place)), same);
    assert!(!nothing.expect("no fault").is_changed);
}

/// What stands behind an object on one line says nothing about it.
#[test]
fn an_object_on_one_line_keeps_its_spaces() {
    let text = "{\n  \"o\": {\"m\": \"x\", \"n\": 1},\n  \"k\": 1\n}\n";
    let mut open = document(text);
    let object = open.inside(find(text, "\"o"), &[]);
    open.change(&object, find(text, "\"m"), replace("{\"a\":[1,\n2]}"));
    let after = "{\"m\": {\"a\": [1, 2]}, \"n\": 1}";
    let root = open.root();
    assert_eq!(open.seen(&root)[0], edited(after));
}

#[test]
fn commas_go_with_deleted_items() {
    let text = "{\"l\":[ 1 , 2 ,3, 4 ]}";
    let offset = |digit: &str| find(text, digit);
    // The order in which they go does not matter.
    for (orders, after) in [
        (&["1"][..], "{\"l\":[ 2 ,3, 4 ]}"),
        (&["2"], "{\"l\":[ 1 , 3, 4 ]}"),
        (&["4"], "{\"l\":[ 1 , 2 ,3 ]}"),
        (&["2", "3"], "{\"l\":[ 1 , 4 ]}"),
        (&["3", "2"], "{\"l\":[ 1 , 4 ]}"),
        (&["1", "3"], "{\"l\":[ 2 ,4 ]}"),
        (&["4", "2", "3"], "{\"l\":[ 1 ]}"),
        (&["1", "2", "4"], "{\"l\":[ 3 ]}"),
        (&["3", "1", "4", "2"], "{\"l\":[]}"),
    ] {
        let mut open = lines(text);
        let (root, list) = (open.root(), open.inside(0, &[key("l")]));
        for digit in orders {
            open.change(&list, offset(digit), NewChange::Delete);
        }
        assert_eq!(open.seen(&root), [edited(after)], "{orders:?}");
        let overlay = open.changes.overlay();
        let line = now(&overlay, &root, &records(&root)[0]).expect("it is edited");
        assert!(!line.changed.is_empty());
        assert!(line.changed.iter().all(|path| *path == [key("l")]));
    }
    // New ones take the separator between their neighbours.
    let mut open = lines(text);
    let (root, list) = (open.root(), open.inside(0, &[key("l")]));
    let id = |digit: &str| Some(RecordId::File(offset(digit)));
    let five = open.new_record(&list, id("2"), insert("5"));
    assert_eq!(open.seen(&root), [edited("{\"l\":[ 1 , 2 ,5 ,3, 4 ]}")]);
    let overlay = open.changes.overlay();
    let line = now(&overlay, &root, &records(&root)[0]).expect("it is edited");
    assert_eq!(line.changed, [[key("l")]]);
    open.change(&list, offset("2"), NewChange::Delete);
    assert_eq!(open.seen(&root), [edited("{\"l\":[ 1 , 5 ,3, 4 ]}")]);
    open.new_record(&list, None, insert("0"));
    assert_eq!(open.seen(&root), [edited("{\"l\":[ 0 , 1 , 5 ,3, 4 ]}")]);
    open.new_record(&list, id("4"), insert("6"));
    let all = "{\"l\":[ 0 , 1 , 5 ,3, 4, 6 ]}";
    assert_eq!(open.seen(&root), [edited(all)]);
    // The record around it can change a new one, and take all away.
    open.change(&root, 0, set(&[key("l"), item(2)], "\"five\""));
    assert_eq!(
        open.new_ones(&list)[1],
        (five.to_string(), "\"five\"".to_owned())
    );
    open.change(&root, 0, set(&[key("l"), item(3)], "30"));
    assert_eq!(open.seen(&list)[2], edited("30"));
    let all = "{\"l\":[ 0 , 1 , \"five\" ,30, 4, 6 ]}";
    assert_eq!(open.seen(&root), [edited(all)]);
    open.change(&root, 0, set(&[key("l")], "[]"));
    assert_eq!(open.seen(&root), [edited("{\"l\":[]}")]);
    assert_eq!(open.new_ones(&list), []);
}

/// Above 64 MiB a path leads to the first of doubled names.
#[test]
fn an_object_above_64_mib_can_be_renamed() {
    let long = "x".repeat(64 << 20);
    let text = format!("{{\"a\":1,\"b\":\"{long}\",\"a\":2,\"c\":3}}\n[0]\n");
    let mut open = lines(&text);
    let root = open.root();
    let ends = |open: &Opened| {
        let seen = open.seen(&root);
        let (mark, text) = &seen[0];
        assert_eq!(*mark, Some(Mark::Edited));
        (text[..10].to_owned(), text[text.len() - 13..].to_owned())
    };
    open.change(&root, 0, set(&[key("a")], "7"));
    let after = |first: &str, last: &str| (first.to_owned(), last.to_owned());
    assert_eq!(ends(&open), after("{\"a\":7,\"b\"", ",\"a\":2,\"c\":3}"));
    let first = Some(RecordId::File(0));
    let refused = open.add(&root, first, rename(&[key("a")], "c"));
    assert!(matches!(refused, Err(Refused::NameTaken)), "{refused:?}");
    open.change(&root, 0, rename(&[key("a")], "d"));
    assert_eq!(ends(&open), after("{\"d\":7,\"b\"", ",\"d\":2,\"c\":3}"));
    let refused = open.add(&root, first, set(&[key("a")], "1"));
    assert_eq!(code(refused), ErrorCode::BadId);
    // For a row only the beginning is looked at.
    let splices = |look| {
        let laid = open.changes.overlay().over(&root);
        let now = laid.now(&records(&root)[0], look, &Cancel::new());
        let now = now.expect("the file can be read").expect("it is edited");
        now.text.splices().len()
    };
    assert_eq!((splices(Look::Whole), splices(Look::Beginning)), (3, 2));
    // The long value goes. It is larger than what is read to look whether it is the same.
    open.change(
        &root,
        0,
        set(&[key("b")], &format!("\"{}\"", "x".repeat(100))),
    );
    let after = format!("{{\"d\":7,\"b\":\"{}\",\"d\":2,\"c\":3}}", "x".repeat(100));
    assert_eq!(open.seen(&root)[0], edited(&after));
    // Now it is a small one, and the last of doubled names counts.
    open.change(&root, 0, set(&[key("d")], "8"));
    let after = after.replace("\"d\":2", "\"d\":8");
    assert_eq!(open.seen(&root)[0], edited(&after));
}

/// What stands between two records is taken over with a new one, up to a limit.
#[test]
fn white_space_is_not_copied_without_end() {
    for (space, is_copied) in [(4_095, true), (4_096, false)] {
        let space = " ".repeat(space);
        let mut open = lines(&format!("[1,{space}2]\n[{space} ]\n"));
        let root = open.root();
        let two = open.inside(0, &[]);
        open.new_record(&two, Some(RecordId::File(1)), insert("9"));
        let copied = if is_copied { space.as_str() } else { "" };
        let after = format!("[1,{copied}9,{space}2]");
        assert_eq!(open.seen(&root)[0], edited(&after));
        let empty = open.inside(space.len() as u64 + 6, &[]);
        open.new_record(&empty, None, insert("9"));
        let behind = if is_copied {
            format!("{space} ")
        } else {
            String::new()
        };
        assert_eq!(open.seen(&root)[1], edited(&format!("[{space} 9{behind}]")));
    }
}

/// A list ends before a fault in it. What stands from there on stays as it is.
#[test]
fn a_fault_stays_as_it_is() {
    let text = "[1, 2,x\n";
    let deleted_two = |also_first: bool| {
        let mut open = lines(text);
        let (root, list) = (open.root(), open.inside(0, &[]));
        assert_eq!(records(&list).len(), 2);
        open.change(&list, 4, NewChange::Delete);
        if also_first {
            open.change(&list, 1, NewChange::Delete);
        }
        open.seen(&root)
    };
    assert_eq!(deleted_two(false), [edited("[1,x")]);
    assert_eq!(deleted_two(true), [edited("[,x")]);
    let mut open = lines(text);
    let (root, list) = (open.root(), open.inside(0, &[]));
    open.new_record(&list, Some(RecordId::File(4)), insert("9"));
    open.change(&list, 1, replace("10"));
    assert_eq!(open.seen(&root), [edited("[10, 2, 9,x")]);
    // Nobody can say which value of a broken record it was.
    let overlay = open.changes.overlay();
    let line = now(&overlay, &root, &records(&root)[0]).expect("it is edited");
    assert_eq!(line.changed, [Vec::new()]);

    // The names of an object up to its fault are those that are there.
    let text = "{\"a\":1,\"b\":2,\"a\":3,x}";
    let mut open = document(text);
    let root = open.root();
    assert_eq!(records(&root).len(), 3);
    let refused = open.add(&root, Some(RecordId::File(1)), rename(&[], "b"));
    assert!(matches!(refused, Err(Refused::NameTaken)), "{refused:?}");
    open.change(&root, 1, rename(&[], "c"));
    let overlay = open.changes.overlay();
    let names = records(&root)
        .iter()
        .map(|record| now(&overlay, &root, record).and_then(|now| now.key))
        .collect::<Vec<_>>();
    assert_eq!(names, [Some("c".to_owned()), None, None]);
}

/// A page can send anything.
#[test]
fn a_place_that_does_not_fit_is_refused() {
    let text = "{\"l\":[10,20],\"o\":{\"x\":1}}\n[30]\n";
    let mut open = lines(text);
    let root = open.root();
    let list = open.inside(0, &[key("l")]);
    let other = open.inside(find(text, "[30"), &[]);
    let line = Some(RecordId::File(0));
    for path in [
        vec![],
        vec![key("m")],
        vec![key("l"), item(2)],
        vec![key("l"), key("x")],
        vec![item(0)],
        vec![key("o"), key("x"), key("y")],
        vec![key("o"); 10_000],
    ] {
        assert_eq!(
            code(open.add(&root, line, set(&path, "1"))),
            ErrorCode::BadId
        );
        assert_eq!(
            code(open.add(&root, line, rename(&path, "n"))),
            ErrorCode::BadId
        );
    }
    let path = [key("l"), item(0)];
    assert_eq!(
        code(open.add(&root, line, rename(&path, "n"))),
        ErrorCode::BadId
    );
    let new = open.new_record(&list, Some(RecordId::File(6)), insert("15"));
    let elsewhere = |after: Option<u64>, sequence| Some(RecordId::Inserted { after, sequence });
    for (at, record) in [
        (&root, Some(RecordId::File(1))),
        (&root, Some(RecordId::File(1_000))),
        (&list, Some(RecordId::File(0))),
        (&root, Some(new)),
        (&other, Some(new)),
        (&list, elsewhere(Some(6), 2)),
        (&list, elsewhere(None, 1)),
        (&list, elsewhere(Some(9), 1)),
        (&list, elsewhere(Some(u64::MAX), u64::MAX)),
        (&list, None),
    ] {
        for change in [replace("1"), NewChange::Delete, NewChange::Duplicate] {
            let refused = open.add(at, record, change);
            assert_eq!(code(refused), ErrorCode::BadId, "{record:?}");
        }
        if record.is_some() {
            let refused = open.add(at, record, insert("1"));
            assert_eq!(code(refused), ErrorCode::BadId, "{record:?}");
        }
    }
    assert_eq!(open.changes.count(), 1);
}

// ------------------------------------------------------------------------- steps

/// All that a reader sees of a few containers, and the list.
type Moment = (Vec<(Vec<Seen>, Vec<(String, String)>)>, Vec<u64>, usize);

impl Opened {
    fn moment(&self, places: &[&Place]) -> Moment {
        let seen = places.iter().map(|at| (self.seen(at), self.new_ones(at)));
        let list: Vec<u64> = self.changes.list().map(|entry| entry.seq).collect();
        assert_eq!(list.len(), self.changes.count());
        (seen.collect(), list, self.changes.count())
    }

    fn undo(&mut self) -> bool {
        let could = self.changes.can_undo();
        let applied = self.step(Step::Undo).expect("undone");
        assert_eq!((applied.is_changed, applied.seq), (could, None));
        could
    }

    fn redo(&mut self) -> bool {
        let could = self.changes.can_redo();
        let applied = self.step(Step::Redo).expect("done again");
        assert_eq!((applied.is_changed, applied.seq), (could, None));
        could
    }
}

#[test]
fn undo_and_redo_walk_the_states() {
    let text = "{\"a\":[1,2]}\n[3]\n";
    let mut open = lines(text);
    let (root, list) = (open.root(), open.inside(0, &[key("a")]));
    let places = [&root, &list];
    assert!(!open.undo() && !open.redo());
    let nothing = open.step(Step::Discard).expect("nothing to discard");
    assert!(!nothing.is_changed);
    let mut moments = vec![open.moment(&places)];
    let first = open.change(&list, find(text, "1"), replace("10"));
    moments.push(open.moment(&places));
    open.new_record(&root, Some(RecordId::File(0)), insert("4"));
    moments.push(open.moment(&places));
    open.step(Step::Revert(first)).expect("it is pending");
    moments.push(open.moment(&places));
    assert_eq!(open.seen(&list)[0], untouched("1"));
    open.step(Step::Discard).expect("all go");
    moments.push(open.moment(&places));
    assert_eq!(open.changes.count(), 0);
    assert!(open.changes.overlay().over(&root).is_empty());
    let last = open.change(&root, find(text, "[3"), NewChange::Delete);
    assert_eq!(last, 3);
    moments.push(open.moment(&places));
    assert_eq!(moments[1].1, [1]);
    assert_eq!(moments[2].1, [1, 2]);
    assert_eq!(moments[3].1, [2]);
    assert_eq!(moments[5].1, [3]);
    for _ in 0..2 {
        for moment in moments.iter().rev().skip(1) {
            assert!(open.undo());
            assert_eq!(open.moment(&places), *moment);
        }
        assert!(!open.undo());
        for moment in moments.iter().skip(1) {
            assert!(open.redo());
            assert_eq!(open.moment(&places), *moment);
        }
        assert!(!open.redo());
    }
    let refused = open.step(Step::Revert(first));
    assert!(matches!(refused, Err(Refused::NoSuchChange)), "{refused:?}");
}

#[test]
fn the_last_step_is_taken_back_only_when_it_is_the_named_one() {
    let mut open = lines("1\n2\n");
    let root = open.root();
    let refused = |open: &mut Opened, seq: u64| {
        let refused = open.step(Step::UndoOf(seq));
        assert!(matches!(refused, Err(Refused::NoSuchChange)), "{refused:?}");
    };
    refused(&mut open, 0);
    refused(&mut open, 1);
    let first = open.change(&root, 0, replace("10"));
    let second = open.change(&root, 2, replace("20"));
    refused(&mut open, first);
    refused(&mut open, second + 1);
    assert!(open.step(Step::UndoOf(second)).expect("undone").is_changed);
    refused(&mut open, second);
    // One that was done again has its number.
    assert!(open.redo());
    assert!(open.step(Step::UndoOf(second)).expect("undone").is_changed);
    // The last step took the change away, and did not make it.
    open.step(Step::Revert(first)).expect("reverted");
    refused(&mut open, first);
    assert!(open.undo());
    open.step(Step::Discard).expect("discarded");
    refused(&mut open, first);
    assert!(open.undo());
    assert!(open.step(Step::UndoOf(first)).expect("undone").is_changed);
    assert!(!open.undo());
}

#[test]
fn a_new_step_ends_redo() {
    let mut open = lines("1\n2\n");
    let root = open.root();
    open.change(&root, 0, replace("10"));
    open.change(&root, 0, replace("11"));
    open.change(&root, 2, replace("20"));
    assert!(open.undo() && open.undo());
    // One that changes nothing ends nothing.
    let same = open.add(&root, Some(RecordId::File(0)), replace(" 10 "));
    assert!(!same.expect("no fault").is_changed);
    assert!(open.changes.can_redo());
    assert_eq!(open.change(&root, 0, replace("12")), 4);
    assert!(!open.redo());
    assert_eq!(open.seen(&root), [edited("12"), untouched("2")]);
    assert!(open.undo());
    assert_eq!(open.seen(&root), [edited("10"), untouched("2")]);
    // What cannot be done again holds nothing any more.
    let long = format!("\"{}\"", "x".repeat(1_000_000));
    open.change(&root, 0, replace(&long));
    let bytes = open.step(Step::Undo).expect("undone").bytes;
    assert!(bytes > 1_000_000, "redo still needs {bytes}");
    let next = open.add(&root, Some(RecordId::File(2)), replace("21"));
    let bytes = next.expect("it is made").bytes;
    assert!(bytes < 100_000, "{bytes}");
    let bytes = open.step(Step::Undo).expect("undone").bytes;
    assert!(bytes < 100_000, "{bytes}");
}

/// What two of them share counts once.
#[test]
fn shared_memory_counts_once() {
    let name = "n".repeat(1_000_000);
    let mut open = lines(&format!("{{\"{name}\":[1,2]}}\n"));
    let (root, list) = (open.root(), open.inside(0, &[key(&name)]));
    let mut last = 0;
    let mut more = |applied: Result<Applied, Refused>| {
        let bytes = applied.expect("it is made").bytes;
        let more = bytes - last;
        last = bytes;
        more
    };
    // The way to a container is as long as its names, and the next change has it, too.
    let one = Some(RecordId::File(name.len() as u64 + 5));
    let first = more(open.add(&list, one, replace("3")));
    assert!((1_000_000..1_100_000).contains(&first), "{first}");
    let second = more(open.add(&list, one, replace("4")));
    assert!(second < 10_000, "{second}");
    let long = format!("\"{}\"", "x".repeat(1_000_000));
    let new = open.add(&root, None, insert(&long)).expect("it is made");
    let id = new.id;
    let first = more(Ok(new));
    assert!((1_000_000..1_100_000).contains(&first), "{first}");
    let copy = more(open.add(&root, id, NewChange::Duplicate));
    assert!(copy < 10_000, "{copy}");
}

#[test]
fn reverting_an_insert_takes_its_edits() {
    let mut open = lines("1\n[2]\n");
    let root = open.root();
    let first = Some(RecordId::File(0));
    let new = open.new_record(&root, first, insert("{\"a\":0}"));
    open.add(&root, Some(new), set(&[key("a")], "5"))
        .expect("edited");
    open.change(&root, 2, set(&[item(0)], "20"));
    open.add(&root, Some(new), rename(&[key("a")], "b"))
        .expect("edited");
    let copy = open.new_record(&root, Some(new), NewChange::Duplicate);
    let all = open.moment(&[&root]);
    let done = open.step(Step::Revert(1)).expect("it is pending");
    assert!(done.is_changed);
    let left: Vec<u64> = open.changes.list().map(|entry| entry.seq).collect();
    assert_eq!(left, [3, 5]);
    assert_eq!(open.seen(&root), [untouched("1"), edited("[20]")]);
    // The copy is a record of its own.
    let one = (copy.to_string(), "{\"b\":5}".to_owned());
    assert_eq!(open.new_ones(&root), [one]);
    assert!(open.undo());
    assert_eq!(open.moment(&[&root]), all);
    // An edit of it goes alone.
    open.step(Step::Revert(2)).expect("it is pending");
    assert_eq!(open.new_ones(&root)[0].1, "{\"b\":0}");
    // Its delete goes, and it is there again.
    let gone = open
        .add(&root, Some(new), NewChange::Delete)
        .expect("deleted");
    assert_eq!(open.new_ones(&root).len(), 1);
    open.step(Step::Revert(gone.seq.expect("a number")))
        .expect("pending");
    assert_eq!(
        open.new_ones(&root)[0],
        (new.to_string(), "{\"b\":0}".to_owned())
    );
}

#[test]
fn a_change_without_its_target_rests() {
    let text = "{\"a\":1,\"l\":[1,2]}\n";
    let mut open = lines(text);
    let (root, list) = (open.root(), open.inside(0, &[key("l")]));
    let object = open.change(&root, 0, set(&[key("a")], "{\"b\":0}"));
    open.change(&root, 0, set(&[key("a"), key("b")], "7"));
    open.change(&list, find(text, "2]"), NewChange::Delete);
    let new = open.new_record(&list, None, insert("0"));
    open.step(Step::Revert(object)).expect("it is pending");
    assert_eq!(open.seen(&root), [edited("{\"a\":1,\"l\":[0,1]}")]);
    assert_eq!(open.changes.count(), 3);
    assert!(open.undo());
    let all = "{\"a\":{\"b\":7},\"l\":[0,1]}";
    assert_eq!(open.seen(&root), [edited(all)]);

    // What was put into a value that is replaced comes back with it.
    let empty = open.change(&root, 0, set(&[key("l")], "[]"));
    let again = open.change(&root, 0, set(&[key("a"), key("b")], "8"));
    assert_eq!(open.new_ones(&list), []);
    open.step(Step::Revert(empty)).expect("it is pending");
    assert_eq!(open.new_ones(&list), [(new.to_string(), "0".to_owned())]);
    assert_eq!(open.seen(&list), [untouched("1"), deleted("2")]);
    let all = "{\"a\":{\"b\":8},\"l\":[0,1]}";
    assert_eq!(open.seen(&root), [edited(all)]);
    open.step(Step::Revert(again)).expect("it is pending");
    open.step(Step::Revert(2)).expect("it is pending");
    assert_eq!(open.seen(&root), [edited("{\"a\":{\"b\":0},\"l\":[0,1]}")]);

    // A name that is there again: the rename rests, on the screen, too.
    let mut open = document("{\"a\":1,\"b\":2}");
    let root = open.root();
    let gone = open.change(&root, 7, NewChange::Delete);
    open.change(&root, 1, rename(&[], "b"));
    let name = |open: &Opened| {
        let overlay = open.changes.overlay();
        now(&overlay, &root, &records(&root)[0]).and_then(|now| now.key)
    };
    assert_eq!(name(&open).as_deref(), Some("b"));
    open.step(Step::Revert(gone)).expect("it is pending");
    assert_eq!(name(&open), None);
    assert!(open.undo());
    assert_eq!(name(&open).as_deref(), Some("b"));
}

/// Makes changes in a line, takes one of them back, and gives the line.
fn reverted(text: &str, changes: &[(&[PathStep], NewChange)], seq: u64) -> (Seen, usize) {
    let mut open = lines(&format!("{text}\n"));
    let root = open.root();
    for (at, change) in changes {
        // Those with a way are made in the list to which it leads.
        if let [first @ .., PathStep::Position(place)] = at {
            let list = open.inside(0, first);
            let record = records(&list)[*place as usize].start;
            open.change(&list, record, change.clone());
        } else {
            open.change(&root, 0, change.clone());
        }
    }
    let before = open.moment(&[&root]);
    open.step(Step::Revert(seq)).expect("it is pending");
    let after = (open.seen(&root).remove(0), open.changes.count());
    assert!(open.undo());
    assert_eq!(open.moment(&[&root]), before);
    after
}

/// A change belongs to the value that it has changed, and not to the way that led there.
#[test]
fn a_change_stays_with_its_value() {
    let (a, b) = ([key("a")], [key("b")]);
    let here: &[PathStep] = &[];
    // The way leads to another item when the first one is back.
    let changes = [
        (&[item(0)][..], NewChange::Delete),
        (here, set(&[item(0)], "9")),
    ];
    assert_eq!(reverted("[1,2]", &changes, 1).0, edited("[1,9]"));
    // Under its old name.
    let changes = [(here, rename(&a, "b")), (here, set(&b, "5"))];
    assert_eq!(reverted("{\"a\":1}", &changes, 1).0, edited("{\"a\":5}"));
    let changes = [
        (here, rename(&b, "c")),
        (here, rename(&a, "b")),
        (here, set(&b, "9")),
    ];
    // The second rename rests, because the name is taken again.
    let after = edited("{\"a\":9,\"b\":2}");
    assert_eq!(reverted("{\"a\":1,\"b\":2}", &changes, 1), (after, 2));
    let changes = [(here, rename(&a, "b")), (here, rename(&b, "c"))];
    assert_eq!(reverted("{\"a\":1}", &changes, 1).0, edited("{\"c\":1}"));
    // One value after the other in the same place.
    let changes = [(here, set(&a, "4")), (here, set(&a, "5"))];
    assert_eq!(reverted("{\"a\":1}", &changes, 1).0, edited("{\"a\":5}"));
}

/// Bytes that are not UTF-8 break the line, and a value beside them stays what it is.
#[test]
fn a_change_stays_in_a_line_that_breaks_again() {
    let bytes = b"{\"l\":[\"\xff\"],\"b\":1}\n".to_vec();
    let file = Arc::new(Lines::new(Arc::new(bytes), 0, None));
    let mut open = opened(file, Containers::new(), FileKind::Jsonl);
    let (root, list) = (open.root(), open.inside(0, &[key("l")]));
    let refused = open.add(&root, Some(RecordId::File(0)), set(&[key("b")], "2"));
    assert!(matches!(refused, Err(Refused::IsBroken)), "{refused:?}");
    let mended = open.change(&list, 6, replace("0"));
    open.change(&root, 0, set(&[key("b")], "2"));
    assert_eq!(open.seen(&root), [edited("{\"l\":[0],\"b\":2}")]);
    open.step(Step::Revert(mended)).expect("it is pending");
    let line = now(&open.changes.overlay(), &root, &records(&root)[0]);
    let text = line.expect("it is edited").text;
    let text = text.read_span(Span::new(0, text.size())).expect("a text");
    assert_eq!(text, b"{\"l\":[\"\xff\"],\"b\":2}");
}

/// Values that are not in the file belong to the text that brought them.
#[test]
fn a_change_stays_with_the_text_that_brought_its_value() {
    let (a, b, c) = ([key("a")], [key("b")], [key("c")]);
    let inner = [key("a"), key("b")];
    let here: &[PathStep] = &[];
    // Another value at the same way: the change rests.
    let changes = [
        (here, set(&[item(0)], "[1,2]")),
        (here, set(&[item(0), item(0)], "null")),
    ];
    assert_eq!(
        reverted("[[\"\"]]", &changes, 1),
        (untouched("[[\"\"]]"), 1)
    );
    let changes = [
        (here, set(&a, "{\"b\":[3]}")),
        (here, set(&a, "{\"b\":5}")),
        (here, set(&inner, "2")),
    ];
    let after = edited("{\"a\":{\"b\":[3]}}");
    assert_eq!(reverted("{\"a\":\"\"}", &changes, 2), (after, 2));
    let changes = [
        (here, replace("{\"b\":[3]}")),
        (here, replace("{\"b\":1}")),
        (here, set(&b, "null")),
    ];
    assert_eq!(reverted("0", &changes, 2), (edited("{\"b\":[3]}"), 2));
    // The same value under another name, and behind others that have come or gone.
    let changes = [
        (here, replace("{\"a\":1}")),
        (here, rename(&a, "c")),
        (here, set(&c, "{}")),
    ];
    assert_eq!(reverted("{  }", &changes, 2), (edited("{\"a\":{}}"), 2));
    let changes = [
        (here, set(&a, "[1,[2],3]")),
        (here, set(&[key("a"), item(1)], "\"a long one\"")),
        (here, set(&[key("a"), item(2)], "4")),
        (here, set(&[key("a"), item(1)], "[5,6]")),
        (here, set(&[key("a"), item(1), item(1)], "7")),
    ];
    let of = |seq| reverted("{\"a\":0}", &changes, seq).0.1;
    assert_eq!(of(2), "{\"a\":[1,[5,7],4]}");
    assert_eq!(of(3), "{\"a\":[1,[5,7],3]}");
    assert_eq!(of(4), "{\"a\":[1,\"a long one\",4]}");
    assert_eq!(of(5), "{\"a\":[1,[5,6],4]}");

    // The first text is back, and it is not that of the change that is gone, although it
    // reads the same. What is made in it now belongs to it.
    for is_new in [false, true] {
        let mut open = lines("0\n");
        let root = open.root();
        let record = if is_new {
            open.new_record(&root, None, insert("0"))
        } else {
            RecordId::File(0)
        };
        let make = |open: &mut Opened, change| {
            let made = open.add(&root, Some(record), change).expect("it is made");
            made.seq.expect("it has a number")
        };
        make(&mut open, replace("[[5],8]"));
        let second = make(&mut open, set(&[item(0)], "1"));
        let third = make(&mut open, set(&[item(0)], "[5]"));
        let fourth = make(&mut open, set(&[item(1)], "9"));
        open.step(Step::Revert(second)).expect("it is pending");
        open.step(Step::Revert(third)).expect("it is pending");
        make(&mut open, set(&[item(0), item(0)], "6"));
        open.step(Step::Revert(fourth)).expect("it is pending");
        let after = if is_new {
            open.new_ones(&root).remove(0).1
        } else {
            open.seen(&root).remove(0).1
        };
        assert_eq!(after, "[[6],8]");
    }
    // A text that is as in the file by now is still the one that a later change is in.
    let changes = [
        (here, set(&a, "5")),
        (here, set(&a, "{\"b\":1}")),
        (here, set(&inner, "2")),
    ];
    let after = edited("{\"a\":{\"b\":2}}");
    assert_eq!(reverted("{\"a\":{\"b\":1}}", &changes, 1), (after, 2));

    // In a new record, from both sides.
    let mut open = lines("[4]\n");
    let (root, list) = (open.root(), open.inside(0, &[]));
    let new = open.new_record(&list, None, insert("{\"x\":0,\"b\":5}"));
    let renamed = open.add(&list, Some(new), rename(&b, "c")).expect("made");
    open.change(&root, 0, set(&[item(0), key("c")], "[1]"));
    open.add(&list, Some(new), set(&[key("c"), item(0)], "2"))
        .expect("made");
    assert_eq!(open.seen(&root), [edited("[{\"x\":0,\"c\":[2]},4]")]);
    open.step(Step::Revert(renamed.seq.expect("a number")))
        .expect("pending");
    assert_eq!(open.seen(&root), [edited("[{\"x\":0,\"b\":[2]},4]")]);
    open.step(Step::Revert(1)).expect("pending");
    // The change of the line rests now, and wakes with the record.
    assert_eq!(open.seen(&root), [untouched("[4]")]);
    assert_eq!(open.changes.count(), 1);
    assert!(open.undo());
    assert_eq!(open.seen(&root), [edited("[{\"x\":0,\"b\":[2]},4]")]);
}

/// The bytes that this process holds, as Linux counts them.
#[cfg(target_os = "linux")]
fn resident() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").expect("Linux has it");
    let line = status.lines().find_map(|line| line.strip_prefix("VmRSS:"));
    let number = line.and_then(|line| line.split_whitespace().next());
    let kib: u64 = number.and_then(|kib| kib.parse().ok()).expect("a number");
    kib * 1024
}

/// A file of lines that are all alike. It knows where each lies, so that a test of very many
/// steps takes the time of the steps, and not that of looking for lines.
struct EvenLines {
    bytes: Arc<Vec<u8>>,
    line: u64,
}

/// The lines that start in one chunk.
const LINES_IN_CHUNK: u64 = 60_000;

fn even_lines(line: &str, count: usize) -> Opened {
    let file = EvenLines {
        bytes: Arc::new(line.repeat(count).into_bytes()),
        line: line.len() as u64,
    };
    opened(Arc::new(file), Containers::new(), FileKind::Jsonl)
}

impl EvenLines {
    fn count(&self) -> u64 {
        self.bytes.len() as u64 / self.line
    }

    fn record(&self, index: u64) -> Record {
        let start = index * self.line;
        Record {
            start,
            number: RecordNumber::Exact(index + 1),
            key: None,
            text_start: start,
            text_end: Some(start + self.line - 1),
        }
    }

    fn lines_of(&self, chunk: &Chunk) -> std::ops::Range<u64> {
        chunk.span.start / self.line..chunk.span.end / self.line
    }
}

impl Container for EvenLines {
    fn kind(&self) -> ContainerKind {
        ContainerKind::List
    }

    fn bytes(&self) -> Arc<dyn ReadAt> {
        Arc::clone(&self.bytes) as Arc<dyn ReadAt>
    }

    fn extent(&self) -> Extent {
        Extent {
            span: Span::new(0, self.bytes.len() as u64),
            end_known: true,
        }
    }

    fn progress(&self) -> Progress {
        Progress {
            bytes: self.bytes.len() as u64,
            records: self.count(),
            done: true,
            reach: self.bytes.len() as u64,
        }
    }

    fn syntax_error(&self) -> Option<SyntaxError> {
        None
    }

    fn focus(&self, _offset: u64) {}

    fn index(&self, _cancel: &Cancel) -> Result<(), Error> {
        Ok(())
    }

    fn records(&self, query: &Query, _cancel: &Cancel) -> Result<Found, Error> {
        assert!(query.inclusive, "no test asks for more");
        let last = self.count() - 1;
        let index = match query.from {
            At::Record(offset) if offset % self.line == 0 => offset / self.line,
            At::Offset(offset) => offset.div_ceil(self.line).min(last),
            other => panic!("no test asks for {other:?}"),
        };
        let count = query.count as u64;
        let found = match query.direction {
            Direction::Forward => index..(index + count).min(last + 1),
            Direction::Backward => (index + 1).saturating_sub(count)..index + 1,
        };
        Ok(Found {
            records: found.map(|index| self.record(index)).collect(),
            end: End::More,
        })
    }

    fn chunks(&self) -> Chunks {
        Chunks {
            known: self.count().div_ceil(LINES_IN_CHUNK),
            complete: true,
        }
    }

    fn chunk(&self, index: u64) -> Option<Chunk> {
        let first = index * LINES_IN_CHUNK;
        (first < self.count()).then(|| Chunk {
            index,
            span: Span::new(
                first * self.line,
                (first + LINES_IN_CHUNK).min(self.count()) * self.line,
            ),
            first: Some(first + 1),
        })
    }

    fn chunk_at(&self, offset: u64) -> Option<u64> {
        Some(offset / self.line / LINES_IN_CHUNK)
    }

    fn walk(
        &self,
        chunk: &Chunk,
        _how: Walk<'_>,
        each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    ) -> Result<u32, Error> {
        let mut position = 0;
        for index in self.lines_of(chunk) {
            each(Walked {
                record: self.record(index),
                position,
                key: None,
                text: None,
            })?;
            position += 1;
        }
        Ok(position)
    }

    fn pick(
        &self,
        chunk: &Chunk,
        positions: &[u32],
        _cancel: &Cancel,
    ) -> Result<Vec<Record>, Error> {
        let first = self.lines_of(chunk).start;
        let records = positions
            .iter()
            .map(|at| self.record(first + u64::from(*at)));
        Ok(records.collect())
    }
}

/// A line of such a file.
const LINE: &str = "{\"id\":1,\"name\":\"somebody\"}\n";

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
    false
}

#[cfg(target_os = "linux")]
#[test]
fn a_step_costs_what_it_changes() {
    if !alone("a_step_costs_what_it_changes") {
        return;
    }
    let mut open = even_lines(LINE, PENDING_CHANGES_MAX);
    let root = open.root();
    open.change(&root, 0, set(&[key("id")], "2"));
    let before = resident();
    let mut said = 0;
    for line in 1..PENDING_CHANGES_MAX {
        let change = set(&[key("name")], "\"another one\"");
        let record = Some(RecordId::File((line * LINE.len()) as u64));
        said = open.add(&root, record, change).expect("it is made").bytes;
    }
    let held = resident() - before;
    let ratio = said as f64 / held as f64;
    assert!(
        (1.0 / 1.5..1.5).contains(&ratio),
        "{said} said, {held} held"
    );
    // Undo and redo hold nothing that was not there.
    let before = resident();
    for _ in 0..500 {
        assert!(open.undo());
    }
    for _ in 0..500 {
        assert!(open.redo());
    }
    let after = open.step(Step::Undo).expect("undone").bytes;
    assert!(after.abs_diff(said) < 100_000, "{after} after {said}");
    let more = resident().saturating_sub(before);
    assert!(more < 1 << 20, "{more} bytes for undo and redo");
    // Texts count with their size. For them there has to be room in the list, and a step
    // that ends redo.
    for _ in 0..100 {
        assert!(open.undo());
    }
    let after = open.add(&root, Some(RecordId::File(0)), replace("0"));
    let after = after.expect("it is made").bytes;
    let long = format!("\"{}\"", "x".repeat(1_000_000));
    let before = (resident(), after);
    for line in 0..40 {
        let record = Some(RecordId::File((line * LINE.len()) as u64));
        said = open.add(&root, record, replace(&long)).expect("made").bytes;
    }
    let held = resident() - before.0;
    let ratio = (said - before.1) as f64 / held as f64;
    assert!(
        (1.0 / 1.5..1.5).contains(&ratio),
        "{said} said, {held} held"
    );
    println!(
        "a change of a short value holds {} bytes",
        after / PENDING_CHANGES_MAX as u64
    );
}

#[test]
fn the_list_has_a_limit() {
    let mut open = even_lines(LINE, PENDING_CHANGES_MAX + 1);
    let root = open.root();
    let record = |line: usize| Some(RecordId::File((line * LINE.len()) as u64));
    for line in 0..PENDING_CHANGES_MAX {
        open.add(&root, record(line), NewChange::Delete)
            .expect("there is room");
    }
    let one_more = |open: &mut Opened| open.add(&root, record(PENDING_CHANGES_MAX), replace("1"));
    let refused = one_more(&mut open);
    assert!(matches!(refused, Err(Refused::NoRoom)), "{refused:?}");
    // A bulk change is one of them.
    let last = root.container.chunk(1).expect("there are two");
    let step = Step::Bulk {
        at: root.clone(),
        set: Frozen::from_positions(vec![(last, 40_001, vec![40_000])], Vec::new()),
        action: Action::Delete,
        label: "".into(),
    };
    let refused = open.step(step.clone());
    assert!(matches!(refused, Err(Refused::NoRoom)), "{refused:?}");
    assert_eq!(open.changes.count(), PENDING_CHANGES_MAX);
    assert_eq!(
        open.changes.overlay().over(&root).deleted(),
        PENDING_CHANGES_MAX as u64
    );
    assert!(open.undo());
    open.step(step).expect("there is room again");
    assert!(open.undo());
    one_more(&mut open).expect("there is room again");
    // All of them are one step.
    open.step(Step::Discard).expect("all go");
    assert_eq!(open.changes.overlay().over(&root).deleted(), 0);
    assert!(open.undo());
    assert_eq!(open.changes.count(), PENDING_CHANGES_MAX);
}

/// The records of a container that a `Differs` names.
fn named(at: &Place, differs: &dyn bigjson_core::overlay::Differs) -> Vec<u64> {
    let mut all = Vec::new();
    for chunk in chunks(at) {
        let bits = differs.in_chunk(&chunk, &Cancel::new()).expect("bits");
        let first = chunk.first.expect("the index is complete");
        for (word, bits) in bits.iter().flat_map(|bits| bits.iter().enumerate()) {
            let set = (0..64).filter(|bit| bits >> bit & 1 == 1);
            all.extend(set.map(|bit| first + (64 * word) as u64 + bit));
        }
    }
    all
}

#[test]
fn what_differs_is_what_was_changed() {
    // Two chunks, and all of their records touched.
    const LINES: usize = PENDING_CHANGES_MAX - 100;
    let line = LINE;
    let mut open = even_lines(LINE, LINES);
    let root = open.root();
    assert_eq!(chunks(&root).len(), 2);
    let start = |number: u64| (number - 1) * line.len() as u64;
    for number in 1..=LINES as u64 {
        open.change(&root, start(number), set(&[key("id")], "2"));
    }
    let numbers = |after: &Arc<Overlay>, before: &Arc<Overlay>| {
        let numbers = named(&root, &*after.differs_from(before, &root));
        let ids = after.touched_since(before, &root, LINES, &Cancel::new());
        let ids = ids.expect("the file can be read").expect("they are few");
        let of_id = |id: &RecordId| 1 + id.file_offset().expect("of the file") / line.len() as u64;
        assert_eq!(ids.iter().map(of_id).collect::<Vec<_>>(), numbers);
        numbers
    };
    let first = open.changes.overlay();
    let last = LINES as u64;
    let edit = open.change(&root, start(last), set(&[key("id")], "3"));
    let second = open.changes.overlay();
    assert_eq!(numbers(&second, &first), [last]);
    assert!(open.undo());
    let third = open.changes.overlay();
    assert_eq!(numbers(&third, &second), [last]);
    // The same as before both, and still named: more is allowed, fewer is not.
    assert_eq!(numbers(&third, &first), [last]);
    assert!(numbers(&third, &third).is_empty());
    assert!(open.redo());
    let some: Vec<u64> = (0..50).map(|n| 1 + n * 1_700).collect();
    for number in &some {
        open.change(&root, start(*number), set(&[key("id")], "4"));
    }
    let fourth = open.changes.overlay();
    assert_eq!(numbers(&fourth, &second)[..50], some[..]);
    let more = fourth.touched_since(&second, &root, 49, &Cancel::new());
    assert_eq!(more.expect("the file can be read"), None);
    open.step(Step::Revert(edit)).expect("it is pending");
    let fifth = open.changes.overlay();
    assert_eq!(numbers(&fifth, &fourth), [last]);
    assert_eq!(numbers(&fourth, &fifth), [last]);
    open.step(Step::Discard).expect("all go");
    let sixth = open.changes.overlay();
    assert_eq!(numbers(&sixth, &fifth).len(), LINES);
    // One that was prepared and never applied is on no way.
    let step = Step::Add {
        at: root.clone(),
        record: Some(RecordId::File(0)),
        change: NewChange::Delete,
    };
    drop(open.changes.prepare(step, &Cancel::new()).expect("ready"));
    assert!(numbers(&open.changes.overlay(), &sixth).is_empty());

    // New records, and lists that come and go.
    let text = "[[1,2],[3]]\n[[4]]\n";
    let mut open = lines(text);
    let (root, outer) = (open.root(), open.inside(0, &[]));
    let inner = open.inside(0, &[item(0)]);
    let before = open.changes.overlay();
    let new = open.new_record(&inner, None, insert("0"));
    let after = open.changes.overlay();
    let since = |at: &Place| {
        let ids = after.touched_since(&before, at, 10, &Cancel::new());
        ids.expect("the file can be read")
    };
    assert_eq!(since(&root), Some(vec![RecordId::File(0)]));
    assert_eq!(since(&outer), Some(vec![RecordId::File(1)]));
    assert_eq!(since(&inner), Some(vec![new]));
    let none = after.touched_since(&before, &inner, 0, &Cancel::new());
    assert_eq!(none.expect("the file can be read"), None);
    assert_eq!(named(&outer, &*after.differs_from(&before, &outer)), [1]);
    // Those of the file and new ones count together.
    let one = open.new_record(&root, None, insert("5"));
    let both = open.changes.overlay();
    let of = |most| both.touched_since(&before, &root, most, &Cancel::new());
    assert_eq!(of(1).expect("the file can be read"), None);
    let all = Some(vec![RecordId::File(0), one]);
    assert_eq!(of(2).expect("the file can be read"), all);
    assert!(named(&inner, &*after.differs_from(&before, &inner)).is_empty());
    open.change(&outer, 1, NewChange::Delete);
    let last = open.changes.overlay();
    assert_eq!(named(&inner, &*last.differs_from(&after, &inner)), [1, 2]);
    let ids = last.touched_since(&after, &inner, 10, &Cancel::new());
    assert_eq!(ids.expect("the file can be read"), None);
}

#[test]
fn prepare_changes_nothing() {
    let mut open = lines("{\"a\":1}\n2\n");
    let root = open.root();
    open.change(&root, 0, set(&[key("a")], "5"));
    open.change(&root, 0, set(&[key("a")], "6"));
    assert!(open.undo());
    let before = open.moment(&[&root]);
    let flags = |open: &Opened| (open.changes.can_undo(), open.changes.can_redo());
    let steps = || {
        let add = |record: u64, change| Step::Add {
            at: root.clone(),
            record: Some(RecordId::File(record)),
            change,
        };
        [
            add(0, replace("3")),
            add(8, NewChange::Delete),
            add(8, insert("3")),
            Step::Undo,
            Step::Redo,
            Step::Revert(1),
            Step::Discard,
        ]
    };
    let mut ready = Vec::new();
    for step in steps() {
        let prepared = open.changes.prepare(step, &Cancel::new()).expect("ready");
        assert!(prepared.bytes() > 0);
        ready.push(prepared);
        assert_eq!(open.moment(&[&root]), before);
        assert_eq!(flags(&open), (true, true));
        let cancel = Cancel::new();
        cancel.cancel();
        for step in steps() {
            let stopped = open.changes.prepare(step, &cancel);
            let Err(Refused::File(Error::Cancelled)) = stopped.map(|_| ()) else {
                panic!("it was not stopped");
            };
        }
    }
    // The first is taken in. The others were made on a moment that is gone.
    let mut ready = ready.into_iter();
    let first = open.changes.apply(ready.next().expect("there are some"));
    assert_eq!((first.is_changed, first.seq), (true, Some(3)));
    let after = open.moment(&[&root]);
    for old in ready {
        let nothing = open.changes.apply(old);
        assert!(!nothing.is_changed);
        assert_eq!((nothing.seq, nothing.id), (None, None));
        assert_eq!(open.moment(&[&root]), after);
    }
}

#[test]
fn the_list_says_what_was_done() {
    let text = "{\"a\":[1,2]}\n[3]\n4\n";
    let mut open = lines(text);
    let (root, list) = (open.root(), open.inside(0, &[key("a")]));
    let (three, four) = (find(text, "[3"), find(text, "4"));
    let longest = "ü".repeat(CHANGE_TEXT_MAX_CHARS - 2);
    let texts = [format!("\"{longest}\""), format!("\"{longest}ü\"")];
    open.change(&root, 0, set(&[key("a"), item(0)], &texts[0]));
    open.change(&root, 0, set(&[key("a"), item(0)], &texts[1]));
    open.change(&root, 0, rename(&[key("a")], "b"));
    open.change(&list, find(text, "2]"), replace("20"));
    let new = open.new_record(&root, Some(RecordId::File(three)), insert("{ }"));
    open.add(&root, Some(new), replace("5")).expect("edited");
    let copy = open.new_record(&root, None, insert("6"));
    open.new_record(&root, Some(RecordId::File(four)), NewChange::Duplicate);
    open.change(&root, four, NewChange::Delete);
    let entries: Vec<Entry<'_>> = open.changes.list().collect();
    let numbers: Vec<u64> = entries.iter().map(|entry| entry.seq).collect();
    assert_eq!(numbers, (1..=9).collect::<Vec<u64>>());
    let cut = format!("\"{longest}ü…");
    let path = [key("a"), item(0)];
    let said: Vec<String> = entries
        .iter()
        .map(|entry| format!("{:?}", entry.what))
        .collect();
    let what = [
        What::Set {
            path: &path,
            before: "1",
            after: &texts[0],
        },
        What::Set {
            path: &path,
            before: &texts[0],
            after: &cut,
        },
        What::Rename {
            path: &[key("a")],
            before: "a",
            after: "b",
        },
        What::Replace {
            before: "2",
            after: "20",
        },
        What::Insert {
            after: "{}",
            is_copy: false,
        },
        What::Replace {
            before: "{}",
            after: "5",
        },
        What::Insert {
            after: "6",
            is_copy: false,
        },
        What::Insert {
            after: "4",
            is_copy: true,
        },
        What::Delete,
    ];
    assert_eq!(said, what.map(|what| format!("{what:?}")));
    let of = |index: usize| {
        let entry = &entries[index];
        (entry.record, entry.number, entry.container)
    };
    assert_eq!(of(0), (Some(RecordId::File(0)), Some(1), &root.path));
    let second = find(text, "2]");
    assert_eq!(of(3), (Some(RecordId::File(second)), Some(2), &list.path));
    assert_eq!(of(4), (Some(new), Some(2), &root.path));
    assert_eq!(of(5), (Some(new), Some(2), &root.path));
    assert_eq!(of(6), (Some(copy), None, &root.path));
    assert_eq!(of(8).1, Some(3));
}

/// A file that other programs write to.
struct Living {
    bytes: Mutex<Vec<u8>>,
    size: u64,
    reads: AtomicU64,
    is_gone: AtomicBool,
    /// After so many reads the system reports an error.
    reads_left: AtomicU64,
}

impl Living {
    fn new(text: &str) -> Arc<Self> {
        Arc::new(Self {
            bytes: Mutex::new(text.as_bytes().to_vec()),
            size: text.len() as u64,
            reads: AtomicU64::new(0),
            is_gone: AtomicBool::new(false),
            reads_left: AtomicU64::new(u64::MAX),
        })
    }

    fn write(&self, at: u64, text: &str) {
        let at = usize::try_from(at).expect("a small file");
        let mut bytes = self.bytes.lock().expect("no thread has failed");
        bytes[at..at + text.len()].copy_from_slice(text.as_bytes());
    }
}

impl ReadAt for Living {
    fn size(&self) -> u64 {
        self.size
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        if self.is_gone.load(Ordering::Relaxed) {
            return Err(Error::Changed);
        }
        let one_less = |left: u64| left.checked_sub(1);
        let left = &self.reads_left;
        if left
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, one_less)
            .is_err()
        {
            return Err(Error::Read(std::io::Error::other("the disk is broken")));
        }
        self.bytes
            .lock()
            .expect("no thread has failed")
            .read_at(offset, buffer)
    }
}

#[test]
fn growth_keeps_what_it_does_not_touch() {
    let identity = Identity {
        size: 0,
        modified: std::time::SystemTime::UNIX_EPOCH,
        head: [0; 32],
        tail: [0; 32],
    };
    let old = "{\"a\":1}\n[2]\n[3]";
    let grown = |more: &str| {
        let bytes = Arc::new(format!("{old}{more}").into_bytes());
        (bytes, identity.clone())
    };
    let open_lines = |text: &str| {
        let lines = Arc::new(Lines::new(Arc::new(text.as_bytes().to_vec()), 0, None));
        let file: Arc<dyn Container> = Arc::clone(&lines) as Arc<dyn Container>;
        (lines, opened(file, Containers::new(), FileKind::Jsonl))
    };
    let (second, last) = (find(old, "[2"), find(old, "[3"));
    // What needs the last line as it is.
    let changes = [
        (last, set(&[item(0)], "30")),
        (last, replace("4")),
        (last, NewChange::Delete),
        (last, insert("4")),
        (last, NewChange::Duplicate),
    ];
    for (record, change) in changes {
        let (_, mut open) = open_lines(old);
        let root = open.root();
        assert!(!open.changes.overlay().needs_last_record());
        open.change(&root, second, set(&[item(0)], "20"));
        open.new_record(&root, Some(RecordId::File(second)), insert("5"));
        open.new_record(&root, None, insert("5"));
        assert!(!open.changes.overlay().needs_last_record());
        open.add(&root, Some(RecordId::File(record)), change.clone())
            .expect("it is made");
        assert!(open.changes.overlay().needs_last_record(), "{record}");
        assert!(open.undo());
        assert!(!open.changes.overlay().needs_last_record());
        // Behind a line end nothing is needed.
        let (_, mut open) = open_lines(&format!("{old}\n"));
        let root = open.root();
        open.add(&root, Some(RecordId::File(record)), change)
            .expect("it is made");
        assert!(!open.changes.overlay().needs_last_record());
    }
    // In a list inside of it, too.
    let (_, mut open) = open_lines(old);
    let inside = open.inside(last, &[]);
    open.new_record(&inside, None, insert("1"));
    assert!(open.changes.overlay().needs_last_record());

    // The file goes on, and the last line with it.
    let (file, mut open) = open_lines(old);
    let root = open.root();
    open.change(&root, 0, set(&[key("a")], "10"));
    let known = chunks(&root);
    open.change(&root, last, replace("[30]"));
    assert!(open.undo());
    let before = open.changes.overlay();
    let (bytes, identity) = grown("\n[4]\n[5]\n");
    file.grow(bytes, identity);
    open.file.index(&Cancel::new()).expect("an index");
    let all = ["[2]", "[3]", "[4]", "[5]"].map(untouched);
    assert_eq!(open.seen(&root)[1..], all);
    assert_eq!(open.seen(&root)[0], edited("{\"a\":10}"));
    let marks = before.over(&root).marks(&known[0], &Cancel::new());
    let marks = marks.expect("an old chunk").expect("one is touched");
    assert_eq!(marks.touched, [1]);
    // That step was made on another line.
    assert_eq!(code(open.step(Step::Redo)), ErrorCode::Changed);
    // And one that brings back many at once.
    let (file, mut other) = open_lines(old);
    let other_root = other.root();
    other.change(&other_root, 0, set(&[key("a")], "10"));
    other.change(&other_root, last, replace("[30]"));
    other.step(Step::Discard).expect("all go");
    let (bytes, identity) = grown(",4]");
    file.grow(bytes, identity);
    assert_eq!(code(other.step(Step::Undo)), ErrorCode::Changed);
    assert!(!other.changes.overlay().needs_last_record());

    assert_eq!(code(open.step(Step::Redo)), ErrorCode::Changed);
    open.change(&root, last, set(&[item(0)], "300"));
    assert!(!open.changes.overlay().needs_last_record());
    assert_eq!(open.seen(&root)[2], edited("[300]"));
}

#[test]
fn a_file_that_changes_is_noticed() {
    let text = LINE.repeat(100);
    let file = Living::new(&text);
    let lines = Lines::new(Arc::clone(&file) as Arc<dyn ReadAt>, 0, None);
    let mut open = opened(Arc::new(lines), Containers::new(), FileKind::Jsonl);
    let root = open.root();
    let at = 50 * LINE.len() as u64;
    let first = open.change(&root, at, set(&[key("id")], "2"));
    open.change(&root, at, set(&[key("name")], "null"));
    let before = open.moment(&[&root]);
    // Undo, redo and discard need nothing of the file.
    let reads = file.reads.load(Ordering::Relaxed);
    assert!(open.undo() && open.redo());
    open.step(Step::Discard).expect("all go");
    assert!(open.undo());
    assert_eq!(file.reads.load(Ordering::Relaxed), reads);
    // Bytes beside the change are others, and neither its place nor the size tells it.
    file.write(at + 6, "9");
    assert_eq!(code(open.step(Step::Revert(first))), ErrorCode::Changed);
    let whole = open.add(&root, Some(RecordId::File(at)), replace("0"));
    assert_eq!(code(whole), ErrorCode::Changed);
    file.write(at + 6, "1");
    assert_eq!(open.moment(&[&root]), before);
    // It is cut while a step is made.
    file.is_gone.store(true, Ordering::Relaxed);
    let refused = open.add(&root, Some(RecordId::File(0)), replace("0"));
    assert_eq!(code(refused), ErrorCode::Changed);
    assert_eq!(code(open.step(Step::Revert(first))), ErrorCode::Changed);
    file.is_gone.store(false, Ordering::Relaxed);
    assert_eq!(open.moment(&[&root]), before);
    open.step(Step::Revert(first))
        .expect("the file is as it was");
}

/// Wherever the reading ends in a revert, nothing has changed.
#[test]
fn a_revert_that_cannot_read_changes_nothing() {
    let file = Living::new(&LINE.repeat(3));
    let lines = Lines::new(Arc::clone(&file) as Arc<dyn ReadAt>, 0, None);
    let mut open = opened(Arc::new(lines), Containers::new(), FileKind::Jsonl);
    let root = open.root();
    open.change(&root, 0, set(&[key("id")], "2"));
    open.change(&root, 0, set(&[key("name")], "[1]"));
    open.change(&root, 0, rename(&[key("id")], "number"));
    open.change(&root, 0, set(&[key("name"), item(0)], "3"));
    let before = open.moment(&[&root]);
    let mut reads = 0;
    loop {
        file.reads_left.store(reads, Ordering::Relaxed);
        let reverted = open.step(Step::Revert(1));
        file.reads_left.store(u64::MAX, Ordering::Relaxed);
        if reverted.is_ok() {
            break;
        }
        assert_eq!(code(reverted), ErrorCode::ReadFailed, "{reads} reads");
        assert_eq!(open.moment(&[&root]), before);
        reads += 1;
    }
    // More than the look at the bytes around each of the changes.
    assert!(reads > 4, "{reads}");
    let after = "{\"number\":1,\"name\":[3]}";
    assert_eq!(open.seen(&root)[0], edited(after));
}

/// A list that was opened before the file has grown knows only the old end of it.
#[test]
fn a_list_from_before_the_growth_can_be_changed() {
    let old = "[1]\n";
    let lines = Arc::new(Lines::new(Arc::new(old.as_bytes().to_vec()), 0, None));
    let file: Arc<dyn Container> = Arc::clone(&lines) as Arc<dyn Container>;
    let mut open = opened(file, Containers::new(), FileKind::Jsonl);
    let (root, list) = (open.root(), open.inside(0, &[]));
    let first = open.change(&root, 0, set(&[item(0)], "4"));
    open.change(&root, 0, set(&[item(0)], "5"));
    open.change(&list, 1, replace("6"));
    let identity = Identity {
        size: 0,
        modified: std::time::SystemTime::UNIX_EPOCH,
        head: [0; 32],
        tail: [0; 32],
    };
    lines.grow(Arc::new(b"[1]\n[2]\n".to_vec()), identity);
    open.file.index(&Cancel::new()).expect("an index");
    open.step(Step::Revert(first))
        .expect("nothing it needs is another one");
    assert_eq!(open.seen(&root), [edited("[6]"), untouched("[2]")]);
    // What is made now has seen the new bytes, too.
    let seven = open.change(&root, 0, set(&[item(0)], "7"));
    open.change(&list, 1, replace("8"));
    open.step(Step::Revert(seven)).expect("it is pending");
    assert_eq!(open.seen(&root)[0], edited("[8]"));
    open.new_record(&list, None, insert("0"));
    open.change(&root, 0, set(&[item(1)], "9"));
    assert_eq!(open.seen(&root)[0], edited("[0,9]"));
    open.change(&list, 1, NewChange::Delete);
    assert_eq!(open.seen(&root)[0], edited("[0]"));
}

/// A source that stops whoever reads it, when a place in it is asked for.
struct Stopping {
    bytes: Vec<u8>,
    at: u64,
    cancel: Mutex<Cancel>,
    /// The bytes that were read after that.
    after: AtomicU64,
}

impl Stopping {
    fn new(bytes: Vec<u8>, at: u64) -> Arc<Self> {
        Arc::new(Self {
            bytes,
            at,
            cancel: Mutex::default(),
            after: AtomicU64::new(0),
        })
    }

    /// A signal that is set at that place.
    fn arm(&self) -> Cancel {
        let cancel = Cancel::new();
        *self.cancel.lock().expect("no thread has failed") = cancel.clone();
        self.after.store(0, Ordering::Relaxed);
        cancel
    }
}

impl ReadAt for Stopping {
    fn size(&self) -> u64 {
        self.bytes.len() as u64
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let cancel = self.cancel.lock().expect("no thread has failed").clone();
        if cancel.is_cancelled() {
            self.after.fetch_add(buffer.len() as u64, Ordering::Relaxed);
        }
        if offset + buffer.len() as u64 > self.at {
            cancel.cancel();
        }
        self.bytes.read_at(offset, buffer)
    }
}

#[test]
fn a_step_can_be_stopped_while_it_reads() {
    const SIZE: usize = 24 << 20;
    let text = format!("{{\"x\":\"{}\",\"a\":1}}\n", "x".repeat(SIZE));
    let file = Stopping::new(text.into_bytes(), 2 << 20);
    let lines = Lines::new(Arc::clone(&file) as Arc<dyn ReadAt>, 0, None);
    let mut open = opened(Arc::new(lines), Containers::new(), FileKind::Jsonl);
    let root = open.root();
    open.change(&root, 0, set(&[key("a")], "2"));
    let before = open.moment(&[&root]);
    let add = |change| Step::Add {
        at: root.clone(),
        record: Some(RecordId::File(0)),
        change,
    };
    let steps = [
        add(set(&[key("a")], "3")),
        add(rename(&[key("a")], "b")),
        add(replace("4")),
        Step::Revert(1),
    ];
    // One more change, so that the revert has to make it again.
    open.change(&root, 0, rename(&[key("a")], "c"));
    let mut stops = 0;
    for step in steps {
        let stopped = open.changes.prepare(step, &file.arm());
        if let Err(Refused::File(Error::Cancelled)) = stopped.map(|_| ()) {
            stops += 1;
        }
        let after = file.after.load(Ordering::Relaxed);
        assert!(after < SIZE as u64 / 10, "{after} bytes were read after it");
    }
    assert_eq!(stops, 4);
    assert!(open.undo());
    assert_eq!(open.moment(&[&root]), before);
}

/// A list can be changed while the index of the list around it is still in it.
#[test]
fn a_record_whose_end_is_not_known_can_be_changed() {
    let items = "17,".repeat(1 << 20);
    let text = format!("[[1,2,{items}3],[4]]");
    let size = text.len() as u64;
    let file = Stopping::new(text.into_bytes(), 2 << 20);
    let containers = Containers::new();
    let bytes = Arc::clone(&file) as Arc<dyn ReadAt>;
    let root = containers.document(bytes, 0).expect("a document");
    let stopped = root.index(&file.arm());
    assert!(matches!(stopped, Err(Error::Cancelled)));
    let mut open = Opened {
        changes: Changes::new(Arc::clone(&root), FileKind::Json),
        containers,
        file: Arc::clone(&root),
    };
    let root = open.root();
    let first = records(&root)[0];
    assert_eq!((first.start, first.text_end), (1, None));
    let inner = open.inside(1, &[]);
    open.change(&inner, 2, replace("100"));
    let overlay = open.changes.overlay();
    for look in [Look::Whole, Look::Beginning] {
        let now = overlay.over(&root).now(&first, look, &Cancel::new());
        let now = now.expect("the file can be read").expect("it is edited");
        assert_eq!(now.mark, Mark::Edited);
        assert_eq!(now.changed, [[item(0)]]);
        assert!(written(&now.text).starts_with("[100,2,17,"));
    }
    open.change(&root, 1, set(&[item(1)], "200"));
    open.change(&root, 1, NewChange::Delete);
    open.file.index(&Cancel::new()).expect("an index");
    let all = open.seen(&root);
    assert_eq!(all[0].0, Some(Mark::Deleted));
    assert!(all[0].1.starts_with("[100,200,17,"));
    assert_eq!(all[0].1.len() as u64, size - 6 + 4);
    assert_eq!(all[1], untouched("[4]"));
}

/// A question for neighbours can be answered with fewer records than were asked for: it stops
/// at a large one.
#[test]
fn a_large_record_behind_an_edit_hides_nothing() {
    let large = format!("\"{}\"", "y".repeat((CHUNK_BYTES + 1) as usize));
    let cases = [
        (lines(&format!("[1]\n[{large}]\n")), 0),
        (document(&format!("[[1],[{large}]]")), 1),
        (document(&format!("{{\"a\":[1],\"b\":{large}}}")), 1),
    ];
    for (mut open, first) in cases {
        let root = open.root();
        let inside = open.inside(first, &[]);
        let mut before = open.changes.overlay();
        let new = insert("2");
        for change in 0..2 {
            if change == 0 {
                open.change(&root, first, set(&[item(0)], "9"));
            } else {
                open.new_record(&inside, None, new.clone());
            }
            // It compares `marks` with `now`.
            assert_eq!(open.seen(&root)[0].0, Some(Mark::Edited));
            let after = open.changes.overlay();
            assert_eq!(named(&root, &*after.differs_from(&before, &root)), [1]);
            let ids = after.touched_since(&before, &root, 10, &Cancel::new());
            let ids = ids.expect("the file can be read");
            assert_eq!(ids, Some(vec![RecordId::File(first)]));
            before = after;
        }
    }
}

/// A reader keeps an old moment, and all that came after it is known. When it lets go, that
/// goes one after the other.
#[test]
fn a_long_past_is_let_go() {
    let mut open = lines("1\n");
    let root = open.root();
    let first = open.changes.overlay();
    open.change(&root, 0, replace("2"));
    for _ in 0..200_000 {
        assert!(open.undo() && open.redo());
    }
    let last = open.changes.overlay();
    assert_eq!(named(&root, &*last.differs_from(&first, &root)), [1]);
    drop((open, last));
    drop(first);
}

// ------------------------------------------------------------------ against a model

/// A container that answers each question with one record: it may, and does so when that one is
/// large.
struct OneByOne(Arc<dyn Container>);

impl Container for OneByOne {
    fn kind(&self) -> ContainerKind {
        self.0.kind()
    }

    fn bytes(&self) -> Arc<dyn ReadAt> {
        self.0.bytes()
    }

    fn extent(&self) -> Extent {
        self.0.extent()
    }

    fn progress(&self) -> Progress {
        self.0.progress()
    }

    fn syntax_error(&self) -> Option<SyntaxError> {
        self.0.syntax_error()
    }

    fn focus(&self, offset: u64) {
        self.0.focus(offset);
    }

    fn index(&self, cancel: &Cancel) -> Result<(), Error> {
        self.0.index(cancel)
    }

    fn records(&self, query: &Query, cancel: &Cancel) -> Result<Found, Error> {
        let mut found = self.0.records(query, cancel)?;
        if found.records.len() > 1 {
            found.end = End::More;
            let nearest = match query.direction {
                Direction::Forward => 0,
                Direction::Backward => found.records.len() - 1,
            };
            found.records = vec![found.records[nearest]];
        }
        Ok(found)
    }

    fn chunks(&self) -> Chunks {
        self.0.chunks()
    }

    fn chunk(&self, index: u64) -> Option<Chunk> {
        self.0.chunk(index)
    }

    fn chunk_at(&self, offset: u64) -> Option<u64> {
        self.0.chunk_at(offset)
    }

    fn walk(
        &self,
        chunk: &Chunk,
        how: Walk<'_>,
        each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    ) -> Result<u32, Error> {
        self.0.walk(chunk, how, each)
    }

    fn pick(
        &self,
        chunk: &Chunk,
        positions: &[u32],
        cancel: &Cancel,
    ) -> Result<Vec<Record>, Error> {
        self.0.pick(chunk, positions, cancel)
    }
}

/// How everything looks to the model at one moment: each record of the file by its
/// container and offset, and the new ones of each container.
#[derive(Clone, Debug, PartialEq)]
struct Looks {
    records: Vec<((model::List, u64), Look1)>,
    new: Vec<(model::List, Vec<(u64, String)>)>,
}

/// A record: its mark, its text and its name if that is another one. No text: nobody knows
/// how it looked in a value that was replaced.
type Look1 = (Option<Mark>, Option<String>, Option<String>);

fn looks(file: &model::Model, now: &model::Model, lists: &[model::List]) -> Looks {
    let mut all = Looks {
        records: Vec::new(),
        new: Vec::new(),
    };
    for list in lists {
        let (original, _) = file.list(*list).expect("the file has it");
        let current = now.list(*list);
        for record in &original.all {
            let start = record.start.expect("it is in the file");
            let look = match &current {
                None => (Some(Mark::Deleted), None, None),
                Some((children, is_gone)) => {
                    let mut all = children.all.iter();
                    let child = all.find(|child| child.start == Some(start));
                    let child = child.expect("records of the file stay in their list");
                    let mark = if *is_gone || child.state == model::State::Deleted {
                        Some(Mark::Deleted)
                    } else {
                        child.is_touched().then_some(Mark::Edited)
                    };
                    let name = child.is_renamed.then(|| child.name()).flatten();
                    (mark, Some(child.node.text()), name.filter(|_| !is_gone))
                }
            };
            all.records.push(((*list, start), look));
        }
        let new = current.iter().filter(|(_, is_gone)| !is_gone);
        let new = new.flat_map(|(children, _)| &children.all);
        let new = new.filter_map(|child| match child.state {
            model::State::New(number) => Some((number, child.node.text())),
            _ => None,
        });
        all.new.push((*list, new.collect()));
    }
    all
}

/// What the overlay says of the same.
fn check_looks(overlay: &Arc<Overlay>, places: &[(model::List, Place)], expected: &Looks) {
    let mut records_left = expected.records.iter();
    for ((_, place), (_, new)) in places.iter().zip(&expected.new) {
        // It compares the marks, too.
        let all = seen(overlay, place);
        for (record, (mark, text)) in records(place).iter().zip(all) {
            let ((_, start), look) = records_left.next().expect("the model has as many");
            assert_eq!(record.start, *start);
            assert_eq!(mark, look.0, "the mark of {start}");
            if let Some(expected) = &look.1 {
                assert_eq!(text, *expected, "the text of {start}");
            }
            let now = now(overlay, place, record);
            let Some(now) = now else {
                continue;
            };
            assert_eq!(now.key, look.2, "the name of {start}");
            if look.1.is_some() && mark == Some(Mark::Edited) {
                assert!(!now.changed.is_empty() || now.key.is_some());
                for path in now.changed.iter().filter(|path| !path.is_empty()) {
                    let value = model::Node::read(&text, None, 0);
                    assert!(value.has_way(path), "{path:?} in {text}");
                }
            }
        }
        let numbers = new_ones(overlay, place).into_iter().map(|(id, text)| {
            let number = id.rsplit('+').next().and_then(|number| number.parse().ok());
            (number.expect("an id ends with a number"), text)
        });
        assert_eq!(numbers.collect::<Vec<(u64, String)>>(), *new);
    }
    assert!(records_left.next().is_none());
}

/// Whatever looks different is named. More may be named.
fn check_differs(
    (before, old): (&Arc<Overlay>, &Looks),
    (after, new): (&Arc<Overlay>, &Looks),
    places: &[(model::List, Place)],
) {
    for (list, place) in places {
        let numbers = named(place, &*after.differs_from(before, place));
        let ids = after.touched_since(before, place, 1_000, &Cancel::new());
        let ids = ids.expect("the file can be read");
        let of_list = |looks: &Looks| {
            let records = looks.records.iter().filter(|((own, _), _)| own == list);
            records.cloned().collect::<Vec<_>>()
        };
        for (index, (one, other)) in of_list(old).iter().zip(&of_list(new)).enumerate() {
            if one == other {
                continue;
            }
            assert!(numbers.contains(&(index as u64 + 1)), "{one:?} {other:?}");
            let id = RecordId::File(one.0.1);
            assert!(ids.as_ref().is_none_or(|ids| ids.contains(&id)));
        }
        let new_of = |looks: &Looks| {
            let mut all = looks.new.iter().filter(|(own, _)| own == list);
            all.next().map_or(Vec::new(), |(_, new)| new.clone())
        };
        let (one, other) = (new_of(old), new_of(new));
        let is_named = |number: u64| {
            ids.as_ref().is_none_or(|ids| {
                ids.iter().any(
                    |id| matches!(id, RecordId::Inserted { sequence, .. } if *sequence == number),
                )
            })
        };
        let differing = one.iter().filter(|new| !other.contains(new));
        for (number, _) in differing.chain(other.iter().filter(|new| !one.contains(new))) {
            assert!(is_named(*number), "{number}");
        }
    }
}

/// A way into a value of the model that mostly leads somewhere.
fn random_path(chance: &mut model::Chance, node: &model::Node) -> Vec<PathStep> {
    let mut path = Vec::new();
    let mut node = node;
    while let Some(children) = node.children() {
        let shown: Vec<_> = children.all.iter().filter(|one| one.is_shown()).collect();
        if chance.below(4) == 0 && !path.is_empty() {
            break;
        }
        if shown.is_empty() || chance.below(15) == 0 {
            path.push(
                chance
                    .of(&[key("a"), item(0), item(7), key("none")])
                    .clone(),
            );
            break;
        }
        let at = chance.below(shown.len());
        path.push(match shown[at].name() {
            Some(name) => key(&name),
            None => item(at as u64),
        });
        node = &shown[at].node;
    }
    path
}

const TEXTS: [&str; 9] = [
    "1",
    "\"new\"",
    "null",
    "{\"k\":1,\"m\":[2,3]}",
    "[4,[5],{\"k\":6}]",
    "[]",
    "{}",
    // Nothing behind a `:` and a `,`: later texts beside it are compact, as the model has them.
    " { \"a\" :[ 7 ,8 ] } ",
    "{\"b\":0,\"b\":1}",
];

/// The model's name for a refusal.
fn is_expected(refused: &Refused, not: model::Not) -> bool {
    use model::Not;
    match (refused, not) {
        // In a record that is deleted, and in a value that was replaced before: either.
        (Refused::IsDeleted, Not::Deleted | Not::ListGone)
        | (Refused::IsBroken, Not::Broken)
        | (Refused::NameTaken, Not::NameTaken)
        | (Refused::IsObject, Not::IsObject) => true,
        (Refused::File(error), Not::ListGone) => error.code() == ErrorCode::ContainerGone,
        (Refused::File(error), Not::NoRecord) => error.code() == ErrorCode::BadId,
        _ => false,
    }
}

/// How often the steps of the cases did what they are there for.
#[derive(Default, Debug)]
struct Tally {
    made: usize,
    refused: usize,
    same: usize,
    reverted: usize,
    resting: usize,
    nested: usize,
}

fn random_steps(seed: u64, tally: &mut Tally) {
    let mut chance = model::Chance(seed);
    let is_document = seed.is_multiple_of(2);
    let text = model::file(&mut chance, is_document);
    let (mut open, file) = if is_document {
        (document(&text), model::Model::document(&text))
    } else {
        (lines(&text), model::Model::lines(&text))
    };
    if seed % 4 < 2 {
        let few: Arc<dyn Container> = Arc::new(OneByOne(Arc::clone(&open.file)));
        let kind = if is_document {
            FileKind::Json
        } else {
            FileKind::Jsonl
        };
        open.changes = Changes::new(Arc::clone(&few), kind);
        open.file = few;
    }
    let mut places = vec![(None, open.root())];
    for (start, (record, steps)) in file.containers() {
        let mut place = open.inside(record, &steps);
        if seed % 4 < 2 {
            place.container = Arc::new(OneByOne(place.container));
        }
        places.push((Some(start), place));
    }
    let lists: Vec<model::List> = places.iter().map(|(list, _)| *list).collect();
    // All states up to now, and where undo and redo stand.
    let mut states = vec![model::Steps::default()];
    let mut at = 0;
    let (mut seq, mut sequence) = (0, 0);
    let mut afters: Vec<Option<u64>> = Vec::new();
    let mut moments = vec![(open.changes.overlay(), looks(&file, &file, &lists))];
    for _ in 0..1 + chance.below(40) {
        let now = states[at].over(&file);
        match chance.below(20) {
            0 | 1 => {
                assert_eq!(open.undo(), at > 0);
                at = at.saturating_sub(1);
            }
            2 => {
                let could = at + 1 < states.len();
                assert_eq!(open.redo(), could);
                at += usize::from(could);
            }
            3 | 4 => {
                let changes = &states[at].changes;
                if changes.is_empty() {
                    continue;
                }
                let seq = chance.of(changes).seq;
                let mut next = states[at].clone();
                next.revert(seq);
                open.step(Step::Revert(seq)).expect("it is pending");
                states.truncate(at + 1);
                states.push(next);
                at += 1;
                tally.reverted += 1;
            }
            5 if chance.below(4) == 0 => {
                if open.step(Step::Discard).expect("discarded").is_changed {
                    states.truncate(at + 1);
                    states.push(model::Steps::default());
                    at += 1;
                }
            }
            _ => {
                let index = chance.below(places.len());
                let (list, place) = places[index].clone();
                let (children, _) = file.list(list).expect("the file has it");
                let of_file = !children.all.is_empty() && chance.below(3) > 0;
                let record = if of_file {
                    let start = chance.of(&children.all).start;
                    Some(model::Id::File(start.expect("it is in the file")))
                } else if !afters.is_empty() && chance.below(4) > 0 {
                    // A new record of this list or of another one, also one that is gone.
                    let shown = now.list(list).map(|(children, _)| children.all.clone());
                    let shown: Vec<u64> = shown
                        .iter()
                        .flatten()
                        .filter_map(|child| match child.state {
                            model::State::New(number) => Some(number),
                            _ => None,
                        })
                        .collect();
                    if shown.is_empty() || chance.below(8) == 0 {
                        Some(model::Id::New(1 + chance.below(afters.len()) as u64))
                    } else {
                        Some(model::Id::New(*chance.of(&shown)))
                    }
                } else {
                    None
                };
                let node = now.list(list).and_then(|(children, _)| {
                    let is_it = |child: &&model::Child| match record {
                        Some(model::Id::File(start)) => child.start == Some(start),
                        Some(model::Id::New(number)) => child.state == model::State::New(number),
                        None => false,
                    };
                    children
                        .all
                        .iter()
                        .find(is_it)
                        .map(|child| child.node.clone())
                });
                let path = |chance: &mut model::Chance| match &node {
                    Some(node) => random_path(chance, node),
                    None => vec![key("a")],
                };
                let text = *chance.of(&TEXTS);
                let compact = bigjson_core::overlay::text::respaced(
                    text,
                    &bigjson_core::overlay::text::Style::Line { is_wide: false },
                );
                let compact = compact.expect("it is JSON");
                let compact = String::from_utf8(compact).expect("it is UTF-8");
                let number = sequence + 1;
                // Without a record, and for a number, most kinds would only be refused.
                let is_plain = node.as_ref().is_some_and(|node| node.children().is_none());
                let is_open = chance.below(12) == 0;
                let kind = match (chance.below(12), record) {
                    (kind, _) if is_open => kind,
                    (_, None) => 7,
                    (0..6, _) if is_plain && list.is_none() => 6,
                    (0..4, _) if is_plain => 6,
                    (kind, _) => kind,
                };
                let (doing, change) = match kind {
                    0..4 => {
                        let path = path(&mut chance);
                        // A value on one line keeps its spacing.
                        let after = text.trim().to_owned();
                        (model::Doing::Set(path.clone(), after), set(&path, text))
                    }
                    4 | 5 => {
                        let is_member = list.is_none() || chance.below(2) == 0;
                        let path = if is_member {
                            Vec::new()
                        } else {
                            path(&mut chance)
                        };
                        let to = *chance.of(&["a", "b", "c", "d", "new name"]);
                        let doing = model::Doing::Rename(path.clone(), to.to_owned(), None);
                        (doing, rename(&path, to))
                    }
                    6 => (model::Doing::Replace(compact), replace(text)),
                    7 | 8 => (model::Doing::Insert(number, compact), insert(text)),
                    9 => (model::Doing::Duplicate(number), NewChange::Duplicate),
                    _ => (model::Doing::Delete, NewChange::Delete),
                };
                let mut change_of_model = model::Change {
                    which: None,
                    seq: seq + 1,
                    list,
                    record,
                    doing,
                };
                let is_ghost = matches!(record, Some(model::Id::New(_))) && node.is_none();
                let mut after = now.clone();
                let made = after.make(&change_of_model, model::How::First);
                let made = if is_ghost && made.is_ok() {
                    Err(model::Not::NoRecord)
                } else {
                    made
                };
                let id = record.map(|record| match record {
                    model::Id::File(start) => RecordId::File(start),
                    model::Id::New(sequence) => RecordId::Inserted {
                        after: afters[sequence as usize - 1],
                        sequence,
                    },
                });
                let applied = open.add(&place, id, change);
                match (made, applied) {
                    (Ok(which), Ok(applied)) => {
                        change_of_model.which = which;
                        seq += 1;
                        assert_eq!((applied.is_changed, applied.seq), (true, Some(seq)));
                        if let Some(new) = applied.id {
                            sequence += 1;
                            let RecordId::Inserted { after: file, .. } = new else {
                                panic!("a new record is not in the file");
                            };
                            afters.push(file);
                            // Later the copy is made of this text, and not of the record.
                            if let model::Doing::Duplicate(number) = change_of_model.doing {
                                let (children, _) = after.list(list).expect("it is there");
                                let is_it = |child: &&model::Child| {
                                    child.state == model::State::New(number)
                                };
                                let copy = children.all.iter().find(is_it).expect("a copy");
                                change_of_model.doing =
                                    model::Doing::Insert(number, copy.node.text());
                            }
                        }
                        let mut next = states[at].clone();
                        next.changes.push(change_of_model);
                        states.truncate(at + 1);
                        states.push(next);
                        at += 1;
                        tally.made += 1;
                        tally.nested += usize::from(list.is_some());
                    }
                    (Err(model::Not::Same), Ok(applied)) => {
                        assert!(!applied.is_changed, "{change_of_model:?}");
                        tally.same += 1;
                    }
                    (Err(not), Err(refused)) => {
                        assert!(is_expected(&refused, not), "{refused:?} for {not:?}");
                        tally.refused += 1;
                    }
                    (expected, got) => panic!("{expected:?}, and not {got:?}: {change_of_model:?}"),
                }
            }
        }
        let steps = &states[at];
        let numbers: Vec<u64> = open.changes.list().map(|entry| entry.seq).collect();
        assert!(steps.changes.iter().map(|change| change.seq).eq(numbers));
        let now = steps.over(&file);
        let mut rests = file.clone();
        for change in &steps.changes {
            tally.resting += usize::from(rests.make(change, model::How::Again).is_err());
        }
        let looks = looks(&file, &now, &lists);
        let overlay = open.changes.overlay();
        check_looks(&overlay, &places, &looks);
        moments.push((overlay, looks));
        for _ in 0..2 {
            let one = chance.below(moments.len());
            let (one, other) = (&moments[one], &moments[moments.len() - 1]);
            check_differs((&one.0, &one.1), (&other.0, &other.1), &places);
        }
    }
    // The old moments look as they did.
    let (overlay, looks) = chance.of(&moments);
    check_looks(overlay, &places, looks);
}

#[test]
fn random_steps_do_what_a_model_does() {
    const CASES: u64 = 2_000;
    let first = std::env::var("BIGJSON_TEST_SEED").ok();
    let first: u64 = first.map_or(1, |seed| seed.parse().expect("a number"));
    let mut tally = Tally::default();
    for seed in first..first + CASES {
        let one = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            random_steps(seed, &mut tally);
        }));
        if let Err(fault) = one {
            eprintln!("seed {seed}: run it alone with BIGJSON_TEST_SEED={seed}");
            std::panic::resume_unwind(fault);
        }
    }
    println!("{tally:?}");
    let Tally {
        made,
        refused,
        same,
        reverted,
        resting,
        nested,
    } = tally;
    for (what, count) in [
        ("made", made / 10),
        ("refused", refused),
        ("same", same),
        ("reverted", reverted),
        ("resting", resting),
        ("nested", nested / 10),
    ] {
        assert!(count > CASES as usize / 20, "{what}: only {count}");
    }
}
