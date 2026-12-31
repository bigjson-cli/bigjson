//! `analyze`: what the filter bar learns about a text that is being typed
//! (design spec, section 12; Conditions reference, sections 12 and 13).

mod support;

use std::fs::OpenOptions;
use std::sync::Arc;

use bigjson::server::testing::{Gate, Hooks};
use bigjson_core::limits::{CONDITION_MAX_DEPTH, MIB};
use bigjson_core::profile::Profile;
use bigjson_text::filters;
use serde_json::{Value, json};
use support::server::{OpenAtEnd, Place, Server};
use support::tab::{Tab, window};

const LINES: &str = "{\"level\":\"error\",\"n\":1}\n{\"level\":\"info\",\"n\":2}\n";

/// A tab with an open file of these lines.
fn with_lines(hooks: Hooks) -> (Server, Tab, Value) {
    let server = Place::new().start_with(&[], hooks);
    let path = server.write("a.jsonl", LINES);
    let mut tab = server.tab();
    let file = tab.open(&path);
    (server, tab, file)
}

fn fields(file: &Value, text: &str, cursor: usize) -> Value {
    json!({ "file": file["id"], "container": [], "text": text, "cursor": cursor })
}

/// The answer for a cursor at the end.
fn analyze(tab: &mut Tab, file: &Value, text: &str) -> Value {
    let cursor = text.encode_utf16().count();
    tab.ask("analyze", fields(file, text, cursor))
}

fn labels(answer: &Value) -> Vec<String> {
    let offers = answer["completions"].as_array().expect("a list");
    let label = |offer: &'_ Value| offer["label"].as_str().expect("a text").to_owned();
    offers.iter().map(label).collect()
}

#[test]
fn a_condition_has_its_tokens() {
    let (_server, mut tab, file) = with_lines(Hooks::default());
    let answer = analyze(&mut tab, &file, "level == \"error\"");
    assert_eq!(
        answer["tokens"],
        json!([
            { "start": 0, "end": 5, "type": "field" },
            { "start": 6, "end": 8, "type": "op" },
            { "start": 9, "end": 16, "type": "string" },
        ])
    );
    assert_eq!(answer["error"], Value::Null);
}

#[test]
fn analyze_gives_the_tree() {
    let (_server, mut tab, file) = with_lines(Hooks::default());
    let mut tree_of = |text: &str, tree: Option<bool>| {
        let mut asked = fields(&file, text, 0);
        if let Some(tree) = tree {
            asked["tree"] = json!(tree);
        }
        tab.ask("analyze", asked).get("tree").cloned()
    };
    let text = "\"😀\" == x or not (level in [\"é\\n\", -1] and exists(a)) or a = b";
    let expected = json!({
        "start": 0, "end": 62, "kind": "level", "join": "or", "nodes": [
            { "start": 0, "end": 9, "kind": "code", "text": "\"😀\" == x" },
            { "start": 13, "end": 53, "not": true, "kind": "level", "join": "and", "nodes": [
                { "start": 18, "end": 38, "kind": "row", "field": "level", "op": "in", "right": [
                    { "is": "text", "text": "\"é\\n\"", "plain": "é\n" },
                    { "is": "number", "text": "-1" },
                ] },
                { "start": 43, "end": 52, "kind": "row", "field": "a", "op": "exists",
                  "right": [] },
            ] },
            { "start": 57, "end": 62, "kind": "row", "field": "a", "op": "==",
              "right": [{ "is": "field", "text": "b" }] },
        ],
    });
    assert_eq!(tree_of(text, Some(true)), Some(expected));
    assert_eq!(tree_of(text, None), None);
    assert_eq!(tree_of(text, Some(false)), None);
    let rows = |count: usize| vec!["a"; count].join(" or ");
    // The level is a node, too.
    let most = tree_of(&rows(499), Some(true)).expect("a tree");
    assert_eq!(most["nodes"].as_array().map(Vec::len), Some(499));
    for text in ["a ==", "a matches /(/", "", " \t", &rows(500)] {
        assert_eq!(tree_of(text, Some(true)), None, "{text}");
    }
}

#[test]
fn positions_count_utf16_units() {
    let (_server, mut tab, file) = with_lines(Hooks::default());
    let answer = analyze(&mut tab, &file, "a == \"😀\" and b");
    let last = answer["tokens"].as_array().and_then(|tokens| tokens.last());
    assert_eq!(
        last,
        Some(&json!({ "start": 14, "end": 15, "type": "field" }))
    );
}

#[test]
fn an_error_has_its_place() {
    let (_server, mut tab, file) = with_lines(Hooks::default());
    let answer = analyze(&mut tab, &file, "level ==");
    assert_eq!(
        answer["error"],
        json!({ "start": 8, "end": 8, "message": "Expected a value after \"==\"" })
    );
    // The error of a pattern is one of the text, not of the request.
    let answer = analyze(&mut tab, &file, "a matches /(?=b)/");
    assert_eq!(
        answer["error"],
        json!({
            "start": 10, "end": 17, "message": filters::LOOK_AROUND.as_str(),
        })
    );
}

