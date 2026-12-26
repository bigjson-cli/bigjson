//! Walks over chunks of lines, and picking lines out of them.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex, MutexGuard, OnceLock, TryLockError, Weak, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use proptest::prelude::*;

use super::property_tests::{files, split};
use super::test_sources::Watched;
use super::{Lines, READ_BYTES, Sizes};
use crate::cancel::Cancel;
use crate::container::{Chunk, Container, LongRecords, MOVED_BYTES, Record, Use, Walk};
use crate::error::{Error, ErrorCode};
use crate::limits::{
    KIB, LONG_RECORD_ABOVE_BYTES, MIB, TESTED_ALONE_ABOVE_BYTES, TESTED_RECORD_MAX_BYTES,
};
use crate::record::RecordNumber;
use crate::source::{Identity, ReadAt};

/// How long a test waits for another thread before it fails.
const PATIENCE: Duration = Duration::from_secs(20);

fn with_sizes(bytes: Arc<dyn ReadAt>, first: u64, chunk_bytes: u64, read_bytes: u64) -> Lines {
    let sizes = Sizes {
        chunk_bytes,
        read_bytes,
        ..Sizes::default()
    };
    Lines::with_sizes(bytes, first, None, sizes)
}

/// Chunks of 64 bytes.
fn small(bytes: impl Into<Vec<u8>>) -> Lines {
    small_of(Arc::new(bytes.into()))
}

fn small_of(bytes: Arc<dyn ReadAt>) -> Lines {
    with_sizes(bytes, 0, 64, 64)
}

/// A record as a walk gave it, with its position and a copy of its text.
#[derive(Clone, Debug, PartialEq)]
struct Seen {
    record: Record,
    position: u32,
    text: Option<Vec<u8>>,
}

fn walk_with(lines: &Lines, chunk: &Chunk, cancel: &Cancel) -> Result<Vec<Seen>, Error> {
    let alone = Mutex::new(());
    let how = Walk {
        cancel,
        alone: &alone,
        long: &LongRecords::default(),
    };
    let mut seen = Vec::new();
    let count = lines.walk(chunk, how, &mut |walked| {
        assert_eq!(walked.key, None);
        seen.push(Seen {
            record: walked.record,
            position: walked.position,
            text: walked.text.map(<[u8]>::to_vec),
        });
        Ok(())
    })?;
    assert_eq!(count as usize, seen.len());
    Ok(seen)
}

fn walk(lines: &Lines, index: u64) -> Vec<Seen> {
    let chunk = lines.chunk(index).expect("there is such a chunk");
    assert_eq!(chunk.index, index);
    walk_with(lines, &chunk, &Cancel::new()).expect("it reads")
}

/// The records of `bytes` that start in `chunk`, with their texts. The numbers
/// are those of a chunk that knows its first one, or none.
fn expected(bytes: &[u8], first: u64, chunk: &Chunk) -> Vec<Seen> {
    split(bytes, first)
        .into_iter()
        .filter(|record| chunk.span.contains(record.start))
        .zip(0..)
        .map(|(record, position)| Seen {
            record,
            position,
            text: Some(bytes[record.text().expect("a line has an end").range()].to_vec()),
        })
        .collect()
}

fn without_numbers(mut seen: Vec<Seen>) -> Vec<Seen> {
    for one in &mut seen {
        one.record.number = RecordNumber::Unknown;
    }
    seen
}

/// Every chunk once, in an order that `order` decides.
fn shuffled(lines: &Lines, order: &[prop::sample::Index]) -> Vec<u64> {
    let mut left: Vec<u64> = (0..lines.chunks().known).collect();
    let mut order = order.iter().cycle();
    let mut result = Vec::new();
    while !left.is_empty() {
        let at = order.next().map_or(0, |index| index.index(left.len()));
        result.push(left.swap_remove(at));
    }
    result
}

