//! What a profile holds while it has a long record in memory: a place in the room that the
//! filters use, and nothing when it looks for the next one.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use super::{Listed, Profile, profile_of_lists, profile_within};
use crate::cancel::Cancel;
use crate::cond::STACK_BYTES;
use crate::container::{
    Chunk, Chunks, Container, Extent, Found, LongRecords, Progress, Query, Record, SyntaxError,
    Walk, Walked,
};
use crate::doc::Containers;
use crate::error::Error;
use crate::jsonl::Lines;
use crate::kind::ContainerKind;
use crate::limits::{LONG_RECORDS_AT_ONCE, MIB, TESTED_ALONE_ABOVE_BYTES};
use crate::overlay::Untouched;
use crate::pass::{Candidate, Passes, RecordTest, Verdict};
use crate::source::{Identity, ReadAt};
use crate::truth::Truth;

const PATIENCE: Duration = Duration::from_secs(60);

#[track_caller]
fn wait_until(what: &str, mut is_so: impl FnMut() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(started.elapsed() < PATIENCE, "waited too long for: {what}");
        thread::sleep(Duration::from_millis(1));
    }
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

#[track_caller]
fn joined<T>(thread: JoinHandle<T>) -> T {
    wait_until("a thread to end", || thread.is_finished());
    thread.join().expect("it does not panic")
}

/// A line of so many bytes with its line end: one text.
fn line(bytes: u64) -> Vec<u8> {
    let mut line = vec![b'x'; usize::try_from(bytes).expect("small")];
    let last = line.len() - 1;
    (line[0], line[last - 1], line[last]) = (b'"', b'"', b'\n');
    line
}

fn lines(bytes: Vec<u8>) -> Arc<dyn Container> {
    Arc::new(Lines::new(Arc::new(bytes), 0, None))
}

/// A container in which somebody looks at each read of a text, and at each search for
/// records. What the container reads for itself is not seen.
struct Watched<C: ?Sized> {
    inner: Arc<C>,
    /// Gets where the read begins, and its length. Fewer bytes are read when it says so.
    on_read: Arc<OnRead>,
    on_search: Box<dyn Fn() + Send + Sync>,
}

type OnRead = dyn Fn(u64, usize) -> usize + Send + Sync;

impl Watched<dyn Container> {
    fn new(
        inner: Arc<dyn Container>,
        on_read: impl Fn(u64, usize) -> usize + Send + Sync + 'static,
    ) -> Self {
        Self {
            inner,
            on_read: Arc::new(on_read),
            on_search: Box::new(|| ()),
        }
    }
}

struct WatchedBytes {
    inner: Arc<dyn ReadAt>,
    on_read: Arc<OnRead>,
}

impl ReadAt for WatchedBytes {
    fn size(&self) -> u64 {
        self.inner.size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let bytes = (self.on_read)(offset, buffer.len());
        self.inner.read_at(offset, &mut buffer[..bytes])
    }
}

impl Container for Watched<dyn Container> {
    fn kind(&self) -> ContainerKind {
        self.inner.kind()
    }

    fn bytes(&self) -> Arc<dyn ReadAt> {
        Arc::new(WatchedBytes {
            inner: self.inner.bytes(),
            on_read: Arc::clone(&self.on_read),
        })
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
        (self.on_search)();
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
        self.inner.walk(chunk, how, each)
    }

    fn pick(
        &self,
        chunk: &Chunk,
        positions: &[u32],
        cancel: &Cancel,
    ) -> Result<Vec<Record>, Error> {
        self.inner.pick(chunk, positions, cancel)
    }
}

// ------------------------------------------------------------------- the gate

/// How many records are at the gate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct There {
    long: usize,
    large: usize,
}

#[derive(Default)]
struct Inside {
    now: There,
    most: There,
    /// How many of those that are not large may leave.
    long: usize,
    is_open: bool,
}

/// Stops whoever has a long record in his hands.
#[derive(Default)]
struct Gate {
    inside: Mutex<Inside>,
    changed: Condvar,
}

