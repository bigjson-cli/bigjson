//! How a caller saves a file with its changes in its place, or under another name, and what
//! happens when a step fails or somebody else writes to the file meanwhile.

use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, Place, Query};
use bigjson_core::error::{Error, ErrorCode};
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::FileKind;
use bigjson_core::limits::MIB;
use bigjson_core::overlay::{Edit, Edits, Seen, Splice};
use bigjson_core::record::RecordId;
use bigjson_core::save::{
    LastLook, NewContent, SaveHow, SaveStep, SaveWatch, Unwatched, Written, save, save_as,
};
use bigjson_core::source::{ReadAt, SourceFile, first_record_offset};
use bigjson_core::span::Span;
use proptest::prelude::*;
use sha2::{Digest, Sha256};
use tempfile::TempDir;

/// Changes that are known already.
struct List(VecDeque<Edit>);

impl Edits for List {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Edit>, Error> {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(self.0.pop_front())
    }
}

fn edit(start: u64, end: u64, text: impl AsRef<[u8]>) -> Edit {
    Edit {
        splice: Splice {
            span: Span::new(start, end),
            text: text.as_ref().into(),
        },
        seen: None,
        records: Vec::new(),
    }
}

/// The same for a change that was made of the bytes that `file` has there and around it.
fn seen_edit(file: &[u8], start: u64, end: u64, text: &str) -> Edit {
    let span = Span::new(start.saturating_sub(9), (end + 9).min(file.len() as u64));
    Edit {
        seen: Some(Seen {
            span,
            hash: Sha256::digest(&file[span.range()]).into(),
        }),
        ..edit(start, end, text)
    }
}

/// The file with its changes, written out by hand.
fn model(old: &[u8], edits: &[Edit]) -> Vec<u8> {
    let (mut new, mut at) = (Vec::new(), 0);
    for Edit { splice, .. } in edits {
        let span = splice.span.range();
        new.extend(&old[at..span.start]);
        new.extend(&*splice.text);
        at = span.end;
    }
    new.extend(&old[at..]);
    new
}

/// A file in a folder of its own.
struct Saved {
    folder: TempDir,
    path: PathBuf,
}

impl Saved {
    fn new(content: impl AsRef<[u8]>) -> Self {
        Self::within(tempfile::tempdir().expect("a folder"), content)
    }

    fn within(folder: TempDir, content: impl AsRef<[u8]>) -> Self {
        let root = fs::canonicalize(folder.path()).expect("it is there");
        let path = root.join("a.jsonl");
        fs::write(&path, content).expect("it is written");
        Self { folder, path }
    }

    fn at(&self, name: &str) -> PathBuf {
        self.path.with_file_name(name)
    }

    fn open(&self) -> SourceFile {
        SourceFile::open(&self.path).expect("it opens")
    }

    fn read(&self) -> Vec<u8> {
        fs::read(&self.path).expect("it is there")
    }

    fn names(&self) -> Vec<String> {
        names_in(self.folder.path())
    }
}

fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).expect("the folder");
    let mut names: Vec<String> = entries
        .map(|entry| entry.expect("an entry").file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// How a test saves. What it does not name is the plainest.
struct Asked<'a> {
    kind: FileKind,
    edits: Vec<Edit>,
    wanted: &'a [u64],
    size: Option<u64>,
    may_grow: bool,
    watch: &'a dyn SaveWatch,
    progress: &'a mut dyn FnMut(u64, u64),
    last_moment: &'a mut dyn FnMut() -> Result<(), Error>,
    cancel: Cancel,
}

macro_rules! asked {
    ($($name:ident: $value:expr),* $(,)?) => {
        Asked {
            $($name: $value,)*
            ..Asked {
                kind: FileKind::Jsonl,
                edits: Vec::new(),
                wanted: &[],
                size: None,
                may_grow: false,
                watch: &Unwatched,
                progress: &mut |_, _| (),
                last_moment: &mut || Ok(()),
                cancel: Cancel::new(),
            }
        }
    };
}

impl Asked<'_> {
    fn go(
        self,
        source: &SourceFile,
        save: impl FnOnce(NewContent<'_>, SaveHow<'_>) -> Result<Written, Error>,
    ) -> Result<Written, Error> {
        let size = self.size.unwrap_or_else(|| {
            let sizes = self.edits.iter().map(|edit| {
                let Splice { span, text } = &edit.splice;
                (span.len(), text.len() as u64)
            });
            let (gone, new) = sizes.fold((0, 0), |sum, one| (sum.0 + one.0, sum.1 + one.1));
            (source.size() + new).saturating_sub(gone)
        });
        let new = NewContent {
            source,
            kind: self.kind,
            edits: Box::new(List(self.edits.into())),
            size,
            may_grow: self.may_grow,
            wanted: self.wanted,
        };
        let how = SaveHow {
            progress: self.progress,
            last_moment: self.last_moment,
            watch: self.watch,
            cancel: &self.cancel,
        };
        save(new, how)
    }

    fn save(self, path: &Path, source: &SourceFile) -> Result<Written, Error> {
        self.go(source, |new, how| save(path, new, how))
    }

    fn save_as(
        self,
        target: &Path,
        overwrite: bool,
        source: &SourceFile,
    ) -> Result<Written, Error> {
        self.go(source, |new, how| save_as(target, overwrite, new, how))
    }
}

/// The error of a save that must fail.
fn refused(result: Result<Written, Error>) -> Error {
    match result {
        Ok(_) => panic!("it was saved"),
        Err(error) => error,
    }
}

/// Saves the content with these changes, and looks at everything that can be told of the
/// result.
fn assert_saved(content: &[u8], kind: FileKind, edits: &[Edit]) -> Vec<u8> {
    let place = Saved::new(content);
    let source = place.open();
    let written = asked! { kind: kind, edits: edits.to_vec() }
        .save(&place.path, &source)
        .unwrap_or_else(|error| panic!("it is saved: {error}"));
    let new = place.read();
    // Without the bytes in the message: there can be millions.
    assert!(new == model(content, edits), "it is not the model");
    assert_eq!(place.names(), ["a.jsonl"]);
    assert_eq!(written.source.identity(), place.open().identity());
    assert!(!written.is_late);
    assert_eq!(written.last_look.size, content.len() as u64);
    assert_eq!(written.lines.is_some(), kind == FileKind::Jsonl);
    new
}

/// Lines with everything that is odd about lines, `bytes` of them or a few more.
fn odd_lines(bytes: usize) -> Vec<u8> {
    let odd: [&[u8]; 8] = [
        b"{\"id\" : 1,  \"b\":[1 ,2]}\n",
        b"{\"id\":\t2 }\r\n",
        b"\n",
        b"  \r\n",
        b"{\"broken\": \n",
        b"\"\xff\xfe not text\"\n",
        b"{\"a\":\"\\u00e9 \xc3\xa9\",\"n\":1.0e+02}\n",
        b"\r\r\n",
    ];
    let mut file = b"\xef\xbb\xbf".to_vec();
    for line in odd.iter().cycle() {
        if file.len() >= bytes {
            return file;
        }
        file.extend(*line);
    }
    unreachable!("the lines go on for ever")
}

/// Where these bytes are the first time behind `from`.
fn find(file: &[u8], from: usize, bytes: &str) -> u64 {
    let mut windows = file[from..].windows(bytes.len());
    let at = windows.position(|window| window == bytes.as_bytes());
    (from + at.expect("it is there")) as u64
}

#[test]
fn one_value_changes_and_every_other_byte_stays() {
    let lines = odd_lines(5_000_000);
    let mut unended = lines.clone();
    unended.extend(b"{\"last\":true}");
    let mut long = b"[1]\n{\"text\":\"".to_vec();
    long.resize(70 * 1024 * 1024, b'x');
    long.extend(b"\",\"id\" : 1}\n[2]\n");
    let pretty = b"\n{\r\n  \"a\" : [ 1,\t2 ],\r\n  \"id\" : 1 ,\r\n  \"b\":{}\r\n}\r\n\r\n";
    let cut = b"[ {\"id\" : 1}, {\"id\":2},\n {\"id\": ] \xff no more";
    let files: [(&[u8], usize, FileKind); 5] = [
        (&lines, 3_000_000, FileKind::Jsonl),
        (&unended, 4_999_000, FileKind::Jsonl),
        (&long, 0, FileKind::Jsonl),
        (pretty, 0, FileKind::Json),
        (cut, 0, FileKind::Json),
    ];
    for (file, from, kind) in files {
        let at = find(file, from, "\"id\" : 1") + 7;
        for text in ["2", "\"a longer one\"", ""] {
            let new = assert_saved(file, kind, &[edit(at, at + 1, text)]);
            // The same as in the model, and said once more in the words of the acceptance.
            let split = usize::try_from(at).expect("it is in memory");
            assert!(new[..split] == file[..split]);
            assert!(new[split + text.len()..] == file[split + 1..]);
            assert_eq!(&new[split..split + text.len()], text.as_bytes());
        }
    }
}

#[test]
fn no_change_is_the_same_file() {
    for file in [&b""[..], b"\n", b"1", &odd_lines(3_000_000)] {
        assert_saved(file, FileKind::Jsonl, &[]);
        assert_saved(file, FileKind::Json, &[]);
    }
}

