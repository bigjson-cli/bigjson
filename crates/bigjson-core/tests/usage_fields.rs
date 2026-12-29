//! How a caller uses `fields`: it builds indexes with a pass, lets filters answer from
//! them, and keeps them while the file grows.

mod pass_support;

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{Condition, compile, field_path};
use bigjson_core::container::{Chunk, Container, Walk};
use bigjson_core::error::Error;
use bigjson_core::fields::{FieldIndex, FieldIndexes, FieldReader, Room};
use bigjson_core::jsonl::{Kept, Lines};
use bigjson_core::limits::{CHUNK_BYTES, FIELD_INDEXES_MAX_BYTES, MIB};
use bigjson_core::pass::{Answered, Candidate, Count, Filtered, Passes, RecordTest, Verdict};
use bigjson_core::path::{ContainerPath, FieldPath};
use bigjson_core::save::Matching;
use bigjson_core::saved::{IndexFolder, Seal};
use bigjson_core::source::Identity;
use pass_support::{ByCondition, PATIENCE, workers};
use tempfile::TempDir;

/// A condition that asks the indexes first, as the program does.
struct WithIndex {
    condition: Condition,
    reader: Option<FieldReader>,
    by_record: ByCondition,
    /// The records that were tested one by one, and those with `a == 1`.
    tested: Arc<AtomicU64>,
}

impl WithIndex {
    fn of(text: &str, indexes: &Arc<FieldIndexes>, tested: &Arc<AtomicU64>) -> Arc<Self> {
        let condition = compile(text).expect("it compiles");
        Arc::new(Self {
            reader: indexes.reader(&condition),
            condition,
            by_record: ByCondition(compile(text).expect("it compiles")),
            tested: Arc::clone(tested),
        })
    }
}

impl RecordTest for WithIndex {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        self.tested.fetch_add(1, Ordering::SeqCst);
        self.by_record.test(record, cancel)
    }

    fn needs_number(&self) -> bool {
        self.by_record.needs_number()
    }

    fn whole_chunk(
        &self,
        container: &dyn Container,
        chunk: &Chunk,
        how: Walk<'_>,
    ) -> Result<Option<Answered>, Error> {
        match &self.reader {
            Some(reader) => reader.answer(&self.condition, container, chunk, how.cancel),
            None => Ok(None),
        }
    }
}

/// A build that does only so many chunks until it is let on.
struct Held {
    build: Arc<dyn RecordTest>,
    left: Mutex<usize>,
    changed: Condvar,
    /// Threads that wait.
    waiting: AtomicUsize,
}

impl Held {
    fn new(build: Arc<dyn RecordTest>, left: usize) -> Arc<Self> {
        Arc::new(Self {
            build,
            left: Mutex::new(left),
            changed: Condvar::new(),
            waiting: AtomicUsize::new(0),
        })
    }

    fn let_on(&self) {
        *self.left.lock().unwrap_or_else(PoisonError::into_inner) = usize::MAX;
        self.changed.notify_all();
    }

    fn wait_until_held(&self) {
        let started = Instant::now();
        while self.waiting.load(Ordering::SeqCst) == 0 {
            assert!(
                started.elapsed() < PATIENCE,
                "the build does not come so far"
            );
            thread::sleep(Duration::from_millis(1));
        }
    }
}

impl RecordTest for Held {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        self.build.test(record, cancel)
    }

    fn needs_number(&self) -> bool {
        self.build.needs_number()
    }

    fn whole_chunk(
        &self,
        container: &dyn Container,
        chunk: &Chunk,
        how: Walk<'_>,
    ) -> Result<Option<Answered>, Error> {
        let mut left = self.left.lock().unwrap_or_else(PoisonError::into_inner);
        let started = Instant::now();
        while *left == 0 {
            if how.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            assert!(started.elapsed() < 3 * PATIENCE, "nobody lets the build on");
            self.waiting.fetch_add(1, Ordering::SeqCst);
            let waited = self.changed.wait_timeout(left, Duration::from_millis(5));
            left = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        if *left != usize::MAX {
            *left -= 1;
        }
        drop(left);
        self.build.whole_chunk(container, chunk, how)
    }

    fn is_kept(&self) -> bool {
        self.build.is_kept()
    }
}

/// A file in memory with its folder in a session.
struct File {
    _place: TempDir,
    folder: IndexFolder,
    room: Arc<Room>,
    text: Vec<u8>,
    lines: Arc<Lines>,
    container: Arc<dyn Container>,
}

fn identity(text: &[u8]) -> Identity {
    Identity {
        size: text.len() as u64,
        modified: SystemTime::UNIX_EPOCH,
        head: [0; 32],
        tail: [0; 32],
    }
}

