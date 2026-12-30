//! `cargo xtask fuzz`: runs the fuzz targets of `fuzz/`, each for some minutes, and
//! writes down how it went. It installs nothing.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use clap::builder::PossibleValuesParser;

use crate::table::head;

/// The fuzzer is run with this toolchain alone, so that two runs are of the same one.
const TOOLCHAIN: &str = "nightly-2026-12-26";

/// The version of `cargo-fuzz`.
const CARGO_FUZZ: &str = "0.13.2";

/// Longest input. Long ones are the business of `large`.
const MAX_LEN_BYTES: u32 = 4096;

/// An input that takes longer is a find.
const TIMEOUT_SECONDS: u32 = 10;

/// That time for `query_run`: its kept input of 24 doublings, which writes the 64 MiB of a
/// record, takes under 2 s in the normal build and about 9 s in the build of the fuzzer.
const QUERY_RUN_TIMEOUT_SECONDS: u32 = 30;

/// Memory above which a run is a find.
const MEMORY_MB: u32 = 2048;

/// What a fuzzer may take above its time, to load its corpus and to end. After that it
/// hangs and is ended.
const PATIENCE: Duration = Duration::from_secs(600);

/// How often a running fuzzer is looked at.
const LOOK: Duration = Duration::from_millis(200);

/// Written where something is not known.
const UNKNOWN: &str = "–";

/// A fuzz target of `fuzz/fuzz_targets/`.
pub struct Target {
    name: &'static str,
    /// Its file in `fuzz/dictionaries/`.
    dictionary: &'static str,
    /// An input that takes longer is a find.
    timeout_seconds: u32,
}

const fn target(name: &'static str, dictionary: &'static str) -> Target {
    Target {
        name,
        dictionary,
        timeout_seconds: TIMEOUT_SECONDS,
    }
}

/// In the order of the table.
static TARGETS: [Target; 9] = [
    target("scan", "json.dict"),
    target("document", "json.dict"),
    target("conditions", "conditions.dict"),
    target("queries", "queries.dict"),
    Target {
        timeout_seconds: QUERY_RUN_TIMEOUT_SECONDS,
        ..target("query_run", "queries.dict")
    },
    target("changes", "json.dict"),
    target("save", "json.dict"),
    target("raw_edit", "json.dict"),
    target("schema", "schema.dict"),
];

/// Options of `cargo xtask fuzz`.
#[derive(clap::Args)]
pub struct Args {
    /// Minutes for each target.
    #[arg(long, value_name = "N", default_value_t = 60,
          value_parser = clap::value_parser!(u64).range(1..=100_000))]
    minutes: u64,
    /// Run this target alone.
    #[arg(long, value_name = "TARGET",
          value_parser = PossibleValuesParser::new(TARGETS.iter().map(|target| target.name)))]
    only: Option<String>,
    /// Targets that run at one time.
    #[arg(long, value_name = "N", default_value_t = 3,
          value_parser = clap::value_parser!(u16).range(1..))]
    jobs: u16,
    /// Write the table into this file. The rows of the same commit and machine that are
    /// there stay.
    #[arg(long, value_name = "FILE.md")]
    write: Option<PathBuf>,
}

/// Runs the command and returns its exit code: 1 when a target found something or could
/// not run.
pub fn run(args: Args) -> ExitCode {
    ExitCode::from(code(fuzz(&args)))
}

/// The exit code of a run that was clean, one that was not, or one that did not begin.
fn code(ran: Result<bool, String>) -> u8 {
    match ran {
        Ok(true) => 0,
        Ok(false) => 1,
        Err(message) => {
            eprintln!("{message}");
            1
        }
    }
}

/// The root of the repository.
fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lies in the root of the repository")
}

