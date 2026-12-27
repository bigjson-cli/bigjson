//! How long it takes to look through pending changes, and to make them ready for the writer.
//!
//! It is no benchmark of criterion: one round of the largest ones takes seconds, so each is
//! shown as it was. All files are in memory, so no disk is measured.
//!
//! `cargo bench -p bigjson-core --bench overlay -- edits` runs only the parts whose names hold
//! the word.

use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Instant;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{
    Chunk, Container, Direction, LongRecords, Place as At, Query, Record, Walk,
};
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::FileKind;
use bigjson_core::overlay::changes::{Action, Applied, Changes, NewChange, Overlay, Place, Step};
use bigjson_core::overlay::{Frozen, Look};
use bigjson_core::path::{ContainerPath, FieldPath, FieldStep, PathStep};
use bigjson_core::record::RecordId;

const MILLION: usize = 1_000_000;

struct Opened {
    root: Place,
    changes: Changes,
    line: u64,
}

impl Opened {
    fn lines(line: &str, count: usize) -> Self {
        let bytes = Arc::new(line.repeat(count).into_bytes());
        let file: Arc<dyn Container> = Arc::new(Lines::new(bytes, 0, None));
        file.index(&Cancel::new()).expect("an index");
        Self {
            changes: Changes::new(Arc::clone(&file), FileKind::Jsonl),
            root: Place {
                path: ContainerPath::File,
                container: file,
            },
            line: line.len() as u64,
        }
    }

    fn step(&mut self, step: Step) -> Applied {
        let prepared = self.changes.prepare(step, &Cancel::new());
        self.changes.apply(prepared.expect("it can be made"))
    }

    fn chunks(&self) -> Vec<Chunk> {
        let container = &self.root.container;
        let all = 0..container.chunks().known;
        all.map(|index| container.chunk(index).expect("a chunk"))
            .collect()
    }

    /// All records, or every so many of them.
    fn set(&self, step: usize) -> Frozen {
        let chunks = self.chunks().into_iter().map(|chunk| {
            let count = chunk.span.end.div_ceil(self.line) - chunk.span.start.div_ceil(self.line);
            let count = u32::try_from(count).expect("a chunk");
            (chunk, count, (0..count).step_by(step).collect())
        });
        Frozen::from_positions(chunks.collect(), Vec::new())
    }

    fn bulk(&mut self, set: Frozen, action: Action) -> Applied {
        self.step(Step::Bulk {
            at: self.root.clone(),
            set,
            action,
            label: "".into(),
        })
    }

    fn change(&mut self, line: u64, change: NewChange) -> Applied {
        self.step(Step::Add {
            at: self.root.clone(),
            record: Some(RecordId::File(line * self.line)),
            change,
        })
    }

    fn records(&self, count: usize) -> Vec<Record> {
        let query = Query {
            from: At::Offset(self.root.container.extent().span.end / 2),
            direction: Direction::Forward,
            count,
            inclusive: true,
        };
        let found = self.root.container.records(&query, &Cancel::new());
        found.expect("records").records
    }
}

fn set(path: &[&str], text: &str) -> Action {
    let steps = path.iter().map(|name| FieldStep::Key((*name).to_owned()));
    Action::Set {
        path: FieldPath(steps.collect()),
        text: text.to_owned(),
    }
}

/// The best of some rounds, in seconds.
fn best(rounds: usize, mut work: impl FnMut()) -> f64 {
    let times = (0..rounds).map(|_| {
        let started = Instant::now();
        work();
        started.elapsed().as_secs_f64()
    });
    times.fold(f64::MAX, f64::min)
}

fn event() -> String {
    let around =
        "{\"id\":12345678,\"user\":{\"plan\":\"free\",\"name\":\"somebody\"},\"text\":\"\"}\n";
    let text = "x".repeat(300 - around.len());
    around.replace("\"text\":\"\"", &format!("\"text\":\"{text}\""))
}

/// `marks` for a chunk and `now` for its records, with whatever is pending.
fn look(name: &str, open: &Opened, overlay: &Arc<Overlay>) {
    let laid = overlay.over(&open.root);
    let cancel = Cancel::new();
    let chunks = open.chunks();
    let chunk = chunks[chunks.len() / 2];
    let marks = best(20, || {
        laid.marks(&chunk, &cancel).expect("marks");
    });
    let records = open.records(10_000);
    let now = best(20, || {
        for record in &records {
            laid.now(record, Look::Whole, &cancel).expect("a record");
        }
    });
    println!(
        "{name}: marks of a chunk {:.3} ms, now {:.0} ns for a record",
        1e3 * marks,
        1e9 * now / records.len() as f64
    );
}

