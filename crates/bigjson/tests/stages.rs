//! `stages.*` over the socket, and the trees that a session keeps (design spec, section 8b).

mod support;

use std::sync::Arc;

use bigjson::server::testing::Hooks;
use bigjson_core::cond::{Link, joined_text};
use bigjson_core::profile::Profile;
use serde_json::{Value, json};
use support::server::{Place, Server};
use support::session::{place_in, save};
use support::tab::Tab;

/// Without a profile: it reads the file, too.
fn hooks() -> Hooks {
    Hooks {
        profile: Some(Arc::new(|_, _| Ok(Profile::default()))),
        ..Hooks::default()
    }
}

fn of(file: &Value, container: &Value) -> Value {
    json!({ "file": file["id"], "container": container })
}

fn get(tab: &mut Tab, file: &Value, container: &Value) -> Value {
    let mut answer = tab.ask("stages.get", of(file, container));
    assert_eq!(answer.get("stage"), None, "{answer}");
    answer["stages"].take()
}

/// The fields of a `stages.change`.
fn step(file: &Value, container: &Value, change: Value) -> Value {
    let mut fields = of(file, container);
    fields["change"] = change;
    fields
}

fn change(tab: &mut Tab, file: &Value, container: &Value, change: Value) -> Value {
    tab.ask("stages.change", step(file, container, change))
}

/// Adds a stage and gives its id.
fn add(
    tab: &mut Tab,
    file: &Value,
    container: &Value,
    parent: Option<&Value>,
    text: &str,
) -> Value {
    let mut step = json!({ "kind": "add", "text": text });
    if let Some(parent) = parent {
        step["parent"] = parent.clone();
    }
    change(tab, file, container, step)["stage"].take()
}

fn top() -> Value {
    json!([])
}

/// The filters of a tree.
fn texts(stages: &Value) -> Vec<&str> {
    let stages = stages.as_array().expect("a list").iter();
    let texts = stages.map(|stage| stage["text"].as_str().expect("a text"));
    texts.collect()
}

/// The code and the sentence of a request that has to fail.
fn refused(tab: &mut Tab, op: &str, fields: Value) -> Value {
    let id = tab.send(op, fields);
    let error = tab.answer(id);
    assert_eq!(error["ev"], "error", "{op} did not fail: {error}");
    error
}

/// Whether a tab was told of a tree and has not read it yet.
fn has_news(tab: &mut Tab) -> bool {
    tab.settle();
    let mut waiting = tab.waiting.iter();
    waiting.any(|message| message["ev"] == "stages.updated")
}

#[test]
fn a_second_tab_hears_of_a_change() {
    let server = Place::new().start_with(&[], hooks());
    let path = server.write("a.jsonl", "1\n");
    let (mut one, mut two) = (server.tab(), server.tab());
    // A page that has not said `hello` does not know the file.
    let mut silent = server.silent_tab();
    let file = one.open(&path);
    for (at, step) in [
        json!({ "kind": "add", "text": "a == 1" }),
        json!({ "kind": "add", "text": " b == 1 ", "parent": 1 }),
        json!({ "kind": "add", "text": "a == 1", "rest": true }),
        json!({ "kind": "rename", "stage": 1, "name": "errors" }),
        json!({ "kind": "edit", "stage": 3, "text": "a == 2" }),
        json!({ "kind": "rename", "stage": 1 }),
        json!({ "kind": "delete", "stage": 1 }),
    ]
    .into_iter()
    .enumerate()
    {
        let is_add = step["kind"] == "add";
        // The one that asks is another one each time.
        let (asks, hears) = if at % 2 == 0 {
            (&mut one, &mut two)
        } else {
            (&mut two, &mut one)
        };
        let answer = change(asks, &file, &top(), step.clone());
        let id = is_add.then(|| json!(at + 1));
        assert_eq!(answer.get("stage"), id.as_ref(), "{step}");
        let expected = match at {
            0 => json!([{ "id": 1, "text": "a == 1" }]),
            1 => json!([{ "id": 1, "text": "a == 1" }, { "id": 2, "parent": 1, "text": "b == 1" }]),
            2 | 5 => json!([
                { "id": 1, "text": if at == 2 { "a == 1" } else { "a == 2" } },
                { "id": 2, "parent": 1, "text": "b == 1" },
                { "id": 3, "text": if at == 2 { "a == 1" } else { "a == 2" }, "rest": true },
            ]),
            3 | 4 => json!([
                { "id": 1, "name": "errors", "text": if at == 3 { "a == 1" } else { "a == 2" } },
                { "id": 2, "parent": 1, "text": "b == 1" },
                { "id": 3, "text": if at == 3 { "a == 1" } else { "a == 2" }, "rest": true },
            ]),
            _ => json!([{ "id": 3, "text": "a == 2", "rest": true }]),
        };
        assert_eq!(answer["stages"], expected, "{step}");
        let mut event = hears.event("stages.updated");
        assert_eq!(event["stages"].take(), expected, "{step}");
        assert_eq!((&event["file"], &event["container"]), (&file["id"], &top()));
        assert!(!has_news(asks), "{step}: the one that asks has its answer");
        assert_eq!(get(hears, &file, &top()), expected);
    }
    assert!(!has_news(&mut silent));
}

