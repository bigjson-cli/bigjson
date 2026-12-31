//! Views on a chain of stages (design spec, section 8b): `view.open` with `within`.

mod support;

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::Arc;

use bigjson::server::testing::{Hooks, PassGate};
use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{Content, Subject, compile};
use bigjson_core::limits::{CHANGE_TEXT_MAX_CHARS, MIB, STAGE_DEPTH_MAX, STAGE_TEXTS_MAX_BYTES};
use bigjson_core::profile::Profile;
use bigjson_text::filters;
use bigjson_text::stages;
use serde_json::{Value, json};
use support::server::{OpenPassesAtEnd, Place, Server, chunks_of_lines};
use support::tab::{Tab, each, window};

/// Without a profile: it reads the file, too.
fn hooks() -> Hooks {
    Hooks {
        profile: Some(Arc::new(|_, _| Ok(Profile::default()))),
        ..Hooks::default()
    }
}

/// A server, a tab and an open file.
fn opened(content: &str) -> (Server, Tab, Value) {
    let server = Place::new().start_with(&[], hooks());
    let path = server.write("a.jsonl", content);
    let mut tab = server.tab();
    let file = tab.open(&path);
    (server, tab, file)
}

/// The fields of a `view.open` on a chain. A link that is a rest has `true`.
fn on(file: &Value, within: &[(&str, bool)], text: &str) -> Value {
    let link = |&(text, is_rest): &(&str, bool)| match is_rest {
        true => json!({ "text": text, "rest": true }),
        false => json!({ "text": text }),
    };
    let within: Vec<Value> = within.iter().map(link).collect();
    json!({
        "file": file["id"],
        "container": [],
        "spec": { "mode": "filter", "text": text, "within": within },
    })
}

fn view(tab: &mut Tab, fields: Value) -> Value {
    tab.ask("view.open", fields)["view"].take()
}

fn error(tab: &mut Tab, fields: Value) -> Value {
    let id = tab.send("view.open", fields);
    let error = tab.answer(id);
    assert_eq!(error["ev"], "error", "{error}");
    error
}

/// All records of a view, one window after the other.
fn texts(tab: &mut Tab, view: &Value) -> Vec<String> {
    let mut texts = Vec::new();
    let mut from = json!({ "fraction": 0 });
    loop {
        let mut fields = window(view, from.clone(), 1, 200);
        fields["inclusive"] = json!(texts.is_empty());
        let id = tab.send("view.window", fields);
        let (records, last) = tab.whole_window(id);
        let text = |record: &Value| record["text"].as_str().expect("a text").to_owned();
        texts.extend(records.iter().map(text));
        if last["end"] == "end" {
            return texts;
        }
        from = json!({ "id": records.last().expect("a record")["id"] });
    }
}

/// Valid, broken and blank lines, and some that are no objects.
fn lines(count: u64) -> String {
    let line = |n: u64| {
        let level = ["info", "error", "warn"][n as usize % 3];
        let service = ["pay", "auth"][n as usize % 2];
        match n % 11 {
            3 => format!("{{\"n\":{n},\"level\":\"error\",\n"),
            5 => format!("timeout in line {n}\n"),
            7 => "\n".to_owned(),
            8 => format!("{n}\n"),
            _ => format!(
                "{{\"n\":{n},\"level\":\"{level}\",\"service\":\"{service}\",\"msg\":\"{}\"}}\n",
                if n.is_multiple_of(5) { "timeout" } else { "ok" }
            ),
        }
    };
    (0..count).map(line).collect()
}