/// `Ok(true)` when no target found anything.
fn fuzz(args: &Args) -> Result<bool, String> {
    check_tools()?;
    // Found out now and not after hours.
    if let Some(path) = &args.write {
        make_folder(path)?;
    }
    // Taken before the run: what changes while it goes on is not what was fuzzed.
    let head = format!(
        "{}- Fuzzer: cargo-fuzz {CARGO_FUZZ} with {TOOLCHAIN}, no sanitizer, inputs up to \
         {MAX_LEN_BYTES} bytes, at most {TIMEOUT_SECONDS} s and {MEMORY_MB} MB for each \
         (query_run: {QUERY_RUN_TIMEOUT_SECONDS} s, because its kept input of 24 doublings \
         takes about 9 s in this build and under 2 s in the normal one)\n",
        head("Fuzzing", None)
    );
    succeed(
        Command::new("node")
            .arg("fuzz/seeds.mjs")
            .current_dir(root()),
        "the seeds cannot be written",
    )?;
    let host = output(&mut rustup(&["rustc", "-vV"])).unwrap_or_default();
    let host = host
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .ok_or("the toolchain does not name its host")?;
    let folder = root().join("fuzz/target");
    succeed(
        rustup(&["cargo", "fuzz", "build", "--sanitizer", "none"]).env("CARGO_TARGET_DIR", &folder),
        "the fuzz targets do not build",
    )?;
    let binaries = folder.join(host).join("release");

    let targets = chosen(args.only.as_deref());
    let next = AtomicUsize::new(0);
    let rows = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..usize::from(args.jobs).min(targets.len()) {
            scope.spawn(|| {
                while let Some(target) = targets.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let done = fuzz_one(target, root(), &binaries, args.minutes);
                    rows.lock().expect("no job panics with it").push(done);
                }
            });
        }
    });

    let (rows, is_clean) = verdict(rows.into_inner().expect("the jobs have ended"));
    let report = Report { head, rows };
    print!("{}", report.text(None));
    if let Some(path) = &args.write {
        let old = match fs::read_to_string(path) {
            Ok(old) => Some(old),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        fs::write(path, report.text(old.as_deref()))
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(is_clean)
}

/// The target of this name, or all of them.
fn chosen(only: Option<&str>) -> Vec<&'static Target> {
    TARGETS
        .iter()
        .filter(|target| only.is_none_or(|only| only == target.name))
        .collect()
}

/// Makes the folder in which `file` will stand.
fn make_folder(file: &Path) -> Result<(), String> {
    let folder = file.parent().unwrap_or(Path::new(""));
    // The empty folder, of a name alone, is made of nothing.
    fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))
}

/// What one target left behind.
struct Done {
    name: &'static str,
    row: String,
    is_clean: bool,
}

