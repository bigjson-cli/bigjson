//! The ordered export over the real containers, with chunks and reads of a few bytes:
//! their borders fall into records, strings, escapes and characters.

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use proptest::prelude::*;

use super::desk::{Desk, Next};
use super::work::Work;
use super::{Choice, Counted, First, Made, Maker, Ordered, To, export_made, first_of_rows};
use crate::cancel::Cancel;
use crate::container::{Container, Direction, End, LongRecords, Place, Query, Use};
use crate::doc::Containers;
use crate::doc::value::Sizes;
use crate::error::Error;
use crate::jsonl::Lines;
use crate::pass::property_tests::{File, conditions, document_file, lines_file};
use crate::pass::test_support::*;
use crate::pass::{Answered, Candidate, Passes, RecordTest};
use crate::rows::every_row;
use crate::scan::{decode_string, validate};
use crate::table::Frame;

/// Two outputs for each record, or none for some. It counts its calls.
struct Twice<F> {
    before: F,
    calls: AtomicUsize,
    needs_number: bool,
}

impl<F: Fn(usize) + Send + Sync> Maker for Twice<F> {
    fn needs_number(&self) -> bool {
        self.needs_number
    }

    fn make(
        &self,
        record: &Candidate<'_>,
        out: &mut Vec<u8>,
        _cancel: &Cancel,
    ) -> Result<Made, Error> {
        (self.before)(self.calls.fetch_add(1, Ordering::SeqCst));
        let text = record.text.expect("it is small");
        let number = record.number.filter(|_| self.needs_number);
        assert_eq!(number.is_some(), self.needs_number);
        for output in 0..2 {
            out.extend(format!(";{output}{number:?}{:?}", record.key).as_bytes());
            out.extend(text);
        }
        Ok(match text.len() % 5 {
            1 => Made::Failed,
            _ if validate(text).is_err() => Made::Broken,
            _ => Made::Outputs(2),
        })
    }
}

fn frame() -> Frame {
    Frame {
        head: b"<".to_vec(),
        lead: b";",
        tail: b">",
        empty: b"nothing".to_vec(),
    }
}

/// What a plain loop makes of the records that begin before `end`.
fn plain(
    container: &dyn Container,
    bytes: &[u8],
    end: u64,
    test: Option<&dyn RecordTest>,
    needs_number: bool,
) -> (Counted, Vec<u8>) {
    let maker = Twice {
        before: |_| (),
        calls: AtomicUsize::new(0),
        needs_number,
    };
    let query = Query {
        from: Place::Number(1),
        direction: Direction::Forward,
        count: usize::MAX,
        inclusive: true,
    };
    let found = container.records(&query, &Cancel::new()).expect("it reads");
    assert_eq!(found.end, End::End);
    let mut done = Counted {
        outputs: 0,
        skipped: 0,
        failed: 0,
        first_failed: None,
    };
    let mut all = Vec::new();
    for (record, number) in found.records.into_iter().zip(1..) {
        if record.start >= end {
            break;
        }
        let span = record.text().expect("it has an end");
        let key = record.key.map(|key| decode_string(&bytes[key.range()]));
        let candidate = Candidate {
            text: Some(&bytes[span.range()]),
            bytes: span.len(),
            number: Some(number),
            key: key.as_deref(),
        };
        let matches = |test: &dyn RecordTest| {
            let verdict = test.test(&candidate, &Cancel::new());
            verdict.expect("it ends").truth.is_true()
        };
        if !test.is_none_or(matches) {
            continue;
        }
        let mut out = Vec::new();
        let made = maker.make(&candidate, &mut out, &Cancel::new());
        match made.expect("it ends") {
            Made::Outputs(count) => {
                done.outputs += count;
                all.extend(out);
            }
            Made::Broken => done.skipped += 1,
            Made::Failed => {
                done.failed += 1;
                done.first_failed.get_or_insert(number);
            }
        }
    }
    let Some(first) = all.strip_prefix(b";") else {
        return (done, b"nothing".to_vec());
    };
    (done, [b"<", first, b">"].concat())
}

fn export(
    container: &Arc<dyn Container>,
    choice: Choice<'_>,
    maker: &dyn Maker,
    threads: usize,
) -> (Counted, Vec<u8>) {
    let mut bytes = Vec::new();
    let work = Ordered {
        container,
        laid: &crate::overlay::untouched(),
        choice,
        maker,
        frame: &frame(),
        threads: NonZeroUsize::new(threads).expect("a thread"),
        progress: &mut |_| (),
        before_finish: &mut || panic!("a stream gets no name"),
    };
    let done = export_made(work, To::Stream(&mut bytes), &Cancel::new());
    (done.expect("it is written"), bytes)
}

/// Who indexes the container.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Indexed {
    Before,
    Beside,
    /// Only for lines: the export indexes what it walks over.
    OnTheWay,
}

