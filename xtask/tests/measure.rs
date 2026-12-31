//! `cargo xtask measure` and `cargo xtask large`, tried on small files.
//!
//! The tests with [`program`] start `target/release/bigjson` and are skipped when it is not
//! built, unless `BIGJSON_REQUIRE_PROGRAM` is set. No speed is judged here.

#[allow(dead_code, reason = "a part is enough here")]
mod support;

use std::fs;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use support::generate;

/// How long a command may take. Reached only when something is wrong.
const COMMAND_TIME_MAX: Duration = Duration::from_secs(300);

/// The times that `large` accepts are for a machine that does nothing else. Here other tests run
/// beside it, on machines that are ten times slower: its limits are so many times as long. That
/// they are looked at is seen by [`every_look_of_the_large_job_can_fail`].
const MORE_TIME: [&str; 2] = ["--time", "20"];

/// The steps of `large`, in their order.
const STEPS: [&str; 17] = [
    "make the file",
    "open and jump",
    "wait for the index",
    "count what the generator knows",
    "scroll while counting",
    "cancel a count",
    "find the last line",
    "export matches",
    "export with a query",
    "a session with field indexes",
    "50 stages, killed",
    SAVES[0],
    SAVES[1],
    SAVES[2],
    WITHOUT_ROOM,
    "a document",
    "long records",
];

/// The steps that save. bigjson does not save in place on Windows, so they are left out there.
const SAVES: [&str; 4] = [
    "change one value and save",
    "save a bulk change",
    "save it again, killed five times",
    WITHOUT_ROOM,
];

/// Only root can have the small disk that it needs.
const WITHOUT_ROOM: &str = "save on a disk without room";

struct Ended {
    status: ExitStatus,
    out: String,
    problems: String,
}

impl Ended {
    fn code(&self) -> Option<i32> {
        self.status.code()
    }
}

/// Runs `xtask` in `folder`. When it does not end, it is killed with all that it has
/// started, and the test fails.
fn xtask(folder: &Path, args: &[&str]) -> Ended {
    let mut command = Command::new(env!("CARGO_BIN_EXE_xtask"));
    command
        .args(args)
        .current_dir(folder)
        .env_remove("CARGO_TARGET_DIR")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let child: Child = command.spawn().expect("xtask starts");
    let id = child.id();
    let (sender, ended) = channel();
    thread::spawn(move || sender.send(child.wait_with_output()));
    let Ok(output) = ended.recv_timeout(COMMAND_TIME_MAX) else {
        kill_all(id);
        panic!("xtask {args:?} did not end within {COMMAND_TIME_MAX:?}");
    };
    let output = output.expect("its output can be read");
    // The program that it measured has ended, also when something was wrong. `kill -0` finds
    // whoever is left in the group.
    let left = Command::new("sh")
        .args(["-c", &format!("kill -s 0 -- -{id} 2>/dev/null")])
        .status();
    if cfg!(unix) {
        assert!(!left.expect("sh runs").success(), "a program goes on");
    }
    let text = |bytes| String::from_utf8(bytes).expect("text");
    Ended {
        status: output.status,
        out: text(output.stdout),
        problems: text(output.stderr),
    }
}

/// Kills a command that [`xtask`] has started, and the program that it measures. One that goes
/// on writes to the disk until that is full.
fn kill_all(id: u32) {
    let mut kill;
    if cfg!(windows) {
        kill = Command::new("taskkill");
        kill.args(["/pid", &id.to_string(), "/t", "/f"]);
    } else {
        kill = Command::new("sh");
        // The minus names the group: the program that is measured is in it.
        kill.args(["-c", &format!("kill -s KILL -- -{id}")]);
    }
    let _ = kill.status();
}

/// The normal build, or `None` with a line that says so.
fn program() -> Option<String> {
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap();
    let name = format!("bigjson{}", std::env::consts::EXE_SUFFIX);
    let program = target.join("release").join(name);
    if program.is_file() {
        return Some(program.to_str().unwrap().to_owned());
    }
    let how = "cargo build --release -p bigjson";
    assert!(
        std::env::var_os("BIGJSON_REQUIRE_PROGRAM").is_none(),
        "the program is not built: {how}"
    );
    eprintln!("skipped: the program is not built: {how}");
    None
}

