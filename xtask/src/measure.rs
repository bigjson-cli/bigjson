//! `cargo xtask measure`: measures the targets of the design spec, section 18, through the
//! protocol, as a page would.
//!
//! A row is taken only in the state that its name tells: the program is asked, and the
//! system, whether it was so. One whose state cannot be reached is left out, with a reason.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use bigjson_core::limits::{FIELD_INDEX_MIN_BYTES, KIB, MIB, PASS_SPARE_CORES};
use serde_json::{Value, json};

use crate::drive::Failed;
use crate::generate::{self, Amount, Dataset, size};
use crate::large::write_long;
use crate::table::{Row, table};

pub mod edits;
pub mod page;

use page::{
    Counting, LONG_WAIT, Looks, Page, Places, cool, failed, filter, mb, part, size_of, warm,
};

/// Where the files lie, under the current folder as those of `gen`.
const FOLDER: &str = "target/gen/measure";

/// Starts of the program for a row about one.
const STARTS: usize = 10;

/// Windows for a row about them.
const WINDOWS: usize = 200;

/// Filters one behind the other over long lines.
const FILTERS_IN_A_ROW: usize = 10;

/// What the windows of a row show, about. Their file is in memory when next to nothing of
/// that comes from the disk: measured by the whole file, nobody would notice.
const WINDOWS_BYTES: u64 = WINDOWS as u64 * 64 * KIB;

/// What the start of a session reads, about: its state, its index and the ends of the file.
const SESSION_BYTES: u64 = MIB;

/// How often a state that ends too early is begun again for one row.
const ROUNDS_MAX: usize = 200;

/// The largest document that is made: the one of the first measurement had this size.
const DOCUMENT_BYTES_MAX: u64 = 3_000_000_000;

/// The lines of the two files of long records.
const LONG: [u64; 5] = [4300 * KIB, 5 * MIB, 6 * MIB, 7 * MIB, 8 * MIB];
const LARGE: [u64; 4] = [15 * MIB, 30 * MIB, 45 * MIB, 60 * MIB];

/// Records for an export whose outputs are as large as the records.
const HALF_LONG: [u64; 1] = [2560 * KIB];

const ALL: &str = "$.map(r => ({...r, x: 1}))";

/// The goal for memory, in MB.
const MEMORY_GOAL: (&str, f64) = ("under 300 MB", 300.0);

/// Options of `cargo xtask measure`.
#[derive(clap::Args)]
pub struct Args {
    /// The program to measure [default: the shipped one, below target/]
    #[arg(long, value_name = "PATH")]
    program: Option<PathBuf>,
    /// The size of the test file, such as 500MB or 10GB
    #[arg(long, value_parser = size::parse, default_value = "10GB")]
    size: u64,
    /// Take only the rows whose group has this in its name, such as filter
    #[arg(long, value_name = "WORD")]
    only: Option<String>,
    /// The runs of each row, but for starts and windows
    #[arg(long, value_name = "N", default_value_t = 3,
          value_parser = clap::value_parser!(u16).range(1..=100))]
    runs: u16,
    /// Write the table into this file
    #[arg(long, value_name = "FILE.md")]
    write: Option<PathBuf>,
    /// For the tests of this command: every look at an answer finds a fault
    #[arg(long, hide = true)]
    spoil: bool,
}