proptest! {
    #[test]
    fn small_chunks_give_the_same_bytes(
        file in prop_oneof![lines_file(), document_file()],
        condition in prop::sample::select(conditions()),
        chunk_bytes in 1..200_u64,
        read_bytes in 1..150_u64,
        threads in 1..=4_usize,
        needs_number in any::<bool>(),
        indexed in prop::sample::select(vec![
            Indexed::Before, Indexed::Beside, Indexed::OnTheWay,
        ]),
        // Whether a pass works beside the export.
        has_pass in any::<bool>(),
        // From which size a file of lines grows, and at which record.
        grows in prop::option::of((any::<prop::sample::Index>(), 0..20_usize)),
    ) {
        let File { bytes, is_document } = file;
        let mut size = bytes.len();
        let (container, lines) = if is_document {
            let sizes = Sizes { chunk_bytes, read_bytes };
            let root = Containers::with_sizes(sizes).document(Arc::new(bytes.clone()), 0);
            (root.expect("it opens"), None)
        } else {
            size = grows.map_or(size, |(from, _)| from.index(size + 1));
            let source = Arc::new(bytes[..size].to_vec());
            let lines = Arc::new(Lines::with_chunks(source, 0, chunk_bytes, read_bytes));
            (dynamic(&lines), Some(lines))
        };
        if indexed == Indexed::Before {
            container.index(&Cancel::new()).expect("it reads");
        }
        let test = ByCondition::of(&condition);
        let grows_at = grows.map(|(_, call)| call);
        let before = |call| {
            if let Some(lines) = &lines && Some(call) == grows_at {
                grow(lines, bytes.clone());
            }
        };
        let maker = Twice { before, calls: AtomicUsize::new(0), needs_number };
        // The records that are there when it begins.
        let end = size as u64;
        let old = (!is_document).then(|| {
            let old = Lines::new(Arc::new(bytes[..size].to_vec()), 0, None);
            old.index(&Cancel::new()).expect("it reads");
            old
        });
        let passes = Passes::new();
        let _workers = workers(&passes, 1);
        let filtered = has_pass.then(|| {
            passes.open(&container, &condition, Arc::clone(&test), 0, 0, no_news())
        });
        let choice = Choice::Matching { test: &*test, known: filtered.as_ref() };
        let found = thread::scope(|scope| {
            if indexed == Indexed::Beside || (is_document && indexed == Indexed::OnTheWay) {
                scope.spawn(|| container.index(&Cancel::new()).expect("it reads"));
            }
            // The file grows under one of the two.
            let matching = export(&container, choice, &maker, threads);
            [(Some(&*test), matching), (None, export(&container, Choice::Every, &maker, threads))]
        });
        container.index(&Cancel::new()).expect("it reads");
        for (test, found) in found {
            // The last old line is as it was, or as it is.
            let now = container.extent().span.end;
            let expected = plain(&*container, &bytes, end, test, needs_number);
            let grown = plain(&*container, &bytes, now, test, needs_number);
            let old = old.as_ref().map(|old| plain(old, &bytes, end, test, needs_number));
            let is_right = found == expected || Some(&found) == old.as_ref()
                // The second export can begin when the file has grown.
                || (test.is_none() && found == grown);
            prop_assert!(is_right, "{:?}\n{:?}\n{:?}", found, expected, old);
        }
    }
}

/// Writes each record as it is.
struct AsLines;

impl Maker for AsLines {
    fn needs_number(&self) -> bool {
        false
    }

    fn make(
        &self,
        record: &Candidate<'_>,
        out: &mut Vec<u8>,
        _cancel: &Cancel,
    ) -> Result<Made, Error> {
        out.push(b';');
        out.extend(record.text.expect("it is small"));
        Ok(Made::Outputs(1))
    }
}

/// The last line had no line end when it matched, and has one when it is read.
#[test]
fn a_line_that_goes_on_is_tested_again() {
    // So many matches that the chunk is walked, or so few that they are picked.
    for lines_before in [200, 2] {
        let mut text = b"]\n".repeat(lines_before);
        text.extend(b"[3");
        let inner = Arc::new(Lines::new(Arc::new(text.clone()), 0, None));
        let passes = Passes::new();
        let _workers = workers(&passes, 1);
        let test = ByCondition::of("not $valid");
        let filtered = open(&passes, &inner, "not $valid", Arc::clone(&test));
        let matched = wait_until_done(&filtered).matched;
        assert_eq!(matched, lines_before as u64 + 1);

        // It grows when the pass has answered and before the chunk is read.
        text.extend(b"]\n");
        let grown = Arc::clone(&inner);
        let file: Arc<dyn Container> = Arc::new(Spy {
            before: Box::new(move || grow(&grown, text.clone())),
            ..Spy::with("file", inner, Gate::open())
        });
        let choice = Choice::Matching {
            test: &*test,
            known: Some(&filtered),
        };
        let (done, bytes) = export(&file, choice, &AsLines, 1);
        assert_eq!(done.outputs, lines_before as u64);
        assert!(!bytes.contains(&b'3'));
    }
}

/// The same when its text became shorter: the `\r` at the end belongs to the line end now.
#[test]
fn a_line_that_gets_its_line_end_is_tested_again() {
    // Walked, and picked.
    for lines_before in [200, 2] {
        let mut text = b"123\n".repeat(lines_before);
        text.extend(b"12\r");
        let inner = Arc::new(Lines::new(Arc::new(text.clone()), 0, None));
        let passes = Passes::new();
        let _workers = workers(&passes, 1);
        let test = ByCondition::of("$bytes >= 3");
        let filtered = open(&passes, &inner, "$bytes >= 3", Arc::clone(&test));
        assert_eq!(wait_until_done(&filtered).matched, lines_before as u64 + 1);
        text.push(b'\n');
        let grown = Arc::clone(&inner);
        let file: Arc<dyn Container> = Arc::new(Spy {
            before: Box::new(move || grow(&grown, text.clone())),
            ..Spy::with("file", inner, Gate::open())
        });
        let choice = Choice::Matching {
            test: &*test,
            known: Some(&filtered),
        };
        let (done, _) = export(&file, choice, &AsLines, 1);
        assert_eq!(done.outputs, lines_before as u64);
    }
}

