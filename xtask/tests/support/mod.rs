//! Runs `xtask gen` for the tests in this folder.

use std::path::Path;
use std::process::{Command, Output};

/// Runs `xtask gen` with `args`, with `folder` as the current folder.
pub fn xtask_gen(folder: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("gen")
        .args(args)
        .current_dir(folder)
        .output()
        .expect("xtask starts")
}

/// Writes a file with `args` into a new folder. Returns the lines that the
/// command printed and the text of the file.
pub fn generate(args: &[&str]) -> (Vec<String>, String) {
    let folder = tempfile::tempdir().unwrap();
    let mut args = args.to_vec();
    args.extend(["--out", "file"]);
    let output = xtask_gen(folder.path(), &args);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let printed = String::from_utf8(output.stdout).unwrap();
    let file = std::fs::read_to_string(folder.path().join("file")).unwrap();
    (printed.lines().map(str::to_owned).collect(), file)
}

/// The order lines of a generated `orders` document, without the commas.
pub fn order_lines(document: &str) -> Vec<&str> {
    document
        .lines()
        .skip_while(|line| *line != "\"orders\":[")
        .skip(1)
        .take_while(|line| *line != "]}")
        .map(|line| line.strip_suffix(',').unwrap_or(line))
        .collect()
}
