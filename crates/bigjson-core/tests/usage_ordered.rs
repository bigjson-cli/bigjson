//! How a caller exports what a maker makes of the records of a container: on several
//! threads, in the order of the file, into a file or a stream.

mod generated;
mod ordered_support;
#[cfg(target_os = "linux")]
mod overlay_support;
mod pass_support;

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::num::NonZeroUsize;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Record};
use bigjson_core::error::Error;
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::{ContainerKind, FileKind};
use bigjson_core::limits::{CHUNK_BYTES, MIB};
use bigjson_core::overlay::{Laid, Look, Now, untouched};
use bigjson_core::pass::{Candidate, Filtered, Passes, Question, RecordTest, Verdict};
use bigjson_core::save::{
    AsIs, Choice, Counted, Exported, First, Made, Maker, Matching, Ordered, Preview, To, export,
    export_made, export_rows, export_to, first_of_rows, first_outputs,
};
use bigjson_core::scan::validate;
use bigjson_core::source::{Identity, ReadAt};
use bigjson_core::table::Frame;
use bigjson_text::exporting;
use ordered_support::rows::{Elsewhere, Rows, Shown, rows_of, shown};
use ordered_support::*;
use pass_support::changes::{Act, World};
use pass_support::{ByCondition, open, wait_until_done, workers};
use proptest::prelude::*;

/// What a thread may keep of what it has made.
const KEPT_BYTES: u64 = 8 * MIB;

fn counted(outputs: u64) -> Counted {
    Counted {
        outputs,
        skipped: 0,
        failed: 0,
        first_failed: None,
    }
}

/// An export with settings that a test changes.
struct Export<'a> {
    container: Arc<dyn Container>,
    laid: Arc<dyn Laid>,
    choice: Choice<'a>,
    maker: &'a dyn Maker,
    frame: Frame,
    threads: usize,
    cancel: Cancel,
}

impl<'a> Export<'a> {
    fn new(container: Arc<impl Container + 'static>, maker: &'a dyn Maker) -> Self {
        Self::of(container, maker)
    }

    fn of(container: Arc<dyn Container>, maker: &'a dyn Maker) -> Self {
        Self {
            container,
            laid: untouched(),
            choice: Choice::Every,
            maker,
            frame: of_lines(),
            threads: 3,
            cancel: Cancel::new(),
        }
    }

    fn over(mut self, laid: &Arc<dyn Laid>) -> Self {
        self.laid = Arc::clone(laid);
        self
    }

    fn choice(mut self, choice: Choice<'a>) -> Self {
        self.choice = choice;
        self
    }

    fn frame(mut self, frame: Frame) -> Self {
        self.frame = frame;
        self
    }

    fn threads(mut self, threads: usize) -> Self {
        self.threads = threads;
        self
    }

    fn cancel(mut self, cancel: &Cancel) -> Self {
        self.cancel = cancel.clone();
        self
    }

    #[track_caller]
    fn to(
        &self,
        to: To<'_>,
        progress: &mut dyn FnMut(f64),
        before_finish: &mut dyn FnMut() -> Result<(), Error>,
    ) -> Result<Counted, Error> {
        let work = Ordered {
            container: &self.container,
            laid: &self.laid,
            choice: self.choice,
            maker: self.maker,
            frame: &self.frame,
            threads: NonZeroUsize::new(self.threads).expect("a thread"),
            progress,
            before_finish,
        };
        within_patience(&self.cancel, || export_made(work, to, &self.cancel))
    }

    /// The bytes of a stream.
    #[track_caller]
    fn bytes(&self) -> (Counted, Vec<u8>) {
        let mut bytes = Vec::new();
        let done = self.to(To::Stream(&mut bytes), &mut |_| (), &mut || Ok(()));
        (done.expect("it is written"), bytes)
    }

    #[track_caller]
    fn text(&self) -> (Counted, String) {
        let (done, bytes) = self.bytes();
        (done, String::from_utf8(bytes).expect("UTF-8"))
    }

    /// An export to a file that fails, and leaves nothing.
    #[track_caller]
    fn fails(&self, progress: &mut dyn FnMut(f64)) -> Error {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("out");
        let to = To::File {
            path: &path,
            overwrite: false,
        };
        let never = &mut || panic!("it does not come to its end");
        let error = self.to(to, progress, never).expect_err("it fails");
        assert_eq!(names(&folder), [""; 0]);
        error
    }
}

/// The lines `0`, `1` and so on.
fn numbers(count: usize) -> Arc<dyn Container> {
    let text: String = (0..count).map(|number| format!("{number}\n")).collect();
    lines(text)
}

fn number_of(record: &Candidate<'_>) -> usize {
    let text = std::str::from_utf8(record.text.expect("it is small")).expect("UTF-8");
    text.parse().expect("a number")
}

#[test]
fn the_outputs_come_in_the_order_of_the_file() {
    // Three records in each of 30 chunks.
    let file = numbers(90);
    let plain = make(|record, out, _| Ok(copy(record, out)));
    let (_, expected) = Export::new(Arc::new(Cut::new(file.clone(), 3)), &plain)
        .threads(1)
        .bytes();
    assert_eq!(expected.iter().filter(|&&byte| byte == b'\n').count(), 90);
    for threads in [1, 2, 8] {
        let fifth_is_done = Signal::default();
        let maker = make(|record, out, _| {
            let number = number_of(record);
            // With one thread the fifth chunk never comes first.
            if number == 1 && threads > 1 {
                fifth_is_done.wait_for(1, "the fifth chunk");
            }
            let made = copy(record, out);
            if number == 5 * 3 + 2 {
                fifth_is_done.add();
            }
            Ok(made)
        });
        let export = Export::new(Arc::new(Cut::new(file.clone(), 3)), &maker).threads(threads);
        assert_eq!(export.bytes(), (counted(90), expected.clone()), "{threads}");
    }
}

#[test]
fn the_lead_of_the_first_output_is_taken_away() {
    let file = numbers(12);
    let from = |first: usize| {
        make(move |record, out, _| {
            let number = number_of(record);
            if number < first {
                return Ok(Made::Outputs(0));
            }
            write!(io_text(out), ",\n{number}").expect("it writes");
            Ok(Made::Outputs(1))
        })
    };
    for threads in [1, 4] {
        // The first three chunks give nothing.
        let maker = from(10);
        let export = Export::new(Arc::new(Cut::new(file.clone(), 3)), &maker);
        let export = export.frame(of_json()).threads(threads);
        assert_eq!(export.text(), (counted(2), "[\n10,\n11\n]\n".to_owned()));
        let maker = from(12);
        let export = Export::new(Arc::new(Cut::new(file.clone(), 3)), &maker);
        let export = export.frame(of_json()).threads(threads);
        assert_eq!(export.text(), (counted(0), "[]\n".to_owned()));
    }
    let nothing = make(|_, _, _| panic!("there is no record"));
    for container in [lines(""), document("[]")] {
        let export = Export::of(container, &nothing).frame(of_json());
        assert_eq!(export.text(), (counted(0), "[]\n".to_owned()));
    }
}

/// Bytes as something to write a text into.
fn io_text(out: &mut Vec<u8>) -> impl std::fmt::Write + '_ {
    struct Text<'a>(&'a mut Vec<u8>);
    impl std::fmt::Write for Text<'_> {
        fn write_str(&mut self, text: &str) -> std::fmt::Result {
            self.0.extend(text.as_bytes());
            Ok(())
        }
    }
    Text(out)
}

#[test]
fn a_failed_record_leaves_nothing() {
    let file = numbers(20);
    let maker = make(|record, out, _| {
        let made = copy(record, out);
        Ok(match number_of(record) % 5 {
            1 => Made::Failed,
            2 | 3 => Made::Broken,
            _ => made,
        })
    });
    let (done, text) = Export::new(Arc::new(Cut::new(file, 3)), &maker).text();
    assert_eq!(text, "0\n4\n5\n9\n10\n14\n15\n19\n");
    let expected = Counted {
        outputs: 8,
        skipped: 8,
        failed: 4,
        first_failed: Some(2),
    };
    assert_eq!(done, expected);
}

#[test]
fn the_first_failed_record_is_named() {
    // Records 3 * 10 + 5 and 7 * 10 + 1, counted from 0.
    let file = numbers(100);
    let seventh_failed = Signal::default();
    let maker = make(|record, out, _| match number_of(record) {
        71 => {
            seventh_failed.add();
            Ok(Made::Failed)
        }
        35 => {
            // The other one is found first.
            seventh_failed.wait_for(1, "chunk 7");
            Ok(Made::Failed)
        }
        _ => Ok(copy(record, out)),
    });
    let cut = Cut::new(file, 10).knows(10, 0);
    let (done, _) = Export::new(Arc::new(cut), &maker).threads(8).bytes();
    assert_eq!((done.outputs, done.failed), (98, 2));
    assert_eq!(done.first_failed, Some(36));

    // In real lines that nobody has indexed.
    let mut text = b"{\"a\":1}\n".repeat(5);
    text.extend(b"{\"b\":\"");
    text.resize(text.len() + 65 * MIB as usize, b'x');
    text.extend(b"\"}\n{\"a\":1}\n{\"a\":2}\n");
    let file: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(text), 0, None));
    let test = ByCondition::of("a == 1");
    let maker = make(|record, out, _| Ok(copy(record, out)));
    let export = Export::of(Arc::clone(&file), &maker).choice(Choice::Matching {
        test: &*test,
        known: None,
    });
    let expected = Counted {
        outputs: 6,
        skipped: 0,
        failed: 1,
        first_failed: Some(6),
    };
    assert_eq!(export.text(), (expected, "{\"a\":1}\n".repeat(6)));
    // The maker is asked about it too, when the test knows enough of it.
    let test = ByCondition::of("$bytes > 7");
    let export = Export::of(file, &maker).choice(Choice::Matching {
        test: &*test,
        known: None,
    });
    let (done, text) = export.text();
    assert_eq!(
        (done.failed, done.first_failed, text.len()),
        (1, Some(6), 0)
    );
}

#[test]
fn a_number_is_waited_for() {
    let file = numbers(40);
    let seen = Mutex::new(Vec::new());
    let cut = Arc::new(Cut::new(file, 4).knows(10, 0));
    // The numbers become known chunk by chunk, each time when all before are done.
    let maker = Make {
        make: |record: &Candidate<'_>, out: &mut Vec<u8>, _: &Cancel| {
            let number = record.number.expect("it was waited for");
            assert_eq!(number as usize, number_of(record) + 1);
            let mut seen = lock(&seen);
            seen.push(number);
            cut.set_numbered(1 + seen.len() as u64 / 4);
            Ok(copy(record, out))
        },
        needs_number: true,
    };
    let export = Export::new(Arc::clone(&cut), &maker);
    thread::scope(|scope| {
        let export = scope.spawn(|| export.bytes().0);
        assert!(lock(&seen).is_empty(), "no number is known");
        cut.set_numbered(1);
        assert_eq!(export.join().expect("it ends"), counted(40));
    });
    assert_eq!(lock(&seen).len(), 40);

    // The same when it is the filter that asks.
    let cut = Arc::new(Cut::new(numbers(40), 4).knows(10, 1));
    let test = ByCondition::of("$line > 30");
    let maker = make(|record, out, _| Ok(copy(record, out)));
    let export = Export::new(Arc::clone(&cut), &maker).choice(Choice::Matching {
        test: &*test,
        known: None,
    });
    thread::scope(|scope| {
        let export = scope.spawn(|| export.bytes());
        cut.set_numbered(10);
        let (done, bytes) = export.join().expect("it ends");
        assert_eq!(done, counted(10));
        assert!(bytes.starts_with(b"30\n31\n"));
    });
}

#[test]
fn a_document_that_is_still_read() {
    let text = format!(
        "[{}]",
        (0..60).map(|n| n.to_string()).collect::<Vec<_>>().join(",")
    );
    let cut = Arc::new(Cut::new(document(text), 5).knows(0, 12));
    // Each chunk is known only when the one before is done.
    let maker = make(|record, out, _| {
        let number = number_of(record) as u64;
        let made = copy(record, out);
        if number % 5 == 4 {
            cut.set_known(cut.count().min(1 + (number + 1) / 5));
        }
        Ok(made)
    });
    let export = Export::new(Arc::clone(&cut), &maker);
    thread::scope(|scope| {
        let export = scope.spawn(|| export.text());
        cut.set_known(1);
        let (done, text) = export.join().expect("it ends");
        assert_eq!(done, counted(60));
        let expected: String = (0..60).map(|number| format!("{number}\n")).collect();
        assert_eq!(text, expected);
    });
}

/// Appends to real lines while they are exported.
#[test]
fn a_log_that_grows() {
    let line = |number: usize| format!("{{\"n\":{number},\"pad\":\"{}\"}}\n", "p".repeat(99_990));
    // Three chunks. The last line is not whole yet.
    let mut text: String = (0..100).map(line).collect();
    assert!(text.len() as u64 > 2 * CHUNK_BYTES);
    let whole = text.len();
    text += "{\"n\":";
    let file = Arc::new(Lines::new(Arc::new(text.clone().into_bytes()), 0, None));
    let grown = Mutex::new(text);
    let grow = |more: &str| {
        let mut text = lock(&grown);
        *text += more;
        let bytes = text.clone().into_bytes();
        let identity = Identity {
            size: bytes.size(),
            modified: SystemTime::UNIX_EPOCH,
            head: [0; 32],
            tail: [0; 32],
        };
        file.grow(Arc::new(bytes), identity);
    };
    let calls = AtomicU64::new(0);
    let maker = make(|record, out, _| {
        // It never catches up with a file that grows with each record.
        if calls.fetch_add(1, Ordering::SeqCst) == 0 {
            grow("100}\n");
        } else {
            grow("\"new\"\n");
        }
        Ok(copy(record, out))
    });
    let (done, text) = Export::new(Arc::clone(&file), &maker).threads(1).text();
    assert_eq!(done, counted(101));
    assert_eq!(text[..whole], lock(&grown)[..whole]);
    assert_eq!(text[whole..], *"{\"n\":100}\n");
}

