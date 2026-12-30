//! `stages.*` over the socket, and the trees that a session keeps (design spec, section 8b).

mod support;

use std::sync::Arc;

use bigjson::server::testing::{Gate, Hooks};
use bigjson_core::cond::{Link, joined_text};
use bigjson_core::profile::Profile;
use bigjson_text::filters;
use bigjson_text::stages;
use serde_json::{Value, json};
use support::program::Program;
use support::server::{OpenAtEnd, Place, Server, wait_until};
use support::session::{
    all_in, forge, hello_that, id_of, indexed, place_in, save, state, state_in, state_of,
};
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

/// Opens a file and waits until it is read to its end: before that, a list in it can be one
/// that is not there yet.
fn opened(tab: &mut Tab, path: &str) -> Value {
    let file = tab.open(path);
    tab.indexed(&file);
    file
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
        ("", "filter", Some(stages::NEEDS_FILTER.as_str()), None),
        (" \t", "filter", Some(stages::NEEDS_FILTER.as_str()), None),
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
    assert_eq!(error["message"], filters::TOO_LONG.as_str());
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
        opened(&mut tab, &path)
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

        let file = opened(&mut tab, &path);
        made(&mut tab, &file);
        tab.ask("file.close", json!({ "file": file["id"] }));
        let code = tab.refused("stages.get", of(&file, &top()));
        assert_eq!(code, "not_open");
        let file = opened(&mut tab, &path);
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
    let links = chain.map(|(text, is_rest)| Link {
        text,
        is_rest,
        is_search: false,
    });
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
        let expected = json!(stages::TOO_LONG_FOR_ONE_FILTER.as_str());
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
    let expected = stages::chain_too_deep(20);
    assert_eq!(said, (&json!("stage_refused"), &json!(expected.as_str())));
    let error = refused(&mut tab, "stages.text", json!({ "within": [] }));
    let said = (&error["code"], &error["message"]);
    let needed = stages::NEEDS_FILTER.as_str();
    assert_eq!(said, (&json!("filter"), &json!(needed)));
    assert_eq!(error.get("link"), None);
}