impl Gate {
    fn pass(&self, bytes: u64) {
        let is_large = bytes > TESTED_ALONE_ABOVE_BYTES;
        let mut inside = lock(&self.inside);
        inside.now.long += 1;
        inside.now.large += usize::from(is_large);
        inside.most.long = inside.most.long.max(inside.now.long);
        inside.most.large = inside.most.large.max(inside.now.large);
        let until = Instant::now() + 2 * PATIENCE;
        while !inside.is_open && (is_large || inside.long == 0) {
            let left = until.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "nobody opened the gate");
            let waited = self.changed.wait_timeout(inside, left);
            inside = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        if !is_large {
            inside.long = inside.long.saturating_sub(1);
        }
        inside.now.long -= 1;
        inside.now.large -= usize::from(is_large);
    }

    fn now(&self) -> There {
        lock(&self.inside).now
    }

    fn let_long(&self, count: usize) {
        lock(&self.inside).long += count;
        self.changed.notify_all();
    }
}

/// Opens the gate, stops the passes and ends their threads, also when a test fails.
struct Ends<'a> {
    gate: &'a Gate,
    passes: Arc<Passes>,
    threads: Vec<JoinHandle<()>>,
}

impl Drop for Ends<'_> {
    fn drop(&mut self) {
        lock(&self.gate.inside).is_open = true;
        self.gate.changed.notify_all();
        self.passes.stop();
        let started = Instant::now();
        while !self.threads.iter().all(JoinHandle::is_finished) {
            if started.elapsed() > PATIENCE {
                assert!(thread::panicking(), "a thread of the passes does not end");
                return;
            }
            thread::sleep(Duration::from_millis(1));
        }
    }
}

struct AtGate(Arc<Gate>);

impl RecordTest for AtGate {
    fn test(&self, record: &Candidate<'_>, _cancel: &Cancel) -> Result<Verdict, Error> {
        self.0.pass(record.bytes);
        Ok(Verdict {
            truth: Truth::True,
            valid: Some(true),
        })
    }

    fn needs_number(&self) -> bool {
        false
    }
}

// ------------------------------------------------------------------ the tests

#[test]
fn the_profile_counts_among_the_long_ones() {
    let (long, large) = (5 * MIB, 20 * MIB);
    let gate = Arc::new(Gate::default());
    let passes = Passes::new();
    let mut ends = Ends {
        gate: &gate,
        passes: Arc::clone(&passes),
        threads: Vec::new(),
    };

    let at_gate = Arc::clone(&gate);
    let file = Watched::new(lines(line(large)), move |at, bytes| {
        if at == 0 {
            at_gate.pass(large);
        }
        bytes
    });
    let of_passes = Arc::clone(&passes);
    let profile = thread::spawn(move || {
        let cancel = Cancel::new();
        profile_within(&file, of_passes.walk(&cancel))
    });
    wait_until("the profile", || gate.now() == There { long: 1, large: 1 });
    let cancel = Cancel::new();
    let room = passes.walk(&cancel);
    assert_eq!(room.long.taken(), 1);
    assert!(room.alone.try_lock().is_err());

    // Each line begins in a chunk of its own.
    let file = lines([line(long).repeat(3), line(large).repeat(2)].concat());
    let test = Arc::new(AtGate(Arc::clone(&gate)));
    let filtered = passes.open(&file, "all", test, 0, 0, Arc::new(|| ()));
    for _ in 0..3 {
        let passes = Arc::clone(&passes);
        let thread = thread::Builder::new().stack_size(STACK_BYTES);
        let thread = thread.spawn(move || passes.work()).expect("it starts");
        ends.threads.push(thread);
    }
    wait_until("four", || gate.now() == There { long: 4, large: 1 });
    assert_eq!(room.long.taken(), LONG_RECORDS_AT_ONCE);

    // The two large ones have a place now, and wait for that of the profile.
    gate.let_long(3);
    wait_until("the large ones", || {
        room.long.taken() == 3 && gate.now().long == 1
    });
    lock(&gate.inside).is_open = true;
    gate.changed.notify_all();
    let profile = joined(profile).expect("it reads");
    assert_eq!((profile.sampled, profile.whole), (1, true));
    wait_until("the filter", || filtered.count().done);
    assert_eq!(filtered.count().matched, 5);
    assert_eq!(lock(&gate.inside).most, There { long: 4, large: 1 });
}

