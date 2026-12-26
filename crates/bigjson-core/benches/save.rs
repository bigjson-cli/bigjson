//! How long a save takes beside a plain copy of the same file with the same flush. The goal
//! is at most twice as long (plan of phase 5).
//!
//! The file was just read, so the system has it in its memory. The time of each step of a
//! save is printed once. It is no benchmark of criterion: one round takes seconds, and the
//! disk decides most of it, so the rounds are shown as they are.
//!
//! `BIGJSON_BENCH_FOLDER` names another folder for the 2 GB that this needs.

use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use bigjson_core::cancel::Cancel;
use bigjson_core::error::Error;
use bigjson_core::kind::FileKind;
use bigjson_core::overlay::{Edit, Edits, Splice};
use bigjson_core::save::{NewContent, SaveHow, SaveStep, SaveWatch, save};
use bigjson_core::source::SourceFile;
use bigjson_core::span::Span;

const FILE_BYTES: u64 = 1_000_000_000;
/// With the newline.
const LINE_BYTES: u64 = 300;
const ROUNDS: usize = 3;

/// The same change in some lines, one after the other.
struct Every {
    next: u64,
    step: u64,
    size: u64,
}

impl Edits for Every {
    fn next(&mut self, _cancel: &Cancel) -> Result<Option<Edit>, Error> {
        if self.next >= self.size {
            return Ok(None);
        }
        // The first digit of `{"id":1234567,…`.
        let at = self.next + 6;
        self.next += self.step;
        Ok(Some(Edit {
            splice: Splice {
                span: Span::new(at, at + 1),
                text: b"98"[..].into(),
            },
            seen: None,
            records: Vec::new(),
        }))
    }
}

/// Notes when each step begins.
struct Clock(Mutex<Vec<(SaveStep, Instant)>>);

impl SaveWatch for Clock {
    fn before(&self, step: SaveStep) -> io::Result<()> {
        let mut steps = self.0.lock().expect("no panic");
        steps.push((step, Instant::now()));
        Ok(())
    }
}

impl Clock {
    /// How long each step took. All that write are one.
    fn print(self, end: Instant) {
        let steps = self.0.into_inner().expect("no panic");
        let ends = steps.iter().skip(1).map(|(_, start)| *start).chain([end]);
        let mut writing = Duration::ZERO;
        let mut writes = 0;
        for ((step, start), end) in steps.iter().zip(ends) {
            let time = end - *start;
            if let SaveStep::Write(_) = step {
                writing += time;
                writes += 1;
                continue;
            }
            if writes > 0 {
                println!("    Write, {writes} times: {writing:.1?}");
                (writes, writing) = (0, Duration::ZERO);
            }
            println!("    {step:?}: {time:.1?}");
        }
    }
}

fn make(path: &Path) {
    let frame = r#"{"id":1234567,"text":""}"#.len() as u64 + 1;
    let text = "x".repeat(Span::new(0, LINE_BYTES - frame).range().len());
    let mut file = BufWriter::new(File::create(path).expect("it is made"));
    for number in 0..FILE_BYTES / LINE_BYTES {
        let id = 1_000_000 + number;
        writeln!(file, r#"{{"id":{id},"text":"{text}"}}"#).expect("it is written");
    }
    let file = file.into_inner().expect("it is written");
    file.sync_all().expect("it is on the disk");
}

/// What a program does that knows nothing of the content.
fn copy(from: &Path, to: &Path) -> Duration {
    let start = Instant::now();
    let mut old = File::open(from).expect("it opens");
    let mut new = File::create(to).expect("it is made");
    let mut buffer = vec![0; 1024 * 1024];
    loop {
        let count = old.read(&mut buffer).expect("it reads");
        if count == 0 {
            break;
        }
        new.write_all(&buffer[..count]).expect("it is written");
    }
    new.sync_all().expect("it is on the disk");
    let time = start.elapsed();
    drop(new);
    fs::remove_file(to).expect("it is there");
    time
}

fn save_with(path: &Path, step: u64, may_grow: bool, prints: bool) -> Duration {
    let source = SourceFile::open(path).expect("it opens");
    let size = source.identity().size;
    let clock = Clock(Mutex::new(Vec::new()));
    let new = NewContent {
        source: &source,
        kind: FileKind::Jsonl,
        edits: Box::new(Every {
            next: size / 2 / LINE_BYTES * LINE_BYTES % step,
            step,
            size,
        }),
        size,
        may_grow,
        wanted: &[],
    };
    let how = SaveHow {
        progress: &mut |_, _| (),
        last_moment: &mut || Ok(()),
        watch: &clock,
        cancel: &Cancel::new(),
    };
    let start = Instant::now();
    let written = save(path, new, how).expect("it is saved");
    let end = Instant::now();
    assert!(written.lines.is_some() && !written.is_late);
    if prints {
        clock.print(end);
    }
    end - start
}

fn main() {
    // `cargo test --benches` only wants to know that it is there.
    if !std::env::args().any(|word| word == "--bench") {
        return;
    }
    let folder = match std::env::var_os("BIGJSON_BENCH_FOLDER") {
        Some(folder) => tempfile::tempdir_in(folder),
        None => tempfile::tempdir(),
    };
    let folder = folder.expect("a folder");
    let root = fs::canonicalize(folder.path()).expect("it is there");
    let path = root.join("a.jsonl");
    make(&path);
    for round in 1..=ROUNDS {
        let prints = round == ROUNDS;
        let plain = copy(&path, &root.join("copy"));
        println!("round {round}: a plain copy {plain:.2?}");
        // One line, and each line. The second one is made of a new file: lines of another
        // length would not fit the changes.
        for (name, step, may_grow) in [
            ("one change", FILE_BYTES, false),
            ("one change in a file that may grow", FILE_BYTES, true),
            ("a change in every record", LINE_BYTES, false),
        ] {
            let time = save_with(&path, step, may_grow, prints);
            let times = time.as_secs_f64() / plain.as_secs_f64();
            println!("round {round}: {name} {time:.2?}, {times:.2} times the copy");
            make(&path);
        }
    }
}