#[test]
fn a_stage_that_is_there_is_no_news() {
    let server = Place::new().start_with(&[], hooks());
    let path = server.write("a.jsonl", "1\n");
    let (mut one, mut two) = (server.tab(), server.tab());
    let file = one.open(&path);
    assert_eq!(add(&mut one, &file, &top(), None, "a == 1"), 1);
    assert_eq!(add(&mut two, &file, &top(), None, " a == 1"), 1);
    two.event("stages.updated");
    // An edit to what is there, and the name that it has.
    for step in [
        json!({ "kind": "edit", "stage": 1, "text": "a == 1 " }),
        json!({ "kind": "rename", "stage": 1 }),
    ] {
        let answer = change(&mut one, &file, &top(), step);
        assert_eq!(answer["stages"], json!([{ "id": 1, "text": "a == 1" }]));
    }
    assert!(!has_news(&mut one) && !has_news(&mut two));
}

#[test]
fn two_tabs_at_once() {
    let server = Place::new().start_with(&[], hooks());
    let path = server.write("a.jsonl", "1\n");
    let mut tabs = [server.tab(), server.tab()];
    let file = tabs[0].open(&path);
    let mut asked = Vec::new();
    for number in 0..50 {
        for (at, tab) in tabs.iter_mut().enumerate() {
            let add = json!({ "kind": "add", "text": format!("a == {}", number * 2 + at) });
            asked.push((at, tab.send("stages.change", step(&file, &top(), add))));
        }
    }
    // Each tab gets its answers, and all of the tree of the other one, in one order.
    let mut ids = Vec::new();
    let mut last = Vec::new();
    for (at, tab) in tabs.iter_mut().enumerate() {
        let mut answers = 0;
        let mut count = 0;
        let mut tree = Value::Null;
        while answers < 50 || count < 100 {
            let mut message = tab.next_that("a tree", |message| message["stages"].is_array());
            if let Some(id) = message.get("re") {
                assert!(asked.contains(&(at, id.as_u64().expect("a number"))));
                answers += 1;
                ids.push(message["stage"].as_u64().expect("an id"));
            }
            tree = message["stages"].take();
            let now = tree.as_array().map_or(0, Vec::len);
            assert!(now > count, "an older tree came later");
            count = now;
        }
        last.push(tree);
    }
    ids.sort_unstable();
    assert_eq!(ids, (1..=100).collect::<Vec<_>>());
    assert_eq!(last[0], last[1]);
    assert_eq!(get(&mut tabs[0], &file, &top()), last[0]);
}

#[test]
fn a_wrong_filter_becomes_no_stage() {
    let server = Place::new().start_with(&[], hooks());
    let path = server.write("a.jsonl", "1\n");
    let (mut one, mut two) = (server.tab(), server.tab());
    let file = one.open(&path);
    add(&mut one, &file, &top(), None, "a == 1");
    two.event("stages.updated");
    for (text, code, message, span) in [
        ("  a ==", "filter", None, Some((6, 6))),
        ("a matches /(?=b)/", "regex", None, Some((10, 17))),
        ("", "filter", Some("A stage needs a filter"), None),
        (" \t", "filter", Some("A stage needs a filter"), None),
    ] {
        for step_of in [
            json!({ "kind": "add", "text": text }),
            json!({ "kind": "edit", "stage": 1, "text": text }),
        ] {
            let error = refused(&mut one, "stages.change", step(&file, &top(), step_of));
            assert_eq!(error["code"], code, "{error}");
            if let Some(message) = message {
                assert_eq!(error["message"], message);
            }
            let span = span.map(|(start, end)| json!({ "start": start, "end": end }));
            assert_eq!(error.get("span"), span.as_ref(), "{error}");
            assert_eq!(error.get("link"), None, "{error}");
        }
    }
    let long = json!({ "kind": "add", "text": "a".repeat((1 << 20) + 1) });
    let error = refused(&mut one, "stages.change", step(&file, &top(), long));
    assert_eq!(error["message"], "This filter is too long");
    for (step_of, code) in [
        (json!({ "kind": "delete", "stage": 2 }), "stage_refused"),
        (
            json!({ "kind": "rename", "stage": 1, "name": "a\nb" }),
            "bad_name",
        ),
    ] {
        let error = refused(&mut one, "stages.change", step(&file, &top(), step_of));
        assert_eq!(error["code"], code);
    }
    assert!(!has_news(&mut two));
    let left = get(&mut two, &file, &top());
    assert_eq!(left, json!([{ "id": 1, "text": "a == 1" }]));
}