#[test]
fn edits_at_the_borders() {
    let lines = odd_lines(3_500_000);
    let size = lines.len() as u64;
    let long = "x".repeat(2_500_000);
    let all = [
        edit(0, 0, "0\n"),
        edit(3, 3, "1\n"),
        edit(3, 3, ""),
        edit(3, 3, "2\n"),
        edit(3, 40, "3\n"),
        edit(MIB - 1, MIB - 1, "4"),
        edit(MIB, MIB, "5"),
        edit(MIB, MIB + 1, "6"),
        edit(2 * MIB - 3, 3 * MIB + 5, &long),
        edit(size - 1, size, "7"),
        edit(size, size, "8\n"),
        edit(size, size, "9\n"),
    ];
    assert_saved(&lines, FileKind::Jsonl, &all);
    for one in all {
        assert_saved(&lines, FileKind::Jsonl, &[one]);
    }
    // Exactly at the border of the parts, and everything goes.
    let even = vec![b'\n'; 2 * 1024 * 1024];
    for one in [
        edit(MIB, 2 * MIB, ""),
        edit(0, MIB, ""),
        edit(0, 2 * MIB, ""),
        edit(2 * MIB, 2 * MIB, "1"),
    ] {
        assert_saved(&even, FileKind::Jsonl, &[one]);
    }
    assert_saved(
        b"",
        FileKind::Jsonl,
        &[edit(0, 0, "1\n"), edit(0, 0, "2\n")],
    );
}

#[test]
fn a_file_without_a_last_line_end() {
    let file = b"1\r\n2\r\n3";
    let after = assert_saved(file, FileKind::Jsonl, &[edit(7, 7, "\r\n4")]);
    assert_eq!(after, b"1\r\n2\r\n3\r\n4");
    let without = assert_saved(file, FileKind::Jsonl, &[edit(4, 7, "")]);
    assert_eq!(without, b"1\r\n2");
}

/// Splices that may stand in a file of so many bytes.
fn some_edits(size: u64, most: usize) -> impl Strategy<Value = Vec<Edit>> {
    let one = (0..=size, 0_u64..60, "[a-c\n]{0,20}", 0_u64..4);
    prop::collection::vec(one, 0..=most).prop_map(move |mut all| {
        all.sort();
        let (mut at, mut edits) = (0, Vec::new());
        for (number, (start, len, text, records)) in all.into_iter().enumerate() {
            let start = start.max(at);
            at = (start + if number % 3 == 0 { 0 } else { len }).min(size);
            let mut one = edit(start, at, &text);
            let places = (0..=text.len() as u64).step_by(7);
            one.records = places
                .take(usize::try_from(records).expect("it is small"))
                .enumerate()
                .map(|(n, place)| {
                    let id = RecordId::Inserted {
                        after: Some(start),
                        sequence: (number * 10 + n) as u64,
                    };
                    (id, place)
                })
                .collect();
            edits.push(one);
        }
        edits
    })
}

/// Where each byte of the old file is in the new one, found out byte by byte.
fn places_by_hand(size: u64, edits: &[Edit]) -> Vec<Option<u64>> {
    let mut places = Vec::new();
    let mut new = 0;
    for Edit { splice, .. } in edits {
        for _ in places.len() as u64..splice.span.start {
            places.push(Some(new));
            new += 1;
        }
        for _ in splice.span.start..splice.span.end {
            places.push(None);
        }
        new += splice.text.len() as u64;
    }
    for _ in places.len() as u64..size {
        places.push(Some(new));
        new += 1;
    }
    // Behind the end there is no byte.
    places.extend([None, None]);
    places
}

#[test]
fn places_are_translated() {
    let file: Vec<u8> = b"0123456789\n".repeat(200_000);
    let size = file.len() as u64;
    let mut edits = vec![edit(5, 8, "x"), edit(8, 8, "in\n"), edit(20, 25, "")];
    edits.extend((1..10_000).map(|n| edit(n * 200, n * 200 + n % 4, "yy\n")));
    for (n, edit) in edits.iter_mut().enumerate() {
        let id = |sequence| RecordId::Inserted {
            after: None,
            sequence,
        };
        edit.records = vec![(id(2 * n as u64), 0), (id(2 * n as u64 + 1), 1)];
    }
    let all = places_by_hand(size, &edits);
    // Every place of the first ones, 100,000 of the others, one of them twice.
    let mut wanted: Vec<u64> = (0..100).chain((100..).step_by(21).take(100_000)).collect();
    wanted.extend([size - 1, size - 1, size, size + 1]);
    let place = Saved::new(&file);
    let written = asked! { edits: edits.clone(), wanted: &wanted }
        .save(&place.path, &place.open())
        .expect("it is saved");
    let by_hand: Vec<Option<u64>> = wanted
        .iter()
        .map(|place| all[usize::try_from(*place).expect("it is small")])
        .collect();
    assert_eq!(by_hand[4..9], [Some(4), None, None, None, Some(9)]);
    assert!(written.places == by_hand, "a place is another one");
    let (mut by_hand, mut moved) = (Vec::new(), 0_i64);
    for edit in &edits {
        let start = i64::try_from(edit.splice.span.start).expect("it is small") + moved;
        for (id, offset) in &edit.records {
            by_hand.push((*id, u64::try_from(start).expect("it is there") + offset));
        }
        moved += edit.splice.text.len() as i64 - edit.splice.span.len() as i64;
    }
    assert!(written.records == by_hand, "a record is at another place");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    /// Save against a simple model in memory (design spec, section 18).
    #[test]
    fn a_save_is_the_model(
        (file, edits) in "[a-c\n]{0,300}".prop_flat_map(|file| {
            let size = file.len() as u64;
            (Just(file), some_edits(size, 8))
        }),
        is_document in any::<bool>(),
    ) {
        let kind = if is_document { FileKind::Json } else { FileKind::Jsonl };
        let place = Saved::new(&file);
        let wanted: Vec<u64> = (0..file.len() as u64 + 2).collect();
        let written = asked! { kind: kind, edits: edits.clone(), wanted: &wanted }
            .save(&place.path, &place.open())
            .expect("it is saved");
        let new = place.read();
        prop_assert_eq!(&new, &model(file.as_bytes(), &edits));
        prop_assert_eq!(&written.places, &places_by_hand(file.len() as u64, &edits));
        let records = edits.iter().flat_map(|edit| &edit.records);
        prop_assert!(written.records.iter().map(|one| one.0).eq(records.map(|one| one.0)));
        prop_assert_eq!(place.names(), ["a.jsonl"]);
    }
}

/// The lines at some numbers, and all chunks.
fn assert_same_index(counted: &Lines, read: &Lines) {
    assert!(counted.progress().done, "nothing has to be read");
    assert_eq!(counted.progress(), read.progress());
    assert_eq!(counted.chunks(), read.chunks());
    for index in 0..read.chunks().known {
        assert_eq!(counted.chunk(index), read.chunk(index));
    }
    let last = read.progress().records;
    for number in (0..60).map(|n| 1 + last * n / 60).chain([last, last + 1]) {
        let query = Query {
            from: Place::Number(number),
            direction: Direction::Forward,
            count: 3,
            inclusive: true,
        };
        let ask = |lines: &Lines| {
            let found = lines.records(&query, &Cancel::new()).expect("it reads");
            (found.records, found.end)
        };
        assert_eq!(ask(counted), ask(read), "number {number}");
    }
}

fn index_of(bytes: Arc<dyn ReadAt>, start: u64) -> Lines {
    let lines = Lines::new(bytes, start, None);
    lines.index(&Cancel::new()).expect("it reads");
    lines
}

#[test]
fn the_lines_are_counted_on_the_way() {
    let mut long = vec![b'x'; 3 * 1024 * 1024];
    long.push(b'\n');
    let mut files = vec![
        Vec::new(),
        b"\xef\xbb\xbf".to_vec(),
        b"\n".to_vec(),
        b"\n\n1".to_vec(),
        long.repeat(4),
        odd_lines(9_000_000),
    ];
    files.push([&files[5][..], &long, &files[5][3..], b"{}"].concat());
    // The last line end at the border of a chunk, and behind it.
    for size in [4 * 1024 * 1024, 4 * 1024 * 1024 + 1] {
        let mut even = vec![b'a'; size];
        even[size - 1] = b'\n';
        files.push(even);
    }
    for file in files {
        let size = file.len() as u64;
        let first = size.min(3);
        let middle = first.max(size / 2);
        let edits = [
            edit(first, first, "{\"new\":1}\n\n"),
            edit(middle, middle, "a\r\nb"),
            edit(size, size, "\n"),
        ];
        for edits in [&edits[..], &[]] {
            let place = Saved::new(&file);
            let written = asked! { edits: edits.to_vec() }
                .save(&place.path, &place.open())
                .expect("it is saved");
            let source: Arc<dyn ReadAt> = Arc::new(written.source);
            let start = first_record_offset(&*source).expect("it is UTF-8");
            let counted = written.lines.expect("they are lines");
            let counted = Lines::counted(source.clone(), start, None, counted);
            assert_same_index(&counted, &index_of(source, start));
        }
    }
}

#[test]
fn counted_lines_of_another_file_are_not_used() {
    let count = |file: &[u8]| {
        let place = Saved::new(file);
        let written = asked! {}.save(&place.path, &place.open());
        let written = written.expect("it is saved");
        written.lines.expect("they are lines")
    };
    let counted = count(b"1\n2\n3\n");
    for (file, start, fits) in [
        (&b"1\n2\n3\n"[..], 0, true),
        (b"1\n2\n3\n4", 0, false),
        (b"1\n2\n3", 0, false),
        (b"1\n2\n3\n", 1, false),
        (b"\xef\xbb\xbf1\n2\n3\n", 3, false),
    ] {
        let lines = Lines::counted(Arc::new(file.to_vec()), start, None, counted.clone());
        assert_eq!(lines.progress().done, fits, "{file:?} from {start}");
        lines.index(&Cancel::new()).expect("it reads");
        assert_same_index(&lines, &index_of(Arc::new(file.to_vec()), start));
    }
}

