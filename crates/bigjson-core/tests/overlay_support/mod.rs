//! What the tests of bulk changes share: an open file with its changes, and all that can be
//! seen of it.

#![allow(dead_code, reason = "each of two tests uses a part of it")]

use std::num::NonZeroUsize;
use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Chunk, Container, Direction, End, Place as At, Query, Record};
use bigjson_core::doc::Containers;
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::FileKind;
use bigjson_core::overlay::changes::{
    Action, Applied, Changes, NewChange, Overlay, Place, Refused, Step,
};
use bigjson_core::overlay::{Differs, Edit, Frozen, Look, Mark, Now};
use bigjson_core::path::{ContainerPath, FieldPath, FieldStep, PathStep};
use bigjson_core::record::RecordId;
use bigjson_core::source::ReadAt;
use bigjson_core::span::Span;

/// An open file with its changes.
pub struct Opened {
    pub file: Arc<dyn Container>,
    pub containers: Containers,
    pub changes: Changes,
}

pub fn opened(file: Arc<dyn Container>, containers: Containers, kind: FileKind) -> Opened {
    file.index(&Cancel::new()).expect("an index");
    Opened {
        changes: Changes::new(Arc::clone(&file), kind),
        containers,
        file,
    }
}

pub fn lines(text: &str) -> Opened {
    lines_of(Arc::new(text.as_bytes().to_vec()))
}

pub fn lines_of(bytes: Arc<dyn ReadAt>) -> Opened {
    let file = Lines::new(bytes, 0, None);
    opened(Arc::new(file), Containers::new(), FileKind::Jsonl)
}

pub fn document(text: &str) -> Opened {
    document_of(Arc::new(text.as_bytes().to_vec()))
}

pub fn document_of(bytes: Arc<dyn ReadAt>) -> Opened {
    let containers = Containers::new();
    let file = containers.document(bytes, 0).expect("a document");
    opened(file, containers, FileKind::Json)
}

pub fn key(name: &str) -> PathStep {
    PathStep::Key(name.to_owned())
}

pub fn item(position: u64) -> PathStep {
    PathStep::Position(position)
}

pub fn set(path: &[PathStep], text: &str) -> NewChange {
    NewChange::Set {
        path: path.to_vec(),
        text: text.to_owned(),
    }
}

pub fn rename(path: &[PathStep], to: &str) -> NewChange {
    NewChange::Rename {
        path: path.to_vec(),
        to: to.to_owned(),
        nth: None,
    }
}

/// Only one of the members with this name, from 1.
pub fn rename_nth(path: &[PathStep], to: &str, nth: u64) -> NewChange {
    NewChange::Rename {
        path: path.to_vec(),
        to: to.to_owned(),
        nth: Some(nth),
    }
}

pub fn replace(text: &str) -> NewChange {
    NewChange::Replace {
        text: text.to_owned(),
    }
}

pub fn insert(text: &str) -> NewChange {
    NewChange::Insert {
        text: text.to_owned(),
    }
}

/// A path as `a.b`, `[].c` or `a[-1]`, for simple names.
pub fn field(path: &str) -> FieldPath {
    let mut steps = Vec::new();
    for part in path.split('.') {
        let (name, rest) = part
            .split_once('[')
            .map_or((part, ""), |(name, rest)| (name, rest));
        if !name.is_empty() {
            steps.push(FieldStep::Key(name.to_owned()));
        }
        for position in rest.split('[').filter(|position| !position.is_empty()) {
            let position = position.trim_end_matches(']');
            steps.push(match position {
                "" => FieldStep::Each,
                position => FieldStep::Position(position.parse().expect("a number")),
            });
        }
    }
    FieldPath(steps)
}

pub fn set_all(path: &str, text: &str) -> Action {
    Action::Set {
        path: field(path),
        text: text.to_owned(),
    }
}

pub fn remove_all(path: &str) -> Action {
    Action::Remove { path: field(path) }
}

pub fn rename_all(path: &str, to: &str) -> Action {
    Action::Rename {
        path: field(path),
        to: to.to_owned(),
    }
}

pub fn written(text: &dyn ReadAt) -> String {
    let whole = text.read_span(Span::new(0, text.size()));
    String::from_utf8(whole.expect("the text can be read")).expect("the text is UTF-8")
}

/// What stands there: its mark and its text.
pub type Seen = (Option<Mark>, String);

pub fn edited(text: &str) -> Seen {
    (Some(Mark::Edited), text.to_owned())
}

pub fn deleted(text: &str) -> Seen {
    (Some(Mark::Deleted), text.to_owned())
}