/// Makes 16 MiB and gives up, and then a piece, over and over again.
struct GivesUp {
    output: usize,
}

impl Maker for GivesUp {
    fn needs_number(&self) -> bool {
        false
    }

    fn make(
        &self,
        record: &Candidate<'_>,
        out: &mut Vec<u8>,
        _cancel: &Cancel,
    ) -> Result<Made, Error> {
        if record.text == Some(b"fails") {
            out.resize(out.len() + (16 << 20), b'x');
            return Ok(Made::Failed);
        }
        out.resize(out.len() + self.output, b'x');
        Ok(Made::Outputs(1))
    }
}

/// What waits is counted by its length, so it must not take much more.
#[test]
fn what_waits_takes_no_more_than_it_counts() {
    // Large outputs with failed ones between them, and many small ones.
    for (text, output) in [
        ("fails\n1\n".repeat(8), 257 * 1024),
        ("1\n".repeat(20_000), 100),
    ] {
        let container: Arc<dyn Container> =
            Arc::new(Lines::new(Arc::new(text.into_bytes()), 0, None));
        let cancel = Cancel::new();
        let desk = Desk::new(2, &cancel);
        let work = Work {
            container: &*container,
            choice: Choice::Every,
            maker: &GivesUp { output },
            needs_number: false,
            end: container.extent().span.end,
            desk: &desk,
            alone: &Mutex::new(()),
            long: &LongRecords::default(),
            is_one_thread: false,
        };
        work.run();
        let (mut length, mut capacity) = (0, 0);
        while let Some(Next::Write(piece)) = desk.next().expect("nothing failed") {
            length += piece.bytes.len();
            capacity += piece.bytes.capacity();
        }
        assert!(length > 1 << 20);
        assert!(capacity <= length + length / 4, "{capacity} for {length}");
    }
}

/// Makes so many bytes of each record.
struct Makes(usize);

impl Maker for Makes {
    fn needs_number(&self) -> bool {
        false
    }

    fn make(
        &self,
        _record: &Candidate<'_>,
        out: &mut Vec<u8>,
        _cancel: &Cancel,
    ) -> Result<Made, Error> {
        out.resize(out.len() + self.0, b'x');
        Ok(Made::Outputs(1))
    }
}

/// Who reads an export can stop for hours. Its threads then hold no memory of long records.
#[test]
fn threads_that_wait_keep_no_memory() {
    let line = |bytes: usize| "x".repeat(bytes) + "\n";
    let long = line(5 << 20);
    // Each thread waits for the next chunk, or for room in its chunk, or for its turn.
    let short = line(4 << 20);
    for (what, text) in [
        ("a chunk", long.repeat(4)),
        ("room", format!("1\n{short}").repeat(4)),
        ("a turn", format!("1\n{long}").repeat(4)),
    ] {
        let container: Arc<dyn Container> =
            Arc::new(Lines::new(Arc::new(text.into_bytes()), 0, None));
        let cancel = Cancel::new();
        let (desk, long) = (Desk::new(2, &cancel), LongRecords::default());
        let work = Work {
            container: &*container,
            choice: Choice::Every,
            maker: &Makes(10 << 20),
            needs_number: false,
            end: container.extent().span.end,
            desk: &desk,
            alone: &Mutex::new(()),
            long: &long,
            is_one_thread: false,
        };
        // Whatever fails here, the threads must end first.
        let is_idle = thread::scope(|scope| {
            let threads = [0; 2].map(|_| scope.spawn(|| work.run()));
            let started = std::time::Instant::now();
            // Nobody writes, so soon both wait, and nothing moves any more.
            let is_idle = loop {
                let has_begun = long.made.load(Ordering::SeqCst) > 0;
                if has_begun && long.awake() == 0 {
                    break Some(long.kept().concat());
                }
                if started.elapsed() > PATIENCE {
                    break None;
                }
                thread::sleep(std::time::Duration::from_millis(1));
            };
            desk.end();
            for thread in threads {
                thread.join().expect("no panic");
            }
            is_idle
        });
        assert_eq!(is_idle, Some(vec![]), "waits for {what}");
    }
}

/// Two threads that wait for room before a long record that is picked have no place. With one
/// in its hands, the first of them could never go on: others can have all places.
#[test]
fn threads_that_wait_have_no_place() {
    let long = "x".repeat(5 << 20);
    let text = format!("x\n{long}\n").repeat(2);
    let container: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(text.into_bytes()), 0, None));
    container.index(&Cancel::new()).expect("it reads");
    // It knows all of each chunk, so all records are picked.
    let test = ByChunk::new(starts_with_x(), |container, chunk, how| {
        answer(container, chunk, how, &*starts_with_x(), &|_| false).map(Some)
    });
    /// Fills all room with each record, and counts them: those that are begun, and those that
    /// are made. Without room no thread takes a chunk, so the first one waits for the second.
    struct Fills(AtomicUsize, AtomicUsize);
    impl Maker for Fills {
        fn needs_number(&self) -> bool {
            false
        }

        fn make(
            &self,
            _record: &Candidate<'_>,
            out: &mut Vec<u8>,
            _cancel: &Cancel,
        ) -> Result<Made, Error> {
            self.0.fetch_add(1, Ordering::SeqCst);
            wait_for("the other thread", || self.0.load(Ordering::SeqCst) > 1);
            out.resize(out.len() + (10 << 20), b'x');
            self.1.fetch_add(1, Ordering::SeqCst);
            Ok(Made::Outputs(1))
        }
    }
    let maker = Fills(AtomicUsize::new(0), AtomicUsize::new(0));
    let cancel = Cancel::new();
    let (desk, long) = (Desk::new(2, &cancel), LongRecords::default());
    let work = Work {
        container: &*container,
        choice: Choice::Matching {
            test: &*test,
            known: None,
        },
        maker: &maker,
        needs_number: false,
        end: container.extent().span.end,
        desk: &desk,
        alone: &Mutex::new(()),
        long: &long,
        is_one_thread: false,
    };
    let places = thread::scope(|scope| {
        let _ends = super::EndsThreads(&desk);
        for _ in 0..2 {
            scope.spawn(|| work.run());
        }
        // Both have made the outputs of their short record, and nobody writes them.
        wait_for("both threads to wait", || {
            maker.1.load(Ordering::SeqCst) == 2 && long.awake() == 0
        });
        long.taken()
    });
    assert_eq!(places, 0);
}

