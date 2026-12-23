//! `--size`: whole records are added until the file is at least that large.

mod support;

use serde_json::Value;
use support::{generate, order_lines, xtask_gen};

/// The bytes of a JSONL file made with `--size size`.
fn jsonl(size: &str) -> String {
    generate(&["--dataset", "users", "--size", size]).1
}

/// The file without its last line.
fn without_last(file: &str) -> usize {
    file.len() - (file.lines().last().unwrap().len() + 1)
}

#[test]
fn the_file_stops_at_the_first_record_that_reaches_the_size() {
    for (size, bytes) in [
        ("100KB", 100_000),
        ("100KiB", 102_400),
        ("1MB", 1_000_000),
        ("1MiB", 1_048_576),
        ("0.5MB", 500_000),
    ] {
        let file = jsonl(size);
        assert!(file.len() >= bytes, "{size}: {}", file.len());
        assert!(without_last(&file) < bytes, "{size}: {}", file.len());
    }
}

#[test]
fn a_size_at_the_end_of_a_record_takes_that_record_and_no_more() {
    let three = generate(&["--dataset", "users", "--records", "3"]).1;
    let exactly = format!("{}KB", three.len() as f64 / 1000.0);
    assert_eq!(jsonl(&exactly), three);
    let one_more = format!("{}KB", (three.len() + 1) as f64 / 1000.0);
    assert_eq!(jsonl(&one_more).lines().count(), 4);
}

#[test]
fn a_size_of_zero_gives_no_record_and_a_small_size_gives_one() {
    assert_eq!(jsonl("0KB"), "");
    assert_eq!(jsonl("0.001KB").lines().count(), 1);

    let (printed, document) = generate(&["--dataset", "orders", "--size", "0GiB"]);
    assert_eq!(printed[2], "records: 0");
    let document: Value = serde_json::from_str(&document).unwrap();
    assert_eq!(document["meta"]["count"], 0);
}

#[test]
fn the_size_of_a_document_counts_the_whole_file() {
    let document = |args: &[&str]| generate(&[&["--dataset", "orders"], args].concat()).1;
    // The empty document is already larger than these.
    assert_eq!(
        document(&["--size", "0.001KB"]),
        document(&["--records", "0"])
    );

    let file = document(&["--size", "100KB"]);
    let orders = order_lines(&file).len();
    assert!(file.len() >= 100_000);
    assert_eq!(file, document(&["--records", &orders.to_string()]));
    let one_less = document(&["--records", &(orders - 1).to_string()]);
    assert!(one_less.len() < 100_000);
    let parsed: Value = serde_json::from_str(&file).unwrap();
    assert_eq!(parsed["meta"]["count"].as_u64(), Some(orders as u64));
}

#[test]
fn exactly_one_of_size_and_records_with_a_known_unit() {
    let folder = tempfile::tempdir().unwrap();
    for args in [
        &[][..],
        &["--size", "1MB", "--records", "1"],
        &["--size", "1000"],
        &["--size", "1B"],
        &["--size", "1kb"],
        &["--size", "1TB"],
        &["--size", "MB"],
        &["--size", "1 MB"],
        &["--size", "1.MB"],
        &["--size", ".5MB"],
        &["--size", "-1MB"],
        &["--size", "1.0000000001GB"],
        &["--size", "99999999999999999999KB"],
        &["--size", "99999999999GB"],
    ] {
        let output = xtask_gen(folder.path(), args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn the_help_says_what_size_means() {
    let folder = tempfile::tempdir().unwrap();
    let output = xtask_gen(folder.path(), &["--help"]);
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(
        help.contains("until the file is at least this large"),
        "{help}"
    );
}