fn identity(bytes: &[u8]) -> Identity {
    Identity {
        size: bytes.len() as u64,
        modified: SystemTime::UNIX_EPOCH,
        head: [0; 32],
        tail: [0; 32],
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn walks_give_every_record_once(
        (bytes, first) in files(),
        chunk_bytes in 16..=80_u64,
        read_bytes in 1..=100_u64,
        order in prop::collection::vec(any::<prop::sample::Index>(), 1..20),
        indexed in any::<bool>(),
    ) {
        let lines = with_sizes(Arc::new(bytes.clone()), first, chunk_bytes, read_bytes);
        if indexed {
            lines.index(&Cancel::new()).expect("it reads");
        }
        prop_assert!(lines.chunks().complete);
        let mut all = BTreeMap::new();
        let mut at = first;
        for index in 0..lines.chunks().known {
            let span = lines.chunk(index).expect("it is known").span;
            prop_assert_eq!(span.start, at);
            at = span.end;
        }
        prop_assert_eq!(at, bytes.len() as u64);
        prop_assert_eq!(lines.chunk(lines.chunks().known), None);

        for index in shuffled(&lines, &order) {
            let chunk = lines.chunk(index).expect("it is known");
            let seen = walk(&lines, index);
            let expected = expected(&bytes, first, &chunk);
            let exact = seen.iter().all(|one| one.record.number.exact().is_some());
            prop_assert!(chunk.first.is_none() || exact);
            if chunk.first.is_some() {
                prop_assert_eq!(&seen, &expected);
            } else {
                prop_assert!(seen.iter().all(|one| one.record.number.exact().is_none()));
                prop_assert_eq!(without_numbers(seen.clone()), without_numbers(expected));
            }
            all.insert(index, seen);
        }
        let starts: Vec<_> = all.values().flatten().map(|one| one.record.start).collect();
        let whole: Vec<_> = split(&bytes, first).iter().map(|record| record.start).collect();
        prop_assert_eq!(starts, whole);
        // The walks have built the index.
        super::property_tests::check(&lines, &bytes, first)?;
    }

    #[test]
    fn picked_lines_are_those_walked(
        (bytes, first) in files(),
        chunk_bytes in 16..=80_u64,
        read_bytes in 1..=100_u64,
        chosen in prop::collection::vec(any::<bool>(), 1..50),
        indexed in 0..3,
    ) {
        let lines = with_sizes(Arc::new(bytes.clone()), first, chunk_bytes, read_bytes);
        if indexed == 1 {
            lines.index(&Cancel::new()).expect("it reads");
        }
        let mut chosen = chosen.into_iter().cycle();
        for index in 0..lines.chunks().known {
            let chunk = lines.chunk(index).expect("it is known");
            let wanted: Vec<Record> = expected(&bytes, first, &chunk)
                .into_iter()
                .filter(|_| chosen.next() == Some(true))
                .map(|one| one.record)
                .collect();
            let all = expected(&bytes, first, &chunk);
            let positions: Vec<u32> = wanted
                .iter()
                .filter_map(|record| all.iter().find(|one| one.record == *record))
                .map(|one| one.position)
                .collect();
            let mut picked = lines
                .pick(&chunk, &positions, &Cancel::new())
                .expect("it reads");
            if chunk.first.is_none() {
                for (record, wanted) in picked.iter_mut().zip(&wanted) {
                    prop_assert_eq!(record.number.exact(), None);
                    record.number = wanted.number;
                }
            }
            prop_assert_eq!(&picked, &wanted);
            if indexed == 2 {
                walk(&lines, index);
            }
        }
    }

    #[test]
    fn an_offset_leads_to_its_chunk((bytes, first) in files(), chunk_bytes in 16..=80_u64) {
        let lines = with_sizes(Arc::new(bytes.clone()), first, chunk_bytes, 64);
        let known = lines.chunks().known;
        for offset in 0..bytes.len() as u64 + 3 {
            match lines.chunk_at(offset) {
                None => prop_assert_eq!(known, 0),
                Some(index) => {
                    let span = lines.chunk(index).expect("it is known").span;
                    let inside = offset.clamp(first, bytes.len() as u64 - 1);
                    prop_assert!(span.contains(inside), "{offset} in {span:?}");
                }
            }
        }
        prop_assert_eq!(lines.chunk_at(u64::MAX), known.checked_sub(1));
    }

    #[test]
    fn a_chunk_of_a_growing_file(
        (bytes, first) in files(),
        cut in any::<prop::sample::Index>(),
        chunk_bytes in 16..=80_u64,
        walked in prop::collection::vec(any::<bool>(), 1..20),
    ) {
        let first_byte = usize::try_from(first).expect("it is short");
        let cut = first_byte + cut.index(bytes.len() - first_byte + 1);
        let old = &bytes[..cut];
        let lines = with_sizes(Arc::new(old.to_vec()), first, chunk_bytes, 50);
        let old_chunks: Vec<_> = (0..lines.chunks().known)
            .filter_map(|index| lines.chunk(index))
            .collect();
        for (chunk, _) in old_chunks.iter().zip(walked.iter().cycle()).filter(|(_, walk)| **walk) {
            walk(&lines, chunk.index);
        }
        lines.grow(Arc::new(bytes.clone()), identity(&bytes));
        // A chunk as it was before still means the records that start in it.
        for chunk in &old_chunks {
            let seen = walk_with(&lines, chunk, &Cancel::new()).expect("it reads");
            prop_assert_eq!(
                without_numbers(seen),
                without_numbers(expected(&bytes, first, chunk))
            );
        }
        for index in 0..lines.chunks().known {
            let chunk = lines.chunk(index).expect("it is known");
            let seen = walk(&lines, index);
            prop_assert_eq!(
                without_numbers(seen),
                without_numbers(expected(&bytes, first, &chunk))
            );
        }
        super::property_tests::check(&lines, &bytes, first)?;
    }
}

/// Counts the reads, and keeps the length of the longest one.
fn counting(bytes: Vec<u8>) -> (Arc<dyn ReadAt>, Arc<AtomicU64>, Arc<AtomicUsize>) {
    let (reads, longest) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicUsize::new(0)));
    let (count, most) = (Arc::clone(&reads), Arc::clone(&longest));
    let source = Watched::new(bytes, move |_, length| {
        count.fetch_add(1, Ordering::Relaxed);
        most.fetch_max(length, Ordering::Relaxed);
        Ok(())
    });
    (source, reads, longest)
}

