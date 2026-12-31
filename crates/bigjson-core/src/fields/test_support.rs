//! A place for indexes, containers and threads for the tests of the field indexes.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use tempfile::TempDir;

use super::format::{Piece, open_piece, read_data_head};
use super::part::{Hook, Step, lock};
use super::{FieldIndex, FieldIndexes, FieldReader, Room};
use crate::cancel::Cancel;
use crate::cond::{Condition, Content, MetaField, STACK_BYTES, Subject, compile, field_path};
use crate::container::{
    Chunk, Chunks, Container, Extent, Found, LongRecords, Progress, Query, Record, SyntaxError,
    Walk, Walked,
};
use crate::doc::Containers;
use crate::doc::value::Sizes;
use crate::error::Error;
use crate::jsonl::Lines;
use crate::kind::ContainerKind;
use crate::limits::FIELD_INDEXES_MAX_BYTES;
use crate::pass::{Answered, Candidate, Count, Filtered, Passes, RecordTest, Verdict};
use crate::path::{ContainerPath, FieldPath};
use crate::save::Matching;
use crate::saved::{IndexFolder, Seal, hash_of, name_of};
use crate::source::{Identity, ReadAt};

/// How long a test waits for another thread before it fails.
pub(super) const PATIENCE: Duration = Duration::from_secs(60);

/// Does something that ends soon after `cancel` is set, and fails when it takes longer
/// than [`PATIENCE`]. So a test that waits for ever says so.
#[track_caller]
pub(super) fn in_time<T>(what: &str, cancel: &Cancel, action: impl FnOnce() -> T) -> T {
    let (running, ended) = mpsc::channel::<()>();
    let (result, was_too_late) = thread::scope(|scope| {
        let watch = scope.spawn(move || {
            let is_too_late = ended.recv_timeout(PATIENCE) == Err(RecvTimeoutError::Timeout);
            if is_too_late {
                cancel.cancel();
            }
            is_too_late
        });
        // Goes also when the action panics, and with it the other thread.
        let running = running;
        let result = action();
        drop(running);
        (result, watch.join().expect("no panic"))
    });
    assert!(!was_too_late, "{what} did not end in time");
    result
}

/// Reads the index of a container to its end.
#[track_caller]
pub(super) fn read_index(container: &dyn Container) {
    let cancel = Cancel::new();
    let read = in_time("the index", &cancel, || container.index(&cancel));
    read.expect("it reads");
}

/// The folder of one file in a session, and the room.
pub(super) struct Site {
    _place: TempDir,
    pub(super) path: PathBuf,
    pub(super) seal: Seal,
    pub(super) container: ContainerPath,
    pub(super) folder: IndexFolder,
    pub(super) room: Arc<Room>,
}

impl Site {
    pub(super) fn new() -> Self {
        Self::with_seal(Seal::new([7; 32]))
    }

    pub(super) fn with_seal(seal: Seal) -> Self {
        let place = tempfile::tempdir().expect("a folder");
        let path = place.path().join("indexes").join("0123456789abcdef");
        Self {
            folder: IndexFolder::new(path.clone(), seal.clone()),
            _place: place,
            path,
            seal,
            container: ContainerPath::File,
            room: Room::new(FIELD_INDEXES_MAX_BYTES, 0),
        }
    }

    /// Bigjson starts again: nothing is known but what is on the disk.
    pub(super) fn start_again(&mut self) {
        self.folder = IndexFolder::new(self.path.clone(), self.seal.clone());
        self.room = Room::new(FIELD_INDEXES_MAX_BYTES, self.on_disk());
    }

    /// The state of the file is saved.
    pub(super) fn save_state(&self, size: usize) {
        let saved = self.folder.set_identity(&identity(size as u64));
        saved.expect("it is written");
    }

    pub(super) fn open(&self) -> Arc<FieldIndexes> {
        FieldIndexes::open(&self.folder, &self.container, &self.room)
    }

    pub(super) fn files_path(&self) -> PathBuf {
        self.path.join(name_of(&self.container))
    }

    /// The names of all files of the indexes, and what is in them.
    pub(super) fn files(&self) -> BTreeMap<String, Vec<u8>> {
        let entries = std::fs::read_dir(self.files_path());
        let entries = entries.into_iter().flatten().flatten();
        entries
            .map(|entry| {
                let name = entry.file_name().into_string().expect("it is text");
                (name, std::fs::read(entry.path()).unwrap_or_default())
            })
            .collect()
    }

    /// As the program asks when it starts.
    pub(super) fn on_disk(&self) -> u64 {
        IndexFolder::new(self.path.clone(), self.seal.clone())
            .sizes()
            .1
    }

