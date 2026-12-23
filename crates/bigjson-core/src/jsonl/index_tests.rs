//! The index while it is being built: the order of its chunks, stopping it, and
//! questions that come meanwhile. And what happens to it when the file grows.

use std::fs;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use rayon::ThreadPool;

use super::test_sources::Watched;
use super::{Lines, Sizes};
use crate::cancel::Cancel;
use crate::container::{Container, Direction, End, Found, Place, Query};
use crate::error::{Error, ErrorCode};
use crate::record::RecordNumber;
use crate::source::{Identity, ReadAt, SourceFile};
use crate::span::Span;

const CHUNK: u64 = 64;

/// How long a test waits for another thread before it fails.
const PATIENCE: Duration = Duration::from_secs(60);

/// Chunks of 64 bytes, each read at once.
fn small(bytes: Arc<dyn ReadAt>) -> Lines {
    with_chunks(bytes, CHUNK)
}

fn with_chunks(bytes: Arc<dyn ReadAt>, chunk_bytes: u64) -> Lines {
    let sizes = Sizes {
        chunk_bytes,
        read_bytes: chunk_bytes,
        ..Sizes::default()
    };
    Lines::with_sizes(bytes, 0, None, sizes)
}

/// The chunk whose lines are counted by a read at `offset`: such a read starts
/// one byte before its chunk.
fn chunk_at(offset: u64) -> u64 {
    (offset + 1) / CHUNK
}

/// Ten chunks of lines of 8 bytes.
fn ten_chunks() -> Vec<u8> {
    b"1234567\n".repeat(80)
}

fn pool(threads: usize) -> ThreadPool {
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .expect("the threads start")
}

fn ask(lines: &Lines, from: Place, direction: Direction, count: usize) -> Found {
    let query = Query {
        from,
        direction,
        count,
        inclusive: true,
    };
    lines.records(&query, &Cancel::new()).expect("it reads")
}

#[test]
fn numbers_before_the_index_are_estimates() {
    let cancel = Cancel::new();
    let (reads, signal) = (Mutex::new(0), cancel.clone());
    let source = Watched::new(b"123456789\n".repeat(1_000), move |_, _| {
        let mut reads = reads.lock().expect("no thread panicked");
        *reads += 1;
        if *reads == 2 {
            signal.cancel();
        }
        Ok(())
    });
    let lines = with_chunks(source, 1_000);
    let error = pool(1)
        .install(|| lines.index(&cancel))
        .expect_err("it stops");
    assert_eq!(error.code(), ErrorCode::Cancelled);
    assert_eq!(lines.progress().bytes, 2_000);

    let found = ask(&lines, Place::Offset(5_000), Direction::Forward, 20);
    let numbers: Vec<u64> = found
        .records
        .iter()
        .map(|record| match record.number {
            RecordNumber::Estimate(number) => number,
            other => panic!("{other:?} is no estimate"),
        })
        .collect();
    assert!((451..=551).contains(&numbers[0]), "{}", numbers[0]);
    assert!(numbers.windows(2).all(|pair| pair[1] == pair[0] + 1));

    // The first two chunks are exact, and what follows counts on from there.
    let border = ask(&lines, Place::Number(200), Direction::Forward, 2);
    assert_eq!(border.records[0].number, RecordNumber::Exact(200));
    assert_eq!(border.records[1].number, RecordNumber::Estimate(201));
    let pending = ask(&lines, Place::Number(201), Direction::Forward, 2);
    assert_eq!((pending.records.len(), pending.end), (0, End::Pending));
}