#[test]
fn a_walk_hands_back_the_index() {
    let (source, reads, _) = counting(b"1234567\n".repeat(80));
    let lines = with_sizes(source, 0, 64, 64);
    for index in [3, 0, 9, 1, 2, 8, 7, 4, 5, 6] {
        assert!(!lines.progress().done);
        assert_eq!(walk(&lines, index).len(), 8);
    }
    assert!(lines.progress().done);
    assert_eq!(lines.progress().records, 80);
    assert_eq!(lines.chunk(9).expect("it is there").first, Some(73));
    assert_eq!(walk(&lines, 9)[7].record.number, RecordNumber::Exact(80));
    reads.store(0, Ordering::Relaxed);
    lines.index(&Cancel::new()).expect("it reads");
    assert_eq!(reads.load(Ordering::Relaxed), 0);
}

#[test]
fn a_walk_and_the_index_share_the_work() {
    let bytes = b"123456\r\n1\n".repeat(400);
    let lines = small(bytes.clone());
    let (known, next) = (lines.chunks().known, AtomicU64::new(0));
    let (start, found) = (Barrier::new(4), Mutex::new(BTreeMap::new()));
    thread::scope(|scope| {
        scope.spawn(|| {
            let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build();
            start.wait();
            pool.expect("it starts")
                .install(|| lines.index(&Cancel::new()))
                .expect("it reads");
        });
        for _ in 0..3 {
            scope.spawn(|| {
                start.wait();
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    if index >= known {
                        break;
                    }
                    let seen = walk(&lines, index);
                    found
                        .lock()
                        .expect("no thread panicked")
                        .insert(index, seen);
                }
            });
        }
    });
    let found = found.into_inner().expect("no thread panicked");
    let starts: Vec<_> = found
        .values()
        .flatten()
        .map(|one| one.record.start)
        .collect();
    let whole: Vec<_> = split(&bytes, 0).iter().map(|record| record.start).collect();
    assert_eq!(starts, whole);
    super::property_tests::check(&lines, &bytes, 0).expect("the index is right");
}

#[test]
fn the_first_number_is_known_when_all_before_are_indexed() {
    let lines = small(b"1234567\n".repeat(80));
    let first = |index| lines.chunk(index).expect("it is there").first;
    assert_eq!(first(0), Some(1));
    walk(&lines, 0);
    assert_eq!(first(2), None);
    walk(&lines, 2);
    assert_eq!(first(2), None);
    walk(&lines, 1);
    assert_eq!(first(2), Some(17));
    assert_eq!(first(3), Some(25));
}

