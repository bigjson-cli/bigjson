//! `cargo xtask large`: does with a file of 10 GB what a user does with it, and fails when
//! an answer is wrong, a time is far beyond its target, or a limit of memory is passed.
//!
//! What has to come out is known from the generator, or from a second way to the same
//! answer.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use bigjson_core::limits::{FIELD_INDEX_MIN_BYTES, MIB};
use serde_json::{Value, json};

use crate::drive::{Failed, Memory};
use crate::generate::{self, Amount, Dataset, Tally, size};
use crate::measure::page::{self, Looks, Page, cool, failed, filter, mb, size_of};
use crate::measure::write_text;
use crate::table::head;

mod edits;

/// Where the files lie without `--folder`, under the current folder.
const FOLDER: &str = "target/gen";

/// The folder in it that belongs to this command. It is deleted at the beginning, and at the
/// end without `--keep`.
const OWN_FOLDER: &str = "bigjson-large";

/// The peak of the memory in each step stays below this: 300 MB.
const MEMORY_MAX_BYTES: u64 = 300_000_000;

/// Ten times the targets: a busy machine must not make the job fail.
const JUMP_TIME_MAX: Duration = Duration::from_secs(2);
const WINDOW_TIME_MAX: Duration = Duration::from_millis(300);

/// How long the field list of long records may take, for a file of `LONG_FROM_BYTES`.
const PROFILE_TIME_MAX: Duration = Duration::from_secs(60);

/// From this `--size` on the long records have their full length, and that limit holds.
const LONG_FROM_BYTES: u64 = 1_000_000_000;

/// How long the state of a session may take to be on the disk: some seconds after a change.
const SAVED_TIME_MAX: Duration = Duration::from_secs(60);

/// How long a cancelled count may take to say so.
const CANCEL_TIME_MAX: Duration = Duration::from_secs(10);

/// How often a count that was over too early is begun again.
const ROUNDS_MAX: usize = 20;

const STAGES: usize = 50;

/// Stages one below the other. The limit is 20.
const DEEP: usize = 17;

/// The most that lies on the disk at one time, as a share of `--size`: the file, a copy that
/// is edited, the new one that a save writes beside it, and what the sessions keep.
const DISK_SHARE: f64 = 3.5;

