//! Tests that count what is done inside.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use crate::cancel::Cancel;
use crate::container::{Chunk, Container, Direction, End, Place, Record};
use crate::error::Error;
use crate::jsonl::Lines;
use crate::limits::{
    LONG_RECORD_ABOVE_BYTES, LONG_RECORDS_AT_ONCE, TESTED_ALONE_ABOVE_BYTES,
    TESTED_RECORD_MAX_BYTES,
};
use crate::overlay::{Inserted, Laid, Look, Marks, Now};
use crate::record::RecordId;
use crate::rows::mark::ROOM;
use crate::rows::place::LOOKED_AT;
use crate::rows::{RowPlace, RowQuery, rows};

fn lines(bytes: Vec<u8>) -> Arc<dyn Container> {
    let lines = Lines::new(Arc::new(bytes), 0, None);
    lines.index(&Cancel::new()).expect("it reads");
    Arc::new(lines)
}

/// Only new records.
struct New(Vec<Inserted>);

impl Laid for New {
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn marks(&self, _: &Chunk, _: &Cancel) -> Result<Option<Arc<Marks>>, Error> {
        Ok(None)
    }

    fn now(&self, _: &Record, _: Look, _: &Cancel) -> Result<Option<Now>, Error> {
        Ok(None)
    }

    fn inserted(&self, _: &Cancel) -> Result<&[Inserted], Error> {
        Ok(&self.0)
    }

    fn deleted(&self) -> u64 {
        0
    }
}

const MANY: usize = 100_000;
const WINDOWS: usize = 200;
const IN_A_WINDOW: usize = 40;

/// Behind the second of three lines, with these numbers in the order on the screen.
fn many(numbers: impl Iterator<Item = u64>) -> New {
    let new = |sequence| Inserted {
        id: RecordId::Inserted {
            after: Some(2),
            sequence,
        },
        after: Some(2),
        text: Arc::from(sequence.to_string().as_bytes()),
    };
    New(numbers.map(new).collect())
}

/// A window costs what it shows and not what stands at its place.
#[test]
fn many_new_records_at_one_place() {
    let container = lines(b"1\n2\n3\n".to_vec());
    let up = || 1..=MANY as u64;
    // Each put in behind the last one, and each before it.
    for laid in [many(up()), many(up().rev())] {
        LOOKED_AT.set(0);
        for window in 0..WINDOWS {
            let at = window * (MANY / WINDOWS);
            for direction in [Direction::Forward, Direction::Backward] {
                let query = RowQuery {
                    from: RowPlace::New(laid.0[at].id),
                    direction,
                    count: IN_A_WINDOW,
                    inclusive: true,
                };
                let found = rows(&*container, &laid, &query, &Cancel::new());
                let found = found.expect("it reads");
                let shown = match direction {
                    Direction::Forward => at..at + IN_A_WINDOW,
                    Direction::Backward => at.saturating_sub(IN_A_WINDOW - 1)..at + 1,
                };
                let ids: Vec<RecordId> = found.rows.iter().map(super::Row::id).collect();
                let expected: Vec<RecordId> = laid.0[shown].iter().map(|new| new.id).collect();
                assert!(ids.ends_with(&expected), "window {window} {direction:?}");
            }
        }
        // From both neighbours in the file, too.
        for start in [2, 4] {
            for direction in [Direction::Forward, Direction::Backward] {
                let query = RowQuery {
                    from: RowPlace::File(Place::Record(start)),
                    direction,
                    count: IN_A_WINDOW,
                    inclusive: true,
                };
                let found = rows(&*container, &laid, &query, &Cancel::new());
                assert!(found.expect("it reads").rows.len() <= IN_A_WINDOW);
            }
        }
        // It looks for a place in a list a few times, with 17 steps each.
        let looked_at = LOOKED_AT.get() / (2 * WINDOWS);
        assert!(looked_at <= 200, "{looked_at} for each window");
    }
}

/// In no order at all each one is found, too.
#[test]
fn new_records_in_any_order_are_found() {
    let container = lines(b"1\n2\n3\n".to_vec());
    // Every number once: 7 and 1,000 have no common part.
    let laid = many((0..1_000).map(|at| at * 7 % 1_000 + 1));
    for (at, new) in laid.0.iter().enumerate() {
        let query = RowQuery {
            from: RowPlace::New(new.id),
            direction: Direction::Forward,
            count: 1,
            inclusive: true,
        };
        let found = rows(&*container, &laid, &query, &Cancel::new()).expect("it reads");
        assert_eq!(found.rows[0].id(), new.id, "{at}");
        assert_eq!(found.end, End::More);
    }
}