    /// The path of the data file of a field, or of the records parts.
    pub(super) fn data_of(&self, field: Option<&str>) -> PathBuf {
        let wanted = field.map(path);
        let name = self.files().into_keys().find(|name| {
            let Some(stem) = name.strip_suffix(".data") else {
                return false;
            };
            match &wanted {
                None => stem == "records",
                Some(wanted) => {
                    let head = self.head(&self.files_path().join(name));
                    head.is_some_and(|head| head.what == super::What::Field(wanted.clone()))
                }
            }
        });
        self.files_path().join(name.expect("there is such a file"))
    }

    fn head(&self, path: &std::path::Path) -> Option<super::format::DataHead> {
        let file = std::fs::File::open(path).expect("it opens");
        let length = file.metadata().expect("it is there").len();
        let place = (&name_of(&self.container)[..], &hash_of(&self.container));
        read_data_head(&file, length, &self.seal, place).expect("it reads")
    }

    /// All pieces of a data file, one behind the other, and nothing else.
    #[track_caller]
    pub(super) fn pieces_of(&self, field: Option<&str>) -> Vec<Piece> {
        let pieces = self.pieces_of_start(field);
        let length = std::fs::metadata(self.data_of(field)).expect("it is there");
        if let Some(last) = pieces.last() {
            assert_eq!(last.end(), length.len(), "nothing is behind the last piece");
        }
        pieces
    }

    /// The pieces up to the first one that is not whole.
    pub(super) fn pieces_of_start(&self, field: Option<&str>) -> Vec<Piece> {
        let path = self.data_of(field);
        let head = self.head(&path).expect("it is sound");
        let file = std::fs::File::open(&path).expect("it opens");
        let length = file.metadata().expect("it is there").len();
        let mut pieces = Vec::new();
        let mut at = head.bytes;
        while let Some(opened) = open_piece(&file, length, at, &head.seal, None).expect("it reads")
        {
            at = opened.piece.end();
            pieces.push(opened.piece);
        }
        pieces
    }

    /// Without their lists the pieces are searched.
    pub(super) fn delete_lists(&self) {
        for name in self.files().keys().filter(|name| name.ends_with(".list")) {
            std::fs::remove_file(self.files_path().join(name)).expect("it is there");
        }
    }
}

pub(super) fn identity(size: u64) -> Identity {
    Identity {
        size,
        modified: SystemTime::UNIX_EPOCH,
        head: [1; 32],
        tail: [2; 32],
    }
}

pub(super) fn path(field: &str) -> FieldPath {
    field_path(field).expect("it is a path")
}

pub(super) fn paths(fields: &[&str]) -> Vec<FieldPath> {
    fields.iter().map(|field| path(field)).collect()
}

/// Lets a number of threads through.
#[derive(Clone)]
pub(super) struct Gate(Arc<(Mutex<(usize, usize)>, Condvar)>);

impl Gate {
    pub(super) fn with(left: usize) -> Self {
        Self(Arc::new((Mutex::new((left, 0)), Condvar::new())))
    }

    pub(super) fn open(&self) {
        lock(&self.0.0).0 = usize::MAX;
        self.0.1.notify_all();
    }

    pub(super) fn pass(&self) {
        let mut state = lock(&self.0.0);
        state.1 += 1;
        self.0.1.notify_all();
        let waited = self
            .0
            .1
            .wait_timeout_while(state, PATIENCE, |state| state.0 == 0);
        let (mut state, waited) = waited.unwrap_or_else(PoisonError::into_inner);
        state.1 -= 1;
        assert!(!waited.timed_out(), "nobody opened the gate");
        if state.0 != usize::MAX {
            state.0 -= 1;
        }
    }

    /// Waits until so many threads stand before it.
    pub(super) fn wait_for(&self, count: usize) {
        let is_less = |state: &mut (usize, usize)| state.0 > 0 || state.1 < count;
        let waited = self
            .0
            .1
            .wait_timeout_while(lock(&self.0.0), PATIENCE, is_less);
        let waited = waited.unwrap_or_else(PoisonError::into_inner).1;
        assert!(!waited.timed_out(), "nobody came to the gate");
    }
}

/// Opens the gate also when the test fails, so that no thread hangs.
pub(super) struct OpenAtEnd(pub(super) Gate);

impl Drop for OpenAtEnd {
    fn drop(&mut self) {
        self.0.open();
    }
}

/// What the indexes did, with the names of the files.
pub(super) type Steps = Arc<Mutex<Vec<(Step, String)>>>;