/// Options of `cargo xtask large`.
#[derive(clap::Args)]
pub struct Args {
    /// The program to work with [default: the shipped one, below target/]
    #[arg(long, value_name = "PATH")]
    program: Option<PathBuf>,
    /// The size of the test file, such as 300MB or 10GB. The others are parts of it
    #[arg(long, value_parser = size::parse, default_value = "10GB")]
    size: u64,
    /// Where the files lie, in a folder `bigjson-large` of their own
    #[arg(long, value_name = "DIR", default_value = FOLDER)]
    folder: PathBuf,
    /// Leave the files there
    #[arg(long)]
    keep: bool,
    /// Write the table into this file
    #[arg(long, value_name = "FILE.md")]
    write: Option<PathBuf>,
    /// For the tests of this command: makes what is expected a wrong one
    #[arg(long, value_enum, hide = true)]
    spoil: Option<Spoil>,
    /// For the tests of this command, which run beside others: each limit of time is so many
    /// times as long
    #[arg(long, value_name = "TIMES", hide = true, default_value_t = 1)]
    time: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum Spoil {
    /// The generator has written one record more than it says
    Count,
    /// The memory has a limit of 1 MB
    Memory,
    /// Every look at an answer finds a fault
    Looks,
}

/// Runs the command and returns its exit code: 1 when a step failed.
pub fn run(args: Args) -> ExitCode {
    match large(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(Failed(why)) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

/// `Ok(true)` when no step failed.
fn large(args: &Args) -> Result<bool, Failed> {
    let program = page::program(args.program.as_deref())?;
    // Taken before the work: what changes while it goes on is not what was tried.
    let mut head = head("The large-file job", Some(&program));
    let folder = args.folder.join(OWN_FOLDER);
    // One that a job has left that was killed.
    edits::free_small_disk(&folder);
    delete(&folder)?;
    fs::create_dir_all(&folder).map_err(failed("the folder cannot be made"))?;
    // The program and the page name files by their whole path.
    let folder = fs::canonicalize(&folder).map_err(failed("the folder cannot be read"))?;
    has_room(args.size, page::free_space(&folder))?;
    let _ = writeln!(head, "- Disk: {}", page::disk(&folder));
    let mut job = Job {
        program,
        folder: folder.clone(),
        size: args.size,
        memory_max: match args.spoil {
            Some(Spoil::Memory) => 1_000_000,
            _ => MEMORY_MAX_BYTES,
        },
        one_too_many: u64::from(args.spoil == Some(Spoil::Count)),
        looks: Looks::new(args.spoil == Some(Spoil::Looks)).with_time(args.time),
        cancel_time_max: CANCEL_TIME_MAX * args.time,
        events: Tally::default(),
        errors: None,
        saved_in: None,
        opened: None,
        lines: Vec::new(),
    };
    let begun = Instant::now();
    job.all();
    let took = begun.elapsed();
    drop(job.opened.take());
    if !args.keep {
        delete(&folder)?;
    }
    let is_right = job.lines.iter().all(|line| line.failed.is_none());
    let text = text(&head, args, &job.lines, took);
    print!("\n{text}");
    if let Some(path) = &args.write {
        write_text(path, &text)?;
    }
    Ok(is_right)
}

/// Says before the work that there is no room for it, or that nobody knows: a job that begins
/// all the same can fill the disk.
fn has_room(size: u64, free: Option<u64>) -> Result<(), Failed> {
    let needed = page::part(size, DISK_SHARE);
    match free {
        Some(free) if free < needed => Err(Failed(format!(
            "this needs {:.1} GB of free disk, and there are {:.1}. A smaller --size needs less",
            mb(needed) / 1e3,
            mb(free) / 1e3
        ))),
        Some(_) => Ok(()),
        None => Err(Failed(format!(
            "this needs {:.1} GB of free disk, and the system does not tell how much there is",
            mb(needed) / 1e3
        ))),
    }
}

fn delete(folder: &Path) -> Result<(), Failed> {
    if folder.exists() {
        fs::remove_dir_all(folder).map_err(failed("the folder cannot be deleted"))?;
    }
    Ok(())
}

/// What a step has left behind.
struct Line {
    step: &'static str,
    /// What was seen, or why the step was left out.
    seen: String,
    took: Duration,
    memory: Option<Memory>,
    failed: Option<String>,
}

/// The highest memory of the programs of one step.
#[derive(Default)]
struct Peak(Option<Memory>);

impl Peak {
    fn take(&mut self, page: &Page) {
        if let Some(new) = page.driven.memory() {
            let old = self.0.unwrap_or(new);
            self.0 = Some(Memory {
                peak: old.peak.max(new.peak),
                own: old.own.max(new.own),
            });
        }
    }
}

type Seen = Result<String, Failed>;

struct Job {
    program: PathBuf,
    folder: PathBuf,
    size: u64,
    memory_max: u64,
    /// Added to what the generator has counted. 0, but for a test of this command.
    one_too_many: u64,
    /// What was wrong in this step.
    looks: Looks,
    cancel_time_max: Duration,
    events: Tally,
    /// The matches of `ERRORS`, counted before they are exported.
    errors: Option<u64>,
    /// How long the save of a bulk change took.
    saved_in: Option<Duration>,
    /// The program that has the large file open.
    opened: Option<(Page, Value)>,
    lines: Vec<Line>,
}

const ERRORS: &str = r#"level == "error""#;

/// Two filters that indexes on `level` and `latency_ms` answer alone, one that they answer in
/// part, and the texts among the numbers.
const INDEXED: [&str; 4] = [
    r#"level == "warn" and latency_ms > 900"#,
    "latency_ms <= 20",
    r#"level == "error" and msg contains "timed out""#,
    "latency_ms is string",
];

impl Job {
    fn all(&mut self) {
        self.step("make the file", |job, _| job.make());
        if self.lines.iter().any(|line| line.failed.is_some()) {
            return; // there is nothing to work with
        }
        self.step("open and jump", Self::open);
        self.step("wait for the index", |job, peak| {
            job.with_page(peak, Self::index)
        });
        self.step("count what the generator knows", |job, peak| {
            job.with_page(peak, Self::counts)
        });
        self.step("scroll while counting", |job, peak| {
            job.with_page(peak, Self::scroll)
        });
        self.step("cancel a count", |job, peak| {
            job.with_page(peak, Self::cancel)
        });
        self.step("find the last line", |job, peak| {
            job.with_page(peak, Self::last_line)
        });
        self.step("export matches", |job, peak| {
            job.with_page(peak, |job, page, file| job.export(page, file, None))
        });
        self.step("export with a query", |job, peak| {
            job.with_page(peak, |job, page, file| {
                let query = "$.map(r => ({ts: r.ts, service: r.service, took: r.latency_ms}))";
                job.export(page, file, Some(query))
            })
        });
        // The steps from here on have programs of their own.
        self.opened = None;
        if self.size < FIELD_INDEX_MIN_BYTES {
            self.left_out("a session with field indexes", "it needs 256 MiB");
        } else {
            self.step("a session with field indexes", Self::field_indexes);
        }
        self.step("50 stages, killed", Self::stages);
        self.edits();
        self.step("a document", Self::document);
        self.step("long records", Self::long_records);
    }

    fn left_out(&mut self, step: &'static str, why: &str) {
        println!("{step}: left out: {why}");
        self.lines.push(Line {
            step,
            seen: format!("left out: {why}"),
            took: Duration::ZERO,
            memory: None,
            failed: None,
        });
    }

    fn step(&mut self, step: &'static str, work: impl FnOnce(&mut Self, &mut Peak) -> Seen) {
        println!("{step}: begins");
        let begun = Instant::now();
        let mut peak = Peak::default();
        let seen = work(self, &mut peak);
        let took = begun.elapsed();
        let (seen, broke_off) = match seen {
            Ok(seen) => (seen, None),
            Err(Failed(why)) => (String::new(), Some(why)),
        };
        let over = peak.0.filter(|memory| memory.peak >= self.memory_max);
        let over = over.map(|memory| {
            let (peak, limit) = (mb(memory.peak), mb(self.memory_max));
            format!("the peak of the memory was {peak:.0} MB, the limit is {limit:.0}")
        });
        let faults: Vec<_> = [self.looks.take(), broke_off, over]
            .into_iter()
            .flatten()
            .collect();
        let failed = (!faults.is_empty()).then(|| faults.join("; "));
        match &failed {
            Some(why) => println!("{step}: failed: {why}"),
            None => println!("{step}: passed in {:.1} s: {seen}", took.as_secs_f64()),
        }
        self.lines.push(Line {
            step,
            seen,
            took,
            memory: peak.0,
            failed,
        });
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    fn data(&self) -> PathBuf {
        self.path("data")
    }

    fn file(&self) -> PathBuf {
        self.path("events.jsonl")
    }

    /// Works with the program that has the file open. It is a new one when the step before
    /// has failed, because nobody knows then what that one is doing.
    fn with_page(
        &mut self,
        peak: &mut Peak,
        work: impl FnOnce(&mut Self, &mut Page, &Value) -> Seen,
    ) -> Seen {
        let (mut page, file) = match self.opened.take() {
            Some(opened) => opened,
            None => {
                let mut page = Page::start_plain(&self.program, &self.data())?;
                let file = page.open_indexed(&self.file())?;
                (page, file)
            }
        };
        page.forget_peak()?;
        let seen = work(self, &mut page, &file);
        peak.take(&page);
        if seen.is_ok() && self.looks.found_nothing() {
            self.opened = Some((page, file));
        }
        seen
    }

    // ----------------------------------------------------------------- the large file

    fn make(&mut self) -> Seen {
        let path = self.file();
        let amount = Amount::of_size(self.size);
        self.events = generate::write(Dataset::Events, &amount, 0, &path)
            .map_err(failed("the file cannot be written"))?;
        // So that the index has something to do.
        let is_cold = cool(&path).is_ok();
        Ok(format!(
            "{} records, {} of them broken, {} bytes{}",
            self.events.records,
            self.events.broken,
            self.events.bytes,
            if is_cold { ", out of memory" } else { "" }
        ))
    }

    fn open(&mut self, peak: &mut Peak) -> Seen {
        let mut page = Page::start_plain(&self.program, &self.data())?;
        page.forget_peak()?;
        let file = page.open(&self.file())?;
        let view = page.view_all(&file, &json!([]))?;
        let mut longest = Duration::ZERO;
        let mut last = Duration::ZERO;
        for (name, place) in [("the first window", 0.0), ("half", 0.5), ("the end", 1.0)] {
            let (answer, took) = page.window(&view, json!({ "fraction": place }))?;
            self.looks.is_within(name, took, JUMP_TIME_MAX);
            longest = longest.max(took);
            last = page.driven.came(&answer);
        }
        // Waited for here, so that the next step has only to look.
        let done = page.wait_for_index(&file, &json!([]))?;
        let state = if page.driven.came(&done) > last {
            "while the index ran"
        } else {
            "the index was faster"
        };
        page.close(&view)?;
        peak.take(&page);
        self.opened = Some((page, file));
        Ok(format!("longest answer {}, {state}", ms(longest)))
    }

    fn index(&mut self, page: &mut Page, file: &Value) -> Seen {
        let done = page.wait_for_index(file, &json!([]))?;
        self.expect("records", &done["records"], self.events.records);
        self.expect_exactly("bytes", &done["bytes"], self.events.bytes);
        let took = page.driven.came(&done);
        Ok(format!(
            "{} records, {:.1} s after the start",
            self.events.records,
            took.as_secs_f64()
        ))
    }

    fn counts(&mut self, page: &mut Page, file: &Value) -> Seen {
        let mut seen = Vec::new();
        for (text, known) in [
            ("$valid == false", self.events.broken),
            ("latency_ms is string", self.events.latency_as_text),
            ("missing(user.id)", self.events.missing_user_id),
        ] {
            let count = page.count(file, &json!([]), text)?;
            self.expect(text, &count.matched.into(), known);
            seen.push(format!("`{text}` {known}"));
        }
        Ok(seen.join(", "))
    }

    fn scroll(&mut self, page: &mut Page, file: &Value) -> Seen {
        let view = page.view_all(file, &json!([]))?;
        let mut from = json!({ "fraction": 0.4 });
        let mut longest = Duration::ZERO;
        let mut windows = 0;
        let text = r#"level == "info" and latency_ms > 500"#;
        let counting = page.filter(file, &json!([]), filter(text))?;
        loop {
            let (answer, took) = page.window(&view, from)?;
            longest = longest.max(took);
            windows += 1;
            if page.last_count(&counting, Duration::ZERO).is_ok() {
                break;
            }
            let last = answer["records"].as_array().and_then(|list| list.last());
            from = match last {
                Some(last) if answer["end"].is_null() => json!({ "id": last["id"] }),
                _ => json!({ "fraction": 0 }),
            };
        }
        let what = "a window while scrolling";
        self.looks.is_within(what, longest, WINDOW_TIME_MAX);
        let count = page.finish(&counting)?;
        self.expect_exactly("tested records", &count.checked.into(), self.events.records);
        page.close(&counting.view)?;
        page.close(&view)?;
        Ok(format!(
            "{} matches in {:.1} s, {windows} windows meanwhile, the longest {}",
            count.matched,
            count.took.as_secs_f64(),
            ms(longest)
        ))
    }

    fn cancel(&mut self, page: &mut Page, file: &Value) -> Seen {
        for round in 0..ROUNDS_MAX {
            let text = format!(r#"msg matches /t[a-z]+ (o|in)/ or lower(service) == "x{round}""#);
            let mark = page.driven.mark();
            let counting = page.filter(file, &json!([]), filter(&text))?;
            if round < ROUNDS_MAX / 2 {
                // In the middle of its work. In a small file it is over by then, so half of
                // the rounds do without.
                let id = counting.view["id"].clone();
                page.driven.after(
                    mark,
                    "a count that has begun",
                    self.cancel_time_max,
                    |message| {
                        message["ev"] == "view.count"
                            && message["view"] == id
                            && message["checked"] != 0
                    },
                )?;
            }
            page.ask("cancel", json!({ "target": counting.request }))?;
            let last = page.last_count(&counting, self.cancel_time_max)?;
            if last["cancelled"] != true {
                page.close(&counting.view)?;
                continue; // it was over before
            }
            let checked = last["checked"].as_u64().unwrap_or_default();
            let is_part = checked < self.events.records;
            let fault = "the count tested every record all the same";
            self.looks.is_so(is_part, fault);
            // It would go on beside this one, and tell so.
            let mark = page.driven.mark();
            let other = page.count(file, &json!([]), "status >= 500")?;
            let id = counting.view["id"].clone();
            let told = page
                .driven
                .after(mark, "nothing", Duration::ZERO, move |message| {
                    message["ev"] == "view.count" && message["view"] == id
                });
            let fault = "the count went on after it was cancelled";
            self.looks.is_so(told.is_err(), fault);
            page.close(&counting.view)?;
            return Ok(format!(
                "stopped after {checked} records; the next count tested all {}",
                other.checked
            ));
        }
        Err(Failed(
            "each count was over before it was cancelled".to_owned(),
        ))
    }

    fn last_line(&mut self, page: &mut Page, file: &Value) -> Seen {
        let (index, text) = last_match(self.events.records)?;
        let counting = page.filter(file, &json!([]), filter(&text))?;
        let mark = page.driven.mark();
        let sent = page.now();
        let fields = json!({
            "view": counting.view["id"], "from": { "fraction": 0 }, "dir": 1, "count": 1,
            "inclusive": true,
        });
        let id = page.driven.send("view.window", fields)?;
        let found = page.driven.after(
            mark,
            "the match in the last line",
            page::LONG_WAIT,
            |message| {
                message["re"] == id
                    && (message["ev"] == "error"
                        || message["end"] == "end"
                        || message["records"]
                            .as_array()
                            .is_some_and(|records| !records.is_empty()))
            },
        )?;
        let took = page.driven.came(&found).saturating_sub(sent);
        let record = &found["records"][0];
        // Its number is known: the index is done.
        self.expect_exactly("number of the match", &record["number"], index + 1);
        let count = page.finish(&counting)?;
        self.expect_exactly("matches", &count.matched.into(), 1);
        page.close(&counting.view)?;
        Ok(format!(
            "record {} found in {:.1} s",
            index + 1,
            took.as_secs_f64()
        ))
    }

    fn export(&mut self, page: &mut Page, file: &Value, query: Option<&str>) -> Seen {
        let errors = match self.errors {
            Some(errors) => errors,
            None => page.count(file, &json!([]), ERRORS)?.matched,
        };
        self.errors = Some(errors);
        if errors == 0 {
            return Err(Failed("there is nothing to export".to_owned()));
        }
        let counting = page.filter(file, &json!([]), filter(ERRORS))?;
        let target = self.path("exported.jsonl");
        let (answer, took) = page.export(&counting.view, &target, query)?;
        let begins = if query.is_some() {
            r#"{"ts":""#
        } else {
            r#""level":"error""#
        };
        let (lines, others) = lines_of(&target, begins, query.is_some())?;
        let bytes = size_of(&target)?;
        fs::remove_file(&target).map_err(failed("the export cannot be deleted"))?;
        self.expect_exactly("exported records", &answer["records"], errors);
        self.expect_exactly("lines of the export", &lines.into(), errors);
        self.expect_exactly("wrong lines of the export", &others.into(), 0);
        page.close(&counting.view)?;
        Ok(format!(
            "{lines} lines, {:.0} MB, {:.1} s",
            mb(bytes),
            took.as_secs_f64()
        ))
    }

    // -------------------------------------------------------------------- a session

    fn field_indexes(&mut self, peak: &mut Peak) -> Seen {
        let mut without = Vec::new();
        let mut page = Page::start_plain(&self.program, &self.data())?;
        let file = page.open_indexed(&self.file())?;
        page.forget_peak()?;
        for text in INDEXED {
            let count = page.count(&file, &json!([]), text)?;
            let fault = format!("an index answered {text} without one");
            self.looks.is_so(count.from_index <= 0.0, &fault);
            without.push(count);
        }
        peak.take(&page);
        page.stop()?;

        let mut page = Page::start(&self.program, &session("fields"), &self.data())?;
        page.forget_peak()?;
        let file = page.open_indexed(&self.file())?;
        let fields = ["level", "latency_ms"];
        let of = json!({ "file": file["id"], "container": [], "fields": fields });
        // Only a tab with a view on the container is told how the indexes go.
        page.view_all(&file, &json!([]))?;
        let mark = page.driven.mark();
        let sent = page.now();
        page.ask("index.create", of)?;
        let mut ready = Duration::ZERO;
        for field in fields {
            let last = page.wait_for_field(mark, field)?;
            ready = ready.max(page.driven.came(&last));
        }
        let mut seen = vec![format!(
            "two fields in {:.1} s",
            ready.saturating_sub(sent).as_secs_f64()
        )];
        for (text, without) in INDEXED.iter().zip(&without) {
            let with = page.count(&file, &json!([]), text)?;
            let fault = format!("no index had a part in {text}");
            self.looks.is_so(with.from_index > 0.0, &fault);
            self.expect_exactly(text, &with.matched.into(), without.matched);
            seen.push(format!(
                "`{text}` {} with and without, {} and {}",
                with.matched,
                ms(with.took),
                ms(without.took)
            ));
        }
        peak.take(&page);
        page.stop()?;
        Ok(seen.join("; "))
    }

    fn stages(&mut self, peak: &mut Peak) -> Seen {
        let path = self.file();
        let mut page = Page::start(&self.program, &session("stages"), &self.data())?;
        page.forget_peak()?;
        let file = page.open_indexed(&path)?;
        let of = json!({ "file": file["id"], "container": [] });
        let mut ids: Vec<Value> = Vec::new();
        for index in 0..STAGES {
            let mut change = json!({ "kind": "add", "text": format!("latency_ms > {index}") });
            if index % DEEP != 0 {
                change["parent"] = ids[index - 1].clone();
            }
            if index == STAGES / 2 {
                change["text"] = "latency_ms < 5".into();
                change["rest"] = true.into();
            }
            let mut fields = of.clone();
            fields["change"] = change;
            let (answer, _) = page.ask("stages.change", fields)?;
            ids.push(answer["stage"].clone());
        }
        let (told, _) = page.ask("stages.get", of)?;
        let stages = told["stages"].as_array().cloned().unwrap_or_default();
        self.expect_exactly("stages", &stages.len().into(), STAGES as u64);

        // The stage below the rest, with all that is above it.
        let shown = ids[STAGES / 2 + 1].clone();
        let spec = json!({ "mode": "filter", "text": "", "within": chain(&stages, &shown) });
        let counting = page.filter(&file, &json!([]), spec.clone())?;
        let count = page.finish(&counting)?;
        let (answer, _) = page.window(&counting.view, json!({ "fraction": 0.5 }))?;
        let anchor = json!({ "id": answer["records"][0]["id"], "line": 3, "px": 1.5 });
        let kept: Vec<Value> = stages
            .iter()
            .map(|stage| {
                let mut stage = stage.clone();
                stage["fraction"] = json!(0.0);
                if stage["id"] == shown {
                    stage["fraction"] = json!(0.5);
                    stage["anchor"] = anchor.clone();
                }
                stage
            })
            .collect();
        let place = json!({
            "file": file["path"], "container": [], "anchor": anchor, "fraction": 0.5,
            "stages": kept, "stage": shown,
        });
        let view = json!({ "active": file["path"], "places": [place] });
        page.ask("session.save", json!({ "view": view }))?;
        wait_for_state(&self.data(), &place)?;
        peak.take(&page);
        page.driven.kill();

        let mut page = Page::start(&self.program, &session("stages"), &self.data())?;
        page.forget_peak()?;
        let hello = page.hello()?;
        let after = &hello["session"]["view"]["places"][0];
        for name in ["stage", "anchor", "fraction", "stages"] {
            let fault = format!("the {name} of the place is another one");
            self.looks.is_so(after[name] == place[name], &fault);
        }
        let file = hello["files"][0].clone();
        let of = json!({ "file": file["id"], "container": [] });
        let (told, _) = page.ask("stages.get", of)?;
        let is_same = told["stages"] == json!(stages);
        self.looks
            .is_so(is_same, "the stages are others than before");
        let counting = page.filter(&file, &json!([]), spec)?;
        let again = page.finish(&counting)?;
        self.expect_exactly("records of the stage", &again.matched.into(), count.matched);
        let from = json!({ "id": anchor["id"] });
        let (answer, _) = page.window_from(&counting.view, from, true)?;
        let is_same = answer["records"][0]["id"] == anchor["id"];
        self.looks
            .is_so(is_same, "the place leads to another record");
        peak.take(&page);
        page.stop()?;
        Ok(format!(
            "all {STAGES}, the shown one with {} records and its place",
            again.matched
        ))
    }

    // ------------------------------------------------------------------ other files

    fn document(&mut self, peak: &mut Peak) -> Seen {
        let path = self.path("orders.json");
        let amount = Amount::of_size(self.size / 5);
        let tally = generate::write(Dataset::Orders, &amount, 0, &path)
            .map_err(failed("the document cannot be written"))?;
        let mut page = Page::start_plain(&self.program, &self.data())?;
        page.forget_peak()?;
        let file = page.open(&path)?;
        let orders = page.member(&file, "orders")?;
        let (records, _) = page.open_list(&file, &orders, page::LONG_WAIT)?;
        self.expect_exactly("orders", &records, tally.records);
        // One sentence has 59 characters at most, and 20 of them have more than 100.
        let count = page.count(&file, &orders, "len(notes) > 100")?;
        self.expect_exactly("long notes", &count.matched.into(), tally.long_notes);
        let all = page.view_all(&file, &json!([]))?;
        let (answer, _) = page.window(&all, json!({ "fraction": 0 }))?;
        let records = answer["records"].as_array().into_iter().flatten();
        let keys: Vec<_> = records.map(|record| &record["key"]).collect();
        let is_same = keys == ["generated_at", "meta", "orders"];
        let fault = format!("the document has other members: {keys:?}");
        self.looks.is_so(is_same, &fault);
        peak.take(&page);
        page.stop()?;
        fs::remove_file(&path).map_err(failed("the document cannot be deleted"))?;
        Ok(format!(
            "{:.1} GB, {} orders, {} with long notes",
            mb(tally.bytes) / 1e3,
            tally.records,
            tally.long_notes
        ))
    }

    fn long_records(&mut self, peak: &mut Peak) -> Seen {
        let path = self.path("long.jsonl");
        let bytes = self.size / 8;
        let has_full_length = self.size >= LONG_FROM_BYTES;
        let lengths = if has_full_length {
            [15 * MIB, 60 * MIB]
        } else {
            [bytes / 64, bytes / 16]
        };
        let written = write_long(&path, &lengths, bytes)?;
        let mut page = Page::start_plain(&self.program, &self.data())?;
        page.forget_peak()?;
        let file = page.open(&path)?;
        let mark = page.driven.mark();
        let sent = page.now();
        let counting = page.filter(&file, &json!([]), filter(ERRORS))?;
        let profile = page.ask_profile(&file)?;
        let count = page.finish(&counting)?;
        let profile = page.answer(mark, "the field list", profile)?;
        peak.take(&page);
        let took = page.driven.came(&profile).saturating_sub(sent);
        self.expect_exactly("long records", &count.matched.into(), written);
        let has_fields = profile["fields"]
            .as_array()
            .is_some_and(|list| !list.is_empty());
        self.looks.is_so(has_fields, "the field list is empty");
        // Shorter ones take less.
        let what = "the field list of long records";
        self.looks.is_within(what, took, PROFILE_TIME_MAX);
        page.stop()?;
        fs::remove_file(&path).map_err(failed("the long records cannot be deleted"))?;
        Ok(format!(
            "{written} records of up to {:.1} MiB; the filter {:.1} s, the field list {:.1} s",
            mb(lengths[1]) * 1e6 / MIB as f64,
            count.took.as_secs_f64(),
            took.as_secs_f64()
        ))
    }

    // ------------------------------------------------------------------ what is right

    /// As the generator has counted it.
    fn expect(&self, what: &str, found: &Value, known: u64) {
        self.expect_exactly(what, found, known + self.one_too_many);
    }

    fn expect_exactly(&self, what: &str, found: &Value, known: u64) {
        self.looks.is_known(what, found, known);
    }
}

fn session(name: &'static str) -> [&'static OsStr; 2] {
    [OsStr::new("--session"), OsStr::new(name)]
}

fn ms(time: Duration) -> String {
    format!("{:.1} ms", time.as_secs_f64() * 1e3)
}

/// The index of the last record, and a filter that only it matches. The time of an event is
/// always later than that of the one before.
fn last_match(records: u64) -> Result<(u64, String), Failed> {
    let index = records.checked_sub(1);
    let index = index.ok_or_else(|| Failed("the file has no record".to_owned()))?;
    let mut record = String::new();
    if !generate::push_event(0, index, &mut record) {
        // Nothing in a broken record can be read, but it has a number.
        return Ok((index, format!("$line == {records}")));
    }
    let record: Value = serde_json::from_str(&record)
        .map_err(|error| Failed(format!("the last record cannot be read: {error}")))?;
    Ok((index, format!("ts == {}", record["ts"])))
}

/// The filters from the top down to a stage.
fn chain(stages: &[Value], shown: &Value) -> Vec<Value> {
    let mut chain = Vec::new();
    let mut next = Some(shown.clone());
    while let Some(id) = next {
        let Some(stage) = stages.iter().find(|stage| stage["id"] == id) else {
            break;
        };
        let rest = stage["rest"].as_bool().unwrap_or_default();
        chain.push(json!({ "text": stage["text"], "rest": rest }));
        next = stage.get("parent").cloned();
    }
    chain.reverse();
    chain
}

/// Waits until the state of the only session of `stages` on the disk has this place.
fn wait_for_state(data: &Path, place: &Value) -> Result<(), Failed> {
    let begun = Instant::now();
    while begun.elapsed() < SAVED_TIME_MAX {
        let folders = fs::read_dir(data.join("sessions"));
        let mut folders = folders.map_err(failed("there are no sessions"))?.flatten();
        let has_it = folders.any(|folder| {
            let text = fs::read_to_string(folder.path().join("session.jsonl")).unwrap_or_default();
            // The second line is its seal.
            let state = text.lines().next().unwrap_or_default();
            let state: Value = serde_json::from_str(state).unwrap_or_default();
            let kept = &state["view"]["places"][0];
            kept["stage"] == place["stage"]
                && kept["anchor"] == place["anchor"]
                && kept["stages"].as_array().map(Vec::len) == Some(STAGES)
        });
        if has_it {
            return Ok(());
        }
        thread::sleep(page::LOOK_AGAIN);
    }
    Err(Failed(format!(
        "the stages were not on the disk within {SAVED_TIME_MAX:?}"
    )))
}

/// The number of lines, and of those that are not as they should be: `begins` stands at the
/// start of each, or somewhere in it.
fn lines_of(path: &Path, begins: &str, at_start: bool) -> Result<(u64, u64), Failed> {
    let why = "the export cannot be read";
    let mut file = BufReader::with_capacity(1 << 20, File::open(path).map_err(failed(why))?);
    let mut line = String::new();
    let (mut lines, mut others) = (0, 0);
    while file.read_line(&mut line).map_err(failed(why))? > 0 {
        lines += 1;
        let is_right = if at_start {
            line.starts_with(begins)
        } else {
            line.contains(begins)
        };
        others += u64::from(!is_right || !line.ends_with('\n'));
        line.clear();
    }
    Ok((lines, others))
}

/// Writes records of these lengths in turns until the file has `bytes`, and gives their
/// number. Each is an event with a list of events in it: a long record has many values.
pub fn write_long(path: &Path, lengths: &[u64], bytes: u64) -> Result<u64, Failed> {
    let why = "the long records cannot be written";
    let mut out = BufWriter::with_capacity(1 << 20, File::create(path).map_err(failed(why))?);
    let (mut records, mut written, mut event) = (0, 0, 0);
    let mut line = String::new();
    for &length in lengths.iter().cycle() {
        if written >= bytes {
            break;
        }
        line.clear();
        let _ = write!(line, r#"{{"id":"{records}","level":"error","events":["#);
        let mut has_one = false;
        while !has_one || (line.len() as u64) < length {
            let before = line.len();
            if has_one {
                line.push(',');
            }
            if generate::push_event(0, event, &mut line) {
                has_one = true;
            } else {
                line.truncate(before);
            }
            event += 1;
        }
        line.push_str("]}\n");
        out.write_all(line.as_bytes()).map_err(failed(why))?;
        written += line.len() as u64;
        records += 1;
    }
    out.flush().map_err(failed(why))?;
    Ok(records)
}

/// The document of `--write`.
fn text(head: &str, args: &Args, lines: &[Line], took: Duration) -> String {
    let mut out = head.to_owned();
    let mut command = format!("cargo xtask large --size {}", size::text(args.size));
    if args.program.is_some() {
        command.push_str(" --program …");
    }
    let failed = lines.iter().filter(|line| line.failed.is_some()).count();
    let result = match failed {
        0 => "passed".to_owned(),
        failed => format!("failed in {failed} of {} steps", lines.len()),
    };
    let _ = write!(
        out,
        "- Result of `{command}`: **{result}**, {:.0} s\n\n\
         | Step | Seen | Time | Peak | Own | Result |\n|---|---|---|---|---|---|\n",
        took.as_secs_f64()
    );
    for line in lines {
        let shown = |bytes: Option<u64>| {
            bytes.map_or_else(|| "–".to_owned(), |bytes| format!("{:.0} MB", mb(bytes)))
        };
        let result = match &line.failed {
            Some(why) => format!("**failed**: {why}"),
            None if line.took.is_zero() => "–".to_owned(),
            None => "passed".to_owned(),
        };
        let _ = writeln!(
            out,
            "| {} | {} | {:.1} s | {} | {} | {} |",
            line.step,
            line.seen.replace('|', "\\|"),
            line.took.as_secs_f64(),
            shown(line.memory.map(|memory| memory.peak)),
            shown(line.memory.map(|memory| memory.own)),
            result.replace('|', "\\|"),
        );
    }
    out.push_str(
        "\n\"Peak\" is the highest memory of the program in this step, `VmHWM`, set back \
         before it. The limit is 300 MB. \"Own\" is what it had asked for itself at the end of \
         the step, `RssAnon`. The numbers of records come from the generator, or from a second \
         way to the same answer.\n\nFiles that were edited are compared byte by byte with the \
         one that they are a copy of. A program that is killed while it saves shows that the \
         rename is the only step that counts. What a power failure leaves on a disk is not \
         shown by it.\n",
    );
    out
}

#[cfg(test)]
mod tests {
    use clap::Parser as _;

    use super::*;

    /// The job that a person or a workflow starts has the limits that stand above.
    #[test]
    fn only_a_test_has_more_time() {
        #[derive(clap::Parser)]
        struct Large {
            #[command(flatten)]
            args: Args,
        }
        let time = |given: &[&str]| {
            let given = [&["large"], given].concat();
            Large::try_parse_from(given).unwrap().args.time
        };
        assert_eq!(time(&["--size", "2GB"]), 1);
        assert_eq!(time(&["--time", "20"]), 20);
    }

    #[test]
    fn a_disk_without_room_is_told_before_the_work() {
        assert!(has_room(10, Some(35)).is_ok());
        let Failed(words) = has_room(10_000_000_000, None).unwrap_err();
        assert!(
            words.contains("needs 35.0 GB") && words.contains("does not tell"),
            "{words}"
        );
        let Failed(words) = has_room(10_000_000_000, Some(34_900_000_000)).unwrap_err();
        assert!(words.contains("needs 35.0 GB"), "{words}");
        assert!(words.contains("there are 34.9"), "{words}");
    }

    #[test]
    fn the_last_record_is_named_by_what_only_it_has() {
        let (index, text) = last_match(1000).unwrap();
        assert_eq!(index, 999);
        let mut record = String::new();
        assert!(generate::push_event(0, 999, &mut record));
        let ts = text.strip_prefix("ts == ").unwrap();
        assert!(record.contains(ts), "{text}");
        assert!(last_match(0).is_err());
        // The first broken one of the file.
        let mut broken = 0;
        while generate::push_event(0, broken, &mut String::new()) {
            broken += 1;
        }
        let (_, text) = last_match(broken + 1).unwrap();
        assert_eq!(text, format!("$line == {}", broken + 1));
    }

    #[test]
    fn a_chain_goes_from_the_top_to_the_stage() {
        let stages = [
            json!({ "id": 1, "text": "a" }),
            json!({ "id": 2, "parent": 1, "text": "b", "rest": true }),
            json!({ "id": 3, "parent": 1, "text": "c" }),
        ];
        let expected = [
            json!({ "text": "a", "rest": false }),
            json!({ "text": "b", "rest": true }),
        ];
        assert_eq!(chain(&stages, &json!(2)), expected);
    }

    #[test]
    fn long_records_are_valid_and_as_long_as_asked() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("long.jsonl");
        let written = write_long(&path, &[20_000, 80_000], 200_000).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count() as u64, written);
        assert!(text.len() >= 200_000);
        for (index, line) in text.lines().enumerate() {
            let record: Value = serde_json::from_str(line).unwrap();
            assert_eq!(record["id"], index.to_string());
            let length = [20_000, 80_000][index % 2];
            assert!((length..length + 2_000).contains(&line.len()));
        }
    }

    #[test]
    fn wrong_lines_of_an_export_are_counted() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("lines");
        fs::write(&path, "{\"ts\":\"1\"}\n{\"a\":1}\n{\"ts\":\"2\"}").unwrap();
        // The last one has no end.
        assert_eq!(lines_of(&path, "{\"ts\":\"", true).unwrap(), (3, 2));
    }
}
