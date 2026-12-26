//! How many long records are in memory at one time: in the filters together, and in an
//! export (design spec, section 8, "Testing one record").
//!
//! The chunks are those of the program, 4 MiB each, because a long record is one that is
//! larger than a chunk.

#[allow(dead_code, reason = "a part is enough here")]
mod ordered_support;
mod pass_support;

use std::collections::HashMap;
use std::io;
use std::num::NonZeroUsize;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError, mpsc};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use bigjson_core::cancel::Cancel;
use bigjson_core::container::Container;
use bigjson_core::doc::Containers;
use bigjson_core::error::{Error, ErrorCode};
use bigjson_core::jsonl::Lines;
use bigjson_core::limits::{
    CHUNK_BYTES, KIB, LONG_RECORD_ABOVE_BYTES, LONG_RECORDS_AT_ONCE, MIB, TESTED_ALONE_ABOVE_BYTES,
    TESTED_RECORD_MAX_BYTES,
};
use bigjson_core::overlay::Untouched;
use bigjson_core::pass::{Candidate, Count, Filtered, Passes, RecordTest, Verdict};
use bigjson_core::save::{Choice, Counted, Made, Maker, Ordered, To, export_made};
use bigjson_core::source::ReadAt;
use bigjson_core::truth::Truth;
use ordered_support::{Signal, document, lines, lock, make, mixed, of_lines, within_patience};
use pass_support::{PATIENCE, wait_until_done, workers};

#[track_caller]
fn wait_until(what: &str, mut is_so: impl FnMut() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(started.elapsed() < PATIENCE, "waited too long for: {what}");
        thread::sleep(Duration::from_millis(1));
    }
}

fn size(bytes: u64) -> usize {
    usize::try_from(bytes).expect("it is in memory")
}

/// A line of so many bytes with its line end.
fn line(letter: u8, bytes: u64) -> Vec<u8> {
    let mut line = vec![letter; size(bytes) - 1];
    line.push(b'\n');
    line
}

fn lines_of(bytes: impl ReadAt + 'static) -> Arc<dyn Container> {
    Arc::new(Lines::new(Arc::new(bytes), 0, None))
}

// ------------------------------------------------------------------- the gate

/// How many records are at a gate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct There {
    long: usize,
    /// Those among them that are tested one at a time.
    large: usize,
}

#[derive(Default)]
struct Inside {
    now: There,
    most: There,
    /// How many may leave.
    long: usize,
    large: usize,
    is_open: bool,
}

/// Stops whoever has a long record in his hands.
#[derive(Default)]
struct Gate {
    inside: Mutex<Inside>,
    changed: Condvar,
}

impl Gate {
    /// Goes in with a record, and waits until it may leave.
    fn pass(&self, bytes: u64, cancel: &Cancel) -> Result<(), Error> {
        if bytes <= LONG_RECORD_ABOVE_BYTES || bytes > TESTED_RECORD_MAX_BYTES {
            return Ok(());
        }
        let is_large = bytes > TESTED_ALONE_ABOVE_BYTES;
        let started = Instant::now();
        let mut inside = lock(&self.inside);
        inside.now.long += 1;
        inside.now.large += usize::from(is_large);
        inside.most.long = inside.most.long.max(inside.now.long);
        inside.most.large = inside.most.large.max(inside.now.large);
        let result = loop {
            let left = if is_large {
                &mut inside.large
            } else {
                &mut inside.long
            };
            if *left > 0 {
                *left -= 1;
                break Ok(());
            }
            if inside.is_open {
                break Ok(());
            }
            if cancel.is_cancelled() {
                break Err(Error::Cancelled);
            }
            assert!(started.elapsed() < 2 * PATIENCE, "nobody opened the gate");
            // The signal wakes nobody.
            let waited = self.changed.wait_timeout(inside, Duration::from_millis(5));
            inside = waited.unwrap_or_else(PoisonError::into_inner).0;
        };
        inside.now.long -= 1;
        inside.now.large -= usize::from(is_large);
        result
    }

    fn now(&self) -> There {
        lock(&self.inside).now
    }

    fn most(&self) -> There {
        lock(&self.inside).most
    }

    /// One that is long, but not large, may leave.
    fn let_long(&self) {
        lock(&self.inside).long += 1;
        self.changed.notify_all();
    }