/// The profile of several lists has the room of one, and gives it back between them.
#[test]
fn long_records() {
    let (alone, long) = (Arc::new(Mutex::new(())), Arc::new(LongRecords::default()));
    let reads = Arc::new(AtomicUsize::new(0));
    let list = |bytes: u64| {
        let (alone, long) = (Arc::clone(&alone), Arc::clone(&long));
        let (reads, searched) = (Arc::clone(&reads), Arc::clone(&long));
        let on_read = move |at, length| {
            if at == 0 {
                reads.fetch_add(1, Ordering::SeqCst);
            }
            assert_eq!(long.taken(), 1);
            assert_eq!(alone.try_lock().is_err(), bytes > TESTED_ALONE_ABOVE_BYTES);
            length
        };
        Watched {
            on_search: Box::new(move || assert_eq!(searched.taken(), 0)),
            ..Watched::new(lines(line(bytes)), on_read)
        }
    };
    let lists = [list(20 * MIB), list(5 * MIB), list(20 * MIB)];
    let listed = lists.each_ref().map(|list| Listed {
        container: list,
        laid: &Untouched,
    });
    let how = Walk {
        cancel: &Cancel::new(),
        alone: &alone,
        long: &long,
    };
    let profile = profile_of_lists(&listed, how).expect("it reads");
    assert_eq!((profile.sampled, profile.whole), (3, true));
    assert_eq!(reads.load(Ordering::SeqCst), 3);
    assert_eq!((long.taken(), long.awake()), (0, 0));
}

/// One list grows after its records were counted, and gives no more than its part.
#[test]
fn a_list_that_grows_gives_no_more() {
    let half = "[1]\n".repeat(15_000).into_bytes();
    let file = Arc::new(Lines::new(Arc::new(half.clone()), 0, None));
    let grown = Arc::new(half.repeat(2));
    let list = Watched {
        on_search: Box::new({
            let file = Arc::clone(&file);
            let is_grown = AtomicBool::new(false);
            move || {
                if !is_grown.swap(true, Ordering::SeqCst) {
                    let identity = Identity {
                        size: grown.size(),
                        modified: SystemTime::UNIX_EPOCH,
                        head: [0; 32],
                        tail: [0; 32],
                    };
                    file.grow(Arc::clone(&grown) as Arc<dyn ReadAt>, identity);
                }
            }
        }),
        ..Watched::new(file, |_, length| length)
    };
    let other = lines(half);
    let listed = [&list as &dyn Container, &*other].map(|container| Listed {
        container,
        laid: &Untouched,
    });
    let how = Walk {
        cancel: &Cancel::new(),
        alone: &Mutex::new(()),
        long: &LongRecords::default(),
    };
    let profile = profile_of_lists(&listed, how).expect("it reads");
    assert_eq!((profile.sampled, profile.whole), (20_000, false));
    assert_eq!(list.progress().records, 15_000);
}

#[test]
fn a_profile_can_be_stopped_while_it_waits() {
    let (alone, long) = (Arc::new(Mutex::new(())), Arc::new(LongRecords::default()));
    let cancel = Cancel::new();
    let others = Walk {
        cancel: &Cancel::new(),
        alone: &alone,
        long: &long,
    };
    let places = [(); LONG_RECORDS_AT_ONCE].map(|()| others.hold_long().expect("a place"));
    let profile = thread::spawn({
        let (alone, long, cancel) = (Arc::clone(&alone), Arc::clone(&long), cancel.clone());
        move || {
            let how = Walk {
                cancel: &cancel,
                alone: &alone,
                long: &long,
            };
            profile_within(&*lines(line(5 * MIB)), how)
        }
    });
    wait_until("the profile", || long.waiting() == 1);
    cancel.cancel();
    assert!(matches!(joined(profile), Err(Error::Cancelled)));
    assert_eq!(long.taken(), LONG_RECORDS_AT_ONCE);
    drop(places);
    assert_eq!(long.taken(), 0);
}