/// So many bytes of lines with `a` (4 values), `b` (100 values) and `c` (all differ).
fn text(bytes: u64, first: u64) -> Vec<u8> {
    use std::io::Write as _;
    let mut text = Vec::new();
    let mut number = first;
    while (text.len() as u64) < bytes {
        let (a, b) = (number % 4, number % 100);
        let filler = "x".repeat(200);
        writeln!(
            text,
            r#"{{"a":{a},"b":"b{b}","c":{number},"filler":"{filler}"}}"#
        )
        .expect("it writes");
        number += 1;
    }
    text
}

impl File {
    fn new(text: Vec<u8>, room: &Arc<Room>) -> Self {
        let place = tempfile::tempdir().expect("a folder");
        let folder = IndexFolder::new(
            place.path().join("indexes").join("file"),
            Seal::new([1; 32]),
        );
        let kept = Kept::Session {
            folder: folder.clone(),
            identity: identity(&text),
        };
        let lines = Arc::new(Lines::new(Arc::new(text.clone()), 0, Some(kept)));
        // This saves the index of the records, and with it the state of the file.
        lines.index(&Cancel::new()).expect("it reads");
        assert_eq!(folder.identity(), Some(identity(&text)));
        Self {
            _place: place,
            folder,
            room: Arc::clone(room),
            text,
            container: lines.clone(),
            lines,
        }
    }

    fn open(&self) -> Arc<FieldIndexes> {
        FieldIndexes::open(&self.folder, &ContainerPath::File, &self.room)
    }

    /// More bytes are in the file. `saves`: also the grown state.
    fn grow(&mut self, more: &[u8], saves: bool) {
        self.text.extend(more);
        let identity = identity(&self.text);
        self.lines
            .grow(Arc::new(self.text.clone()), identity.clone());
        self.lines.index(&Cancel::new()).expect("it reads");
        if saves {
            self.lines.keep_in(Kept::Session {
                folder: self.folder.clone(),
                identity,
            });
        }
    }

    /// The bytes of the data files, and of those that begin with `records`.
    fn data_bytes(&self) -> (u64, u64) {
        let mut sizes = (0, 0);
        for folder in std::fs::read_dir(self.folder.path()).expect("it reads") {
            let folder = folder.expect("it reads").path();
            if !folder.is_dir() {
                continue;
            }
            for file in std::fs::read_dir(folder).expect("it reads") {
                let file = file.expect("it reads");
                // Not that of the entry: on Windows the folder can be late with it.
                let bytes = std::fs::metadata(file.path());
                let bytes = bytes.expect("it is there").len();
                sizes.0 += bytes;
                if file.file_name().to_string_lossy().starts_with("records") {
                    sizes.1 += bytes;
                }
            }
        }
        sizes
    }
}

fn open_pass(passes: &Arc<Passes>, file: &File, name: &str, test: Arc<dyn RecordTest>) -> Filtered {
    passes.open(&file.container, name, test, 0, 0, Arc::new(|| ()))
}

fn fields(names: &[&str]) -> Vec<FieldPath> {
    let field = |name: &&str| field_path(name).expect("it is a path");
    names.iter().map(field).collect()
}

fn build(passes: &Arc<Passes>, file: &File, indexes: &Arc<FieldIndexes>, names: &[&str]) -> Count {
    let test = indexes.build(&fields(names)).expect("it is made");
    wait_until_done(&open_pass(passes, file, "build", test))
}

/// The count of a pass that has tested every record. It may take any time as long as it
/// goes on.
#[track_caller]
fn wait_until_done(filtered: &Filtered) -> Count {
    let (mut moved, mut checked) = (Instant::now(), 0);
    loop {
        let count = filtered.count();
        if count.done {
            return count;
        }
        if let Some(error) = filtered.failure() {
            panic!("the pass has failed: {error}");
        }
        if count.checked != checked {
            (moved, checked) = (Instant::now(), count.checked);
        }
        assert!(moved.elapsed() < 3 * PATIENCE, "the pass does not go on");
        thread::sleep(Duration::from_millis(1));
    }
}

/// The error with which a pass ends.
fn wait_for_failure(filtered: &Filtered) -> Error {
    let started = Instant::now();
    loop {
        if let Some(error) = filtered.failure() {
            return error;
        }
        assert!(!filtered.count().done, "the pass has ended well");
        assert!(started.elapsed() < 3 * PATIENCE, "the pass does not end");
        thread::sleep(Duration::from_millis(1));
    }
}

fn index_of(indexes: &FieldIndexes, name: &str) -> FieldIndex {
    let field = field_path(name).expect("it is a path");
    let mut list = indexes.list().into_iter();
    list.find(|index| index.field == field)
        .expect("it is there")
}