#[test]
fn questions_are_answered_while_the_index_runs() {
    let (blocked, is_blocked) = mpsc::channel();
    let (go_on, may_go_on) = mpsc::channel::<()>();
    let gate = Mutex::new((0, may_go_on));
    let source = Watched::new(ten_chunks(), move |_, _| {
        // Only the index reads on a thread of a pool here.
        if rayon::current_thread_index().is_some() {
            let mut gate = gate.lock().expect("no thread panicked");
            gate.0 += 1;
            if gate.0 == 2 {
                blocked.send(()).expect("the test waits");
                // An error means that the test is over.
                let _ = gate.1.recv();
            }
        }
        Ok(())
    });
    let lines = small(source);
    let pool = pool(1);
    thread::scope(|scope| {
        let index = scope.spawn(|| pool.install(|| lines.index(&Cancel::new())));
        is_blocked.recv_timeout(PATIENCE).expect("the index reads");
        let end = Place::Offset(lines.extent().at(1.0));
        let last = ask(&lines, end, Direction::Forward, 1);
        let progress = lines.progress();
        // Before the first check, so that a failure does not block the test.
        drop(go_on);
        assert_eq!(last.records[0].text(), Some(Span::new(632, 639)));
        assert_eq!(last.end, End::End);
        assert_eq!((progress.done, progress.bytes), (false, CHUNK));
        index
            .join()
            .expect("the thread ends")
            .expect("the index is built");
    });
    assert!(lines.progress().done);
}

#[test]
fn the_focus_goes_first() {
    let read = Arc::new(Mutex::new(Vec::new()));
    let notes = Arc::clone(&read);
    let source = Watched::new(ten_chunks(), move |offset, _| {
        let mut notes = notes.lock().expect("no thread panicked");
        notes.push(chunk_at(offset));
        Ok(())
    });
    let lines = small(source);
    lines.focus(8 * CHUNK + 5);
    pool(1)
        .install(|| lines.index(&Cancel::new()))
        .expect("it reads");
    let read = read.lock().expect("no thread panicked");
    assert_eq!(*read, [8, 9, 7, 6, 5, 4, 3, 2, 1, 0]);
}