/// What everybody pays, also without a change near by.
fn untouched() {
    let mut open = Opened::lines(&event(), 200_000);
    look("nothing pending", &open, &open.changes.overlay());
    for line in 0..1_000 {
        let text = "1".to_owned();
        open.change(line, NewChange::Replace { text });
    }
    look("1,000 changes elsewhere", &open, &open.changes.overlay());
    let chunks = open.chunks();
    let few = chunks[..1].iter().map(|chunk| (*chunk, 13_000, vec![0]));
    let few = Frozen::from_positions(few.collect(), Vec::new());
    open.bulk(few, set(&["id"], "0"));
    look(
        "and a bulk change elsewhere",
        &open,
        &open.changes.overlay(),
    );
    let chunk = chunks[chunks.len() / 2];
    let walk = best(20, || {
        let how = Walk {
            cancel: &Cancel::new(),
            alone: &std::sync::Mutex::new(()),
            long: &LongRecords::default(),
        };
        let container = &open.root.container;
        container
            .walk(&chunk, how, &mut |_| Ok(()))
            .expect("a walk");
    });
    println!("reading a chunk alone: {:.3} ms", 1e3 * walk);
}

fn a_million() {
    let mut open = Opened::lines(&event(), MILLION);
    let frozen = open.set(1);
    let mut said = Vec::new();
    let mut time = |what: &str, work: &mut dyn FnMut()| {
        let started = Instant::now();
        work();
        said.push(format!(
            "{what} {:.2} ms",
            1e3 * started.elapsed().as_secs_f64()
        ));
    };
    let mut last = None;
    time("add", &mut || {
        last = Some(open.bulk(frozen.clone(), set(&["user", "plan"], "\"pro\"")))
    });
    let last = last.expect("it was added");
    time("undo", &mut || _ = open.step(Step::Undo));
    time("redo", &mut || _ = open.step(Step::Redo));
    time("size_after", &mut || {
        _ = open.changes.overlay().size_after(300_000_000)
    });
    println!(
        "a set of 1,000,000 of {} bytes: {}",
        last.bytes,
        said.join(", ")
    );
    look("in the set", &open, &open.changes.overlay());
    let mut said = String::new();
    let started = Instant::now();
    open.step(Step::Revert(last.seq.expect("a number")));
    said += &format!("revert {:.2} ms", 1e3 * started.elapsed().as_secs_f64());
    open.bulk(frozen, Action::Delete);
    println!("{said}");
    look("all deleted", &open, &open.changes.overlay());
}

fn edits() {
    let count = 1_000_000_000 / 300;
    let mut open = Opened::lines(&event(), count);
    let frozen = open.set(1);
    let path = ["user", "plan"];
    for (name, action) in [
        ("set", set(&path, "\"pro\"")),
        ("set a new member", set(&["more"], "\"pro\"")),
        ("delete", Action::Delete),
    ] {
        open.bulk(frozen.clone(), action);
        let overlay = open.changes.overlay();
        for threads in [1, 2, 3, 4] {
            let time = best(2, || {
                let mut edits = overlay.edits(NonZeroUsize::new(threads).expect("some"));
                while edits.next(&Cancel::new()).expect("a file").is_some() {}
            });
            println!("edits over 1 GB, {name} in {count} lines, {threads} threads: {time:.2} s");
        }
        open.step(Step::Undo);
    }
}

fn two_bulk_changes() {
    let mut open = Opened::lines(&event(), 1_000_000_000 / 300);
    let frozen = open.set(1);
    open.bulk(frozen.clone(), set(&["user", "plan"], "\"pro\""));
    open.bulk(frozen, set(&["id"], "0"));
    let overlay = open.changes.overlay();
    let time = best(1, || {
        let mut edits = overlay.edits(NonZeroUsize::new(4).expect("some"));
        while edits.next(&Cancel::new()).expect("a file").is_some() {}
    });
    println!("edits over 1 GB, two bulk changes, 4 threads: {time:.2} s");
}