/// The text of a long record that is picked is read into the memory of its place.
#[test]
fn a_picked_record_has_the_memory_of_its_place() {
    let bytes = 5 << 20;
    let text = format!("1\n{}\n", "x".repeat(bytes));
    let container: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(text.into_bytes()), 0, None));
    container.index(&Cancel::new()).expect("it reads");
    // It knows all of the chunk, so nothing is walked for the export.
    let test = ByChunk::new(starts_with_x(), move |_, _, _| {
        Ok(Some(Answered {
            records: 2,
            matches: vec![0b10],
            open: vec![0],
            valid: vec![0],
            starts: vec![0, 2],
            is_open_ended: false,
        }))
    });
    let cancel = Cancel::new();
    let (desk, long) = (Desk::new(1, &cancel), LongRecords::default());
    let given: Arc<Mutex<Vec<(Use, usize)>>> = Arc::default();
    let log = Arc::clone(&given);
    let before = move |usage, bytes, _: &LongRecords| lock(&log).push((usage, bytes));
    assert!(long.before_giving.0.set(Box::new(before)).is_ok());
    let work = Work {
        container: &*container,
        choice: Choice::Matching {
            test: &*test,
            known: None,
        },
        maker: &Makes(1),
        needs_number: false,
        end: container.extent().span.end,
        desk: &desk,
        alone: &Mutex::new(()),
        long: &long,
        is_one_thread: true,
    };
    // Nobody writes, so the thread stops when it wants the third chunk.
    thread::scope(|scope| {
        let running = scope.spawn(|| work.run());
        let started = std::time::Instant::now();
        while !running.is_finished() && lock(&given).is_empty() {
            if started.elapsed() > PATIENCE {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(1));
        }
        desk.end();
    });
    assert_eq!(*lock(&given), [(Use::Long, bytes)]);
}

/// It waits for the writer after each chunk, and its memory stays.
#[test]
fn one_thread_uses_its_memory_again() {
    let text = ("x".repeat(5 << 20) + "\n").repeat(4);
    let container: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(text.into_bytes()), 0, None));
    let cancel = Cancel::new();
    let (desk, long) = (Desk::new(1, &cancel), LongRecords::default());
    let work = Work {
        container: &*container,
        choice: Choice::Every,
        maker: &Makes(1),
        needs_number: false,
        end: container.extent().span.end,
        desk: &desk,
        alone: &Mutex::new(()),
        long: &long,
        is_one_thread: true,
    };
    let written = thread::scope(|scope| {
        let _ends = super::EndsThreads(&desk);
        scope.spawn(|| work.run());
        let started = std::time::Instant::now();
        let mut written = 0;
        loop {
            match desk.next().expect("nothing fails") {
                Some(Next::Write(piece)) => written += piece.bytes.len(),
                Some(Next::Chunk(_)) => {}
                Some(Next::End) => break written,
                None => thread::sleep(std::time::Duration::from_millis(1)),
            }
            assert!(started.elapsed() < PATIENCE, "the export does not end");
        }
    });
    assert_eq!(written, 4);
    // One for the part of a line, and one for the long line.
    assert_eq!(long.made.load(Ordering::SeqCst), 2);
}

// ------------------------------------------------------------ pending changes

use changes::{Act, World};

use super::now::Changed;
use crate as base;
use crate::container::{Chunk, Chunks, Extent, Found, Progress, Record, SyntaxError, Walk, Walked};
use crate::kind::ContainerKind;
use crate::limits::LONG_RECORDS_AT_ONCE;
use crate::overlay::{Inserted, Laid, Look, Marks, Now};
use crate::source::ReadAt;

#[path = "../../../tests/pass_support/changes.rs"]
#[allow(dead_code, reason = "the tests of the pass use the rest")]
#[allow(
    clippy::duplicate_mod,
    reason = "that of the pass is private to its tests"
)]
mod changes;

/// What is asked of the changes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Question {
    Marks,
    Now,
}

/// Changes that tell when they are asked.
struct Told<F> {
    laid: Arc<dyn Laid>,
    told: F,
}

impl<F: Fn(Question) + Send + Sync> Laid for Told<F> {
    fn is_empty(&self) -> bool {
        self.laid.is_empty()
    }

    fn marks(&self, chunk: &Chunk, cancel: &Cancel) -> Result<Option<Arc<Marks>>, Error> {
        (self.told)(Question::Marks);
        self.laid.marks(chunk, cancel)
    }