const THREADS: usize = 8;

#[derive(Default)]
struct Inside {
    now: usize,
    most: usize,
    is_open: bool,
}

/// Keeps whoever looks at a record until all others wait for a place.
struct AtGate {
    /// Whether it stands at `now` or at `marks`.
    is_at_now: bool,
    inside: Mutex<Inside>,
    changed: Condvar,
    allowed: usize,
}

impl AtGate {
    fn pass(&self) {
        let lock = || self.inside.lock().unwrap_or_else(PoisonError::into_inner);
        let mut inside = lock();
        inside.now += 1;
        inside.most = inside.most.max(inside.now);
        // 40 seconds at most.
        for _ in 0..4_000 {
            let room = &ROOM.1;
            let all_wait = room.taken() == LONG_RECORDS_AT_ONCE
                && room.waiting() == THREADS - LONG_RECORDS_AT_ONCE
                && inside.now == self.allowed;
            inside.is_open |= all_wait || inside.now > self.allowed;
            if inside.is_open {
                break;
            }
            // Who waits in the room tells nobody here.
            let waited = self.changed.wait_timeout(inside, Duration::from_millis(10));
            inside = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        assert!(inside.is_open, "the others do not wait");
        inside.now -= 1;
        self.changed.notify_all();
    }
}

impl Laid for AtGate {
    fn is_empty(&self) -> bool {
        false
    }

    fn marks(&self, _: &Chunk, _: &Cancel) -> Result<Option<Arc<Marks>>, Error> {
        if !self.is_at_now {
            self.pass();
        }
        Ok(None)
    }

    fn now(&self, _: &Record, _: Look, _: &Cancel) -> Result<Option<Now>, Error> {
        if self.is_at_now {
            self.pass();
        }
        Ok(None)
    }

    fn inserted(&self, _: &Cancel) -> Result<&[Inserted], Error> {
        Ok(&[])
    }

    fn deleted(&self) -> u64 {
        0
    }
}

/// Notes how many places are taken when it is asked.
struct Notes(Mutex<Vec<usize>>);

impl Laid for Notes {
    fn is_empty(&self) -> bool {
        false
    }

    fn marks(&self, _: &Chunk, _: &Cancel) -> Result<Option<Arc<Marks>>, Error> {
        self.0.lock().expect("no panic").push(ROOM.1.taken());
        Ok(None)
    }

    fn now(&self, _: &Record, _: Look, _: &Cancel) -> Result<Option<Now>, Error> {
        self.0.lock().expect("no panic").push(ROOM.1.taken());
        Ok(None)
    }

    fn inserted(&self, _: &Cancel) -> Result<&[Inserted], Error> {
        Ok(&[])
    }

    fn deleted(&self) -> u64 {
        0
    }
}

/// However many threads ask for rows, only a few long records are worked on at a time. The
/// room is one for the program, so one test looks at it.
#[test]
fn few_long_records_at_a_time() {
    let line = |bytes: u64| lines(vec![b'1'; usize::try_from(bytes).expect("it is in memory")]);
    let query = RowQuery {
        from: RowPlace::File(Place::Offset(0)),
        direction: Direction::Forward,
        count: 1,
        inclusive: true,
    };
    let sizes = [
        (LONG_RECORD_ABOVE_BYTES + 1, LONG_RECORDS_AT_ONCE),
        (TESTED_ALONE_ABOVE_BYTES + 1, 1),
    ];
    for (bytes, allowed) in sizes {
        for is_at_now in [true, false] {
            let container = line(bytes);
            let laid = AtGate {
                is_at_now,
                inside: Mutex::default(),
                changed: Condvar::new(),
                allowed,
            };
            thread::scope(|scope| {
                for _ in 0..THREADS {
                    scope
                        .spawn(|| rows(&*container, &laid, &query, &Cancel::new()).expect("a row"));
                }
            });
            let inside = laid.inside.into_inner();
            assert_eq!(inside.expect("no thread panicked").most, allowed);
        }
    }

    // One that is at the limit is short. A text above the largest is never in memory, so to
    // look at its changes takes no place; its chunk can have others.
    let places = [
        (LONG_RECORD_ABOVE_BYTES, [0, 0]),
        (TESTED_RECORD_MAX_BYTES, [1, 1]),
        (TESTED_RECORD_MAX_BYTES + 1, [0, 1]),
    ];
    for (bytes, expected) in places {
        let laid = Notes(Mutex::default());
        rows(&*line(bytes), &laid, &query, &Cancel::new()).expect("a row");
        assert_eq!(laid.0.into_inner().expect("no panic"), expected);
    }
    assert_eq!(ROOM.1.taken(), 0);
}