/// The records that each link lets through, each tested alone.
fn naive(content: &str, links: &[(&str, bool)]) -> Vec<String> {
    let links = links.iter().map(|&(text, is_rest)| {
        let condition = compile(text).expect("it compiles");
        (condition, is_rest)
    });
    let links: Vec<_> = links.collect();
    // A blank line is a broken record.
    let records = content.lines().zip(1..);
    let through = records.filter(|(line, number)| {
        let subject = Subject {
            content: Content::Text(line.as_bytes()),
            number: Some(*number),
            key: None,
        };
        links.iter().all(|(condition, is_rest)| {
            let tested = condition.test_within(&subject, &Cancel::new());
            tested.expect("nothing stops it").truth.is_true() != *is_rest
        })
    });
    through.map(|(line, _)| line.to_owned()).collect()
}

#[test]
fn a_view_has_the_records_of_its_chain() {
    let content = lines(600);
    let (server, mut tab, file) = opened(&content);
    let error = ("level == \"error\"", false);
    let not_error = ("level == \"error\"", true);
    let pay = ("service == \"pay\"", false);
    let not_pay = ("service == \"pay\"", true);
    let timeout = ("\"timeout\"", false);
    let mut sizes = Vec::new();
    for (at, (within, text)) in [
        (&[error, not_pay][..], "\"timeout\""),
        (&[not_error, pay], "n > 100"),
        (&[not_error, not_pay], "\"line\""),
        (&[not_error, timeout], "$valid == false"),
        (&[not_error, not_pay], ""),
        (&[not_error], ""),
        (&[error, pay, timeout], ""),
    ]
    .into_iter()
    .enumerate()
    {
        let bar = (!text.is_empty()).then_some((text, false));
        let links: Vec<_> = within.iter().copied().chain(bar).collect();
        let expected = naive(&content, &links);
        let view = view(&mut tab, on(&file, within, text));
        assert_eq!(texts(&mut tab, &view), expected, "{links:?}");
        let count = tab.counted(&view);
        assert_eq!(count["matched"], expected.len(), "{links:?}");
        let path = server.path(&format!("out{at}.jsonl"));
        let export = json!({ "view": view["id"], "format": "jsonl", "path": path });
        let answer = tab.ask("export", export);
        assert_eq!(answer["records"], expected.len(), "{links:?}: {answer}");
        let written = std::fs::read_to_string(&path).expect("the export");
        assert_eq!(written.lines().collect::<Vec<_>>(), expected, "{links:?}");
        sizes.push(expected.len());
    }
    assert!(sizes.iter().all(|&size| size > 0), "{sizes:?}");

    // A stage and its rest are the parent.
    let all = naive(&content, &[]).len();
    let sides = [error, not_error].map(|side| naive(&content, &[side]).len());
    assert_eq!(sides.iter().sum::<usize>(), all);
}

#[test]
fn an_empty_text_shows_the_stage() {
    let content = lines(60);
    let (_server, mut tab, file) = opened(&content);
    let stage = ("level == \"error\"", false);
    for text in ["", " \t"] {
        let on_stage = view(&mut tab, on(&file, &[stage], text));
        assert_eq!(texts(&mut tab, &on_stage), naive(&content, &[stage]));
        // Without a stage nothing is tested, as with `spec: null`.
        let all = view(&mut tab, on(&file, &[], text));
        let answer = tab.window(&all, json!({ "fraction": 0 }), 1, 1_000);
        let ids = each(&answer, "id").len();
        assert_eq!(
            (ids, &answer["checked"]),
            (naive(&content, &[]).len(), &json!(0))
        );
    }
}