    fn now(&self, record: &Record, look: Look, cancel: &Cancel) -> Result<Option<Now>, Error> {
        (self.told)(Question::Now);
        self.laid.now(record, look, cancel)
    }

    fn inserted(&self, cancel: &Cancel) -> Result<&[Inserted], Error> {
        self.laid.inserted(cancel)
    }

    fn deleted(&self) -> u64 {
        self.laid.deleted()
    }
}

/// A text of so many bytes.
fn text(bytes: usize) -> Vec<u8> {
    vec![b'x'; bytes]
}

/// A maker that is told of each record, and makes so many bytes of it.
struct Watches<F> {
    told: F,
    output: usize,
}

impl<F: Fn(&Candidate<'_>) + Send + Sync> Maker for Watches<F> {
    fn needs_number(&self) -> bool {
        false
    }

    fn make(
        &self,
        record: &Candidate<'_>,
        out: &mut Vec<u8>,
        _cancel: &Cancel,
    ) -> Result<Made, Error> {
        (self.told)(record);
        out.resize(out.len() + self.output, b'x');
        Ok(Made::Outputs(1))
    }
}

/// Each record that no walk shows has its place before anybody reads it, also before a bulk
/// change does that, and never a second one. So does each chunk with a long record before it is
/// asked what is touched in it.
#[test]
fn a_long_changed_record_has_a_place() {
    const MB: usize = 1 << 20;
    let file = [
        text(9),
        text(3 * MB),
        text(5 * MB),
        text(17 * MB),
        text(5 * MB),
        text(9),
        text(9),
    ];
    let container: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(file.join(&b'\n')), 0, None));
    container.index(&Cancel::new()).expect("it reads");
    let mut world = World::new(&container);
    let laid = world.act([
        Act::Set(0, text(8)),
        Act::Set(1, text(3 * MB + 1)),
        Act::Set(2, text(5 * MB + 1)),
        Act::Set(3, text(17 * MB + 1)),
        // These need more than in the file.
        Act::Set(4, text(17 * MB + 2)),
        Act::Set(5, text(2 * MB)),
        Act::Set(6, text(MB)),
    ]);
    let (alone, long) = (Mutex::new(()), LongRecords::default());
    let held = || (long.taken(), alone.try_lock().is_err());
    let asked: Mutex<Vec<(Question, (usize, bool))>> = Mutex::default();
    let laid = Told {
        laid: laid.laid,
        told: |question| lock(&asked).push((question, held())),
    };
    let made: Mutex<Vec<(u64, (usize, bool))>> = Mutex::default();
    let maker = Watches {
        told: |record: &Candidate<'_>| lock(&made).push((record.bytes, held())),
        output: 1,
    };
    let all = [
        (8, (0, false)),
        (3 * MB as u64 + 1, (1, false)),
        (5 * MB as u64 + 1, (1, false)),
        (17 * MB as u64 + 1, (1, true)),
        (17 * MB as u64 + 2, (1, true)),
        (2 * MB as u64, (1, false)),
        (MB as u64, (0, false)),
    ];
    let test = ByChunk::new(starts_with_x(), |container, chunk, how| {
        answer(container, chunk, how, &*starts_with_x(), &|_| false).map(Some)
    });
    let picked = Choice::Matching {
        test: &*test,
        known: None,
    };
    for choice in [Choice::Every, picked] {
        let cancel = Cancel::new();
        let desk = Desk::new(1, &cancel);
        let work = Work {
            container: &*container,
            choice,
            maker: &maker,
            needs_number: false,
            end: container.extent().span.end,
            desk: &desk,
            alone: &alone,
            long: &long,
            is_one_thread: true,
        };
        write_all(
            &work,
            Some(
                &Changed::of(&laid, &Cancel::new())
                    .expect("it reads")
                    .expect("there are some"),
            ),
        );
        assert_eq!(std::mem::take(&mut *lock(&made)), all);
        let asked = std::mem::take(&mut *lock(&asked));
        let of = |wanted| {
            let asked = asked
                .iter()
                .filter(move |(question, _)| *question == wanted);
            asked.map(|(_, held)| *held).collect::<Vec<_>>()
        };
        // The chunks with records, of which the last one has no long record.
        let marks = [(1, false), (1, true), (1, false), (0, false)];
        assert_eq!(of(Question::Marks), marks);
        let mut before = all.map(|(_, held)| held);
        // As in the file.
        (before[4], before[5]) = ((1, false), (0, false));
        assert_eq!(of(Question::Now), before);
    }
}

/// No record follows the long line that ends the file.
#[test]
fn the_last_line_of_a_file_can_be_long() {
    let mut file = vec![text(100 << 10); 45];
    file.push(text(5 << 20));
    let container: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(file.join(&b'\n')), 0, None));
    container.index(&Cancel::new()).expect("it reads");
    let long = LongRecords::default();
    let asked: Mutex<Vec<usize>> = Mutex::default();
    let laid = Told {
        laid: World::new(&container).act([Act::Set(0, text(1))]).laid,
        told: |question| {
            if question == Question::Marks {
                lock(&asked).push(long.taken());
            }
        },
    };
    let cancel = Cancel::new();
    let desk = Desk::new(1, &cancel);
    let work = Work {
        container: &*container,
        choice: Choice::Every,
        maker: &Makes(1),
        needs_number: false,
        end: container.extent().span.end,
        desk: &desk,
        alone: &Mutex::new(()),
        long: &long,
        is_one_thread: true,
    };
    assert_eq!(
        write_all(
            &work,
            Changed::of(&laid, &Cancel::new())
                .expect("it reads")
                .as_ref()
        ),
        46
    );
    // The chunk of short lines, the one in which the long one starts, and the one in which it
    // ends: behind that nobody knows a number that would show that no record starts there.
    assert_eq!(*lock(&asked), [0, 1, 0]);
}

