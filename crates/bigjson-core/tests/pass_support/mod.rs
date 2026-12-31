//! A condition as a test of a pass, and threads for the passes: for the tests of
//! `pass` and for its benchmark.

// Each file that takes it in uses a part of this module.
#![allow(dead_code)]

use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{Condition, Content, MetaField, STACK_BYTES, Subject, compile};
use bigjson_core::container::Container;
use bigjson_core::error::Error;
use bigjson_core::pass::{Candidate, Count, Filtered, Passes, RecordTest, Verdict};

/// How long a test waits for the threads before it fails.
pub const PATIENCE: Duration = Duration::from_secs(60);

/// A condition asks a pass about each record.
pub struct ByCondition(pub Condition);

impl ByCondition {
    pub fn of(text: &str) -> Arc<dyn RecordTest> {
        Arc::new(Self(compile(text).expect("it compiles")))
    }
}

impl RecordTest for ByCondition {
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
        let tested = self.0.test_within(&subject, cancel)?;
        Ok(Verdict {
            truth: tested.truth,
            valid: tested.valid,
        })
    }

    fn cannot_match(&self, text: &[u8]) -> bool {
        self.0.cannot_match(text)
    }

    fn needs_number(&self) -> bool {
        self.0.reads().meta.contains(&MetaField::Line)
    }
}

/// Threads in [`Passes::work`]. They are stopped and joined when this is dropped,
/// also when a test fails.
pub struct Workers {
    passes: Arc<Passes>,
    threads: Vec<JoinHandle<()>>,
}

/// Starts threads that work for the passes, each with the stack that a condition
/// needs.
pub fn workers(passes: &Arc<Passes>, count: usize) -> Workers {
    let threads = (0..count).map(|_| {
        let passes = Arc::clone(passes);
        let thread = thread::Builder::new().stack_size(STACK_BYTES);
        thread.spawn(move || passes.work()).expect("it starts")
    });
    Workers {
        passes: Arc::clone(passes),
        threads: threads.collect(),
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

/// Opens a pass at the start of a container, by the text of a condition.
pub fn open(passes: &Arc<Passes>, container: &Arc<dyn Container>, condition: &str) -> Filtered {
    let test = ByCondition::of(condition);
    passes.open(container, condition, test, 0, 0, Arc::new(|| ()))
}

/// The count of a pass that has tested every record.
#[track_caller]
pub fn wait_until_done(filtered: &Filtered) -> Count {
    wait_until_done_within(filtered, PATIENCE)
}

/// The same for a pass that has much to do.
#[track_caller]
pub fn wait_until_done_within(filtered: &Filtered, patience: Duration) -> Count {
    let started = Instant::now();
    loop {
        let count = filtered.count();
        if count.done {
            return count;
        }
        if let Some(error) = filtered.failure() {
            panic!("the pass has failed: {error}");
        }
        assert!(started.elapsed() < patience, "the pass does not end");
        thread::sleep(Duration::from_millis(1));
    }
}

/// The library, by the name that `changes` uses. The unit tests of the pass take that module
/// in as well, and call it something else.
pub use bigjson_core as base;

pub mod changes;