/// Runs the command and returns its exit code: 1 when a row could not be taken for a fault.
/// A target that is missed is written down, and changes nothing about the code.
pub fn run(args: Args) -> ExitCode {
    match measure(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(Failed(why)) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

/// Why there are no rows of a group.
#[derive(Debug)]
enum NoRows {
    /// They cannot be taken here: of this size, or on this system.
    LeftOut(String),
    /// Something went wrong.
    Failed(String),
}

impl From<Failed> for NoRows {
    fn from(Failed(why): Failed) -> Self {
        Self::Failed(why)
    }
}

type Rows = Result<Vec<Row>, NoRows>;
type Group = fn(&Bench) -> Rows;

/// The groups of rows, in the order of the table.
const GROUPS: [(&str, Group); 31] = [
    ("open cold", |b| b.first_window(true)),
    ("open in memory", |b| b.first_window(false)),
    ("jump cold", |b| b.jumps(true)),
    ("jump in memory", |b| b.jumps(false)),
    ("jump while indexing", Bench::jumps_while_indexing),
    ("jump while counting", |b| {
        b.windows_while_counting("A jump while a count runs", JUMP, None)
    }),
    ("scroll alone", Bench::scroll),
    ("scroll while counting", |b| {
        let what = "The next 200 records while a count runs";
        b.windows_while_counting(what, SCROLL, Some(0.3))
    }),
    ("index cold", |b| b.index(true)),
    ("index in memory", |b| b.index(false)),
    ("index document", Bench::index_document),
    ("filter: two of them", |b| b.filter_pass(&TWO_FIELDS)),
    ("filter: all of them", |b| b.filter_pass(&ALL_FIELDS)),
    ("filter: a pattern", |b| b.filter_pass(&PATTERN)),
    ("fields: level", |b| b.field_index(&LEVEL)),
    ("index in a new program: level", |b| {
        b.memory_of_an_index(&LEVEL)
    }),
    ("fields: latency_ms", |b| b.field_index(&LATENCY)),
    ("index in a new program: latency_ms", |b| {
        b.memory_of_an_index(&LATENCY)
    }),
    ("fields: ts", |b| b.field_index(&TS)),
    ("index in a new program: ts", |b| b.memory_of_an_index(&TS)),
    ("session cold", |b| b.session(true)),
    ("session in memory", |b| b.session(false)),
    ("long lines of 4 to 8 MiB", |b| {
        b.long_lines("4 to 8 MiB", &LONG)
    }),
    ("long lines of 15 to 60 MiB", |b| {
        b.long_lines("15 to 60 MiB", &LARGE)
    }),
    ("replaced filters over 4 to 8 MiB", |b| {
        b.replaced_filters("4 to 8 MiB", &LONG)
    }),
    ("replaced filters over 15 to 60 MiB", |b| {
        b.replaced_filters("15 to 60 MiB", &LARGE)
    }),
    ("export of large outputs", |b| b.export()),
    ("builds", |b| b.pattern_in_both_builds()),
    ("save one value", Bench::save_one_value),
    ("bulk change", Bench::bulk_change),
    ("save all of it", Bench::save_bulk_change),
];

const JUMP: (&str, f64) = ("under 200 ms", 200.0);
const SCROLL: (&str, f64) = ("within 30 ms", 30.0);

/// The text of a filter. Each run has another one, so that none is answered from memory.
type Text = fn(usize) -> String;

/// A filter for a pass.
struct Pass {
    name: &'static str,
    /// As the spec has it: for two fields alone.
    goal: Option<f64>,
    text: Text,
}

const TWO_FIELDS: Pass = Pass {
    name: "two fields",
    goal: Some(300.0),
    text: |run| format!(r#"level == "info" and latency_ms > {}"#, 500 + run),
};

/// `!=` has to look at the value of each record. A record without the text of an `==` is
/// skipped before it is read.
const ALL_FIELDS: Pass = Pass {
    name: "all 16 fields",
    goal: None,
    text: |run| {
        let fields = [
            "ts",
            "level",
            "service",
            "method",
            "path",
            "status",
            "latency_ms",
            "bytes",
            "user.id",
            "user.email",
            "user.plan",
            "trace_id",
            "tags",
            "items",
            "error.message",
            "msg",
        ];
        fields
            .map(|field| format!(r#"{field} != "x{run}""#))
            .join(" and ")
    },
};

const PATTERN: Pass = Pass {
    name: "a pattern and lower()",
    goal: None,
    text: |run| format!(r#"msg matches /t[a-z]+ out/ or lower(service) == "pay{run}""#),
};

/// A field to index.
struct Field {
    name: &'static str,
    /// A filter that reads the field in every record of the file.
    read: Text,
    /// Those that the index answers, with their names for a row and their goals in ms.
    answered: &'static [(&'static str, Text, f64)],
}

/// The goals for a filter that an index answers, for each GB: it looks into its summaries, or
/// at values that are all different.
const BY_VALUE: f64 = 100.0;
const BY_TEXT: f64 = 300.0;

const LEVEL: Field = Field {
    name: "level",
    read: |run| format!(r#"level != "x{run}""#),
    answered: &[(
        "a value of it",
        |run| format!(r#"level in ["error", "x{run}"]"#),
        BY_VALUE,
    )],
};

const LATENCY: Field = Field {
    name: "latency_ms",
    read: |run| format!("latency_ms > {}", 500 + run),
    answered: &[(
        "a range of numbers",
        |run| format!("latency_ms > {}", 900 + run),
        BY_VALUE,
    )],
};

/// Its values are all different. For a range the summaries of most chunks are enough;
/// `contains` has to look at each value.
const TS: Field = Field {
    name: "ts",
    read: |run| format!(r#"ts != "x{run}""#),
    answered: &[
        (
            "a range of dates",
            |run| format!("ts < 2026-12-02T00:00:{:02}Z", run % 60),
            BY_VALUE,
        ),
        (
            "a text in it",
            |run| format!(r#"ts contains ":{}:""#, 30 + run % 30),
            BY_TEXT,
        ),
    ],
};

fn measure(args: &Args) -> Result<bool, Failed> {
    let program = page::program(args.program.as_deref())?;
    let chosen: Vec<_> = GROUPS
        .iter()
        .filter(|(name, _)| is_chosen(name, args.only.as_deref()))
        .collect();
    if chosen.is_empty() {
        let names: Vec<_> = GROUPS.iter().map(|(name, _)| *name).collect();
        return Err(Failed(format!(
            "no group of rows has this in its name. They are: {}",
            names.join(", ")
        )));
    }
    let bench = Bench::new(program, args)?;
    let (mut rows, mut without) = (Vec::new(), Vec::new());
    let mut is_whole = true;
    for (name, group) in chosen {
        println!("{name}: begins");
        let taken = group(&bench);
        // Rows with a fault are none, whatever else they say.
        let taken = match (taken, bench.looks.take()) {
            (Ok(_), Some(fault)) => Err(NoRows::Failed(fault)),
            (Err(NoRows::Failed(why)), Some(fault)) => {
                Err(NoRows::Failed(format!("{fault}; {why}")))
            }
            (taken, _) => taken,
        };
        bench.clear()?;
        bench.make_room();
        match taken {
            Ok(taken) => {
                for row in &taken {
                    println!("{name}: {}: {:.3?} {}", row.what, row.runs, row.unit);
                }
                rows.extend(taken);
            }
            Err(why) => {
                let (word, why) = match why {
                    NoRows::LeftOut(why) => ("left out", why),
                    NoRows::Failed(why) => {
                        is_whole = false;
                        ("failed", why)
                    }
                };
                println!("{name}: {word}: {why}");
                without.push(format!("- `{name}` {word}: {why}"));
            }
        }
    }
    let mut text = table("Where the targets stand", &bench.program, &rows);
    text.push_str(&bench.notes(args));
    if !without.is_empty() {
        let _ = writeln!(text, "\nWithout a row:\n\n{}", without.join("\n"));
    }
    print!("\n{text}");
    if let Some(path) = &args.write {
        write_text(path, &text)?;
    }
    Ok(is_whole)
}

fn is_chosen(name: &str, only: Option<&str>) -> bool {
    only.is_none_or(|only| name.contains(only))
}

/// Writes a document, and makes its folder.
pub fn write_text(path: &Path, text: &str) -> Result<(), Failed> {
    let written = path
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(path, text));
    written.map_err(failed("the table cannot be written"))
}

/// The threads that a pass has.
fn pass_threads() -> usize {
    let cores = thread::available_parallelism().map_or(1, usize::from);
    cores.saturating_sub(PASS_SPARE_CORES).max(1)
}

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1e3
}

/// Whether what was going on had not ended yet when an answer came.
fn went_on(answer: Duration, end: Option<Duration>) -> bool {
    end.is_none_or(|end| answer < end)
}

/// A row with a goal that every run has to reach.
fn row(
    what: impl Into<String>,
    unit: &'static str,
    runs: Vec<f64>,
    goal: &str,
    reached: impl Fn(f64) -> bool,
) -> Row {
    let met = !runs.is_empty() && runs.iter().all(|&run| reached(run));
    Row {
        what: what.into(),
        goal: goal.to_owned(),
        runs,
        unit,
        met: Some(met),
    }
}

/// A row without a goal.
fn plain(what: impl Into<String>, unit: &'static str, runs: Vec<f64>) -> Row {
    Row {
        what: what.into(),
        goal: String::new(),
        runs,
        unit,
        met: None,
    }
}

/// The row of a peak, when the system told it.
fn peaks(what: impl Into<String>, runs: Vec<f64>) -> Option<Row> {
    let (goal, most) = MEMORY_GOAL;
    (!runs.is_empty()).then(|| row(what, "MB", runs, goal, |run| run < most))
}

struct Bench {
    program: PathBuf,
    folder: PathBuf,
    /// The folder of the program for its own files. New for each group.
    data: PathBuf,
    size: u64,
    runs: usize,
    looks: Looks,
}

impl Bench {
    fn new(program: PathBuf, args: &Args) -> Result<Self, Failed> {
        let folder = PathBuf::from(FOLDER);
        fs::create_dir_all(&folder).map_err(failed("the folder cannot be made"))?;
        // The program and the page name files by their whole path.
        let folder = fs::canonicalize(&folder).map_err(failed("the folder cannot be read"))?;
        let bench = Self {
            program,
            data: folder.join("data"),
            folder,
            size: args.size,
            runs: args.runs.into(),
            looks: Looks::new(args.spoil),
        };
        bench.clear()?;
        edits::delete_copies(&bench.folder)?;
        Ok(bench)
    }

    /// Takes away what the program has written.
    fn clear(&self) -> Result<(), Failed> {
        if self.data.exists() {
            fs::remove_dir_all(&self.data).map_err(failed("the old data cannot be deleted"))?;
        }
        Ok(())
    }

    /// Takes every file out of memory, so that the one of the next group has room there.
    /// Each group sees for itself where its file is, so it does not matter when this fails.
    fn make_room(&self) {
        for path in files_below(&self.folder).unwrap_or_default() {
            let _ = cool(&path);
        }
    }

    // ------------------------------------------------------------------- files

    /// The file of this name, made when it is not there with the right size.
    fn file(
        &self,
        name: &str,
        bytes: u64,
        longest: u64,
        make: impl FnOnce(&Path) -> Result<(), Failed>,
    ) -> Result<PathBuf, Failed> {
        let path = self.folder.join(name);
        if path.is_file() && is_of_size(size_of(&path)?, bytes, longest) {
            return Ok(path);
        }
        println!("{name} is made");
        // One that is half written never has the name.
        let unfinished = path.with_extension("part");
        make(&unfinished)?;
        fs::rename(&unfinished, &path).map_err(failed("the file cannot be renamed"))?;
        Ok(path)
    }

    fn generated(&self, dataset: Dataset, name: &str, bytes: u64) -> Result<PathBuf, Failed> {
        self.file(name, bytes, 64 * KIB, |path| {
            generate::write(dataset, &Amount::of_size(bytes), 0, path)
                .map(drop)
                .map_err(failed("the file cannot be written"))
        })
    }

    fn events(&self) -> Result<PathBuf, Failed> {
        let name = format!("events-{}.jsonl", self.size);
        self.generated(Dataset::Events, &name, self.size)
    }

    fn orders(&self) -> Result<PathBuf, Failed> {
        let bytes = part(self.size, 0.3).min(DOCUMENT_BYTES_MAX);
        self.generated(Dataset::Orders, &format!("orders-{bytes}.json"), bytes)
    }

    /// A tenth of the size, of records as long as `lengths` in turns.
    fn long(&self, lengths: &[u64]) -> Result<PathBuf, Failed> {
        let bytes = self.size / 10;
        let name = format!("long-{}-{bytes}.jsonl", lengths[0]);
        let longest = lengths.iter().max().copied().unwrap_or_default() + 64 * KIB;
        self.file(&name, bytes, longest, |path| {
            write_long(path, lengths, bytes).map(drop)
        })
    }

    /// Out of memory, or in it.
    fn prepare(path: &Path, cold: bool) -> Result<(), NoRows> {
        if cold {
            return cool(path).map_err(|Failed(why)| NoRows::LeftOut(why));
        }
        Ok(warm(path)?)
    }

    /// Sees that what was read since `before` was in memory, or was not.
    fn see_reads(&self, page: &Page, before: Option<u64>, bytes: u64, cold: bool) {
        let seen = page.check_reads(before, bytes, cold);
        let fault = match &seen {
            Ok(()) => "the file was where it should be",
            Err(Failed(why)) => why,
        };
        self.looks.is_so(seen.is_ok(), fault);
    }

    // --------------------------------------------------------------- the program

    fn start(&self) -> Result<Page, Failed> {
        Page::start_plain(&self.program, &self.data)
    }

    /// A new program with the file in memory, its index done, and its field list.
    fn ready(&self, path: &Path) -> Result<(Page, Value), Failed> {
        self.ready_with(&self.program, &[OsStr::new("--no-cache")], path)
    }

    fn ready_with(
        &self,
        program: &Path,
        args: &[&OsStr],
        path: &Path,
    ) -> Result<(Page, Value), Failed> {
        warm(path)?;
        let mut page = Page::start(program, args, &self.data)?;
        let file = page.open_indexed(path)?;
        // Its thread would go on beside the first run.
        page.profile(&file)?;
        Ok((page, file))
    }

    // -------------------------------------------------------------------- windows

    fn first_window(&self, cold: bool) -> Rows {
        let path = self.events()?;
        let mut runs = Vec::new();
        for _ in 0..STARTS {
            Self::prepare(&path, cold)?;
            let mut page = self.start()?;
            let before = page.read_from_disk();
            let sent = page.now();
            let file = page.open(&path)?;
            let view = page.view_all(&file, &json!([]))?;
            let (answer, _) = page.window(&view, json!({ "fraction": 0 }))?;
            runs.push(ms(page.driven.came(&answer).saturating_sub(sent)));
            // The index goes on behind it, so all of the file will have been read.
            page.wait_for_index(&file, &json!([]))?;
            self.see_reads(&page, before, size_of(&path)?, cold);
        }
        let what = format!("`file.open` to the first window, {}", state(cold));
        Ok(vec![row(what, "ms", runs, "under 100 ms", |run| {
            run < 100.0
        })])
    }

    fn jumps(&self, cold: bool) -> Rows {
        let path = self.events()?;
        let (mut page, file) = self.ready(&path)?;
        let view = page.view_all(&file, &json!([]))?;
        Self::prepare(&path, cold)?;
        let before = page.read_from_disk();
        let mut runs = Vec::new();
        for place in Places::new(1).take(WINDOWS) {
            let (_, took) = page.window(&view, json!({ "fraction": place }))?;
            runs.push(ms(took));
        }
        let what = format!("A jump, {}, the index done", state(cold));
        // Out of memory, what a place needs is at least 4 KiB from the disk.
        let least = (WINDOWS as u64 * 4 * KIB).min(size_of(&path)? / 2);
        let bytes = if cold { least } else { WINDOWS_BYTES };
        self.see_reads(&page, before, bytes, cold);
        Ok(vec![window_row(what, runs, JUMP)])
    }

    /// The file is cold: that is the index that takes long, and the one after a first open.
    fn jumps_while_indexing(&self) -> Rows {
        let path = self.events()?;
        let mut places = Places::new(2);
        let mut runs = Vec::new();
        for _ in 0..ROUNDS_MAX {
            Self::prepare(&path, true)?;
            let mut page = self.start()?;
            let file = page.open(&path)?;
            let view = page.view_all(&file, &json!([]))?;
            while runs.len() < WINDOWS {
                let place = places.next().unwrap_or_default();
                let (answer, took) = page.window(&view, json!({ "fraction": place }))?;
                let end = page.index_end(&file);
                if !went_on(page.driven.came(&answer), end) {
                    break;
                }
                runs.push(ms(took));
            }
            if runs.len() == WINDOWS {
                let what = "A jump while the index runs, out of memory";
                return Ok(vec![window_row(what, runs, JUMP)]);
            }
        }
        Err(too_short("index"))
    }

    fn scroll(&self) -> Rows {
        let path = self.events()?;
        let (mut page, file) = self.ready(&path)?;
        let view = page.view_all(&file, &json!([]))?;
        let before = page.read_from_disk();
        let mut from = json!({ "fraction": 0.3 });
        let mut runs = Vec::new();
        for _ in 0..WINDOWS {
            let (answer, took) = page.window(&view, from)?;
            runs.push(ms(took));
            from = behind(&answer);
        }
        self.see_reads(&page, before, WINDOWS_BYTES, false);
        let what = "The next 200 records while scrolling, in memory";
        Ok(vec![window_row(what, runs, SCROLL)])
    }

    /// Windows in all records, one behind the other from `start` or at places of their own.
    fn windows_while_counting(&self, what: &str, goal: (&str, f64), start: Option<f64>) -> Rows {
        let path = self.events()?;
        let (mut page, file) = self.ready(&path)?;
        let view = page.view_all(&file, &json!([]))?;
        let mut places = Places::new(3);
        let mut next = start.map(|start| json!({ "fraction": start }));
        let before = page.read_from_disk();
        let mut runs = Vec::new();
        for round in 0..ROUNDS_MAX {
            let text = (PATTERN.text)(round);
            let counting = page.filter(&file, &json!([]), filter(&text))?;
            while runs.len() < WINDOWS {
                let place = || json!({ "fraction": places.next() });
                let from = next.take().unwrap_or_else(place);
                let (answer, took) = page.window(&view, from)?;
                let end = page.count_end(&counting);
                if start.is_some() {
                    next = Some(behind(&answer));
                }
                if !went_on(page.driven.came(&answer), end) {
                    break;
                }
                runs.push(ms(took));
            }
            if runs.len() == WINDOWS {
                self.see_reads(&page, before, WINDOWS_BYTES, false);
                return Ok(vec![window_row(format!("{what}, in memory"), runs, goal)]);
            }
            page.close(&counting.view)?;
        }
        Err(too_short("count"))
    }

    // ---------------------------------------------------------------------- index

    fn index(&self, cold: bool) -> Rows {
        let path = self.events()?;
        let bytes = size_of(&path)?;
        let mut runs = Vec::new();
        for _ in 0..self.runs {
            Self::prepare(&path, cold)?;
            let mut page = self.start()?;
            let before = page.read_from_disk();
            let sent = page.now();
            let file = page.open(&path)?;
            let done = page.wait_for_index(&file, &json!([]))?;
            let is_whole = done["bytes"] == bytes;
            let fault = "the index did not read all of the file";
            self.looks.is_so(is_whole, fault);
            let took = page.driven.came(&done).saturating_sub(sent);
            self.see_reads(&page, before, bytes, cold);
            runs.push(mb(bytes) / 1e3 / took.as_secs_f64());
        }
        let what = format!("Indexing JSONL of {}, {}", gb(bytes), state(cold));
        Ok(vec![index_row(what, runs, 1.0)])
    }

    fn index_document(&self) -> Rows {
        let path = self.orders()?;
        let bytes = size_of(&path)?;
        // A page that opens the list at once lets two threads read the document.
        let ways = [
            (false, ""),
            (true, ", its list opened at once, until that is ready"),
        ];
        let mut rows = Vec::new();
        for (with_list, way) in ways {
            let mut runs = Vec::new();
            for _ in 0..self.runs {
                Self::prepare(&path, false)?;
                let mut page = self.start()?;
                let before = page.read_from_disk();
                let sent = page.now();
                let file = page.open(&path)?;
                let end = if with_list {
                    let list = page.member(&file, "orders")?;
                    page.open_list(&file, &list, LONG_WAIT)?.1
                } else {
                    let done = page.wait_for_index(&file, &json!([]))?;
                    page.driven.came(&done)
                };
                let took = end.saturating_sub(sent);
                // The document itself ends before the last line end of the file.
                let whole = page.wait_for_index(&file, &json!([]))?;
                let is_whole = whole["bytes"] == bytes - 1;
                let fault = "the index did not read all of the document";
                self.looks.is_so(is_whole, fault);
                self.see_reads(&page, before, bytes, false);
                runs.push(mb(bytes) / 1e3 / took.as_secs_f64());
            }
            let what = format!("Indexing a document of {}, in memory{way}", gb(bytes));
            rows.push(document_row(what, runs, with_list));
        }
        Ok(rows)
    }

    // -------------------------------------------------------------------- filters

    fn filter_pass(&self, pass: &Pass) -> Rows {
        let path = self.events()?;
        let bytes = size_of(&path)?;
        let (mut page, file) = self.ready(&path)?;
        let before = page.read_from_disk();
        let (mut speeds, mut memory) = (Vec::new(), Vec::new());
        for run in 0..self.runs {
            page.forget_peak()?;
            let count = page.count(&file, &json!([]), &(pass.text)(run))?;
            // The same filter over a file with other records would be another measurement.
            let fault = format!("{} matches nothing", pass.name);
            self.looks.is_so(count.matched > 0, &fault);
            speeds.push(mb(bytes) / count.took.as_secs_f64() / pass_threads() as f64);
            memory.extend(page.driven.memory().map(|memory| mb(memory.peak)));
        }
        self.see_reads(&page, before, bytes, false);
        let what = format!("A filter on {}, for each thread of the pass", pass.name);
        let mut rows = vec![match pass.goal {
            Some(least) => row(
                what,
                "MB/s",
                speeds,
                &format!("at least {least} MB/s"),
                |run| run >= least,
            ),
            None => plain(what, "MB/s", speeds),
        }];
        let what = format!(
            "Peak memory during that filter on {}, file of {}",
            pass.name,
            gb(bytes)
        );
        rows.extend(peaks(what, memory));
        Ok(rows)
    }

    fn field_index(&self, field: &Field) -> Rows {
        if self.size < FIELD_INDEX_MIN_BYTES {
            return Err(too_small());
        }
        let name = field.name;
        let path = self.events()?;
        let gigabytes = mb(size_of(&path)?) / 1e3;
        let session = ["--session", "measure"].map(OsStr::new);
        let (mut page, file) = self.ready_with(&self.program, &session, &path)?;
        // Only a tab with a view on the container is told how the indexes go.
        page.view_all(&file, &json!([]))?;
        let of = json!({ "file": file["id"], "container": [], "fields": [name] });
        let (mut reading, mut building, mut shares) = (Vec::new(), Vec::new(), Vec::new());
        let mut memory = Vec::new();
        let mut answered = vec![Vec::new(); field.answered.len()];
        for run in 0..self.runs {
            // What the index before this one has written took room in memory.
            warm(&path)?;
            let before = page.read_from_disk();
            let read = page.count(&file, &json!([]), &(field.read)(run))?;
            let fault = "an index had a part in the filter";
            self.looks.is_so(read.from_index <= 0.0, fault);
            page.forget_peak()?;
            let built = page.build_index(&of, name)?;
            memory.extend(page.driven.memory().map(|memory| mb(memory.peak)));
            for ((kind, text, _), times) in field.answered.iter().zip(&mut answered) {
                let answer = page.count(&file, &json!([]), &text(run))?;
                let fault = format!("the index did not answer {kind}");
                self.looks.is_so(answer.from_index >= 0.95, &fault);
                times.push(ms(answer.took) / gigabytes);
            }
            reading.push(read.took.as_secs_f64());
            building.push(built.as_secs_f64());
            shares.push(read.took.as_secs_f64() / built.as_secs_f64());
            self.see_reads(&page, before, size_of(&path)?, false);
            page.ask("index.delete", of.clone())?;
        }
        let mut rows = vec![
            plain(format!("A filter that reads `{name}`"), "s", reading),
            plain(format!("Building the index on `{name}`"), "s", building),
            row(
                format!("Speed of building it, as a share of that of the filter on `{name}`"),
                "",
                shares,
                "at least 0.5",
                |run| run >= 0.5,
            ),
        ];
        rows.extend(
            field
                .answered
                .iter()
                .zip(answered)
                .map(|((kind, _, most), times)| {
                    let what =
                        format!("A filter that the index on `{name}` answers, {kind}, for each GB");
                    let goal = format!("under {most} ms");
                    row(what, "ms", times, &goal, |run| run < *most)
                }),
        );
        rows.extend(peaks(
            format!("Peak memory while the index on `{name}` is built"),
            memory,
        ));
        Ok(rows)
    }

    /// Each run has a new program: a filter before the index would have raised already what
    /// the program holds, and the index would seem to need less.
    fn memory_of_an_index(&self, field: &Field) -> Rows {
        if self.size < FIELD_INDEX_MIN_BYTES {
            return Err(too_small());
        }
        let name = field.name;
        let path = self.events()?;
        let session = ["--session", "measure"].map(OsStr::new);
        let mut runs = Vec::new();
        for _ in 0..self.runs {
            self.clear()?;
            let (mut page, file) = self.ready_with(&self.program, &session, &path)?;
            // Only a tab with a view on the container is told how the indexes go.
            page.view_all(&file, &json!([]))?;
            let of = json!({ "file": file["id"], "container": [], "fields": [name] });
            let now = page.forget_peak()?;
            page.build_index(&of, name)?;
            let (Some(now), Some(then)) = (now, page.driven.memory()) else {
                return Err(no_memory());
            };
            let more = then.peak.saturating_sub(now.peak);
            runs.push(mb(more) / pass_threads() as f64);
        }
        let what = format!("What the peak is higher than before it, for each thread, `{name}`");
        Ok(vec![row(what, "MB", runs, "at most 5 MB", |run| {
            run <= 5.0
        })])
    }

    // ------------------------------------------------------------------ a session

    fn session(&self, cold: bool) -> Rows {
        let path = self.events()?;
        let session = ["--session", "measure"].map(OsStr::new);
        let (mut page, file) = self.ready_with(&self.program, &session, &path)?;
        page.wait_for_saved_index(&file)?;
        page.stop()?;
        let mut runs = Vec::new();
        for _ in 0..STARTS {
            for own in files_below(&self.data)? {
                Self::prepare(&own, cold)?;
            }
            Self::prepare(&path, cold)?;
            let mut page = Page::start(&self.program, &session, &self.data)?;
            let hello = page.hello()?;
            let file = &hello["files"][0];
            let view = page.view_all(file, &json!([]))?;
            let (answer, _) = page.window(&view, json!({ "fraction": 0 }))?;
            runs.push(ms(page.driven.came(&answer)));
            // Without the saved index the number is not known yet.
            let has_index = file["records"].is_u64();
            let fault = "the session has no index of the file";
            self.looks.is_so(has_index, fault);
            // Its state, its index and the ends of the file.
            let bytes = if cold { 128 * KIB } else { SESSION_BYTES };
            self.see_reads(&page, Some(0), bytes, cold);
            page.stop()?;
        }
        let what = format!(
            "Opening a session with a file of {}, from the start of the program to the first \
             window, {}",
            gb(size_of(&path)?),
            state(cold)
        );
        Ok(vec![row(what, "ms", runs, "under 200 ms", |run| {
            run < 200.0
        })])
    }

    // --------------------------------------------------------------- long records

    fn long_lines(&self, name: &str, lengths: &[u64]) -> Rows {
        let path = self.long(lengths)?;
        let bytes = size_of(&path)?;
        let (mut page, file) = self.ready(&path)?;
        let before = page.read_from_disk();
        let (mut speeds, mut memory) = (Vec::new(), Vec::new());
        for run in 0..FILTERS_IN_A_ROW {
            page.forget_peak()?;
            let count = page.count(&file, &json!([]), &(TWO_LONG)(run))?;
            let is_all = count.matched == count.checked;
            let fault = "the filter did not match every long record";
            self.looks.is_so(is_all, fault);
            speeds.push(mb(bytes) / count.took.as_secs_f64() / pass_threads() as f64);
            memory.extend(page.driven.memory().map(|memory| mb(memory.peak)));
        }
        self.see_reads(&page, before, bytes, false);
        let what = format!(
            "A filter over {} of lines of {name}, for each thread, ten in a row",
            gb(bytes)
        );
        let mut rows = vec![plain(what, "MB/s", speeds)];
        rows.extend(peaks(
            format!("Peak memory during each of them, lines of {name}"),
            memory,
        ));
        Ok(rows)
    }

    /// Each filter takes the place of the one before while that is still counted.
    fn replaced_filters(&self, name: &str, lengths: &[u64]) -> Rows {
        let path = self.long(lengths)?;
        let (mut page, file) = self.ready(&path)?;
        let mut memory = Vec::new();
        for series in 0..STARTS {
            page.forget_peak()?;
            let mut last: Option<Counting> = None;
            for run in 0..FILTERS_IN_A_ROW {
                let text = (TWO_LONG)(series * FILTERS_IN_A_ROW + run);
                let counting = page.filter(&file, &json!([]), filter(&text))?;
                // Its threads are at work when the first records have been tested.
                page.first_window_of(&counting)?;
                if let Some(old) = last.replace(counting) {
                    page.close(&old.view)?;
                }
            }
            if let Some(last) = last {
                page.finish(&last)?;
                page.close(&last.view)?;
            }
            memory.extend(page.driven.memory().map(|memory| mb(memory.peak)));
        }
        let what = format!("Peak memory while ten filters replace each other, lines of {name}");
        match peaks(what, memory) {
            Some(row) => Ok(vec![row]),
            None => Err(no_memory()),
        }
    }

    // ----------------------------------------------------------------- both builds

    /// The program, and the normal build when it is there and another one, each with its
    /// name for a row.
    fn builds(&self) -> Vec<(PathBuf, &'static str)> {
        let mut builds = vec![(self.program.clone(), "")];
        let whole = |path: &Path| fs::canonicalize(path).ok();
        if let Some(normal) = page::normal_program()
            && whole(&normal) != whole(&self.program)
        {
            builds.push((normal, ", normal build with the allocator of the system"));
        }
        builds
    }

    fn export(&self) -> Rows {
        let path = self.long(&HALF_LONG)?;
        let bytes = size_of(&path)?;
        let target = self.folder.join("exported.jsonl");
        let builds = self.builds();
        let mut taken = vec![(Vec::new(), Vec::new()); builds.len()];
        for _ in 0..self.runs {
            for ((program, _), (times, memory)) in builds.iter().zip(&mut taken) {
                let plain = [OsStr::new("--no-cache")];
                let (mut page, file) = self.ready_with(program, &plain, &path)?;
                let view = page.view_all(&file, &json!([]))?;
                page.forget_peak()?;
                let before = page.read_from_disk();
                let (answer, took) = page.export(&view, &target, Some(ALL))?;
                memory.extend(page.driven.memory().map(|memory| mb(memory.peak)));
                self.see_reads(&page, before, bytes, false);
                let written = size_of(&target)?;
                fs::remove_file(&target).map_err(failed("the export cannot be deleted"))?;
                self.looks
                    .is_so(written >= bytes, "the export is too short");
                let is_whole = answer["failed"] == 0;
                self.looks.is_so(is_whole, "records of the export failed");
                times.push(ms(took));
            }
        }
        let mut rows = Vec::new();
        for ((_, build), (times, memory)) in builds.iter().zip(taken) {
            let what = format!(
                "An export of {} with a query whose outputs are as large as the records, 2.5 MiB \
                 each{build}",
                gb(bytes)
            );
            rows.push(plain(what, "ms", times));
            rows.extend(peaks(
                format!("Peak memory during that export{build}"),
                memory,
            ));
        }
        Ok(rows)
    }

    /// The filter that showed that the two are not equally fast, in turns.
    fn pattern_in_both_builds(&self) -> Rows {
        let path = self.events()?;
        let builds = self.builds();
        if builds.len() < 2 {
            return Err(NoRows::LeftOut(
                "there is no other build to compare with: cargo build --release -p bigjson"
                    .to_owned(),
            ));
        }
        let mut taken = vec![Vec::new(); builds.len()];
        for run in 0..self.runs {
            for ((program, _), speeds) in builds.iter().zip(&mut taken) {
                let plain = [OsStr::new("--no-cache")];
                let (mut page, file) = self.ready_with(program, &plain, &path)?;
                let before = page.read_from_disk();
                let count = page.count(&file, &json!([]), &(PATTERN.text)(run))?;
                self.see_reads(&page, before, size_of(&path)?, false);
                speeds.push(mb(size_of(&path)?) / count.took.as_secs_f64() / pass_threads() as f64);
            }
        }
        let rows = builds.iter().zip(taken).map(|((_, build), speeds)| {
            let build = if build.is_empty() {
                ", this build"
            } else {
                build
            };
            let what = format!(
                "The filter on {}, both builds in turns{build}",
                PATTERN.name
            );
            plain(what, "MB/s", speeds)
        });
        Ok(rows.collect())
    }

    // --------------------------------------------------------------------- the text

    /// What stands below the table.
    fn notes(&self, args: &Args) -> String {
        let size = size::text(args.size);
        let mut command = format!("cargo xtask measure --size {size} --runs {}", args.runs);
        if let Some(only) = &args.only {
            let _ = write!(command, " --only '{only}'");
        }
        if args.program.is_some() {
            command.push_str(" --program …");
        }
        let threads = pass_threads();
        let disk = page::disk(&self.folder);
        format!(
            "\nMade by `{command}`. A target is met when every run meets it.\n\n\
             - The files lie on this kind of disk: {disk}.\n\
             - Times are those of the protocol, taken by a client on the same machine: from \
             sending a request to the last byte of the answer.\n\
             - \"In memory\": the file was read once before, and the program then read less than \
             1 in 100 of it from the disk. \"Out of memory\": the system was asked to forget \
             the file, and the program then read it from the disk. Both are seen from what the \
             system counts for the program. The host of a virtual machine can still have the \
             file.\n\
             - A filter pass has {threads} threads here, all cores but one. Each run has a \
             constant of its own, so none is answered from memory. Every record was tested.\n\
             - Peak memory is `VmHWM`, set back before each run. It holds the parts of the \
             program file that are in use, not the files that it reads.\n\
             - The shipped Linux program has the allocator mimalloc; the normal build has that \
             of the system, here the C library.\n\
             - A save, and the copy with `cp` just before it, read the file from the disk, and \
             both end when all is on the disk. Each share is that of such a pair.\n"
        )
    }
}

const TWO_LONG: Text = |run| format!(r#"level == "error" and id != "x{run}""#);

/// Whether a file that is there is the one that is wanted: whole records are added until
/// it has the size.
fn is_of_size(found: u64, wanted: u64, longest: u64) -> bool {
    (wanted..=wanted + longest).contains(&found)
}

fn too_small() -> NoRows {
    NoRows::LeftOut("a field can be indexed from 256 MiB on".to_owned())
}

fn no_memory() -> NoRows {
    NoRows::LeftOut("the system does not tell the memory".to_owned())
}

fn too_short(what: &str) -> NoRows {
    NoRows::Failed(format!(
        "the {what} ended too early for {WINDOWS} windows, {ROUNDS_MAX} times"
    ))
}

fn state(cold: bool) -> &'static str {
    if cold { "out of memory" } else { "in memory" }
}

fn gb(bytes: u64) -> String {
    format!("{:.3} GB", mb(bytes) / 1e3)
}

fn window_row(what: impl Into<String>, runs: Vec<f64>, (goal, most): (&str, f64)) -> Row {
    row(what, "ms", runs, goal, |run| run < most)
}

/// The goal of the spec is for one core. With the list opened there are two threads.
fn document_row(what: String, runs: Vec<f64>, with_list: bool) -> Row {
    if with_list {
        return plain(what, "GB/s", runs);
    }
    index_row(what, runs, 0.5)
}

/// `least` in GB/s: the spec asks less of a single document, which one core reads.
fn index_row(what: String, runs: Vec<f64>, least: f64) -> Row {
    let goal = format!("at least {least} GB/s");
    row(what, "GB/s", runs, &goal, |run| run >= least)
}

/// Where the records behind a window begin; at the end of the file, the beginning.
fn behind(answer: &Value) -> Value {
    let last = answer["records"].as_array().and_then(|list| list.last());
    match last {
        Some(last) if answer["end"].is_null() => json!({ "id": last["id"] }),
        _ => json!({ "fraction": 0 }),
    }
}

/// Every file below a folder.
fn files_below(folder: &Path) -> Result<Vec<PathBuf>, Failed> {
    let mut files = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        let entries = fs::read_dir(folder).map_err(failed("a folder cannot be read"))?;
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                folders.push(entry.path());
            } else {
                files.push(entry.path());
            }
        }
    }
    Ok(files)
}

impl Page {
    /// When the index of the file ended, if it has.
    fn index_end(&mut self, file: &Value) -> Option<Duration> {
        let file = file["id"].clone();
        let end = self
            .driven
            .after(0, "the end", Duration::ZERO, move |message| {
                message["ev"] == "index.progress"
                    && message["file"] == file
                    && message["done"] == true
            });
        end.ok().map(|end| self.driven.came(&end))
    }

    /// When a count ended, if it has.
    fn count_end(&mut self, counting: &Counting) -> Option<Duration> {
        let end = self.last_count(counting, Duration::ZERO).ok()?;
        Some(self.driven.came(&end))
    }

    /// Waits until a filter shows its first records.
    fn first_window_of(&mut self, counting: &Counting) -> Result<(), Failed> {
        let mark = self.driven.mark();
        let fields = json!({
            "view": counting.view["id"], "from": { "fraction": 0 }, "dir": 1, "count": 1,
            "inclusive": true,
        });
        let id = self.driven.send("view.window", fields)?;
        let found = self
            .driven
            .after(mark, "the first match", LONG_WAIT, move |message| {
                message["re"] == id
                    && (message["ev"] == "error"
                        || message["records"]
                            .as_array()
                            .is_some_and(|list| !list.is_empty()))
            })?;
        if found["ev"] == "error" {
            return Err(Failed("the first match was refused".to_owned()));
        }
        Ok(())
    }

    /// Builds the index on a field and gives the time until it is ready.
    fn build_index(&mut self, of: &Value, name: &str) -> Result<Duration, Failed> {
        let mark = self.driven.mark();
        let sent = self.now();
        self.ask("index.create", of.clone())?;
        let ready = self.wait_for_field(mark, name)?;
        Ok(self.driven.came(&ready).saturating_sub(sent))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_counts_only_while_its_state_holds() {
        let at = Duration::from_millis;
        assert!(went_on(at(5), None));
        assert!(went_on(at(5), Some(at(6))));
        assert!(!went_on(at(6), Some(at(5))));
        // Which was first cannot be told.
        assert!(!went_on(at(5), Some(at(5))));
    }

    /// What these rows read from the disk when the file is out of memory: seen by the
    /// review, with 10 GB.
    #[test]
    fn windows_and_sessions_out_of_memory_are_not_called_in_memory() {
        for (disk, bytes) in [
            (83_000_000, WINDOWS_BYTES),
            (14_000_000, WINDOWS_BYTES),
            (3_000_000, SESSION_BYTES),
        ] {
            assert!(page::came_from(disk, bytes, false).is_err(), "{disk}");
            assert!(page::came_from(0, bytes, false).is_ok());
        }
    }

    #[test]
    fn a_target_is_met_by_every_run() {
        let of = |runs: &[f64]| row("", "ms", runs.to_vec(), "under 10 ms", |run| run < 10.0);
        assert_eq!(of(&[1.0, 9.0]).met, Some(true));
        assert_eq!(of(&[1.0, 10.0, 1.0]).met, Some(false));
        assert_eq!(of(&[]).met, Some(false));
    }

    /// Design spec, section 18, "Targets".
    #[test]
    fn a_document_and_a_text_search_have_goals_of_their_own() {
        let lines = index_row(String::new(), vec![0.7], 1.0);
        assert_eq!(lines.met, Some(false));
        let of = |with_list| document_row(String::new(), vec![0.7], with_list);
        assert_eq!(of(false).goal, "at least 0.5 GB/s");
        assert_eq!(of(false).met, Some(true));
        // Two threads are no measure of one core.
        assert_eq!((of(true).goal.as_str(), of(true).met), ("", None));
        let goals = |field: &Field| -> Vec<f64> {
            let answered = field.answered.iter();
            answered.map(|&(_, _, most)| most).collect()
        };
        assert_eq!(goals(&LEVEL), [100.0]);
        assert_eq!(goals(&LATENCY), [100.0]);
        assert_eq!(goals(&TS), [100.0, 300.0]);
    }

    #[test]
    fn a_file_of_another_size_is_made_anew() {
        assert!(is_of_size(1000, 1000, 10));
        assert!(is_of_size(1010, 1000, 10));
        assert!(!is_of_size(999, 1000, 10));
        assert!(!is_of_size(1011, 1000, 10));
    }

    #[test]
    fn a_word_picks_the_groups_that_have_it() {
        let of = |only| {
            let names = GROUPS.iter().map(|(name, _)| *name);
            names.filter(|name| is_chosen(name, only)).count()
        };
        assert_eq!(of(None), GROUPS.len());
        assert_eq!(of(Some("jump")), 4);
        assert_eq!(of(Some("save")), 2);
        assert_eq!(of(Some("nothing")), 0);
    }

    #[test]
    fn a_scroll_begins_again_at_the_end() {
        let answer = json!({ "records": [{ "id": "7" }, { "id": "9" }], "end": null });
        assert_eq!(behind(&answer), json!({ "id": "9" }));
        let answer = json!({ "records": [{ "id": "7" }], "end": "end" });
        assert_eq!(behind(&answer), json!({ "fraction": 0 }));
    }
}