/// A number of bytes that is in memory.
fn size(bytes: u64) -> usize {
    usize::try_from(bytes).expect("it is in memory")
}

#[test]
fn a_very_large_line_is_not_read() {
    let long = size(65 * MIB);
    let mut bytes = b"1\n".to_vec();
    bytes.resize(2 + long, b'x');
    bytes.extend(b"\r\n3\n");
    let (source, _, longest) = counting(bytes);
    let lines = Lines::new(source, 0, None);
    let chunk = lines.chunk(0).expect("it is known");
    let alone = Mutex::new(());
    let how = Walk {
        cancel: &Cancel::new(),
        alone: &alone,
        long: &LongRecords::default(),
    };
    let count = lines.walk(&chunk, how, &mut |walked| {
        // What was read of it is gone again, so other threads may go on.
        assert_eq!(how.long.taken(), 0);
        assert!(!is_held(&alone));
        assert_eq!(walked.text.is_none(), walked.position == 1);
        Ok(())
    });
    assert_eq!(count.expect("it reads"), 2);
    let seen = walk(&lines, 0);
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[1].text, None);
    let end = 2 + long as u64;
    assert_eq!(seen[1].record.text_end, Some(end));
    // The line goes through the chunks up to the one that holds its end.
    let last = lines.chunk_at(end).expect("it is known");
    assert!(last > 10);
    for index in 1..last {
        assert_eq!(walk(&lines, index), []);
    }
    let seen = walk(&lines, last);
    assert_eq!(seen[0].text.as_deref(), Some(&b"3"[..]));
    assert_eq!(seen[0].record.number, RecordNumber::Exact(3));
    assert!(longest.load(Ordering::Relaxed) <= size(MIB));
}

#[test]
fn a_long_line_is_not_moved() {
    let long = size(5 * MIB);
    let mut bytes = vec![b'x'; long];
    bytes.extend(b"\n2\n3\n");
    let rest = "2\n3\n".len();
    let lines = with_sizes(Arc::new(bytes), 0, 8 * MIB, 64 * KIB);
    let chunk = lines.chunk(0).expect("it is known");
    let alone = Mutex::new(());
    let how = Walk {
        cancel: &Cancel::new(),
        alone: &alone,
        long: &LongRecords::default(),
    };
    // How many bytes were moved until each line was handed out.
    let mut moved = Vec::new();
    MOVED_BYTES.set(0);
    let count = lines.walk(&chunk, how, &mut |_| {
        moved.push(MOVED_BYTES.get());
        Ok(())
    });
    assert_eq!(count.expect("it reads"), 3);
    assert_eq!(moved[0], 0, "the long line was moved while it was read");
    assert!(moved[2] <= rest, "{moved:?}");

    // What is moved is counted: a line that is cut by the end of a piece is.
    let lines = with_sizes(Arc::new(b"123\n5678\n".to_vec()), 0, 64, 6);
    MOVED_BYTES.set(0);
    let seen = walk(&lines, 0);
    assert_eq!(seen[1].text.as_deref(), Some(&b"5678"[..]));
    assert_eq!(MOVED_BYTES.get(), 2);
}

#[test]
fn the_limits_count_the_text_alone() {
    let limit = size(TESTED_RECORD_MAX_BYTES);
    for (text, ends, is_read) in [
        (limit, &b"\r\n"[..], true),
        (limit, b"", true),
        (limit + 1, b"\n", false),
        (limit + 1, b"\r\n", false),
        (limit + 1, b"", false),
    ] {
        let mut bytes = vec![b'x'; text];
        bytes.extend(ends);
        let lines = Lines::new(Arc::new(bytes), 0, None);
        let chunk = lines.chunk(0).expect("it is known");
        let alone = Mutex::new(());
        let how = Walk {
            cancel: &Cancel::new(),
            alone: &alone,
            long: &LongRecords::default(),
        };
        let count = lines.walk(&chunk, how, &mut |walked| {
            assert_eq!(walked.record.text_end, Some(text as u64));
            assert_eq!(walked.text.map(<[u8]>::len), is_read.then_some(text));
            Ok(())
        });
        assert_eq!(count.expect("it reads"), 1);
        assert!(alone.try_lock().is_ok());
    }
}