/// What each read of a text found: where it began, its length, the places that were taken,
/// and whether the lock of the large ones was.
type Reads = Arc<Mutex<Vec<(u64, usize, usize, bool)>>>;

/// Takes the profile in a room of its own, which no search for a record may find in use.
fn watched(
    file: Arc<dyn Container>,
    long: &Arc<LongRecords>,
    until: u64,
) -> (Result<Profile, Error>, Reads) {
    let alone = Arc::new(Mutex::new(()));
    let reads = Reads::default();
    let (log, lock_of, room) = (Arc::clone(&reads), Arc::clone(&alone), Arc::clone(long));
    let mut file = Watched::new(file, move |at, bytes| {
        let is_alone = lock_of.try_lock().is_err();
        lock(&log).push((at, bytes, room.taken(), is_alone));
        bytes.min(usize::try_from(until.saturating_sub(at)).expect("small"))
    });
    let room = Arc::clone(long);
    file.on_search = Box::new(move || assert_eq!(room.taken(), 0, "a search with a place"));
    let how = Walk {
        cancel: &Cancel::new(),
        alone: &alone,
        long,
    };
    (profile_within(&file, how), reads)
}

#[test]
fn a_place_is_given_back_before_the_next_record() {
    let long = Arc::new(LongRecords::default());
    let file = [line(4 * MIB), line(5 * MIB), line(17 * MIB), line(5 * MIB)].concat();
    let (profile, reads) = watched(lines(file), &long, u64::MAX);
    assert_eq!(profile.expect("it reads").sampled, 4);
    let held = |from: u64, to: u64| {
        let reads = lock(&reads);
        let inside = reads.iter().filter(|read| (from..to).contains(&read.0));
        let mut held: Vec<_> = inside.map(|&(_, _, taken, alone)| (taken, alone)).collect();
        held.dedup();
        held
    };
    // The first one is no longer than a chunk.
    assert_eq!(held(0, 4 * MIB), [(0, false)]);
    assert_eq!(held(4 * MIB, 9 * MIB), [(1, false)]);
    assert_eq!(held(9 * MIB, 26 * MIB), [(1, true)]);
    assert_eq!(held(26 * MIB, 31 * MIB), [(1, false)]);
    assert_eq!(long.taken(), 0);
}

#[test]
fn the_memory_of_a_profile_is_that_of_the_room() {
    let long = Arc::new(LongRecords::default());
    let made = || long.made.load(Ordering::SeqCst);
    let bytes = usize::try_from(5 * MIB).expect("small") - 1;
    let file = || lines(line(5 * MIB).repeat(3));
    // A filter is at work, and will need it again.
    let filter = long.stay_awake();
    watched(file(), &long, u64::MAX).0.expect("it reads");
    assert_eq!((long.kept(), made()), ([vec![], vec![bytes], vec![]], 1));
    // Nobody is. The profile uses it again for itself, and then it goes.
    drop(filter);
    watched(file(), &long, u64::MAX).0.expect("it reads");
    assert_eq!((long.kept(), made()), ([vec![], vec![], vec![]], 2));
    assert_eq!((long.awake(), long.taken()), (0, 0));
}

/// Only while it reads long records.
#[test]
fn a_profile_does_not_keep_the_memory_of_others() {
    let long = Arc::new(LongRecords::default());
    let room = Arc::clone(&long);
    let seen: Arc<Mutex<Vec<(u64, usize)>>> = Arc::default();
    let log = Arc::clone(&seen);
    let numbers = "1,".repeat(usize::try_from(3 * MIB).expect("small"));
    let text = format!("{{\"a\":[{numbers}1],\"b\":[2],\"c\":[{numbers}1]}}");
    let root = Containers::new().document(Arc::new(text.into_bytes()), 0);
    let file = Watched::new(root.expect("it opens"), move |at, bytes| {
        // The brackets of the lists are looked at first, for the members.
        lock(&log).push((at, room.awake()));
        bytes
    });
    let how = Walk {
        cancel: &Cancel::new(),
        alone: &Mutex::new(()),
        long: &long,
    };
    let profile = profile_within(&file, how).expect("it reads");
    assert_eq!(profile.members.expect("an object").len(), 3);
    let seen = lock(&seen);
    // `[1,1,…,1]`, and then `,"b":`.
    let short = 5 + (6 * MIB + 3) + 5;
    let of_the_sample: Vec<_> = seen.iter().take(5).copied().collect();
    let expected = [
        (5, 1),
        (5 + 4 * MIB, 1),
        (short, 0),
        (short + 8, 1),
        (short + 8 + 4 * MIB, 1),
    ];
    assert_eq!(of_the_sample, expected);
    // The items are counted after that.
    assert!(
        seen.len() > 10 && seen[5..].iter().all(|read| read.1 == 0),
        "{seen:?}"
    );
}

