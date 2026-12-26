//! The static program for Linux has an allocator of its own. `cargo test` links
//! the tests with that of musl, so this asks the program that was built.
#![cfg(target_env = "musl")]

use std::env;
use std::process::Command;

/// What `bigjson --version` writes to the error output, with these variables and
/// no other option of the allocator.
fn errors_with(variables: &[(&str, &str)]) -> String {
    let mut program = Command::new(env!("CARGO_BIN_EXE_bigjson"));
    for (name, _) in env::vars_os() {
        // The allocator reads the names in upper and in lower case.
        if name
            .to_string_lossy()
            .to_ascii_lowercase()
            .starts_with("mimalloc_")
        {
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