/// Counts what a maker has made and a stream has not written yet.
#[derive(Default)]
struct Kept {
    now: AtomicI64,
    most: AtomicI64,
    made: AtomicU64,
}

impl Kept {
    fn make(&self, bytes: usize) {
        let bytes = bytes as i64;
        let now = self.now.fetch_add(bytes, Ordering::SeqCst) + bytes;
        self.most.fetch_max(now, Ordering::SeqCst);
        self.made.fetch_add(bytes as u64, Ordering::SeqCst);
    }

    fn written(&self, bytes: usize) {
        self.now.fetch_sub(bytes as i64, Ordering::SeqCst);
    }

    /// Waits until so many bytes were made, and then until nobody makes more.
    ///
    /// What a test judges is the most that was kept, whatever the time. But threads
    /// without a limit would go far beyond it in this moment.
    #[track_caller]
    fn wait_until_quiet(&self, enough: u64) {
        let made = || self.made.load(Ordering::SeqCst);
        wait_until("the threads to make enough", || made() >= enough);
        let (mut before, mut since) = (made(), Instant::now());
        wait_until("the threads to wait", || {
            if made() != before {
                (before, since) = (made(), Instant::now());
            }
            since.elapsed() > Duration::from_millis(50)
        });
    }

    fn most(&self) -> u64 {
        u64::try_from(self.most.load(Ordering::SeqCst)).expect("something was made")
    }
}

/// A stream that forgets what it gets.
struct Drain<'a> {
    kept: &'a Kept,
    /// Called before each write.
    before: &'a mut dyn FnMut(),
    size: u64,
}

impl io::Write for Drain<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        (self.before)();
        self.kept.written(bytes.len());
        self.size += bytes.len() as u64;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Waits until something was counted.
#[track_caller]
fn wait_until(what: &str, mut is_so: impl FnMut() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(
            started.elapsed() < pass_support::PATIENCE,
            "waited too long for: {what}"
        );
        thread::yield_now();
    }
}

#[test]
fn memory_stays_bounded() {
    // 200 chunks of 10 records with 2,000 bytes. An output is 20 times as large.
    let text: String = (0..2_000)
        .map(|number| format!("{number:02000}\n"))
        .collect();
    let file = lines(text);
    let one_output = 20 * 2_000_u64;
    for threads in [1, 2, 4_u64] {
        let kept = Kept::default();
        let maker = make(|record, out, _| {
            if number_of(record) == 1 && threads > 1 {
                // The others go on until they have made what they may, but for the last
                // pieces, which they can still have in their hands.
                kept.wait_until_quiet((threads - 1) * (KEPT_BYTES - MIB));
            }
            out.extend(record.text.expect("it is small").repeat(20));
            kept.make(one_output as usize);
            Ok(Made::Outputs(1))
        });
        let export = Export::new(Arc::new(Cut::new(file.clone(), 10)), &maker);
        let export = export.threads(threads as usize);
        let mut stream = Drain {
            kept: &kept,
            before: &mut || (),
            size: 0,
        };
        let done = export.to(To::Stream(&mut stream), &mut |_| (), &mut || Ok(()));
        assert_eq!(done.expect("it is written"), counted(2_000));
        assert_eq!(stream.size, 2_000 * one_output);
        let most = threads * (KEPT_BYTES + one_output);
        assert!(kept.most() <= most, "{threads}: {} of {most}", kept.most());
    }
}

/// A thread that waits for its turn holds no lock that the first one needs.
#[test]
fn large_records_do_not_wait_for_each_other() {
    // The first chunk has a small record, and then large ones.
    let digits = |number: usize| {
        let count = if number == 0 { 1 } else { 17 * MIB as usize };
        char::from(b'0' + number as u8).to_string().repeat(count)
    };
    let expected: String = (0..8).map(|number| digits(number) + "\n").collect();
    let members = (0..8).map(|number| format!("\"{number}\":\"{}\"", digits(number)));
    let object = format!("{{{}}}", members.collect::<Vec<_>>().join(","));
    // A pass that knows all matches of an object leads to a walk that passes over others.
    for (container, is_known) in [(lines(expected.clone()), false), (document(object), true)] {
        let cut = Arc::new(Cut::new(container, 4));
        let shared: Arc<dyn Container> = cut.clone();
        let test = ByCondition::of("$bytes > 0");
        let passes = Passes::new();
        let _workers = workers(&passes, 1);
        let filtered = open(&passes, &shared, "$bytes > 0");
        assert_eq!(wait_until_done(&filtered).matched, 8);
        let locked_before = cut.alone.count();
        let kept = Kept::default();
        let maker = make(|record, out, _| {
            let text = record.text.expect("it is read");
            let text = text.strip_prefix(b"\"").unwrap_or(text);
            let text = text.strip_suffix(b"\"").unwrap_or(text);
            if text == b"0" {
                // The second chunk has made more than it may keep, and its walk has the
                // lock for its next record.
                let what = "the second record of the second chunk";
                cut.alone.wait_for(locked_before + 2, what);
            }
            out.extend(text);
            out.push(b'\n');
            kept.make(text.len() + 1);
            Ok(Made::Outputs(1))
        });
        let known = Choice::Matching {
            test: &*test,
            known: Some(&filtered),
        };
        let choice = if is_known { known } else { Choice::Every };
        let export = Export::new(Arc::clone(&cut), &maker);
        let (done, found) = export.choice(choice).threads(2).text();
        assert_eq!(done, counted(8));
        assert!(found == expected, "the bytes are others");
        // No record was given to the maker twice.
        assert_eq!(kept.made.load(Ordering::SeqCst), expected.len() as u64);
    }
}

/// A line slightly above the limit is read to its end before anybody knows its size. Its
/// text is not handed out then, but the walk still has the lock.
#[test]
fn a_line_slightly_too_large_does_not_hold_up_the_first_chunk() {
    let mib = MIB as usize;
    let mut text = vec![b'1'; 17 * mib];
    text.push(b'\n');
    for _ in 0..30 {
        text.resize(text.len() + mib / 4, b'2');
        text.push(b'\n');
    }
    let last = text.len();
    text.resize(last + 64 * mib + 1, b'3');
    text.push(b'\n');

    // The first line is held before its walk needs the lock, until the walk of the last one
    // has it.
    let is_held = Arc::new(AtomicBool::new(false));
    let last_has_it = Arc::new(Signal::default());
    let (held, has_it) = (Arc::clone(&is_held), Arc::clone(&last_has_it));
    let bytes = Reads(text, move |offset| {
        if held.load(Ordering::SeqCst) {
            if offset > (last + 17 * mib) as u64 {
                has_it.add();
            } else if (8 * MIB..12 * MIB).contains(&offset) {
                has_it.wait_for(1, "the last line");
            }
        }
        Ok(())
    });
    let file = Arc::new(Lines::new(Arc::new(bytes), 0, None));
    file.index(&Cancel::new()).expect("it reads");
    is_held.store(true, Ordering::SeqCst);
    let maker = AsIs(FileKind::Jsonl);
    let (done, bytes) = Export::new(file, &maker).threads(2).bytes();
    let expected = Counted {
        outputs: 31,
        skipped: 0,
        failed: 1,
        first_failed: Some(32),
    };
    assert_eq!((done, bytes.len()), (expected, last));
}

#[test]
fn it_can_be_stopped() {
    let file = || Arc::new(Cut::new(numbers(90), 3));
    // In a maker, which waits for its own signal then.
    let cancel = Cancel::new();
    let maker = make(|record, out, signal| {
        if number_of(record) == 7 {
            cancel.cancel();
            wait_until("the signal of the maker", || signal.is_cancelled());
            return Err(Error::Cancelled);
        }
        Ok(copy(record, out))
    });
    let error = Export::new(file(), &maker)
        .cancel(&cancel)
        .fails(&mut |_| ());
    assert!(matches!(error, Error::Cancelled), "{error:?}");

    // In `progress`.
    let copies = make(|record, out, _| Ok(copy(record, out)));
    let cancel = Cancel::new();
    let error = Export::new(file(), &copies)
        .cancel(&cancel)
        .fails(&mut |_| cancel.cancel());
    assert!(matches!(error, Error::Cancelled), "{error:?}");

    // While the writer and all threads but one wait for a maker.
    let cancel = Cancel::new();
    let working = AtomicU64::new(0);
    let maker = make(|record, out, signal| {
        if number_of(record) == 1 {
            working.fetch_add(1, Ordering::SeqCst);
            wait_until("the signal", || signal.is_cancelled());
            working.fetch_sub(1, Ordering::SeqCst);
        }
        Ok(copy(record, out))
    });
    let export = Export::new(file(), &maker).cancel(&cancel);
    thread::scope(|scope| {
        let error = scope.spawn(|| export.fails(&mut |_| ()));
        wait_until("the first chunk", || working.load(Ordering::SeqCst) == 1);
        cancel.cancel();
        let error = error.join().expect("it ends");
        assert!(matches!(error, Error::Cancelled), "{error:?}");
        assert_eq!(working.load(Ordering::SeqCst), 0);
    });

    // While all wait for a chunk, and for a number.
    for (known, needs_number) in [(2, false), (30, true)] {
        let cancel = Cancel::new();
        let cut = Arc::new(Cut::new(numbers(90), 3).knows(known, 2));
        let made = Signal::default();
        let maker = Make {
            make: |record: &Candidate<'_>, out: &mut Vec<u8>, _: &Cancel| {
                let copied = copy(record, out);
                made.add();
                Ok(copied)
            },
            needs_number,
        };
        let export = Export::new(cut, &maker).cancel(&cancel);
        thread::scope(|scope| {
            let error = scope.spawn(|| export.fails(&mut |_| ()));
            made.wait_for(6, "the first two chunks");
            cancel.cancel();
            let error = error.join().expect("it ends");
            assert!(matches!(error, Error::Cancelled), "{error:?}");
        });
        assert_eq!(made.count(), 6);
    }

    // A maker that says it was stopped, when nobody has stopped it.
    let maker = make(|_, _, _| Err(Error::Cancelled));
    let error = Export::new(file(), &maker).fails(&mut |_| ());
    assert!(matches!(error, Error::Fault), "{error:?}");
}

/// Bytes with a function that is asked before each read.
struct Reads<F>(Vec<u8>, F);

impl<F: Fn(u64) -> Result<(), Error> + Send + Sync> ReadAt for Reads<F> {
    fn size(&self) -> u64 {
        self.0.size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        (self.1)(offset)?;
        self.0.read_at(offset, buffer)
    }
}

struct Panics;

impl RecordTest for Panics {
    fn test(&self, record: &Candidate<'_>, _: &Cancel) -> Result<Verdict, Error> {
        panic!("a fault that a test makes about {record:?}")
    }

    fn needs_number(&self) -> bool {
        false
    }
}

#[test]
fn a_panic_is_a_fault() {
    let copies = make(|record, out, _| Ok(copy(record, out)));
    let maker = make(|record, out, _| {
        assert_ne!(number_of(record), 50, "a fault that a test makes");
        Ok(copy(record, out))
    });
    let cut = || Cut::new(numbers(90), 3);
    let error = Export::new(Arc::new(cut()), &maker).fails(&mut |_| ());
    assert!(matches!(error, Error::Fault), "{error:?}");

    let choice = Choice::Matching {
        test: &Panics,
        known: None,
    };
    let export = Export::new(Arc::new(cut()), &copies).choice(choice);
    let error = export.fails(&mut |_| ());
    assert!(matches!(error, Error::Fault), "{error:?}");

    let bytes = Reads(vec![b'1'; 400], |offset| {
        assert!(offset < 100, "a fault that a test makes");
        Ok(())
    });
    let error = Export::new(Arc::new(cut().reads(bytes)), &copies).fails(&mut |_| ());
    assert!(matches!(error, Error::Fault), "{error:?}");

    // One on the thread of the caller is his, and no thread goes on without him.
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("out");
    let working = AtomicU64::new(0);
    let maker = make(|record, out, signal| {
        working.fetch_add(1, Ordering::SeqCst);
        if number_of(record) > 60 {
            wait_until("the end", || signal.is_cancelled());
        }
        working.fetch_sub(1, Ordering::SeqCst);
        Ok(copy(record, out))
    });
    let container: Arc<dyn Container> = Arc::new(cut());
    let ended = catch_unwind(AssertUnwindSafe(|| {
        let work = Ordered {
            container: &container,
            laid: &bigjson_core::overlay::untouched(),
            choice: Choice::Every,
            maker: &maker,
            frame: &of_lines(),
            threads: NonZeroUsize::new(3).expect("three"),
            progress: &mut |_| panic!("a fault that a test makes"),
            before_finish: &mut || Ok(()),
        };
        let to = To::File {
            path: &path,
            overwrite: false,
        };
        export_made(work, to, &Cancel::new())
    }));
    assert!(ended.is_err());
    assert_eq!(working.load(Ordering::SeqCst), 0);
    assert_eq!(names(&folder), [""; 0]);
}

#[test]
fn a_changed_file_ends_it() {
    let maker = make(|record, out, _| Ok(copy(record, out)));
    // A real file of lines that is shorter than it was.
    let is_short = AtomicBool::new(false);
    let is_short: &'static AtomicBool = Box::leak(Box::new(is_short));
    let bytes = Reads(b"1\n2\n3\n".to_vec(), |_| {
        if is_short.load(Ordering::SeqCst) {
            return Err(Error::Changed);
        }
        Ok(())
    });
    let file = Arc::new(Lines::new(Arc::new(bytes), 0, None));
    file.index(&Cancel::new()).expect("it reads");
    is_short.store(true, Ordering::SeqCst);
    let error = Export::new(file, &maker).fails(&mut |_| ());
    assert!(matches!(error, Error::Changed), "{error:?}");
    // The records are there, and the end of their bytes is not.
    let cut = Cut::new(numbers(90), 3).reads(b"0\n1\n2\n3\n4".to_vec());
    let error = Export::new(Arc::new(cut), &maker).fails(&mut |_| ());
    assert!(matches!(error, Error::Changed), "{error:?}");

    // Whoever waits for a chunk that never comes hears of it from the pass.
    let cut: Arc<dyn Container> = Arc::new(Cut::new(numbers(90), 3).knows(2, 30));
    let passes = Passes::new();
    let filtered = open(&passes, &cut, "$valid");
    let test = ByCondition::of("$valid");
    let made = Signal::default();
    let maker = make(|record, out, _| {
        let copied = copy(record, out);
        made.add();
        Ok(copied)
    });
    let export = Export::of(Arc::clone(&cut), &maker).choice(Choice::Matching {
        test: &*test,
        known: Some(&filtered),
    });
    thread::scope(|scope| {
        let error = scope.spawn(|| export.fails(&mut |_| ()));
        made.wait_for(6, "the first two chunks");
        passes.forget(&cut);
        let error = error.join().expect("it ends");
        assert!(matches!(error, Error::Changed), "{error:?}");
    });
}