/// The rows in the order of the table, and whether no target found anything.
fn verdict(mut rows: Vec<Done>) -> (Vec<(&'static str, String)>, bool) {
    let order = |name: &str| TARGETS.iter().position(|target| target.name == name);
    rows.sort_by_key(|done| order(done.name));
    let is_clean = rows.iter().all(|done| done.is_clean);
    let rows = rows.into_iter().map(|done| (done.name, done.row)).collect();
    (rows, is_clean)
}

/// Runs one target and says on the terminal how it went. Its corpus, its log and what it
/// finds are in `fuzz/` below `base`.
fn fuzz_one(target: &Target, base: &Path, binaries: &Path, minutes: u64) -> Done {
    let name = target.name;
    println!("{name}: begins");
    let seconds = minutes * 60;
    let artifacts = base.join("fuzz/artifacts").join(name);
    let log_path = artifacts.with_extension("log");
    let started = Instant::now();
    let room = Room::new(name);
    let ran = fs::create_dir_all(&artifacts)
        .and_then(|()| fs::create_dir_all(base.join("fuzz/corpus").join(name)))
        .and_then(|()| {
            let mut command = guarded(&binaries.join(name));
            command
                .args(arguments(target, seconds))
                .current_dir(base)
                .env("TMPDIR", &room.0)
                // An input is too small to share, and other targets run beside this one.
                .env("RAYON_NUM_THREADS", "1");
            run_one(command, &log_path, Duration::from_secs(seconds) + PATIENCE)
        });
    let elapsed = started.elapsed();
    let (outcome, log) = match ran {
        Ok((succeeded, log)) => (judge(succeeded, &log), log),
        Err(error) => {
            println!("{name}: {error}");
            (Outcome::DidNotRun, String::new())
        }
    };
    let result = match &outcome {
        Outcome::Clean => "no find".to_owned(),
        Outcome::Find { what, .. } => format!("find: {what}"),
        Outcome::Hung => "hung".to_owned(),
        Outcome::DidNotRun => "did not run".to_owned(),
    };
    println!("{name}: {result}");
    if outcome != Outcome::Clean {
        println!("{name}: the log is fuzz/artifacts/{name}.log");
    }
    if let Outcome::Find {
        input: Some(input), ..
    } = &outcome
    {
        println!("{name}: run it again with\n  {}", reproduce(target, input));
    }
    Done {
        name,
        row: row(target, elapsed, &read_log(&log), &result),
        is_clean: outcome == Outcome::Clean,
    }
}

/// A folder for the files that a target writes: in memory where the system has such a place.
/// A fuzzer that finds something ends at once and cleans nothing up, so it goes with this.
struct Room(PathBuf);

impl Room {
    fn new(target: &str) -> Self {
        let memory = Path::new("/dev/shm");
        let around = if memory.is_dir() {
            memory.to_owned()
        } else {
            std::env::temp_dir()
        };
        // The tests run a target more than once at the same time.
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let number = MADE.fetch_add(1, Ordering::Relaxed);
        let name = format!("bigjson-fuzz-{target}-{}-{number}", std::process::id());
        let room = around.join(name);
        // Without it the target says that it cannot write.
        let _ = fs::create_dir_all(&room);
        Self(room)
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The arguments of the program of a target, as seen from the root of the repository.
fn arguments(target: &Target, seconds: u64) -> Vec<String> {
    let name = target.name;
    vec![
        // What is found new goes into the first folder.
        format!("fuzz/corpus/{name}"),
        format!("fuzz/regressions/{name}"),
        format!("-max_total_time={seconds}"),
        format!("-max_len={MAX_LEN_BYTES}"),
        format!("-timeout={}", target.timeout_seconds),
        format!("-rss_limit_mb={MEMORY_MB}"),
        // Without it only what takes 10 s is counted as the slowest input.
        "-report_slow_units=1".to_owned(),
        "-print_final_stats=1".to_owned(),
        format!("-dict=fuzz/dictionaries/{}", target.dictionary),
        format!("-artifact_prefix=fuzz/artifacts/{name}/"),
    ]
}

/// A shell that runs `program` and ends it when its own standard input closes. That is
/// when this command wants it, and when this command is gone, however it was stopped: a
/// fuzzer does not go on alone.
#[cfg(unix)]
fn guarded(program: &Path) -> Command {
    const GUARD: &str = r#"exec 3<&0
"$@" </dev/null &
child=$!
(read -r _ <&3; kill -KILL "$child") >/dev/null 2>&1 &
watch=$!
wait "$child"
status=$?
kill "$watch" 2>/dev/null
exit "$status""#;
    let mut command = Command::new("sh");
    command.args(["-c", GUARD, "sh"]).arg(program);
    command
}

/// Without a shell the program is run as it is.
#[cfg(not(unix))]
fn guarded(program: &Path) -> Command {
    Command::new(program)
}

/// Runs `command`, one of [`guarded`], with all that it prints in the file `log`, and ends
/// it after `limit`. The first value is whether it ended well, `None` when it was ended
/// for its time.
fn run_one(
    mut command: Command,
    log: &Path,
    limit: Duration,
) -> io::Result<(Option<bool>, String)> {
    let file = File::create(log)?;
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(file.try_clone()?)
        .stderr(file)
        .spawn()?;
    let started = Instant::now();
    let status: Option<ExitStatus> = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }
        if started.elapsed() > limit {
            // `wait` closes the input of the shell, which then ends what it runs. Without a
            // shell the program is ended itself.
            if cfg!(not(unix)) {
                child.kill()?;
            }
            child.wait()?;
            break None;
        }
        thread::sleep(LOOK);
    };
    let printed = String::from_utf8_lossy(&fs::read(log)?).into_owned();
    Ok((status.map(|status| status.success()), printed))
}

/// How a run has ended.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// To its end, without a find.
    Clean,
    Find {
        what: &'static str,
        input: Option<String>,
    },
    /// It did not end in its time.
    Hung,
    /// It ended without a find and without having fuzzed.
    DidNotRun,
}

fn judge(succeeded: Option<bool>, log: &str) -> Outcome {
    let Some(succeeded) = succeeded else {
        return Outcome::Hung;
    };
    if succeeded {
        return match read_log(log).runs {
            Some(_) => Outcome::Clean,
            None => Outcome::DidNotRun,
        };
    }
    let error = log
        .lines()
        .find_map(|line| line.split_once("ERROR: libFuzzer: "))
        .map(|(_, error)| error);
    // A slow input is written too, and the run goes on.
    let input = log
        .lines()
        .filter_map(|line| line.split_once("Test unit written to "))
        .map(|(_, path)| path.trim())
        .rfind(|path| {
            let name = Path::new(path).file_name();
            name.is_some_and(|name| !name.to_string_lossy().starts_with("slow-unit-"))
        });
    if error.is_none() && input.is_none() {
        return Outcome::DidNotRun;
    }
    let error = error.unwrap_or_default();
    let what = if error.starts_with("timeout") {
        "timeout"
    } else if error.starts_with("out-of-memory") {
        "out of memory"
    } else {
        "crash"
    };
    Outcome::Find {
        what,
        input: input.map(str::to_owned),
    }
}

/// The line that runs an input again.
fn reproduce(target: &Target, input: &str) -> String {
    // The limits of the run, or a slow input would not be found again.
    format!(
        "cargo +{TOOLCHAIN} fuzz run --sanitizer none {} {input} -- -timeout={} \
         -rss_limit_mb={MEMORY_MB}",
        target.name, target.timeout_seconds
    )
}

