//! `bulk.preview` and `changes.export` (design spec, sections 10 and 12).

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bigjson::server::testing::{
    Clock, Gate, Hooks, PassGate, asked_previews, placed_previews, running_previews,
};
use bigjson_core::limits::{BULK_PREVIEW_RECORDS, CHANGE_TEXT_MAX_CHARS, PREVIEW_RECORDS_MAX};
use bigjson_core::profile::Profile;
use bigjson_text::filters;
use serde_json::{Value, json};
use support::server::{
    LINES_PER_CHUNK, OpenAtEnd, OpenPassesAtEnd, Place, Server, chunks_of_lines, numbered_lines,
    wait_until,
};
use support::tab::Tab;

/// The time of a preview.
const TIME: Duration = Duration::from_secs(2);

/// The profile reads nothing, and no preview ends for the time: the clock stands still.
fn hooks() -> Hooks {
    Hooks {
        clock: Some(Clock::new()),
        profile: Some(Arc::new(|_, _| Ok(Profile::default()))),
        ..Hooks::default()
    }
}

fn opened(name: &str, content: impl AsRef<[u8]>, hooks: Hooks) -> (Server, Tab, Value) {
    let server = Place::new().start_with(&[], hooks);
    let path = server.write(name, content);
    let mut tab = server.tab();
    let file = tab.open(&path);
    (server, tab, file)
}

fn add(tab: &mut Tab, file: &Value, change: Value) -> Value {
    tab.ask(
        "change.add",
        json!({ "file": file["id"], "change": change }),
    )
}

fn step(tab: &mut Tab, file: &Value, op: &str) {
    tab.ask(op, json!({ "file": file["id"] }));
}

fn set(id: &str, path: Value, text: &str) -> Value {
    json!({ "kind": "set", "container": [], "id": id, "path": path, "text": text })
}

fn delete(id: &str) -> Value {
    json!({ "kind": "delete", "container": [], "id": id })
}

fn bulk(view: &Value, action: &Value) -> Value {
    json!({ "kind": "bulk", "view": view["id"], "action": action })
}

fn asked(view: &Value, action: &Value) -> Value {
    json!({ "view": view["id"], "action": action })
}

fn preview(tab: &mut Tab, view: &Value, action: &Value) -> Value {
    tab.ask("bulk.preview", asked(view, action))
}

/// The error of a request.
fn error(tab: &mut Tab, op: &str, fields: Value) -> (String, String) {
    let id = tab.send(op, fields);
    let error = tab.answer(id);
    assert_eq!(error["ev"], "error", "{error}");
    let text = |name: &str| error[name].as_str().expect("a text").to_owned();
    (text("code"), text("message"))
}

fn samples(answer: &Value) -> Vec<(Value, Value)> {
    let samples = answer["samples"].as_array().expect("a list");
    let texts = |sample: &Value| (sample["before"].clone(), sample["after"].clone());
    samples.iter().map(texts).collect()
}

// ------------------------------------------------------------------- the preview