fn starts(filtered: &Filtered) -> Vec<u64> {
    let mut in_order = filtered.in_order();
    let mut starts = Vec::new();
    while let Some(records) = in_order.next(&Cancel::new()).expect("it reads") {
        starts.extend(records.iter().map(|record| record.start));
    }
    starts
}

/// A filter with the indexes gives what one without them gives. Its count, and how
/// many records were tested one by one.
fn same_as_the_pass(
    passes: &Arc<Passes>,
    file: &File,
    indexes: &Arc<FieldIndexes>,
    condition: &str,
) -> (Count, u64) {
    let plain = open_pass(passes, file, "plain", ByCondition::of(condition));
    let expected = wait_until_done(&plain);
    let tested = Arc::new(AtomicU64::new(0));
    let test = WithIndex::of(condition, indexes, &tested);
    let filtered = open_pass(passes, file, "with an index", test);
    let count = wait_until_done(&filtered);
    let facts = |count: &Count| {
        let numbers = (count.matched, count.checked, count.broken, count.too_large);
        (numbers, count.density.clone(), count.total)
    };
    assert_eq!(facts(&count), facts(&expected), "{condition}");
    assert_eq!(starts(&filtered), starts(&plain), "{condition}");
    // The next filter is a new one.
    drop((plain, filtered));
    passes.forget(&file.container);
    (count, tested.load(Ordering::SeqCst))
}

fn wide_room() -> Arc<Room> {
    Room::new(FIELD_INDEXES_MAX_BYTES, 0)
}

#[test]
fn a_build_holds_every_final_chunk() {
    let file = File::new(text(30 * MIB, 0), &wide_room());
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let indexes = file.open();
    assert!(indexes.list().is_empty());
    let count = build(&passes, &file, &indexes, &["a", "b"]);
    assert!((count.share - 1.0).abs() < 1e-9);
    assert_eq!(count.matched, 0);
    assert_eq!(file.container.chunks().known, 8);
    for name in ["a", "b"] {
        let index = index_of(&indexes, name);
        assert_eq!(index.chunks, 7);
        assert!(index.built.is_some());
        assert!(index.bytes > 0 && index.bytes < MIB);
    }
    indexes.save().expect("it writes");
    assert_eq!(file.room.used(), file.data_bytes().0);
    assert_eq!(file.room.used(), file.folder.sizes().1);
    let (count, _) = same_as_the_pass(&passes, &file, &indexes, "a == 2 and b != \"b2\"");
    let last = file.container.chunk(7).expect("it is there").span.len();
    let share = 1.0 - last as f64 / file.text.len() as f64;
    assert!((count.from_index - share).abs() < 1e-9);

    // The next run finds them.
    let folder = IndexFolder::new(file.folder.path().to_owned(), Seal::new([1; 32]));
    let room = Room::new(FIELD_INDEXES_MAX_BYTES, folder.sizes().1);
    let again = FieldIndexes::open(&folder, &ContainerPath::File, &room);
    assert_eq!(again.list(), indexes.list());
}

#[test]
fn a_second_field_reads_no_records_part() {
    let file = File::new(text(10 * MIB, 0), &wide_room());
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let indexes = file.open();
    build(&passes, &file, &indexes, &["a"]);
    let (_, records) = file.data_bytes();
    assert!(records > 0);
    build(&passes, &file, &indexes, &["b"]);
    assert_eq!(file.data_bytes().1, records);
    assert_eq!(index_of(&indexes, "b").chunks, 2);
    same_as_the_pass(&passes, &file, &indexes, "a == 1 and b == \"b1\"");
}

#[test]
fn a_build_follows_growth() {
    let mut file = File::new(text(10 * MIB, 0), &wide_room());
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let indexes = file.open();
    let test = indexes.build(&fields(&["a", "b"])).expect("it is made");
    let filtered = open_pass(&passes, &file, "build", test);
    wait_until_done(&filtered);
    assert_eq!(index_of(&indexes, "a").chunks, 2);
    file.grow(&text(10 * MIB, 1_000_000), true);
    passes.grown(&file.container);
    wait_until_done(&filtered);
    assert_eq!(file.container.chunks().known, 6);
    assert_eq!(index_of(&indexes, "a").chunks, 5);
    let (count, _) = same_as_the_pass(&passes, &file, &indexes, "a == 1 and b == \"b1\"");
    assert!(count.from_index > 0.9);
}