#[test]
fn the_progress_adds_up() {
    let file = odd_lines(10_000_000);
    let place = Saved::new(&file);
    let mut told = Vec::new();
    let written = asked! {
        edits: vec![edit(3, 3, "1\n")],
        // The caller did not know better.
        size: Some(4_000_000),
        progress: &mut |bytes, all| told.push((bytes, all)),
    }
    .save(&place.path, &place.open())
    .expect("it is saved");
    let size = written.source.size();
    assert!(told.len() > 9, "{told:?}");
    assert!(told.is_sorted_by_key(|(bytes, _)| *bytes), "{told:?}");
    assert!(told.iter().all(|(bytes, all)| bytes <= all), "{told:?}");
    assert_eq!(told[0].1, 4_000_000);
    assert_eq!(told.last(), Some(&(size, size)));
    // Or they thought that there would be more.
    let mut last = (0, 0);
    asked! { size: Some(2 * size), progress: &mut |bytes, all| last = (bytes, all) }
        .save(&place.path, &place.open())
        .expect("it is saved");
    assert_eq!(last, (size, size));
}

#[test]
fn edits_that_cannot_be() {
    let file = b"1\n2\n3\n";
    for (edits, wanted) in [
        (vec![edit(2, 4, ""), edit(3, 5, "")], &[][..]),
        (vec![edit(4, 4, ""), edit(2, 2, "")], &[]),
        (vec![edit(5, 7, "")], &[]),
        (vec![edit(7, 7, "")], &[]),
        (vec![], &[3, 2]),
    ] {
        let place = Saved::new(file);
        let result = asked! { edits: edits, wanted: wanted }.save(&place.path, &place.open());
        assert_eq!(refused(result).code(), ErrorCode::Internal);
        assert_eq!(place.read(), file);
        assert_eq!(place.names(), ["a.jsonl"]);
    }
}

/// Does something before the steps of a save, and counts them.
struct Before<F> {
    act: F,
    steps: Mutex<Vec<SaveStep>>,
}

impl<F: Fn(usize, SaveStep) -> io::Result<()> + Send + Sync> Before<F> {
    /// `act` gets the number of the step, from 0.
    fn each(act: F) -> Self {
        let steps = Mutex::new(Vec::new());
        Self { act, steps }
    }

    fn steps(&self) -> Vec<SaveStep> {
        self.steps.lock().expect("no panic").clone()
    }
}

impl<F: Fn(usize, SaveStep) -> io::Result<()> + Send + Sync> SaveWatch for Before<F> {
    fn before(&self, step: SaveStep) -> io::Result<()> {
        let number = {
            let mut steps = self.steps.lock().expect("no panic");
            steps.push(step);
            steps.len() - 1
        };
        (self.act)(number, step)
    }
}

/// A file of several parts, and a change in the first of them.
fn some_file() -> Vec<u8> {
    odd_lines(3_400_000)
}

fn some_change() -> Vec<Edit> {
    vec![edit(10, 11, "2"), edit(900, 900, "\n{}\n")]
}

/// All steps of a save of [`some_file`] when nothing happens: four of them write.
fn all_steps() -> Vec<SaveStep> {
    let place = Saved::new(some_file());
    let watch = Before::each(|_, _| Ok(()));
    asked! { edits: some_change(), watch: &watch }
        .save(&place.path, &place.open())
        .expect("it is saved");
    watch.steps()
}

/// Everything of a file that a save must leave alone.
fn state_of(path: &Path) -> (Vec<u8>, String) {
    let facts = fs::symlink_metadata(path).expect("it is there");
    #[cfg(unix)]
    let of_unix = {
        use std::os::unix::fs::MetadataExt;
        (facts.ino(), facts.mode(), facts.uid(), facts.nlink())
    };
    #[cfg(not(unix))]
    let of_unix = ();
    let state = format!("{:?} {of_unix:?}", facts.modified().expect("a time"));
    (fs::read(path).expect("it is there"), state)
}

#[test]
fn the_steps_come_in_their_order() {
    let steps = all_steps();
    let kinds: Vec<SaveStep> = steps
        .iter()
        .map(|step| match step {
            SaveStep::Write(_) => SaveStep::Write(0),
            step => *step,
        })
        .collect();
    let mut once = kinds.clone();
    once.dedup();
    assert_eq!(once, SaveStep::ALL);
    assert_eq!(kinds.len(), SaveStep::ALL.len() + 3);
    let written = steps.iter().filter_map(|step| match step {
        SaveStep::Write(bytes) => Some(*bytes),
        _ => None,
    });
    let part = MIB + 4;
    assert!(written.eq([0, part, part + MIB, part + 2 * MIB]));
}

#[test]
fn a_fault_at_any_step_changes_nothing() {
    let file = some_file();
    for (at, step) in all_steps().into_iter().enumerate() {
        if matches!(step, SaveStep::SyncFolder | SaveStep::LookBack) {
            continue;
        }
        for (says, code) in [
            (io::ErrorKind::Other, ErrorCode::WriteFailed),
            (io::ErrorKind::StorageFull, ErrorCode::NoSpace),
        ] {
            let place = Saved::new(&file);
            let before = state_of(&place.path);
            let watch = Before::each(|number, _| {
                if number == at {
                    Err(says.into())
                } else {
                    Ok(())
                }
            });
            let result =
                asked! { edits: some_change(), watch: &watch }.save(&place.path, &place.open());
            let looks = matches!(
                step,
                SaveStep::Compare | SaveStep::Allow | SaveStep::CompareAgain | SaveStep::LastLook
            );
            let code = if looks { ErrorCode::ReadFailed } else { code };
            assert_eq!(refused(result).code(), code, "{step:?}");
            assert!(state_of(&place.path) == before, "{step:?}");
            assert_eq!(place.names(), ["a.jsonl"], "{step:?}");
            // Nothing after it was begun.
            assert_eq!(watch.steps().len(), at + 1, "{step:?}");
        }
    }
}

#[test]
fn a_fault_after_the_rename_is_no_fault() {
    let file = some_file();
    for bad in [SaveStep::SyncFolder, SaveStep::LookBack] {
        let place = Saved::new(&file);
        let watch = Before::each(|_, step| {
            if step == bad {
                Err(io::ErrorKind::Other.into())
            } else {
                Ok(())
            }
        });
        let written = asked! { edits: some_change(), watch: &watch }
            .save(&place.path, &place.open())
            .expect("it is saved");
        assert!(!written.is_late);
        assert!(place.read() == model(&file, &some_change()));
        assert_eq!(place.names(), ["a.jsonl"]);
        assert_eq!(watch.steps().last(), Some(&SaveStep::LookBack));
    }
}

#[test]
fn a_cancel_at_any_step_changes_nothing() {
    let file = some_file();
    for (at, step) in all_steps().into_iter().enumerate() {
        let place = Saved::new(&file);
        let before = state_of(&place.path);
        let cancel = Cancel::new();
        let watch = Before::each(|number, _| {
            if number == at {
                cancel.cancel();
            }
            Ok(())
        });
        let is_asked = AtomicBool::new(false);
        let result = asked! {
            edits: some_change(),
            watch: &watch,
            cancel: cancel.clone(),
            last_moment: &mut || {
                is_asked.store(true, Ordering::Relaxed);
                Ok(())
            },
        }
        .save(&place.path, &place.open());
        let is_heard = !matches!(
            step,
            SaveStep::LastLook | SaveStep::Rename | SaveStep::SyncFolder | SaveStep::LookBack
        );
        if is_heard {
            assert_eq!(refused(result).code(), ErrorCode::Cancelled, "{step:?}");
            assert!(state_of(&place.path) == before, "{step:?}");
            // Nothing after it was begun.
            assert_eq!(watch.steps().len(), at + 1, "{step:?}");
            assert!(!is_asked.into_inner());
        } else {
            result.expect("it is saved");
            assert!(place.read() == model(&file, &some_change()));
        }
        assert_eq!(place.names(), ["a.jsonl"], "{step:?}");
    }
}

/// Nothing is written then, and it still takes long.
#[test]
fn a_cancel_while_deleted_records_are_read() {
    let file = some_file();
    let place = Saved::new(&file);
    let cancel = Cancel::new();
    let writes = AtomicUsize::new(0);
    let watch = Before::each(|_, step| {
        let is_write = step == SaveStep::Write(0);
        if is_write && writes.fetch_add(1, Ordering::Relaxed) == 1 {
            cancel.cancel();
        }
        Ok(())
    });
    let all = vec![edit(0, file.len() as u64, "")];
    let result = asked! { edits: all, watch: &watch, cancel: cancel.clone() }
        .save(&place.path, &place.open());
    assert_eq!(refused(result).code(), ErrorCode::Cancelled);
    assert_eq!(watch.steps().last(), Some(&SaveStep::Write(0)));
    assert_eq!(writes.into_inner(), 2);
}

#[test]
fn a_refusal_at_the_last_moment() {
    let file = some_file();
    let place = Saved::new(&file);
    let before = state_of(&place.path);
    let mut refuse = || Err(Error::ContainerGone);
    let result =
        asked! { edits: some_change(), last_moment: &mut refuse }.save(&place.path, &place.open());
    assert_eq!(refused(result).code(), ErrorCode::ContainerGone);
    assert!(state_of(&place.path) == before);
    assert_eq!(place.names(), ["a.jsonl"]);

    // Whoever stops it while it waits there is heard, too.
    let cancel = Cancel::new();
    let mut stop = || {
        cancel.cancel();
        Ok(())
    };
    let result =
        asked! { last_moment: &mut stop, cancel: cancel.clone() }.save(&place.path, &place.open());
    assert_eq!(refused(result).code(), ErrorCode::Cancelled);
    assert!(state_of(&place.path) == before);
    assert_eq!(place.names(), ["a.jsonl"]);
}

