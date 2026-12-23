//! The records are those of the recipe, `design/mockup/js/data.js`. The files
//! under `fixtures/` were written by `make-fixtures.mjs`.

mod support;

use support::{generate, order_lines};

/// The first 200 records of the recipe, and some rarer ones further on.
fn check(dataset: &str, first: &str, rare: &str) {
    let rare: Vec<(usize, &str)> = rare
        .lines()
        .map(|line| {
            let (index, record) = line.split_once('\t').unwrap();
            (index.parse().unwrap(), record)
        })
        .collect();
    let records = rare.iter().map(|(index, _)| index + 1).max().unwrap();
    let (_, file) = generate(&["--dataset", dataset, "--records", &records.to_string()]);
    assert!(file.ends_with('\n') && !file.contains('\r'));
    let got: Vec<&str> = if dataset == "orders" {
        order_lines(&file)
    } else {
        file.lines().collect()
    };
    assert_eq!(got.len(), records);

    assert_eq!(first.lines().count(), 200);
    for (index, expected) in first.lines().enumerate() {
        assert_eq!(got[index], expected, "{dataset}, record {index}");
    }
    for (index, expected) in rare {
        assert_eq!(got[index], expected, "{dataset}, record {index}");
    }
}

#[test]
fn events_are_those_of_the_recipe() {
    check(
        "events",
        include_str!("fixtures/events.jsonl"),
        include_str!("fixtures/events.rare.tsv"),
    );
}

#[test]
fn orders_are_those_of_the_recipe() {
    check(
        "orders",
        include_str!("fixtures/orders.jsonl"),
        include_str!("fixtures/orders.rare.tsv"),
    );
}

#[test]
fn users_are_those_of_the_recipe() {
    check(
        "users",
        include_str!("fixtures/users.jsonl"),
        include_str!("fixtures/users.rare.tsv"),
    );
}

#[test]
fn clicks_are_those_of_the_recipe() {
    check(
        "clickstream",
        include_str!("fixtures/clickstream.jsonl"),
        include_str!("fixtures/clickstream.rare.tsv"),
    );
}