#[test]
fn a_preview_shows_the_first_three() {
    let content = "{\"tag\":0}\n{\"tag\":\"b\",\"o\":{\"x\":1}}\n{\"tag\":\"a\"}\n{\"n\":\n{}\n";
    let (_server, mut tab, file) = opened("a.jsonl", content, hooks());
    let view = tab.filter(&file, "$bytes > 0");
    tab.counted(&view);
    add(&mut tab, &file, delete("0"));
    let new = json!({ "kind": "insert", "container": [], "after": "10", "text": "{\"tag\":[1]}" });
    let new = add(&mut tab, &file, new)["id"].clone();
    // One that is only kept is not in the set.
    let some = tab.filter(&file, "tag == \"b\" or tag == \"a\"");
    tab.count_that(&view, "the count of now", |count| {
        count["done"] == true && count["matched"] == 5
    });
    let none = Value::Null;
    for (action, expected) in [
        (
            json!({ "op": "set", "path": "tag", "text": "7" }),
            [("\"b\"", "7"), ("[1]", "7"), ("\"a\"", "7")].map(|(a, b)| (json!(a), json!(b))),
        ),
        (
            json!({ "op": "set", "path": "o.x", "text": "7" }),
            [
                (json!("1"), json!("7")),
                (none.clone(), none.clone()),
                (none.clone(), none.clone()),
            ],
        ),
        (
            json!({ "op": "remove", "path": "tag" }),
            ["\"b\"", "[1]", "\"a\""].map(|text| (json!(text), none.clone())),
        ),
        (
            json!({ "op": "rename", "path": "tag", "to": "k" }),
            ["\"b\"", "[1]", "\"a\""].map(|text| (json!(text), none.clone())),
        ),
        (
            json!({ "op": "set", "path": "tag[]", "text": "{}" }),
            [("\"b\"", "\"b\""), ("[1]", "[{}]"), ("\"a\"", "\"a\"")]
                .map(|(a, b)| (json!(a), json!(b))),
        ),
        (
            json!({ "op": "delete" }),
            [
                "{\"tag\":\"b\",\"o\":{\"x\":1}}",
                "{\"tag\":[1]}",
                "{\"tag\":\"a\"}",
            ]
            .map(|text| (json!(text), none.clone())),
        ),
    ] {
        let answer = preview(&mut tab, &view, &action);
        assert_eq!(
            (&answer["count"], &answer["complete"]),
            (&json!(5), &json!(true))
        );
        assert_eq!(samples(&answer), expected, "{action}");
        let all = answer["samples"].as_array().expect("a list");
        let ids: Vec<_> = all
            .iter()
            .map(|one| (one["id"].clone(), one["number"].clone()))
            .collect();
        assert_eq!(
            ids,
            [
                (json!("10"), json!(2)),
                (new.clone(), none.clone()),
                (json!("34"), json!(3))
            ]
        );
    }
    // A long text is cut.
    let long = format!("\"{}\"", "é".repeat(2 * CHANGE_TEXT_MAX_CHARS));
    let action = json!({ "op": "set", "path": "tag", "text": long });
    let answer = preview(&mut tab, &view, &action);
    let after = answer["samples"][0]["after"]
        .as_str()
        .expect("a text")
        .to_owned();
    assert_eq!(after.chars().count(), CHANGE_TEXT_MAX_CHARS + 1);
    assert!(after.starts_with("\"é") && after.ends_with("é…"));

    tab.counted(&some);
    add(&mut tab, &file, set("10", json!(["tag"]), "\"c\""));
    tab.count_that(&some, "the count of now", |count| {
        count["done"] == true && count["matched"] == 1
    });
    let answer = preview(&mut tab, &some, &json!({ "op": "remove", "path": "tag" }));
    assert_eq!(answer["count"], 1);
    assert_eq!(samples(&answer), [(json!("\"a\""), none)]);
}

/// The preview does not look for records that have the field: there can be a billion others. Nor
/// for more than so many that are not marked deleted.
#[test]
fn a_preview_looks_at_few_records() {
    let looked = Arc::new(AtomicUsize::new(0));
    let hooks = Hooks {
        previewed: Some(Arc::clone(&looked)),
        ..hooks()
    };
    let most = usize::try_from(PREVIEW_RECORDS_MAX).expect("few");
    let last = "{\"n\":0,\"x\":1}\n";
    let content = numbered_lines(PREVIEW_RECORDS_MAX) + last;
    let (_server, mut tab, file) = opened("a.jsonl", &content, hooks);
    let view = tab.filter(&file, "$bytes > 0");
    tab.counted(&view);
    let action = json!({ "op": "remove", "path": "x" });
    let answer = preview(&mut tab, &view, &action);
    assert_eq!(answer["count"], most + 1);
    assert_eq!(
        samples(&answer),
        vec![(Value::Null, Value::Null); BULK_PREVIEW_RECORDS]
    );
    assert_eq!(looked.swap(0, Ordering::SeqCst), BULK_PREVIEW_RECORDS);

    // All are marked deleted but the last one, which is one too far.
    let others = tab.filter(&file, "n > 0");
    tab.counted(&others);
    add(&mut tab, &file, bulk(&others, &json!({ "op": "delete" })));
    tab.count_that(&view, "the count of now", |count| {
        count["done"] == true && count["matched"] == 1
    });
    let answer = preview(&mut tab, &view, &action);
    assert_eq!(
        (&answer["count"], &answer["complete"]),
        (&json!(1), &json!(true))
    );
    assert_eq!(samples(&answer), []);
    assert_eq!(looked.swap(0, Ordering::SeqCst), most);
    // One less, and it is found.
    let restored = json!({ "kind": "insert", "container": [], "after": "0", "text": "{\"x\":5}" });
    add(&mut tab, &file, restored);
    let answer = preview(&mut tab, &view, &action);
    assert_eq!(samples(&answer), [(json!("5"), Value::Null)]);
}

