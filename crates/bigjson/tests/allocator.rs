//! The static program for Linux has an allocator of its own. `cargo test` links
//! the tests with that of musl, so this asks the program that was built.
#![cfg(target_env = "musl")]

use std::env;
use std::process::Command;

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

#[test]
fn the_static_program_has_an_allocator_of_its_own() {
    let errors = errors_with(&[("MIMALLOC_VERBOSE", "1")]);
    assert!(
        errors.lines().any(|line| line.starts_with("mimalloc:")),
        "mimalloc says nothing: {errors:?}"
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