#[test]
fn progress_goes_up() {
    let maker = make(|record, out, _| Ok(copy(record, out)));
    let nothing = make(|_, _, _| Ok(Made::Outputs(0)));
    let own = thread::current().id();
    for maker in [&maker as &dyn Maker, &nothing] {
        let export = Export::new(Arc::new(Cut::new(numbers(50), 5)), maker);
        let mut told = Vec::new();
        let mut progress = |part| {
            assert_eq!(thread::current().id(), own);
            told.push(part);
        };
        let mut bytes = Vec::new();
        let done = export.to(To::Stream(&mut bytes), &mut progress, &mut || Ok(()));
        done.expect("it is written");
        assert!(told[0] > 0.0);
        assert!(told.is_sorted_by(|one, next| one < next), "{told:?}");
        assert_eq!(told.last(), Some(&1.0));
        // At least once for each chunk.
        assert!(told.len() >= 10, "{told:?}");
    }
    let mut told = Vec::new();
    let export = Export::of(lines(""), &nothing);
    let done = export.to(
        To::Stream(&mut Vec::new()),
        &mut |part| told.push(part),
        &mut || Ok(()),
    );
    done.expect("it is written");
    assert_eq!(told, [1.0]);
}

/// The settings of an export to a file.
fn to_file(path: &Path, overwrite: bool) -> To<'_> {
    To::File { path, overwrite }
}

#[test]
fn the_last_moment_to_refuse() {
    let maker = make(|record, out, _| Ok(copy(record, out)));
    let export = Export::new(Arc::new(Cut::new(numbers(90), 3)), &maker);
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("out");
    for refuses in [true, false] {
        let mut calls = 0;
        let own = thread::current().id();
        let mut before_finish = || {
            calls += 1;
            assert_eq!(thread::current().id(), own);
            // All bytes are there, and the name is not.
            let names = names(&folder);
            assert_eq!(names.len(), 1);
            assert!(names[0].ends_with(".tmp"), "{names:?}");
            let size = fs::metadata(folder.path().join(&names[0])).expect("the file");
            assert_eq!(size.len(), 10 * 2 + 80 * 3);
            if refuses {
                return Err(Error::ContainerGone);
            }
            Ok(())
        };
        let done = export.to(to_file(&path, false), &mut |_| (), &mut before_finish);
        assert_eq!(calls, 1);
        if refuses {
            assert!(matches!(done, Err(Error::ContainerGone)), "{done:?}");
            assert_eq!(names(&folder), [""; 0]);
        } else {
            assert_eq!(done.expect("it is written"), counted(90));
            assert_eq!(names(&folder), ["out"]);
        }
    }
    let mut stream = Vec::new();
    let never = &mut || panic!("a stream gets no name");
    let done = export.to(To::Stream(&mut stream), &mut |_| (), never);
    assert_eq!(done.expect("it is written"), counted(90));
    assert_eq!(fs::read(&path).expect("the file"), stream);

    // The signal can come in this moment, too.
    let cancel = Cancel::new();
    let export = export.cancel(&cancel);
    let mut before_finish = || {
        cancel.cancel();
        Ok(())
    };
    let done = export.to(to_file(&path, true), &mut |_| (), &mut before_finish);
    assert!(matches!(done, Err(Error::Cancelled)), "{done:?}");
    assert_eq!(names(&folder), ["out"]);
    assert_eq!(fs::read(&path).expect("the file"), stream);
}

/// All records of a container, a few at a time.
struct List(Vec<Vec<Record>>);

impl List {
    fn of(container: &dyn Container) -> Self {
        let mut parts: Vec<_> = all(container).chunks(3).map(<[_]>::to_vec).collect();
        parts.reverse();
        Self(parts)
    }
}

impl Matching for List {
    fn next(&mut self, _cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        Ok(self.0.pop())
    }
}

#[test]
fn a_file_is_written_as_by_export() {
    let container = numbers(20);
    let expected: String = (0..20).map(|number| format!("{number}\n")).collect();
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("out");
    let theirs = folder.path().join("no").join("out");
    let maker = make(|record, out, _| Ok(copy(record, out)));
    let never = make(|_, _, _| panic!("the target is looked at first"));
    // Without a maker, and with one.
    type Write<'a> = Box<dyn Fn(&Path, bool, bool) -> Result<u64, Error> + 'a>;
    let writes: [Write<'_>; 2] = [
        Box::new(|path, overwrite, _| {
            let done = export_to(
                &*container,
                &mut List::of(&*container),
                FileKind::Jsonl,
                to_file(path, overwrite),
                &mut |_| (),
                &Cancel::new(),
            );
            done.map(|done| done.records)
        }),
        Box::new(|path, overwrite, is_refused| {
            let maker: &dyn Maker = if is_refused { &never } else { &maker };
            let export = Export::of(Arc::clone(&container), maker);
            let done = export.to(to_file(path, overwrite), &mut |_| (), &mut || Ok(()));
            done.map(|done| done.outputs)
        }),
    ];
    for write in writes {
        fs::write(&path, "old").expect("a file");
        match write(&path, false, true) {
            Err(Error::Exists { path }) => assert_eq!(path, Path::new("out")),
            other => panic!("{other:?}"),
        }
        assert_eq!(fs::read_to_string(&path).expect("the file"), "old");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).expect("a mode");
        }
        assert_eq!(write(&path, true, false).expect("it is written"), 20);
        assert_eq!(fs::read_to_string(&path).expect("the file"), expected);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).expect("the file").permissions().mode();
            assert_eq!(mode & 0o7777, 0o640);
        }
        assert_eq!(names(&folder), ["out"]);
        fs::remove_file(&path).expect("it goes");
        assert_eq!(write(&path, false, false).expect("it is written"), 20);
        assert_eq!(fs::read_to_string(&path).expect("the file"), expected);
        // Where no folder is.
        match write(&theirs, false, true) {
            Err(Error::Write { path, .. }) => assert_eq!(path, theirs),
            other => panic!("{other:?}"),
        }
        assert_eq!(names(&folder), ["out"]);
    }

    // Somebody takes the name while it is written.
    fs::remove_file(&path).expect("it goes");
    let maker = make(|record, out, _| {
        if number_of(record) == 9 {
            fs::write(&path, "theirs").expect("a file");
        }
        Ok(copy(record, out))
    });
    let export = Export::of(container.clone(), &maker);
    let done = export.to(to_file(&path, false), &mut |_| (), &mut || Ok(()));
    assert!(matches!(done, Err(Error::Exists { .. })), "{done:?}");
    assert_eq!(names(&folder), ["out"]);
    assert_eq!(fs::read_to_string(&path).expect("the file"), "theirs");
}

#[test]
fn a_stream_gets_the_same_bytes() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("out");
    let text = "{\"a\": 1}\n[2]\n{\"broken\n\"4\"\n".repeat(1_000);
    let list = document("[1,\n[2,\n3], {\"a\":\n4}]");
    for container in [lines(text), list, lines("")] {
        for format in [FileKind::Jsonl, FileKind::Json] {
            let to = |to: To<'_>| {
                let mut told = Vec::new();
                let mut matches = List::of(&*container);
                let mut progress = |part| told.push(part);
                let cancel = Cancel::new();
                let done = export_to(
                    &*container,
                    &mut matches,
                    format,
                    to,
                    &mut progress,
                    &cancel,
                );
                assert!(told.is_sorted_by(|one, next| one < next), "{told:?}");
                assert!(told[0] > 0.0);
                assert_eq!(told.last(), Some(&1.0));
                let done = done.expect("it is written");
                // Now and then, and not only at the end.
                assert!(done.records < 1_000 || told.len() > 100);
                done
            };
            let mut stream = Vec::new();
            let done = to(To::Stream(&mut stream));
            assert_eq!(to(to_file(&path, true)), done);
            assert!(fs::read(&path).expect("the file") == stream);
            // And as `export` does it.
            let mut matches = List::of(&*container);
            let old = export(
                &*container,
                &mut matches,
                format,
                &path,
                true,
                &Cancel::new(),
            );
            assert_eq!(old.expect("it is written"), done);
            assert!(fs::read(&path).expect("the file") == stream);
        }
        for frame in [of_lines(), of_json()] {
            let lead = frame.lead;
            let maker = make(|record, out, _| {
                out.extend(lead);
                Ok(copy(record, out))
            });
            let export = Export::of(Arc::clone(&container), &maker).frame(frame);
            let (done, stream) = export.bytes();
            let written = export.to(to_file(&path, true), &mut |_| (), &mut || Ok(()));
            assert_eq!(written.expect("it is written"), done);
            assert!(fs::read(&path).expect("the file") == stream);
        }
    }
}

#[test]
fn a_large_broken_record_does_not_reach_a_stream() {
    let large = |end: &str| format!("[{}{end}", "1234567,".repeat(3 * MIB as usize / 8));
    let text = ["1", &large("8}"), "2", &large("8]"), &large("\"cut"), "3"].join("\n");
    let container = lines(text.clone());
    let mut stream = Vec::new();
    let done = export_to(
        &*container,
        &mut List::of(&*container),
        FileKind::Json,
        To::Stream(&mut stream),
        &mut |_| (),
        &Cancel::new(),
    );
    let done = done.expect("it is written");
    assert_eq!((done.records, done.skipped), (4, 2));
    let expected = ["1", "2", &large("8]"), "3"].join(",\n");
    assert!(stream == format!("[\n{expected}\n]\n").into_bytes());

    // It is changed between the two looks at it. What was written cannot be taken back,
    // so nobody may believe that it is whole.
    let good = large("8]");
    let last = good.len() as u64 - 1;
    let container = lines(good.clone());
    let mut matches = List::of(&*container);
    let changes: Arc<dyn Container> = Arc::new(Cut::new(container, 1).reads(Changes {
        bytes: good.into_bytes(),
        at: last,
        looks: AtomicU64::new(0),
    }));
    let done = export_to(
        &*changes,
        &mut matches,
        FileKind::Json,
        To::Stream(&mut Vec::new()),
        &mut |_| (),
        &Cancel::new(),
    );
    assert!(matches!(done, Err(Error::Changed)), "{done:?}");
}

/// Bytes of which one is another from the second look on.
struct Changes {
    bytes: Vec<u8>,
    at: u64,
    looks: AtomicU64,
}

impl ReadAt for Changes {
    fn size(&self) -> u64 {
        self.bytes.size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let count = self.bytes.read_at(offset, buffer)?;
        let is_there = (offset..offset + count as u64).contains(&self.at);
        if is_there && self.looks.fetch_add(1, Ordering::SeqCst) > 0 {
            buffer[(self.at - offset) as usize] = b'}';
        }
        Ok(count)
    }
}

/// A stream that takes so many bytes and is closed then.
struct Closes {
    left: usize,
    writes_after_that: usize,
}