#[test]
fn a_wrong_link_is_named() {
    let (_server, mut tab, file) = opened(&lines(20));
    let sound = ("a == 1", false);
    let failed = error(&mut tab, on(&file, &[("level ==", false), sound], "b == 1"));
    assert_eq!(
        (&failed["code"], &failed["link"]),
        (&json!("filter"), &json!(0))
    );
    assert_eq!(failed["span"], json!({ "start": 8, "end": 8 }));

    let failed = error(
        &mut tab,
        on(&file, &[sound, ("a matches /(?=b)/", true)], ""),
    );
    assert_eq!(
        (&failed["code"], &failed["link"]),
        (&json!("regex"), &json!(1))
    );
    assert_eq!(failed["span"], json!({ "start": 10, "end": 17 }));

    for within in [&[sound, sound][..], &[]] {
        let failed = error(&mut tab, on(&file, within, "level =="));
        assert_eq!(
            (&failed["code"], failed.get("link")),
            (&json!("filter"), None)
        );
        assert_eq!(failed["span"], json!({ "start": 8, "end": 8 }));
    }
    // A stage without a filter is none that bigjson makes.
    let failed = error(&mut tab, on(&file, &[sound, (" ", false)], ""));
    assert_eq!(
        (&failed["code"], &failed["link"]),
        (&json!("filter"), &json!(1))
    );
}

#[test]
fn too_many_links_are_refused() {
    let (_server, mut tab, file) = opened(&lines(20));
    let most = [("n >= 0", false); STAGE_DEPTH_MAX];
    let longest = view(&mut tab, on(&file, &most, "n < 5"));
    assert_eq!(tab.counted(&longest)["matched"], 4);
    let failed = error(&mut tab, on(&file, &[&most[..], &most[..1]].concat(), ""));
    let said = (&failed["code"], &failed["message"]);
    let expected = stages::chain_too_deep(20);
    assert_eq!(said, (&json!("stage_refused"), &json!(expected.as_str())));

    // All together, and the text of the bar has a limit of its own.
    let half = format!(
        "n > 1{}",
        " ".repeat(STAGE_TEXTS_MAX_BYTES as usize / 2 - 5)
    );
    view(&mut tab, on(&file, &[(&half, false), (&half, true)], &half));
    let failed = error(
        &mut tab,
        on(&file, &[(&half, false), (&half, true), ("n", false)], ""),
    );
    let said = (&failed["code"], &failed["message"]);
    let expected = stages::FILTERS_TOO_LONG_TOGETHER.as_str();
    assert_eq!(said, (&json!("filter"), &json!(expected)));
    assert_eq!(failed.get("link"), None);
    let long = " ".repeat(MIB as usize + 1);
    let failed = error(&mut tab, on(&file, &most, &long));
    assert_eq!(failed["message"], filters::TOO_LONG.as_str());

    let patterns = vec!["/a/"; 60].join(" or ");
    let links = [(&*patterns, false), (&*patterns, false)];
    let failed = error(&mut tab, on(&file, &links, ""));
    assert_eq!(
        (&failed["code"], &failed["link"]),
        (&json!("regex"), &json!(1))
    );
    let expected = "These stages have more than 100 regular expressions";
    assert_eq!(failed["message"], expected);
}