    fn let_large(&self) {
        lock(&self.inside).large += 1;
        self.changed.notify_all();
    }

    fn open(&self) {
        lock(&self.inside).is_open = true;
        self.changed.notify_all();
    }
}

/// Finds the records that begin with an `x`, and stops at a gate with each long one.
struct AtGate(Arc<Gate>);

impl RecordTest for AtGate {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        self.0.pass(record.bytes, cancel)?;
        begins_with_x(record)
    }

    fn needs_number(&self) -> bool {
        false
    }
}

/// The same without a gate.
struct Plain;

impl RecordTest for Plain {
    fn test(&self, record: &Candidate<'_>, _cancel: &Cancel) -> Result<Verdict, Error> {
        begins_with_x(record)
    }

    fn needs_number(&self) -> bool {
        false
    }
}

fn begins_with_x(record: &Candidate<'_>) -> Result<Verdict, Error> {
    Ok(Verdict {
        truth: record.text.map_or(Truth::Unknown, |text| {
            let text = text.strip_prefix(b"\"").unwrap_or(text);
            Truth::from(text.first() == Some(&b'x'))
        }),
        valid: Some(true),
    })
}

fn open(
    passes: &Arc<Passes>,
    file: &Arc<dyn Container>,
    name: &str,
    test: impl RecordTest + 'static,
) -> Filtered {
    passes.open(file, name, Arc::new(test), 0, 0, Arc::new(|| ()))
}

/// A line that a test watches: where it begins, and how far each thread has read it from
/// there without a gap. A walk over a chunk that begins inside of it does not count.
struct Watched {
    start: u64,
    read: Mutex<HashMap<ThreadId, u64>>,
}

impl Watched {
    fn note(&self, from: u64, to: u64) {
        let mut read = lock(&self.read);
        let reached = read.entry(thread::current().id()).or_default();
        if from <= self.start + *reached && to > self.start {
            *reached = (*reached).max(to - self.start);
        }
    }

    fn reached(&self) -> u64 {
        lock(&self.read).values().copied().max().unwrap_or(0)
    }
}

/// A file that tells how far some of its lines were read.
struct Reached {
    bytes: Vec<u8>,
    lines: Arc<Vec<Watched>>,
}

impl Reached {
    fn new(bytes: Vec<u8>, starts: &[u64]) -> (Self, Arc<Vec<Watched>>) {
        let lines = starts.iter().map(|&start| Watched {
            start,
            read: Mutex::default(),
        });
        let lines: Arc<Vec<_>> = Arc::new(lines.collect());
        let reached = Arc::clone(&lines);
        (Self { bytes, lines }, reached)
    }
}

impl ReadAt for Reached {
    fn size(&self) -> u64 {
        self.bytes.size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        for line in &*self.lines {
            line.note(offset, offset + buffer.len() as u64);
        }
        self.bytes.read_at(offset, buffer)
    }
}

/// So much of a line is read without a place: nobody can know yet that it is long.
const BEFORE_A_PLACE: u64 = LONG_RECORD_ABOVE_BYTES + 1;

/// Waits until somebody stands before the rest of each of these lines.
#[track_caller]
fn wait_at_the_border(lines: &[Watched]) {
    for line in lines {
        let what = format!("the line at {} to be read as far as it may be", line.start);
        wait_until(&what, || line.reached() >= BEFORE_A_PLACE);
        assert_eq!(line.reached(), BEFORE_A_PLACE);
    }
}

// --------------------------------------------------------------------- filters