#[test]
fn cancel_keeps_what_is_there() {
    let cancel = Cancel::new();
    let read = Arc::new(Mutex::new(Vec::new()));
    let (notes, signal) = (Arc::clone(&read), cancel.clone());
    let source = Watched::new(ten_chunks(), move |offset, _| {
        let mut notes = notes.lock().expect("no thread panicked");
        notes.push(chunk_at(offset));
        if notes.len() == 3 {
            signal.cancel();
        }
        Ok(())
    });
    let lines = small(source);
    let pool = pool(1);
    let error = pool.install(|| lines.index(&cancel)).expect_err("it stops");
    assert_eq!(error.code(), ErrorCode::Cancelled);
    assert_eq!(*read.lock().expect("no thread panicked"), [0, 1, 2]);
    assert_eq!(lines.progress().bytes, 3 * CHUNK);
    pool.install(|| lines.index(&Cancel::new()))
        .expect("it reads");
    let read = read.lock().expect("no thread panicked");
    assert_eq!(*read, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(lines.progress().records, 80);
}

#[test]
fn two_callers_both_return() {
    let read = Arc::new(Mutex::new(Vec::new()));
    let notes = Arc::clone(&read);
    let source = Watched::new(ten_chunks(), move |offset, _| {
        let mut notes = notes.lock().expect("no thread panicked");
        notes.push(chunk_at(offset));
        Ok(())
    });
    let lines = small(source);
    let start = Barrier::new(2);
    thread::scope(|scope| {
        let call = || {
            let pool = pool(2);
            start.wait();
            pool.install(|| lines.index(&Cancel::new()))
                .map(|()| lines.progress())
        };
        for caller in [scope.spawn(call), scope.spawn(call)] {
            let progress = caller.join().expect("the thread ends").expect("it reads");
            assert!(progress.done);
            assert_eq!(progress.records, 80);
        }
    });
    let mut read = read.lock().expect("no thread panicked").clone();
    read.sort_unstable();
    assert_eq!(read, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
}

#[test]
fn a_failed_read_is_reported_and_tried_again() {
    let failures = Mutex::new(1);
    let source = Watched::new(ten_chunks(), move |offset, _| {
        let mut failures = failures.lock().expect("no thread panicked");
        if chunk_at(offset) == 5 && *failures > 0 {
            *failures -= 1;
            return Err(Error::Read(io::Error::other("the disk is gone")));
        }
        Ok(())
    });
    let lines = small(source);
    let error = lines.index(&Cancel::new()).expect_err("a read fails");
    assert_eq!(error.code(), ErrorCode::ReadFailed);
    lines.index(&Cancel::new()).expect("it reads");
    assert_eq!(lines.progress().records, 80);
}

#[test]
fn a_line_longer_than_many_chunks_is_not_read_again() {
    let long = vec![b'x'; 100 * 64];
    let bytes = [b"ab\n", &long[..], b"\nend\n"].concat();
    let reads = Arc::new(Mutex::new(0));
    let counter = Arc::clone(&reads);
    let source = Watched::new(bytes, move |_, _| {
        *counter.lock().expect("no thread panicked") += 1;
        Ok(())
    });
    let lines = small(source);
    lines.index(&Cancel::new()).expect("it reads");
    *reads.lock().expect("no thread panicked") = 0;
    let found = ask(&lines, Place::Record(3), Direction::Forward, 1);
    assert_eq!(found.records[0].text(), Some(Span::new(3, 6_403)));
    let found = ask(&lines, Place::Record(6_404), Direction::Backward, 3);
    assert_eq!(found.records.len(), 3);
    let reads = *reads.lock().expect("no thread panicked");
    assert!(reads < 20, "{reads} reads");
}

/// Grows a file. Only the size of the identity matters without a cache.
fn grow(lines: &Lines, bytes: Vec<u8>) {
    let identity = Identity {
        size: bytes.size(),
        modified: SystemTime::UNIX_EPOCH,
        head: [0; 32],
        tail: [0; 32],
    };
    lines.grow(Arc::new(bytes), identity);
}

#[test]
fn the_last_line_goes_on() {
    let lines = small(Arc::new(b"1\n2".to_vec()));
    lines.index(&Cancel::new()).expect("it reads");
    grow(&lines, b"1\n23\n4\n".to_vec());
    // Known already, although the index is not complete.
    let second = ask(&lines, Place::Number(2), Direction::Forward, 1);
    assert_eq!(second.records[0].text(), Some(Span::new(2, 4)));
    assert_eq!(second.records[0].number, RecordNumber::Exact(2));
    lines.index(&Cancel::new()).expect("it reads");
    assert_eq!(lines.progress().records, 3);
    let second = ask(&lines, Place::Number(2), Direction::Forward, 1);
    assert_eq!(second.records[0].text(), Some(Span::new(2, 4)));
}

#[test]
fn new_lines_are_counted() {
    let lines = small(Arc::new(b"{}\n".repeat(100)));
    lines.index(&Cancel::new()).expect("it reads");
    assert_eq!(lines.progress().records, 100);
    grow(&lines, b"{}\n".repeat(150));
    let progress = lines.progress();
    assert_eq!((progress.records, progress.done), (100, false));
    lines.index(&Cancel::new()).expect("it reads");
    let progress = lines.progress();
    assert_eq!((progress.records, progress.done), (150, true));
}

#[test]
fn a_running_index_goes_into_the_new_part() {
    let (blocked, is_blocked) = mpsc::channel();
    let (go_on, may_go_on) = mpsc::channel::<()>();
    let gate = Mutex::new(may_go_on);
    // The last chunk is not full, and it is the one that is being read.
    let old = [&ten_chunks()[..], b"12"].concat();
    let source = Watched::new(old, move |offset, _| {
        if chunk_at(offset) == 10 {
            blocked.send(()).expect("the test waits");
            // An error means that the test is over.
            let _ = gate.lock().expect("no thread panicked").recv();
        }
        Ok(())
    });
    let lines = small(source);
    lines.focus(10 * CHUNK);
    let pool = pool(1);
    thread::scope(|scope| {
        let index = scope.spawn(|| pool.install(|| lines.index(&Cancel::new())));
        is_blocked.recv_timeout(PATIENCE).expect("the index reads");
        grow(&lines, b"1234567\n".repeat(200));
        drop(go_on);
        index
            .join()
            .expect("the thread ends")
            .expect("the index is built");
    });
    let progress = lines.progress();
    assert_eq!((progress.records, progress.done), (200, true));
    assert_eq!(progress.bytes, 1_600);
}

#[test]
fn an_old_window_reads_the_old_source() {
    let lines = small(Arc::new(b"1\n".to_vec()));
    let old = lines.bytes();
    grow(&lines, b"1\n2\n".to_vec());
    assert_eq!(old.size(), 2);
    assert_eq!(lines.bytes().size(), 4);
    assert_eq!(lines.extent().span, Span::new(0, 4));
}

#[test]
fn a_number_in_a_file_that_was_changed_in_place_is_answered() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("file");
    fs::write(&path, b"1234567\n".repeat(100)).expect("it writes");
    let source = SourceFile::open(&path).expect("it opens");
    let lines = Arc::new(Lines::new(Arc::new(source), 0, None));
    lines.index(&Cancel::new()).expect("it reads");
    fs::write(&path, b"x".repeat(800)).expect("it writes");

    // On a thread of its own, so that a deadlock fails the test.
    let (answer, answered) = mpsc::channel();
    let asked = Arc::clone(&lines);
    thread::spawn(move || {
        let query = Query {
            from: Place::Number(50),
            direction: Direction::Forward,
            count: 1,
            inclusive: true,
        };
        let found = asked.records(&query, &Cancel::new());
        answer.send((found, asked.progress()))
    });
    let (found, progress) = answered
        .recv_timeout(Duration::from_secs(20))
        .expect("there is an answer");
    let error = found.expect_err("line 50 is gone");
    assert_eq!(error.code(), ErrorCode::Changed);
    assert!(progress.done);
}

/// Sets a flag when it is dropped, also by a panic.
struct SetOnDrop<'a>(&'a AtomicBool);