#[test]
fn a_preview_of_a_wrong_action() {
    let (_server, mut tab, file) = opened("a.jsonl", numbered_lines(3), hooks());
    let view = tab.filter(&file, "n > 0");
    tab.counted(&view);
    let path = filters::EXPECTED_FIELD_PATH.as_str();
    for (action, message) in [
        (json!({ "op": "remove", "path": "a b" }), path),
        (json!({ "op": "remove", "path": "" }), path),
        (json!({ "op": "rename", "path": "a = 1", "to": "b" }), path),
        (
            json!({ "op": "set", "path": "a", "text": "x" }),
            "Not valid JSON: unexpected character",
        ),
    ] {
        let expected = ("change_refused".to_owned(), message.to_owned());
        assert_eq!(
            error(&mut tab, "bulk.preview", asked(&view, &action)),
            expected
        );
        // The change itself is refused in the same words.
        let change = json!({ "file": file["id"], "change": bulk(&view, &action) });
        assert_eq!(error(&mut tab, "change.add", change), expected);
    }
    let long = "x".repeat((1 << 20) + 1);
    for action in [
        json!({ "op": "remove", "path": long }),
        json!({ "op": "rename", "path": "n", "to": long }),
        json!({ "op": "set", "path": "n", "text": format!("\"{long}\"") }),
    ] {
        assert_eq!(
            tab.refused("bulk.preview", asked(&view, &action)),
            "too_large"
        );
    }
}

/// Without a filter there is no bulk change, and none of a view that is not there or is that of
/// another tab.
#[test]
fn a_preview_without_a_filter() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(3), hooks());
    let (all, some) = (tab.view(&file), tab.filter(&file, "n > 0"));
    let action = json!({ "op": "delete" });
    assert_eq!(
        tab.refused("bulk.preview", asked(&all, &action)),
        "bad_request"
    );
    let mut other = server.tab();
    assert_eq!(
        other.refused("bulk.preview", asked(&some, &action)),
        "not_open"
    );
    tab.ask("view.close", json!({ "view": some["id"] }));
    assert_eq!(
        tab.refused("bulk.preview", asked(&some, &action)),
        "not_open"
    );
}

#[test]
fn a_newer_preview_ends_the_older() {
    let gate = PassGate::new();
    let hooks = Hooks {
        preview_gate: Some(gate.clone()),
        ..hooks()
    };
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let view = tab.filter(&file, "n > 0");
    tab.counted(&view);
    let action = json!({ "op": "delete" });
    let first = tab.send("bulk.preview", asked(&view, &action));
    wait_until("the first one", || gate.waiting() == 1);
    // More than there are threads: they wait for the one that hangs, and take none.
    let others: Vec<u64> = (0..20)
        .map(|_| tab.send("bulk.preview", asked(&view, &action)))
        .collect();
    let (last, before) = others.split_last().expect("some");
    for id in std::iter::once(&first).chain(before) {
        assert_eq!(tab.answer(*id)["code"], "cancelled");
    }
    assert_eq!(running_previews(server.running()), 1);
    assert_eq!(asked_previews(server.running()), 1);
    // Another tab does not wait for them.
    let mut other = server.tab();
    let own = other.filter(&file, "n > 5");
    other.counted(&own);
    let id = other.send("bulk.preview", asked(&own, &action));
    wait_until("that of the other tab", || gate.waiting() == 2);
    gate.open();
    assert_eq!(other.answer(id)["count"], 4);
    assert_eq!(
        tab.answer(*last)["samples"].as_array().map(Vec::len),
        Some(3)
    );
}

/// The count and the records of a preview are of one state, also when a change comes between.
#[test]
fn a_preview_over_a_change_is_of_one_state() {
    let gate = PassGate::new();
    let hooks = Hooks {
        preview_gate: Some(gate.clone()),
        ..hooks()
    };
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let view = tab.filter(&file, "n > 0");
    tab.counted(&view);
    let action = json!({ "op": "set", "path": "n", "text": "-1" });
    let first = tab.send("bulk.preview", asked(&view, &action));
    wait_until("the first one", || gate.waiting() == 1);
    // It knows its count, and waits for the thread of the first one before it reads a record.
    let second = tab.send("bulk.preview", asked(&view, &action));
    assert_eq!(tab.answer(first)["code"], "cancelled");
    wait_until("the second one", || placed_previews(server.running()) == 2);
    add(&mut tab, &file, set("0", json!(["n"]), "-5"));
    add(&mut tab, &file, set("8", json!(["n"]), "20"));
    gate.open();
    let answer = tab.answer(second);
    assert_eq!(answer["count"], 9, "{answer}");
    let values: Vec<Value> = samples(&answer)
        .into_iter()
        .map(|(before, _)| before)
        .collect();
    assert_eq!(values, ["1", "2", "3"], "{answer}");
    // The next one is of the new state.
    let answer = preview(&mut tab, &view, &action);
    assert_eq!(answer["count"], 8, "{answer}");
    assert_eq!(samples(&answer)[0].0, "20", "{answer}");
}