/// A record slightly above 4 MiB, in a chunk that is not much larger than others. In a document
/// it need not be the last one.
#[test]
fn a_record_slightly_above_a_chunk_has_a_place_for_its_marks() {
    let short = |count: usize| vec!["1234567"; count].join(",");
    let slightly = |more: usize| format!("\"{}\"", "x".repeat((4 << 20) - 2 + more));
    let of_lines = |text: String| -> Arc<dyn Container> {
        Arc::new(Lines::new(
            Arc::new(text.replace(',', "\n").into_bytes()),
            0,
            None,
        ))
    };
    let of_items = |text: String| -> Arc<dyn Container> {
        let text = format!("[{text}]").into_bytes();
        Containers::new()
            .document(Arc::new(text), 0)
            .expect("it opens")
    };
    let long = slightly(9);
    let first = [&long, &short(40)[..]].join(",");
    let middle = [&short(20)[..], &long, &short(20)].join(",");
    let last = [&short(40)[..], &long].join(",");
    // Exactly 4 MiB is not long yet.
    let border = [&short(20)[..], &slightly(0), &short(20)].join(",");
    let ordinary = vec!["x".repeat(1_000); 4_500].join(",");
    // The index knows how many records these chunks have: lines of one byte, their line end,
    // leave the least room to tell.
    let empty = [&",".repeat(30)[..], &slightly(1), ",", &ordinary].concat();
    let then_more = [&middle[..], &ordinary].join(",");
    let quoted = vec![format!("\"{}\"", "x".repeat(1_000)); 4_500].join(",");
    for (what, container, is_long) in [
        ("lines, first", of_lines(first.clone()), true),
        ("lines, middle", of_lines(middle.clone()), true),
        ("lines, last", of_lines(last.clone()), true),
        ("lines, border", of_lines(border.clone()), false),
        ("lines, empty ones", of_lines(empty), true),
        ("lines, a further chunk", of_lines(then_more), true),
        ("lines, ordinary", of_lines(ordinary), false),
        ("items, first", of_items(first), true),
        ("items, middle", of_items(middle), true),
        ("items, last", of_items(last), true),
        ("items, border", of_items(border), false),
        // More than 5 MiB, and the middle lies in a short one.
        (
            "items, not in the middle",
            of_items([slightly(9), slightly(0), slightly(0)].join(",")),
            true,
        ),
        ("items, ordinary", of_items(quoted), false),
    ] {
        container.index(&Cancel::new()).expect("it reads");
        let room = LongRecords::default();
        let asked: Mutex<Vec<usize>> = Mutex::default();
        let laid = Told {
            laid: World::new(&container).act([Act::Set(0, text(1))]).laid,
            told: |question| {
                if question == Question::Marks {
                    lock(&asked).push(room.taken());
                }
            },
        };
        let cancel = Cancel::new();
        let desk = Desk::new(1, &cancel);
        let work = Work {
            container: &*container,
            choice: Choice::Every,
            maker: &Makes(1),
            needs_number: false,
            end: container.extent().span.end,
            desk: &desk,
            alone: &Mutex::new(()),
            long: &room,
            is_one_thread: true,
        };
        write_all(
            &work,
            Changed::of(&laid, &Cancel::new())
                .expect("it reads")
                .as_ref(),
        );
        assert_eq!(lock(&asked)[0], usize::from(is_long), "{what}");
    }
}

/// Others have all places but one. A record that needs a larger one than in the file gives
/// the first one back before it asks again.
#[test]
fn a_changed_record_never_waits_for_a_second_place() {
    let file = [text(5 << 20), text(1)].join(&b'\n');
    let container: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(file), 0, None));
    container.index(&Cancel::new()).expect("it reads");
    let laid = World::new(&container)
        .act([Act::Set(0, text(17 << 20))])
        .laid;
    let cancel = Cancel::new();
    let desk = Desk::new(1, &cancel);
    let (alone, long) = (Mutex::new(()), LongRecords::default());
    let work = Work {
        container: &*container,
        choice: Choice::Every,
        maker: &Makes(1),
        needs_number: false,
        end: container.extent().span.end,
        desk: &desk,
        alone: &alone,
        long: &long,
        is_one_thread: true,
    };
    let others = Walk {
        cancel: &cancel,
        alone: &alone,
        long: &long,
    };
    let _places =
        [(); LONG_RECORDS_AT_ONCE - 1].map(|()| others.hold_long().expect("there is one"));
    assert_eq!(
        write_all(
            &work,
            Changed::of(&*laid, &Cancel::new())
                .expect("it reads")
                .as_ref()
        ),
        2
    );
}

/// A record above 64 MiB is not read, and takes no place for that.
#[test]
fn a_record_that_is_not_read_has_no_place() {
    let file = [text(65 << 20), text(1)].join(&b'\n');
    let container: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(file), 0, None));
    container.index(&Cancel::new()).expect("it reads");
    let long = LongRecords::default();
    let asked: Mutex<Vec<usize>> = Mutex::default();
    let laid = Told {
        laid: World::new(&container).act([Act::Set(0, text(2))]).laid,
        told: |question| {
            if question == Question::Now {
                lock(&asked).push(long.taken());
            }
        },
    };
    let cancel = Cancel::new();
    let desk = Desk::new(1, &cancel);
    let work = Work {
        container: &*container,
        choice: Choice::Every,
        maker: &Makes(1),
        needs_number: false,
        end: container.extent().span.end,
        desk: &desk,
        alone: &Mutex::new(()),
        long: &long,
        is_one_thread: true,
    };
    assert_eq!(
        write_all(
            &work,
            Changed::of(&laid, &Cancel::new())
                .expect("it reads")
                .as_ref()
        ),
        2
    );
    assert_eq!(*lock(&asked), [0]);
}