/// The language of filters cannot say exactly what a search finds.
#[test]
fn a_chain_as_text_has_no_search() {
    let server = Server::new();
    let mut tab = server.tab();
    let filter = json!({ "text": "a == 1" });
    for text in ["x", " "] {
        let search = json!({ "text": text, "search": true });
        for within in [
            json!([search]),
            json!([search, filter]),
            json!([filter, search]),
        ] {
            let code = tab.refused("stages.text", json!({ "within": within }));
            assert_eq!(code, "bad_request", "{within}");
        }
    }
    let answer = tab.ask("stages.text", json!({ "within": [filter] }));
    assert_eq!(answer["text"], "a == 1");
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

// ------------------------------------------------------------------------ in a session

const SESSION: [&str; 2] = ["--session", "a"];

/// The view of the open session.
fn view_of(tab: &mut Tab) -> Value {
    tab.ask("hello", json!({}))["session"]["view"].take()
}

/// The places of a file in the open session.
fn places_of(tab: &mut Tab, path: &str) -> Vec<Value> {
    let view = view_of(tab);
    let places = view["places"].as_array().expect("a list").iter();
    let of_file = places.filter(|place| place["file"] == path);
    of_file.cloned().collect()
}

/// A place with a stage on the screen, a filter in the bar, and an anchor. `stages` are
/// those of the server; each gets a place of its own, with a share that JSON keeps exactly.
fn with_tree(path: &str, container: &Value, stages: &Value, shown: u64) -> Value {
    let mut place = place_in(path, container, 0.25);
    place["filter"] = "z == 1".into();
    place["anchor"] = json!({ "id": "0", "line": 0, "px": 1.5 });
    let stages = stages.as_array().expect("a list").iter();
    let stages = stages.map(|stage| {
        let mut stage = stage.clone();
        let id = stage["id"].as_u64().expect("a number");
        stage["anchor"] = json!({ "id": "0", "line": id, "px": 0.5 });
        stage["fraction"] = json!(id as f64 / 64.0);
        stage
    });
    place["stages"] = stages.collect();
    place["stage"] = shown.into();
    place
}

/// Makes a tree of three stages, the last one a rest, and gives it.
fn make_tree(tab: &mut Tab, file: &Value, container: &Value) -> Value {
    let first = add(tab, file, container, None, "a == 1");
    let child = add(tab, file, container, Some(&first), "b == 1");
    let named = json!({ "kind": "rename", "stage": child, "name": "second" });
    change(tab, file, container, named);
    let rest = json!({ "kind": "add", "text": "b == 1", "parent": first, "rest": true });
    change(tab, file, container, rest)["stages"].take()
}

/// The container of a member of a document, by the offset of the member.
fn member(text: &str, name: &str) -> Value {
    let at = text.find(&format!("\"{name}\"")).expect("the member");
    json!([at.to_string()])
}

/// A server with the session `a` and these files, which are indexed. Gives the files, too.
fn with_session(files: &[(&str, &str)]) -> (Server, Tab, Vec<Value>) {
    let place = Place::new();
    for (name, text) in files {
        place.write(name, text);
    }
    let names: Vec<_> = files.iter().map(|(name, _)| *name).collect();
    let server = place.start_with(&[&SESSION[..], &names].concat(), hooks());
    let files = indexed(&server)["files"].take();
    let tab = server.tab();
    (server, tab, files.as_array().expect("a list").clone())
}

fn path_of(file: &Value) -> &str {
    file["path"].as_str().expect("a path")
}

#[test]
fn a_tree_comes_back() {
    let (server, mut tab, files) = with_session(&[("a.jsonl", "1\n")]);
    let (file, path) = (&files[0], path_of(&files[0]));
    let tree = make_tree(&mut tab, file, &top());
    assert_eq!(tree.as_array().map(Vec::len), Some(3));
    let place = with_tree(path, &top(), &tree, 2);
    save(&mut tab, path, std::slice::from_ref(&place));

    // Left and opened in the page.
    let id = id_of(&mut tab, "a");
    tab.ask("session.open", json!({ "session": null }));
    let answer = tab.ask("session.open", json!({ "session": id }));
    let expected = json!({ "active": path, "places": [place] });
    assert_eq!(answer["session"]["view"], expected);
    let file = tab.ask("hello", json!({}))["files"][0].take();
    assert_eq!(get(&mut tab, &file, &top()), tree);
    drop(tab);

    // In a new start. The first thing that a page does can be a change.
    let server = server.stop().start_with(&SESSION, hooks());
    let (mut tab, hello) = server.greeted_tab();
    assert_eq!(hello["session"]["view"], expected);
    let file = &hello["files"][0];
    assert_eq!(add(&mut tab, file, &top(), None, "c == 1"), 4);
    assert_eq!(
        texts(&get(&mut tab, file, &top())),
        ["a == 1", "b == 1", "b == 1", "c == 1"]
    );
}

#[test]
fn a_tab_that_is_behind_brings_nothing_back() {
    let gate = Gate::new();
    let held = gate.clone();
    let place = Place::new();
    let path = place.write("a.jsonl", "1\n");
    let hooks = Hooks {
        before_request: Some(Arc::new(move |op| {
            if op == "session.save" {
                held.wait(&bigjson_core::cancel::Cancel::new());
            }
        })),
        ..hooks()
    };
    let server = place.start_with(&["--session", "a", "a.jsonl"], hooks);
    let _open = OpenAtEnd(gate.clone());
    let (mut one, hello) = server.greeted_tab();
    let mut two = server.tab();
    let file = &hello["files"][0];
    let tree = make_tree(&mut one, file, &top());
    let old = with_tree(&path, &top(), &tree, 2);
    let view = json!({ "active": path, "places": [old] });
    let saved = two.send("session.save", json!({ "view": view }));
    wait_until("the save at the gate", || gate.waiting() == 1);
    change(
        &mut one,
        file,
        &top(),
        json!({ "kind": "delete", "stage": 2 }),
    );
    gate.open();
    assert_eq!(two.answer(saved).get("ev"), None);

    let mut expected = old.clone();
    expected["stages"].as_array_mut().expect("a list").remove(1);
    // The one on the screen was the deleted one.
    expected.as_object_mut().expect("an object").remove("stage");
    assert_eq!(view_of(&mut one)["places"], json!([expected]));
    assert_eq!(texts(&get(&mut two, file, &top())), ["a == 1", "b == 1"]);
    drop((one, two));
    let place = server.stop();
    assert_eq!(
        state(&place)["view"]["places"][0]["stages"],
        expected["stages"]
    );
}

#[test]
fn a_tree_of_another_tab_stays() {
    let text = r#"{"orders":[1,2],"users":[3]}"#;
    let (server, mut one, files) = with_session(&[("x.json", text), ("y.json", "[1]")]);
    let (x, y) = (&files[0], path_of(&files[1]));
    let orders = member(text, "orders");
    let tree = make_tree(&mut one, x, &orders);
    let of_x = [
        place_in(path_of(x), &top(), 0.75),
        place_in(path_of(x), &member(text, "users"), 0.5),
        with_tree(path_of(x), &orders, &tree, 3),
    ];
    save(&mut one, path_of(x), &of_x);
    assert_eq!(places_of(&mut one, path_of(x)), of_x);

    // Another tab, which shows nothing of X.
    let mut two = server.tab();
    save(&mut two, y, &[place_in(y, &top(), 0.0)]);
    assert_eq!(places_of(&mut one, path_of(x)), of_x);
    // Then only the top of X. A place without a tree goes with that, as before.
    let new = place_in(path_of(x), &top(), 0.125);
    save(&mut two, y, &[place_in(y, &top(), 0.0), new.clone()]);
    let expected = [new, of_x[2].clone()];
    assert_eq!(places_of(&mut one, path_of(x)), expected);

    drop((one, two));
    let server = server.stop().start_with(&SESSION, hooks());
    let mut tab = server.tab();
    assert_eq!(places_of(&mut tab, path_of(x)), expected);
}

#[test]
fn a_tree_survives_a_kill() {
    let place = Place::new();
    let path = place.write("a.jsonl", "1\n");
    let program = Program::start(place, &["--session", "a", "a.jsonl"]);
    let (mut tab, hello) = program.greeted_tab();
    let file = &hello["files"][0];
    let mut parent = None;
    for number in 1..=50 {
        let text = format!("a == {number}");
        let id = add(&mut tab, file, &top(), parent.as_ref(), &text);
        // Five branches of ten stages.
        parent = (number % 10 > 0).then_some(id);
    }
    let tree = get(&mut tab, file, &top());
    let saved = with_tree(&path, &top(), &tree, 37);
    save(&mut tab, &path, std::slice::from_ref(&saved));
    let place = Arc::clone(&program.place);
    wait_until("the tree on the disk", || {
        let state = state(&place);
        let stages = state.pointer("/view/places/0/stages");
        stages
            .and_then(Value::as_array)
            .is_some_and(|stages| stages.len() == 50)
    });
    // It gets no chance to write.
    drop(program);

    let program = Program::start(place, &SESSION);
    let (mut tab, hello) = program.greeted_tab();
    assert_eq!(hello["session"]["view"]["places"], json!([saved]));
    assert_eq!(get(&mut tab, &hello["files"][0], &top()), tree);
}

#[test]
fn a_new_session_takes_the_trees() {
    let place = Place::new();
    let path = place.write("a.jsonl", "1\n");
    let server = place.start_with(&["a.jsonl"], hooks());
    let (mut tab, hello) = server.greeted_tab();
    let file = &hello["files"][0];
    // Made without a session: the first save has it.
    let tree = make_tree(&mut tab, file, &top());
    let create = |name: &str| json!({ "name": name, "files": "current" });
    tab.ask("session.create", create("one"));
    save(&mut tab, &path, &[place_in(&path, &top(), 0.25)]);
    let kept = view_of(&mut tab)["places"][0]["stages"].take();
    let texts_of = |stages: &Value| texts(stages).join(", ");
    assert_eq!(texts_of(&kept), texts_of(&tree));

    let saved = with_tree(&path, &top(), &tree, 2);
    save(&mut tab, &path, std::slice::from_ref(&saved));
    let answer = tab.ask("session.create", create("two"));
    assert_eq!(answer["session"]["view"]["places"], json!([saved]));
    assert_eq!(get(&mut tab, file, &top()), tree);
    let id = id_of(&mut tab, "two");
    tab.ask(
        "session.duplicate",
        json!({ "session": id, "name": "three" }),
    );

    let sessions = server.place.folders().sessions;
    let mut names = Vec::new();
    for folder in all_in(&sessions) {
        let state = state_in(&folder);
        assert_eq!(state["view"]["places"], json!([saved]), "{}", state["name"]);
        names.push(state["name"].clone());
    }
    names.sort_by_key(ToString::to_string);
    assert_eq!(names, ["one", "three", "two"]);
}

#[test]
fn the_last_stage_stays_deleted() {
    let (server, mut tab, files) = with_session(&[("a.jsonl", "1\n"), ("b.json", "[1]")]);
    let (file, path, other) = (&files[0], path_of(&files[0]), path_of(&files[1]));
    add(&mut tab, file, &top(), None, "a == 1");
    let tree = get(&mut tab, file, &top());
    save(&mut tab, path, &[with_tree(path, &top(), &tree, 1)]);
    change(
        &mut tab,
        file,
        &top(),
        json!({ "kind": "delete", "stage": 1 }),
    );
    // The place is at the top and unmoved: the page sends nothing of it.
    save(&mut tab, other, &[place_in(other, &top(), 0.0)]);
    let has_none = |tab: &mut Tab| {
        let places = places_of(tab, path);
        assert!(places.iter().all(|place| place.get("stages").is_none()));
        assert!(places.iter().all(|place| place.get("stage").is_none()));
    };
    has_none(&mut tab);
    assert_eq!(get(&mut tab, file, &top()), json!([]));
    drop(tab);
    let server = server.stop().start_with(&SESSION, hooks());
    let (mut tab, hello) = server.greeted_tab();
    has_none(&mut tab);
    let file = hello["files"].as_array().expect("a list").iter();
    let file = file
        .into_iter()
        .find(|file| file["path"] == path)
        .expect("it is open");
    assert_eq!(get(&mut tab, file, &top()), json!([]));
}

/// Both lists of `data` in the first text, and only `orders` in the second one, elsewhere.
const BEFORE: &str = r#"{"meta":1,"data":{"orders":[1,2],"users":[3]}}"#;
const AFTER: &str = r#"{"meta":[1,2,3,4,5,6],"data":{"items":[1],"orders":[1,2,3]}}"#;

/// A list in `data`.
fn in_data(text: &str, name: &str) -> Value {
    let mut path = member(text, "data");
    path.as_array_mut().expect("a list").push(name.into());
    path
}

/// The session `a` with a tree in the document, and in each of its lists. Gives the places,
/// too.
fn with_three_trees() -> (Server, Tab, Value, Vec<Value>) {
    let (server, mut tab, mut files) = with_session(&[("a.json", BEFORE)]);
    let file = files.remove(0);
    let lists = [top(), in_data(BEFORE, "orders"), in_data(BEFORE, "users")];
    let places = lists.iter().map(|list| {
        let tree = make_tree(&mut tab, &file, list);
        with_tree(path_of(&file), list, &tree, 2)
    });
    let places: Vec<_> = places.collect();
    save(&mut tab, path_of(&file), &places);
    (server, tab, file, places)
}

/// What is left of these places in `AFTER`.
fn moved(places: &[Value]) -> Vec<Value> {
    let mut left = places[..2].to_vec();
    left[1]["container"] = in_data(AFTER, "orders");
    for place in &mut left {
        place.as_object_mut().expect("an object").remove("anchor");
        for stage in place["stages"].as_array_mut().expect("a list") {
            stage.as_object_mut().expect("an object").remove("anchor");
        }
    }
    left
}

/// Asks for all lists of before and after.
fn assert_moved(tab: &mut Tab, file: &Value) {
    let tree = ["a == 1", "b == 1", "b == 1"];
    for list in [top(), in_data(AFTER, "orders")] {
        assert_eq!(texts(&get(tab, file, &list)), tree, "{list}");
    }
    for list in [
        in_data(BEFORE, "orders"),
        in_data(BEFORE, "users"),
        in_data(AFTER, "users"),
    ] {
        assert_eq!(get(tab, file, &list), json!([]), "{list}");
    }
}

fn reload(tab: &mut Tab, file: &Value) {
    tab.ask("file.reload", json!({ "file": file["id"] }));
}

#[test]
fn a_reload_keeps_the_tree() {
    let (server, mut tab, file, places) = with_three_trees();
    server.write("a.json", AFTER);
    reload(&mut tab, &file);
    assert_moved(&mut tab, &file);
    let expected = moved(&places);
    // The answer of a reload comes just before the session knows where its lists are.
    hello_that(&mut tab, "the places of the new file", |hello| {
        hello["session"]["view"]["places"] == json!(expected)
            // And the pages look for theirs.
            && hello["files"][0]["moved"] == 1
    });
    drop(tab);
    let place = server.stop();
    let stages = |place: &Value| place["stages"].clone();
    let written = state(&place)["view"]["places"].take();
    let written = written.as_array().expect("a list").iter().map(stages);
    let expected = expected.iter().map(stages);
    assert_eq!(written.collect::<Vec<_>>(), expected.collect::<Vec<_>>());
}

#[test]
fn a_tree_goes_with_a_list_that_is_gone() {
    let (server, mut tab, file, places) = with_three_trees();
    server.write("a.json", AFTER);
    reload(&mut tab, &file);
    // A tab that has not heard of it.
    save(&mut tab, path_of(&file), &places);
    assert_moved(&mut tab, &file);
    let users = in_data(BEFORE, "users");
    let kept = places_of(&mut tab, path_of(&file));
    let of_users = kept.iter().filter(|place| place["container"] == users);
    assert!(
        of_users.clone().all(|place| place.get("stages").is_none()),
        "{kept:?}"
    );
    let with_trees = kept.iter().filter(|place| place.get("stages").is_some());
    assert_eq!(with_trees.count(), 2, "{kept:?}");
}

#[test]
fn a_reload_moves_a_tree_that_nobody_has_opened() {
    let (server, tab, file, places) = with_three_trees();
    drop(tab);
    let server = server.stop().start_with(&SESSION, hooks());
    indexed(&server);
    let mut tab = server.tab();
    let file = json!({ "id": 1, "path": file["path"] });
    // Nobody has asked for a tree yet.
    server.write("a.json", AFTER);
    reload(&mut tab, &file);
    save(&mut tab, path_of(&file), &places);
    assert_moved(&mut tab, &file);
    let kept = places_of(&mut tab, path_of(&file));
    let with_trees = kept.iter().filter(|place| place.get("stages").is_some());
    let lists: Vec<_> = with_trees.map(|place| &place["container"]).collect();
    assert_eq!(lists, [&top(), &in_data(AFTER, "orders")]);
}

#[test]
fn a_reload_without_a_session() {
    let server = Place::new().start_with(&[], hooks());
    let path = server.write("a.json", BEFORE);
    let mut tab = server.tab();
    let file = opened(&mut tab, &path);
    let lists = [top(), in_data(BEFORE, "orders"), in_data(BEFORE, "users")];
    for list in &lists {
        make_tree(&mut tab, &file, list);
    }
    server.write("a.json", AFTER);
    reload(&mut tab, &file);
    let left = lists.map(|list| texts(&get(&mut tab, &file, &list)).len());
    assert_eq!(left, [3, 0, 0]);
    assert_eq!(get(&mut tab, &file, &in_data(AFTER, "orders")), json!([]));
}

#[test]
fn a_changed_file_keeps_its_tree() {
    let (server, tab, file, places) = with_three_trees();
    drop(tab);
    let place = server.stop();
    place.write("a.json", AFTER);
    let server = place.start_with(&SESSION, hooks());
    let (mut tab, hello) = server.greeted_tab();
    assert_moved(&mut tab, &hello["files"][0]);
    assert_eq!(places_of(&mut tab, path_of(&file)), moved(&places));
}

#[test]
fn a_state_of_somebody_else_is_checked() {
    let place = Place::new();
    let path = place.write("p/a.jsonl", "1\n");
    let sessions = place.path("p/sessions");
    let mut state = state_of("one", &["./a.jsonl"]);
    let stage = |id: u64, text: &str| json!({ "id": id, "text": text, "fraction": 0.5 });
    let below = |parent: u64, id, text| {
        let mut stage = stage(id, text);
        stage["parent"] = parent.into();
        stage
    };
    let mut named = stage(4, "c == 1");
    named["name"] = "a\nb".into();
    let mut kept = place_in("./a.jsonl", &top(), 0.5);
    kept["stages"] = json!([
        stage(1, "a == 1"),
        stage(1, "b == 1"),
        stage(0, "b == 1"),
        below(9, 2, "b == 1"),
        below(2, 3, "b == 1"),
        named,
        stage(5, " "),
        stage(6, "c == 1"),
        stage(u32::MAX.into(), "a =="),
    ]);
    kept["stage"] = 2.into();
    state["view"] = json!({ "active": "./a.jsonl", "places": [kept] });
    forge(&sessions, "one-12345678", &state);
    let folder = sessions.to_str().expect("a path").to_owned();
    let server = place.start_with(&["--session-dir", &folder, "--session", "one"], hooks());
    let (mut tab, hello) = server.greeted_tab();
    // Below the folder around it, so it is opened on sight.
    let file = &hello["files"][0];
    let sound = [
        stage(1, "a == 1"),
        stage(4, "c == 1"),
        stage(u32::MAX.into(), "a =="),
    ];
    let mut expected = place_in(&path, &top(), 0.5);
    expected["stages"] = json!(sound);
    assert_eq!(hello["session"]["view"]["places"], json!([expected]));
    assert_eq!(
        texts(&get(&mut tab, file, &top())),
        ["a == 1", "c == 1", "a =="]
    );
    // One that does not parse shows when its view is opened.
    let within = json!([{ "text": "a == 1" }, { "text": "a ==" }]);
    let spec = json!({ "mode": "filter", "text": "", "within": within });
    let open = json!({ "file": file["id"], "container": [], "spec": spec });
    let error = refused(&mut tab, "view.open", open);
    assert_eq!(
        (&error["code"], &error["link"]),
        (&json!("filter"), &json!(1))
    );
    let more = json!({ "kind": "add", "text": "d == 1" });
    let error = refused(&mut tab, "stages.change", step(file, &top(), more));
    assert_eq!(error["code"], "stage_refused");
}

/// Places of a file that are in a session are lists that it has, whatever a page asks for.
#[test]
fn a_list_that_is_not_there_has_no_stages() {
    let text = r#"{"orders":[1,2],"users":[3]}"#;
    let (_server, mut tab, files) = with_session(&[("x.json", text)]);
    let (file, path) = (&files[0], path_of(&files[0]));
    let places = [top(), member(text, "orders"), member(text, "users")];
    let places = places.map(|list| place_in(path, &list, 0.25));
    save(&mut tab, path, &places);
    let none: Vec<_> = (0..25)
        .map(|number| json!([(1_000 + number).to_string()]))
        .collect();
    let open = |list: &Value| json!({ "file": file["id"], "container": list, "spec": null });
    for list in none.iter().chain([&json!(["1", "deeper"]), &json!(["x"])]) {
        assert_eq!(get(&mut tab, file, list), json!([]));
        let as_a_view = tab.refused("view.open", open(list));
        let add = json!({ "kind": "add", "text": "a == 1" });
        let code = tab.refused("stages.change", step(file, list, add));
        assert_eq!((&*code, &*as_a_view), ("container_gone", "container_gone"));
        let delete = json!({ "kind": "delete", "stage": 1 });
        let code = tab.refused("stages.change", step(file, list, delete));
        assert_eq!(code, "stage_refused");
    }
    let users = member(text, "users");
    add(&mut tab, file, &users, None, "a == 1");
    save(&mut tab, path, &places);
    let kept = places_of(&mut tab, path);
    let lists: Vec<_> = kept.iter().map(|place| &place["container"]).collect();
    assert_eq!(lists, [&top(), &member(text, "orders"), &users]);
    assert_eq!(kept[2]["stages"][0]["text"], "a == 1");
}

/// A tree gets a place in the session also when no page has ever sent one for its list.
#[test]
fn a_tree_that_no_page_names_is_saved() {
    let text = r#"{"orders":[1,2],"users":[3]}"#;
    let (server, mut tab, files) = with_session(&[("x.json", text)]);
    let (file, path) = (&files[0], path_of(&files[0]));
    let orders = member(text, "orders");
    let tree = make_tree(&mut tab, file, &orders);
    save(&mut tab, path, &[place_in(path, &top(), 0.25)]);
    let kept = places_of(&mut tab, path);
    let lists: Vec<_> = kept.iter().map(|place| &place["container"]).collect();
    assert_eq!(lists, [&top(), &orders]);
    drop(tab);
    let server = server.stop().start_with(&SESSION, hooks());
    let (mut tab, hello) = server.greeted_tab();
    assert_eq!(get(&mut tab, &hello["files"][0], &orders), tree);
}

const TWO_LISTS: &str = r#"{"orders":[1,2],"users":[3]}"#;

/// Trees of one stage in lists that `TWO_LISTS` does not have, as a page or a state has them.
fn of_no_list(path: &str, from: u64, count: u64) -> Vec<Value> {
    let place = |number: u64| {
        let stages = json!([{ "id": 1, "text": "n == 1" }]);
        with_tree(path, &json!([number.to_string()]), &stages, 1)
    };
    (from..from + count).map(place).collect()
}

/// The lists of the places of a file, each with whether it has stages.
fn kept(tab: &mut Tab, path: &str) -> Vec<(Value, bool)> {
    let places = places_of(tab, path).into_iter();
    let kept = places.map(|place| (place["container"].clone(), place.get("stages").is_some()));
    kept.collect()
}

#[test]
fn a_save_brings_no_tree_of_a_list_that_is_not_there() {
    let (_server, mut tab, files) = with_session(&[("x.json", TWO_LISTS)]);
    let (file, path) = (&files[0], path_of(&files[0]));
    let [orders, users] = ["orders", "users"].map(|name| member(TWO_LISTS, name));
    let real = [&top(), &orders, &users].map(|list| place_in(path, list, 0.25));
    add(&mut tab, file, &users, None, "a == 1");
    for round in 0..8 {
        let wrong = of_no_list(path, 1_000 + round * 18, 18);
        save(&mut tab, path, &wrong);
        assert_eq!(get(&mut tab, file, &orders), json!([]));
        for place in &wrong {
            assert_eq!(get(&mut tab, file, &place["container"]), json!([]));
        }
        let kept = kept(&mut tab, path);
        assert!(
            kept.iter()
                .all(|(list, has_tree)| *has_tree == (*list == users)),
            "{kept:?}"
        );
    }
    save(&mut tab, path, &real);
    let expected = [(top(), false), (orders.clone(), false), (users, true)];
    assert_eq!(kept(&mut tab, path), expected);
    assert_eq!(add(&mut tab, file, &orders, None, "a == 1"), 1);
}

#[test]
fn a_late_save_of_a_file_that_is_another_one() {
    let (server, mut one, files) = with_session(&[("x.json", TWO_LISTS)]);
    let mut two = server.tab();
    let path = path_of(&files[0]);
    let orders = member(TWO_LISTS, "orders");
    let tree = make_tree(&mut one, &files[0], &orders);
    let old = [
        place_in(path, &top(), 0.25),
        with_tree(path, &orders, &tree, 2),
    ];
    save(&mut one, path, &old);
    one.ask("file.close", json!({ "file": files[0]["id"] }));
    server.write("x.json", r#"{"n":1,"users":[3]}"#);
    let file = opened(&mut one, path);
    assert_eq!(get(&mut one, &file, &orders), json!([]));
    save(&mut two, path, &old);
    assert_eq!(get(&mut one, &file, &orders), json!([]));
    assert_eq!(kept(&mut one, path), [(top(), false), (orders, false)]);
}

/// Every way on which a tree gets into the hub or into a session.
#[test]
fn no_way_brings_a_tree_of_a_list_that_is_not_there() {
    let place = Place::new();
    let path = place.write("p/x.json", TWO_LISTS);
    let sessions = place.path("p/sessions");
    let folder = sessions.to_str().expect("a path").to_owned();
    let [orders, users] = ["orders", "users"].map(|name| member(TWO_LISTS, name));
    let real = [&top(), &orders, &users].map(|list| place_in(&path, list, 0.25));
    let gone = json!(["1000"]);
    let expected = [
        (top(), false),
        (orders.clone(), true),
        (users.clone(), false),
    ];

    // A state from the disk, with as many places as there can be.
    let mut state = state_of("one", &["./x.json"]);
    let stages = json!([{ "id": 1, "text": "a == 1" }]);
    let mut places = vec![with_tree("./x.json", &orders, &stages, 1)];
    places.extend(of_no_list("./x.json", 1_000, 19));
    state["view"] = json!({ "active": "./x.json", "places": places });
    forge(&sessions, "one-12345678", &state);
    let args = ["--session-dir", &*folder, "--session", "one"];
    let server = place.start_with(&args, hooks());
    let file = indexed(&server)["files"][0].take();
    let mut tab = server.tab();
    assert_eq!(get(&mut tab, &file, &gone), json!([]));
    assert_eq!(texts(&get(&mut tab, &file, &orders)), ["a == 1"]);
    // Nobody has asked for the other ones.
    save(&mut tab, &path, &real);
    assert_eq!(kept(&mut tab, &path), expected);

    let there_is_none = |tab: &mut Tab, way: &str| {
        let file = tab.ask("hello", json!({}))["files"][0].take();
        for list in [&gone, &json!(["1001"]), &json!(["2000"])] {
            assert_eq!(get(tab, &file, list), json!([]), "{way}");
        }
        assert_eq!(texts(&get(tab, &file, &orders)), ["a == 1"], "{way}");
        assert_eq!(kept(tab, &path), expected, "{way}");
    };
    // A request.
    let change = json!({ "kind": "add", "text": "a == 1" });
    tab.refused("stages.change", step(&file, &gone, change));
    save(&mut tab, &path, &real);
    there_is_none(&mut tab, "a request");
    // A tab, with a tree that nobody knows, and one that has gone.
    let wrong = [of_no_list(&path, 1_000, 2), of_no_list(&path, 2_000, 1)].concat();
    save(&mut tab, &path, &wrong);
    save(&mut tab, &path, &real);
    there_is_none(&mut tab, "a save");
    // The file read again, before and after such a save.
    save(&mut tab, &path, &wrong);
    reload(&mut tab, &file);
    save(&mut tab, &path, &wrong);
    save(&mut tab, &path, &real);
    there_is_none(&mut tab, "a reload");
    // Another session from the open files, a copy of it, and that one opened.
    save(&mut tab, &path, &wrong);
    tab.ask(
        "session.create",
        json!({ "name": "two", "files": "current" }),
    );
    save(&mut tab, &path, &real);
    there_is_none(&mut tab, "a new session");
    let two = id_of(&mut tab, "two");
    tab.ask(
        "session.duplicate",
        json!({ "session": two, "name": "three" }),
    );
    let three = id_of(&mut tab, "three");
    tab.ask("session.open", json!({ "session": three }));
    indexed(&server);
    there_is_none(&mut tab, "another session");
}

/// As long as the index runs, nobody knows which lists a document has.
#[test]
fn trees_of_a_state_stay_until_the_index_has_ended() {
    let place = Place::new();
    let path = place.write("p/x.json", TWO_LISTS);
    let sessions = place.path("p/sessions");
    let folder = sessions.to_str().expect("a path").to_owned();
    let orders = member(TWO_LISTS, "orders");
    let mut state = state_of("one", &["./x.json"]);
    let stages = json!([{ "id": 1, "text": "a == 1" }]);
    let mut places = vec![with_tree("./x.json", &orders, &stages, 1)];
    places.extend(of_no_list("./x.json", 1_000, 2));
    state["view"] = json!({ "active": "./x.json", "places": places });
    forge(&sessions, "one-12345678", &state);
    let gate = Gate::new();
    let hooks = Hooks {
        index_gate: Some(gate.clone()),
        ..hooks()
    };
    let args = ["--session-dir", &*folder, "--session", "one"];
    let server = place.start_with(&args, hooks);
    let _open = OpenAtEnd(gate.clone());
    let (mut tab, hello) = server.greeted_tab();
    let file = &hello["files"][0];
    let real = [place_in(&path, &orders, 0.25), place_in(&path, &top(), 0.0)];
    save(&mut tab, &path, &real);
    for (list, text) in [
        (&orders, "a == 1"),
        (&json!(["1000"]), "n == 1"),
        (&json!(["1001"]), "n == 1"),
    ] {
        assert_eq!(texts(&get(&mut tab, file, list)), [text]);
    }
    // One that is not there can be deleted all the same.
    change(
        &mut tab,
        file,
        &json!(["1000"]),
        json!({ "kind": "delete", "stage": 1 }),
    );
    gate.open();
    tab.indexed(file);
    save(&mut tab, &path, &real);
    assert_eq!(get(&mut tab, file, &json!(["1001"])), json!([]));
    assert_eq!(texts(&get(&mut tab, file, &orders)), ["a == 1"]);
    assert_eq!(kept(&mut tab, &path), [(orders, true), (top(), false)]);
}

/// A list is as little there for its stages as it is for a view, and no page shows stages
/// without a view of their list.
#[test]
fn a_list_that_the_index_has_not_reached() {
    let place = Place::new();
    let path = place.write("p/x.json", TWO_LISTS);
    let sessions = place.path("p/sessions");
    let folder = sessions.to_str().expect("a path").to_owned();
    let orders = member(TWO_LISTS, "orders");
    let mut state = state_of("one", &["./x.json"]);
    let stages = json!([{ "id": 1, "text": "a == 1" }]);
    let places = [with_tree("./x.json", &orders, &stages, 1)];
    state["view"] = json!({ "active": "./x.json", "places": places });
    forge(&sessions, "one-12345678", &state);
    let gate = Gate::new();
    let hooks = Hooks {
        index_gate: Some(gate.clone()),
        ..hooks()
    };
    let args = ["--session-dir", &*folder, "--session", "one"];
    let server = place.start_with(&args, hooks);
    let _open = OpenAtEnd(gate.clone());
    let (mut tab, hello) = server.greeted_tab();
    let file = &hello["files"][0];
    let open = json!({ "file": file["id"], "container": orders, "spec": null });
    let steps = [
        json!({ "kind": "add", "text": "b == 1", "parent": 1 }),
        json!({ "kind": "edit", "stage": 1, "text": "a == 2" }),
        json!({ "kind": "rename", "stage": 1, "name": "errors" }),
    ];
    let as_a_view = refused(&mut tab, "view.open", open.clone());
    assert_eq!(as_a_view["code"], "container_gone");
    for step_of in &steps {
        let error = refused(
            &mut tab,
            "stages.change",
            step(file, &orders, step_of.clone()),
        );
        assert_eq!(error["code"], as_a_view["code"], "{step_of}");
        assert_eq!(error["message"], as_a_view["message"], "{step_of}");
    }
    // What the state has stays, and is told.
    assert_eq!(texts(&get(&mut tab, file, &orders)), ["a == 1"]);
    save(&mut tab, &path, &[place_in(&path, &top(), 0.0)]);
    assert_eq!(
        kept(&mut tab, &path),
        [(top(), false), (orders.clone(), true)]
    );

    gate.open();
    tab.indexed(file);
    tab.ask("view.open", open);
    for step_of in steps {
        change(&mut tab, file, &orders, step_of);
    }
    let tree = json!([
        { "id": 1, "name": "errors", "text": "a == 2" },
        { "id": 2, "parent": 1, "text": "b == 1" },
    ]);
    assert_eq!(get(&mut tab, file, &orders), tree);
}

/// More trees than a message takes. The page gets those for which there is room, the list on
/// the screen among them; the session and the server have all.
#[test]
fn a_page_gets_a_session_full_of_trees() {
    let lists: Vec<_> = (0..8).map(|number| format!("\"l{number}\":[1]")).collect();
    let text = format!("{{{}}}", lists.join(","));
    let (server, mut tab, files) = with_session(&[("a.json", &text)]);
    let (file, path) = (&files[0], path_of(&files[0]));
    let list = |number: usize| member(&text, &format!("l{number}"));
    // Each of these blanks takes six bytes in JSON.
    let filter = format!("a =={}1", "\u{b}".repeat((1 << 20) - 100));
    for number in 0..8 {
        add(&mut tab, file, &list(number), None, &filter);
    }
    save(&mut tab, path, &[place_in(path, &list(7), 0.5)]);

    let trees = |hello: &Value| {
        let places = hello["session"]["view"]["places"].as_array();
        let places = places.expect("a list").iter();
        let has_text = |stage: &Value| stage["text"].as_str().is_some_and(|text| !text.is_empty());
        let trees = places.filter(|place| place.pointer("/stages/0").is_some_and(has_text));
        trees
            .map(|place| place["container"].clone())
            .collect::<Vec<_>>()
    };
    let told = trees(&tab.ask("hello", json!({})));
    assert_eq!((told.len(), &told[0]), (6, &list(7)));
    // Of the other ones it knows where they were left.
    assert_eq!(kept(&mut tab, path).len(), 8);
    for number in 0..8 {
        let tree = get(&mut tab, file, &list(number));
        assert_eq!(tree.as_array().map(Vec::len), Some(1), "{number}");
    }
    // A page that knows six of them and saves only one. Nobody hears of a limit.
    save(&mut tab, path, &[place_in(path, &list(7), 0.25)]);
    tab.settle();
    assert!(tab.waiting.iter().all(|message| message["ev"] != "error"));
    drop(tab);
    let place = server.stop();
    let state = state(&place);
    let places = state["view"]["places"].as_array().expect("a list").iter();
    assert_eq!(
        places.filter(|place| place.get("stages").is_some()).count(),
        8
    );
}