#[test]
fn a_place_is_taken_for_the_last_line_alone() {
    let border = size(LONG_RECORD_ABOVE_BYTES);
    for (text, ends, places) in [
        // The chunk goes on behind the first two.
        (border - 10, &b"\n"[..], 0),
        (border - 10, b"\r\n", 0),
        (border, b"\n", 0),
        (border, b"", 0),
        // As long as the last byte can be one of the line.
        (border, b"\r\n", 1),
        (border + 1, b"\n", 1),
        // Read to its end before anybody has to know.
        (border + 1, b"", 0),
        (border + 2, b"", 1),
        (size(5 * MIB), b"\n", 1),
    ] {
        let mut bytes = vec![b'x'; text];
        bytes.extend(ends);
        bytes.extend(b"2\n3\n");
        if ends.is_empty() {
            bytes.truncate(text);
        }
        let lines = Lines::new(Arc::new(bytes), 0, None);
        let chunk = lines.chunk(0).expect("it is known");
        let how = Walk {
            cancel: &Cancel::new(),
            alone: &Mutex::new(()),
            long: &LongRecords::default(),
        };
        let mut taken = Vec::new();
        let count = lines.walk(&chunk, how, &mut |_| {
            taken.push(how.long.taken());
            Ok(())
        });
        assert_eq!(count.expect("it reads") as usize, taken.len());
        assert_eq!(taken[0], places, "{text} {ends:?}");
        // Whoever has a place never goes on with other lines.
        assert_eq!(taken.len(), if text < border { 3 } else { 1 });
        assert_eq!(how.long.taken(), 0);
    }
}

/// The memory of a line is bounded: 4 MiB of one that is not known to be long, and then that
/// of a place, which gets it back before others can have the place or the lock.
#[test]
fn each_line_has_its_memory() {
    let part = size(LONG_RECORD_ABOVE_BYTES) + 1;
    let (two, five, large) = (size(2 * MIB), size(5 * MIB), size(17 * MIB));
    let before_alone = size(TESTED_ALONE_ABOVE_BYTES);
    for (text, expected) in [
        (size(MIB) / 2, vec![]),
        (two, vec![(Use::Part, two + 2)]),
        (five, vec![(Use::Part, part), (Use::Long, five + 2)]),
        (
            large,
            vec![
                (Use::Part, part),
                (Use::Long, before_alone),
                (Use::Large, large + 2),
            ],
        ),
    ] {
        let mut bytes = vec![b'x'; text];
        bytes.extend(b"\r\n");
        let lines = Lines::new(Arc::new(bytes), 0, None);
        let chunk = lines.chunk(0).expect("it is known");
        let (alone, long) = (Arc::new(Mutex::new(())), LongRecords::default());
        let given: Arc<Mutex<Vec<(Use, usize)>>> = Arc::default();
        let (lock, log) = (Arc::clone(&alone), Arc::clone(&given));
        let before = move |usage: Use, bytes, room: &LongRecords| {
            assert_eq!(room.taken(), usize::from(bytes >= part), "{usage:?}");
            assert_eq!(
                is_held(&lock),
                bytes > before_alone - size(READ_BYTES),
                "{usage:?}"
            );
            log.lock().expect("no panic").push((usage, bytes));
        };
        assert!(long.before_giving.0.set(Box::new(before)).is_ok());
        let how = Walk {
            cancel: &Cancel::new(),
            alone: &alone,
            long: &long,
        };
        let count = lines.walk(&chunk, how, &mut |walked| {
            assert_eq!(walked.text.map(<[u8]>::len), Some(text));
            Ok(())
        });
        assert_eq!(count.expect("it reads"), 1);
        let given = given.lock().expect("no panic").clone();
        let is_near = |((usage, bytes), (wanted, most)): (&(Use, usize), &(Use, usize))| {
            usage == wanted && *bytes <= *most && *bytes + size(READ_BYTES) >= *most
        };
        assert_eq!(given.len(), expected.len(), "{text}: {given:?}");
        assert!(
            given.iter().zip(&expected).all(is_near),
            "{text}: {given:?}"
        );
    }
}