#[test]
fn four_long_records_and_no_fifth() {
    const LONG: u64 = 5 * MIB;
    const SHORT: u64 = 64 * KIB;
    const SHORT_ONES: u64 = 3 * CHUNK_BYTES / SHORT;
    // Four long lines, short ones in chunks of their own, four long lines.
    let four = line(b'x', LONG).repeat(4);
    let short = line(b'x', SHORT).repeat(size(SHORT_ONES));
    let behind = (four.len() + short.len()) as u64;
    let starts: Vec<u64> = (0..4).map(|number| behind + number * LONG).collect();
    let (bytes, last_four) = Reached::new([&four[..], &short, &four].concat(), &starts);
    let file = lines_of(bytes);

    let gate = Arc::new(Gate::default());
    let passes = Passes::new();
    let _first = workers(&passes, 4);
    let filtered = open(&passes, &file, "x", AtGate(Arc::clone(&gate)));
    wait_until("four at the gate", || gate.now().long == 4);
    let _others = workers(&passes, 4);
    // The other threads go on with the short ones.
    wait_until("the short ones", || filtered.count().checked == SHORT_ONES);
    // And then they stand before the last four, and hold no more than a chunk of each.
    wait_at_the_border(&last_four);
    assert_eq!(gate.now().long, LONG_RECORDS_AT_ONCE);
    for left in (0..8).rev() {
        gate.let_long();
        // Whenever one leaves, another one comes in.
        let what = format!("{left} that are left");
        wait_until(&what, || {
            let is_next_there = gate.now().long == left.min(LONG_RECORDS_AT_ONCE);
            is_next_there && lock(&gate.inside).long == 0
        });
    }
    assert_eq!(wait_until_done(&filtered).matched, SHORT_ONES + 8);
    assert_eq!(gate.most(), There { long: 4, large: 0 });
}

#[test]
fn one_large_one_among_them() {
    let long = line(b'x', 5 * MIB).repeat(3);
    let large = line(b'x', 20 * MIB).repeat(2);
    let file = lines([long, large].concat());
    let gate = Arc::new(Gate::default());
    let passes = Passes::new();
    let _three = workers(&passes, 3);
    let filtered = open(&passes, &file, "x", AtGate(Arc::clone(&gate)));
    wait_until("the long ones", || {
        gate.now() == There { long: 3, large: 0 }
    });
    let _two = workers(&passes, 2);
    wait_until("a large one", || gate.now() == There { long: 4, large: 1 });
    // The other one comes in when it has left, beside the same three.
    gate.let_large();
    let is_next_there = || {
        let has_one_left = lock(&gate.inside).large == 0;
        has_one_left && gate.now() == There { long: 4, large: 1 }
    };
    wait_until("the other large one", is_next_there);
    gate.open();
    assert_eq!(wait_until_done(&filtered).matched, 5);
    assert_eq!(gate.most(), There { long: 4, large: 1 });
}

/// What does not depend on the time.
fn results(count: &Count) -> (u64, u64, u64, u64, bool) {
    let &Count {
        matched,
        checked,
        too_large,
        broken,
        done,
        ..
    } = count;
    (matched, checked, too_large, broken, done)
}

/// Files of records in a random order, tested by 8 threads. What must come out is known from
/// what was put in; now and then one thread shows that it finds the same.
fn random_orders(seeds: Range<u64>, is_document: bool) {
    // Each just above a border, and one just below. The long ones come most often.
    const SIZES: [u64; 12] = [
        100,
        MIB,
        LONG_RECORD_ABOVE_BYTES - 10,
        LONG_RECORD_ABOVE_BYTES - 10,
        LONG_RECORD_ABOVE_BYTES + 10,
        LONG_RECORD_ABOVE_BYTES + 10,
        LONG_RECORD_ABOVE_BYTES + 10,
        LONG_RECORD_ABOVE_BYTES + 10,
        LONG_RECORD_ABOVE_BYTES + 10,
        TESTED_ALONE_ABOVE_BYTES + 10,
        TESTED_ALONE_ABOVE_BYTES + 10,
        TESTED_RECORD_MAX_BYTES + 10,
    ];
    let gate = Arc::new(Gate::default());
    gate.open();
    // The same passes for all orders: a place that is lost in one is missing in the next.
    let (many, one) = (Passes::new(), Passes::new());
    let _workers = (workers(&many, 8), workers(&one, 1));
    for seed in seeds {
        let random =
            |number: u64, below: u64| (mixed(seed.wrapping_mul(0x1234_5679), number) >> 32) % below;
        let mut large = 0;
        let texts = (0..4 + random(0, 5)).map(|number| {
            let mut bytes = SIZES[size(random(2 * number + 1, 12))];
            // Few of the largest, so that the test ends within a minute.
            if bytes > TESTED_ALONE_ABOVE_BYTES {
                large += 1;
                let is_too_much = large > 2 || (bytes > TESTED_RECORD_MAX_BYTES && seed % 8 > 1);
                bytes = if is_too_much { MIB } else { bytes };
            }
            let letter = if random(2 * number + 2, 2) == 0 {
                b'x'
            } else {
                b'a'
            };
            let mut text = vec![letter; size(bytes)];
            text[0] = b'"';
            text[size(bytes) - 1] = b'"';
            text
        });
        let texts: Vec<_> = texts.collect();
        let file = if is_document {
            document([&b"["[..], &texts.join(&b","[..]), b"]"].concat())
        } else {
            lines(texts.join(&b"\n"[..]))
        };
        let filtered = open(&many, &file, "x", AtGate(Arc::clone(&gate)));
        let found = results(&wait_until_done(&filtered));
        let is_read = |text: &&Vec<u8>| text.len() as u64 <= TESTED_RECORD_MAX_BYTES;
        let read = texts.iter().filter(is_read).count();
        let matched = texts.iter().filter(is_read).filter(|text| text[1] == b'x');
        let expected = (
            matched.count() as u64,
            texts.len() as u64,
            (texts.len() - read) as u64,
            0,
            true,
        );
        assert_eq!(found, expected, "order {seed}");
        many.forget(&file);
        if seed % 10 == 0 {
            let alone = open(&one, &file, "x", Plain);
            assert_eq!(results(&wait_until_done(&alone)), expected, "order {seed}");
            one.forget(&file);
        }
    }
    let most = gate.most();
    assert!(most.long <= LONG_RECORDS_AT_ONCE, "{most:?}");
    assert_eq!(most.large, 1);
}

