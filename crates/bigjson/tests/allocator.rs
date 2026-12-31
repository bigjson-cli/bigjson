//! The static program for Linux has an allocator of its own. `cargo test` links
//! the tests with that of musl, so this asks the program that was built.
#![cfg(target_env = "musl")]

use std::env;
use std::fs;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use tempfile::TempDir;

/// How long a test waits for something before it fails.
const PATIENCE: Duration = Duration::from_secs(20);

/// Stands in for the program that opens a browser. It writes whether it may have huge
/// pages, with nothing but the shell.
const OPENER: &str = r#"#!/bin/sh
while read -r name value; do
    if [ "$name" = THP_enabled: ]; then echo "$value" > "$ANSWER"; fi
done < /proc/self/status
"#;

/// What `bigjson --version` writes to the error output with these variables and no
/// other option of the allocator.
fn errors_with(variables: &[(&str, &str)]) -> String {
    let mut program = Command::new(env!("CARGO_BIN_EXE_bigjson"));
    for (name, _) in env::vars_os() {
        // The allocator reads the names in upper and in lower case.
        let lower = name.to_string_lossy().to_ascii_lowercase();
        if lower.starts_with("mimalloc_") {
            program.env_remove(name);
        }
    }
    let output = program
        .arg("--version")
        .envs(variables.iter().copied())
        .output()
        .expect("the bigjson program starts");
    assert!(output.status.success());
    String::from_utf8(output.stderr).expect("the errors are UTF-8")
}

/// That the allocator is linked says nothing: `main` sets an option of it. So this looks
/// at what the program has taken from it.
#[test]
fn the_static_program_has_an_allocator_of_its_own() {
    let errors = errors_with(&[("MIMALLOC_SHOW_STATS", "1")]);
    let peak = errors.lines().find_map(|line| {
        let (name, numbers) = line.split_once(':')?;
        let peak = numbers.split_whitespace().next()?;
        (name.trim() == "allocated").then(|| peak.parse::<f64>())
    });
    assert!(
        matches!(peak, Some(Ok(peak)) if peak > 0.0),
        "nothing was allocated with mimalloc: {errors}"
    );
}

#[test]
fn the_allocator_is_silent_unless_asked() {
    assert_eq!(errors_with(&[]), "");
}

/// With huge pages, 200 open files hold twice as much.
#[test]
fn the_allocator_asks_for_no_huge_pages() {
    let errors = errors_with(&[("MIMALLOC_VERBOSE", "1")]);
    let option = errors.lines().find(|line| line.contains("'allow_thp'"));
    let option = option.expect("mimalloc lists its options");
    assert!(option.trim_end().ends_with("'allow_thp': 0"), "{option}");
}

/// It otherwise keeps for seconds what was freed, and 200 open files then hold three
/// times as much. The environment says here that it is never given back: the program has
/// the last word.
#[test]
fn freed_memory_goes_back_at_once() {
    let never = ("MIMALLOC_PURGE_DELAY", "-1");
    let errors = errors_with(&[never, ("MIMALLOC_SHOW_STATS", "1")]);
    let line = errors
        .lines()
        .find(|line| line.trim_start().starts_with("purges "));
    let line = line.expect("mimalloc counts what it gives back");
    let count = line.split_whitespace().nth(2);
    assert_ne!(count, Some("0"), "nothing was given back: {line}");
}

/// Whether a process may have huge pages: `0` or `1`. `None` on systems that do not tell.
fn huge_pages_of(process: &str) -> Option<String> {
    let status = fs::read_to_string(Path::new("/proc").join(process).join("status")).ok()?;
    let line = status
        .lines()
        .find_map(|line| line.strip_prefix("THP_enabled:"))?;
    Some(line.trim().to_owned())
}

/// The program, ended when it is dropped.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        // It fails when the program has ended.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_until(what: &str, is_so: impl Fn() -> bool) {
    let until = Instant::now() + PATIENCE;
    while !is_so() {
        assert!(Instant::now() < until, "waited in vain for {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

/// A program that is started inherits whether it may have huge pages.
#[test]
fn a_browser_may_have_the_huge_pages_that_the_program_does_without() {
    if huge_pages_of("self").is_none() {
        eprintln!("skipped: this system does not tell who may have huge pages");
        return;
    }
    let folder = TempDir::new().expect("a temporary folder");
    let (opener, answer) = (folder.path().join("xdg-open"), folder.path().join("answer"));
    // Another process writes it: a file that is open for writing cannot be started, and a
    // program that another test starts at this moment would get hold of it.
    let written = Command::new("sh")
        .args(["-c", r#"printf %s "$1" > "$2" && chmod +x "$2""#, "sh"])
        .arg(OPENER)
        .arg(&opener)
        .status();
    assert!(written.expect("sh is there").success());
    let program = Command::new(env!("CARGO_BIN_EXE_bigjson"))
        .args(["--port", "0"])
        // No other opener can be found.
        .env("PATH", folder.path())
        .env("ANSWER", &answer)
        .env("BIGJSON_DATA_DIR", folder.path().join("data"))
        .current_dir(folder.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the bigjson program starts");
    let program = Running(program);

    let told = || fs::read_to_string(&answer).unwrap_or_default();
    wait_until("the opener", || told().ends_with('\n'));
    assert_eq!(told(), "1\n", "the browser has no huge pages");
    let id = program.0.id().to_string();
    wait_until("the program to do without huge pages again", || {
        huge_pages_of(&id).as_deref() == Some("0")
    });
}