/// A folder on a disk: the one for temporary files can be in memory.
fn folder() -> tempfile::TempDir {
    tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap()
}

/// The table that a command wrote.
fn table(folder: &Path) -> String {
    fs::read_to_string(folder.join("out/table.md")).expect("a table")
}

/// The line of a step.
fn line<'a>(table: &'a str, step: &str) -> &'a str {
    let begins = format!("| {step} |");
    let line = table.lines().find(|line| line.starts_with(&begins));
    line.unwrap_or_else(|| panic!("no line for {step:?} in\n{table}"))
}

/// Whether a step is one that saves, where there is no Save. Its line must say so.
fn has_no_save(table: &str, step: &str) -> bool {
    if !cfg!(windows) || !SAVES.contains(&step) {
        return false;
    }
    let line = line(table, step);
    let words = format!("| {step} | left out: there is no Save on Windows |");
    assert!(line.starts_with(&words), "{line}");
    assert!(!line.contains("passed"), "{line}");
    true
}

/// The names in a folder, in their order.
fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).expect("a folder").flatten();
    let mut names: Vec<_> = entries
        .map(|entry| entry.file_name().into_string().expect("text"))
        .collect();
    names.sort();
    names
}

/// Runs `large` on 60 MB in a folder with a file of somebody else.
fn large(more: &[&str]) -> Option<(tempfile::TempDir, Ended)> {
    large_of("60MB", more)
}

fn large_of(size: &str, more: &[&str]) -> Option<(tempfile::TempDir, Ended)> {
    let program = program()?;
    let folder = folder();
    fs::write(folder.path().join("mine"), "x").unwrap();
    let mut args = vec!["large", "--program", &program, "--size", size];
    args.extend(["--folder", ".", "--write", "out/table.md"]);
    args.extend(MORE_TIME);
    args.extend(more);
    let ended = xtask(folder.path(), &args);
    Some((folder, ended))
}

/// The steps that failed.
fn failed(table: &str) -> Vec<&'static str> {
    let has_failed = |step: &&str| line(table, step).contains("**failed**");
    STEPS.into_iter().filter(has_failed).collect()
}

#[test]
fn the_large_job_passes_on_a_small_file() {
    let Some((folder, ended)) = large(&[]) else {
        return;
    };
    assert_eq!(ended.code(), Some(0), "{}{}", ended.out, ended.problems);
    let table = table(folder.path());
    assert_eq!(failed(&table), [""; 0]);
    let places = STEPS.map(|step| table.find(line(&table, step)).unwrap());
    assert!(places.is_sorted(), "{table}");
    // What a small file cannot show is said, and is not called passed.
    let left_out = line(&table, "a session with field indexes");
    assert!(left_out.contains("left out"), "{left_out}");
    assert!(!left_out.contains("passed"), "{left_out}");
    let saves = SAVES.map(|step| has_no_save(&table, step));
    assert_eq!(saves, [cfg!(windows); 4]);
    // Its own folder goes, and nothing else.
    assert!(!folder.path().join("bigjson-large").exists());
    assert!(folder.path().join("mine").exists());
}

#[test]
fn a_wrong_count_fails_the_job() {
    let Some((folder, ended)) = large(&["--spoil", "count"]) else {
        return;
    };
    assert_eq!(ended.code(), Some(1), "{}{}", ended.out, ended.problems);
    // Those that compare with the generator, and no other: each step stands alone.
    let expected = ["wait for the index", "count what the generator knows"];
    assert_eq!(failed(&table(folder.path())), expected);
    // What was wrong does not leave the files behind.
    assert_eq!(names(folder.path()), ["mine", "out"]);
}