/// Then nobody asks for each chunk.
#[test]
fn nothing_is_asked_without_changes() {
    assert!(
        Changed::of(&crate::overlay::Untouched, &Cancel::new())
            .expect("it reads")
            .is_none()
    );
}

/// Runs one thread and writes what it makes, to nowhere.
fn write_all(work: &Work<'_>, changed: Option<&Changed<'_>>) -> usize {
    thread::scope(|scope| {
        let _ends = super::EndsThreads(work.desk);
        scope.spawn(|| work.run_over(changed));
        let started = std::time::Instant::now();
        let mut written = 0;
        loop {
            match work.desk.next().expect("nothing fails") {
                Some(Next::Write(piece)) => written += piece.bytes.len(),
                Some(Next::Chunk(_)) => {}
                Some(Next::End) => break written,
                None => thread::sleep(std::time::Duration::from_millis(1)),
            }
            assert!(started.elapsed() < PATIENCE, "the export does not end");
        }
    })
}

/// Whoever waits for room or for his turn has no place: with one in his hands he could keep
/// the first chunk from its own.
#[test]
fn threads_that_wait_before_a_changed_record_have_no_place() {
    let long = || "x".repeat(5 << 20);
    // The room is full after the first record of each chunk, or after a new one behind it.
    let changed = |acts: &[usize]| acts.iter().map(|&at| Act::Set(at, text(5 << 20))).collect();
    let new = |after| Act::Insert(Some(after), text(1));
    let both = format!("x\n{0}\nx\n{0}\n", long());
    // Here the first chunk has no long record: with one it may wait, and holds its place.
    let one = format!("x\n{0}\n{0}\nx\n{1}\n", "y".repeat(3 << 20), long());
    let test = ByChunk::new(starts_with_x(), |container, chunk, how| {
        answer(container, chunk, how, &*starts_with_x(), &|_| false).map(Some)
    });
    let picked = Choice::Matching {
        test: &*test,
        known: None,
    };
    let cases: [(&str, &str, Choice<'_>, Vec<Act>, usize); 4] = [
        ("walked", &both, Choice::Every, changed(&[1, 3]), 2),
        ("picked", &both, picked, changed(&[1, 3]), 2),
        ("new ones first", &both, picked, vec![new(0), new(2)], 2),
        ("new ones in a walk", &one, Choice::Every, vec![new(3)], 2),
    ];
    for (what, file, choice, acts, made_before) in cases {
        let file = file.as_bytes().to_vec();
        let container: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(file), 0, None));
        container.index(&Cancel::new()).expect("it reads");
        let laid = World::new(&container).act(acts).laid;
        let count = AtomicUsize::new(0);
        let maker = Watches {
            told: |_: &Candidate<'_>| {
                count.fetch_add(1, Ordering::SeqCst);
                // The first output fills the room of both, so both must have a chunk by then.
                wait_for("both threads to have a chunk", || {
                    count.load(Ordering::SeqCst) >= 2
                });
            },
            output: 10 << 20,
        };
        let cancel = Cancel::new();
        let (desk, long) = (Desk::new(2, &cancel), LongRecords::default());
        let work = Work {
            container: &*container,
            choice,
            maker: &maker,
            needs_number: false,
            end: container.extent().span.end,
            desk: &desk,
            alone: &Mutex::new(()),
            long: &long,
            is_one_thread: false,
        };
        let changed = Changed::of(&*laid, &Cancel::new())
            .expect("it reads")
            .expect("there are some");
        let places = thread::scope(|scope| {
            let _ends = super::EndsThreads(&desk);
            for _ in 0..2 {
                scope.spawn(|| work.run_over(Some(&changed)));
            }
            // Nobody writes.
            wait_for("both threads to wait", || {
                count.load(Ordering::SeqCst) >= made_before && long.awake() == 0
            });
            long.taken()
        });
        assert_eq!((places, count.into_inner()), (0, made_before), "{what}");
    }
}

/// Counts the bytes that are read.
struct Counts(Vec<u8>, AtomicUsize);

impl ReadAt for Counts {
    fn size(&self) -> u64 {
        self.0.size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let read = self.0.read_at(offset, buffer)?;
        self.1.fetch_add(read, Ordering::SeqCst);
        Ok(read)
    }
}