impl io::Write for Closes {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.left == 0 {
            self.writes_after_that += 1;
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        let count = bytes.len().min(self.left);
        self.left -= count;
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_stream_that_closes() {
    let container = numbers(200_000);
    let working = AtomicI64::new(0);
    let maker = make(|record, out, _| {
        working.fetch_add(1, Ordering::SeqCst);
        let made = copy(record, out);
        working.fetch_sub(1, Ordering::SeqCst);
        Ok(made)
    });
    let export = Export::new(Arc::new(Cut::new(container.clone(), 1_000)), &maker);
    for has_maker in [true, false] {
        let mut stream = Closes {
            left: 10 * 1024,
            writes_after_that: 0,
        };
        let to = To::Stream(&mut stream);
        let error = if has_maker {
            export.to(to, &mut |_| (), &mut || Ok(())).err()
        } else {
            let mut matches = List::of(&*container);
            let format = FileKind::Jsonl;
            export_to(
                &*container,
                &mut matches,
                format,
                to,
                &mut |_| (),
                &Cancel::new(),
            )
            .err()
        };
        match error {
            Some(Error::Write { path, reason }) => {
                assert_eq!(path, Path::new(exporting::STANDARD_OUTPUT.as_str()));
                assert_eq!(reason.kind(), io::ErrorKind::BrokenPipe);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(working.load(Ordering::SeqCst), 0);
        // Only the one that has told it.
        assert_eq!(stream.writes_after_that, 1);
    }
}

#[test]
fn a_stream_that_is_slow() {
    let text: String = (0..2_000)
        .map(|number| format!("{number:02000}\n"))
        .collect();
    let file = lines(text);
    let one_output = 20 * 2_000_u64;
    // One chunk makes more than may wait, or many of them do.
    for (threads, records_in_a_chunk) in [(1, 1_000), (3, 1_000), (3, 10_u64)] {
        let kept = Kept::default();
        let maker = make(|record, out, _| {
            out.extend(record.text.expect("it is small").repeat(20));
            kept.make(one_output as usize);
            Ok(Made::Outputs(1))
        });
        let cut = Cut::new(file.clone(), records_in_a_chunk as usize);
        let export = Export::new(Arc::new(cut), &maker).threads(threads as usize);
        let mut has_waited = false;
        let mut stream = Drain {
            kept: &kept,
            before: &mut || {
                if !std::mem::replace(&mut has_waited, true) {
                    kept.wait_until_quiet(KEPT_BYTES - MIB);
                }
            },
            size: 0,
        };
        let done = export.to(To::Stream(&mut stream), &mut |_| (), &mut || Ok(()));
        assert_eq!(done.expect("it is written"), counted(2_000));
        assert_eq!(stream.size, 2_000 * one_output);
        let most = threads * (KEPT_BYTES + one_output);
        assert!(kept.most() <= most, "{threads}: {} of {most}", kept.most());
    }
}

/// Writes a record as many times as its first byte says, in the form of a frame.
fn times(frame: &Frame) -> impl Maker + use<> {
    let lead = frame.lead;
    let end = match (&frame.head[..], lead) {
        (_, b",\n") => "",
        (head, _) if head.ends_with(b"\r\n") => "\r\n",
        _ => "\n",
    };
    make(
        move |record: &Candidate<'_>, out: &mut Vec<u8>, _: &Cancel| {
            let Some(text) = record.text else {
                return Ok(Made::Failed);
            };
            let count = match text.first() {
                Some(b'!') => return Ok(Made::Broken),
                Some(b'?') => return Ok(Made::Failed),
                Some(digit) => u64::from(digit - b'0'),
                None => 0,
            };
            for number in 0..count {
                out.extend(lead);
                if end == "\r\n" {
                    // A cell with a line end in it, and quotes.
                    out.extend(format!("{number},\"a\"\"\r\n\"\"b\",").as_bytes());
                }
                out.extend(text);
                out.extend(end.as_bytes());
            }
            Ok(Made::Outputs(count))
        },
    )
}

fn frames() -> [Frame; 4] {
    [of_lines(), of_json(), of_table("\r\n"), of_table("\n")]
}

/// The first outputs of a container.
#[track_caller]
fn first(container: &dyn Container, maker: &dyn Maker, frame: &Frame, most: First) -> Preview {
    let mut matches = List::of(container);
    let cancel = Cancel::new();
    first_outputs(container, &mut matches, maker, frame, most, &cancel).expect("it reads")
}

const PLENTY: First = First {
    records: 1_000,
    outputs: 1_000,
    bytes: MIB,
};

#[test]
fn a_preview_is_the_beginning_of_the_export() {
    let texts = ["1a\n0\n!\n3b\n\n?\n2c\n1d", "0\n!\n0", ""];
    for text in texts {
        let container = lines(text);
        for frame in frames() {
            let maker = times(&frame);
            let export = Export::of(Arc::clone(&container), &maker).frame(frame.clone());
            let (done, whole) = export.text();
            let all = first(&*container, &maker, &frame, PLENTY);
            // All but the end.
            let end = if done.outputs == 0 { b"" } else { frame.tail };
            let end = std::str::from_utf8(end).expect("UTF-8");
            assert_eq!(all.text.clone() + end, whole);
            assert!(all.is_all);
            assert_eq!(all.outputs, done.outputs);
            assert_eq!((all.skipped, all.failed), (done.skipped, done.failed));
            assert_eq!(all.looked, text.lines().count() as u64);
            // And any part of it.
            for outputs in 1..=done.outputs {
                let most = First { outputs, ..PLENTY };
                let part = first(&*container, &maker, &frame, most);
                assert_eq!(part.outputs, outputs);
                assert!(whole.starts_with(&part.text), "{:?}", part.text);
                // A whole output ends with the text of its record.
                let is_letter = |last: char| last.is_ascii_alphabetic();
                assert!(part.text.trim_end().ends_with(is_letter), "{:?}", part.text);
                assert!(!part.is_all);
                if outputs == done.outputs {
                    assert_eq!(part.text, all.text);
                } else {
                    assert!(part.text.len() < all.text.len());
                }
            }
        }
    }
}

#[test]
fn a_preview_ends_at_its_limits() {
    let container = lines("1a\n0\n3b\n1cé\n1d\n");
    let of = |maker: &dyn Maker, frame: &Frame, most| {
        let found = first(&*container, maker, frame, most);
        (found.text, found.outputs, found.looked, found.is_all)
    };
    let frame = of_lines();
    let maker = times(&frame);
    let of_text = |most| of(&maker, &frame, most);
    let text = |text: &str, outputs, looked, is_all| (text.to_owned(), outputs, looked, is_all);
    // Records.
    let records = |records| First { records, ..PLENTY };
    assert_eq!(of_text(records(0)), text("", 0, 0, false));
    assert_eq!(of_text(records(2)), text("1a\n", 1, 2, false));
    assert_eq!(
        of_text(records(4)),
        text("1a\n3b\n3b\n3b\n1cé\n", 5, 4, false)
    );
    // Nobody has asked whether there are more.
    assert!(!of_text(records(5)).3);
    assert!(of_text(records(6)).3);
    // Outputs, also between those of one record.
    let outputs = |outputs| First { outputs, ..PLENTY };
    assert_eq!(of_text(outputs(0)), text("", 0, 0, false));
    assert_eq!(of_text(outputs(3)), text("1a\n3b\n3b\n", 3, 3, false));
    // Bytes. The mark takes three.
    let bytes = |bytes| First { bytes, ..PLENTY };
    assert_eq!(
        of_text(bytes(100)),
        text("1a\n3b\n3b\n3b\n1cé\n1d\n", 6, 5, true)
    );
    assert_eq!(
        of_text(bytes(20)),
        text("1a\n3b\n3b\n3b\n1cé\n1d\n", 6, 5, false)
    );
    assert_eq!(
        of_text(bytes(19)),
        text("1a\n3b\n3b\n3b\n1cé…", 5, 5, false)
    );
    // In the middle of the character of two bytes.
    assert_eq!(of_text(bytes(18)), text("1a\n3b\n3b\n3b\n1c…", 5, 5, false));
    assert_eq!(of_text(bytes(16)), text("1a\n3b\n3b\n3b\n1…", 5, 4, false));
    assert_eq!(of_text(bytes(5)), text("1a…", 1, 3, false));
    assert_eq!(of_text(bytes(3)), text("1a\n", 1, 1, false));

    // A head that is longer than all may be.
    let frame = of_table("\r\n");
    let maker = times(&frame);
    assert_eq!(of(&maker, &frame, bytes(5)), text("…", 0, 0, false));
    // One that leaves no room for an output is all that is shown.
    assert_eq!(
        of(&maker, &frame, records(0)),
        text("\u{feff}a\r\n", 0, 0, false)
    );

    // Bytes that are not UTF-8 are shown as elsewhere.
    let broken = lines(b"1\xff\n".to_vec());
    let found = first(&*broken, &times(&of_lines()), &of_lines(), PLENTY);
    assert_eq!((found.text.as_str(), found.outputs), ("1\u{fffd}\n", 1));
}

#[test]
fn a_preview_asks_for_no_more_than_it_needs() {
    struct Counts<'a>(List, usize, &'a Cancel);
    impl Matching for Counts<'_> {
        fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
            self.1 += 1;
            if self.1 == 4 {
                self.2.cancel();
            }
            self.0.next(cancel)
        }
    }
    // Three records in each answer.
    let container = lines("1a\n".repeat(30));
    let maker = times(&of_lines());
    let of = |most| {
        let cancel = Cancel::new();
        let mut matches = Counts(List::of(&*container), 0, &cancel);
        let found = first_outputs(
            &*container,
            &mut matches,
            &maker,
            &of_lines(),
            most,
            &cancel,
        );
        (found, matches.1)
    };
    for (most, asked) in [
        (
            First {
                records: 0,
                ..PLENTY
            },
            0,
        ),
        (
            First {
                records: 3,
                ..PLENTY
            },
            1,
        ),
        (
            First {
                records: 4,
                ..PLENTY
            },
            2,
        ),
        (
            First {
                outputs: 6,
                ..PLENTY
            },
            2,
        ),
        (First { bytes: 9, ..PLENTY }, 1),
        (
            First {
                bytes: 10,
                ..PLENTY
            },
            2,
        ),
    ] {
        let (found, count) = of(most);
        found.expect("it reads");
        assert_eq!(count, asked, "{most:?}");
    }
    // The signal.
    let (found, count) = of(PLENTY);
    assert!(matches!(found, Err(Error::Cancelled)), "{found:?}");
    assert_eq!(count, 4);
}

#[test]
fn a_preview_leaves_out_what_an_export_leaves_out() {
    let mut text = b"[1]\n[2\n".to_vec();
    text.extend(b"\"".iter().chain(&vec![b'x'; 65 * MIB as usize]));
    text.extend(b"\"\n[3]");
    let container = lines(text);
    let first_of = |kind, frame: Frame, most| {
        let found = first(&*container, &AsIs(kind), &frame, most);
        (
            found.text,
            found.outputs,
            found.looked,
            found.skipped,
            found.failed,
        )
    };
    // A record that is too large to be read as a whole is shown as far as there is room.
    let begun = format!("\"{}…", "x".repeat(8));
    let few = |bytes| First { bytes, ..PLENTY };
    let of_json = first_of(FileKind::Json, of_json(), few(19));
    assert_eq!(of_json, (format!("[\n[1],\n{begun}"), 2, 3, 1, 0));
    let of_lines_ = first_of(FileKind::Jsonl, of_lines(), few(19));
    assert_eq!(of_lines_, (format!("[1]\n[2\n{begun}"), 3, 3, 0, 0));

    // A line break between two tokens of a document becomes a blank, as in an export.
    let mut text = b"[{\n\"a\":\n\"".to_vec();
    text.extend(vec![b'x'; 65 * MIB as usize]);
    text.extend(b"\"}]");
    let found = first(
        &*document(text),
        &AsIs(FileKind::Jsonl),
        &of_lines(),
        few(14),
    );
    assert_eq!(found.text, "{ \"a\": \"xxx…");

    // The names of members and the numbers reach the maker.
    let object = document("{\"a\\u0062\": 1, \"c\": [\n2]}");
    let maker = Make {
        make: |record: &Candidate<'_>, out: &mut Vec<u8>, _: &Cancel| {
            let (number, key) = (record.number, record.key);
            out.extend(format!("{number:?} {key:?} {}\n", record.bytes).as_bytes());
            Ok(Made::Outputs(1))
        },
        needs_number: true,
    };
    let found = first(&*object, &maker, &of_lines(), PLENTY);
    assert_eq!(
        found.text,
        "Some(1) Some(\"ab\") 1\nSome(2) Some(\"c\") 4\n"
    );
}

/// The same records with a maker and without one.
#[track_caller]
fn assert_as_export(container: &Arc<dyn Container>, records_in_a_chunk: usize, threads: usize) {
    for (format, frame) in [(FileKind::Jsonl, of_lines()), (FileKind::Json, of_json())] {
        let maker = AsIs(format);
        let cut = Cut::new(Arc::clone(container), records_in_a_chunk);
        let export = Export::new(Arc::new(cut), &maker).frame(frame);
        let (done, made) = export.threads(threads).bytes();
        let mut stream = Vec::new();
        let old = export_to(
            &**container,
            &mut List::of(&**container),
            format,
            To::Stream(&mut stream),
            &mut |_| (),
            &Cancel::new(),
        );
        let old = old.expect("it is written");
        assert_eq!((done.outputs, done.skipped), (old.records, old.skipped));
        assert_eq!((done.failed, done.first_failed), (0, None));
        assert!(made == stream, "other bytes as {format:?}");
    }
}

#[test]
fn large_records_as_they_are_equal_export() {
    let large = |bytes: u64| {
        let mut text = vec![b'x'; bytes as usize];
        (text[0], text[bytes as usize - 1]) = (b'"', b'"');
        text
    };
    let mut text = b"1\n".to_vec();
    // The last one is as large as a record may be.
    for bytes in [17 * MIB, 64 * MIB] {
        text.extend(large(bytes));
        text.extend(b"\n\"broken\n");
    }
    assert_as_export(&lines(text), 2, 2);
}

/// Pieces of a record that the conditions below look at.
fn record() -> impl Strategy<Value = String> {
    prop_oneof![
        3 => (0..9_u8).prop_map(|a| format!("{{\"a\":{a}}}")),
        2 => (0..9_u8, "[a-z]{0,30}").prop_map(|(a, b)| format!("{{\"b\":\"{b}\", \"a\" : {a}}}")),
        1 => generated::json().prop_map(|value| value.compact()),
    ]
}

#[derive(Clone, Debug)]
struct File {
    text: String,
    is_document: bool,
}

impl File {
    fn open(&self) -> Arc<dyn Container> {
        if self.is_document {
            document(self.text.clone())
        } else {
            lines(self.text.clone())
        }
    }
}

fn files() -> impl Strategy<Value = File> {
    let broken = "[a-z{\\[\"]{0,10}x";
    let line = prop_oneof![5 => record(), 1 => broken.boxed(), 1 => Just(String::new())];
    let of_lines = (prop::collection::vec(line, 0..60), any::<bool>()).prop_map(|(all, ends)| {
        let end = if ends && !all.is_empty() { "\n" } else { "" };
        File {
            text: all.join("\n") + end,
            is_document: false,
        }
    });
    let of_document = |text| File {
        text,
        is_document: true,
    };
    let list = prop::collection::vec(record(), 0..60)
        .prop_map(move |all| of_document(format!("[ {}\n]", all.join(" ,\n"))));
    let object = prop::collection::vec(("[ab]{1,3}", record()), 0..60).prop_map(move |all| {
        let members = all
            .iter()
            .map(|(name, value)| format!("\"{name}\": {value}"));
        of_document(format!("{{{}}}", members.collect::<Vec<_>>().join(",\n")))
    });
    prop_oneof![of_lines, list, object]
}

const CONDITIONS: [&str; 9] = [
    "a > 3",
    "a == 1",
    "$valid",
    "not $valid",
    "$line % 3 == 1",
    "$key contains \"b\" or a == 2",
    "$bytes > 12",
    "\"b\"",
    "exists(b) and $line > 5",
];