/// Every number and every state that `large` looks at, by its step. A look that was taken out
/// is missing here, and with it what would have told a wrong answer.
#[test]
fn every_look_of_the_large_job_can_fail() {
    // Fields can be indexed from 256 MiB on.
    let Some((folder, ended)) = large_of("300MB", &["--spoil", "looks"]) else {
        return;
    };
    assert_eq!(ended.code(), Some(1), "{}{}", ended.out, ended.problems);
    let table = table(folder.path());
    let looks: [(&str, &[&str]); 16] = [
        (
            "open and jump",
            &["the first window took", "half took", "the end took"],
        ),
        ("wait for the index", &["records: ", "bytes: "]),
        (
            "count what the generator knows",
            &[
                "$valid == false: ",
                "latency_ms is string: ",
                "missing(user.id): ",
            ],
        ),
        (
            "scroll while counting",
            &["a window while scrolling took", "tested records: "],
        ),
        (
            "cancel a count",
            &[
                "the count tested every record all the same",
                "the count went on after it was cancelled",
            ],
        ),
        (
            "find the last line",
            &["number of the match: ", "matches: "],
        ),
        (
            "export matches",
            &[
                "exported records: ",
                "lines of the export: ",
                "wrong lines of the export: ",
            ],
        ),
        (
            "export with a query",
            &[
                "exported records: ",
                "lines of the export: ",
                "wrong lines of the export: ",
            ],
        ),
        (
            "a session with field indexes",
            &[
                r#"an index answered level == "warn" and latency_ms > 900 without one"#,
                r#"no index had a part in level == "warn" and latency_ms > 900"#,
                "latency_ms <= 20: ",
            ],
        ),
        (
            "50 stages, killed",
            &[
                "stages: ",
                "the stage of the place is another one",
                "the anchor of the place is another one",
                "the fraction of the place is another one",
                "the stages of the place is another one",
                "the stages are others than before",
                "records of the stage: ",
                "the place leads to another record",
            ],
        ),
        (
            "change one value and save",
            &[
                "the save took",
                "records with the new value: ",
                "records of the saved file: ",
                "the file with one new value: ",
                "unfinished files, at most 0 expected",
            ],
        ),
        (
            "save a bulk change",
            &[
                "the save took",
                "records that match still after the change: ",
                "records with the new level: ",
                "records with the old level: ",
                "the file with another level: ",
                "lines with the new level: ",
                "unfinished files, at most 0 expected",
            ],
        ),
        (
            "save it again, killed five times",
            &[
                "the save took",
                "a save that was answered is not in the file",
                "the file after kill 6: it is as it should be",
                "the file after kill 6: 2", // the number of its records
                "unfinished files, at most 1 expected",
                "unfinished files, at most 0 expected",
                "the file with another level: ",
            ],
        ),
        (
            WITHOUT_ROOM,
            &[
                "the save was not refused for the room: ",
                "the file has changed without a save",
                "something was left on the small disk: ",
                "the save took",
                "changes after the refusal: ",
                "the file that was saved at last: ",
                "records changed at last: ",
            ],
        ),
        (
            "a document",
            &[
                "orders: ",
                "long notes: ",
                "the document has other members: ",
            ],
        ),
        (
            "long records",
            &[
                "long records: ",
                "the field list is empty",
                "the field list of long records took",
            ],
        ),
    ];
    for (step, faults) in looks {
        if has_no_save(&table, step) {
            continue;
        }
        let line = line(&table, step);
        if step == WITHOUT_ROOM && line.contains("left out") {
            continue;
        }
        for fault in faults {
            // As a whole look, and not as the end of another one.
            let is_there = [format!("**failed**: {fault}"), format!("; {fault}")]
                .iter()
                .any(|look| line.contains(look));
            assert!(is_there, "{step}: no look says {fault:?}:\n{line}");
        }
    }
    assert_eq!(names(folder.path()), ["mine", "out"]);
}

#[test]
fn a_passed_limit_of_memory_fails_the_job() {
    if !cfg!(target_os = "linux") {
        return; // the others do not tell the peak
    }
    let Some((folder, ended)) = large(&["--spoil", "memory"]) else {
        return;
    };
    assert_eq!(ended.code(), Some(1), "{}{}", ended.out, ended.problems);
    let table = table(folder.path());
    let all_that_ran = STEPS
        .into_iter()
        .filter(|step| *step != "make the file" && !line(&table, step).contains("left out"));
    assert_eq!(failed(&table), all_that_ran.collect::<Vec<_>>());
    let line = line(&table, "open and jump");
    assert!(line.contains("the limit is 1"), "{line}");
}

#[test]
fn a_job_without_room_does_not_begin() {
    let Some((folder, ended)) = large_of("1000000GB", &[]) else {
        return;
    };
    assert_eq!(ended.code(), Some(1));
    let words = "this needs 3500000.0 GB of free disk";
    assert!(ended.problems.contains(words), "{}", ended.problems);
    assert_eq!(ended.out, "", "nothing was begun");
    assert!(!folder.path().join("out").exists());
}