#[test]
fn fields_of_the_file_are_offered() {
    let (_server, mut tab, file) = with_lines(Hooks::default());
    let whole = json!({ "file": file["id"], "container": [] });
    tab.ask("profile.get", whole);
    let answer = tab.ask("analyze", fields(&file, "le", 2));
    assert_eq!(
        answer["completions"][0],
        json!({
            "label": "level", "kind": "field", "detail": "str · 100%",
            "insert": "level ", "from": 0, "to": 2,
        })
    );
    // Only what stands before the cursor counts.
    let answer = tab.ask("analyze", fields(&file, "level == n", 1));
    assert_eq!(answer["completions"][0]["to"], 1);
}

/// Those that only another file has, with their values, as soon as the page has asked for the
/// fields of all.
#[test]
fn the_fields_of_all_files_are_offered() {
    let (server, mut tab, one) = with_lines(Hooks::default());
    let other = tab.open(&server.write("b.jsonl", "{\"left\":\"yes\"}\n"));
    let several = json!({ "file": one["id"], "container": [], "more": [other["id"]] });
    let with_more = |text: &str| {
        let mut fields = fields(&one, text, text.len());
        fields["more"] = several["more"].clone();
        fields
    };
    // Until then, those of the first one.
    tab.ask("profile.get", json!({ "file": one["id"], "container": [] }));
    let answer = tab.ask("analyze", with_more("le"));
    let alone = tab.ask("analyze", fields(&one, "le", 2));
    assert_eq!(answer["completions"], alone["completions"]);
    tab.ask("profile.get", several.clone());
    let answer = tab.ask("analyze", with_more("le"));
    assert_eq!(labels(&answer)[..2], ["level", "left"]);
    assert_eq!(answer["completions"][1]["detail"], "str · 33.3%");
    let answer = tab.ask("analyze", with_more("left == "));
    assert_eq!(labels(&answer)[0], "\"yes\"");
    let answer = analyze(&mut tab, &one, "le");
    assert!(!labels(&answer).contains(&"left".to_owned()));

    let mut inside = with_more("le");
    inside["container"] = json!([0]);
    assert_eq!(tab.refused("analyze", inside), "bad_request");
}

/// Beside an object the records of a filter can have names, whichever file is the first.
#[test]
fn the_fields_of_an_object_are_offered() {
    let (server, mut tab, list) = with_lines(Hooks::default());
    let content = "{\"first\":{\"left\":\"yes\"},\"second\":{\"left\":\"no\"}}";
    let object = tab.open(&server.write("b.json", content));
    let offered = |tab: &mut Tab, files: [&Value; 2], text: &str| {
        let mut fields = fields(files[0], text, text.len());
        fields["more"] = json!([files[1]["id"]]);
        labels(&tab.ask("analyze", fields))
    };
    for files in [[&list, &object], [&object, &list]] {
        let several = json!({ "file": files[0]["id"], "container": [], "more": [files[1]["id"]] });
        tab.ask("profile.get", several);
        let names = offered(&mut tab, files, "le");
        assert!(
            ["level", "left"]
                .iter()
                .all(|name| names.contains(&(*name).to_owned())),
            "{names:?}"
        );
        assert!(offered(&mut tab, files, "left == ").contains(&"\"yes\"".to_owned()));
        assert_eq!(offered(&mut tab, files, "$ke"), ["$key"]);
    }
    assert!(labels(&analyze(&mut tab, &list, "$ke")).is_empty());
}

#[test]
fn nothing_waits_for_the_profile() {
    let gate = Gate::new();
    let held = gate.clone();
    let (_server, mut tab, file) = with_lines(Hooks {
        profile: Some(Arc::new(move |_, cancel| {
            held.wait(cancel);
            Ok(Profile::default())
        })),
        ..Hooks::default()
    });
    let _opened = OpenAtEnd(gate);
    let answer = analyze(&mut tab, &file, "le");
    assert_eq!(labels(&answer), ["len(value)"]);
}

#[test]
fn a_key_is_offered_in_an_object() {
    let server = Server::new();
    let mut tab = server.tab();
    for (name, content, is_offered) in [
        ("object.json", "{\"a\":1,\n\"b\":2}", true),
        ("list.json", "[1,\n2]", false),
    ] {
        let path = server.write(name, content);
        let file = tab.open(&path);
        let answer = analyze(&mut tab, &file, "$");
        let labels = labels(&answer);
        assert!(labels.contains(&"$line".to_owned()), "{labels:?}");
        assert_eq!(
            labels.contains(&"$key".to_owned()),
            is_offered,
            "{name}: {labels:?}"
        );
    }
}

