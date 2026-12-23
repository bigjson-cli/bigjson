//! Views, windows and records (design spec, section 6, "How much of a record is
//! sent", and section 12, "Rules for windows").

mod support;

use std::fs::{self, OpenOptions};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bigjson::server::testing::{Gate, Hooks};
use bigjson_core::limits::{CACHED_INDEX_MIN_FILE_BYTES, COPY_MAX_BYTES, MIB};
use bigjson_core::profile::Profile;
use serde_json::{Value, json};
use support::server::{Place, Server, numbered_lines};
use support::tab::{Tab, each, window};

/// 1 MiB as a length in memory.
const MIB_LENGTH: usize = MIB as usize;

/// A server, a tab, the file and a view on it.
fn shown(name: &str, content: impl AsRef<[u8]>) -> (Server, Tab, Value, Value) {
    shown_with(name, content, Hooks::default())
}

fn shown_with(name: &str, content: impl AsRef<[u8]>, hooks: Hooks) -> (Server, Tab, Value, Value) {
    let hooks = Hooks {
        // These tests need no package 1c.
        profile: Some(Arc::new(|_, _| Ok(Profile::default()))),
        ..hooks
    };
    let server = Place::new().start_with(&[], hooks);
    let path = server.write(name, content);
    let mut tab = server.tab();
    let file = tab.open(&path);
    let view = tab.view(&file);
    (server, tab, file, view)
}