/// What the maker of the property test makes of a record: none, one or two outputs, or
/// nothing at all, which it finds out late.
fn some_outputs(record: &Candidate<'_>, out: &mut Vec<u8>) -> Made {
    let text = record.text.expect("it is small");
    let number = record.number.unwrap_or(0);
    let count = text.len() as u64 % 3;
    for output in 0..count {
        let name = record.key.unwrap_or("");
        write!(io_text(out), ",\n{output} {number} {name} ").expect("it writes");
        out.extend(text);
    }
    if validate(text).is_err() {
        Made::Broken
    } else if text.len() % 7 == 1 {
        Made::Failed
    } else {
        Made::Outputs(count)
    }
}

/// The same export as a plain loop makes it.
fn plain(
    container: &dyn Container,
    test: Option<&dyn RecordTest>,
    maker: &dyn Maker,
) -> (Counted, Vec<u8>) {
    let (mut done, mut all_made) = (counted(0), Vec::new());
    let source = container.bytes();
    for (record, number) in all(container).into_iter().zip(1..) {
        let span = record.text().expect("it has an end");
        let text = source.read_span(span).expect("it reads");
        let name = record
            .key
            .map(|key| source.read_span(key).expect("it reads"));
        let name = name.map(|name| serde_json::from_slice::<String>(&name).expect("a name"));
        let candidate = Candidate {
            text: Some(&text),
            bytes: span.len(),
            number: Some(number),
            key: name.as_deref(),
        };
        let matches = |test: &dyn RecordTest| {
            let verdict = test.test(&candidate, &Cancel::new());
            verdict.expect("it ends").truth.is_true()
        };
        if !test.is_none_or(matches) {
            continue;
        }
        let mut made = Vec::new();
        match maker
            .make(&candidate, &mut made, &Cancel::new())
            .expect("it ends")
        {
            Made::Outputs(count) => {
                done.outputs += count;
                all_made.extend(made);
            }
            Made::Broken => done.skipped += 1,
            Made::Failed => {
                done.failed += 1;
                done.first_failed.get_or_insert(number);
            }
        }
    }
    if done.outputs == 0 {
        return (done, b"[]\n".to_vec());
    }
    let bytes = [b"[\n", &all_made[2..], b"\n]\n"].concat();
    (done, bytes)
}

/// What the pass knows when the export begins.
#[derive(Clone, Copy, Debug)]
enum Pass {
    None,
    New,
    Runs,
    Half,
    Done,
}

proptest! {
    #[test]
    fn every_choice_gives_the_same_bytes(
        file in files(),
        condition in prop::sample::select(&CONDITIONS[..]),
        records_in_a_chunk in prop_oneof![1..9_usize, 60..61_usize],
        threads in 1..=4_usize,
        needs_number in any::<bool>(),
        seed in any::<u64>(),
        pass in prop::sample::select(vec![
            Pass::None, Pass::New, Pass::Runs, Pass::Half, Pass::Done,
        ]),
    ) {
        let container = file.open();
        let maker = Make {
            // Without a promise there may be a number or not.
            make: |record: &Candidate<'_>, out: &mut Vec<u8>, _: &Cancel| {
                let number = record.number.filter(|_| needs_number);
                Ok(some_outputs(&Candidate { number, ..*record }, out))
            },
            needs_number,
        };
        let expected = plain(&*container, None, &maker);
        let cut: Arc<dyn Container> = Arc::new(Cut::new(Arc::clone(&container), records_in_a_chunk));
        let export = || Export::of(Arc::clone(&cut), &maker).frame(of_json()).threads(threads);
        prop_assert_eq!(export().bytes(), expected);

        let by_record = ByCondition::of(condition);
        let expected = plain(&*container, Some(&*by_record), &maker);
        let whole: Arc<dyn RecordTest> = Arc::new(Whole { test: Arc::clone(&by_record), seed });
        for test in [by_record, whole] {
            let passes = Passes::new();
            let count = if matches!(pass, Pass::None | Pass::New) { 0 } else { 2 };
            let filtered = passes.open(&cut, condition, Arc::clone(&test), 0, 0, Arc::new(|| ()));
            let mut working = Some(workers(&passes, count));
            match pass {
                Pass::None | Pass::New | Pass::Runs => {}
                Pass::Half => {
                    // Only what a search in the middle needs.
                    filtered.stop_counting();
                    let from = cut.extent().span.end / 2;
                    let mut search = filtered.search(from, Direction::Forward, true);
                    wait_until("a match", || {
                        let found = search.next(1, &Cancel::new()).expect("it reads");
                        found.end != End::Pending
                    });
                    working = None;
                }
                Pass::Done => drop(wait_until_done(&filtered)),
            }
            let known = (!matches!(pass, Pass::None)).then_some(&filtered);
            let found = export().choice(Choice::Matching { test: &*test, known }).bytes();
            prop_assert_eq!(&found, &expected, "{} {:?}", condition, pass);
            drop(working);
        }
    }
}

/// What a pass has tested is not read again, but for the matches.
#[test]
fn a_tested_chunk_is_not_walked() {
    let cut = Arc::new(Cut::new(numbers(400), 100));
    let shared: Arc<dyn Container> = cut.clone();
    assert_eq!(cut.kind(), ContainerKind::List);
    let passes = Passes::new();
    let _workers = workers(&passes, 1);
    // Many in chunk 0, three in chunk 1, and none in the others.
    let condition = "$line < 80 or $line >= 199 and $line < 202";
    let filtered = open(&passes, &shared, condition);
    assert_eq!(wait_until_done(&filtered).matched, 82);
    lock(&cut.walked).clear();
    let maker = make(|record, out, _| Ok(copy(record, out)));
    let export = Export::of(shared, &maker).choice(Choice::Matching {
        test: &Panics,
        known: Some(&filtered),
    });
    assert_eq!(export.bytes().0, counted(82));
    assert_eq!(*lock(&cut.walked), [0]);
    let mut picked = lock(&cut.picked).clone();
    picked.sort_unstable();
    assert_eq!(picked, [1, 2]);
}

proptest! {
    #[test]
    fn records_as_they_are_equal_export(
        file in files(),
        spaces in generated::spaces(),
        items in prop::collection::vec(generated::json(), 0..20),
        records_in_a_chunk in 1..9_usize,
        threads in 1..=3_usize,
    ) {
        assert_as_export(&file.open(), records_in_a_chunk, threads);
        // Records over several lines.
        let list = document(generated::Json::List(items).spaced(&spaces));
        assert_as_export(&list, records_in_a_chunk, threads);
    }
}

// ------------------------------------------------------------ pending changes

/// What an export of rows writes, to a stream and to a file: the same.
#[track_caller]
fn of_rows(
    container: &dyn Container,
    laid: &dyn Laid,
    shown: &[Shown],
    format: FileKind,
) -> (Exported, Vec<u8>) {
    let rows = rows_of(shown);
    let run = |to: To<'_>| {
        let (progress, cancel) = (&mut |_| (), Cancel::new());
        let mut rows = Rows::of(&rows, 3);
        export_rows(container, laid, &mut rows, format, to, progress, &cancel)
    };
    let mut stream = Vec::new();
    let done = run(To::Stream(&mut stream)).expect("it is written");
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("out");
    let to_file = run(to_file(&path, false)).expect("it is written");
    assert_eq!(to_file, done);
    assert!(fs::read(&path).expect("the file") == stream);
    (done, stream)
}

/// What a plain loop writes of texts that are records.
fn as_they_are<'a>(texts: impl Iterator<Item = &'a [u8]>, format: FileKind) -> (Exported, Vec<u8>) {
    let (mut written, mut skipped) = (Vec::new(), 0);
    for text in texts {
        if format == FileKind::Json && validate(text).is_err() {
            skipped += 1;
        } else if format == FileKind::Json {
            written.push(text.to_vec());
        } else {
            let blank = |&byte: &u8| if byte == b'\n' { b' ' } else { byte };
            written.push(text.iter().map(blank).collect());
        }
    }
    let done = Exported {
        records: written.len() as u64,
        skipped,
    };
    let bytes = match (format, written.is_empty()) {
        (FileKind::Jsonl, _) => written
            .iter()
            .flat_map(|one| [one, &b"\n"[..]].concat())
            .collect(),
        (FileKind::Json, true) => b"[]\n".to_vec(),
        (FileKind::Json, false) => [b"[\n", &written.join(&b",\n"[..])[..], b"\n]\n"].concat(),
    };
    (done, bytes)
}

/// Every way to export records as they are gives what a plain loop gives of the records as
/// they look now.
#[track_caller]
fn assert_as_they_look(container: &Arc<dyn Container>, laid: &Arc<dyn Laid>) {
    let shown = shown(&**container, &**laid);
    let counted_ones = || shown.iter().filter(|shown| !shown.is_deleted());
    for (format, frame) in [(FileKind::Jsonl, of_lines()), (FileKind::Json, of_json())] {
        let expected = as_they_are(counted_ones().map(|shown| &shown.text[..]), format);
        let found = of_rows(&**container, &**laid, &shown, format);
        assert_eq!(found, expected, "rows as {format:?}");
        for threads in [1, 3] {
            let maker = AsIs(format);
            let cut = Cut::new(Arc::clone(container), 2);
            let export = Export::new(Arc::new(cut), &maker).frame(frame.clone());
            let (done, bytes) = export.over(laid).threads(threads).bytes();
            let done = Exported {
                records: done.outputs,
                skipped: done.skipped,
            };
            assert_eq!((done, bytes), expected, "made as {format:?}");
        }
    }
}

fn world(container: &Arc<dyn Container>) -> World {
    World::new(container)
}

proptest! {
    /// Also when there are changes, and none of them is here.
    #[test]
    fn an_untouched_file_gives_the_same_bytes(
        file in files(),
        spaces in generated::spaces(),
        items in prop::collection::vec(generated::json(), 0..20),
        records_in_a_chunk in 1..9_usize,
        threads in 1..=3_usize,
        at_once in 1..9_usize,
        seed in any::<u64>(),
    ) {
        let list = document(generated::Json::List(items).spaced(&spaces));
        for container in [file.open(), list] {
            let records = all(&*container);
            for laid in [untouched(), Arc::new(Elsewhere)] {
                let rows = rows_of(&shown(&*container, &*laid));
                for (format, frame) in [(FileKind::Jsonl, of_lines()), (FileKind::Json, of_json())] {
                    let (progress, cancel) = (&mut |_| (), Cancel::new());
                    let (mut old, mut new) = (Vec::new(), Vec::new());
                    let to = To::Stream(&mut old);
                    let mut matches = List(vec![records.clone()]);
                    let done = export_to(&*container, &mut matches, format, to, progress, &cancel);
                    let to = To::Stream(&mut new);
                    let mut some = Rows::of(&rows, at_once);
                    let of_rows =
                        export_rows(&*container, &*laid, &mut some, format, to, progress, &cancel);
                    prop_assert_eq!(done.expect("written"), of_rows.expect("written"));
                    prop_assert!(old == new);

                    let maker = AsIs(format);
                    let most = First { outputs: 1 + seed % 9, bytes: 1 + seed % 300, ..PLENTY };
                    let mut some = Rows::of(&rows, at_once);
                    let preview =
                        first_of_rows(&*container, &*laid, &mut some, &maker, &frame, most, &cancel);
                    prop_assert_eq!(preview.expect("it reads"), first(&*container, &maker, &frame, most));

                    let by_record = ByCondition::of("a > 3 or $line % 5 == 1");
                    let cut: Arc<dyn Container> =
                        Arc::new(Cut::new(Arc::clone(&container), records_in_a_chunk));
                    let whole = Whole { test: Arc::clone(&by_record), seed };
                    for test in [&*by_record, &whole] {
                        let choice = Choice::Matching { test, known: None };
                        let export = |laid| {
                            let export = Export::of(Arc::clone(&cut), &maker).frame(frame.clone());
                            export.over(laid).choice(choice).threads(threads).bytes()
                        };
                        prop_assert_eq!(export(&laid), export(&untouched()));
                    }
                }
            }
        }
    }
}

#[test]
fn deleted_records_are_left_out() {
    let texts = ["{\"a\":1}", "[2]", "broken", "4", "5"];
    for container in [
        lines(texts.join("\n")),
        document("[{\"a\":\n1}, [2] ,3,4,5]"),
        document("{\"a\":1,\"b\":2,\"c\":3,\"d\":4,\"e\":5}"),
    ] {
        for deleted in [vec![0], vec![4], vec![2, 3], vec![0, 1, 2, 3, 4]] {
            let mut world = world(&container);
            let laid = world.act(deleted.iter().map(|at| Act::Delete(*at))).laid;
            assert_eq!(laid.deleted(), deleted.len() as u64);
            assert_as_they_look(&container, &laid);
            // They are not counted at all, also when they are broken.
            let kept = 5 - deleted.len() as u64;
            let shown = shown(&*container, &*laid);
            let (done, bytes) = of_rows(&*container, &*laid, &shown, FileKind::Json);
            assert_eq!(done.records + done.skipped, kept);
            let read: serde_json::Value = serde_json::from_slice(&bytes).expect("it is JSON");
            assert_eq!(
                read.as_array().expect("an array").len() as u64,
                done.records
            );
        }
    }
}

#[test]
fn kept_records_are_left_out() {
    let container = lines("1\n2\n3\n4\n");
    let mut world = world(&container);
    let acts = [
        Act::Set(1, b"22".to_vec()),
        Act::Set(2, b"33".to_vec()),
        Act::Insert(Some(2), b"new".to_vec()),
        Act::Insert(Some(2), b"kept".to_vec()),
    ];
    let laid = world.act(acts).laid;
    let mut shown = shown(&*container, &*laid);
    // One of the file, and a new one.
    (shown[1].row.is_kept, shown[4].row.is_kept) = (true, true);
    assert_eq!(shown[4].text, b"kept");
    let (done, bytes) = of_rows(&*container, &*laid, &shown, FileKind::Jsonl);
    assert_eq!((done.records, &bytes[..]), (4, &b"1\n33\nnew\n4\n"[..]));
    let mut rows = Rows::of(&rows_of(&shown), 9);
    let maker = AsIs(FileKind::Jsonl);
    let cancel = Cancel::new();
    let found = first_of_rows(
        &*container,
        &*laid,
        &mut rows,
        &maker,
        &of_lines(),
        PLENTY,
        &cancel,
    );
    let found = found.expect("it reads");
    assert_eq!((&found.text[..], found.looked), ("1\n33\nnew\n4\n", 4));

    // An export that tests by itself finds that they do not match.
    let test = ByCondition::of(". < 20 or . == 33");
    let choice = Choice::Matching {
        test: &*test,
        known: None,
    };
    let export = Export::of(Arc::clone(&container), &maker);
    assert_eq!(export.over(&laid).choice(choice).text().1, "1\n33\n4\n");
}