#[test]
fn a_panic_leaves_nothing() {
    let place = Saved::new(some_file());
    let before = state_of(&place.path);
    let source = place.open();
    let saved = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        asked! { progress: &mut |bytes, _| assert!(bytes < 2 * MIB, "a fault in the caller") }
            .save(&place.path, &source)
            .map(drop)
    }));
    saved.expect_err("it panics");
    assert!(state_of(&place.path) == before);
    assert_eq!(place.names(), ["a.jsonl"]);
}

/// A file system of its own, for as long as this lives.
#[cfg(target_os = "linux")]
struct Mounted {
    at: PathBuf,
}

#[cfg(target_os = "linux")]
impl Mounted {
    /// `None` when this user may mount nothing.
    fn new(kind: &str, options: &str, at: &Path) -> Option<Self> {
        let mounted = std::process::Command::new("mount")
            .args(["-t", kind, "-o", options, kind])
            .arg(at)
            .output();
        match mounted {
            Ok(done) if done.status.success() => Some(Self { at: at.to_owned() }),
            other => {
                eprintln!("left out: no {kind} can be mounted: {other:?}");
                None
            }
        }
    }
}

#[cfg(target_os = "linux")]
impl Drop for Mounted {
    fn drop(&mut self) {
        let _ = std::process::Command::new("umount").arg(&self.at).status();
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_real_full_disk() {
    let folder = tempfile::tempdir().expect("a folder");
    let Some(disk) = Mounted::new("tmpfs", "size=8m", folder.path()) else {
        return;
    };
    let path = disk.at.join("a.jsonl");
    let file = odd_lines(5_000_000);
    fs::write(&path, &file).expect("it is written");
    let before = state_of(&path);
    let source = SourceFile::open(&path).expect("it opens");
    // Said before anything is written, when the caller knows the size.
    let result = asked! { edits: some_change() }.save(&path, &source);
    assert!(matches!(refused(result), Error::TooLittleSpace { .. }));
    // And found while it writes, when not.
    let result = asked! { edits: some_change(), size: Some(9) }.save(&path, &source);
    assert!(matches!(refused(result), Error::NoSpace { .. }));
    assert!(state_of(&path) == before);
    assert_eq!(names_in(&disk.at), ["a.jsonl"]);
}

/// A disk with so much room.
struct Room(u64);

impl SaveWatch for Room {
    fn before(&self, step: SaveStep) -> io::Result<()> {
        assert!(
            self.0 >= 100 || SaveStep::ALL[..4].contains(&step),
            "{step:?} is not begun"
        );
        Ok(())
    }

    fn free_space(&self) -> Option<u64> {
        Some(self.0)
    }
}

#[test]
fn too_little_room_is_told_before() {
    let place = Saved::new("1\n");
    let source = place.open();
    let result = asked! { size: Some(100), watch: &Room(99) }.save(&place.path, &source);
    match refused(result) {
        Error::TooLittleSpace { needed, free } => assert_eq!((needed, free), (100, 99)),
        other => panic!("{other:?}"),
    }
    let result =
        asked! { size: Some(100), watch: &Room(99) }.save_as(&place.at("b.jsonl"), false, &source);
    assert_eq!(refused(result).code(), ErrorCode::NoSpace);
    assert_eq!(place.names(), ["a.jsonl"]);
    asked! { size: Some(100), watch: &Room(100) }
        .save(&place.path, &source)
        .expect("it is saved");
}

// ------------------------------------------- the file changes while it is saved

/// Eight bytes in the middle, far from both ends.
const QUIET: u64 = 1_700_000;

/// Writes other bytes of the same length into the file, by the name that it has.
fn overwrite(path: &Path, at: u64, is_quiet: bool) {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .expect("it opens");
    let time = file.metadata().and_then(|facts| facts.modified());
    io::Seek::seek(&mut file, io::SeekFrom::Start(at)).expect("it goes there");
    file.write_all(b"12345678").expect("it is written");
    if is_quiet {
        file.set_modified(time.expect("a time")).expect("a time");
    }
}

fn append(path: &Path, text: &str) {
    let file = OpenOptions::new().append(true).open(path);
    let written = file.expect("it opens").write_all(text.as_bytes());
    written.expect("it is written");
}

/// Whether a step comes before the last look at the old file.
fn is_looked_at_later(step: SaveStep) -> bool {
    !matches!(
        step,
        SaveStep::Rename | SaveStep::SyncFolder | SaveStep::LookBack
    )
}

/// A known fault, and no rule: on Windows nothing but size, time and the ends tells of a
/// change, because the number of a file and the time of its entry can be had there with
/// `unsafe` code alone (see `Facts`). So a save goes over a change whose time was put back.
/// Such a round runs there all the same, and whoever mends this takes the function away.
fn is_missed_on_windows<T>(is_quiet: bool, result: &Result<T, Error>) -> bool {
    cfg!(windows) && is_quiet && result.is_ok()
}

/// Whether a change before this step can look like none, because the file system keeps whole
/// seconds and the file was made in the same one, or because the clock of Windows moves only
/// every 16 milliseconds. Nothing is copied yet, so the change must
/// then be in the new file.
fn can_look_like_none(path: &Path, step: Option<SaveStep>) -> bool {
    let time = fs::metadata(path).and_then(|facts| facts.modified());
    let time = time.map(|time| time.duration_since(std::time::UNIX_EPOCH));
    let is_early = step.is_none_or(|step| SaveStep::ALL[..4].contains(&step));
    is_early && matches!(time, Ok(Ok(time)) if cfg!(windows) || time.subsec_nanos() == 0)
}

#[test]
fn a_change_in_place_is_found() {
    let file = some_file();
    for (at, step) in all_steps().into_iter().enumerate() {
        for is_quiet in [false, true] {
            if !is_looked_at_later(step) || (is_quiet && step == SaveStep::Compare) {
                // Nobody can know of a quiet change before the first look: see
                // `a_quiet_change_before_the_save`.
                continue;
            }
            let place = Saved::new(&file);
            let watch = Before::each(|number, _| {
                if number == at {
                    overwrite(&place.path, QUIET, is_quiet);
                }
                Ok(())
            });
            for may_grow in [false, true] {
                fs::write(&place.path, &file).expect("it is written");
                watch.steps.lock().expect("no panic").clear();
                let result = asked! { edits: some_change(), watch: &watch, may_grow: may_grow }
                    .save(&place.path, &place.open());
                let mut theirs = file.clone();
                theirs[1_700_000..1_700_008].copy_from_slice(b"12345678");
                if result.is_ok() && can_look_like_none(&place.path, Some(step)) {
                    assert!(place.read() == model(&theirs, &some_change()), "{step:?}");
                    continue;
                }
                if is_missed_on_windows(is_quiet, &result) {
                    continue;
                }
                let error = refused(result);
                assert_eq!(error.code(), ErrorCode::Changed, "{step:?} {is_quiet}");
                assert!(place.read() == theirs, "{step:?}");
                assert_eq!(place.names(), ["a.jsonl"], "{step:?}");
            }
        }
    }
}

#[test]
fn a_change_while_the_last_moment_waits() {
    let file = some_file();
    let place = Saved::new(&file);
    let source = place.open();
    for is_quiet in [false, true] {
        fs::write(&place.path, &file).expect("it is written");
        let source = place.open();
        let result = asked! {
            edits: some_change(),
            may_grow: true,
            last_moment: &mut || {
                overwrite(&place.path, QUIET, is_quiet);
                Ok(())
            },
        }
        .save(&place.path, &source);
        if is_missed_on_windows(is_quiet, &result) {
            continue;
        }
        assert_eq!(refused(result).code(), ErrorCode::Changed);
        assert_eq!(&place.read()[1_700_000..1_700_008], b"12345678");
        assert_eq!(place.names(), ["a.jsonl"]);
    }
    drop(source);
    fs::write(&place.path, &file).expect("it is written");
    let written = asked! {
        edits: some_change(),
        may_grow: true,
        last_moment: &mut || {
            append(&place.path, "{\"late\":1}\n");
            Ok(())
        },
    }
    .save(&place.path, &place.open())
    .expect("it has only grown");
    let whole = [&file[..], b"{\"late\":1}\n"].concat();
    assert!(place.read() == model(&whole, &some_change()));
    assert_eq!(written.last_look.size, whole.len() as u64);
    assert_eq!(written.source.identity(), place.open().identity());
    assert!(!written.is_late);
    let lines = written.lines.expect("they are lines");
    let source: Arc<dyn ReadAt> = Arc::new(written.source);
    let counted = Lines::counted(source.clone(), 3, None, lines);
    assert_same_index(&counted, &index_of(source, 3));
}

#[test]
fn a_quiet_change_before_the_save() {
    let file = some_file();
    let at = QUIET + 3;
    for grows in [false, true] {
        for is_at_the_change in [false, true] {
            let place = Saved::new(&file);
            let source = place.open();
            let changes = [seen_edit(&file, at, at + 1, "x")];
            overwrite(
                &place.path,
                if is_at_the_change {
                    QUIET
                } else {
                    QUIET - 100_000
                },
                true,
            );
            if grows {
                append(&place.path, "{}\n");
            }
            let theirs = place.read();
            let result =
                asked! { edits: changes.to_vec(), may_grow: true }.save(&place.path, &source);
            if is_at_the_change {
                assert_eq!(refused(result).code(), ErrorCode::Changed);
                assert!(place.read() == theirs);
            } else {
                result.expect("it is saved");
                assert!(place.read() == model(&theirs, &changes));
            }
            assert_eq!(place.names(), ["a.jsonl"]);
        }
    }
}

#[test]
fn another_file_takes_the_name() {
    let file = some_file();
    let mut same_ends = file.clone();
    same_ends[2_000_000] ^= 1;
    for theirs in [&b"theirs\n"[..], &same_ends] {
        for (at, step) in all_steps().into_iter().enumerate() {
            if !is_looked_at_later(step) {
                continue;
            }
            let place = Saved::new(&file);
            let source = place.open();
            let other = place.at("other");
            fs::write(&other, theirs).expect("it is written");
            let time = source.identity().modified;
            let other_file = OpenOptions::new().write(true).open(&other);
            let timed = other_file.and_then(|file| file.set_modified(time));
            timed.expect("a time");
            // At the first step it was there before the save.
            let watch = Before::each(|number, _| {
                if number == at {
                    fs::rename(&other, &place.path)?;
                }
                Ok(())
            });
            let result = asked! { edits: some_change(), watch: &watch, may_grow: true }
                .save(&place.path, &source);
            if is_missed_on_windows(theirs.len() == file.len(), &result) {
                continue;
            }
            assert_eq!(refused(result).code(), ErrorCode::Changed, "{step:?}");
            assert!(place.read() == theirs, "{step:?}");
            assert_eq!(place.names(), ["a.jsonl"], "{step:?}");
        }
    }
}

#[test]
fn a_change_and_a_line_during_the_save() {
    let file = some_file();
    let place = Saved::new(&file);
    let watch = Before::each(|_, step| {
        // The first part is copied by now.
        if matches!(step, SaveStep::Write(bytes) if (MIB..2 * MIB).contains(&bytes)) {
            overwrite(&place.path, 500_000, false);
            append(&place.path, "{}\n");
        }
        Ok(())
    });
    let result = asked! { edits: some_change(), watch: &watch, may_grow: true }
        .save(&place.path, &place.open());
    assert_eq!(refused(result).code(), ErrorCode::Changed);
    assert_eq!(&place.read()[500_000..500_008], b"12345678");
    assert_eq!(place.names(), ["a.jsonl"]);
}

#[test]
fn a_line_and_later_a_quiet_change() {
    let file = some_file();
    // When the byte is changed: in the last moment, or when so many parts are read a
    // second time.
    for during in [None, Some(0), Some(3)] {
        for at in [500_000, 3_000_000] {
            let place = Saved::new(&file);
            let watch = Before::each(|_, step| {
                if step == SaveStep::Write(0) {
                    append(&place.path, "{}\n");
                }
                Ok(())
            });
            // The second reading tells the same number again and again.
            let (mut last, mut again) = (0, 0);
            let result = asked! {
                edits: some_change(),
                watch: &watch,
                may_grow: true,
                progress: &mut |bytes, _| {
                    if bytes == last {
                        if Some(again) == during {
                            overwrite(&place.path, at, true);
                        }
                        again += 1;
                    }
                    last = bytes;
                },
                last_moment: &mut || {
                    if during.is_none() {
                        overwrite(&place.path, at, true);
                    }
                    Ok(())
                },
            }
            .save(&place.path, &place.open());
            if is_missed_on_windows(true, &result) {
                continue;
            }
            assert_eq!(
                refused(result).code(),
                ErrorCode::Changed,
                "{during:?} {at}"
            );
            let at = usize::try_from(at).expect("it is small");
            assert_eq!(&place.read()[at..at + 8], b"12345678");
            assert_eq!(place.names(), ["a.jsonl"]);
        }
    }
}

/// The line excuses the time, and there is no time to read all again before the rename. So
/// it is done after it, and told.
#[test]
fn a_change_and_a_line_at_the_last_moment() {
    let file = some_file();
    for changes in [false, true] {
        let place = Saved::new(&file);
        let written = asked! {
            edits: some_change(),
            may_grow: true,
            last_moment: &mut || {
                if changes {
                    overwrite(&place.path, 500_000, true);
                }
                append(&place.path, "{}\n");
                Ok(())
            },
        }
        .save(&place.path, &place.open())
        .expect("it has grown");
        assert_eq!(written.is_late, changes);
        let whole = [&file[..], b"{}\n"].concat();
        assert!(place.read() == model(&whole, &some_change()));
    }
}

/// The rounds are over, and the file has grown once more. What comes then without a line
/// is still found.
#[test]
fn growth_excuses_nothing_that_comes_later() {
    let place = Saved::new(some_file());
    let watch = Before::each(|_, step| {
        if step == SaveStep::CompareAgain {
            append(&place.path, "{}\n");
        }
        Ok(())
    });
    let result = asked! {
        edits: some_change(),
        watch: &watch,
        may_grow: true,
        last_moment: &mut || {
            overwrite(&place.path, QUIET, true);
            Ok(())
        },
    }
    .save(&place.path, &place.open());
    if is_missed_on_windows(true, &result) {
        return;
    }
    assert_eq!(refused(result).code(), ErrorCode::Changed);
    let looks = watch.steps();
    let looks = looks.iter().filter(|step| **step == SaveStep::CompareAgain);
    assert_eq!(looks.count(), 11);
    assert_eq!(place.names(), ["a.jsonl"]);
}

/// A second reading takes as long as the first one, so it can be stopped, too.
#[test]
fn a_cancel_while_all_is_read_again() {
    let place = Saved::new(some_file());
    let watch = Before::each(|_, step| {
        if step == SaveStep::Write(0) {
            append(&place.path, "{}\n");
        }
        Ok(())
    });
    let cancel = Cancel::new();
    let (mut last, mut again) = (0, 0);
    let result = asked! {
        watch: &watch,
        may_grow: true,
        cancel: cancel.clone(),
        progress: &mut |bytes, _| {
            again += usize::from(bytes == last);
            last = bytes;
            if again == 1 {
                cancel.cancel();
            }
        },
        last_moment: &mut || panic!("it goes on"),
    }
    .save(&place.path, &place.open());
    assert_eq!(refused(result).code(), ErrorCode::Cancelled);
    assert_eq!(again, 1);
}

/// Appends lines without a rest to the file that it has opened, until it is dropped.
struct Writer {
    ends: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Writer {
    fn start(path: &Path) -> Self {
        let file = OpenOptions::new().append(true).open(path);
        let mut file = file.expect("it opens");
        let ends = Arc::new(AtomicBool::new(false));
        let told = Arc::clone(&ends);
        let thread = std::thread::spawn(move || {
            // Not for ever, also when the test hangs: a disk is not endless.
            for number in 0..20_000_000_u64 {
                if told.load(Ordering::Relaxed) {
                    return;
                }
                let line = format!("{{\"n\":{number}}}\n");
                file.write_all(line.as_bytes()).expect("it is written");
            }
        });
        let thread = Some(thread);
        Self { ends, thread }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.ends.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A folder in memory, if there is one: many saves each wait for the disk.
fn quick_folder() -> TempDir {
    tempfile::tempdir_in("/dev/shm")
        .or_else(|_| tempfile::tempdir())
        .expect("a folder")
}

#[test]
fn the_last_moment_comes_once() {
    let place = Saved::within(quick_folder(), some_file());
    let source = place.open();
    let watch = Before::each(|_, _| Ok(()));
    let calls = AtomicUsize::new(0);
    let writer = Writer::start(&place.path);
    let written = asked! {
        edits: some_change(),
        may_grow: true,
        watch: &watch,
        last_moment: &mut || {
            calls.fetch_add(1, Ordering::Relaxed);
            Ok(())
        },
    }
    .save(&place.path, &source);
    drop(writer);
    written.expect("it has only grown");
    assert_eq!(calls.into_inner(), 1);
    let looks = watch.steps();
    let looks = looks.iter().filter(|step| **step == SaveStep::CompareAgain);
    // The first one, and one after each of the ten rounds.
    assert!((2..=11).contains(&looks.count()));
}

#[test]
fn a_log_that_grows_is_not_changed() {
    let file = odd_lines(2_000_000);
    let place = Saved::within(quick_folder(), "");
    // Half a second each without optimization. What they meet by chance, a test beside the code
    // does on purpose: `a_time_that_moves_before_the_size`.
    let rounds = if cfg!(debug_assertions) { 20 } else { 400 };
    for round in 0..rounds {
        fs::remove_file(&place.path).expect("it is there");
        fs::write(&place.path, &file).expect("it is written");
        let source = place.open();
        let mut old = File::open(&place.path).expect("it opens");
        let writer = Writer::start(&place.path);
        let written = asked! { edits: some_change(), may_grow: true }
            .save(&place.path, &source)
            .unwrap_or_else(|error| panic!("round {round}: {error}"));
        drop(writer);
        // Exactly the start of the old one.
        let size = Span::new(0, written.last_look.size).range().len();
        let mut start = vec![0; size];
        io::Read::read_exact(&mut old, &mut start).expect("it has only grown");
        assert!(size >= file.len());
        assert!(
            place.read() == model(&start, &some_change()),
            "round {round}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_changed_right_is_no_change() {
    use std::os::unix::fs::PermissionsExt;

    let mode = |path: &Path| fs::metadata(path).expect("a file").permissions().mode() & 0o777;
    let set = |path: &Path, mode| fs::set_permissions(path, fs::Permissions::from_mode(mode));
    let file = some_file();
    let place = Saved::new(&file);
    let source = place.open();
    set(&place.path, 0o640).expect("a mode");
    asked! { edits: some_change() }
        .save(&place.path, &source)
        .expect("it was changed before the save");
    assert_eq!(mode(&place.path), 0o640);

    for (at, step) in all_steps().into_iter().enumerate() {
        if !is_looked_at_later(step) || step == SaveStep::Compare {
            continue;
        }
        let place = Saved::new(&file);
        let source = place.open();
        let watch = Before::each(|number, _| {
            if number == at {
                set(&place.path, 0o604)?;
            }
            Ok(())
        });
        let result = asked! { edits: some_change(), watch: &watch }.save(&place.path, &source);
        if result.is_ok() && can_look_like_none(&place.path, Some(step)) {
            assert_eq!(mode(&place.path), 0o604, "{step:?}");
            continue;
        }
        assert_eq!(refused(result).code(), ErrorCode::Changed, "{step:?}");
        assert!(place.read() == file);
        asked! { edits: some_change() }
            .save(&place.path, &source)
            .expect("the next one goes through");
        assert_eq!(mode(&place.path), 0o604);
        assert_eq!(place.names(), ["a.jsonl"]);
    }
}

#[test]
fn what_is_written_too_late_is_told() {
    let file = some_file();
    let line = "{\"late\":1}\n";
    for step in [
        SaveStep::Write(0),
        SaveStep::Rename,
        SaveStep::LookBack,
        SaveStep::Compare,
    ] {
        let place = Saved::new(&file);
        let source = place.open();
        // The handle of another program, which knows nothing of the rename.
        let theirs = OpenOptions::new().append(true).open(&place.path);
        let theirs = Mutex::new(theirs.expect("it opens"));
        let write = || {
            let mut theirs = theirs.lock().expect("no panic");
            theirs.write_all(line.as_bytes()).expect("it is written");
        };
        let is_last_look = AtomicBool::new(false);
        let watch = Before::each(|_, now| {
            if now == SaveStep::LastLook {
                is_last_look.store(true, Ordering::Relaxed);
            }
            let is_now = match step {
                // While the lines of the last look are copied.
                SaveStep::Write(_) => {
                    matches!(now, SaveStep::Write(_)) && is_last_look.load(Ordering::Relaxed)
                }
                SaveStep::Compare => false,
                step => step == now,
            };
            if is_now {
                write();
            }
            Ok(())
        });
        let written = asked! {
            may_grow: true,
            watch: &watch,
            last_moment: &mut || {
                if matches!(step, SaveStep::Write(_)) {
                    write();
                }
                Ok(())
            },
        }
        .save(&place.path, &source)
        .expect("it is saved");
        let mut new = file.clone();
        if matches!(step, SaveStep::Write(_)) {
            new.extend(line.as_bytes());
        }
        assert!(place.read() == new, "{step:?}");
        assert_eq!(written.last_look.size, new.len() as u64);
        let now = || LastLook::at(&source).expect("it is open");
        if step == SaveStep::Compare {
            // Long after the save.
            assert!(!written.is_late);
            assert_eq!(now(), written.last_look);
            write();
        } else {
            assert!(written.is_late, "{step:?}");
        }
        assert_ne!(now(), written.last_look, "{step:?}");
    }
}

#[test]
fn the_file_is_cut() {
    let file = some_file();
    for (at, step) in all_steps().into_iter().enumerate() {
        if !is_looked_at_later(step) {
            continue;
        }
        let place = Saved::new(&file);
        let watch = Before::each(|number, _| {
            if number == at {
                let old = OpenOptions::new().write(true).open(&place.path)?;
                old.set_len(1_700_000)?;
            }
            Ok(())
        });
        let result = asked! { edits: some_change(), watch: &watch, may_grow: true }
            .save(&place.path, &place.open());
        assert_eq!(refused(result).code(), ErrorCode::Changed, "{step:?}");
        assert!(place.read() == file[..1_700_000], "{step:?}");
        assert_eq!(place.names(), ["a.jsonl"], "{step:?}");
    }
}

#[test]
fn the_file_grows() {
    let file = some_file();
    let size = file.len() as u64;
    let line = "{\"more\":1}\n";
    let mut edits = some_change();
    edits.push(edit(size, size, "{\"new\":1}\n"));
    for (at, step) in all_steps().into_iter().enumerate() {
        for (kind, may_grow) in [
            (FileKind::Jsonl, true),
            (FileKind::Jsonl, false),
            (FileKind::Json, true),
        ] {
            let place = Saved::new(&file);
            let source = place.open();
            let old = Mutex::new(OpenOptions::new().append(true).open(&place.path));
            let watch = Before::each(|number, _| {
                if number == at {
                    let mut old = old.lock().expect("no panic");
                    let old = old.as_mut().expect("it opens");
                    old.write_all(line.as_bytes())?;
                }
                Ok(())
            });
            let result = asked! {
                kind: kind,
                edits: edits.clone(),
                watch: &watch,
                may_grow: may_grow,
                wanted: &[size],
            }
            .save(&place.path, &source);
            assert_eq!(place.names(), ["a.jsonl"], "{step:?}");
            let grown = [&file[..], line.as_bytes()].concat();
            if !is_looked_at_later(step) {
                let written = result.expect("it is saved");
                assert!(place.read() == model(&file, &edits), "{step:?}");
                assert!(written.is_late, "{step:?}");
                assert_eq!(written.places, [None]);
            } else if may_grow && kind == FileKind::Jsonl {
                let written = result.unwrap_or_else(|error| panic!("{step:?}: {error}"));
                let new = place.read();
                // Only growth after the copying began needs a second look.
                let looks = watch.steps();
                let looks = looks.iter().filter(|step| **step == SaveStep::CompareAgain);
                let is_early = SaveStep::ALL[..4].contains(&step);
                let is_last = step == SaveStep::LastLook;
                assert_eq!(
                    looks.count(),
                    2 - usize::from(is_early || is_last),
                    "{step:?}"
                );
                assert!(new == model(&grown, &edits), "{step:?}");
                assert_eq!(written.places, [Some(new.len() as u64 - line.len() as u64)]);
                assert_eq!(written.last_look.size, grown.len() as u64);
                assert_eq!(written.source.identity(), place.open().identity());
            } else {
                assert_eq!(refused(result).code(), ErrorCode::Changed, "{step:?}");
                assert!(place.read() == grown, "{step:?}");
            }
        }
    }
}

/// A record without a line end at the end of a file goes on with the next bytes.
#[test]
fn a_last_record_that_goes_on() {
    let is_saved = |file: &str, change: Edit| {
        let place = Saved::new(file);
        let source = place.open();
        append(&place.path, "5\n{}\n");
        let theirs = place.read();
        let result =
            asked! { edits: vec![change.clone()], may_grow: true }.save(&place.path, &source);
        match result {
            Ok(_) => {
                assert_eq!(place.read(), model(&theirs, &[change]));
                true
            }
            Err(error) => {
                assert_eq!(error.code(), ErrorCode::Changed);
                assert_eq!(place.read(), theirs);
                false
            }
        }
    };
    let file = "1\n23\n45";
    // The last one is edited, deleted, replaced, has one behind it, or is joined.
    for change in [
        edit(5, 6, "9"),
        edit(4, 7, ""),
        edit(5, 7, "\"x\""),
        edit(7, 7, "\n6"),
        edit(4, 5, ""),
        edit(4, 5, "0"),
        edit(5, 6, ""),
        edit(5, 6, "9\n"),
    ] {
        assert!(!is_saved(file, change.clone()), "{change:?}");
    }
    // Others are.
    for change in [
        edit(0, 1, "9"),
        edit(3, 3, "9"),
        edit(2, 5, ""),
        edit(2, 5, "7\n"),
        edit(5, 5, "6\n"),
    ] {
        assert!(is_saved(file, change.clone()), "{change:?}");
    }
    // With a line end the last record is whole.
    for change in [edit(5, 6, "9"), edit(8, 8, "6\n"), edit(5, 8, "")] {
        assert!(is_saved("1\n23\n45\n", change.clone()), "{change:?}");
    }
    assert!(is_saved("", edit(0, 0, "0\n")));
    // All lines behind a byte-order mark go.
    assert!(is_saved("\u{feff}1\n", edit(3, 5, "")));
}

#[test]
fn the_name_is_taken_away() {
    let file = some_file();
    for (at, step) in all_steps().into_iter().enumerate() {
        if !is_looked_at_later(step) {
            continue;
        }
        let place = Saved::new(&file);
        let watch = Before::each(|number, _| {
            if number == at {
                fs::remove_file(&place.path)?;
            }
            Ok(())
        });
        let result = asked! { edits: some_change(), watch: &watch, may_grow: true }
            .save(&place.path, &place.open());
        assert_eq!(refused(result).code(), ErrorCode::Changed, "{step:?}");
        assert!(place.names().is_empty(), "{step:?}: {:?}", place.names());
    }
}

/// Windows deletes no file that is still written.
#[cfg(unix)]
#[test]
fn somebody_takes_the_temporary_name() {
    let file = some_file();
    let size = model(&file, &some_change()).len();
    let steps = all_steps();
    let first = steps.iter().position(|step| *step == SaveStep::Write(0));
    let first = first.expect("it writes");
    for (at, step) in steps.into_iter().enumerate().skip(first) {
        if matches!(step, SaveStep::SyncFolder | SaveStep::LookBack) {
            continue;
        }
        // Also one of the right size.
        for theirs in [b"theirs".to_vec(), vec![b'x'; size]] {
            let place = Saved::new(&file);
            let before = state_of(&place.path);
            let planted = Mutex::new(None);
            let watch = Before::each(|number, _| {
                if number == at {
                    let mut names = place.names();
                    names.retain(|name| name.ends_with(".tmp"));
                    let temporary = place.at(&names[0]);
                    fs::remove_file(&temporary)?;
                    fs::write(&temporary, &theirs)?;
                    *planted.lock().expect("no panic") = Some(temporary);
                }
                Ok(())
            });
            let result =
                asked! { edits: some_change(), watch: &watch }.save(&place.path, &place.open());
            assert_eq!(refused(result).code(), ErrorCode::WriteFailed, "{step:?}");
            assert!(state_of(&place.path) == before, "{step:?}");
            // Found at once, and not only when it is to get its name.
            if matches!(step, SaveStep::Sync | SaveStep::Reopen) {
                assert_eq!(watch.steps().last(), Some(&SaveStep::Reopen));
            }
            let planted = planted.lock().expect("no panic").take();
            let planted = planted.expect("it was planted");
            assert!(fs::read(planted).expect("it stays") == theirs, "{step:?}");
            assert_eq!(place.names().len(), 2);
        }
    }
}

/// It leads to the new file, but it is not the new file: a rename would move the link.
#[cfg(unix)]
#[test]
fn a_link_takes_the_temporary_name() {
    let place = Saved::new("1\n");
    let watch = Before::each(|_, step| {
        if step == SaveStep::Reopen {
            let mut names = place.names();
            names.retain(|name| name.ends_with(".tmp"));
            fs::rename(place.at(&names[0]), place.at("moved"))?;
            std::os::unix::fs::symlink("moved", place.at(&names[0]))?;
        }
        Ok(())
    });
    let result = asked! { watch: &watch }.save(&place.path, &place.open());
    assert_eq!(refused(result).code(), ErrorCode::WriteFailed);
    assert_eq!(watch.steps().last(), Some(&SaveStep::Rename));
    assert_eq!(place.read(), b"1\n");
}

/// In a container the file can lie in a layer that is only read. The first program that
/// opens it for writing makes a copy of it in the upper one.
#[cfg(target_os = "linux")]
#[test]
fn a_file_of_a_lower_layer() {
    let folder = tempfile::tempdir().expect("a folder");
    let [lower, upper, work, merged] = ["lower", "upper", "work", "merged"].map(|name| {
        let path = folder.path().join(name);
        fs::create_dir(&path).expect("a folder");
        path
    });
    let file = some_file();
    fs::write(lower.join("a.jsonl"), &file).expect("it is written");
    let options = format!(
        "lowerdir={},upperdir={},workdir={}",
        lower.display(),
        upper.display(),
        work.display()
    );
    let Some(disk) = Mounted::new("overlay", &options, &merged) else {
        return;
    };
    let path = disk.at.join("a.jsonl");
    let source = SourceFile::open(&path).expect("it opens");
    asked! { edits: some_change() }
        .save(&path, &source)
        .expect("it is saved");
    assert!(fs::read(&path).expect("a file") == model(&file, &some_change()));
    assert!(fs::read(lower.join("a.jsonl")).expect("a file") == file);
    assert_eq!(names_in(&disk.at), ["a.jsonl"]);
}

// ------------------------------------------------------- links, rights, Save as

/// The sentence of a refusal to save in place.
fn sentence(result: Result<Written, Error>) -> String {
    let error = refused(result);
    assert_eq!(error.code(), ErrorCode::CannotReplace, "{error}");
    error.to_string()
}

#[cfg(unix)]
#[test]
fn a_link_stays_a_link() {
    let place = Saved::new("1\n");
    let elsewhere = tempfile::tempdir().expect("a folder");
    let link = elsewhere.path().join("link.jsonl");
    std::os::unix::fs::symlink(&place.path, &link).expect("a link");
    let path = fs::canonicalize(&link).expect("it leads there");
    let watch = Before::each(|_, step| {
        if step == SaveStep::Reopen {
            assert_eq!(place.names().len(), 2);
            assert_eq!(names_in(elsewhere.path()), ["link.jsonl"]);
        }
        Ok(())
    });
    let source = SourceFile::open(&link).expect("it opens");
    asked! { edits: vec![edit(0, 1, "2")], watch: &watch }
        .save(&path, &source)
        .expect("it is saved");
    assert_eq!(fs::read_link(&link).expect("a link"), place.path);
    assert_eq!(fs::read(&link).expect("a file"), b"2\n");

    // The link itself is never replaced, also when the caller has not followed it.
    let source = SourceFile::open(&link).expect("it opens");
    let result = asked! {}.save(&link, &source);
    assert_eq!(refused(result).code(), ErrorCode::Changed);
    assert_eq!(fs::read_link(&link).expect("a link"), place.path);
    assert_eq!(names_in(elsewhere.path()), ["link.jsonl"]);
}

#[cfg(unix)]
#[test]
fn two_names_are_refused() {
    let place = Saved::new("1\n");
    fs::hard_link(&place.path, place.at("other")).expect("a second name");
    // It is ours, and no name of this file.
    let left = ".a.jsonl.bigjson-0123456789abcdef.tmp";
    fs::write(place.at(left), "left").expect("it is written");
    let before = state_of(&place.path);
    let said = sentence(asked! {}.save(&place.path, &place.open()));
    assert_eq!(
        said,
        "This file has 2 names, and saving would change only one of them. Use Save as."
    );
    assert!(state_of(&place.path) == before);
    assert_eq!(place.names(), [left, "a.jsonl", "other"]);
}

#[cfg(unix)]
#[test]
fn the_bits_stay() {
    use std::os::unix::fs::PermissionsExt;

    let mode = |path: &Path| fs::metadata(path).expect("a file").permissions().mode() & 0o7777;
    for (old, new) in [
        (0o644, 0o644),
        (0o600, 0o600),
        (0o755, 0o755),
        (0o666, 0o666),
        (0o6755, 0o755),
    ] {
        let place = Saved::new("1\n");
        fs::set_permissions(&place.path, fs::Permissions::from_mode(old)).expect("a mode");
        let watch = Before::each(|_, step| {
            // Until it has them, nobody else can read it.
            if matches!(step, SaveStep::Write(_) | SaveStep::Sync) {
                let name = place
                    .names()
                    .into_iter()
                    .find(|name| name.ends_with(".tmp"));
                assert_eq!(mode(&place.at(&name.expect("it is there"))), 0o600);
            }
            Ok(())
        });
        asked! { edits: vec![edit(0, 1, "2")], watch: &watch }
            .save(&place.path, &place.open())
            .expect("it is saved");
        assert_eq!(mode(&place.path), new);
    }
}

/// It is a file at the first look, and none at the second.
#[test]
fn what_is_no_file_is_not_replaced() {
    let place = Saved::new("1\n");
    let watch = Before::each(|_, step| {
        if step == SaveStep::Allow {
            fs::remove_file(&place.path)?;
            fs::create_dir(&place.path)?;
        }
        Ok(())
    });
    let said = sentence(asked! { watch: &watch }.save(&place.path, &place.open()));
    assert_eq!(said, "This is not a regular file. Use Save as.");
    assert!(place.path.is_dir());
    assert_eq!(place.names(), ["a.jsonl"]);
}

/// Root may write to such a file, and a rename asks nobody. So its mode is looked at.
#[test]
fn a_protected_file_is_refused() {
    let place = Saved::new("1\n");
    let mut bits = fs::metadata(&place.path).expect("a file").permissions();
    bits.set_readonly(true);
    fs::set_permissions(&place.path, bits).expect("a mode");
    let before = state_of(&place.path);
    let said = sentence(asked! {}.save(&place.path, &place.open()));
    assert_eq!(said, "This file can only be read. Use Save as.");
    assert!(state_of(&place.path) == before);
    assert_eq!(place.names(), ["a.jsonl"]);
    // Save as is the way out, and what it writes can be saved again.
    let target = place.at("b.jsonl");
    asked! {}
        .save_as(&target, false, &place.open())
        .expect("it is saved");
    let source = SourceFile::open(&target).expect("it opens");
    asked! {}.save(&target, &source).expect("it is saved");
}

#[cfg(unix)]
#[test]
fn a_closed_folder_is_refused() {
    use std::os::unix::fs::PermissionsExt;

    let place = Saved::new("1\n");
    let folder = place.folder.path();
    let set = |mode| fs::set_permissions(folder, fs::Permissions::from_mode(mode));
    set(0o555).expect("a mode");
    let said = sentence(asked! {}.save(&place.path, &place.open()));
    set(0o755).expect("a mode");
    assert_eq!(
        said,
        "The folder of this file takes no new file. Use Save as."
    );
    assert_eq!(place.names(), ["a.jsonl"]);
}

/// The mode says nothing of a disk that takes nothing any more.
#[cfg(target_os = "linux")]
#[test]
fn a_folder_that_refuses_a_new_file() {
    let folder = tempfile::tempdir().expect("a folder");
    let Some(disk) = Mounted::new("tmpfs", "size=1m", folder.path()) else {
        return;
    };
    let path = disk.at.join("a.jsonl");
    fs::write(&path, "1\n").expect("it is written");
    let watch = Before::each(|_, step| {
        if step == SaveStep::Create {
            let done = std::process::Command::new("mount")
                .args(["-o", "remount,ro"])
                .arg(&disk.at)
                .status()?;
            assert!(done.success());
        }
        Ok(())
    });
    let source = SourceFile::open(&path).expect("it opens");
    let said = sentence(asked! { watch: &watch }.save(&path, &source));
    assert_eq!(
        said,
        "The folder of this file takes no new file. Use Save as."
    );
    // It is told before it is tried, too.
    let said = sentence(asked! {}.save(&path, &source));
    assert_eq!(
        said,
        "You are not allowed to write to this file. Use Save as."
    );
    assert_eq!(names_in(&disk.at), ["a.jsonl"]);
}

#[cfg(unix)]
#[test]
fn save_as_leaves_the_old_file() {
    use std::os::unix::fs::symlink;

    let file = some_file();
    let place = Saved::new(&file);
    let source = place.open();
    let before = state_of(&place.path);
    let elsewhere = tempfile::tempdir().expect("a folder");
    let target = elsewhere.path().join("b.jsonl");
    let written = asked! { edits: some_change(), wanted: &[10, 11, 2_000_000] }
        .save_as(&target, false, &source)
        .expect("nothing is there");
    let new = model(&file, &some_change());
    assert!(fs::read(&target).expect("a file") == new);
    assert_eq!(written.places, [None, Some(11), Some(2_000_004)]);
    assert!(!written.is_late);
    assert!(state_of(&place.path) == before);

    fs::write(&target, "theirs").expect("it is written");
    let result = asked! {}.save_as(&target, false, &source);
    assert!(matches!(refused(result), Error::Exists { path } if path == Path::new("b.jsonl")));
    assert_eq!(fs::read(&target).expect("a file"), b"theirs");
    asked! { edits: some_change() }
        .save_as(&target, true, &source)
        .expect("it may be replaced");
    assert!(fs::read(&target).expect("a file") == new);

    // Its own path, a link to it, and another name of it.
    let link = elsewhere.path().join("link");
    symlink(&place.path, &link).expect("a link");
    let named = place.at("second");
    fs::hard_link(&place.path, &named).expect("a second name");
    for own in [&place.path, &link, &named] {
        for overwrite in [false, true] {
            let said = sentence(asked! {}.save_as(own, overwrite, &source));
            assert_eq!(
                said,
                "This is the file that you are saving. Choose another name."
            );
        }
    }
    assert!(fs::read(&place.path).expect("a file") == file);
    assert_eq!(fs::read_link(&link).expect("a link"), place.path);

    // What a link leads to would never get a byte, and the link would be gone.
    let device = elsewhere.path().join("device");
    symlink("/dev/null", &device).expect("a link");
    let pipe = elsewhere.path().join("pipe");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.expect("mkfifo runs").success());
    let to_pipe = elsewhere.path().join("to_pipe");
    symlink(&pipe, &to_pipe).expect("a link");
    let names = names_in(elsewhere.path());
    for no_file in [&device, &pipe, &to_pipe, elsewhere.path()] {
        let result = asked! {}.save_as(no_file, true, &source);
        assert_eq!(
            refused(result).code(),
            ErrorCode::WriteFailed,
            "{no_file:?}"
        );
    }
    assert_eq!(names_in(elsewhere.path()), names);

    // A folder that is not there.
    let result = asked! {}.save_as(&elsewhere.path().join("no/c.jsonl"), false, &source);
    assert_eq!(refused(result).code(), ErrorCode::WriteFailed);
}

/// A name that is taken while the new file is written.
#[test]
fn save_as_replaces_nothing_that_came_meanwhile() {
    let place = Saved::new("1\n");
    let target = place.at("b.jsonl");
    for at in [SaveStep::Create, SaveStep::Rename] {
        let watch = Before::each(|_, step| {
            if step == at {
                fs::write(&target, "theirs")?;
            }
            Ok(())
        });
        let result = asked! { watch: &watch }.save_as(&target, false, &place.open());
        assert_eq!(refused(result).code(), ErrorCode::Exists);
        assert_eq!(fs::read(&target).expect("a file"), b"theirs");
        assert_eq!(place.names(), ["a.jsonl", "b.jsonl"]);
        fs::remove_file(&target).expect("it is there");
    }
}

/// What a crash has left under the name of the target goes, as with a save in place.
#[test]
fn save_as_clears_up() {
    let place = Saved::new("1\n");
    let left = place.at(".b.jsonl.bigjson-0123456789abcdef.tmp");
    fs::write(&left, "left").expect("it is written");
    asked! {}
        .save_as(&place.at("b.jsonl"), false, &place.open())
        .expect("it is saved");
    assert_eq!(place.names(), ["a.jsonl", "b.jsonl"]);
}

#[test]
fn save_as_of_a_lost_file() {
    let file = some_file();
    let new = model(&file, &some_change());
    let name = |place: &Saved, to: &str| {
        fs::rename(&place.path, place.at(to)).expect("it is there");
    };
    let delete = |place: &Saved| fs::remove_file(&place.path).expect("it is there");
    let replace = |place: &Saved| {
        let other = place.at("other");
        fs::write(&other, "theirs").expect("it is written");
        fs::rename(&other, &place.path).expect("it takes the name");
    };
    let grow = |place: &Saved| append(&place.path, "{}\n");
    let grow_and_go = |place: &Saved| {
        grow(place);
        name(place, "old");
    };
    let lost: [&(dyn Fn(&Saved) + Sync); 4] = [&delete, &replace, &grow, &grow_and_go];
    // Before the save, and at each step of it that looks at the old file later.
    let steps = || all_steps().into_iter().enumerate();
    for (at, step) in [(None, None)]
        .into_iter()
        .chain(steps().map(|(at, step)| (Some(at), Some(step))))
    {
        if step.is_some_and(|step| !is_looked_at_later(step)) {
            continue;
        }
        for (number, lose) in lost.iter().enumerate() {
            let place = Saved::new(&file);
            let source = place.open();
            if at.is_none() {
                lose(&place);
            }
            let watch = Before::each(|now, _| {
                if Some(now) == at {
                    lose(&place);
                }
                Ok(())
            });
            let target = place.at("b.jsonl");
            let written = asked! { edits: some_change(), watch: &watch }
                .save_as(&target, false, &source)
                .unwrap_or_else(|error| panic!("{number} at {step:?}: {error}"));
            assert!(
                fs::read(&target).expect("a file") == new,
                "{number} at {step:?}"
            );
            assert_eq!(written.source.size(), new.len() as u64);
        }
        for is_quiet in [false, true] {
            if is_quiet && matches!(step, None | Some(SaveStep::Compare)) {
                continue;
            }
            // Also when it is moved away after that: its entry has changed twice then.
            for moves in [false, true] {
                let place = Saved::new(&file);
                let source = place.open();
                let change = || {
                    overwrite(&place.path, QUIET, is_quiet);
                    if moves {
                        name(&place, "old");
                    }
                };
                if at.is_none() {
                    change();
                }
                let watch = Before::each(|now, _| {
                    if Some(now) == at {
                        change();
                    }
                    Ok(())
                });
                let target = place.at("b.jsonl");
                let result =
                    asked! { edits: some_change(), watch: &watch }.save_as(&target, false, &source);
                // What had not been read yet is in the new file as it is now. Nobody can
                // tell when a quiet change was made, and no byte of the old file is lost.
                let has_the_change = |result: &Result<Written, Error>| {
                    result.is_ok()
                        && fs::read(&target).expect("a file")[1_700_004..1_700_012] == *b"12345678"
                };
                let is_unseen = is_quiet || can_look_like_none(&target, step);
                if is_unseen && has_the_change(&result) {
                    continue;
                }
                if is_missed_on_windows(is_quiet, &result) {
                    continue;
                }
                assert_eq!(refused(result).code(), ErrorCode::Changed, "{step:?}");
                assert!(!target.exists());
            }
        }
    }
    // A part that is copied, one that is not, and a line: the new file would be neither the
    // one nor the other, and only a second reading tells it.
    let place = Saved::new(&file);
    let source = place.open();
    let watch = Before::each(|_, step| {
        if matches!(step, SaveStep::Write(bytes) if (MIB..2 * MIB).contains(&bytes)) {
            overwrite(&place.path, 500_000, true);
            overwrite(&place.path, 3_000_000, true);
            append(&place.path, "{}\n");
        }
        Ok(())
    });
    let result = asked! { edits: some_change(), watch: &watch }.save_as(
        &place.at("b.jsonl"),
        false,
        &source,
    );
    assert_eq!(refused(result).code(), ErrorCode::Changed);
    assert_eq!(place.names(), ["a.jsonl"]);
    // A document can lose its name, too.
    let place = Saved::new("[1]");
    let source = place.open();
    let watch = Before::each(|_, step| {
        if step == SaveStep::Sync {
            delete(&place);
        }
        Ok(())
    });
    asked! { kind: FileKind::Json, watch: &watch }
        .save_as(&place.at("b.json"), false, &source)
        .expect("it is still open");
    assert_eq!(place.names(), ["b.json"]);
    // A document is another one when it has grown.
    let place = Saved::new("[1]");
    let source = place.open();
    append(&place.path, " ");
    let target = place.at("b.json");
    let result = asked! { kind: FileKind::Json }.save_as(&target, false, &source);
    assert_eq!(refused(result).code(), ErrorCode::Changed);
}

/// Whoever may not read the old file may not read its copy either.
#[cfg(unix)]
#[test]
fn a_new_file_is_no_more_open_than_the_old_one() {
    use std::os::unix::fs::PermissionsExt;

    let mode = |path: &Path| fs::metadata(path).expect("a file").permissions().mode() & 0o7777;
    let place = Saved::new("1\n");
    let every = mode(&place.path);
    for (old, new) in [
        (0o600, 0o600),
        (0o777, every),
        (0o640, every & 0o640),
        // One that is protected gives a file that can be saved.
        (0o400, 0o600),
    ] {
        fs::set_permissions(&place.path, fs::Permissions::from_mode(old)).expect("a mode");
        let target = place.at("b.jsonl");
        asked! {}
            .save_as(&target, false, &place.open())
            .expect("it is saved");
        assert_eq!(mode(&target), new, "{old:o}");
        fs::remove_file(&target).expect("it is there");
        // A file that is there keeps its own.
        fs::write(&target, "theirs").expect("it is written");
        fs::set_permissions(&target, fs::Permissions::from_mode(0o660)).expect("a mode");
        asked! {}
            .save_as(&target, true, &place.open())
            .expect("it is saved");
        assert_eq!(mode(&target), 0o660);
        fs::remove_file(&target).expect("it is there");
    }
    // The new file has the group of whoever saves. What the old one gives another group is
    // not for this one.
    fs::set_permissions(&place.path, fs::Permissions::from_mode(0o640)).expect("a mode");
    if std::os::unix::fs::chown(&place.path, None, Some(2000)).is_err() {
        eprintln!("left out: only root gives a file to any group");
        return;
    }
    let target = place.at("b.jsonl");
    asked! {}
        .save_as(&target, false, &place.open())
        .expect("it is saved");
    assert_eq!(mode(&target), 0o600);
    // One that is there keeps its own bits all the same.
    fs::set_permissions(&target, fs::Permissions::from_mode(0o664)).expect("a mode");
    asked! {}
        .save_as(&target, true, &place.open())
        .expect("it is saved");
    assert_eq!(mode(&target), 0o664);
}
