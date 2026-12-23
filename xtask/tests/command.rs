//! What `xtask gen` prints and writes.

mod support;

use serde_json::Value;
use support::{generate, order_lines, xtask_gen};

/// The number printed after `name: `.
fn number(printed: &[String], name: &str) -> u64 {
    let prefix = format!("{name}: ");
    let line = printed.iter().find_map(|line| line.strip_prefix(&prefix));
    line.unwrap_or_else(|| panic!("no line for {name} in {printed:?}"))
        .parse()
        .unwrap()
}

/// The names before the colons, in the order printed.
fn names(printed: &[String]) -> Vec<&str> {
    printed
        .iter()
        .map(|line| line.split_once(':').unwrap().0)
        .collect()
}

fn count(records: &[Value], test: impl Fn(&Value) -> bool) -> u64 {
    records.iter().filter(|record| test(record)).count() as u64
}

/// The records of a JSONL text that are valid JSON, and the number of others.
fn parse(file: &str) -> (Vec<Value>, u64) {
    let mut valid = Vec::new();
    let mut broken = 0;
    for line in file.lines() {
        match serde_json::from_str(line) {
            Ok(value) => valid.push(value),
            Err(_) => broken += 1,
        }
    }
    (valid, broken)
}

#[test]
fn the_numbers_of_events_are_those_of_the_file() {
    let (printed, file) = generate(&["--records", "50000"]);
    assert_eq!(
        names(&printed),
        [
            "path",
            "bytes",
            "records",
            "broken",
            "missing-user-id",
            "bad-email",
            "latency-as-text"
        ]
    );
    assert_eq!(printed[0], "path: file");
    assert_eq!(number(&printed, "bytes"), file.len() as u64);
    assert_eq!(number(&printed, "records"), file.lines().count() as u64);

    let (records, broken) = parse(&file);
    assert_eq!(number(&printed, "broken"), broken);
    let missing_id = count(&records, |r| r["user"].get("id").is_none());
    assert_eq!(number(&printed, "missing-user-id"), missing_id);
    // A good address has an "@" and, after it, a dot.
    let bad_email = count(&records, |r| {
        let email = r["user"]["email"].as_str().unwrap();
        !email
            .split_once('@')
            .is_some_and(|(_, host)| host.contains('.'))
    });
    assert_eq!(number(&printed, "bad-email"), bad_email);
    let latency_text = count(&records, |r| r["latency_ms"].is_string());
    assert_eq!(number(&printed, "latency-as-text"), latency_text);
    assert!(broken > 0 && missing_id > 0 && bad_email > 0 && latency_text > 0);
}

#[test]
fn the_numbers_of_orders_are_those_of_the_file() {
    let (printed, file) = generate(&["--dataset", "orders", "--records", "3000"]);
    assert_eq!(
        names(&printed),
        ["path", "bytes", "records", "broken", "long-notes"]
    );
    assert_eq!(number(&printed, "bytes"), file.len() as u64);
    assert_eq!(number(&printed, "records"), 3000);
    assert_eq!(number(&printed, "broken"), 0);

    let document: Value = serde_json::from_str(&file).unwrap();
    let orders = document["orders"].as_array().unwrap();
    // The longest single note has fewer than 100 characters.
    let long = count(orders, |order| {
        order["notes"]
            .as_str()
            .is_some_and(|notes| notes.len() > 200)
    });
    assert_eq!(number(&printed, "long-notes"), long);
    assert!(long > 0);
}

#[test]
fn users_and_clicks_have_no_oddities() {
    for dataset in ["users", "clickstream"] {
        let (printed, file) = generate(&["--dataset", dataset, "--records", "500"]);
        assert_eq!(names(&printed), ["path", "bytes", "records", "broken"]);
        assert_eq!(number(&printed, "records"), 500);
        assert_eq!(number(&printed, "broken"), 0);
        assert_eq!(parse(&file).1, 0);
    }
}

#[test]
fn the_document_is_shaped_like_orders_json() {
    let (_, file) = generate(&["--dataset", "orders", "--records", "3"]);
    let lines: Vec<&str> = file.lines().collect();
    assert_eq!(
        lines[..3],
        [
            r#"{"generated_at":"2026-12-20T02:15:00Z","#,
            r#""meta":{"source":"shop-db","currency":"USD","count":3,"schema_version":3},"#,
            r#""orders":["#,
        ]
    );
    assert_eq!(lines.len(), 7);
    assert_eq!(lines[6], "]}");
    assert!(
        order_lines(&file)
            .iter()
            .all(|line| line.starts_with(r#"{"id":7000"#) && line.ends_with('}'))
    );
    let document: Value = serde_json::from_str(&file).unwrap();
    assert_eq!(
        document["meta"]["count"].as_u64().unwrap(),
        document["orders"].as_array().unwrap().len() as u64
    );
}

#[test]
fn zero_records_give_an_empty_file_or_an_empty_list() {
    let (printed, file) = generate(&["--records", "0"]);
    assert_eq!(file, "");
    assert_eq!(number(&printed, "records"), 0);

    let (_, file) = generate(&["--dataset", "orders", "--records", "0"]);
    let document: Value = serde_json::from_str(&file).unwrap();
    assert_eq!(document["meta"]["count"], 0);
    assert_eq!(document["orders"], Value::Array(Vec::new()));
}

#[test]
fn the_same_options_give_the_same_bytes_and_another_seed_does_not() {
    for dataset in ["events", "orders", "users", "clickstream"] {
        let args = ["--dataset", dataset, "--records", "100"];
        let (_, first) = generate(&args);
        assert_eq!(generate(&args).1, first, "{dataset}");
        let with_seed = |seed| generate(&[&args[..], &["--seed", seed]].concat()).1;
        assert_eq!(with_seed("0"), first, "{dataset}");
        assert_ne!(with_seed("1"), first, "{dataset}");
        assert_eq!(with_seed("1"), with_seed("1"), "{dataset}");
    }
}

#[test]
fn the_default_path_is_under_target_gen() {
    let folder = tempfile::tempdir().unwrap();
    for (dataset, path) in [
        ("events", "target/gen/events.jsonl"),
        ("orders", "target/gen/orders.json"),
        ("users", "target/gen/users.jsonl"),
        ("clickstream", "target/gen/clickstream.jsonl"),
    ] {
        let output = xtask_gen(folder.path(), &["--dataset", dataset, "--records", "1"]);
        assert!(output.status.success());
        let printed = String::from_utf8(output.stdout).unwrap();
        assert!(printed.starts_with(&format!("path: {path}\n")), "{printed}");
        assert!(folder.path().join(path).is_file());
    }
}

#[test]
fn a_file_that_cannot_be_written_exits_with_1() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("plain"), "").unwrap();
    // "plain" is a file, so there can be no folder of that name.
    let output = xtask_gen(folder.path(), &["--records", "1", "--out", "plain/file"]);
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8(output.stderr).unwrap();
    assert!(
        message.starts_with("cannot write plain/file: "),
        "{message}"
    );
    assert!(output.stdout.is_empty());
}

#[test]
fn wrong_options_exit_with_2() {
    let folder = tempfile::tempdir().unwrap();
    for args in [
        &[][..],
        &["--records", "many"],
        &["--records", "1", "--dataset", "nothing"],
    ] {
        let output = xtask_gen(folder.path(), args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
    }
}