/// What libFuzzer says about a run.
#[derive(Debug, Default, PartialEq, Eq)]
struct Stats {
    runs: Option<u64>,
    per_second: Option<u64>,
    /// After the corpus was read.
    coverage_start: Option<u64>,
    coverage_end: Option<u64>,
    slowest_seconds: Option<u64>,
    peak_mb: Option<u64>,
}

/// Reads the lines of statistics at the end. A run that was ended has none: what its
/// lines of progress say stands in their place.
fn read_log(log: &str) -> Stats {
    let mut stats = Stats::default();
    for line in log.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let after = |name: &str| {
            let at = words.iter().position(|word| *word == name)?;
            words.get(at + 1)?.trim_end_matches("Mb").parse().ok()
        };
        if let Some(runs) = words.first().and_then(|word| word.strip_prefix('#')) {
            let Some(coverage) = after("cov:") else {
                continue;
            };
            if words.get(1) == Some(&"INITED") {
                stats.coverage_start = Some(coverage);
            }
            stats.coverage_end = Some(coverage);
            stats.runs = runs.parse().ok();
            stats.per_second = after("exec/s:").or(stats.per_second);
            stats.peak_mb = after("rss:").or(stats.peak_mb);
        } else if let Some(value) = after("stat::number_of_executed_units:") {
            stats.runs = Some(value);
        } else if let Some(value) = after("stat::average_exec_per_sec:") {
            stats.per_second = Some(value);
        } else if let Some(value) = after("stat::slowest_unit_time_sec:") {
            stats.slowest_seconds = Some(value);
        } else if let Some(value) = after("stat::peak_rss_mb:") {
            stats.peak_mb = Some(value);
        }
    }
    stats
}

/// A line of the table.
fn row(target: &Target, elapsed: Duration, stats: &Stats, result: &str) -> String {
    let shown = |value: Option<u64>, unit: &str| {
        value.map_or_else(|| UNKNOWN.to_owned(), |value| format!("{value}{unit}"))
    };
    format!(
        "| {} | {:.1} | {} | {} | {} | {} | {} | {} | {result} |",
        target.name,
        elapsed.as_secs_f64() / 60.0,
        shown(stats.runs, ""),
        shown(stats.per_second, ""),
        shown(stats.coverage_start, ""),
        shown(stats.coverage_end, ""),
        // libFuzzer counts whole seconds.
        match stats.slowest_seconds {
            Some(0) => "under 1 s".to_owned(),
            seconds => shown(seconds, " s"),
        },
        shown(stats.peak_mb, " MB"),
    )
}