#[test]
fn trees_belong_to_a_container() {
    let server = Place::new().start_with(&[], hooks());
    let mut tab = server.tab();
    let document = r#"{"orders":[1],"users":[2]}"#;
    let files = ["a.json", "b.json"].map(|name| {
        let path = server.write(name, document);
        tab.open(&path)
    });
    let lists = [top(), json!(["1"]), json!(["14"])];
    let mut all = Vec::new();
    for file in &files {
        for list in &lists {
            let text = format!("a == {}", all.len());
            // The ids begin anew in each.
            assert_eq!(add(&mut tab, file, list, None, &text), 1);
            all.push((file, list, text));
        }
    }
    for (file, list, text) in &all {
        assert_eq!(texts(&get(&mut tab, file, list)), [text]);
    }
}

#[test]
fn a_page_that_is_loaded_again_finds_the_tree() {
    let server = Place::new().start_with(&[], hooks());
    let path = server.write("a.jsonl", "1\n");
    let mut tab = server.tab();
    let file = tab.open(&path);
    let first = add(&mut tab, &file, &top(), None, "a == 1");
    add(&mut tab, &file, &top(), Some(&first), "b == 1");
    let before = get(&mut tab, &file, &top());
    drop(tab);
    let (mut tab, hello) = server.greeted_tab();
    assert_eq!(get(&mut tab, &hello["files"][0], &top()), before);
    assert_eq!(add(&mut tab, &file, &top(), None, "c == 1"), 3);
}

/// A line of JSON and a document at once, so it can be read as both kinds.
const TWO_KINDS: &str = "[1]\n";

#[test]
fn a_closed_file_has_no_tree() {
    for has_session in [false, true] {
        let place = Place::new();
        let path = place.write("a.jsonl", TWO_KINDS);
        let args: &[&str] = if has_session {
            &["--session", "a"]
        } else {
            &[]
        };
        let server = place.start_with(args, hooks());
        let mut tab = server.tab();
        let told = [json!([{ "id": 1, "text": "a == 1" }]), json!([])];
        // In the file itself, and in the list in its first line.
        let inside = json!(["0"]);
        let made = |tab: &mut Tab, file: &Value| {
            for list in [&top(), &inside] {
                add(tab, file, list, None, "a == 1");
            }
            if has_session {
                let stage = json!([{ "id": 1, "text": "a == 1", "fraction": 0.5 }]);
                let places = [top(), inside.clone()].map(|list| {
                    let mut place = place_in(&path, &list, 0.5);
                    place["stages"] = stage.clone();
                    place
                });
                save(tab, &path, &places);
            }
        };
        let trees =
            |tab: &mut Tab, file: &Value| [top(), inside.clone()].map(|at| get(tab, file, &at));

        let file = tab.open(&path);
        made(&mut tab, &file);
        tab.ask("file.close", json!({ "file": file["id"] }));
        let code = tab.refused("stages.get", of(&file, &top()));
        assert_eq!(code, "not_open");
        let file = tab.open(&path);
        assert_eq!(trees(&mut tab, &file), [told[1].clone(), told[1].clone()]);

        made(&mut tab, &file);
        tab.ask("file.reload", json!({ "file": file["id"] }));
        assert_eq!(
            trees(&mut tab, &file),
            [told[0].clone(), told[0].clone()],
            "{has_session}"
        );

        let other = json!({ "file": file["id"], "as": "json" });
        assert_eq!(tab.ask("file.reload", other)["file"]["kind"], "json");
        assert_eq!(trees(&mut tab, &file), [told[1].clone(), told[1].clone()]);
    }
}