/// The dialog shows the first records before the count is done, and says that it is not.
#[test]
fn a_preview_while_it_counts() {
    // The last one comes far behind the first.
    const CHUNKS: usize = 40;
    let gate = PassGate::new();
    let (clock, looked) = (Clock::new(), Arc::new(AtomicUsize::new(0)));
    let hooks = Hooks {
        previewed: Some(Arc::clone(&looked)),
        pass_gate: Some(gate.clone()),
        clock: Some(clock.clone()),
        ..hooks()
    };
    let (_server, mut tab, file) = opened("a.jsonl", chunks_of_lines(CHUNKS), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let action = json!({ "op": "remove", "path": "n" });
    let last = CHUNKS * LINES_PER_CHUNK;
    let view = tab.filter(&file, &format!("n in [2, 3, {last}]"));
    // The threads come to the gate in any order, so the first chunk need not be the first.
    for chunks in 1..CHUNKS {
        gate.let_through(1);
        let count = tab.count_that(&view, "one more chunk", |count| {
            count["checked"] == chunks * LINES_PER_CHUNK
        });
        if count["matched"] == 2 {
            break;
        }
    }
    // The third one lies behind the gate, so the time ends.
    let id = tab.send("bulk.preview", asked(&view, &action));
    wait_until("the two before it", || looked.load(Ordering::SeqCst) == 2);
    clock.advance(TIME);
    let answer = tab.answer(id);
    assert_eq!(
        (&answer["count"], &answer["complete"]),
        (&json!(2), &json!(false))
    );
    // More can come, so nobody knows yet how many are too large.
    assert_eq!(answer.get("tooLarge"), None);
    let of = |n: usize| (json!(n.to_string()), Value::Null);
    // The second one can be at work when the time ends.
    let found = samples(&answer);
    assert!(
        !found.is_empty() && [of(2), of(3)].starts_with(&found),
        "{answer}"
    );
    gate.open();
    assert_eq!(tab.counted(&view)["matched"], 3);
    let answer = preview(&mut tab, &view, &action);
    assert_eq!(
        (&answer["count"], &answer["complete"]),
        (&json!(3), &json!(true))
    );
    assert_eq!(samples(&answer), [of(2), of(3), of(last)]);
}

/// A drive that hangs holds no answer: it has what was found till then.
#[test]
fn a_preview_ends_in_time() {
    let (gate, clock) = (PassGate::new(), Clock::new());
    let hooks = Hooks {
        preview_gate: Some(gate.clone()),
        clock: Some(clock.clone()),
        ..hooks()
    };
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let view = tab.filter(&file, "n > 0");
    tab.counted(&view);
    gate.let_through(1);
    let id = tab.send("bulk.preview", asked(&view, &json!({ "op": "delete" })));
    wait_until("the second record", || {
        gate.read() == 1 && gate.waiting() == 1
    });
    clock.advance(TIME);
    let answer = tab.answer(id);
    assert_eq!(
        (&answer["count"], &answer["complete"]),
        (&json!(9), &json!(true))
    );
    assert_eq!(samples(&answer), [(json!("{\"n\":1}"), Value::Null)]);
    assert_eq!(running_previews(server.running()), 1);
    gate.open();
    wait_until("the end of its thread", || {
        running_previews(server.running()) == 0
    });
}

#[test]
fn a_preview_ends_with_its_view() {
    let gate = PassGate::new();
    let hooks = Hooks {
        preview_gate: Some(gate.clone()),
        ..hooks()
    };
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let view = tab.filter(&file, "n > 0");
    tab.counted(&view);
    let id = tab.send("bulk.preview", asked(&view, &json!({ "op": "delete" })));
    wait_until("the preview", || gate.waiting() == 1);
    tab.ask("view.close", json!({ "view": view["id"] }));
    assert_eq!(tab.answer(id)["code"], "not_open");
    gate.open();
    wait_until("the end of its thread", || {
        running_previews(server.running()) == 0
    });
}

/// A change of a file that is another one now is refused, so its preview is, too.
#[test]
fn a_preview_of_a_file_that_was_rewritten() {
    let hooks = Hooks {
        no_watcher: true,
        ..hooks()
    };
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks);
    let view = tab.filter(&file, "n > 0");
    tab.counted(&view);
    // Of the same size, so that every record can still be read.
    let other = numbered_lines(9).replace('n', "m");
    std::fs::write(server.path("a.jsonl"), other).expect("it is written");
    let action = json!({ "op": "delete" });
    assert_eq!(
        tab.refused("bulk.preview", asked(&view, &action)),
        "changed"
    );
}