impl Drop for SetOnDrop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[test]
fn the_last_line_is_found_while_the_file_grows() {
    let whole = b"123456\r\n".repeat(400);
    let grown = AtomicBool::new(false);
    let lines = small(Arc::new(whole[..1].to_vec()));
    let pool = pool(1);
    let started = Instant::now();
    let ask_until_grown = |direction| {
        let query = Query {
            from: Place::Number(u64::MAX),
            direction,
            count: 3,
            inclusive: true,
        };
        while !grown.load(Ordering::Relaxed) {
            assert!(started.elapsed() < PATIENCE, "the file still grows");
            // No error: the file only grew.
            let found = lines.records(&query, &Cancel::new()).expect("it reads");
            for record in found.records {
                assert_eq!(record.start % 8, 0);
                let end = record.text_end.expect("a line has an end");
                assert!(record.start <= end, "{record:?}");
                assert_eq!(record.number, RecordNumber::Exact(record.start / 8 + 1));
            }
        }
    };
    thread::scope(|scope| {
        let readers = [Direction::Forward, Direction::Backward].repeat(2);
        let readers: Vec<_> = readers
            .into_iter()
            .map(|direction| scope.spawn(move || ask_until_grown(direction)))
            .collect();
        // The scope waits for the readers, also when something fails here.
        let done = SetOnDrop(&grown);
        for size in 2..=whole.len() {
            grow(&lines, whole[..size].to_vec());
            pool.install(|| lines.index(&Cancel::new()))
                .expect("it reads");
        }
        drop(done);
        for reader in readers {
            reader.join().expect("no reader panicked");
        }
    });
    assert_eq!(lines.progress().records, 400);
}