/// "Next stage" shows the same records, so nothing is counted a second time.
#[test]
fn a_filter_that_became_a_stage_is_not_counted_again() {
    let gate = PassGate::new();
    let hooks = Hooks {
        pass_gate: Some(gate.clone()),
        ..hooks()
    };
    let server = Place::new().start_with(&[], hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let path = server.write("a.jsonl", chunks_of_lines(3));
    let mut tab = server.tab();
    let file = tab.open(&path);
    gate.open();
    let (first, second) = (("n > 5", false), ("n % 2 == 0", false));
    let filter = view(&mut tab, on(&file, &[first], &format!(" {} ", second.0)));
    let counted = tab.counted(&filter);
    let read = gate.read();
    assert!(read > 0);

    let stage = view(&mut tab, on(&file, &[first, second], ""));
    let count = tab.count_that(&stage, "the first count", |_| true);
    assert_eq!(
        (&count["done"], &count["matched"]),
        (&json!(true), &counted["matched"])
    );
    assert_eq!(gate.read(), read, "chunks were read again");
    // The first stage alone is the filter that it was made from.
    let alone = tab.filter(&file, first.0);
    let counted = tab.counted(&alone);
    let read = gate.read();
    let stage = view(&mut tab, on(&file, &[first], ""));
    let count = tab.count_that(&stage, "the first count", |_| true);
    assert_eq!(
        (&count["done"], &count["matched"]),
        (&json!(true), &counted["matched"])
    );
    assert_eq!(gate.read(), read, "chunks were read again");
    // Its rest is something else.
    let rest = view(&mut tab, on(&file, &[(first.0, true)], ""));
    assert_eq!(tab.counted(&rest)["matched"], 5);
}

/// The fields of a `view.open` with a search and a filter.
fn searched(file: &Value, search: &str, text: &str) -> Value {
    let within = json!([{ "text": search, "search": true }]);
    json!({
        "file": file["id"],
        "container": [],
        "spec": { "mode": "filter", "text": text, "within": within },
    })
}

#[test]
fn a_search_narrows_a_view() {
    let content = [
        r#"{"n":1,"msg":"Timeout é"}"#,
        r#"{"n":2,"msg":"no time out"}"#,
        r#"{"timeout":3}"#,
        r#"{"n":4,"msg":"a TIMEOUT \u00c9"}"#,
        r#"{"n":5, broken timeout"#,
        r#"{"n":6}"#,
        "",
    ]
    .join("\n");
    let (server, mut tab, file) = opened(&content);
    let records: Vec<&str> = content.lines().collect();
    for (search, text, expected) in [
        ("timeout", "", &[0, 2, 3, 4][..]),
        ("timeout", "n > 1", &[3]),
        ("É", "", &[0, 3]),
        // Blanks count.
        (" timeout", "", &[3, 4]),
        ("time ", " ", &[1]),
        // It is no condition.
        ("n == 1", "", &[]),
        ("\"n\":6}", "", &[5]),
    ] {
        let view = view(&mut tab, searched(&file, search, text));
        let expected: Vec<&str> = expected.iter().map(|at| records[*at]).collect();
        assert_eq!(texts(&mut tab, &view), expected, "{search:?} {text:?}");
        let count = tab.counted(&view);
        assert_eq!(
            (&count["matched"], &count["checked"]),
            (&json!(expected.len()), &json!(6)),
            "{search:?} {text:?}"
        );
    }
    let marked = view(&mut tab, searched(&file, "time out", "msg contains \"x\""));
    assert_eq!(
        marked["highlights"],
        json!([
            { "kind": "text", "text": "time out", "ignoreCase": true },
            { "kind": "text", "text": "x", "ignoreCase": false },
        ])
    );

    // Blanks alone are no search, and nothing is tested.
    for blank in ["", "  ", "\t\u{feff}"] {
        let all = view(&mut tab, searched(&file, blank, ""));
        assert_eq!(all.get("highlights"), None);
        let answer = tab.window(&all, json!({ "fraction": 0 }), 1, 100);
        assert_eq!(
            (each(&answer, "id").len(), &answer["checked"]),
            (records.len(), &json!(0))
        );
    }
    let failed = error(&mut tab, searched(&file, &"x".repeat(MIB as usize), ""));
    assert_eq!(
        (&failed["code"], &failed["link"]),
        (&json!("regex"), &json!(0))
    );
    drop(server);
}

/// The fields of a `view.open` with a search in one value.
fn searched_in(file: &Value, container: &Value, place: &Value, text: &str) -> Value {
    let within = json!([{ "text": text, "search": true, "in": place }]);
    json!({
        "file": file["id"],
        "container": container,
        "spec": { "mode": "filter", "text": "", "within": within },
    })
}

#[test]
fn a_search_in_one_value_narrows_a_view() {
    let content = [
        r#"{"colour":"Red","title":"cup","stock":{"berlin":12}}"#,
        r#"{"colour":"blue","title":"red","stock":{"berlin":3}}"#,
        r#"{"colour":"r\u0065d","items":[{"title":"a"},{"title":"red cup"}]}"#,
        r#"{"colour":"red", broken"#,
        r#"{"title":null,"stock":["red"]}"#,
        "",
    ]
    .join("\n");
    let (_server, mut tab, file) = opened(&content);
    let records: Vec<&str> = content.lines().collect();
    let all = json!([]);
    for (path, text, expected) in [
        ("colour", "RED", &[0, 2][..]),
        ("title", "red", &[1]),
        ("title", "nul", &[4]),
        ("stock.berlin", "3", &[1]),
        ("stock", "berlin", &[0, 1]),
        ("items[*].title", "red", &[2]),
        ("nowhere", "red", &[]),
    ] {
        let place = json!({ "path": path });
        let view = view(&mut tab, searched_in(&file, &all, &place, text));
        let expected: Vec<&str> = expected.iter().map(|at| records[*at]).collect();
        assert_eq!(texts(&mut tab, &view), expected, "{text:?} in {path}");
        assert_eq!(tab.counted(&view)["matched"], expected.len());
        assert_eq!(
            view["highlights"],
            json!([{ "kind": "text", "text": text, "ignoreCase": true }])
        );
    }
    // A list has no keys.
    let key = json!({ "key": "colour" });
    let of_key = view(&mut tab, searched_in(&file, &all, &key, "red"));
    assert_eq!(tab.counted(&of_key)["matched"], 0);

    let failed = error(
        &mut tab,
        searched_in(&file, &all, &json!({ "path": "a ==" }), "x"),
    );
    assert_eq!(
        (&failed["code"], &failed["link"], &failed["span"]),
        (
            &json!("filter"),
            &json!(0),
            &json!({ "start": 0, "end": 4 })
        )
    );
    for odd in [json!({}), json!("a"), json!({ "path": "a", "key": "b" })] {
        let failed = error(&mut tab, searched_in(&file, &all, &odd, "x"));
        assert_eq!(failed["code"], "bad_request", "{odd}");
    }
    let mut no_search = searched_in(&file, &all, &json!({ "path": "a" }), "x");
    no_search["spec"]["within"][0]["search"] = json!(false);
    assert_eq!(error(&mut tab, no_search)["code"], "bad_request");
}

/// A member has a value and a key, and both can have changed.
#[test]
fn a_search_in_one_member_sees_the_changes() {
    let (_server, mut tab, file) = opened(r#"{"m":{"a":{"x":"red"},"b":{"x":"red"},"c":1}}"#);
    let members = json!(["0", "m"]);
    let matched = |tab: &mut Tab, place: Value, text: &str| {
        let view = view(tab, searched_in(&file, &members, &place, text));
        tab.counted(&view)["matched"].clone()
    };
    let (a, x) = (json!({ "key": "a" }), json!({ "path": "x" }));
    assert_eq!(matched(&mut tab, a.clone(), "RED"), 1);
    assert_eq!(matched(&mut tab, x.clone(), "red"), 2);
    // Its name does not count.
    assert_eq!(matched(&mut tab, a.clone(), "a"), 0);
    let change = |tab: &mut Tab, change: Value| {
        tab.ask(
            "change.add",
            json!({ "file": file["id"], "change": change }),
        );
    };
    let first = json!({ "container": [], "id": "0" });
    let with = |more: Value| {
        let mut all = first.clone();
        for (name, value) in more.as_object().expect("fields") {
            all[name] = value.clone();
        }
        all
    };
    change(
        &mut tab,
        with(json!({ "kind": "set", "path": ["m", "a", "x"], "text": "\"blue\"" })),
    );
    change(
        &mut tab,
        with(json!({ "kind": "rename", "path": ["m", "b"], "to": "z" })),
    );
    assert_eq!(matched(&mut tab, a.clone(), "blue"), 1);
    assert_eq!(matched(&mut tab, a, "red"), 0);
    // The member that has the name now.
    assert_eq!(matched(&mut tab, json!({ "key": "z" }), "red"), 1);
    assert_eq!(matched(&mut tab, json!({ "key": "b" }), "red"), 0);
    assert_eq!(matched(&mut tab, x, "red"), 1);
}

/// A result that is kept is found by the name of its filter.
#[test]
fn no_search_gets_the_result_of_another() {
    let (_server, mut tab, file) = opened("{\"a\":\"x\"}\n{\"b\":\"A a\"}\n[]\n\" a\"\n");
    for (search, expected) in [("a", 3), ("A", 3), (" a", 2), ("a ", 1), ("[", 1)] {
        let view = view(&mut tab, searched(&file, search, ""));
        assert_eq!(tab.counted(&view)["matched"], expected, "{search:?}");
    }
    let filter = tab.filter(&file, "a");
    assert_eq!(tab.counted(&filter)["matched"], 1);
}

#[test]
fn the_drawer_knows_a_search() {
    let long = "9".repeat(CHANGE_TEXT_MAX_CHARS + 1);
    let wide = format!("level{}", " ".repeat(CHANGE_TEXT_MAX_CHARS));
    let (_server, mut tab, file) = opened(&format!("{}{long}\n", lines(20)));
    for (search, text, shown) in [
        (
            ":1",
            "n > 3",
            json!({ "mode": "filter", "text": "n > 3",
            "within": [{ "text": ":1", "search": true }] }),
        ),
        (
            "INFO",
            "",
            json!({ "mode": "filter", "text": "",
            "within": [{ "text": "INFO", "search": true }] }),
        ),
        (
            &long,
            "",
            json!({ "mode": "filter", "text": "", "within": [
            { "text": format!("{}…", &long[1..]), "search": true }] }),
        ),
        (" ", "n > 3", json!({ "mode": "filter", "text": "n > 3" })),
        (
            "in",
            "",
            json!({ "mode": "filter", "text": "", "within": [
            { "text": "in", "search": true, "in": { "path": format!("{wide:.CHANGE_TEXT_MAX_CHARS$}…") } }] }),
        ),
    ] {
        let mut asked = searched(&file, search, text);
        if search == "in" {
            asked["spec"]["within"][0]["in"] = json!({ "path": wide });
        }
        let view = view(&mut tab, asked);
        tab.counted(&view);
        let change = json!({ "kind": "bulk", "view": view["id"], "action": { "op": "delete" } });
        tab.ask(
            "change.add",
            json!({ "file": file["id"], "change": change }),
        );
        let list = tab.ask("change.list", json!({ "file": file["id"] }));
        let last = list["changes"].as_array().and_then(|all| all.last());
        assert_eq!(last.expect("a change")["where"], shown, "{search:?}");
        tab.ask("change.undo", json!({ "file": file["id"] }));
    }
}

#[test]
fn a_stage_goes_on_after_growth() {
    let content = lines(200);
    let (server, mut tab, file) = opened(&content);
    let within = [("level == \"error\"", true)];
    let links = [within[0], ("n > 20 or \"timeout\"", false)];
    let before = view(&mut tab, on(&file, &within, links[1].0));
    assert_eq!(
        tab.counted(&before)["matched"],
        naive(&content, &links).len()
    );

    let more = lines(90);
    let mut end = OpenOptions::new()
        .append(true)
        .open(server.path("a.jsonl"))
        .expect("the file is there");
    end.write_all(more.as_bytes()).expect("it is written");
    drop(end);
    let all = content + &more;
    let total = naive(&all, &[]).len();
    let grown = tab.count_that(&before, "the new count", |count| {
        count["done"] == true && count["total"] == total
    });
    let expected = naive(&all, &links);
    assert_eq!(grown["matched"], expected.len());
    let new = view(&mut tab, on(&file, &within, links[1].0));
    assert_eq!(tab.counted(&new)["matched"], expected.len());
    assert_eq!(texts(&mut tab, &new), expected);
}