fn is_held(alone: &Mutex<()>) -> bool {
    matches!(alone.try_lock(), Err(TryLockError::WouldBlock))
}

#[test]
fn large_lines_are_held_one_at_a_time() {
    let mut line = vec![b'x'; size(TESTED_ALONE_ABOVE_BYTES + MIB)];
    line.push(b'\n');
    let lines = Lines::new(Arc::new(line.repeat(4)), 0, None);
    let (alone, inside, seen) = (Mutex::new(()), AtomicUsize::new(0), AtomicUsize::new(0));
    let start = Barrier::new(4);
    thread::scope(|scope| {
        for number in 0..4 {
            let (lines, alone, inside, seen, start) = (&lines, &alone, &inside, &seen, &start);
            let index = lines
                .chunk_at(number * line.len() as u64)
                .expect("it is known");
            scope.spawn(move || {
                let chunk = lines.chunk(index).expect("it is known");
                let how = Walk {
                    cancel: &Cancel::new(),
                    alone,
                    long: &LongRecords::default(),
                };
                start.wait();
                lines
                    .walk(&chunk, how, &mut |walked| {
                        assert!(walked.text.is_some());
                        assert_eq!(inside.fetch_add(1, Ordering::SeqCst), 0);
                        assert!(is_held(alone));
                        thread::yield_now();
                        assert_eq!(inside.fetch_sub(1, Ordering::SeqCst), 1);
                        seen.fetch_add(1, Ordering::SeqCst);
                        Ok(())
                    })
                    .expect("it reads");
            });
        }
    });
    assert_eq!(seen.into_inner(), 4);
    assert!(!is_held(&alone));
}

#[test]
fn a_walk_can_be_stopped() {
    // Before a read.
    let lines = small(b"1234567\n".repeat(80));
    let cancel = Cancel::new();
    cancel.cancel();
    let chunk = lines.chunk(0).expect("it is known");
    let error = walk_with(&lines, &chunk, &cancel).expect_err("it stops");
    assert_eq!(error.code(), ErrorCode::Cancelled);
    // Its chunk is free again.
    lines.index(&Cancel::new()).expect("it reads");

    // While another thread holds a large record.
    let reached = Arc::new(AtomicU64::new(0));
    let end = Arc::clone(&reached);
    let line = vec![b'x'; size(TESTED_ALONE_ABOVE_BYTES + MIB)];
    let source = Watched::new(line, move |offset, length| {
        // The index reads on the threads of a pool.
        if rayon::current_thread_index().is_none() {
            end.fetch_max(offset + length as u64, Ordering::SeqCst);
        }
        Ok(())
    });
    let lines = Arc::new(Lines::new(source, 0, None));
    let alone = Arc::new(Mutex::new(()));
    let held: MutexGuard<'_, ()> = alone.lock().expect("it is free");
    let cancel = Cancel::new();
    let (ended, has_ended) = mpsc::channel();
    let walk = {
        let (lines, alone, cancel) = (Arc::clone(&lines), Arc::clone(&alone), cancel.clone());
        move || {
            let chunk = lines.chunk(0).expect("it is known");
            let how = Walk {
                cancel: &cancel,
                alone: &alone,
                long: &LongRecords::default(),
            };
            ended.send(lines.walk(&chunk, how, &mut |_| Ok(())))
        }
    };
    thread::spawn(walk);
    // The starts in the chunk are known before the long line is read, so the
    // index does not wait for the lock.
    let (indexed, is_indexed) = mpsc::channel();
    let index = Arc::clone(&lines);
    thread::spawn(move || indexed.send(index.index(&Cancel::new())));
    let index = is_indexed.recv_timeout(PATIENCE);
    index.expect("the index ends").expect("it reads");
    // One more read, and it has to hold the lock.
    let started = Instant::now();
    while reached.load(Ordering::SeqCst) + READ_BYTES <= TESTED_ALONE_ABOVE_BYTES {
        assert!(started.elapsed() < PATIENCE, "the walk reads");
        thread::sleep(Duration::from_millis(1));
    }
    assert!(has_ended.try_recv().is_err());
    cancel.cancel();
    let walked = has_ended.recv_timeout(PATIENCE).expect("the walk ends");
    assert_eq!(walked.expect_err("it stops").code(), ErrorCode::Cancelled);
    drop(held);
}