/// The lines above the table and the rows of this run, each with the name of its target.
struct Report {
    head: String,
    rows: Vec<(&'static str, String)>,
}

impl Report {
    /// The whole file. Rows of `old` stay, when they are of the same commit and machine:
    /// those of other targets, and those of a target that did not run now. A run in which
    /// no target ran leaves an `old` of another commit or machine as it is.
    fn text(&self, old: Option<&str>) -> String {
        let ran = |line: &str| !line.ends_with("| did not run |");
        if let Some(old) = old
            && !is_of_one_run(&self.head, old)
            && !self.rows.iter().any(|(_, line)| ran(line))
        {
            return old.to_owned();
        }
        let old = old.filter(|old| is_of_one_run(&self.head, old));
        let mut out = self.head.clone();
        out.push_str(
            "\n| Target | Minutes | Runs | Runs a second | Coverage at the start | \
             Coverage at the end | Slowest input | Peak memory | Result |\n\
             |---|---|---|---|---|---|---|---|---|\n",
        );
        for target in &TARGETS {
            let new = self.rows.iter().find(|(name, _)| *name == target.name);
            let start = format!("| {} |", target.name);
            let kept = old.and_then(|old| old.lines().find(|line| line.starts_with(&start)));
            let new = new.map(|(_, line)| line.as_str());
            let line = match (new, kept) {
                (Some(new), Some(kept)) if !ran(new) && ran(kept) => Some(kept),
                _ => new.or(kept),
            };
            if let Some(line) = line {
                let _ = writeln!(out, "{line}");
            }
        }
        out
    }
}

/// Whether both name the same commit, one that says what was built, and the same machine.
fn is_of_one_run(new: &str, old: &str) -> bool {
    let line = |text: &str, start: &str| {
        let found = text.lines().find(|line| line.starts_with(start));
        found.map(str::to_owned)
    };
    let commit = line(new, "- Commit: ");
    let says_what_was_built = commit
        .as_deref()
        .is_some_and(|commit| !commit.ends_with('+') && !commit.ends_with("unknown"));
    says_what_was_built
        && commit == line(old, "- Commit: ")
        && line(new, "- Machine: ") == line(old, "- Machine: ")
}

/// What is not there to run the fuzzer, with the lines that install it. `toolchains` is
/// the list of `rustup`.
fn missing(toolchains: Option<&str>, has_cargo_fuzz: bool) -> Option<String> {
    let has_toolchain =
        toolchains.is_some_and(|list| list.lines().any(|line| line.starts_with(TOOLCHAIN)));
    if has_toolchain && has_cargo_fuzz {
        return None;
    }
    Some(format!(
        "The fuzzer needs the toolchain {TOOLCHAIN} and cargo-fuzz {CARGO_FUZZ}. Install them:\n\
         \x20 rustup toolchain install {TOOLCHAIN} --profile minimal\n\
         \x20 cargo install cargo-fuzz --version {CARGO_FUZZ} --locked"
    ))
}

fn check_tools() -> Result<(), String> {
    let toolchains = output(Command::new("rustup").args(["toolchain", "list"]));
    // Asked only when the toolchain is there: else `rustup` could begin to install it.
    let has_toolchain = missing(toolchains.as_deref(), true).is_none();
    let has_cargo_fuzz =
        has_toolchain && output(&mut rustup(&["cargo", "fuzz", "--version"])).is_some();
    missing(toolchains.as_deref(), has_cargo_fuzz).map_or(Ok(()), Err)
}

/// A command of the toolchain of the fuzzer, run in the root of the repository.
fn rustup(line: &[&str]) -> Command {
    let mut command = Command::new("rustup");
    command
        .args(["run", TOOLCHAIN])
        .args(line)
        .current_dir(root());
    // `cargo xtask` runs under the toolchain of the repository and says so to what it
    // starts.
    for name in ["CARGO", "RUSTC", "RUSTDOC", "RUSTUP_TOOLCHAIN"] {
        command.env_remove(name);
    }
    command
}

/// What the command prints, or `None` when it does not end well.
fn output(command: &mut Command) -> Option<String> {
    let output = command.stderr(Stdio::null()).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn succeed(command: &mut Command, otherwise: &str) -> Result<(), String> {
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("{otherwise}: {status}")),
        Err(error) => {
            let program = command.get_program().to_string_lossy();
            Err(format!("{otherwise}: {program}: {error}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(Parser)]
    struct Line {
        #[command(flatten)]
        args: Args,
    }

    fn options(line: &[&str]) -> Result<Args, clap::Error> {
        Line::try_parse_from([&["fuzz"], line].concat()).map(|line| line.args)
    }

    #[test]
    fn the_options_have_their_defaults_and_bounds() {
        let args = options(&[]).expect("no option is needed");
        assert_eq!((args.minutes, args.jobs, args.only), (60, 3, None));
        assert!(args.write.is_none());
        let args = options(&["--minutes", "5", "--only", "scan", "--jobs", "1"]).expect("fine");
        assert_eq!(
            (args.minutes, args.jobs, args.only.as_deref()),
            (5, 1, Some("scan"))
        );
        assert!(options(&["--minutes", "0"]).is_err());
        assert!(options(&["--jobs", "0"]).is_err());
        assert!(options(&["--only", "nothing"]).is_err());
    }

    #[test]
    fn only_picks_one_target() {
        let names = |only| chosen(only).iter().map(|t| t.name).collect::<Vec<_>>();
        assert_eq!(names(Some("queries")), ["queries"]);
        assert_eq!(
            names(None),
            [
                "scan",
                "document",
                "conditions",
                "queries",
                "query_run",
                "changes",
                "save",
                "raw_edit",
                "schema"
            ]
        );
    }

    #[test]
    fn the_folder_of_the_table_is_made_before_the_run() {
        let folder = tempfile::tempdir().expect("a folder");
        let file = folder.path().join("new/deeper/fuzzing.md");
        assert_eq!(make_folder(&file), Ok(()));
        assert!(file.parent().expect("a folder").is_dir());
        // A name in the folder that the command runs in has none to make.
        assert_eq!(make_folder(Path::new("fuzzing.md")), Ok(()));
        fs::write(folder.path().join("taken"), "").expect("written");
        assert!(make_folder(&folder.path().join("taken/fuzzing.md")).is_err());
    }

    #[test]
    fn every_target_has_its_files() {
        let fuzz = root().join("fuzz");
        let mut files: Vec<_> = fs::read_dir(fuzz.join("fuzz_targets"))
            .expect("the folder is there")
            .map(|entry| entry.expect("it is read").path())
            .map(|path| {
                path.file_stem()
                    .expect("a name")
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        files.sort();
        let mut targets: Vec<_> = TARGETS
            .iter()
            .map(|target| target.name.to_owned())
            .collect();
        targets.sort();
        assert_eq!(files, targets);
        for target in &TARGETS {
            let dictionary = fuzz.join("dictionaries").join(target.dictionary);
            assert!(dictionary.is_file(), "{}", dictionary.display());
        }
    }

    #[test]
    fn the_fuzzer_gets_its_limits() {
        let arguments = arguments(&TARGETS[0], 120);
        for wanted in [
            "fuzz/corpus/scan",
            "fuzz/regressions/scan",
            "-max_total_time=120",
            "-max_len=4096",
            "-timeout=10",
            "-report_slow_units=1",
            "-rss_limit_mb=2048",
            "-print_final_stats=1",
            "-dict=fuzz/dictionaries/json.dict",
            "-artifact_prefix=fuzz/artifacts/scan/",
        ] {
            assert!(
                arguments.iter().any(|a| a == wanted),
                "{wanted}: {arguments:?}"
            );
        }
        // What is found new goes into the first folder.
        assert_eq!(arguments[0], "fuzz/corpus/scan");
        let query_run = chosen(Some("query_run"))[0];
        assert!(super::arguments(query_run, 1).contains(&"-timeout=30".to_owned()));
    }

    /// As libFuzzer prints it.
    const CLEAN: &str = "\
INFO: Seed: 1
#256\tpulse  cov: 700 ft: 900 corp: 90/2Kb exec/s: 0 rss: 27Mb
#330\tINITED cov: 998 ft: 2540 corp: 183/5038b exec/s: 0 rss: 28Mb
#4096\tpulse  cov: 1200 ft: 3000 corp: 300/9Kb lim: 40 exec/s: 2048 rss: 29Mb
#3947856\tDONE   cov: 1569 ft: 6982 corp: 2036/499Kb lim: 4096 exec/s: 85822 rss: 31Mb
#3947857 a line of another kind
stat::number_of_executed_units: 3947900
stat::average_exec_per_sec:     85000
stat::new_units_added:          11060
stat::slowest_unit_time_sec:    2
stat::peak_rss_mb:              33
";

    #[test]
    fn what_libfuzzer_prints_is_read() {
        assert_eq!(
            read_log(CLEAN),
            Stats {
                runs: Some(3_947_900),
                per_second: Some(85_000),
                coverage_start: Some(998),
                coverage_end: Some(1569),
                slowest_seconds: Some(2),
                peak_mb: Some(33),
            }
        );
        // A run that was ended has no lines of statistics.
        let cut: String = CLEAN
            .lines()
            .take(5)
            .map(|line| format!("{line}\n"))
            .collect();
        assert_eq!(
            read_log(&cut),
            Stats {
                runs: Some(3_947_856),
                per_second: Some(85_822),
                coverage_start: Some(998),
                coverage_end: Some(1569),
                slowest_seconds: None,
                peak_mb: Some(31),
            }
        );
        assert_eq!(read_log("nothing"), Stats::default());
    }

    #[cfg(unix)]
    fn script(text: &str) -> (Option<bool>, String) {
        // Reached only when something is wrong.
        script_within(text, Duration::from_secs(60))
    }

    #[cfg(unix)]
    fn script_within(text: &str, limit: Duration) -> (Option<bool>, String) {
        let folder = tempfile::tempdir().expect("a folder");
        let mut command = guarded(Path::new("sh"));
        command.arg("-c").arg(text);
        let ran = run_one(command, &folder.path().join("log"), limit);
        ran.expect("it starts")
    }

    #[cfg(unix)]
    #[test]
    fn a_run_is_clean_only_when_it_ends_well_and_tells_how_it_went() {
        let (succeeded, log) = script(&format!("cat >&2 <<'END'\n{CLEAN}END"));
        assert_eq!(judge(succeeded, &log), Outcome::Clean);
        let (succeeded, log) = script("exit 0");
        assert_eq!(judge(succeeded, &log), Outcome::DidNotRun);
        let (succeeded, log) = script("echo broken >&2; exit 1");
        assert_eq!(judge(succeeded, &log), Outcome::DidNotRun);
    }

    #[cfg(unix)]
    #[test]
    fn a_find_is_named_with_its_input() {
        for (error, what) in [
            ("deadly signal", "crash"),
            ("timeout after 11 seconds", "timeout"),
            (
                "out-of-memory (used: 2100Mb; limit: 2048Mb)",
                "out of memory",
            ),
        ] {
            let (succeeded, log) = script(&format!(
                "echo '==7== ERROR: libFuzzer: {error}' >&2; \
                 echo 'artifact_prefix=x; Test unit written to fuzz/artifacts/scan/crash-0a' >&2; \
                 exit 77"
            ));
            assert_eq!(
                judge(succeeded, &log),
                Outcome::Find {
                    what,
                    input: Some("fuzz/artifacts/scan/crash-0a".to_owned()),
                }
            );
        }
        // A slow input is written too, and is not the find.
        let log = "Test unit written to a/crash-1\nTest unit written to a/slow-unit-2\n\
                   ==1== ERROR: libFuzzer: deadly signal\n";
        assert_eq!(
            judge(Some(false), log),
            Outcome::Find {
                what: "crash",
                input: Some("a/crash-1".to_owned()),
            }
        );
        assert_eq!(
            reproduce(&TARGETS[0], "fuzz/artifacts/scan/crash-0a"),
            "cargo +nightly-2026-12-26 fuzz run --sanitizer none scan fuzz/artifacts/scan/crash-0a \
             -- -timeout=10 -rss_limit_mb=2048"
        );
    }

    /// Whether the process of this number ends within a minute.
    #[cfg(unix)]
    fn ends(process: &str) -> bool {
        (0..1_200).any(|_| {
            let there = output(Command::new("sh").args(["-c", &format!("kill -0 {process}")]));
            thread::sleep(Duration::from_millis(50));
            there.is_none()
        })
    }

    #[cfg(unix)]
    #[test]
    fn a_fuzzer_that_hangs_is_ended() {
        let (succeeded, log) = script_within("echo $$ >&2; exec sleep 600", Duration::from_secs(3));
        assert_eq!(succeeded, None);
        assert_eq!(judge(succeeded, &log), Outcome::Hung);
        assert!(ends(log.lines().next().expect("its number")), "{log}");
    }

    /// The system closes the pipe of a command that is stopped, as is done here by hand.
    #[cfg(unix)]
    #[test]
    fn a_fuzzer_does_not_go_on_without_its_command() {
        use std::io::{BufRead as _, BufReader};
        let mut command = guarded(Path::new("sh"));
        command.args(["-c", "echo $$; exec sleep 600"]);
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut shell = command.spawn().expect("it starts");
        let mut number = String::new();
        BufReader::new(shell.stdout.take().expect("piped"))
            .read_line(&mut number)
            .expect("it says its number");
        let number = number.trim();
        assert!(!number.is_empty() && !ends_at_once(number), "it runs");
        drop(shell.stdin.take());
        let ended = ends(number);
        if !ended {
            let _ = Command::new("sh")
                .args(["-c", &format!("kill -KILL {number}")])
                .status();
        }
        let _ = shell.wait();
        assert!(ended, "the fuzzer goes on");
    }

    #[cfg(unix)]
    fn ends_at_once(process: &str) -> bool {
        output(Command::new("sh").args(["-c", &format!("kill -0 {process}")])).is_none()
    }

    /// Runs `fuzz_one` with a shell script in the place of the program of `scan`.
    #[cfg(unix)]
    fn one_scan(text: &str) -> Done {
        let folder = tempfile::tempdir().expect("a folder");
        // Written by a shell: a program that this process still has open cannot be run.
        let status = Command::new("sh")
            .args([
                "-c",
                "printf '#!/bin/sh\\n%s\\n' \"$1\" > scan && chmod +x scan",
                "sh",
            ])
            .arg(text)
            .current_dir(folder.path())
            .status();
        assert!(status.expect("it starts").success());
        fuzz_one(&TARGETS[0], folder.path(), folder.path(), 1)
    }

    #[cfg(unix)]
    #[test]
    fn what_a_target_writes_goes_with_it() {
        let folder = tempfile::tempdir().expect("a folder");
        let told = folder.path().join("told");
        let script = "echo x > \"$TMPDIR/left\" && echo \"$TMPDIR\" > ";
        one_scan(&format!("{script}'{}'", told.display()));
        let room = fs::read_to_string(&told).expect("the target has written there");
        let room = Path::new(room.trim());
        assert!(room.is_absolute() && !room.exists(), "{}", room.display());
    }

    #[cfg(unix)]
    #[test]
    fn a_find_makes_the_run_fail() {
        let clean = one_scan("echo 'stat::number_of_executed_units: 5' >&2");
        assert!(
            clean.is_clean && clean.row.ends_with("| no find |"),
            "{}",
            clean.row
        );
        let find = one_scan("echo '==1== ERROR: libFuzzer: deadly signal' >&2; exit 77");
        assert!(
            !find.is_clean && find.row.ends_with("| find: crash |"),
            "{}",
            find.row
        );
        let (rows, is_clean) = verdict(vec![find, clean]);
        assert_eq!((rows.len(), is_clean), (2, false));
        assert!(verdict(Vec::new()).1);
        assert_eq!(
            [code(Ok(true)), code(Ok(false)), code(Err(String::new()))],
            [0, 1, 1]
        );
    }

    #[test]
    fn the_toolchain_of_the_repository_is_not_passed_on() {
        let command = rustup(&["cargo"]);
        let removed: Vec<_> = command
            .get_envs()
            .filter(|(_, value)| value.is_none())
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .collect();
        for name in ["CARGO", "RUSTC", "RUSTDOC", "RUSTUP_TOOLCHAIN"] {
            assert!(removed.iter().any(|found| found == name), "{removed:?}");
        }
    }

    #[test]
    fn a_program_that_is_not_there_is_named() {
        let said = succeed(&mut Command::new("no-such-program"), "it cannot be done");
        let said = said.expect_err("it is not there");
        assert!(
            said.starts_with("it cannot be done: no-such-program: "),
            "{said}"
        );
    }

    fn report_of(commit: &str, machine: &str, target: usize, result: &str) -> Report {
        let head = format!("# Fuzzing\n\n- Day: d\n- Commit: {commit}\n- Machine: {machine}\n");
        let line = row(
            &TARGETS[target],
            Duration::from_secs(3600),
            &read_log(CLEAN),
            result,
        );
        Report {
            head,
            rows: vec![(TARGETS[target].name, line)],
        }
    }

    #[test]
    fn a_row_says_how_a_target_went() {
        let report = report_of("abc", "m", 0, "no find");
        assert_eq!(
            report.rows[0].1,
            "| scan | 60.0 | 3947900 | 85000 | 998 | 1569 | 2 s | 33 MB | no find |"
        );
        let unknown = row(
            &TARGETS[1],
            Duration::from_secs(1),
            &Stats::default(),
            "hung",
        );
        assert_eq!(unknown, "| document | 0.0 | – | – | – | – | – | – | hung |");
    }

    #[test]
    fn rows_are_kept_only_for_the_same_commit_and_machine() {
        let first = report_of("abc", "m", 1, "no find").text(None);
        assert!(first.starts_with("# Fuzzing\n"));
        assert!(first.contains("| document |"));
        let both = report_of("abc", "m", 0, "no find").text(Some(&first));
        let (scan, document) = (both.find("| scan |"), both.find("| document |"));
        assert!(scan.expect("it is new") < document.expect("it is kept"));
        // A row of the same target is replaced.
        let again = report_of("abc", "m", 1, "find: crash").text(Some(&both));
        assert_eq!(again.matches("| document |").count(), 1);
        assert!(again.contains("find: crash") && again.contains("| scan |"));
        // Another commit, another machine, files that were changed, no commit.
        for (old, new) in [
            (("abc", "m"), ("abd", "m")),
            (("abc", "m"), ("abc", "n")),
            (("abc+", "m"), ("abc+", "m")),
            (("unknown", "m"), ("unknown", "m")),
        ] {
            let old = report_of(old.0, old.1, 1, "no find").text(None);
            let new = report_of(new.0, new.1, 0, "no find").text(Some(&old));
            assert!(!new.contains("| document |"), "{new}");
        }
    }

    #[test]
    fn a_row_that_did_not_run_never_replaces_one_that_did() {
        let good = report_of("abc", "m", 0, "no find").text(None);
        for commit in ["abc", "abd"] {
            let text = report_of(commit, "m", 0, "did not run").text(Some(&good));
            assert!(text.contains("| no find |"), "{text}");
            assert!(!text.contains("did not run"), "{text}");
        }
        // With nothing better, it is written down.
        let alone = report_of("abc", "m", 0, "did not run").text(None);
        assert!(alone.contains("| did not run |"));
        let again = report_of("abc", "m", 0, "no find").text(Some(&alone));
        assert!(again.contains("| no find |") && !again.contains("did not run"));
        let zero = Stats {
            slowest_seconds: Some(0),
            ..Stats::default()
        };
        let line = row(&TARGETS[0], Duration::ZERO, &zero, "no find");
        assert!(line.contains("| under 1 s |"), "{line}");
    }

    #[test]
    fn missing_tools_are_named_with_the_lines_that_install_them() {
        let toolchains = "stable-x86_64-unknown-linux-gnu (default)\n\
                          nightly-2026-12-26-x86_64-unknown-linux-gnu\n";
        assert_eq!(missing(Some(toolchains), true), None);
        for (toolchains, has_cargo_fuzz) in [
            (Some("stable-x86_64-unknown-linux-gnu\n"), true),
            (Some(toolchains), false),
            (None, false),
        ] {
            let said = missing(toolchains, has_cargo_fuzz).expect("something is missing");
            for line in [
                "rustup toolchain install nightly-2026-12-26 --profile minimal",
                "cargo install cargo-fuzz --version 0.13.2 --locked",
            ] {
                assert!(said.lines().any(|found| found.trim() == line), "{said}");
            }
        }
    }
}