pub(super) fn set_hook(indexes: &FieldIndexes, hook: Hook) {
    *lock(&indexes.place.hook) = Some(hook);
}

/// Writes down all steps from now on.
pub(super) fn watch(indexes: &FieldIndexes) -> Steps {
    let steps = Steps::default();
    let noted = Arc::clone(&steps);
    set_hook(
        indexes,
        Arc::new(move |step, stem| {
            lock(&noted).push((step, stem.to_owned()));
            Ok(())
        }),
    );
    steps
}

/// How often a step was made for the records parts, and for the fields.
pub(super) fn count_steps(steps: &Steps, step: Step) -> (usize, usize) {
    let steps = lock(steps);
    let own = steps.iter().filter(|(other, _)| *other == step);
    let (records, fields): (Vec<_>, Vec<_>) = own.partition(|(_, stem)| stem == "records");
    (records.len(), fields.len())
}

type OnWalk = Box<dyn Fn(u64) + Send + Sync>;
type OnRecord = Box<dyn Fn(&Walked<'_>) + Send + Sync>;

/// A container that writes down which chunks are walked, and how many records are
/// picked.
pub(super) struct Spy {
    pub(super) inner: Arc<dyn Container>,
    pub(super) walked: Mutex<Vec<u64>>,
    pub(super) picked: Mutex<Vec<(u64, u32)>>,
    /// Called before a chunk is walked, and before each record.
    pub(super) on_walk: OnWalk,
    pub(super) on_record: OnRecord,
}

impl Spy {
    pub(super) fn new(inner: Arc<dyn Container>) -> Self {
        Self {
            inner,
            walked: Mutex::default(),
            picked: Mutex::default(),
            on_walk: Box::new(|_| ()),
            on_record: Box::new(|_| ()),
        }
    }

    /// The chunks that were walked since the last question, sorted.
    pub(super) fn walked(&self) -> Vec<u64> {
        let mut walked = std::mem::take(&mut *lock(&self.walked));
        walked.sort_unstable();
        walked
    }
}

impl Container for Spy {
    fn kind(&self) -> ContainerKind {
        self.inner.kind()
    }

    fn bytes(&self) -> Arc<dyn ReadAt> {
        self.inner.bytes()
    }

    fn extent(&self) -> Extent {
        self.inner.extent()
    }

    fn progress(&self) -> Progress {
        self.inner.progress()
    }

    fn syntax_error(&self) -> Option<SyntaxError> {
        self.inner.syntax_error()
    }

    fn focus(&self, offset: u64) {
        self.inner.focus(offset);
    }

    fn index(&self, cancel: &Cancel) -> Result<(), Error> {
        self.inner.index(cancel)
    }

    fn records(&self, query: &Query, cancel: &Cancel) -> Result<Found, Error> {
        self.inner.records(query, cancel)
    }

    fn chunks(&self) -> Chunks {
        self.inner.chunks()
    }

    fn chunk(&self, index: u64) -> Option<Chunk> {
        self.inner.chunk(index)
    }

    fn chunk_at(&self, offset: u64) -> Option<u64> {
        self.inner.chunk_at(offset)
    }

    fn walk(
        &self,
        chunk: &Chunk,
        how: Walk<'_>,
        each: &mut dyn FnMut(Walked<'_>) -> Result<(), Error>,
    ) -> Result<u32, Error> {
        lock(&self.walked).push(chunk.index);
        (self.on_walk)(chunk.index);
        self.inner.walk(chunk, how, &mut |walked| {
            (self.on_record)(&walked);
            each(walked)
        })
    }

    fn pick(
        &self,
        chunk: &Chunk,
        positions: &[u32],
        cancel: &Cancel,
    ) -> Result<Vec<Record>, Error> {
        lock(&self.picked).extend(positions.iter().map(|&at| (chunk.index, at)));
        self.inner.pick(chunk, positions, cancel)
    }
}

/// Lines in chunks of `chunk` bytes, indexed.
pub(super) fn lines(bytes: impl Into<Vec<u8>>, chunk: u64) -> Arc<Lines> {
    let lines = Lines::with_chunks(Arc::new(bytes.into()), 0, chunk, 97);
    read_index(&lines);
    Arc::new(lines)
}

pub(super) fn dynamic<C: Container + 'static>(container: &Arc<C>) -> Arc<dyn Container> {
    let container: Arc<C> = Arc::clone(container);
    container
}

/// The file grows, and its index is read to the end.
///
/// Not for [`Spy::on_record`]: a walk can be reading its chunk for the index itself, and
/// the index would wait for the walk that waits for it.
#[track_caller]
pub(super) fn grow(lines: &Lines, bytes: impl Into<Vec<u8>>) {
    grow_unread(lines, bytes);
    read_index(lines);
}

/// The file grows, and nobody has read the new part yet.
pub(super) fn grow_unread(lines: &Lines, bytes: impl Into<Vec<u8>>) {
    let bytes = bytes.into();
    let identity = identity(bytes.size());
    lines.grow(Arc::new(bytes), identity);
}

/// The root of a document in small chunks, indexed.
pub(super) fn document(bytes: &[u8], chunk_bytes: u64) -> (Containers, Arc<dyn Container>) {
    let sizes = Sizes {
        chunk_bytes,
        read_bytes: 97,
    };
    let containers = Containers::with_sizes(sizes);
    let root = containers.document(Arc::new(bytes.to_vec()), 0);
    let root = root.expect("it opens");
    read_index(&*root);
    (containers, root)
}

/// A condition as a test of a pass, with or without an index.
pub(super) struct Filter {
    pub(super) condition: Condition,
    pub(super) reader: Option<FieldReader>,
}

impl RecordTest for Filter {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        let subject = Subject {
            content: match record.text {
                Some(text) => Content::Text(text),
                None => Content::TooLarge {
                    bytes: record.bytes,
                },
            },
            number: record.number,
            key: record.key,
        };
        let tested = self.condition.test_within(&subject, cancel)?;
        Ok(Verdict {
            truth: tested.truth,
            valid: tested.valid,
        })
    }

    fn cannot_match(&self, text: &[u8]) -> bool {
        self.condition.cannot_match(text)
    }

    fn needs_number(&self) -> bool {
        self.condition.reads().meta.contains(&MetaField::Line)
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

/// Threads in [`Passes::work`]. They are stopped and joined at the end.
pub(super) struct Workers {
    pub(super) passes: Arc<Passes>,
    threads: Vec<JoinHandle<()>>,
}

pub(super) fn workers(count: usize) -> Workers {
    let passes = Passes::new();
    let threads = (0..count).map(|_| {
        let passes = Arc::clone(&passes);
        let thread = thread::Builder::new().stack_size(STACK_BYTES);
        thread.spawn(move || passes.work()).expect("it starts")
    });
    Workers {
        threads: threads.collect(),
        passes,
    }
}

impl Drop for Workers {
    fn drop(&mut self) {
        self.passes.stop();
        let started = Instant::now();
        while !self.threads.iter().all(JoinHandle::is_finished) {
            if started.elapsed() > PATIENCE {
                // A second panic would end the process.
                assert!(thread::panicking(), "a thread of the passes does not end");
                return;
            }
            thread::sleep(Duration::from_millis(1));
        }
        for thread in self.threads.drain(..) {
            let ended = thread.join();
            assert!(ended.is_ok() || thread::panicking(), "a thread panicked");
        }
    }
}

impl Workers {
    pub(super) fn open(
        &self,
        container: &Arc<dyn Container>,
        name: &str,
        test: Arc<dyn RecordTest>,
    ) -> Filtered {
        self.passes
            .open(container, name, test, 0, 0, Arc::new(|| ()))
    }

    pub(super) fn build(
        &self,
        indexes: &Arc<FieldIndexes>,
        container: &Arc<dyn Container>,
        fields: &[&str],
    ) -> Result<Count, Error> {
        let test = indexes.build(&paths(fields))?;
        ended(&self.open(container, "build", test))
    }

    pub(super) fn filter(
        &self,
        container: &Arc<dyn Container>,
        condition: &str,
        indexes: Option<&Arc<FieldIndexes>>,
    ) -> (Outcome, f64) {
        let condition = compile(condition).expect("it compiles");
        self.filter_by(container, condition, indexes)
    }

    pub(super) fn filter_by(
        &self,
        container: &Arc<dyn Container>,
        condition: Condition,
        indexes: Option<&Arc<FieldIndexes>>,
    ) -> (Outcome, f64) {
        let reader = indexes.and_then(|indexes| indexes.reader(&condition));
        let name = format!("{:p}", &raw const condition);
        let test = Arc::new(Filter { condition, reader });
        // Not a kept result of another filter.
        let filtered = self
            .passes
            .open(container, &name, test, next_number(), 0, Arc::new(|| ()));
        outcome(&filtered)
    }
}

fn next_number() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::SeqCst)
}