#[test]
fn new_records_stand_at_their_places() {
    let new = |after, text: &str| Act::Insert(after, text.as_bytes().to_vec());
    // The two at one place come in the order in which they stand there.
    let acts = || {
        [
            new(Some(1), "20"),
            new(None, "0"),
            new(Some(1), "\"b\\n\""),
            new(None, "1"),
            new(Some(3), "broken"),
            Act::Delete(1),
            Act::Delete(3),
            Act::Set(2, b"3".to_vec()),
        ]
    };
    for (container, breaks) in [
        (lines("10\n12\n30\n40"), "9"),
        (document("[10,12,30 ,\n40]"), "[\n9]"),
    ] {
        let mut world = world(&container);
        let laid = world
            .act(acts().into_iter().chain([new(Some(2), breaks)]))
            .laid;
        assert_as_they_look(&container, &laid);
        let shown = shown(&*container, &*laid);
        let (_, bytes) = of_rows(&*container, &*laid, &shown, FileKind::Jsonl);
        let one_line = breaks.replace('\n', " ");
        let expected = format!("0\n1\n10\n20\n\"b\\n\"\n3\n{one_line}\nbroken\n");
        assert_eq!(String::from_utf8_lossy(&bytes), expected);

        // They have no number, and the others keep theirs.
        let maker = Make {
            make: |record: &Candidate<'_>, out: &mut Vec<u8>, _: &Cancel| {
                writeln!(io_text(out), "{:?} {}", record.number, record.bytes).expect("it writes");
                Ok(if record.bytes == 6 {
                    Made::Failed
                } else {
                    Made::Outputs(1)
                })
            },
            needs_number: true,
        };
        for in_a_chunk in [1, 2, 3, 9] {
            for threads in [1, 3] {
                let cut = Cut::new(Arc::clone(&container), in_a_chunk);
                let export = Export::new(Arc::new(cut), &maker).over(&laid);
                let (done, text) = export.threads(threads).text();
                let breaks = breaks.len();
                let expected = format!(
                    "None 1\nNone 1\nSome(1) 2\nNone 2\nNone 5\nSome(3) 1\nNone {breaks}\n"
                );
                assert_eq!(text, expected);
                // The one that failed has no number to be named by.
                assert_eq!((done.outputs, done.failed, done.first_failed), (7, 1, None));
            }
        }
    }
}

/// It has no chunk, and no record that a new one could follow.
#[test]
fn an_empty_list_has_new_records() {
    for container in [lines(""), document("[]"), document(" [ \n ] ")] {
        let mut world = world(&container);
        let new = |text: &str| Act::Insert(None, text.as_bytes().to_vec());
        let laid = world.act([new("1"), new("22"), new("broken")]).laid;
        assert_as_they_look(&container, &laid);
        let maker = AsIs(FileKind::Json);
        let export = Export::of(Arc::clone(&container), &maker).frame(of_json());
        let (done, text) = export.over(&laid).text();
        assert_eq!((done.outputs, done.skipped), (2, 1));
        assert_eq!(text, "[\n1,\n22\n]\n");
        let test = ByCondition::of("$line > 0 or . == 22");
        let choice = Choice::Matching {
            test: &*test,
            known: None,
        };
        let export = Export::of(Arc::clone(&container), &maker).frame(of_json());
        assert_eq!(export.over(&laid).choice(choice).text().1, "[\n22\n]\n");
    }
}

#[test]
fn an_edited_broken_record() {
    let container = lines("1\n{\"a\":\n3\n");
    let mut world = world(&container);
    let of = |laid: &Arc<dyn Laid>, format| {
        assert_as_they_look(&container, laid);
        let shown = shown(&*container, &**laid);
        let (done, bytes) = of_rows(&*container, &**laid, &shown, format);
        (done.skipped, String::from_utf8(bytes).expect("UTF-8"))
    };
    let text = |skipped, text: &str| (skipped, text.to_owned());
    let laid = world.laid();
    assert_eq!(of(&laid, FileKind::Json), text(1, "[\n1,\n3\n]\n"));
    let laid = world.act([Act::Set(1, b"{\"a\":2}".to_vec())]).laid;
    let mended = "[\n1,\n{\"a\":2},\n3\n]\n";
    assert_eq!(of(&laid, FileKind::Json), text(0, mended));
    assert_eq!(of(&laid, FileKind::Jsonl), text(0, "1\n{\"a\":2}\n3\n"));
    // Another text for a good one, and one more for the other.
    let laid = world
        .act([Act::Set(1, b"[2".to_vec()), Act::Set(2, b"[3]".to_vec())])
        .laid;
    assert_eq!(of(&laid, FileKind::Json), text(1, "[\n1,\n[3]\n]\n"));
    assert_eq!(of(&laid, FileKind::Jsonl), text(0, "1\n[2\n[3]\n"));
}

/// Changes above the size that is read at once, and one that is not read at all by a maker.
#[test]
fn a_large_changed_record_is_written_in_pieces() {
    let text = |bytes: u64| {
        let mut text = vec![b'x'; bytes as usize];
        (text[0], text[bytes as usize - 1]) = (b'"', b'"');
        text
    };
    let container = lines("1\n2\n3\n4\n");
    let mut world = world(&container);
    let mut broken = text(3 * MIB);
    broken.pop();
    let mut two_lines = text(2 * MIB);
    two_lines.splice(0..0, b"[1,\n".iter().copied());
    two_lines.push(b']');
    let acts = [
        Act::Set(1, text(3 * MIB)),
        Act::Set(2, broken),
        Act::Insert(Some(2), two_lines),
    ];
    let laid = world.act(acts).laid;
    assert_as_they_look(&container, &laid);

    let laid = world.act([Act::Set(3, text(65 * MIB))]).laid;
    let shown = shown(&*container, &*laid);
    let (done, bytes) = of_rows(&*container, &*laid, &shown, FileKind::Json);
    assert_eq!((done.records, done.skipped), (4, 1));
    assert!(bytes.ends_with(&[&text(65 * MIB)[..], b"\n]\n"].concat()));
    let maker = AsIs(FileKind::Json);
    let export = Export::of(Arc::clone(&container), &maker).frame(of_json());
    let (done, _) = export.over(&laid).bytes();
    assert_eq!((done.outputs, done.skipped), (3, 1));
    assert_eq!((done.failed, done.first_failed), (1, Some(4)));
    // Its beginning is shown.
    let mut rows = Rows::of(&rows_of(&shown[4..]), 9);
    let most = First { bytes: 9, ..PLENTY };
    let cancel = Cancel::new();
    let found = first_of_rows(
        &*container,
        &*laid,
        &mut rows,
        &maker,
        &of_json(),
        most,
        &cancel,
    );
    let found = found.expect("it reads");
    assert_eq!((&found.text[..], found.failed), ("[\n\"xxx…", 0));
}

/// A new record is not given to a maker above 64 MiB, as one of the file.
#[test]
fn a_new_record_above_the_limit_fails() {
    let container = lines("1\n");
    let bytes = 64 * MIB as usize;
    let new = [bytes, bytes + 1].map(|bytes| Act::Insert(Some(0), vec![b'7'; bytes]));
    let laid = world(&container).act(new).laid;
    let maker = make(|record, out, _| {
        let is_read = record.text.is_some();
        assert_eq!(is_read, record.bytes <= 64 * MIB);
        writeln!(io_text(out), "{}", record.bytes).expect("it writes");
        Ok(if is_read {
            Made::Outputs(1)
        } else {
            Made::Failed
        })
    });
    let (done, text) = Export::of(container, &maker).over(&laid).text();
    assert_eq!((done.outputs, done.failed, done.first_failed), (2, 1, None));
    assert_eq!(text, format!("1\n{bytes}\n"));
}

/// The signal is asked before each new record.
#[test]
fn an_export_ends_between_new_records() {
    let container = lines("1\n");
    let new = (0..50).map(|_| Act::Insert(Some(0), b"2".to_vec()));
    let laid = world(&container).act(new).laid;
    let cancel = Cancel::new();
    let count = AtomicU64::new(0);
    let maker = make(|_, out, _| {
        if count.fetch_add(1, Ordering::SeqCst) == 9 {
            cancel.cancel();
        }
        out.push(b'x');
        Ok(Made::Outputs(1))
    });
    let export = Export::of(container, &maker)
        .over(&laid)
        .cancel(&cancel)
        .threads(1);
    let error = export.fails(&mut |_| ());
    assert!(matches!(error, Error::Cancelled), "{error:?}");
    assert_eq!(count.into_inner(), 10);
}

/// Changes of which one record has more than can be looked at.
struct TooMany {
    laid: Arc<dyn Laid>,
    record: u64,
}

impl Laid for TooMany {
    fn is_empty(&self) -> bool {
        false
    }

    fn marks(
        &self,
        chunk: &bigjson_core::container::Chunk,
        cancel: &Cancel,
    ) -> Result<Option<Arc<bigjson_core::overlay::Marks>>, Error> {
        self.laid.marks(chunk, cancel)
    }

    fn now(&self, record: &Record, look: Look, cancel: &Cancel) -> Result<Option<Now>, Error> {
        if record.start == self.record && look == Look::Whole {
            return Err(Error::TooLarge { bytes: 9, limit: 8 });
        }
        self.laid.now(record, look, cancel)
    }

    fn inserted(&self, cancel: &Cancel) -> Result<&[bigjson_core::overlay::Inserted], Error> {
        self.laid.inserted(cancel)
    }

    fn deleted(&self) -> u64 {
        self.laid.deleted()
    }
}

#[test]
fn a_record_with_too_many_changes() {
    let container = lines("1\n2\n3\n");
    let mut world = world(&container);
    let laid = world.act([Act::Set(1, b"22".to_vec())]).laid;
    let rows = rows_of(&shown(&*container, &*laid));
    let laid: Arc<dyn Laid> = Arc::new(TooMany { laid, record: 2 });
    let maker = AsIs(FileKind::Jsonl);
    let cancel = Cancel::new();
    let failed = Counted {
        failed: 1,
        first_failed: Some(2),
        ..counted(2)
    };
    let export = || Export::of(Arc::clone(&container), &maker).over(&laid);
    assert_eq!(export().text(), (failed, "1\n3\n".to_owned()));
    // A test that does not read it can still choose it, and only then it fails.
    for (condition, done) in [("$line == 2", 1), ("$bytes == 2", 1), ("$line == 3", 0)] {
        let test = ByCondition::of(condition);
        let choice = Choice::Matching {
            test: &*test,
            known: None,
        };
        assert_eq!(export().choice(choice).text().0.failed, done, "{condition}");
    }
    let mut some = Rows::of(&rows, 9);
    let found = first_of_rows(
        &*container,
        &*laid,
        &mut some,
        &maker,
        &of_lines(),
        PLENTY,
        &cancel,
    );
    let found = found.expect("it reads");
    assert_eq!((&found.text[..], found.failed), ("1\n3\n", 1));
    // Nothing is said for it, so nothing is written.
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("out");
    let mut some = Rows::of(&rows, 9);
    let done = export_rows(
        &*container,
        &*laid,
        &mut some,
        FileKind::Jsonl,
        to_file(&path, false),
        &mut |_| (),
        &cancel,
    );
    assert!(matches!(done, Err(Error::TooLarge { .. })), "{done:?}");
    assert_eq!(names(&folder), [""; 0]);
}

/// The same export as a plain loop makes it of the records as they look now.
fn plain_of(
    shown: &[Shown],
    test: Option<&dyn RecordTest>,
    maker: &dyn Maker,
) -> (Counted, Vec<u8>) {
    let (mut done, mut all_made) = (counted(0), Vec::new());
    for shown in shown.iter().filter(|shown| !shown.is_deleted()) {
        let candidate = Candidate {
            text: Some(&shown.text),
            bytes: shown.text.len() as u64,
            number: shown.number,
            key: shown.key.as_deref(),
        };
        let matches = |test: &dyn RecordTest| {
            let verdict = test.test(&candidate, &Cancel::new());
            verdict.expect("it ends").truth.is_true()
        };
        if !test.is_none_or(matches) {
            continue;
        }
        let mut made = Vec::new();
        let ends = maker.make(&candidate, &mut made, &Cancel::new());
        match ends.expect("it ends") {
            Made::Outputs(count) => {
                done.outputs += count;
                all_made.extend(made);
            }
            Made::Broken => done.skipped += 1,
            Made::Failed => {
                done.failed += 1;
                done.first_failed = done.first_failed.or(shown.number);
            }
        }
    }
    if done.outputs == 0 {
        return (done, b"[]\n".to_vec());
    }
    let bytes = [b"[\n", &all_made[2..], b"\n]\n"].concat();
    (done, bytes)
}

/// Opens a pass over changes.
fn open_over(
    passes: &Arc<Passes>,
    container: &Arc<dyn Container>,
    test: &Arc<dyn RecordTest>,
    laid: &Arc<dyn Laid>,
) -> Filtered {
    let question = Question {
        name: "the test",
        test: Arc::clone(test),
        laid: Arc::clone(laid),
        rev: 1,
        focus: 0,
    };
    passes.open_over(container, question, Arc::new(|| ()))
}

/// What is done with a record that is picked by chance.
fn acts() -> impl Strategy<Value = Vec<(u8, prop::sample::Index, String)>> {
    let text = prop_oneof![5 => record(), 1 => Just("[bx".to_owned())];
    prop::collection::vec((0..8_u8, any::<prop::sample::Index>(), text), 0..40)
}