#[test]
fn a_container_inside_the_file_is_the_one_that_counts() {
    let server = Server::new();
    let mut tab = server.tab();
    let path = server.write("list.jsonl", "[1]\n{\"a\":1}\n");
    let file = tab.open(&path);
    let mut inside = fields(&file, "$k", 2);
    inside["container"] = json!(["4"]);
    let answer = tab.ask("analyze", inside);
    assert_eq!(labels(&answer), ["$key"]);
}

#[test]
fn the_deepest_condition_is_analysed() {
    let (_server, mut tab, file) = with_lines(Hooks::default());
    let nested = |levels| format!("{}a{}", "(".repeat(levels), ")".repeat(levels));
    let answer = analyze(&mut tab, &file, &nested(CONDITION_MAX_DEPTH));
    assert_eq!(answer["error"], Value::Null);
    let answer = analyze(&mut tab, &file, &nested(CONDITION_MAX_DEPTH + 1));
    assert_eq!(
        answer["error"]["message"],
        "This filter has too many levels"
    );
    let answer = analyze(&mut tab, &file, "a");
    assert_eq!(answer["error"], Value::Null);
}

#[test]
fn an_empty_text_is_no_error() {
    let (_server, mut tab, file) = with_lines(Hooks::default());
    for text in ["", " \t"] {
        let answer = analyze(&mut tab, &file, text);
        assert_eq!(
            (&answer["tokens"], &answer["error"]),
            (&json!([]), &Value::Null)
        );
    }
}

#[test]
fn a_text_that_is_too_long_is_refused() {
    let (_server, mut tab, file) = with_lines(Hooks::default());
    let most = usize::try_from(MIB).expect("it is small");
    let quoted = |length: usize| format!("\"{}\"", "x".repeat(length - 2));
    let answer = analyze(&mut tab, &file, &quoted(most));
    assert_eq!(answer["error"], Value::Null);
    let id = tab.send("analyze", fields(&file, &quoted(most + 1), 0));
    let error = tab.answer(id);
    assert_eq!(
        (&error["code"], &error["message"]),
        (&json!("filter"), &json!(filters::TOO_LONG.as_str()))
    );
}

#[test]
fn a_container_that_is_not_there() {
    let (_server, mut tab, file) = with_lines(Hooks::default());
    let missing = json!({ "file": 9, "container": [], "text": "a", "cursor": 1 });
    assert_eq!(tab.refused("analyze", missing), "not_open");
    let mut nowhere = fields(&file, "a", 1);
    nowhere["container"] = json!(["0", "nothing"]);
    assert_eq!(tab.refused("analyze", nowhere), "container_gone");
}

/// Nobody watches the file: the request itself finds out.
#[test]
fn a_file_that_was_cut_off_is_looked_at() {
    let (server, mut tab, file) = with_lines(Hooks {
        no_watcher: true,
        ..Hooks::default()
    });
    // Nothing else reads the file any more, and finds out in place of it.
    tab.indexed(&file);
    tab.ask(
        "profile.get",
        json!({ "file": file["id"], "container": [] }),
    );
    let shorter = OpenOptions::new().write(true).open(server.path("a.jsonl"));
    let shorter = shorter.expect("the file is there");
    shorter.set_len(5).expect("it is cut off");
    drop(shorter);
    let second = LINES.find('\n').expect("two lines") + 1;
    let mut inside = fields(&file, "a", 1);
    inside["container"] = json!([second.to_string()]);
    assert_eq!(tab.refused("analyze", inside), "changed");
    assert_eq!(tab.event("file.changed")["what"], "changed");
}

/// What a person who types fast sends, and what an attacker sends.
#[test]
fn many_texts_at_once() {
    let (_server, mut tab, file) = with_lines(Hooks::default());
    // A window by number is answered without records before its record is
    // indexed, and the records follow.
    tab.indexed(&file);
    let view = tab.view(&file);
    let mut texts = Vec::new();
    let mut windows = Vec::new();
    for n in 0..60 {
        let text = if n % 7 == 0 {
            // A large expression, which takes a while.
            format!("a matches /(\\w{{20}}){{2}}{n}/")
        } else {
            format!("level == {n}")
        };
        texts.push(tab.send("analyze", fields(&file, &text, 0)));
        windows.push(tab.send("view.window", window(&view, json!({ "number": 1 }), 1, 1)));
    }
    for id in windows {
        let answer = tab.answer(id);
        assert_eq!(answer["records"][0]["number"], 1, "{answer}");
    }
    let last = texts.pop().expect("there are some");
    for id in texts {
        let answer = tab.answer(id);
        if answer.get("ev").is_some() {
            assert_eq!(answer["code"], "cancelled", "{answer}");
        }
    }
    assert_eq!(tab.answer(last)["error"], Value::Null);
    // Each has ended once.
    tab.ask("prefs.get", json!({}));
    let again = tab
        .waiting
        .iter()
        .find(|message| message.get("re").is_some());
    assert_eq!(again, None);
}