pub fn untouched(text: &str) -> Seen {
    (None, text.to_owned())
}

impl Opened {
    pub fn root(&self) -> Place {
        Place {
            path: ContainerPath::File,
            container: Arc::clone(&self.file),
        }
    }

    /// The container in the record at an offset.
    pub fn inside(&self, record: u64, steps: &[PathStep]) -> Place {
        let path = ContainerPath::Inside {
            record,
            steps: steps.to_vec(),
        };
        let opened = self.containers.open(&*self.file, &path, &Cancel::new());
        let container = opened.expect("a container");
        container.index(&Cancel::new()).expect("an index");
        Place { path, container }
    }

    pub fn step(&mut self, step: Step) -> Result<Applied, Refused> {
        let prepared = self.changes.prepare(step, &Cancel::new())?;
        let bytes = prepared.bytes();
        let applied = self.changes.apply(prepared);
        assert_eq!(applied.bytes, bytes);
        Ok(applied)
    }

    pub fn add(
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
    pub fn change(&mut self, at: &Place, record: u64, change: NewChange) -> u64 {
        let applied = self.add(at, Some(RecordId::File(record)), change);
        let applied = applied.expect("the change is made");
        assert!(applied.is_changed && !applied.is_bulk);
        applied.seq.expect("it has a number")
    }

    /// The same for a new record that is there.
    pub fn change_new(&mut self, at: &Place, record: RecordId, change: NewChange) -> u64 {
        let applied = self.add(at, Some(record), change);
        applied.expect("the change is made").seq.expect("a number")
    }

    /// Makes a new record, and gives its id.
    pub fn new_record(
        &mut self,
        at: &Place,
        record: Option<RecordId>,
        change: NewChange,
    ) -> RecordId {
        let applied = self.add(at, record, change).expect("the record is made");
        applied.id.expect("it has an id")
    }

    pub fn try_bulk(
        &mut self,
        at: &Place,
        set: Frozen,
        action: Action,
    ) -> Result<Applied, Refused> {
        self.step(Step::Bulk {
            at: at.clone(),
            set,
            action,
            label: "a > 1".into(),
        })
    }

    /// Makes a bulk change of the records at these places of a container, from 0, and gives
    /// its number.
    pub fn bulk(&mut self, at: &Place, places: &[usize], action: Action) -> u64 {
        let applied = self.try_bulk(at, set_of(at, places, &[]), action);
        let applied = applied.expect("the change is made");
        assert!(applied.is_changed && applied.is_bulk);
        applied.seq.expect("it has a number")
    }

    pub fn revert(&mut self, seq: u64) -> Applied {
        self.step(Step::Revert(seq)).expect("it is pending")
    }

    pub fn undo(&mut self) -> bool {
        self.step(Step::Undo).expect("undone").is_changed
    }

    pub fn redo(&mut self) -> bool {
        self.step(Step::Redo).expect("done again").is_changed
    }

    pub fn seen(&self, at: &Place) -> Vec<Seen> {
        seen(&self.changes.overlay(), at)
    }

    /// The new records of a container.
    pub fn new_ones(&self, at: &Place) -> Vec<(String, String)> {
        new_ones(&self.changes.overlay(), at)
    }

    /// The whole file as it would be saved.
    pub fn saved(&self) -> String {
        saved(&self.changes.overlay(), &*self.file.bytes(), 1)
    }
}

/// A set of the records at these places of a container, and of new ones.
pub fn set_of(at: &Place, places: &[usize], new: &[RecordId]) -> Frozen {
    let records = records(at);
    let chunks = chunks(at).into_iter().map(|chunk| {
        let is_in = |record: &Record| {
            let is_empty = chunk.span.is_empty() && record.start == chunk.span.start;
            chunk.span.contains(record.start) || is_empty
        };
        let here: Vec<usize> = (0..records.len())
            .filter(|at| is_in(&records[*at]))
            .collect();
        let first = here.first().copied().unwrap_or(0);
        let chosen = here.iter().filter(|place| places.contains(place));
        let positions = chosen.map(|place| (place - first) as u32).collect();
        (chunk, here.len() as u32, positions)
    });
    Frozen::from_positions(chunks.collect(), new.to_vec())
}

/// All changes in their order.
pub fn edits(overlay: &Arc<Overlay>, threads: usize) -> Vec<Edit> {
    let threads = NonZeroUsize::new(threads).expect("a thread");
    let mut edits = overlay.edits(threads);
    let mut all: Vec<Edit> = Vec::new();
    while let Some(edit) = edits.next(&Cancel::new()).expect("the file can be read") {
        let before = all.last().map_or(0, |edit| edit.splice.span.end);
        assert!(before <= edit.splice.span.start, "{all:?} and {edit:?}");
        assert!(edit.splice != all.last().map_or_else(nothing, |edit| edit.splice.clone()));
        all.push(edit);
    }
    assert!(edits.next(&Cancel::new()).expect("it has ended").is_none());
    all
}

fn nothing() -> bigjson_core::overlay::Splice {
    bigjson_core::overlay::Splice {
        span: Span::default(),
        text: Arc::default(),
    }
}

pub fn saved(overlay: &Arc<Overlay>, file: &dyn ReadAt, threads: usize) -> String {
    let mut new = Vec::new();
    let mut at = 0;
    for edit in edits(overlay, threads) {
        let Span { start, end } = edit.splice.span;
        new.extend(file.read_span(Span::new(at, start)).expect("the file"));
        for (_, offset) in &edit.records {
            assert!(*offset < edit.splice.text.len() as u64);
        }
        new.extend_from_slice(&edit.splice.text);
        at = end;
    }
    new.extend(
        file.read_span(Span::new(at, file.size()))
            .expect("the file"),
    );
    String::from_utf8(new).expect("it is UTF-8")
}

pub fn new_ones(overlay: &Arc<Overlay>, at: &Place) -> Vec<(String, String)> {
    let laid = overlay.over(at);
    let one =
        |new: &bigjson_core::overlay::Inserted| (new.id.to_string(), written(&new.text.to_vec()));
    let all = laid.inserted(&Cancel::new()).expect("it reads");
    all.iter().map(one).collect()
}

pub fn records(at: &Place) -> Vec<Record> {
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

pub fn chunks(at: &Place) -> Vec<Chunk> {
    let known = at.container.chunks().known;
    (0..known)
        .map(|index| at.container.chunk(index).expect("a chunk"))
        .collect()
}

pub fn now(overlay: &Arc<Overlay>, at: &Place, record: &Record) -> Option<Now> {
    let now = overlay.over(at).now(record, Look::Whole, &Cancel::new());
    now.expect("the record can be read")
}

/// All records of the file in a container as they look now. What `marks` and `deleted` say
/// is compared with it.
pub fn seen(overlay: &Arc<Overlay>, at: &Place) -> Vec<Seen> {
    let laid = overlay.over(at);
    let bytes = at.container.bytes();
    let records = records(at);
    let one = |record: &Record| {
        let now = laid.now(record, Look::Whole, &Cancel::new());
        match now.expect("the record can be read") {
            Some(now) => (Some(now.mark), written(&now.text)),
            None => {
                let text = record.text().expect("the index is complete");
                let text = bytes.read_span(text).expect("the record can be read");
                (None, String::from_utf8(text).expect("it is UTF-8"))
            }
        }
    };
    let all: Vec<Seen> = records.iter().map(one).collect();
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
            let marks = marks.as_ref();
            marked
                .0
                .push(marks.is_some_and(|marks| is_in(&marks.touched)));
            marked
                .1
                .push(marks.is_some_and(|marks| is_in(&marks.deleted)));
        }
    }
    let touched: Vec<bool> = all.iter().map(|(mark, _)| mark.is_some()).collect();
    let is_gone = |(mark, _): &Seen| *mark == Some(Mark::Deleted);
    let gone: Vec<bool> = all.iter().map(is_gone).collect();
    assert_eq!(marked, (touched, gone.clone()), "{all:?}");
    let count = gone.iter().filter(|gone| **gone).count();
    assert_eq!(laid.deleted(), count as u64, "{all:?}");
    if laid.is_empty() {
        assert!(all.iter().all(|(mark, _)| mark.is_none()));
        assert!(laid.inserted(&Cancel::new()).expect("it reads").is_empty());
    }
    all
}

/// The numbers of the records that differ, from 1.
pub fn named(at: &Place, differs: &dyn Differs) -> Vec<u64> {
    let mut all = Vec::new();
    for chunk in chunks(at) {
        let first = chunk.first.expect("the index is complete");
        let bits = differs.in_chunk(&chunk, &Cancel::new()).expect("bits");
        let words = bits.iter().flat_map(|bits| bits.iter());
        for (index, word) in words.enumerate() {
            let set = (0..64).filter(|bit| word >> bit & 1 == 1);
            all.extend(set.map(|bit| first + 64 * index as u64 + bit));
        }
    }
    all
}

/// Where a part of the text starts.
pub fn find(text: &str, part: &str) -> u64 {
    text.find(part).expect("the text has it") as u64
}