/// Of a member the value, without its name, and with the changes of a list around it.
#[test]
fn a_preview_in_a_list_and_an_object() {
    let (_server, mut tab, file) = opened("a.json", "{\"a\":[1,{\"b\":2}],\"c\":3}", hooks());
    // The list is found by its record.
    tab.indexed(&file);
    let list = tab.filter_in(&file, json!(["1"]), "$bytes > 0");
    tab.counted(&list);
    let answer = preview(
        &mut tab,
        &list,
        &json!({ "op": "set", "path": "b", "text": "[ 5 ]" }),
    );
    assert_eq!(
        samples(&answer),
        [(Value::Null, Value::Null), (json!("2"), json!("[ 5 ]"))]
    );
    let members = tab.filter(&file, "$bytes > 0");
    tab.counted(&members);
    let answer = preview(&mut tab, &members, &json!({ "op": "delete" }));
    assert_eq!(
        samples(&answer),
        [
            (json!("[1,{\"b\":2}]"), Value::Null),
            (json!("3"), Value::Null)
        ]
    );
}

// -------------------------------------------------------- the preview and the change

/// Cheap numbers, the same in each run.
struct Random(u64);

impl Random {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).expect("it fits") % most
    }

    fn one<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len())]
    }

    /// A value with the names a, b and c, some of them twice, spaced in different ways.
    fn value(&mut self, depth: usize) -> String {
        let count = self.below(4);
        let blank = self.one(&["", " "]);
        match self.below(if depth == 0 { 2 } else { 5 }) {
            0 => self.one(&["1", "null", "-2.50", "1e2", "0"]).to_owned(),
            1 => self.one(&["\"x\"", "\"é\\u0041\"", "[]", "{}"]).to_owned(),
            2 => {
                let items: Vec<String> = (0..count).map(|_| self.value(depth - 1)).collect();
                format!("[{}]", items.join(&format!(",{blank}")))
            }
            _ => {
                let members: Vec<String> = (0..count)
                    .map(|_| {
                        let name = self.one(&["a", "b", "c"]);
                        format!("\"{name}\":{blank}{}", self.value(depth - 1))
                    })
                    .collect();
                format!("{{{}}}", members.join(&format!(",{blank}")))
            }
        }
    }

    fn path(&mut self) -> String {
        let mut path = self.one(&["a", "b", "c"]).to_owned();
        for _ in 0..self.below(3) {
            path += self.one(&[".a", ".b", ".c", "[]", "[0]", "[1]", "[-1]"]);
        }
        path
    }

    fn action(&mut self) -> Value {
        let path = self.path();
        match self.below(4) {
            0 => json!({ "op": "remove", "path": path }),
            1 => json!({ "op": "rename", "path": path, "to": self.one(&["a", "b", "d"]) }),
            _ => json!({ "op": "set", "path": path, "text": self.value(2) }),
        }
    }
}

/// The value at a path up to its first `[]`, by a reader of JSON that is not ours. Of names that
/// come twice it keeps the last one, too.
fn value_at(record: &str, path: &str) -> Option<Value> {
    let mut value: Value = serde_json::from_str(record).expect("valid JSON");
    let path = path.split("[]").next().expect("a beginning");
    for step in path
        .replace('[', ".[")
        .split('.')
        .filter(|step| !step.is_empty())
    {
        value = match step.strip_prefix('[') {
            None => value.get_mut(step)?.take(),
            Some(index) => {
                let index: isize = index.trim_end_matches(']').parse().expect("a number");
                let items = value.as_array_mut()?;
                let at = if index < 0 {
                    items.len().checked_add_signed(index)?
                } else {
                    index.unsigned_abs()
                };
                items.get_mut(at)?.take()
            }
        };
    }
    Some(value)
}