/// Waits for the end of a pass. It may take any time as long as it goes on. One that does
/// the same chunks again and again does not.
#[track_caller]
pub(super) fn ended(filtered: &Filtered) -> Result<Count, Error> {
    let (mut moved, mut checked) = (Instant::now(), 0);
    loop {
        if let Some(error) = filtered.failure() {
            return Err(error);
        }
        let count = filtered.count();
        if count.done {
            return Ok(count);
        }
        if count.checked > checked {
            (moved, checked) = (Instant::now(), count.checked);
        }
        assert!(
            moved.elapsed() < PATIENCE,
            "the pass does not go on after {checked} records"
        );
        thread::sleep(Duration::from_micros(200));
    }
}

/// Everything that a filter answers, but its time.
#[derive(Debug, PartialEq)]
pub(super) struct Outcome {
    pub(super) matched: u64,
    pub(super) checked: u64,
    total: Option<u64>,
    pub(super) too_large: u64,
    pub(super) large: u64,
    pub(super) broken: u64,
    density: Vec<u64>,
    pub(super) records: Vec<Record>,
}

/// And the part that an index answered.
#[track_caller]
pub(super) fn outcome(filtered: &Filtered) -> (Outcome, f64) {
    let count = ended(filtered).expect("the filter does not fail");
    let mut in_order = filtered.in_order();
    let mut records = Vec::new();
    let cancel = Cancel::new();
    let read = in_time("the search", &cancel, || {
        while let Some(more) = in_order.next(&cancel)? {
            records.extend(more);
        }
        Ok::<_, Error>(())
    });
    read.expect("it reads");
    let outcome = Outcome {
        matched: count.matched,
        checked: count.checked,
        total: count.total,
        too_large: count.too_large,
        large: count.large,
        broken: count.broken,
        density: count.density,
        records,
    };
    (outcome, count.from_index)
}