fn done_to(world: &mut World, acts: Vec<(u8, prop::sample::Index, String)>) -> Arc<dyn Laid> {
    let records = world.starts.len();
    let is_list = world.container.kind() == ContainerKind::List;
    let mut all = Vec::new();
    for (what, at, text) in acts {
        let of_file = (records > 0).then(|| at.index(records));
        all.push(match (what, of_file) {
            (0..=2, Some(at)) => Act::Set(at, text.into_bytes()),
            (3, Some(at)) if !is_list => Act::Rename(at, format!("b{}", text.len())),
            (4 | 5, Some(at)) => Act::Delete(at),
            (6, _) if is_list => Act::Insert(None, text.into_bytes()),
            (_, at) if is_list => Act::Insert(at, text.into_bytes()),
            _ => continue,
        });
    }
    world.act(all).laid
}

proptest! {
    #[test]
    fn every_choice_sees_the_changes(
        file in files(),
        acts in acts(),
        condition in prop::sample::select(&CONDITIONS[..]),
        records_in_a_chunk in prop_oneof![1..9_usize, 60..61_usize, 200..201_usize],
        threads in 1..=4_usize,
        needs_number in any::<bool>(),
        seed in any::<u64>(),
        pass in prop::sample::select(vec![
            Pass::None, Pass::New, Pass::Runs, Pass::Half, Pass::Done,
        ]),
    ) {
        let container = file.open();
        let mut world = world(&container);
        let laid = done_to(&mut world, acts);
        let shown = shown(&*container, &*laid);
        let maker = Make {
            make: |record: &Candidate<'_>, out: &mut Vec<u8>, _: &Cancel| {
                let number = record.number.filter(|_| needs_number);
                Ok(some_outputs(&Candidate { number, ..*record }, out))
            },
            needs_number,
        };
        let expected = plain_of(&shown, None, &maker);
        let cut: Arc<dyn Container> = Arc::new(Cut::new(Arc::clone(&container), records_in_a_chunk));
        let export = || {
            Export::of(Arc::clone(&cut), &maker).over(&laid).frame(of_json()).threads(threads)
        };
        prop_assert_eq!(export().bytes(), expected);

        let by_record = ByCondition::of(condition);
        let expected = plain_of(&shown, Some(&*by_record), &maker);
        let whole: Arc<dyn RecordTest> = Arc::new(Whole { test: Arc::clone(&by_record), seed });
        for test in [by_record, whole] {
            let passes = Passes::new();
            let count = if matches!(pass, Pass::None | Pass::New) { 0 } else { 2 };
            let filtered = open_over(&passes, &cut, &test, &laid);
            let mut working = Some(workers(&passes, count));
            match pass {
                Pass::None | Pass::New | Pass::Runs => {}
                Pass::Half => {
                    // Only what a search in the middle needs.
                    filtered.stop_counting();
                    let from = cut.extent().span.end / 2;
                    let mut search = filtered.search(from, Direction::Forward, true);
                    wait_until("a match", || {
                        let found = search.next(1, &Cancel::new()).expect("it reads");
                        found.end != End::Pending
                    });
                    working = None;
                }
                Pass::Done => drop(wait_until_done(&filtered)),
            }
            let known = (!matches!(pass, Pass::None)).then_some(&filtered);
            let found = export().choice(Choice::Matching { test: &*test, known }).bytes();
            prop_assert_eq!(&found, &expected, "{} {:?}", condition, pass);
            drop(working);
        }
    }

    #[test]
    fn the_preview_is_the_start_of_the_export(
        file in files(),
        acts in acts(),
        needs_number in any::<bool>(),
        outputs in 1..60_u64,
        records in 1..60_u64,
        bytes in 1..400_u64,
        at_once in 1..9_usize,
    ) {
        let container = file.open();
        let mut world = world(&container);
        let laid = done_to(&mut world, acts);
        let shown = shown(&*container, &*laid);
        let make = |record: &Candidate<'_>, out: &mut Vec<u8>, _: &Cancel| {
            let number = record.number.filter(|_| needs_number);
            Ok(some_outputs(&Candidate { number, ..*record }, out))
        };
        let maker = Make { make, needs_number };
        let (done, whole) = plain_of(&shown, None, &maker);
        let whole = String::from_utf8(whole).expect("UTF-8");
        let preview = |most| {
            let mut rows = Rows::of(&rows_of(&shown), at_once);
            let cancel = Cancel::new();
            let found =
                first_of_rows(&*container, &*laid, &mut rows, &maker, &of_json(), most, &cancel);
            found.expect("it reads")
        };
        let all = preview(PLENTY);
        let end = if done.outputs == 0 { "" } else { "\n]\n" };
        prop_assert_eq!(all.text + end, &whole[..]);
        let numbers = (all.outputs, all.skipped, all.failed, all.is_all);
        prop_assert_eq!(numbers, (done.outputs, done.skipped, done.failed, true));
        let there = shown.iter().filter(|shown| !shown.is_deleted()).count();
        prop_assert_eq!(all.looked, there as u64);
        let some = preview(First { records, outputs, bytes });
        let begins = some.text.strip_suffix('…').unwrap_or(&some.text);
        prop_assert!(whole.starts_with(begins) || some.outputs == 0);
        prop_assert!(some.text.len() as u64 <= bytes.max(5) && some.looked <= records);
    }
}

/// The chunks are those of the program.
#[test]
fn outputs_are_the_same_on_every_number_of_threads() {
    const RECORDS: usize = 50_000;
    let line = |number: usize, of: &str| {
        let filler = "f".repeat(300 + number * 7 % 60);
        format!(
            "{{\"a\":{},\"of\":\"{of}\",\"n\":{number},\"f\":\"{filler}\"}}",
            number % 9
        )
    };
    let mut text = (0..RECORDS)
        .map(|at| line(at, "file") + "\n")
        .collect::<String>();
    text.pop();
    let container: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(text.into_bytes()), 0, None));
    container.index(&Cancel::new()).expect("it reads");
    assert!(container.chunks().known > 3);
    let mut world = world(&container);
    // A tenth, and many of them in the second chunk.
    let touched = (0..RECORDS).step_by(20).chain(14_000..16_500);
    let laid = world
        .act(touched.map(|at| match at % 7 {
            0 | 1 => Act::Delete(at),
            2 | 3 => Act::Insert(Some(at), line(at, "new").into_bytes()),
            _ => Act::Set(at, line(at + 1, "set").into_bytes()),
        }))
        .laid;
    let shown = shown(&*container, &*laid);
    let maker = Make {
        make: |record: &Candidate<'_>, out: &mut Vec<u8>, _: &Cancel| {
            let number = record.number.unwrap_or(0);
            write!(io_text(out), ",\n{number} ").expect("it writes");
            out.extend(record.text.expect("it is small"));
            Ok(Made::Outputs(1))
        },
        needs_number: true,
    };
    let test = ByCondition::of("a > 6");
    let passes = Passes::new();
    let _workers = workers(&passes, 3);
    let filtered = open_over(&passes, &container, &test, &laid);
    wait_until_done(&filtered);
    let of = |known| Choice::Matching {
        test: &*test,
        known,
    };
    let choices = [
        (Choice::Every, false),
        (of(None), true),
        (of(Some(&filtered)), true),
    ];
    for (choice, is_tested) in choices {
        let expected = plain_of(&shown, is_tested.then_some(&*test), &maker);
        assert!(expected.0.outputs > 10_000);
        for threads in [1, 2, 8] {
            let export = Export::of(Arc::clone(&container), &maker)
                .over(&laid)
                .frame(of_json());
            let found = export.choice(choice).threads(threads).bytes();
            assert!(found == expected, "{threads} threads: {:?}", found.0);
        }
    }
}

/// A test that says of every text that it cannot match, and is wrong for one that a change
/// has brought.
struct PassesOver;

impl RecordTest for PassesOver {
    fn test(&self, _: &Candidate<'_>, _: &Cancel) -> Result<Verdict, Error> {
        Ok(Verdict {
            truth: bigjson_core::truth::Truth::True,
            valid: None,
        })
    }

    fn cannot_match(&self, _: &[u8]) -> bool {
        true
    }

    fn needs_number(&self) -> bool {
        false
    }
}

#[test]
fn what_a_test_passes_over_is_tested_when_it_changed() {
    let container = lines("1\n2\n3\n");
    let mut world = world(&container);
    let new = Act::Insert(Some(2), b"4".to_vec());
    let laid = world.act([Act::Set(1, b"22".to_vec()), new]).laid;
    let choice = Choice::Matching {
        test: &PassesOver,
        known: None,
    };
    let maker = AsIs(FileKind::Jsonl);
    let export = Export::of(container, &maker).over(&laid).choice(choice);
    assert_eq!(export.text().1, "22\n4\n");
}

#[test]
fn a_renamed_member_has_its_new_name() {
    let maker = make(|record, out, _| {
        let (key, text) = (record.key, record.text.expect("it is small"));
        let text = std::str::from_utf8(text).expect("UTF-8");
        writeln!(io_text(out), "{key:?} {text}").expect("it writes");
        Ok(Made::Outputs(1))
    });
    // Short ones are shown by a walk, and long ones are read behind it.
    let long = format!("\"{}\"", "x".repeat(3 * MIB as usize));
    for (value, in_a_chunk) in [("22", 9), ("22", 1), (&long, 9)] {
        let text = format!("{{\"a\":1,\"b\\u0062\":{value},\"c\":{value},\"d\":4}}");
        let container = document(text);
        let mut world = world(&container);
        let acts = [Act::Rename(1, "new".to_owned()), Act::Set(2, b"3".to_vec())];
        let laid = world.act(acts).laid;
        let cut: Arc<dyn Container> = Arc::new(Cut::new(Arc::clone(&container), in_a_chunk));
        let expected =
            format!("Some(\"a\") 1\nSome(\"new\") {value}\nSome(\"c\") 3\nSome(\"d\") 4\n");
        let found = Export::of(Arc::clone(&cut), &maker).over(&laid).text();
        assert!(
            found == (counted(4), expected.clone()),
            "{} bytes",
            value.len()
        );
        let mut rows = Rows::of(&rows_of(&shown(&*container, &*laid)), 9);
        let (cancel, most) = (
            Cancel::new(),
            First {
                bytes: 9 * MIB,
                ..PLENTY
            },
        );
        let found = first_of_rows(
            &*container,
            &*laid,
            &mut rows,
            &maker,
            &of_lines(),
            most,
            &cancel,
        );
        assert!(found.expect("it reads").text == expected);
        // The name that a filter sees.
        let test = ByCondition::of("$key in [\"new\", \"c\", \"bb\"]");
        let choice = Choice::Matching {
            test: &*test,
            known: None,
        };
        let found = Export::of(cut, &maker).over(&laid).choice(choice).text();
        assert_eq!(found.0, counted(2));
        assert!(found.1.starts_with("Some(\"new\")"));
    }
}

/// Changed records above 2 MiB are made without the walk that comes to them.
#[test]
fn long_changed_records_stand_in_their_order() {
    let long =
        |letter: char, bytes: u64| format!("\"{}\"", letter.to_string().repeat(bytes as usize));
    let texts = |largest: u64| {
        [
            "1".to_owned(),
            long('x', 3 * MIB),
            "2".to_owned(),
            long('y', 5 * MIB),
            long('x', 3 * MIB),
            "3".to_owned(),
            long('z', 3 * MIB),
            long('x', largest),
            "4".to_owned(),
        ]
    };
    // Above 64 MiB only once: that takes its time.
    let (large, texts) = (texts(65 * MIB), texts(3 * MIB));
    let names = |(at, text): (usize, &String)| format!("\"n{at}\":{text}");
    let members: Vec<_> = texts.iter().enumerate().map(names).collect();
    let acts = |is_list: bool| {
        let mut acts = vec![
            Act::Set(1, long('q', 6 * MIB).into_bytes()),
            Act::Delete(4),
            Act::Set(5, long('q', 4 * MIB).into_bytes()),
            Act::Set(6, b"7".to_vec()),
            // It is small enough now.
            Act::Set(7, long('q', 18 * MIB).into_bytes()),
        ];
        if is_list {
            let new = |after, text: &str| Act::Insert(Some(after), text.as_bytes().to_vec());
            acts.extend([
                new(1, "11"),
                new(1, "12"),
                new(3, "13"),
                new(4, "14"),
                new(8, "15"),
            ]);
        } else {
            acts.push(Act::Rename(3, "new".to_owned()));
            acts.push(Act::Rename(6, "other".to_owned()));
        }
        acts
    };
    let maker = Make {
        make: |record: &Candidate<'_>, out: &mut Vec<u8>, _: &Cancel| {
            let Some(text) = record.text else {
                return Ok(Made::Failed);
            };
            let (number, key) = (record.number, record.key);
            let begin = String::from_utf8_lossy(&text[..text.len().min(9)]);
            write!(io_text(out), ",\n{number:?} {key:?} {} {begin}", text.len())
                .expect("it writes");
            Ok(Made::Outputs(1))
        },
        needs_number: true,
    };
    for container in [
        lines(large.join("\n")),
        document(format!("[{}]", texts.join(",\n"))),
        document(format!("{{{}}}", members.join(","))),
    ] {
        let mut world = world(&container);
        let laid = world
            .act(acts(container.kind() == ContainerKind::List))
            .laid;
        let shown = shown(&*container, &*laid);
        let by_record = ByCondition::of("$bytes < 3000000 or . contains \"q\"");
        let whole = |seed| Whole {
            test: Arc::clone(&by_record),
            seed,
        };
        let passes = Passes::new();
        let _workers = workers(&passes, 2);
        let filtered = open_over(&passes, &container, &by_record, &laid);
        wait_until_done(&filtered);
        let of = |test, known| Choice::Matching { test, known };
        let every = plain_of(&shown, None, &maker);
        let some = plain_of(&shown, Some(&*by_record), &maker);
        assert_ne!(every, some);
        let (one, other) = (whole(1), whole(2));
        for threads in [1, 3] {
            for (choice, expected) in [
                (Choice::Every, &every),
                (of(&*by_record, None), &some),
                (of(&*by_record, Some(&filtered)), &some),
                (of(&one, None), &some),
                (of(&other, None), &some),
            ] {
                let export = Export::of(Arc::clone(&container), &maker).over(&laid);
                let found = export
                    .frame(of_json())
                    .choice(choice)
                    .threads(threads)
                    .bytes();
                assert_eq!(found.0, expected.0);
                let text = String::from_utf8_lossy(&found.1).into_owned();
                assert_eq!(text, String::from_utf8_lossy(&expected.1));
            }
        }
    }
}