/// A chunk of a document can have 64 records of any size. The walk is given up once.
#[test]
fn a_chunk_of_long_changed_records_is_read_once() {
    const RECORDS: usize = 12;
    let item = format!("\"{}\"", "x".repeat(9 << 18));
    let bytes = format!("[{}]", vec![item; RECORDS].join(","));
    let size = bytes.len();
    let counts = Arc::new(Counts(bytes.into_bytes(), AtomicUsize::new(0)));
    let source: Arc<dyn ReadAt> = Arc::<Counts>::clone(&counts);
    let container = Containers::new().document(source, 0).expect("it opens");
    container.index(&Cancel::new()).expect("it reads");
    assert_eq!(container.chunks().known, 1);
    let mut world = World::new(&container);
    let laid = world.act((0..RECORDS).map(|at| Act::Set(at, text(3)))).laid;
    counts.1.store(0, Ordering::SeqCst);
    let cancel = Cancel::new();
    let (desk, long) = (Desk::new(1, &cancel), LongRecords::default());
    let work = Work {
        container: &*container,
        choice: Choice::Every,
        maker: &Makes(1),
        needs_number: true,
        end: container.extent().span.end,
        desk: &desk,
        alone: &Mutex::new(()),
        long: &long,
        is_one_thread: true,
    };
    let written = write_all(
        &work,
        Changed::of(&*laid, &Cancel::new())
            .expect("it reads")
            .as_ref(),
    );
    assert_eq!(written, RECORDS);
    let read = counts.1.load(Ordering::SeqCst);
    assert!(read < 2 * size, "{read} of {size}");
}

/// The file grows behind a long changed record while the export runs.
#[test]
fn growth_behind_a_long_changed_record() {
    let old = format!("1\n{}\n3\n", "x".repeat(3 << 20)).into_bytes();
    let lines = Arc::new(Lines::new(Arc::new(old.clone()), 0, None));
    let container = dynamic(&lines);
    container.index(&Cancel::new()).expect("it reads");
    let laid = World::new(&container).act([Act::Set(1, text(2))]).laid;
    let grown = [&old[..], b"4\n5\n"].concat();
    let laid = Told {
        laid,
        told: |question| {
            if question == Question::Marks && lines.extent().span.end < grown.len() as u64 {
                grow(&lines, grown.clone());
            }
        },
    };
    let cancel = Cancel::new();
    let (desk, long) = (Desk::new(1, &cancel), LongRecords::default());
    let work = Work {
        container: &*container,
        choice: Choice::Every,
        maker: &Makes(1),
        needs_number: false,
        end: old.len() as u64,
        desk: &desk,
        alone: &Mutex::new(()),
        long: &long,
        is_one_thread: true,
    };
    // The second time the chunk has the new records from the start.
    for _ in 0..2 {
        let desk = Desk::new(1, &cancel);
        let work = Work {
            desk: &desk,
            ..copy_of(&work)
        };
        assert_eq!(
            write_all(
                &work,
                Changed::of(&laid, &Cancel::new())
                    .expect("it reads")
                    .as_ref()
            ),
            3
        );
    }
}

fn copy_of<'a>(work: &Work<'a>) -> Work<'a> {
    Work { ..*work }
}

/// A container whose chunks begin with lower numbers the further they are.
struct Backwards(Arc<dyn Container>);

impl Container for Backwards {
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
        self.0.records(query, cancel)
    }

    fn chunks(&self) -> Chunks {
        self.0.chunks()
    }

    fn chunk(&self, index: u64) -> Option<Chunk> {
        let chunk = self.0.chunk(index)?;
        Some(Chunk {
            first: Some(1_000 - index),
            ..chunk
        })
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

/// Numbers that go down are no chunk without a record: its changes would be left out without
/// a word.
#[test]
fn numbers_that_go_down_are_a_fault() {
    let file = vec![text(1 << 20); 9].join(&b'\n');
    let lines: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(file), 0, None));
    lines.index(&Cancel::new()).expect("it reads");
    let laid = World::new(&lines).act([Act::Set(0, text(1))]).laid;
    let container: Arc<dyn Container> = Arc::new(Backwards(lines));
    let work = Ordered {
        container: &container,
        laid: &laid,
        choice: Choice::Every,
        maker: &Makes(1),
        frame: &Frame {
            lead: b"",
            ..frame()
        },
        threads: NonZeroUsize::MIN,
        progress: &mut |_| (),
        before_finish: &mut || Ok(()),
    };
    let done = export_made(work, To::Stream(&mut Vec::new()), &Cancel::new());
    assert!(matches!(done, Err(Error::Fault)), "{done:?}");
}

/// A preview has a place for a long record, also for one with changes, and none for the others.
#[test]
fn a_long_record_of_a_preview_has_a_place() {
    const MB: usize = 1 << 20;
    let file = [text(9), text(5 * MB), text(17 * MB), text(9)].join(&b'\n');
    let lines: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(file), 0, None));
    lines.index(&Cancel::new()).expect("it reads");
    let laid = World::new(&lines).act([Act::Set(3, text(6 * MB))]).laid;
    let held: Mutex<Vec<(u64, usize, bool)>> = Mutex::default();
    let maker = Watches {
        told: |record: &Candidate<'_>| {
            let (alone, long) = &*super::preview::ROOM;
            lock(&held).push((record.bytes, long.taken(), alone.try_lock().is_err()));
        },
        output: 1,
    };
    let mut rows = every_row(Arc::clone(&lines), Arc::clone(&laid));
    let most = First {
        records: 9,
        outputs: 9,
        bytes: 99,
    };
    let frame = Frame {
        lead: b"",
        ..frame()
    };
    let made = first_of_rows(
        &*lines,
        &*laid,
        &mut *rows,
        &maker,
        &frame,
        most,
        &Cancel::new(),
    );
    assert_eq!(made.expect("it reads").looked, 4);
    let [mb5, mb6, mb17] = [5, 6, 17].map(|size| (size * MB) as u64);
    // No other test makes a preview of a long record in this process.
    assert_eq!(
        *lock(&held),
        [
            (9, 0, false),
            (mb5, 1, false),
            (mb17, 1, true),
            (mb6, 1, false)
        ]
    );
}