#[test]
fn nobody_waits_for_ever() {
    thread::scope(|scope| {
        for part in 0..4 {
            scope.spawn(move || random_orders(50 * part..50 * (part + 1), part % 2 == 1));
        }
    });
}

#[test]
fn a_cancelled_wait_ends() {
    const LONG: u64 = 5 * MIB;
    let starts = [4 * LONG];
    let (bytes, fifth) = Reached::new(line(b'x', LONG).repeat(5), &starts);
    let file = lines_of(bytes);
    let gate = Arc::new(Gate::default());
    let passes = Passes::new();
    let _first = workers(&passes, 4);
    let filtered = open(&passes, &file, "x", AtGate(Arc::clone(&gate)));
    wait_until("four at the gate", || gate.now().long == 4);
    let _fifth = workers(&passes, 1);
    wait_at_the_border(&fifth);

    // A walk outside of the pass shares its room. This one ends before a place is free.
    let cancel = Cancel::new();
    let chunk = file.chunk_at(starts[0]).and_then(|index| file.chunk(index));
    let chunk = chunk.expect("it is known");
    let (ended, has_ended) = mpsc::channel();
    let ended = thread::scope(|scope| {
        scope.spawn(|| ended.send(file.walk(&chunk, passes.walk(&cancel), &mut |_| Ok(()))));
        let has_come = |read: &&u64| **read == BEFORE_A_PLACE;
        let waiting = || lock(&fifth[0].read).values().filter(has_come).count();
        wait_until("the walk to wait too", || waiting() == 2);
        cancel.cancel();
        let ended = has_ended.recv_timeout(PATIENCE);
        if ended.is_err() {
            // So that this test fails and does not hang.
            gate.open();
        }
        ended
    });
    let error = ended.expect("it ends").expect_err("it is stopped");
    assert_eq!(error.code(), ErrorCode::Cancelled);
    assert_eq!(gate.now().long, 4);

    // The pass with its five threads is stopped, and all of its places are free again.
    drop(filtered);
    wait_until("the threads to leave", || gate.now().long == 0);
    let again = open(&passes, &file, "again", AtGate(Arc::clone(&gate)));
    wait_until("four at the gate again", || gate.now().long == 4);
    gate.open();
    assert_eq!(wait_until_done(&again).matched, 5);
    assert_eq!(gate.most().long, 4);
}

/// Panics with each long record.
struct Panics;

impl RecordTest for Panics {
    fn test(&self, record: &Candidate<'_>, _cancel: &Cancel) -> Result<Verdict, Error> {
        assert!(record.bytes < MIB, "a fault that a test makes");
        begins_with_x(record)
    }

    fn needs_number(&self) -> bool {
        false
    }
}