#[test]
fn a_file_that_became_shorter_ends_the_walk() {
    /// Says that it is longer than it is.
    struct Shorter(Vec<u8>);
    impl ReadAt for Shorter {
        fn size(&self) -> u64 {
            self.0.size() + 100
        }
        fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
            self.0.read_at(offset, buffer)
        }
    }
    let lines = with_sizes(Arc::new(Shorter(b"1234567\n".repeat(16))), 0, 64, 64);
    assert_eq!(walk(&lines, 0).len(), 8);
    for index in [2, 3] {
        let chunk = lines.chunk(index).expect("it is known");
        let error = walk_with(&lines, &chunk, &Cancel::new()).expect_err("it is gone");
        assert_eq!(error.code(), ErrorCode::Changed);
        let error = lines.pick(&chunk, &[0], &Cancel::new());
        assert_eq!(error.expect_err("it is gone").code(), ErrorCode::Changed);
    }
}

/// A file whose bytes a test changes in place.
struct Changing(Mutex<Vec<u8>>);

impl ReadAt for Changing {
    fn size(&self) -> u64 {
        self.0.lock().expect("no thread panicked").size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let bytes = self.0.lock().expect("no thread panicked");
        bytes.read_at(offset, buffer)
    }
}

#[test]
fn a_walk_notices_another_number_of_lines() {
    let source = Arc::new(Changing(Mutex::new(b"1234567\n".repeat(80))));
    let lines = with_sizes(Arc::clone(&source) as Arc<dyn ReadAt>, 0, 64, 64);
    lines.index(&Cancel::new()).expect("it reads");
    source.0.lock().expect("no thread panicked")[135] = b' ';
    assert_eq!(walk(&lines, 0).len(), 8);
    let chunk = lines.chunk(2).expect("it is known");
    let error = walk_with(&lines, &chunk, &Cancel::new()).expect_err("a line is gone");
    assert_eq!(error.code(), ErrorCode::Changed);
    let error = lines.pick(&chunk, &[7], &Cancel::new());
    assert_eq!(error.expect_err("it is gone").code(), ErrorCode::Changed);
}

#[test]
fn an_error_gives_the_chunk_back() {
    let lines = small(b"1234567\n".repeat(80));
    let chunk = lines.chunk(4).expect("it is known");
    let alone = Mutex::new(());
    let how = Walk {
        cancel: &Cancel::new(),
        alone: &alone,
        long: &LongRecords::default(),
    };
    let mut count = 0;
    let result = lines.walk(&chunk, how, &mut |_| {
        count += 1;
        if count == 3 {
            Err(Error::Fault)
        } else {
            Ok(())
        }
    });
    assert_eq!(result.expect_err("it fails").code(), ErrorCode::Internal);
    assert_eq!(count, 3);
    lines.index(&Cancel::new()).expect("it reads");
    assert_eq!(lines.progress().records, 80);
}

#[test]
fn an_old_source_is_dropped_without_a_lock() {
    /// Asks the lines when it is dropped.
    struct Asks(Vec<u8>, Arc<OnceLock<Weak<Lines>>>);
    impl ReadAt for Asks {
        fn size(&self) -> u64 {
            self.0.size()
        }
        fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
            self.0.read_at(offset, buffer)
        }
    }
    impl Drop for Asks {
        fn drop(&mut self) {
            if let Some(lines) = self.1.get().and_then(Weak::upgrade) {
                lines.progress();
            }
        }
    }
    let (send, ended) = mpsc::channel();
    thread::spawn(move || {
        let place = Arc::default();
        let lines = Arc::new(small_of(Arc::new(Asks(
            b"1\n".to_vec(),
            Arc::clone(&place),
        ))));
        assert!(place.set(Arc::downgrade(&lines)).is_ok());
        let longer = b"1\n2\n".to_vec();
        lines.grow(Arc::new(longer.clone()), identity(&longer));
        send.send(lines.extent().span.end)
    });
    let end = ended.recv_timeout(PATIENCE).expect("no lock is held");
    assert_eq!(end, 4);
}