/// Asks a filter with and without the indexes, and gives the part that they
/// answered.
#[track_caller]
pub(super) fn same_as_the_pass(
    workers: &Workers,
    container: &Arc<dyn Container>,
    condition: &str,
    indexes: &Arc<FieldIndexes>,
) -> f64 {
    let (expected, _) = workers.filter(container, condition, None);
    let (found, share) = workers.filter(container, condition, Some(indexes));
    assert_eq!(found, expected, "{condition}");
    share
}

/// The chunks for which the indexes have an answer to a condition.
pub(super) fn answered(
    indexes: &Arc<FieldIndexes>,
    container: &dyn Container,
    condition: &str,
) -> Vec<u64> {
    let condition = compile(condition).expect("it compiles");
    let reader = indexes.reader(&condition).expect("an index helps");
    let has_answer = |&index: &u64| {
        let chunk = container.chunk(index).expect("it is there");
        let answer = reader.answer(&condition, container, &chunk, &Cancel::new());
        answer.expect("it never fails").is_some()
    };
    (0..container.chunks().known).filter(has_answer).collect()
}

/// Lets a build do one chunk on this thread.
#[track_caller]
pub(super) fn do_chunk(
    test: &dyn RecordTest,
    container: &dyn Container,
    index: u64,
    cancel: &Cancel,
) -> Result<Answered, Error> {
    let chunk = container.chunk(index).expect("it is there");
    let alone = Mutex::new(());
    let how = Walk {
        cancel,
        alone: &alone,
        long: &LongRecords::default(),
    };
    let answered = in_time("the chunk", cancel, || {
        test.whole_chunk(container, &chunk, how)
    })?;
    Ok(answered.expect("a build does each chunk"))
}

/// The index of a field as `list` tells it.
#[track_caller]
pub(super) fn index_of(indexes: &FieldIndexes, field: &str) -> FieldIndex {
    let wanted = path(field);
    let list = indexes.list();
    let found = list.into_iter().find(|index| index.field == wanted);
    found.expect("it is in the list")
}

/// So many lines of 40 bytes, with the fields `a` (7 values), `b` (13 texts) and `n`
/// (each another one).
pub(super) fn numbered(range: std::ops::Range<usize>) -> Vec<u8> {
    numbered_wide(range, 39)
}

/// The same with another width, without the line end. An index of more than 64 chunks
/// must be small beside them.
pub(super) fn numbered_wide(range: std::ops::Range<usize>, width: usize) -> Vec<u8> {
    let line = |n: usize| {
        let line = format!(
            r#"{{"a":{},"b":"t{:02}","n":{:06}}}"#,
            n % 7,
            n % 13,
            100_000 + n
        );
        format!("{line:<width$}\n")
    };
    range.map(line).collect::<String>().into_bytes()
}

/// The size of a chunk of 10 such lines.
pub(super) const TEN: u64 = 400;