#[test]
fn a_panic_gives_its_place_back() {
    // The last one has the lock of the large ones too.
    let file = lines([line(b'x', 5 * MIB), line(b'x', 17 * MIB)].concat());
    let root = document([b"[\"", &vec![b'x'; size(17 * MIB)][..], b"\"]"].concat());
    let passes = Passes::new();
    let _workers = workers(&passes, 2);
    // More often than there are places.
    for time in 0..=LONG_RECORDS_AT_ONCE {
        for (file, records) in [(&file, 2), (&root, 1)] {
            let failing = open(&passes, file, "panics", Panics);
            wait_until("the failure", || failing.failure().is_some());
            let failure = failing.failure().expect("it has failed");
            assert_eq!(failure.code(), ErrorCode::Internal);
            drop(failing);
            let next = open(&passes, file, "x", Plain);
            assert_eq!(wait_until_done(&next).matched, records, "time {time}");
            passes.forget(file);
        }
    }
}

// --------------------------------------------------------------------- exports

/// A stream whose reader has stopped until the test lets it go on.
#[derive(Default)]
struct Stopped {
    /// Somebody writes.
    began: Signal,
    /// The reader goes on.
    goes_on: Signal,
    bytes: AtomicU64,
}

impl io::Write for &Stopped {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.began.add();
        self.goes_on.wait_for(1, "the reader to go on");
        self.bytes.fetch_add(bytes.len() as u64, Ordering::SeqCst);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn export(
    file: &Arc<dyn Container>,
    choice: Choice<'_>,
    maker: &dyn Maker,
    threads: usize,
    mut stream: &Stopped,
) -> Result<Counted, Error> {
    let cancel = Cancel::new();
    let work = Ordered {
        container: file,
        laid: &(Arc::new(Untouched) as _),
        choice,
        maker,
        frame: &of_lines(),
        threads: NonZeroUsize::new(threads).expect("a thread"),
        progress: &mut |_| (),
        before_finish: &mut || Ok(()),
    };
    within_patience(&cancel, || {
        export_made(work, To::Stream(&mut stream), &cancel)
    })
}

#[test]
fn an_export_has_room_of_its_own() {
    let file = lines(line(b'x', 5 * MIB).repeat(12));
    let passes = Passes::new();
    let _workers = workers(&passes, 3);
    let known = open(&passes, &file, "known", Plain);
    assert_eq!(wait_until_done(&known).matched, 12);
    let matching = Choice::Matching {
        test: &Plain,
        known: Some(&known),
    };
    // Its threads walk over the chunks, and they pick the records that somebody has found.
    for (choice, names) in [(Choice::Every, ["a", "b"]), (matching, ["c", "d"])] {
        let (gate, stream) = (Gate::default(), Stopped::default());
        let maker = make(|record, out, cancel| {
            gate.pass(record.bytes, cancel)?;
            out.extend(record.text.expect("it is read"));
            Ok(Made::Outputs(1))
        });
        thread::scope(|scope| {
            let export = scope.spawn(|| export(&file, choice, &maker, 8, &stream));
            // The export has all the long records that it may have.
            wait_until("four in the export", || gate.now().long == 4);
            let beside = open(&passes, &file, names[0], Plain);
            assert_eq!(wait_until_done(&beside).matched, 12);
            assert_eq!(gate.now().long, 4);
            // Its reader has stopped, and its threads have made what they may.
            gate.open();
            stream.began.wait_for(1, "the first bytes");
            let behind = open(&passes, &file, names[1], Plain);
            assert_eq!(wait_until_done(&behind).matched, 12);
            stream.goes_on.add();
            let done = export.join().expect("no panic").expect("it is written");
            assert_eq!(done.outputs, 12);
        });
        assert_eq!(gate.most().long, 4);
        assert_eq!(stream.bytes.into_inner(), 12 * (5 * MIB - 1));
    }
}

/// Finds every record.
struct Every;

impl RecordTest for Every {
    fn test(&self, _record: &Candidate<'_>, _cancel: &Cancel) -> Result<Verdict, Error> {
        Ok(Verdict {
            truth: Truth::True,
            valid: Some(true),
        })
    }