#[test]
fn a_profile_can_be_stopped_while_it_reads() {
    let cancel = Cancel::new();
    let (reads, signal) = (Arc::new(AtomicUsize::new(0)), cancel.clone());
    let count = Arc::clone(&reads);
    let file = Watched::new(lines(line(17 * MIB)), move |_, bytes| {
        count.fetch_add(1, Ordering::SeqCst);
        signal.cancel();
        bytes
    });
    let long = LongRecords::default();
    let how = Walk {
        cancel: &cancel,
        alone: &Mutex::new(()),
        long: &long,
    };
    assert!(matches!(profile_within(&file, how), Err(Error::Cancelled)));
    // One of five pieces.
    assert_eq!((reads.load(Ordering::SeqCst), long.taken()), (1, 0));
}

/// The memory still holds the record before.
#[test]
fn a_record_that_ends_early_is_not_read_as_an_old_one() {
    let long = Arc::new(LongRecords::default());
    let _awake = long.stay_awake();
    let file = lines(line(5 * MIB).repeat(2));
    let (profile, reads) = watched(file, &long, 9 * MIB);
    assert!(matches!(profile, Err(Error::Changed)));
    assert_eq!(long.taken(), 0);
    assert!(
        lock(&reads).iter().any(|read| read.0 == 5 * MIB),
        "the second one"
    );
}

#[test]
fn a_long_number_of_a_member_has_a_place() {
    let digits = "7".repeat(usize::try_from(5 * MIB).expect("small"));
    let text = format!("{{\"n\":{digits}}}");
    let root = Containers::new().document(Arc::new(text.into_bytes()), 0);
    let long = Arc::new(LongRecords::default());
    let (profile, reads) = watched(root.expect("it opens"), &long, u64::MAX);
    let members = profile.expect("it reads").members.expect("an object");
    assert_eq!(members[0].seen, super::SeenType::Integer);
    // Once for its fields, and once for its type.
    let texts: Vec<_> = lock(&reads)
        .iter()
        .filter(|read| read.1 > 1024)
        .copied()
        .collect();
    let begins = texts.iter().filter(|read| read.0 == 5).count();
    assert_eq!(begins, 2);
    assert!(texts.iter().all(|read| read.2 == 1), "{texts:?}");
}

/// The sample reads all of the number, and then it is cut short.
#[test]
fn a_number_of_a_member_that_ends_early_has_no_type() {
    let digits = "7".repeat(usize::try_from(5 * MIB).expect("small"));
    let text = format!("{{\"n\":{digits}}}");
    let root = Containers::new().document(Arc::new(text.into_bytes()), 0);
    let begins = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&begins);
    let file = Watched::new(root.expect("it opens"), move |at, bytes| {
        // One byte is read there too, to see what kind of value it is.
        let is_second = at == 5 && bytes > 1 && count.fetch_add(1, Ordering::SeqCst) == 1;
        bytes - usize::from(is_second)
    });
    let long = LongRecords::default();
    let how = Walk {
        cancel: &Cancel::new(),
        alone: &Mutex::new(()),
        long: &long,
    };
    assert!(matches!(profile_within(&file, how), Err(Error::Changed)));
    assert_eq!((begins.load(Ordering::SeqCst), long.taken()), (2, 0));
}