/// The same with an index that waits for the gate.
fn held(name: &str, content: impl AsRef<[u8]>) -> (Gate, Server, Tab, Value, Value) {
    let gate = Gate::new();
    let hooks = Hooks {
        index_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let (server, tab, file, view) = shown_with(name, content, hooks);
    (gate, server, tab, file, view)
}

/// `{"n": …}` of each record.
fn numbers(answer: &Value) -> Vec<u64> {
    let texts = each(answer, "text");
    let number = |text: &Value| {
        let record: Value = serde_json::from_str(text.as_str()?).ok()?;
        record["n"].as_u64()
    };
    texts.iter().map(|text| number(text).expect("n")).collect()
}

fn start() -> Value {
    json!({ "fraction": 0 })
}

#[test]
fn a_window_in_both_directions() {
    let (_server, mut tab, file, view) = shown("a.jsonl", numbered_lines(500));
    tab.indexed(&file);
    assert_eq!((&view["kind"], &view["start"]), (&json!("list"), &json!(0)));
    let down = tab.window(&view, json!({ "number": 300 }), 1, 200);
    assert_eq!(numbers(&down), (300..500).collect::<Vec<_>>());
    assert_eq!((&down["end"], &down["rev"]), (&Value::Null, &json!(0)));
    assert_eq!(down["checked"], 0);
    let up = tab.window(&view, json!({ "number": 300 }), -1, 200);
    assert_eq!(numbers(&up), (101..=300).collect::<Vec<_>>());
    assert_eq!(up["end"], Value::Null);
    assert_eq!(each(&up, "number"), (101..=300).collect::<Vec<_>>());
    // From an id on.
    let id = up["records"][0]["id"].clone();
    let up = tab.window(&view, json!({ "id": id }), -1, 200);
    assert_eq!(numbers(&up), (1..=101).collect::<Vec<_>>());
    assert_eq!(up["end"], "end");
    let nobody = window(&view, json!({ "id": "1" }), 1, 1);
    assert_eq!(tab.refused("view.window", nobody), "bad_id");
    for id in ["", "0+1", "start+1", "-1", "x"] {
        let fields = window(&view, json!({ "id": id }), 1, 1);
        assert_eq!(tab.refused("view.window", fields), "bad_id");
    }
}

#[test]
fn the_end_is_said_with_the_last_record() {
    let (_server, mut tab, file, view) = shown("a.jsonl", numbered_lines(50));
    tab.indexed(&file);
    let last = tab.window(&view, json!({ "number": 41 }), 1, 10);
    assert_eq!(numbers(&last), (41..=50).collect::<Vec<_>>());
    assert_eq!(last["end"], "end");
    assert_eq!(last.get("syntaxError"), None);
    // A view that is opened now knows everything at once.
    let view = tab.view(&file);
    let size = numbered_lines(50).len();
    assert_eq!((&view["records"], &view["end"]), (&json!(50), &json!(size)));
}

#[test]
fn the_count_is_lowered() {
    let (_server, mut tab, _file, view) = shown("a.jsonl", numbered_lines(500));
    let most = tab.window(&view, start(), 1, 1_000);
    assert_eq!(numbers(&most), (1..=200).collect::<Vec<_>>());
    let none = tab.window(&view, start(), 1, 0);
    assert_eq!((&none["records"], &none["end"]), (&json!([]), &Value::Null));
}

#[test]
fn numbers_and_fractions_are_clamped() {
    // All lines have the same length, so the middle is the start of line 51.
    let lines: String = (1..=100).map(|n| format!("{{\"n\": {n:3}}}\n")).collect();
    let (_server, mut tab, file, view) = shown("a.jsonl", lines);
    tab.indexed(&file);
    for (from, first) in [
        (json!({ "number": 0 }), 1),
        (json!({ "number": 9_999 }), 100),
        (json!({ "fraction": -1 }), 1),
        (json!({ "fraction": 0.5 }), 51),
        (json!({ "fraction": 0.501 }), 52),
        (json!({ "fraction": 2 }), 100),
    ] {
        let answer = tab.window(&view, from.clone(), 1, 1);
        assert_eq!(numbers(&answer), [first], "{from}");
    }
}

#[test]
fn not_inclusive_leaves_the_record_out() {
    let (_server, mut tab, file, view) = shown("a.jsonl", numbered_lines(9));
    tab.indexed(&file);
    // Lines of eight bytes: the fifth starts at 32 of 72.
    for from in [
        json!({ "id": "32" }),
        json!({ "number": 5 }),
        json!({ "fraction": 0.4 }),
    ] {
        for (dir, neighbour) in [(1, 6), (-1, 4)] {
            let mut fields = window(&view, from.clone(), dir, 1);
            fields["inclusive"] = false.into();
            let answer = tab.ask("view.window", fields);
            assert_eq!(numbers(&answer), [neighbour], "{from}");
        }
    }
}

#[test]
fn four_mib_of_text_at_most() {
    let line = |n: u8| format!("\"{n}{}\"\n", "x".repeat(MIB_LENGTH - 3));
    let lines: String = (0..9).map(line).collect();
    let (_server, mut tab, _file, view) = shown("a.jsonl", lines);
    let mut fields = window(&view, start(), 1, 9);
    fields["whole"] = true.into();
    let answer = tab.ask("view.window", fields);
    assert_eq!(each(&answer, "bytes"), vec![json!(MIB_LENGTH); 4]);
    assert_eq!(answer["end"], Value::Null);
    let text = answer["records"][3]["text"].as_str().expect("a text");
    assert!(text.starts_with("\"3") && text.len() == MIB_LENGTH);
    // Backwards the four nearest are sent, in file order.
    let mut fields = window(&view, json!({ "fraction": 1 }), -1, 9);
    fields["whole"] = true.into();
    let answer = tab.ask("view.window", fields);
    let first = answer["records"][0]["text"].as_str().expect("a text");
    assert!(first.starts_with("\"5"), "{}", &first[..9]);
    assert_eq!(answer["records"].as_array().expect("a list").len(), 4);
}

#[test]
fn a_large_line_is_not_checked() {
    let line = format!("[\"{}\"", "x".repeat(2 * MIB_LENGTH));
    let (_server, mut tab, _file, view) = shown("a.jsonl", &line);
    let answer = tab.window(&view, start(), 1, 1);
    let record = &answer["records"][0];
    assert_eq!(
        (&record["valid"], &record["cut"]),
        (&Value::Null, &json!(true))
    );
    assert_eq!(record["bytes"], line.len());
    assert_eq!(record.get("reason"), None);
}

#[test]
fn a_broken_line_has_its_reason() {
    let (_server, mut tab, _file, view) = shown("a.jsonl", b"{\"a\":\n\n\"\xff\"\n1\n");
    let answer = tab.window(&view, start(), 1, 9);
    assert_eq!(
        each(&answer, "reason"),
        [
            json!("the value is not complete"),
            json!("empty line"),
            json!("not valid UTF-8"),
            Value::Null,
        ]
    );
    assert_eq!(each(&answer, "valid"), [false, false, false, true]);
    assert_eq!(each(&answer, "text"), ["{\"a\":", "", "\"\u{fffd}\"", "1"]);
}

#[test]
fn a_number_waits_for_the_index() {
    let (gate, _server, mut tab, _file, view) = held("a.jsonl", numbered_lines(1_000));
    let id = tab.send("view.window", window(&view, json!({ "number": 900 }), 1, 1));
    let first = tab.answer(id);
    assert_eq!(
        (&first["records"], &first["end"]),
        (&json!([]), &json!("pending"))
    );
    gate.open();
    let late = tab.event("view.records");
    assert_eq!((&late["re"], &late["view"]), (&json!(id), &view["id"]));
    assert_eq!((numbers(&late), &late["end"]), (vec![900], &Value::Null));
}

/// A file of the smallest size whose index is saved. Its first and last 64 KiB,
/// which the identity covers, are always the same: lines of 64 bytes. Between
/// them the lines have `length` bytes.
fn saved_file(length: usize) -> Vec<u8> {
    let end = [&[b'1'; 63][..], b"\n"].concat().repeat(1024);
    let size = usize::try_from(CACHED_INDEX_MIN_FILE_BYTES).expect("it fits");
    let line = [&vec![b'2'; length - 1][..], b"\n"].concat();
    let mut middle = line.repeat(size / length);
    middle.truncate(size - 2 * end.len());
    *middle.last_mut().expect("it is not empty") = b'\n';
    [&end[..], &middle, &end].concat()
}

/// Replaces the text of a file so that its identity stays the same.
fn replace_unnoticed(server: &Place, content: &[u8]) {
    let path = server.path("a.jsonl");
    let time = fs::metadata(&path).and_then(|facts| facts.modified());
    let time = time.expect("the time of the file");
    fs::write(&path, content).expect("it is written");
    let file = OpenOptions::new().write(true).open(&path);
    let file = file.expect("the file is there");
    file.set_modified(time).expect("the time is set");
}

#[test]
fn a_saved_index_that_does_not_fit_is_built_again() {
    let hooks = || Hooks {
        profile: Some(Arc::new(|_, _| Ok(Profile::default()))),
        no_watcher: true,
        ..Hooks::default()
    };
    let lines_of = |content: &[u8]| content.iter().filter(|&&byte| byte == b'\n').count();
    let (short, long) = (saved_file(64), saved_file(1_000));
    let (many, few) = (lines_of(&short), lines_of(&long));
    assert!(few < many);

    let place = Place::new();
    place.write("a.jsonl", &short);
    let server = place.start_with(&[], hooks());
    let mut tab = server.tab();
    let file = tab.open("a.jsonl");
    // It is saved before its end is told.
    assert_eq!(tab.indexed(&file)["records"], many);

    // A question by number: the count goes down.
    let place = server.stop();
    replace_unnoticed(&place, &long);
    let server = place.start_with(&[], hooks());
    let mut tab = server.tab();
    let file = tab.open("a.jsonl");
    assert_eq!(file["records"], many, "the saved index is used");
    assert_eq!(tab.indexed(&file)["records"], many);
    let view = tab.view(&file);
    let id = tab.send(
        "view.window",
        window(&view, json!({ "number": 100_000 }), 1, 1),
    );
    let first = tab.answer(id);
    assert_eq!(
        (&first["records"], &first["end"]),
        (&json!([]), &json!("pending"))
    );
    let late = tab.event("view.records");
    // 1,024 lines of 64 bytes, and then lines of 1,000.
    let at = 1024 * 64 + (100_000 - 1024 - 1) * 1_000;
    assert_eq!(
        (each(&late, "number"), each(&late, "at")),
        (vec![json!(100_000)], vec![json!(at)])
    );
    assert_eq!(tab.indexed(&file)["records"], few);
    tab.next_that("a list with the new count", |message| {
        message["ev"] == "files.updated" && message["files"][0]["records"] == few
    });

    // A record that is opened shows it, too.
    let place = server.stop();
    replace_unnoticed(&place, &short);
    let server = place.start_with(&[], hooks());
    let mut tab = server.tab();
    let file = tab.open("a.jsonl");
    assert_eq!(file["records"], few, "the saved index is used");
    assert_eq!(tab.indexed(&file)["records"], few);
    let id = (64 * 1_000_000_u64).to_string();
    let fields = json!({ "file": file["id"], "container": [], "record": id });
    assert_eq!(tab.ask("record.get", fields)["bytes"], 63);
    assert_eq!(tab.indexed(&file)["records"], many);
}

#[test]
fn a_waiting_window_can_be_cancelled() {
    let (gate, _server, mut tab, _file, view) = held("a.jsonl", numbered_lines(1_000));
    let id = tab.send("view.window", window(&view, json!({ "number": 900 }), 1, 1));
    assert_eq!(tab.answer(id)["end"], "pending");
    // One that has ended or was never there is no error.
    for target in [id, id, 12_345] {
        tab.ask("cancel", json!({ "target": target }));
    }
    let error = tab.event("error");
    assert_eq!(
        (&error["re"], &error["code"]),
        (&json!(id), &json!("cancelled"))
    );
    // One whose view is closed ends, too.
    let id = tab.send("view.window", window(&view, json!({ "number": 900 }), 1, 1));
    assert_eq!(tab.answer(id)["end"], "pending");
    tab.ask("view.close", json!({ "view": view["id"] }));
    assert_eq!(tab.answer(id)["code"], "not_open");
    gate.open();
    tab.listen(Duration::from_millis(300));
    let names = tab.names();
    assert!(!names.contains(&"\"view.records\"".to_owned()), "{names:?}");
    assert!(!names.contains(&"\"error\"".to_owned()), "{names:?}");
}

#[test]
fn a_document_goes_on_as_it_is_read() {
    let items: Vec<String> = (1..=300).map(|n| format!("{{\"n\":{n}}}")).collect();
    let document = format!("[{}]", items.join(","));
    let (gate, _server, mut tab, _file, view) = held("a.json", document);
    assert_eq!(
        (&view["records"], &view["end"]),
        (&Value::Null, &Value::Null)
    );
    let first = tab.send("view.window", window(&view, start(), 1, 200));
    let rest = tab.send(
        "view.window",
        window(&view, json!({ "number": 250 }), 1, 200),
    );
    for id in [first, rest] {
        let answer = tab.answer(id);
        assert_eq!(answer["records"], json!([]));
        assert_eq!(answer["end"], "pending");
    }
    gate.open();
    for (id, wanted, last) in [
        (first, 1..=200, Value::Null),
        (rest, 250..=300, json!("end")),
    ] {
        let mut found = Vec::new();
        let end = loop {
            let late = tab.next_that("late records", |message| {
                message["ev"] == "view.records" && message["re"] == id
            });
            found.extend(numbers(&late));
            if late["end"] != "pending" {
                break late["end"].clone();
            }
        };
        assert_eq!((found, end), (wanted.collect(), last));
    }
}

#[test]
fn a_syntax_error_comes_with_the_end() {
    let (_server, mut tab, file, view) = shown("a.json", "[1,2,x");
    tab.indexed(&file);
    let answer = tab.window(&view, start(), 1, 9);
    assert_eq!(
        (each(&answer, "text"), &answer["end"]),
        (vec!["1".into(), "2".into()], &json!("end"))
    );
    let error = json!({ "offset": 5, "reason": "unexpected character", "context": "x" });
    assert_eq!(answer["syntaxError"], error);
    let up = tab.window(&view, json!({ "number": 2 }), -1, 9);
    assert_eq!((&up["end"], up.get("syntaxError")), (&json!("end"), None));
}

const ORDERS: &str = r#"{"meta":{"count":2},"orders":[{"id":1,"lines":[{"sku":"a"},{"sku":"b"}]},{"id":2,"lines":[]}]}"#;

#[test]
fn zoom_by_path() {
    let (_server, mut tab, file, view) = shown("a.json", ORDERS);
    tab.indexed(&file);
    assert_eq!(view["kind"], "object");
    let answer = tab.window(&view, start(), 1, 9);
    assert_eq!(each(&answer, "key"), ["meta", "orders"]);
    let id = answer["records"][1]["id"].clone();
    let path = json!([id, 0, "lines"]);
    let lines = tab.view_in(&file, path.clone());
    assert_eq!(lines["kind"], "list");
    assert_eq!(lines["start"], ORDERS.find("[{\"sku\"").expect("the list"));
    // The index of two records can be ready before the view is there.
    if lines["records"].is_null() {
        let done = tab.next_that("the end of its index", |message| {
            message["ev"] == "index.progress" && message["container"] == path
        });
        assert_eq!((&done["done"], &done["records"]), (&json!(true), &json!(2)));
        assert_eq!(done["bytes"], "[{\"sku\":\"a\"},{\"sku\":\"b\"}]".len());
    }
    let id = tab.send("view.window", window(&lines, start(), 1, 9));
    let answer = tab.answer(id);
    let answer = if answer["end"] == "pending" {
        tab.event("view.records")
    } else {
        answer
    };
    assert_eq!(each(&answer, "number"), [1, 2]);
    assert_eq!(
        each(&answer, "text"),
        ["{\"sku\":\"a\"}", "{\"sku\":\"b\"}"]
    );
}

#[test]
fn every_bad_container_path_is_gone() {
    let (_server, mut tab, file, view) = shown("a.json", ORDERS);
    tab.indexed(&file);
    let answer = tab.window(&view, start(), 1, 9);
    let id = answer["records"][1]["id"].clone();
    for path in [
        json!(["999999"]),
        json!(["2"]),
        json!(["x"]),
        json!(["1+1"]),
        json!([0]),
        json!([id, "none"]),
        json!([id, 7]),
        json!([id, 0, "id"]),
    ] {
        let fields = json!({ "file": file["id"], "container": path, "spec": null });
        assert_eq!(tab.refused("view.open", fields), "container_gone", "{path}");
        let fields = json!({ "file": file["id"], "container": path, "record": "0" });
        assert_eq!(tab.refused("record.get", fields), "container_gone");
    }
}

#[test]
fn a_view_belongs_to_its_tab() {
    let (server, mut tab, _file, view) = shown("a.jsonl", numbered_lines(3));
    let mut other = server.tab();
    let fields = window(&view, start(), 1, 1);
    assert_eq!(other.refused("view.window", fields), "not_open");
    let hint = json!({ "view": view["id"], "anchor": null });
    assert_eq!(other.refused("view.hint", hint.clone()), "not_open");
    let close = json!({ "view": view["id"] });
    assert_eq!(other.refused("view.close", close.clone()), "not_open");
    tab.ask("view.hint", hint);
    tab.ask("view.close", close);
    let fields = window(&view, start(), 1, 1);
    assert_eq!(tab.refused("view.window", fields), "not_open");
}

#[test]
fn an_opened_record_is_whole_or_an_outline() {
    let small = "s".repeat(500 * 1024 - 10);
    let half = "h".repeat(MIB_LENGTH);
    let lines = [
        format!("{{\"a\":\"{small}\"}}"),
        format!(
            "{{\"a\":[\"{half}\"],\"b\":[1,2],\"c\":[{}0]}}",
            "1,".repeat(MIB_LENGTH / 2)
        ),
        format!("\"{half}{half}\""),
        format!("[\"{half}{half}\""),
        format!("\"{}\"", "x".repeat(COPY_MAX_BYTES as usize)),
    ];
    let (_server, mut tab, file, _view) = shown("a.jsonl", lines.join("\n"));
    // The id of a line is its offset.
    let before = |at: usize| lines[..at].iter().map(|line| line.len() + 1).sum();
    let ids: Vec<usize> = (0..lines.len()).map(before).collect();
    let mut get = |record: usize, more: Value| {
        let mut fields = more;
        fields["file"] = file["id"].clone();
        fields["container"] = json!([]);
        fields["record"] = ids[record].to_string().into();
        let id = tab.send("record.get", fields);
        tab.answer(id)
    };
    let small = get(0, json!({}));
    assert!(small["text"] == lines[0].as_str());
    assert_eq!((&small["valid"], small.get("cut")), (&json!(true), None));
    assert_eq!(
        (&small["bytes"], &small["rev"]),
        (&json!(lines[0].len()), &json!(0))
    );

    let outline = get(1, json!({}));
    assert_eq!(outline["bytes"], lines[1].len());
    let parts = outline["outline"]["parts"].as_array().expect("parts");
    let stubs: Vec<_> = parts.iter().filter(|part| part.is_object()).collect();
    assert_eq!(stubs.len(), 2);
    assert_eq!(
        (&stubs[0]["path"], &stubs[0]["kind"]),
        (&json!(["a"]), &json!("array"))
    );
    assert_eq!(
        (&stubs[0]["children"], &stubs[1]["path"]),
        (&json!(1), &json!(["c"]))
    );
    let text = get(1, json!({ "path": ["a", 0] }));
    assert!(
        text["text"]
            .as_str()
            .is_some_and(|text| text.starts_with("\"hhh"))
    );
    assert_eq!(
        (&text["cut"], &text["bytes"]),
        (&json!(true), &json!(MIB_LENGTH + 2))
    );
    assert_eq!(get(1, json!({ "path": ["b"] }))["text"], "[1,2]");
    assert_eq!(get(1, json!({ "path": ["none"] }))["code"], "bad_id");

    let text = get(2, json!({}));
    assert_eq!((&text["cut"], &text["valid"]), (&json!(true), &json!(true)));
    let whole = get(2, json!({ "full": true }));
    assert!(whole["text"] == lines[2].as_str());

    let broken = get(3, json!({}));
    assert_eq!(
        (&broken["cut"], &broken["valid"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(broken["reason"], "the value is not complete");

    assert_eq!(get(4, json!({ "full": true }))["code"], "too_large");
}

#[test]
fn reading_a_record_can_be_cancelled() {
    let line = format!("[{}0]", "1,".repeat(32 * MIB_LENGTH));
    let (_server, mut tab, file, _view) = shown("a.jsonl", line);
    let begun = Instant::now();
    let fields = json!({ "file": file["id"], "container": [], "record": "0" });
    let id = tab.send("record.get", fields);
    tab.listen(Duration::from_millis(50));
    tab.ask("cancel", json!({ "target": id }));
    assert_eq!(tab.answer(id)["code"], "cancelled");
    assert!(begun.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_record_of_a_closed_container_can_be_read() {
    let (_server, mut tab, file, view) = shown("a.json", ORDERS);
    tab.indexed(&file);
    let answer = tab.window(&view, start(), 1, 9);
    let id = answer["records"][1]["id"].clone();
    // Nobody has a view on it, so it is indexed for this request.
    let second = ORDERS.find("{\"id\":2").expect("the second order");
    let fields = json!({
        "file": file["id"], "container": [id], "record": second.to_string(),
    });
    assert_eq!(
        tab.ask("record.get", fields)["text"],
        "{\"id\":2,\"lines\":[]}"
    );
}

#[test]
#[ignore = "needs package 1c"]
fn the_profile_of_a_file() {
    let server = Server::new();
    let line = |n: u64| format!("{{\"user\":{{\"email\":\"user{n}@example.com\"}}}}\n");
    let lines: String = (0..1_000).map(line).collect();
    let path = server.write("a.jsonl", lines);
    let mut tab = server.tab();
    let file = tab.open(&path);
    let fields = json!({ "file": file["id"], "container": [] });
    let profile = tab.ask("profile.get", fields);
    assert_eq!(
        (&profile["whole"], &profile["sampled"]),
        (&json!(true), &json!(1_000))
    );
    let fields = profile["fields"].as_array().expect("fields");
    let email = fields.iter().find(|field| field["path"] == "user.email");
    assert_eq!(email.expect("the field")["format"]["name"], "email");
}

#[test]
fn messages_above_16_mib_pass() {
    // As many quotes as fit into 16 MiB, each with its backslash.
    let quotes = (COPY_MAX_BYTES as usize - 2) / 2;
    let line = format!("\"{}\"", "\\\"".repeat(quotes));
    assert_eq!(line.len() as u64, COPY_MAX_BYTES);
    let (_server, mut tab, file, _view) = shown("a.jsonl", &line);
    let fields = json!({
        "file": file["id"], "container": [], "record": "0", "full": true,
    });
    let answer = tab.ask("record.get", fields);
    assert!(answer["text"] == line.as_str());
}