/// 210 records with 70 actions: what the preview says of each is what stands there when the
/// change was added.
#[test]
fn the_preview_is_what_the_change_does() {
    let mut random = Random(7);
    let lines: Vec<String> = (0..60)
        .map(|_| {
            let [a, b, c] = [(); 3].map(|()| random.value(2));
            format!("{{\"a\":{a},\"b\": {b},\"c\":{c}}}\n")
        })
        .collect();
    let (_server, mut tab, file) = opened("a.jsonl", lines.concat(), hooks());
    let mut changed = 0;
    for _ in 0..70 {
        let from = 1 + random.below(58);
        let text = format!("$line >= {from} and $line < {}", from + 3);
        let view = tab.filter(&file, &text);
        tab.counted(&view);
        let action = random.action();
        let before = texts(&mut tab, &view);
        let answer = preview(&mut tab, &view, &action);
        add(&mut tab, &file, bulk(&view, &action));
        let after = texts(&mut tab, &view);
        let path = action["path"].as_str().expect("a path");
        let read = |text: &Value| -> Option<Value> {
            let text = text.as_str()?;
            Some(serde_json::from_str(text).expect("valid JSON"))
        };
        for (at, (was, is)) in samples(&answer).iter().enumerate() {
            let what = format!("{action} of {}", before[at]);
            assert_eq!(read(was), value_at(&before[at], path), "{what}");
            assert_eq!(read(is), value_at(&after[at], path), "{what}");
            // Byte for byte, as it will be saved.
            for (text, record) in [(was, &before[at]), (is, &after[at])] {
                assert!(text.is_null() || record.contains(text.as_str().expect("a text")));
            }
        }
        assert_eq!(samples(&answer).len(), 3);
        changed += (0..3).filter(|at| before[*at] != after[*at]).count();
        step(&mut tab, &file, "change.discard");
        tab.ask("view.close", json!({ "view": view["id"] }));
    }
    assert!(changed > 60, "{changed} records have changed");
}

/// The records of a view with three of them.
fn texts(tab: &mut Tab, view: &Value) -> Vec<String> {
    let mut fields = support::tab::window(view, json!({ "fraction": 0 }), 1, 3);
    fields["whole"] = true.into();
    let id = tab.send("view.window", fields);
    let (rows, _) = tab.whole_window(id);
    let text = |row: &Value| row["text"].as_str().expect("a text").to_owned();
    rows.iter().map(text).collect()
}

// ------------------------------------------------------------------ the list of changes

/// The file that `changes.export` gives, and what the browser calls it.
fn exported(server: &Server, tab: &mut Tab, file: &Value) -> (Value, String) {
    let answer = tab.ask("changes.export", json!({ "file": file["id"] }));
    let id = answer["download"].as_str().expect("an id");
    let download = server.get(&format!("/download/{id}"), &[&server.own_cookie()]);
    assert_eq!(download.status, 200);
    let name = download
        .header("content-disposition")
        .expect("a name")
        .to_owned();
    let text = String::from_utf8(download.body).expect("UTF-8");
    (serde_json::from_str(&text).expect("valid JSON"), name)
}