#[test]
fn a_file_without_an_error_is_no_work_for_a_bulk_change() {
    let Some((folder, ended)) = large_of("2KB", &[]) else {
        return;
    };
    assert_eq!(ended.code(), Some(1), "{}{}", ended.out, ended.problems);
    if !cfg!(windows) {
        let table = table(folder.path());
        let line = line(&table, "save a bulk change");
        assert!(line.contains("there is no error to change"), "{line}");
    }
}

/// A job that is killed cannot take its small disk away. The next one does.
#[test]
#[cfg(target_os = "linux")]
fn the_small_disk_of_a_killed_job_goes() {
    let Some(program) = program() else {
        return;
    };
    let folder = folder();
    let disk = folder.path().join("bigjson-large/small-disk");
    fs::create_dir_all(&disk).unwrap();
    let mounted = Command::new("mount")
        .args(["-t", "tmpfs", "-o", "size=1m", "none"])
        .arg(&disk)
        .stderr(Stdio::null())
        .status();
    if !mounted.is_ok_and(|status| status.success()) {
        eprintln!("skipped: this user has no small disk");
        return;
    }
    fs::write(disk.join("events.jsonl"), "{}\n").unwrap();
    let mut args = vec!["large", "--program", &program, "--size", "5MB"];
    args.extend(["--folder", ".", "--write", "out/table.md"]);
    args.extend(MORE_TIME);
    let ended = xtask(folder.path(), &args);
    let table = fs::read_to_string(folder.path().join("out/table.md"));
    let is_gone = !folder.path().join("bigjson-large").exists();
    if !is_gone {
        // So that the folder of the test can go.
        let _ = Command::new("umount").arg(&disk).status();
    }
    assert!(is_gone, "{}{}", ended.out, ended.problems);
    let table = table.expect("a table");
    assert!(line(&table, WITHOUT_ROOM).contains("passed"), "{table}");
}

#[test]
fn the_files_stay_when_that_is_asked() {
    let Some((folder, ended)) = large(&["--keep"]) else {
        return;
    };
    assert_eq!(ended.code(), Some(0), "{}{}", ended.out, ended.problems);
    let own = folder.path().join("bigjson-large");
    assert!(fs::metadata(own.join("events.jsonl")).unwrap().len() >= 60_000_000);
    // The exports, the document and the long records went with their steps: with 10 GB they
    // would take as much again.
    assert_eq!(names(&own), ["data", "events.jsonl"]);
}

#[test]
fn measure_writes_its_rows() {
    let Some(program) = program() else {
        return;
    };
    let folder = folder();
    // One of another size has the name: it is made anew.
    let files = folder.path().join("target/gen/measure");
    let events = files.join("events-20000000.jsonl");
    fs::create_dir_all(&files).unwrap();
    fs::write(&events, "{}\n").unwrap();
    let mut args = vec!["measure", "--program", &program, "--size", "20MB"];
    args.extend(["--runs", "2", "--write", "out/table.md"]);
    args.extend(["--only", "filter: two"]);
    let ended = xtask(folder.path(), &args);
    assert_eq!(ended.code(), Some(0), "{}{}", ended.out, ended.problems);
    let table = table(folder.path());
    let rows: Vec<_> = table
        .lines()
        .filter(|line| line.contains(" MB/s "))
        .collect();
    let [row] = rows[..] else {
        panic!("{table}");
    };
    assert!(row.starts_with("| A filter on two fields"), "{row}");
    assert!(row.contains("| at least 300 MB/s |"), "{row}");
    // Both runs. Whether it was fast enough does not matter to the command.
    assert!(row.contains("| 2 |"), "{row}");
    // The command that takes them again.
    assert!(table.contains("--size 20MB --runs 2 --only 'filter: two'"));
}