    fn needs_number(&self) -> bool {
        false
    }
}

/// A file whose first chunk has a record `a` and a long one behind it, and four more chunks
/// each a record `c`, `d`, `e` or `f` and a long one. Also gives where the last four long ones
/// begin.
fn five_with_a_long_one(long: &[u8]) -> (Vec<u8>, Vec<u64>) {
    let (mut text, mut starts) = (Vec::new(), Vec::new());
    for (letter, chunk) in b"acdef".iter().zip(0..) {
        text.extend(line(*letter, 10));
        starts.push(text.len() as u64);
        text.extend(long);
        // Up to the next but one: the long one ends in the next.
        let left = (2 * chunk + 2) * CHUNK_BYTES - text.len() as u64;
        text.extend(line(b'n', left));
    }
    (text, starts.split_off(1))
}

/// The same with members of an object, whose names are long and not their texts.
fn five_with_a_long_name() -> (Vec<u8>, Vec<u64>) {
    let (mut text, mut starts) = (vec![b'{'], Vec::new());
    for letter in "acdef".chars() {
        // A chunk of a document has whole blocks of 64 records.
        let others = "\"q\":\"n\",".repeat(62);
        text.extend(format!("{others}\"q\":\"{letter}\",").as_bytes());
        starts.push(text.len() as u64);
        let name = "k".repeat(size(5 * MIB));
        text.extend(format!("\"{name}\":\"l\",").as_bytes());
    }
    text.pop();
    text.push(b'}');
    (text, starts.split_off(1))
}

/// A thread of an export that waits until its chunk is the first, or for room, has no place
/// then. Else four of them could have all places, and the first one needs one.
#[test]
fn a_place_is_not_held_while_waiting_for_a_turn() {
    const LONG: u64 = 5 * MIB;
    // A walk has read one byte more than 4 MiB before it sees this line end, and needs a
    // place for that, although the text is not above 4 MiB.
    let mut at_the_border = vec![b'l'; size(LONG_RECORD_ABOVE_BYTES)];
    at_the_border.extend(b"\r\n");
    for (what, (text, starts), is_known) in [
        ("lines", five_with_a_long_one(&line(b'l', LONG)), false),
        ("picked", five_with_a_long_one(&line(b'l', LONG)), true),
        ("the border", five_with_a_long_one(&at_the_border), false),
        ("names", five_with_a_long_name(), false),
    ] {
        let (bytes, reached) = Reached::new(text, &starts);
        let file: Arc<dyn Container> = if what == "names" {
            Containers::new()
                .document(Arc::new(bytes), 0)
                .expect("it opens")
        } else {
            lines_of(bytes)
        };
        file.index(&Cancel::new()).expect("it reads");
        let passes = Passes::new();
        let _workers = workers(&passes, 1);
        let known = open(&passes, &file, "every", Every);
        wait_until_done(&known);

        let four_began = Signal::default();
        let maker = make(|record, out, _| {
            let text = record.text.expect("it is read");
            let letter = *text.iter().find(|&&byte| byte != b'"').expect("a letter");
            let output = match letter {
                b'a' => {
                    // Their marks are from now on, and not from when they were looked for.
                    four_began.wait_for(4, "the four");
                    // The four then have their places, if they take them. If they do not,
                    // there is nothing to see, so it goes on after a while.
                    let have_read = |line: &Watched| line.reached() > BEFORE_A_PLACE;
                    let started = Instant::now();
                    while !reached.iter().all(have_read)
                        && started.elapsed() < Duration::from_millis(500)
                    {
                        thread::sleep(Duration::from_millis(1));
                    }
                    1
                }
                // One of these takes all the room there is before the first chunk is done.
                b'c'..=b'f' => {
                    lock(&reached[usize::from(letter - b'c')].read).clear();
                    four_began.add();
                    four_began.wait_for(4, "the four");
                    size(40 * MIB)
                }
                b'l' => 1,
                _ => return Ok(Made::Outputs(0)),
            };
            out.resize(out.len() + output, b'o');
            Ok(Made::Outputs(1))
        });
        let stream = Stopped::default();
        stream.goes_on.add();
        let choice = if is_known {
            Choice::Matching {
                test: &Every,
                known: Some(&known),
            }
        } else {
            Choice::Every
        };
        let done = export(&file, choice, &maker, 6, &stream);
        assert_eq!(done.expect("it is written").outputs, 10, "{what}");
        assert_eq!(stream.bytes.into_inner(), 160 * MIB + 6, "{what}");
    }
}