/// Costs that grow faster than the number of changes, and those that must not.
fn many() {
    for count in [2_000_u64, 4_000, 8_000] {
        let items = vec!["1"; count as usize].join(",");
        let mut open = Opened::lines(&format!("[{items}]\n"), 1);
        let change = |at| NewChange::Set {
            path: vec![PathStep::Position(at)],
            text: "2".to_owned(),
        };
        for at in 0..count - 1 {
            open.change(0, change(at));
        }
        let add = best(1, || _ = open.change(0, change(count - 1)));
        let revert = best(1, || _ = open.step(Step::Revert(1)));
        println!(
            "{count} changes in one record from outside: the last one {:.2} ms, a revert {revert:.2} s",
            1e3 * add
        );
    }
    for count in [1_000_u64, 2_000, 3_300] {
        let items = vec!["1"; count as usize].join(",");
        let mut open = Opened::lines("{\"a\":0}\n", 1);
        let a = PathStep::Key("a".to_owned());
        let text = format!("[{items}]");
        open.change(
            0,
            NewChange::Set {
                path: vec![a.clone()],
                text,
            },
        );
        let mut bytes = 0;
        for at in 0..count {
            let path = vec![a.clone(), PathStep::Position(at)];
            let text = "2".to_owned();
            bytes = open.change(0, NewChange::Set { path, text }).bytes;
        }
        println!(
            "{count} changes in one text that a change brought: {} MiB",
            bytes >> 20
        );
    }
    for count in [25_000_u64, 50_000, 99_000] {
        let mut open = Opened::lines("{\"a\":{\"b\":1}}\n", count as usize);
        let bulk = open.bulk(open.set(1), set(&["a", "c"], "2"));
        let started = Instant::now();
        for line in 0..count {
            let path = ["a", "b"]
                .map(|name| PathStep::Key(name.to_owned()))
                .to_vec();
            let text = "3".to_owned();
            open.change(line, NewChange::Set { path, text });
        }
        let add = started.elapsed().as_secs_f64() / count as f64;
        let revert = best(1, || {
            _ = open.step(Step::Revert(bulk.seq.expect("a number")))
        });
        println!(
            "{count} changes on top of a bulk change: {:.0} us each, its revert {revert:.2} s",
            1e6 * add
        );
    }
    for count in [20_000, 40_000, 80_000] {
        let items = vec!["{\"a\":1,\"b\":2,\"c\":3}"; count].join(",");
        let mut open = Opened::lines(&format!("[{items}]\n"), 1);
        let path = |name: &str| FieldPath(vec![FieldStep::Each, FieldStep::Key(name.to_owned())]);
        let text = "7".to_owned();
        for action in [
            Action::Set {
                path: path("a"),
                text: text.clone(),
            },
            Action::Remove { path: path("b") },
            Action::Set {
                path: path("d"),
                text: text.clone(),
            },
            Action::Remove { path: path("c") },
        ] {
            open.bulk(open.set(1), action);
        }
        let overlay = open.changes.overlay();
        let record = open.root.container.records(
            &Query {
                from: At::Offset(0),
                direction: Direction::Forward,
                count: 1,
                inclusive: true,
            },
            &Cancel::new(),
        );
        let record = record.expect("a record").records[0];
        let now = best(1, || {
            let laid = overlay.over(&open.root);
            laid.now(&record, Look::Whole, &Cancel::new())
                .expect("a record");
        });
        let change = NewChange::Set {
            path: vec![PathStep::Position(5), PathStep::Key("d".to_owned())],
            text,
        };
        let add = best(1, || _ = open.change(0, change.clone()));
        println!(
            "one record with {count} items and 4 bulk changes in each: now {now:.2} s, a change on top {add:.2} s"
        );
    }
    let mut open = Opened::lines(&event(), 1);
    for n in 0..1_000 {
        open.bulk(open.set(1), set(&["id"], &n.to_string()));
    }
    look("1,000 bulk changes", &open, &open.changes.overlay());
}

fn main() {
    let wanted: Vec<String> = std::env::args()
        .skip(1)
        .filter(|word| !word.starts_with('-'))
        .collect();
    let parts: [(&str, fn()); 5] = [
        ("untouched", untouched),
        ("million", a_million),
        ("edits", edits),
        ("two", two_bulk_changes),
        ("many", many),
    ];
    for (name, part) in parts {
        if wanted.is_empty() || wanted.iter().any(|word| name.contains(word.as_str())) {
            part();
        }
    }
}