/// As for `large`: every look of each group of rows. Those that take the file out of memory
/// need a disk that does so.
#[test]
fn every_look_of_the_rows_can_fail() {
    if !cfg!(target_os = "linux") {
        return; // the others do not tell what was read from the disk
    }
    let Some(program) = program() else {
        return;
    };
    const READS: &str = "the file was where it should be";
    let looks: [(&str, &[&str]); 14] = [
        ("open in memory", &[READS]),
        ("jump in memory", &[READS]),
        ("jump while counting", &[READS]),
        ("scroll alone", &[READS]),
        (
            "index in memory",
            &[READS, "the index did not read all of the file"],
        ),
        (
            "index document",
            &[READS, "the index did not read all of the document"],
        ),
        (
            "filter: a pattern",
            &[READS, "a pattern and lower() matches nothing"],
        ),
        (
            "fields: ts",
            &[
                READS,
                "an index had a part in the filter",
                "the index did not answer a range of dates",
                "the index did not answer a text in it",
            ],
        ),
        (
            "session in memory",
            &[READS, "the session has no index of the file"],
        ),
        (
            "long lines of 4 to 8 MiB",
            &[READS, "the filter did not match every long record"],
        ),
        (
            "export of large outputs",
            &[
                READS,
                "the export is too short",
                "records of the export failed",
            ],
        ),
        ("save one value", &[READS, "records with the saved value: "]),
        (
            "bulk change",
            &[
                READS,
                "there is nothing to change",
                "records of the filter: ",
                "pending changes: ",
                "a record is without the new value",
                "a record is with the new value",
            ],
        ),
        ("save all of it", &[READS, "records with the saved value: "]),
    ];
    let folder = folder();
    for (group, faults) in looks {
        // Fields can be indexed from 256 MiB on.
        let mut args = vec!["measure", "--program", &program, "--size", "300MB"];
        args.extend(["--runs", "1", "--write", "out/table.md", "--spoil"]);
        args.extend(["--only", group]);
        let ended = xtask(folder.path(), &args);
        assert_eq!(ended.code(), Some(1), "{}{}", ended.out, ended.problems);
        let table = table(folder.path());
        let begins = format!("- `{group}` failed: ");
        let line = table.lines().find(|line| line.starts_with(&begins));
        let line = line.unwrap_or_else(|| panic!("{group} did not fail:\n{table}"));
        for fault in faults {
            assert!(line.contains(fault), "no look says {fault:?}: {line}");
        }
        // No row is made of it.
        assert!(!table.contains(" | 1 | "), "{table}");
        // The files of the rows stay for the next time, and nothing else does.
        for name in names(&folder.path().join("target/gen/measure")) {
            let is_made = ["events-", "orders-", "long-"]
                .iter()
                .any(|begins| name.starts_with(begins));
            assert!(is_made && !name.ends_with(".part"), "{group} left {name}");
        }
    }
}

/// Somebody ends the command, and it cannot do anything any more: `TERM` is what `kill` sends.
#[test]
#[cfg(target_os = "linux")]
fn a_command_that_is_killed_leaves_no_program() {
    let Some(program) = program() else {
        return;
    };
    // Those that run this very program, by their numbers.
    let folder = folder();
    let own = folder.path().join("bigjson");
    // Another process writes it: a file that is open for writing cannot be started, and a
    // program that another test starts at this moment would get hold of it.
    let copied = Command::new("cp").arg(&program).arg(&own).status();
    assert!(copied.unwrap().success());
    let running = || -> Vec<u32> {
        let entries = fs::read_dir("/proc").unwrap().flatten();
        let ids = entries.filter_map(|entry| entry.file_name().to_str()?.parse().ok());
        ids.filter(|id| fs::read_link(format!("/proc/{id}/exe")).is_ok_and(|exe| exe == own))
            .collect()
    };
    let wait_until = |what: &str, is_so: &dyn Fn() -> bool| {
        let begun = std::time::Instant::now();
        while !is_so() {
            if begun.elapsed() > Duration::from_secs(60) {
                for id in running() {
                    let _ = Command::new("sh")
                        .args(["-c", &format!("kill -s KILL {id}")])
                        .status();
                }
                panic!("{what} within a minute");
            }
            thread::sleep(Duration::from_millis(5));
        }
    };
    // Whether a process ignores what Ctrl+C sends: bit 2 of the mask.
    let ignores_interrupts = |id: &str| {
        let facts = fs::read_to_string(format!("/proc/{id}/status")).unwrap_or_default();
        let mask = facts.lines().find_map(|line| line.strip_prefix("SigIgn:"));
        let mask = mask.and_then(|mask| u64::from_str_radix(mask.trim(), 16).ok());
        mask.is_some_and(|mask| mask & 2 != 0)
    };
    for signal in ["TERM", "KILL"] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(["measure", "--size", "20MB", "--runs", "100"])
            .args(["--only", "filter: two", "--program"])
            .arg(&own)
            .current_dir(folder.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("xtask starts");
        wait_until("no program was started", &|| !running().is_empty());
        // The shell beside the program hears Ctrl+C, too, and must stay.
        let children = format!("/proc/{0}/task/{0}/children", command.id());
        let guards = || {
            let children = fs::read_to_string(&children).unwrap_or_default();
            let shells = children.split_whitespace().filter(|id| {
                let name = fs::read_to_string(format!("/proc/{id}/comm"));
                name.is_ok_and(|name| name == "sh\n") && ignores_interrupts(id)
            });
            shells.map(str::to_owned).collect::<Vec<_>>()
        };
        wait_until("no shell guards the program", &|| !guards().is_empty());
        for id in guards() {
            let _ = Command::new("sh")
                .args(["-c", &format!("kill -s INT {id}")])
                .status();
        }
        let status = Command::new("sh")
            .args(["-c", &format!("kill -s {signal} {}", command.id())])
            .status();
        assert!(status.unwrap().success());
        assert!(!command.wait().unwrap().success(), "{signal}: it was over");
        wait_until("the program went on", &|| running().is_empty());
    }
}