/// One of each kind, with texts that JSON, a page or a terminal could take for something else.
#[test]
fn the_changes_leave_as_json() {
    let odd = "\"\\\n\u{0}\u{7f}\u{202e}\u{2066}<img src=x onerror=alert(1)>é\u{1f600}";
    let long = odd.repeat(CHANGE_TEXT_MAX_CHARS);
    // The list would cut the old name, too.
    let old = odd.repeat(20);
    let (text, name) = (json!(long).to_string(), json!(old).to_string());
    let content = format!("{{{name}:1,\"n\":2}}\n2\n3\n");
    let hooks = Hooks {
        no_watcher: true,
        ..hooks()
    };
    let (server, mut tab, file) = opened("a.b.jsonl", &content, hooks);
    let ids = [content.len() - 4, content.len() - 2].map(|at| at.to_string());
    let view = tab.filter(&file, "$bytes > 0");
    tab.counted(&view);
    let of = |kind: &str, id: &str| json!({ "kind": kind, "container": [], "id": id });
    let mut rename = of("rename", "0");
    (rename["path"], rename["to"]) = (json!([old]), json!(long));
    let mut replace = of("replace", &ids[0]);
    replace["text"] = json!(text);
    let insert = json!({ "kind": "insert", "container": [], "after": null, "text": text });
    let mut seqs = Vec::new();
    for change in [
        set("0", json!(["n"]), &text),
        rename,
        replace,
        insert,
        of("duplicate", &ids[0]),
        of("delete", &ids[1]),
    ] {
        seqs.push(add(&mut tab, &file, change)["seq"].clone());
    }
    tab.count_that(&view, "the count of now", |count| {
        count["done"] == true && count["matched"] == 4
    });
    for action in [
        json!({ "op": "set", "path": format!(".{name}"), "text": text }),
        json!({ "op": "rename", "path": format!(".{name}"), "to": long }),
        json!({ "op": "remove", "path": "n" }),
        json!({ "op": "delete" }),
    ] {
        seqs.push(add(&mut tab, &file, bulk(&view, &action))["seq"].clone());
        tab.count_that(&view, "the count of now", |count| count["done"] == true);
    }
    let listed = tab.ask("change.list", json!({ "file": file["id"] }));
    let facts = std::fs::metadata(server.path("a.b.jsonl")).expect("the file");
    let (all, called) = exported(&server, &mut tab, &file);
    assert!(called.contains("\"a.b.jsonl.changes.json\""), "{called}");
    assert_eq!(
        (&all["file"], &all["size"]),
        (&file["path"], &json!(content.len()))
    );
    let time = facts.modified().expect("a time");
    let time = time
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after 1970");
    assert_eq!(
        all["mtime"],
        u64::try_from(time.as_millis()).expect("it fits")
    );

    let changes = all["changes"].as_array().expect("a list");
    let field =
        |name: &str| -> Vec<Value> { changes.iter().map(|one| one[name].clone()).collect() };
    assert_eq!(field("seq"), seqs);
    let none = Value::Null;
    let whole = json!(text);
    assert_eq!(
        field("after")[..6],
        [&whole, &json!(long), &whole, &whole, &whole, &none].map(Clone::clone)
    );
    assert!(old.chars().count() > CHANGE_TEXT_MAX_CHARS);
    assert_eq!(changes[1]["before"], old);
    assert_eq!(changes[1]["path"], json!([old]));
    let action = |at: usize| changes[6 + at]["action"].clone();
    // The path in its one form: it is that of the field.
    assert_eq!(
        (&action(0)["text"], &action(1)["to"]),
        (&json!(text), &json!(long))
    );
    assert_eq!(action(2), json!({ "op": "remove", "path": "n" }));
    assert_eq!(action(3), json!({ "op": "delete" }));
    assert_eq!(
        changes[6]["where"],
        json!({ "mode": "filter", "text": "$bytes > 0" })
    );

    // All else is as in the list, which cuts these texts.
    let entries = listed["changes"].as_array().expect("a list");
    assert_eq!(entries.len(), changes.len());
    for (one, other) in changes.iter().zip(entries) {
        let without = |entry: &Value| {
            let mut entry = entry.clone();
            for name in ["before", "after", "action"] {
                entry.as_object_mut().expect("an object").remove(name);
            }
            entry
        };
        assert_eq!(without(one), without(other));
    }

    // The file is another one: the changes do not fit it, and they leave all the same.
    std::fs::write(server.path("a.b.jsonl"), "[]\n").expect("it is written");
    let mut again = exported(&server, &mut tab, &file).0;
    let mut before = all.clone();
    for list in [&mut again, &mut before] {
        for one in list["changes"].as_array_mut().expect("a list") {
            // Which of them have nothing to change any more, the file has to tell.
            one.as_object_mut().expect("an object").remove("rests");
        }
    }
    assert_eq!(again, before);
}

/// Of the text before a change only the beginning is kept. It ends with `…` then, and so can a
/// value: the entry tells which of the two it is.
#[test]
fn a_text_that_is_cut_is_marked() {
    let of = |chars: usize, end: &str| {
        let text = "é".repeat(chars - 2 - end.chars().count());
        format!("\"{text}{end}\"")
    };
    let most = CHANGE_TEXT_MAX_CHARS;
    let values = [of(most, ""), of(most + 1, ""), of(9, "…"), of(most, "…")];
    let lines: Vec<String> = values
        .iter()
        .map(|one| format!("{{\"n\":{one}}}\n"))
        .collect();
    // A broken line is a text without quotes.
    let broken = "{\"n\":…";
    let content = lines.concat() + broken + "\n";
    let (server, mut tab, file) = opened("a.jsonl", &content, hooks());
    tab.view(&file);
    let start = |line: usize| lines[..line].concat().len().to_string();
    for line in 0..values.len() {
        add(&mut tab, &file, set(&start(line), json!(["n"]), "1"));
    }
    for letter in ["x", "y"] {
        let text = format!("{{\"n\":\"{}\"}}", letter.repeat(most));
        let replace = json!({ "kind": "replace", "container": [], "id": "0", "text": text });
        add(&mut tab, &file, replace);
    }
    let last = json!({ "kind": "replace", "container": [], "id": start(4), "text": "1" });
    add(&mut tab, &file, last);
    add(&mut tab, &file, delete("0"));
    let (all, _) = exported(&server, &mut tab, &file);
    let changes = all["changes"].as_array().expect("a list");
    let marks: Vec<Option<&Value>> = changes.iter().map(|one| one.get("beforeIsCut")).collect();
    let cut = Some(&Value::Bool(true));
    // The last text has replaced a long one, and a delete has none.
    assert_eq!(marks, [None, cut, None, None, None, cut, None, None]);
    assert_eq!(changes[6]["before"], broken);
    for (one, value) in changes.iter().zip(&values) {
        let is_cut = one.get("beforeIsCut").is_some();
        assert_eq!(one["before"] != *value, is_cut, "{one}");
    }
}