#[test]
fn a_file_that_grows_by_lines_is_not_written_all_the_time() {
    let mut file = File::new(text(CHUNK_BYTES + MIB, 0), &wide_room());
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let indexes = file.open();
    let test = indexes.build(&fields(&["a"])).expect("it is made");
    let filtered = open_pass(&passes, &file, "build", test);
    wait_until_done(&filtered);
    let written = file.data_bytes();
    for line in 0..100 {
        file.grow(format!("{{\"a\":{line}}}\n").as_bytes(), false);
        passes.grown(&file.container);
        wait_until_done(&filtered);
        assert_eq!(file.data_bytes(), written);
    }
    file.grow(&text(4 * MIB, 0), true);
    passes.grown(&file.container);
    wait_until_done(&filtered);
    assert_ne!(file.data_bytes(), written);
    assert_eq!(index_of(&indexes, "a").chunks, 2);
    same_as_the_pass(&passes, &file, &indexes, "a >= 50");
}

#[test]
fn a_field_that_is_ready_serves_alone() {
    let file = File::new(text(8 * CHUNK_BYTES, 0), &wide_room());
    let passes = Passes::new();
    // The filter needs a thread while the build stands.
    let _workers = workers(&passes, 2);
    let indexes = file.open();
    build(&passes, &file, &indexes, &["a"]);
    let test = indexes.build(&fields(&["b"])).expect("it is made");
    let held = Held::new(test, 4);
    let building = open_pass(&passes, &file, "build b", held.clone());
    held.wait_until_held();
    // One of the first four can still be at work.
    let started = Instant::now();
    while index_of(&indexes, "b").chunks < 4 {
        assert!(
            started.elapsed() < 3 * PATIENCE,
            "the first half is not built"
        );
        thread::sleep(Duration::from_millis(1));
    }
    drop(building);
    let condition = "a == 1 and b == \"b1\"";
    let (count, tested) = same_as_the_pass(&passes, &file, &indexes, condition);
    assert!(count.matched > 0);
    // In the first half no record is read, in the second one those with `a == 1`, and
    // in the last chunk all.
    let lines = count.checked / 8;
    let expected = 3 * lines / 4..=lines + lines + 100;
    assert!(expected.contains(&tested), "{tested} of {}", count.checked);
    held.let_on();
}

#[test]
fn half_an_index_is_used() {
    let file = File::new(text(8 * CHUNK_BYTES, 0), &wide_room());
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let indexes = file.open();
    let test = indexes.build(&fields(&["b"])).expect("it is made");
    let held = Held::new(test, 4);
    let building = open_pass(&passes, &file, "build", held.clone());
    held.wait_until_held();
    let started = Instant::now();
    while index_of(&indexes, "b").chunks < 4 {
        assert!(
            started.elapsed() < 3 * PATIENCE,
            "the first half is not built"
        );
        thread::sleep(Duration::from_millis(1));
    }
    drop(building);
    assert_eq!(index_of(&indexes, "b").built, None);
    let (count, _) = same_as_the_pass(&passes, &file, &indexes, "b startswith \"b7\"");
    assert!(
        (0.45..0.55).contains(&count.from_index),
        "{}",
        count.from_index
    );
    held.let_on();
}

#[test]
fn the_room_is_shared() {
    let room = Room::new(MIB, 0);
    let one = File::new(text(24 * MIB, 0), &room);
    let other = File::new(text(24 * MIB, 5_000_000), &room);
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    let (first, second) = (one.open(), other.open());
    let builds = [(&one, &first), (&other, &second)].map(|(file, indexes)| {
        let test = indexes.build(&fields(&["c"])).expect("it is made");
        open_pass(&passes, file, "build", test)
    });
    for filtered in &builds {
        let error = wait_for_failure(filtered);
        assert!(matches!(error, Error::IndexRefused { .. }), "{error}");
        let text = error.to_string();
        let start = "All indexes on fields together take ";
        assert!(text.starts_with(start), "{text}");
        assert!(text.contains(" of the 1 MB that they may take"), "{text}");
    }
    let on_disk = || one.folder.sizes().1 + other.folder.sizes().1;
    let used = room.used();
    assert!(used <= MIB && used > MIB / 2, "{used}");
    assert_eq!(used, on_disk());
    // What there is is used, and a list for which there is no room fails nothing.
    first.save().expect("it is left out");
    second.save().expect("it is left out");
    assert!(room.used() <= MIB);
    let chunks = index_of(&first, "c").chunks + index_of(&second, "c").chunks;
    assert!(chunks > 0 && chunks < 10);
    same_as_the_pass(&passes, &one, &first, "c == 77");
    first.remove(&fields(&["c"])[0]).expect("it is deleted");
    assert!(room.used() < used);
    assert_eq!(room.used(), on_disk());
}