/// The memory for a change must not grow with the number of runs.
#[test]
fn one_bulk_change_is_pending_after_each_run() {
    let Some(program) = program() else {
        return;
    };
    let folder = folder();
    let mut args = vec!["measure", "--program", &program, "--size", "20MB"];
    args.extend(["--runs", "2", "--write", "out/table.md"]);
    args.extend(["--only", "bulk change"]);
    let ended = xtask(folder.path(), &args);
    // The command looks at the list of changes itself.
    assert_eq!(ended.code(), Some(0), "{}{}", ended.out, ended.problems);
    let table = table(folder.path());
    let row = table
        .lines()
        .find(|line| line.contains("each record of the change, one pending"));
    if cfg!(target_os = "linux") {
        assert!(row.expect("a row").contains("| 2 |"), "{table}");
    }
}

/// Up to twice the size of the test file, which the next run needs itself.
#[test]
fn the_copies_of_a_killed_command_go() {
    let folder = folder();
    let files = folder.path().join("target/gen/measure");
    fs::create_dir_all(&files).unwrap();
    let old = [
        ".edited.jsonl.bigjson-0123456789abcdef.tmp",
        "copied.jsonl",
        "edited.jsonl",
    ];
    for name in old.iter().chain(&["events-7.jsonl", "mine"]) {
        fs::write(files.join(name), "x").unwrap();
    }
    let program = env!("CARGO_BIN_EXE_xtask"); // it prints no link
    let args = ["measure", "--program", program, "--size", "2MB", "--only"];
    xtask(folder.path(), &[&args[..], &["fields: level"]].concat());
    assert_eq!(names(&files), ["events-7.jsonl", "mine"]);
}

#[test]
fn a_row_that_cannot_be_taken_is_named() {
    let Some(program) = program() else {
        return;
    };
    let folder = folder();
    let mut args = vec!["measure", "--program", &program, "--size", "2MB"];
    args.extend(["--write", "out/table.md", "--only", "fields: level"]);
    let ended = xtask(folder.path(), &args);
    // It is no fault, and no row is made up.
    assert_eq!(ended.code(), Some(0), "{}{}", ended.out, ended.problems);
    let table = table(folder.path());
    assert!(table.contains("`fields: level` left out: "), "{table}");
    assert!(!table.contains("Building the index"), "{table}");
}

#[test]
fn a_row_that_fails_fails_the_command() {
    let folder = folder();
    let program = env!("CARGO_BIN_EXE_xtask"); // it prints no link
    let mut args = vec!["measure", "--program", program, "--size", "2MB"];
    args.extend(["--write", "out/table.md", "--only", "open in memory"]);
    let ended = xtask(folder.path(), &args);
    assert_eq!(ended.code(), Some(1), "{}{}", ended.out, ended.problems);
    // It is named all the same.
    let table = table(folder.path());
    assert!(table.contains("`open in memory` failed: "), "{table}");
}