/// The list shows the beginning of a long filter, and the file has all of it.
#[test]
fn a_long_filter_leaves_whole() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(3), hooks());
    let filter = format!("n > 0 and s != \"{}\"", "x".repeat(CHANGE_TEXT_MAX_CHARS));
    let view = tab.filter(&file, &filter);
    tab.counted(&view);
    let action = json!({ "op": "set", "path": "n", "text": "7" });
    add(&mut tab, &file, bulk(&view, &action));
    let listed = tab.ask("change.list", json!({ "file": file["id"] }));
    let shown = listed["changes"][0]["where"]["text"]
        .as_str()
        .expect("a text");
    assert_eq!(shown.chars().count(), CHANGE_TEXT_MAX_CHARS + 1);
    let (all, _) = exported(&server, &mut tab, &file);
    assert_eq!(
        all["changes"][0]["where"],
        json!({ "mode": "filter", "text": filter })
    );
}

#[test]
fn the_list_of_a_file_without_changes() {
    let (server, mut tab, file) = opened("a.jsonl", "1\n", hooks());
    let (all, _) = exported(&server, &mut tab, &file);
    assert_eq!(all["changes"], json!([]));
    tab.ask("file.close", json!({ "file": file["id"] }));
    let fields = json!({ "file": file["id"] });
    assert_eq!(tab.refused("changes.export", fields), "not_open");
}

/// Of a record above the limit the preview tells that nothing becomes of it but a delete.
#[test]
fn a_preview_of_a_large_record() {
    let large = format!(
        "{{\"n\":1,\"x\":\"{}\"}}\n{{\"n\":2}}\n",
        "x".repeat(65 << 20)
    );
    let (_server, mut tab, file) = opened("a.jsonl", large, hooks());
    let view = tab.filter(&file, "$bytes > 0");
    tab.counted(&view);
    let action = json!({ "op": "set", "path": "n", "text": "7" });
    let answer = preview(&mut tab, &view, &action);
    assert_eq!(
        (&answer["count"], &answer["tooLarge"]),
        (&json!(2), &json!(1))
    );
    assert_eq!(
        samples(&answer),
        [(json!("1"), json!("1")), (json!("2"), json!("7"))]
    );
    // A delete reaches it.
    let answer = preview(&mut tab, &view, &json!({ "op": "delete" }));
    assert_eq!(
        (&answer["count"], answer.get("tooLarge")),
        (&json!(2), None)
    );
    let small = tab.filter(&file, "$bytes < 1000");
    tab.counted(&small);
    let answer = preview(&mut tab, &small, &action);
    assert_eq!(
        (&answer["count"], &answer["tooLarge"]),
        (&json!(1), &json!(0))
    );
    add(&mut tab, &file, bulk(&view, &action));
    let looks = |tab: &mut Tab, id: &str| {
        let fields = json!({ "file": file["id"], "container": [], "record": id, "path": ["n"] });
        tab.ask("record.get", fields)["text"].clone()
    };
    assert_eq!(looks(&mut tab, "0"), "1");
}

/// The records come from the index, and it ends early: nobody waits for the next one in vain.
#[test]
fn an_index_that_fails_ends_a_preview() {
    let index = Gate::new();
    let with = Hooks {
        index_gate: Some(index.clone()),
        index_failure: Some(std::io::ErrorKind::TimedOut),
        ..hooks()
    };
    let (server, mut tab, file) = opened("a.json", "[1,2,3]", with);
    let _opened = OpenAtEnd(index.clone());
    let view = tab.filter(&file, ". > 1");
    let id = tab.send("bulk.preview", asked(&view, &json!({ "op": "delete" })));
    wait_until("the preview", || running_previews(server.running()) == 1);
    index.open();
    assert_eq!(tab.answer(id)["code"], "read_failed");
}