#[test]
fn a_chain_as_one_text() {
    let server = Place::new().start_with(&[], hooks());
    let lines: String = (0..300)
        .map(|n| match n % 7 {
            0 => format!("{{\"n\":{n}, broken\n"),
            1 => format!("{{\"n\":{n},\"msg\":\"timeout\"}}\n"),
            _ => format!("{{\"n\":{n},\"msg\":\"ok\"}}\n"),
        })
        .collect();
    let path = server.write("a.jsonl", lines);
    let mut tab = server.tab();
    // It needs no open file.
    let chain = [
        ("$line > 20", false),
        ("n < 200", true),
        ("\"timeout\"", true),
    ];
    let within = json!(chain.map(|(text, rest)| json!({ "text": text, "rest": rest })));
    let text = tab.ask("stages.text", json!({ "within": within }))["text"].take();
    let links = chain.map(|(text, is_rest)| Link { text, is_rest });
    assert_eq!(text, joined_text(&links).expect("a text"));

    let file = tab.open(&path);
    let spec = json!({ "mode": "filter", "text": "", "within": within });
    let open = json!({ "file": file["id"], "container": [], "spec": spec });
    let stage = tab.ask("view.open", open)["view"].take();
    let copy = tab.filter(&file, text.as_str().expect("a text"));
    let counts = [stage, copy].map(|view| tab.counted(&view)["matched"].take());
    assert_eq!(counts[0], counts[1]);
    assert!(counts[0].as_u64() > Some(20), "{counts:?}");

    // Its copy is longer than a filter may be, has too many patterns, or is too deep.
    let long = format!("a == \"{}\"", "a".repeat((1 << 20) - 10));
    let many = format!("{} or \"b\"", ["$key matches /a/"; 60].join(" or "));
    let deep = format!("{}a{}", "(".repeat(199), ")".repeat(199));
    // Short tests, of which the copy names each one two times more.
    let short = format!("{} or \"b\"", vec!["a"; 20_000].join(" or "));
    for (text, length) in [(&long, 1), (&many, 1), (&deep, 1), (&short, 9)] {
        let link = json!({ "text": text, "rest": true });
        let within = json!({ "within": vec![link; length] });
        let error = refused(&mut tab, "stages.text", within);
        let said = (&error["code"], &error["message"]);
        let expected = json!("This chain is too long for one filter");
        assert_eq!(said, (&json!("filter"), &expected), "{}", &text[..20]);
        assert_eq!(error.get("link"), None);
    }
}

#[test]
fn a_wrong_link_of_a_copy_is_named() {
    let server = Server::new();
    let mut tab = server.tab();
    let sound = json!({ "text": "a == 1" });
    let wrong = json!({ "text": "a ==", "rest": true });
    let error = refused(&mut tab, "stages.text", json!({ "within": [sound, wrong] }));
    assert_eq!(
        (&error["code"], &error["link"]),
        (&json!("filter"), &json!(1))
    );
    assert_eq!(error["span"], json!({ "start": 4, "end": 4 }));
    let error = refused(
        &mut tab,
        "stages.text",
        json!({ "within": vec![sound; 21] }),
    );
    let said = (&error["code"], &error["message"]);
    let expected = "A chain has at most 20 stages";
    assert_eq!(said, (&json!("stage_refused"), &json!(expected)));
    let error = refused(&mut tab, "stages.text", json!({ "within": [] }));
    let said = (&error["code"], &error["message"]);
    assert_eq!(said, (&json!("filter"), &json!("A stage needs a filter")));
    assert_eq!(error.get("link"), None);
}

#[test]
fn read_only_has_stages() {
    let place = Place::new();
    place.write("a.jsonl", "1\n");
    let server = place.start_with(&["--read-only", "a.jsonl"], hooks());
    let (mut tab, hello) = server.greeted_tab();
    assert_eq!(hello["readOnly"], true);
    let file = &hello["files"][0];
    assert_eq!(add(&mut tab, file, &top(), None, "a == 1"), 1);
    assert_eq!(texts(&get(&mut tab, file, &top())), ["a == 1"]);
    let within = json!({ "within": [{ "text": " a == 1 " }] });
    assert_eq!(tab.ask("stages.text", within)["text"], "a == 1");
}