#[test]
#[cfg(target_os = "linux")]
fn saves_without_room_for_the_copies_are_left_out() {
    let Some(program) = program() else {
        return;
    };
    let folder = folder();
    let mounted = Command::new("mount")
        .args(["-t", "tmpfs", "-o", "size=30m", "none"])
        .arg(folder.path())
        .stderr(Stdio::null())
        .status();
    if !mounted.is_ok_and(|status| status.success()) {
        eprintln!("skipped: this user has no small disk");
        return;
    }
    let mut args = vec!["measure", "--program", &program, "--size", "20MB"];
    args.extend(["--write", "out/table.md", "--only", "save one"]);
    let ended = xtask(folder.path(), &args);
    let table = fs::read_to_string(folder.path().join("out/table.md"));
    let _ = Command::new("umount").arg(folder.path()).status();
    let words = "`save one value` left out: the copies need 0.0 GB";
    assert!(table.expect("a table").contains(words), "{}", ended.out);
    assert_eq!(ended.code(), Some(0));
}

#[test]
fn a_word_that_no_group_has_is_refused() {
    let folder = folder();
    let program = env!("CARGO_BIN_EXE_xtask"); // any file: it is not started
    let args = ["measure", "--program", program, "--only", "nothing at all"];
    let ended = xtask(folder.path(), &args);
    assert_eq!(ended.code(), Some(1));
    assert!(ended.problems.contains("jump cold"), "{}", ended.problems);
}

#[test]
fn the_normal_build_is_not_taken_in_silence() {
    let folder = folder();
    // It is there, and the shipped one is not.
    fs::create_dir_all(folder.path().join("target/release")).unwrap();
    fs::write(folder.path().join("target/release/bigjson"), "x").unwrap();
    for command in ["measure", "large"] {
        let ended = xtask(folder.path(), &[command, "--size", "1MB"]);
        assert_eq!(ended.code(), Some(1), "{command}");
        let how = "cargo build --release -p bigjson --target x86_64-unknown-linux-musl";
        assert!(ended.problems.contains(how), "{}", ended.problems);
        assert_eq!(ended.out, "", "{command}: nothing was begun");
    }
}

/// FNV-1a, to compare files that are too long to keep here.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

/// The numbers and the hashes are those of `gen` before `large` had a use for it.
/// `recipe.rs` compares the first records with the fixtures.
#[test]
fn gen_writes_what_it_wrote() {
    let by_records = ["--records", "5000"];
    let by_size = ["--size", "200KB", "--seed", "7"];
    let check = |dataset: &str, args: &[&str], printed: &[&str], file_hash: u64| {
        let args = [&["--dataset", dataset], args].concat();
        let (lines, file) = generate(&args);
        assert_eq!(lines, printed, "{dataset}");
        assert_eq!(hash(&file), file_hash, "{dataset} {args:?}");
    };
    let events = [
        "path: file",
        "bytes: 1699197",
        "records: 5000",
        "broken: 4",
        "missing-user-id: 50",
        "bad-email: 22",
        "latency-as-text: 21",
    ];
    check("events", &by_records, &events, 0x4128_b821_32e8_729d);
    let events = [
        "path: file",
        "bytes: 200040",
        "records: 593",
        "broken: 0",
        "missing-user-id: 6",
        "bad-email: 3",
        "latency-as-text: 1",
    ];
    check("events", &by_size, &events, 0x3ef6_fb61_f6ab_0896);
    let orders = [
        "path: file",
        "bytes: 2313956",
        "records: 5000",
        "broken: 0",
        "long-notes: 13",
    ];
    check("orders", &by_records, &orders, 0xac26_769e_e9c9_e58a);
    let orders = [
        "path: file",
        "bytes: 200129",
        "records: 438",
        "broken: 0",
        "long-notes: 2",
    ];
    check("orders", &by_size, &orders, 0xeeb7_d8bf_f77e_c47a);
    let users = ["path: file", "bytes: 1136229", "records: 5000", "broken: 0"];
    check("users", &by_records, &users, 0x460f_1604_9497_5bba);
    let clicks = ["path: file", "bytes: 673168", "records: 5000", "broken: 0"];
    check("clickstream", &by_records, &clicks, 0x7b9b_6d7c_cbd4_7d76);
}