/// The rest of a chunk behind a long changed record is asked for by the record before it.
#[test]
fn the_rest_of_a_chunk_is_found_by_its_records() {
    let long = format!("\"{}\"", "x".repeat(3 * MIB as usize));
    let container = lines(format!("1\n{long}\n3\n4\n5\n"));
    let mut world = world(&container);
    let laid = world.act([Act::Set(1, b"2".to_vec()), Act::Delete(3)]).laid;
    let maker = Make {
        make: |record: &Candidate<'_>, out: &mut Vec<u8>, _: &Cancel| {
            writeln!(io_text(out), "{:?} {}", record.number, record.bytes).expect("it writes");
            Ok(Made::Outputs(1))
        },
        needs_number: true,
    };
    let cut = Arc::new(Cut::new(container, 9));
    let export = Export::new(Arc::clone(&cut), &maker).over(&laid);
    // The numbers are those of the chunk.
    cut.is_vague.store(true, Ordering::SeqCst);
    assert_eq!(
        export.text().1,
        "Some(1) 1\nSome(2) 1\nSome(3) 1\nSome(5) 1\n"
    );
    // The user has never named that record.
    cut.is_other.store(true, Ordering::SeqCst);
    let error = export.fails(&mut |_| ());
    assert!(matches!(error, Error::Changed), "{error:?}");
}

/// As in a walk: a member with a name above 16 MiB is not read, until it has another one.
#[test]
fn a_changed_member_with_a_long_name() {
    let name = "n".repeat(17 * MIB as usize);
    let container = document(format!("{{\"a\":1,\"{name}\":2,\"b\":3}}"));
    let mut world = world(&container);
    let maker = make(|record, out, _| {
        let Some(text) = record.text else {
            assert_eq!(record.key, None);
            return Ok(Made::Failed);
        };
        write!(io_text(out), "{:?}", record.key).expect("it writes");
        out.extend(text);
        Ok(Made::Outputs(1))
    });
    for (act, expected) in [
        (Act::Set(1, b"5".to_vec()), None),
        (Act::Rename(1, "c".to_owned()), Some("Some(\"c\")5")),
    ] {
        let laid = world.act([act]).laid;
        let (done, text) = Export::of(Arc::clone(&container), &maker)
            .over(&laid)
            .text();
        let text_of =
            |expected: Option<&str>| format!("Some(\"a\")1{}Some(\"b\")3", expected.unwrap_or(""));
        assert_eq!(text, text_of(expected));
        assert_eq!(done.failed, u64::from(expected.is_none()));
        let mut rows = Rows::of(&rows_of(&shown(&*container, &*laid)), 9);
        let cancel = Cancel::new();
        let found = first_of_rows(
            &*container,
            &*laid,
            &mut rows,
            &maker,
            &of_lines(),
            PLENTY,
            &cancel,
        );
        let found = found.expect("it reads");
        assert_eq!((found.text, found.failed), (text, done.failed));
    }
}

/// Bytes that keep the size of the largest read.
struct Largest(Vec<u8>, Arc<AtomicU64>);

impl ReadAt for Largest {
    fn size(&self) -> u64 {
        self.0.size()
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        self.1.fetch_max(buffer.len() as u64, Ordering::SeqCst);
        self.0.read_at(offset, buffer)
    }
}

/// A changed row is read in pieces, as one without changes.
#[test]
fn a_large_changed_row_is_not_read_at_once() {
    let long = format!("\"{}\"\n", "x".repeat(3 * MIB as usize)).into_bytes();
    let container = lines(long.clone());
    let largest = Arc::new(AtomicU64::new(0));
    let bytes = Largest(long.clone(), Arc::clone(&largest));
    let cut: Arc<dyn Container> = Arc::new(Cut::new(container, 1).reads(bytes));
    // Its text is that in the file.
    let laid = world(&cut).act([Act::Rename(0, "other".to_owned())]).laid;
    let rows = rows_of(&shown(&*cut, &*laid));
    assert!(rows[0].mark.is_some());
    largest.store(0, Ordering::SeqCst);
    let (_, bytes) = {
        let (mut out, cancel) = (Vec::new(), Cancel::new());
        let to = To::Stream(&mut out);
        let format = FileKind::Json;
        let mut rows = Rows::of(&rows, 1);
        let done = export_rows(&*cut, &*laid, &mut rows, format, to, &mut |_| (), &cancel);
        (done.expect("it is written"), out)
    };
    assert_eq!(bytes.len(), long.len() - 1 + 5);
    assert_eq!(largest.load(Ordering::SeqCst), MIB);
}

/// An export of rows hears of its end before each record with changes.
#[test]
fn an_export_of_rows_can_be_stopped() {
    let container = lines("1\n".repeat(50));
    let mut world = world(&container);
    let laid = world
        .act((0..50).map(|at| Act::Set(at, b"2".to_vec())))
        .laid;
    let rows = rows_of(&shown(&*container, &*laid));
    world.take_asked();
    let cancel = Cancel::new();
    struct Stops(Arc<dyn Laid>, Cancel);
    impl Laid for Stops {
        fn is_empty(&self) -> bool {
            false
        }
        fn marks(
            &self,
            chunk: &bigjson_core::container::Chunk,
            cancel: &Cancel,
        ) -> Result<Option<Arc<bigjson_core::overlay::Marks>>, Error> {
            self.0.marks(chunk, cancel)
        }
        fn now(&self, record: &Record, look: Look, cancel: &Cancel) -> Result<Option<Now>, Error> {
            if record.start == 20 {
                self.1.cancel();
            }
            self.0.now(record, look, cancel)
        }
        fn inserted(&self, _: &Cancel) -> Result<&[bigjson_core::overlay::Inserted], Error> {
            Ok(&[])
        }
        fn deleted(&self) -> u64 {
            0
        }
    }
    let laid = Stops(laid, cancel.clone());
    let mut told = Vec::new();
    let done = export_rows(
        &*container,
        &laid,
        &mut Rows::of(&rows, 50),
        FileKind::Jsonl,
        To::Stream(&mut io::sink()),
        &mut |part| told.push(part),
        &cancel,
    );
    assert!(matches!(done, Err(Error::Cancelled)));
    assert_eq!(world.take_asked().len(), 11);
    // Those with changes move the progress, too.
    assert_eq!(told.len(), 11);
}

/// What waits for a slow reader is bounded with changes as it is without them.
#[test]
fn memory_stays_bounded_with_changes() {
    const RECORDS: usize = 400;
    let container = lines("1\n".repeat(RECORDS));
    let mut world = world(&container);
    // Changed ones, new ones, and those that are picked.
    let laid = world
        .act((0..RECORDS).map(|at| match at % 3 {
            0 => Act::Set(at, b"2".to_vec()),
            _ => Act::Insert(Some(at), b"3".to_vec()),
        }))
        .laid;
    let mut all = World::new(&container);
    let of_all = all
        .act((0..RECORDS).map(|at| Act::Set(at, b"2".to_vec())))
        .laid;
    let long = format!("\"{}\"", "x".repeat(3 * MIB as usize));
    let behind = lines(format!("{long}\n{}", "1\n".repeat(RECORDS)));
    let mut others = World::new(&behind);
    let of_rest = others
        .act(
            (0..RECORDS)
                .step_by(2)
                .map(|at| Act::Set(at, b"2".to_vec())),
        )
        .laid;
    let test = ByCondition::of("$bytes < 9");
    let whole = Whole { test, seed: 1 };
    let picked = Choice::Matching {
        test: &whole,
        known: None,
    };
    for (container, laid, choice, in_a_chunk) in [
        (&container, &laid, Choice::Every, 200),
        (&container, &of_all, Choice::Every, 400),
        (&container, &laid, picked, 50),
        (&behind, &of_rest, Choice::Every, 500),
    ] {
        let kept = Kept::default();
        let maker = make(|_, out, _| {
            let bytes = MIB as usize / 2;
            out.resize(out.len() + bytes, b'o');
            kept.make(bytes);
            Ok(Made::Outputs(1))
        });
        let cut = Cut::new(Arc::clone(container), in_a_chunk);
        let export = Export::new(Arc::new(cut), &maker)
            .over(laid)
            .choice(choice)
            .threads(3);
        // The reader stops at the first bytes, until all threads wait.
        let mut has_waited = false;
        let mut drain = Drain {
            kept: &kept,
            before: &mut || {
                if !std::mem::replace(&mut has_waited, true) {
                    kept.wait_until_quiet(KEPT_BYTES - MIB);
                }
            },
            size: 0,
        };
        let done = export.to(To::Stream(&mut drain), &mut |_| (), &mut || Ok(()));
        assert!(done.expect("it is written").outputs >= 300);
        // The room of three threads, and what each has in its hands.
        let most = kept.most();
        assert!(most <= 3 * (KEPT_BYTES + MIB), "{} MiB", most / MIB);
    }
}

/// Lines of 64 MiB that are in no memory: `{"a":1,"f":"xxx…"}`.
#[cfg(target_os = "linux")]
struct LongLines(u64);

#[cfg(target_os = "linux")]
impl ReadAt for LongLines {
    fn size(&self) -> u64 {
        self.0 * 64 * MIB
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let left = self.size().saturating_sub(offset);
        let count = buffer.len().min(left as usize);
        buffer[..count].fill(b'x');
        let end = offset + count as u64;
        for line in offset / (64 * MIB)..=end / (64 * MIB) {
            let start = line * 64 * MIB;
            let head = (start..).zip(b"{\"a\":1,\"f\":\"");
            let tail = (start + 64 * MIB - 3..).zip(b"\"}\n");
            for (at, byte) in head.chain(tail) {
                if (offset..end).contains(&at) {
                    buffer[(at - offset) as usize] = *byte;
                }
            }
        }
        Ok(count)
    }
}

/// The peak of an export with three threads, in MB, in a process of its own.
#[cfg(target_os = "linux")]
fn peak_of(what: &str) -> u64 {
    use bigjson_core::overlay::changes::NewChange;
    use bigjson_core::path::PathStep;

    let mut file = overlay_support::lines_of(Arc::new(LongLines(5)));
    let root = file.root();
    let set = |path: &str, text: &str| NewChange::Set {
        path: vec![PathStep::Key(path.to_owned())],
        text: text.to_owned(),
    };
    match what {
        "untouched" => {}
        "single" => {
            for at in 0..5 {
                file.change(&root, at * 64 * MIB, set("a", "2"));
            }
        }
        "bulk" => {
            let all = [0, 1, 2, 3, 4];
            file.bulk(&root, &all, overlay_support::set_all("a", "3"));
            file.bulk(&root, &all, overlay_support::set_all("a", "4"));
        }
        other => panic!("{other}"),
    }
    let maker = make(|record, out, _| {
        let text = record.text.expect("it is read");
        let tail = text.len() - 8;
        out.extend([&text[..8], &text[tail..], b"\n"].concat());
        Ok(Made::Outputs(1))
    });
    let laid = file.changes.overlay().over(&root);
    let export = Export::of(Arc::clone(&file.file), &maker).over(&laid);
    // What came before does not count.
    fs::write("/proc/self/clear_refs", "5").expect("Linux takes it");
    let (done, text) = export.text();
    let line = match what {
        "untouched" => "{\"a\":1,\"xxxxxx\"}\n",
        "single" => "{\"a\":2,\"xxxxxx\"}\n",
        _ => "{\"a\":4,\"xxxxxx\"}\n",
    };
    assert_eq!((done, text), (counted(5), line.repeat(5)));
    let status = fs::read_to_string("/proc/self/status").expect("Linux tells it");
    let peak = status.lines().find_map(|line| line.strip_prefix("VmHWM:"));
    let peak = peak.and_then(|rest| rest.split_whitespace().next());
    let kib: u64 = peak.expect("the peak").parse().expect("a number");
    kib * 1_024 / 1_000_000
}

/// Only Linux tells a process its memory without `unsafe` code.
#[cfg(target_os = "linux")]
#[test]
fn memory_stays_within_its_limit() {
    const WHAT: &str = "BIGJSON_TEST_EXPORT";
    if let Ok(what) = std::env::var(WHAT) {
        println!("peak {}", peak_of(&what));
        return;
    }
    let peak = |what: &str| -> u64 {
        let output = std::process::Command::new(std::env::current_exe().expect("this program"))
            .args(["memory_stays_within_its_limit", "--exact", "--nocapture"])
            .env(WHAT, what)
            .output()
            .expect("it runs");
        let text = String::from_utf8_lossy(&output.stdout);
        let peak = text
            .split("peak ")
            .nth(1)
            .and_then(|rest| rest.lines().next());
        let peak = peak.unwrap_or_else(|| panic!("{what}: {output:?}"));
        peak.parse().expect("a number")
    };
    let (untouched, single, bulk) = (peak("untouched"), peak("single"), peak("bulk"));
    println!("untouched {untouched} MB, single {single} MB, bulk {bulk} MB");
    // One record of 64 MiB, and for each thread a part of a line.
    assert!(untouched < 160, "{untouched} MB");
    assert!(
        single < untouched + 30,
        "{single} MB, and {untouched} untouched"
    );
    // Bulk changes work out their texts in memory of their own: that in the file, that behind
    // the first one, and in a test build that behind the last. But one record at a time.
    assert!(
        bulk < untouched + 250,
        "{bulk} MB, and {untouched} untouched"
    );
}
