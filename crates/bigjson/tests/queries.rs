//! Queries in the requests of the export dialog (design spec, section 11a): what is
//! refused, `export.preview` and `query.analyze`.

mod support;

use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bigjson::server::testing::{
    Clock, Gate, Hooks, PassGate, asked_previews, load, planned_exports, running_previews,
};
use bigjson_core::limits::{PREVIEW_TEXT_MAX_BYTES, QUERY_MAX_BYTES};
use bigjson_core::path::{FieldPath, FieldStep};
use bigjson_core::profile::{Field, Profile, SeenType};
use bigjson_text::{export_dialog, exporting, queries};
use serde_json::{Value, json};
use support::server::{
    LINES_PER_CHUNK, OpenAtEnd, OpenPassesAtEnd, Place, Server, chunks_of_lines, is_empty,
    numbered_lines, wait_until,
};
use support::tab::Tab;

/// The time of a preview.
const TIME: Duration = Duration::from_secs(2);

const QUERY_MOST: usize = QUERY_MAX_BYTES as usize;

/// The profile reads nothing, and no preview ends for the time: the clock stands still.
fn hooks() -> Hooks {
    Hooks {
        clock: Some(Clock::new()),
        profile: Some(Arc::new(|_, _| Ok(Profile::default()))),
        ..Hooks::default()
    }
}

/// A server, a tab and an open file in the folder `in`.
fn opened(name: &str, content: impl AsRef<[u8]>, hooks: Hooks) -> (Server, Tab, Value) {
    opened_with(&[], name, content, hooks)
}

fn opened_with(
    args: &[&str],
    name: &str,
    content: impl AsRef<[u8]>,
    hooks: Hooks,
) -> (Server, Tab, Value) {
    let place = Place::new();
    let path = place.write(&format!("in/{name}"), content);
    fs::create_dir(place.path("out")).expect("a folder");
    let server = place.start_with(args, hooks);
    let mut tab = server.tab();
    let file = tab.open(&path);
    (server, tab, file)
}

/// The fields of a request about a view.
fn on(view: &Value, format: &str, query: &str) -> Value {
    json!({ "view": view["id"], "format": format, "query": query })
}

fn at(mut fields: Value, path: &str) -> Value {
    fields["path"] = path.into();
    fields
}

fn error(tab: &mut Tab, op: &str, fields: Value) -> Value {
    let id = tab.send(op, fields);
    let error = tab.answer(id);
    assert_eq!(error["ev"], "error", "{error}");
    error
}

// -------------------------------------------------------------------- refusals

#[test]
fn a_wrong_query_is_refused_before_a_file_is_made() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(3), hooks());
    let view = tab.view(&file);
    let long = format!("$.map(r => r){}", " ".repeat(QUERY_MOST));
    for (format, query, message, span) in [
        (
            "jsonl",
            "$.filter(r => r.a)\n .map(r => x)",
            "Unknown name \"x\".",
            Some((30, 31)),
        ),
        (
            "csv",
            "$.map(r => r.n)",
            "A table needs a query that ends in {…} with fixed names.",
            Some((2, 5)),
        ),
        (
            "tsv",
            "$.map(r => ({\"a.b\": 1, a: {b: 2}}))",
            "Two columns have the name \"a.b\"",
            Some((2, 5)),
        ),
        ("jsonl", &long, queries::TOO_LONG.as_str(), None),
    ] {
        let expected = span.map(|(start, end)| json!({ "start": start, "end": end }));
        let fields = on(&view, format, query);
        for (op, fields) in [
            ("export", at(fields.clone(), "out/a")),
            ("export", fields.clone()),
            ("export.preview", fields.clone()),
        ] {
            let error = error(&mut tab, op, fields);
            assert_eq!(error["code"], "query", "{error}");
            assert_eq!(error["message"], message);
            assert_eq!(error.get("span"), expected.as_ref(), "{error}");
        }
    }
    assert!(is_empty(&server.path("out")));
    assert!(is_empty(&server.place.folders().downloads()));
}

#[test]
fn a_missing_value_that_is_no_json() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(3), hooks());
    let view = tab.view(&file);
    let not_json = export_dialog::NOT_JSON.as_str();
    let long = format!("\"{}\"", "x".repeat(QUERY_MOST));
    for (missing, message) in [
        ("nul", not_json),
        ("", not_json),
        ("1 2", not_json),
        (&long, exporting::VALUE_TOO_LONG.as_str()),
    ] {
        // Also where it would say nothing.
        for query in ["$.map(r => r.a)", "$"] {
            for op in ["export", "export.preview"] {
                let mut fields = on(&view, "jsonl", query);
                fields["missing"] = json!({ "value": missing });
                if op == "export" {
                    fields = at(fields, "out/a");
                }
                let error = error(&mut tab, op, fields);
                assert_eq!(error["code"], "bad_request", "{error}");
                assert_eq!(error["message"], message);
            }
        }
        // A table without a query waits for its fields, but not with this.
        let mut fields = json!({ "view": view["id"], "format": "csv" });
        fields["missing"] = json!({ "value": missing });
        assert_eq!(error(&mut tab, "export", fields)["message"], message);
    }
    assert!(is_empty(&server.path("out")));
    // The query goes first.
    let mut fields = on(&view, "jsonl", "$.map(");
    fields["missing"] = json!({ "value": "nul" });
    assert_eq!(error(&mut tab, "export", fields)["code"], "query");
}

#[test]
fn read_only_and_roots_hold() {
    let content = numbered_lines(3);
    let (server, mut tab, file) = opened_with(&["--read-only"], "a.jsonl", &content, hooks());
    let view = tab.view(&file);
    for query in ["$", "$.map(r => r.n)", "$.map("] {
        let fields = on(&view, "jsonl", query);
        assert_eq!(tab.refused("export", at(fields, "out/a")), "read_only");
    }
    // Nothing is written by these two.
    let fields = on(&view, "jsonl", "$.map(r => r.n)");
    assert!(tab.ask("export", fields.clone())["download"].is_string());
    assert_eq!(tab.ask("export.preview", fields)["text"], "1\n2\n3\n");
    drop((tab, server));

    let (server, mut tab, file) = opened_with(&["--root", "in"], "a.jsonl", &content, hooks());
    let view = tab.view(&file);
    for query in ["$", "$.map(r => r.n)"] {
        let outside = server.path("out/a").to_string_lossy().into_owned();
        let fields = at(on(&view, "jsonl", query), &outside);
        assert_eq!(tab.refused("export", fields), "outside_root");
    }
    assert!(is_empty(&server.path("out")));
}

/// Requests that no page sends.
#[test]
fn a_view_that_is_not_there_has_no_export() {
    let (_server, mut tab, file) = opened("a.jsonl", numbered_lines(3), hooks());
    let view = tab.view(&file);
    tab.ask("view.close", json!({ "view": view["id"] }));
    for id in [view["id"].clone(), json!(9_999)] {
        let view = json!({ "id": id });
        for op in ["export", "export.preview"] {
            let fields = on(&view, "jsonl", "$.map(r => r.n)");
            assert_eq!(tab.refused(op, fields), "not_open", "{op}");
        }
    }
    let analyze = json!({ "file": 9_999, "container": [], "text": "$", "cursor": 1 });
    assert_eq!(tab.refused("query.analyze", analyze), "not_open");
}

// ----------------------------------------------------------------- the preview

fn preview(tab: &mut Tab, fields: Value) -> Value {
    tab.ask("export.preview", fields)
}

/// What a preview answers besides its text.
fn facts(answer: &Value) -> (u64, u64, u64, u64, &str) {
    let number = |name: &str| answer[name].as_u64().expect("a number");
    (
        number("outputs"),
        number("looked"),
        number("skipped"),
        number("failed"),
        answer["end"].as_str().expect("a word"),
    )
}

/// The bytes of an export with the same fields.
fn exported(server: &Server, tab: &mut Tab, fields: &Value) -> String {
    let answer = tab.ask("export", fields.clone());
    let id = answer["download"].as_str().expect("an id");
    let download = server.get(&format!("/download/{id}"), &[&server.own_cookie()]);
    assert_eq!(download.status, 200);
    String::from_utf8(download.body).expect("UTF-8")
}

#[test]
fn a_preview_is_the_beginning() {
    let line = |n: u32| match n {
        3 => "{\"n\":3\n".to_owned(),
        _ => format!("{{\"n\":{n}, \"t\": \"=a,\"}}\n"),
    };
    let lines = |most: u32| (1..=most).map(line).collect::<String>();
    for (count, end) in [(9, "all"), (90, "limit")] {
        let (server, mut tab, file) = opened("a.jsonl", lines(count), hooks());
        for view in [tab.view(&file), tab.filter(&file, "n > 1 or not $valid")] {
            for (format, query) in [
                ("jsonl", None),
                ("json", None),
                ("jsonl", Some("$")),
                ("jsonl", Some("$.map(r => r.n)")),
                ("json", Some("$.map(r => r)")),
                ("csv", Some("$.map(r => ({n: r.n, t: r.t}))")),
                ("tsv", Some("$.flatMap(r => [{n: r.n}, {n: r.t}])")),
            ] {
                let mut fields = json!({ "view": view["id"], "format": format, "guard": false });
                if let Some(query) = query {
                    fields["query"] = query.into();
                }
                let answer = preview(&mut tab, fields.clone());
                assert_eq!(answer["end"], end, "{fields}: {answer}");
                let text = answer["text"].as_str().expect("a text");
                let all = exported(&server, &mut tab, &fields);
                assert!(all.starts_with(text), "{fields}: {text}");
                assert!(!text.is_empty());
                if count == 90 {
                    assert_eq!(answer["outputs"], 20);
                } else if format != "json" {
                    assert_eq!(text, all, "{fields}");
                } else {
                    assert_eq!(format!("{text}\n]\n"), all, "{fields}");
                }
            }
        }
    }
}

#[test]
fn a_preview_tells_why_it_ends() {
    let content = numbered_lines(1_001);
    let (server, mut tab, file) = opened("a.jsonl", content, hooks());
    let all = tab.view(&file);
    let most = tab.filter(&file, "n <= 1000");
    let none = tab.filter(&file, "n < 0");
    let nothing = "$.filter(r => false)";
    for (view, format, query, text, expected) in [
        (&all, "jsonl", nothing, "", (0, 1_000, 0, 0, "limit")),
        (&all, "json", nothing, "[\n", (0, 1_000, 0, 0, "limit")),
        (&most, "json", nothing, "[]\n", (0, 1_000, 0, 0, "all")),
        (&none, "json", "$", "[]\n", (0, 0, 0, 0, "all")),
        (&none, "jsonl", "$", "", (0, 0, 0, 0, "all")),
        (
            &none,
            "csv",
            "$.map(r => ({a: r.n}))",
            "a\r\n",
            (0, 0, 0, 0, "all"),
        ),
        (
            &all,
            "jsonl",
            "$.flatMap(r => [r.n, 0]).filter(r => r != 2)",
            "1\n0\n0\n3\n0\n4\n0\n5\n0\n6\n0\n7\n0\n8\n0\n9\n0\n10\n0\n11\n",
            (20, 11, 0, 0, "limit"),
        ),
    ] {
        let answer = preview(&mut tab, on(view, format, query));
        assert_eq!(answer["text"], text, "{query}");
        assert_eq!(facts(&answer), expected, "{query}");
    }
    let long = "$.map(r => [r.n].concat(\"0123456789\".split(\"\")).join(\"é\")\
                .replaceAll(\"é\", \"éééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééé\")\
                .replaceAll(\"é\", \"éééééééééé\"))";
    let answer = preview(&mut tab, on(&all, "jsonl", long));
    let text = answer["text"].as_str().expect("a text");
    assert!(text.ends_with('…') && text.len() <= PREVIEW_TEXT_MAX_BYTES as usize);
    assert!(text.len() > PREVIEW_TEXT_MAX_BYTES as usize - 8);
    assert_eq!(answer["end"], "limit");
    let shown = text.lines().count() as u64;
    assert_eq!((facts(&answer).0, facts(&answer).1), (shown, shown));
    drop(server);
}

/// Previews that end when the test says so.
struct Held {
    server: Server,
    tab: Tab,
    file: Value,
    clock: Clock,
    gate: PassGate,
    index: Gate,
    // They go before the server.
    _opened: (OpenPassesAtEnd, OpenAtEnd),
}

fn held(name: &str, content: impl AsRef<[u8]>, with: Hooks) -> Held {
    let (clock, gate, index) = (Clock::new(), PassGate::new(), Gate::new());
    let hooks = Hooks {
        clock: Some(clock.clone()),
        pass_gate: Some(gate.clone()),
        index_gate: Some(index.clone()),
        ..with
    };
    let (server, tab, file) = opened(name, content, hooks);
    Held {
        server,
        tab,
        file,
        clock,
        _opened: (OpenPassesAtEnd(gate.clone()), OpenAtEnd(index.clone())),
        gate,
        index,
    }
}

impl Drop for Held {
    /// The fields are dropped after this, and the server is the first of them.
    fn drop(&mut self) {
        self.gate.open();
        self.index.open();
    }
}

impl Held {
    /// Asks for a preview, waits until a thread has it, and lets its time pass.
    fn timed(&mut self, fields: Value) -> Value {
        let server = &self.server;
        // The thread of the one before may not have ended yet.
        wait_until("no preview", || running_previews(server.running()) == 0);
        let id = self.tab.send("export.preview", fields);
        wait_until("the preview", || running_previews(server.running()) == 1);
        self.tab.settle();
        assert!(!self.tab.waiting.iter().any(|message| message["re"] == id));
        self.clock.advance(TIME);
        self.tab.answer(id)
    }
}

#[test]
fn a_preview_of_a_rare_filter() {
    let chunks = 30;
    let mut held = held("a.jsonl", chunks_of_lines(chunks), hooks());
    held.index.open();
    let last = chunks * LINES_PER_CHUNK;
    let view = held.tab.filter(&held.file, &format!("n == {last}"));
    held.gate.let_through(3);
    let fields = on(&view, "json", "$.map(r => r.n)");
    let answer = held.timed(fields.clone());
    assert_eq!(answer["text"], "[\n");
    assert_eq!(facts(&answer), (0, 0, 0, 0, "time"));
    held.gate.open();
    let answer = preview(&mut held.tab, fields);
    assert_eq!(answer["text"], format!("[\n{last}"));
    assert_eq!(facts(&answer), (1, 1, 0, 0, "all"));
}

/// Without the index a line far from the start has no number. The pass finds the match all
/// the same: it reads the last chunk first, because the user looks there.
#[test]
fn a_preview_with_numbers() {
    let chunks = 4;
    let mut held = held("a.jsonl", chunks_of_lines(chunks), hooks());
    let last = chunks * LINES_PER_CHUNK;
    let all = held.tab.view(&held.file);
    let from = json!({ "fraction": 1.0 });
    let window = held.tab.window(&all, from, -1, 1);
    let anchor = window["records"][0]["id"].clone();
    let view = held.tab.filter(&held.file, &format!("n == {last}"));
    let hint = json!({ "view": view["id"], "anchor": anchor, "focus": false });
    held.tab.ask("view.hint", hint);
    // The threads have taken their chunks before the hint, so one is let through for each.
    let gate = held.gate.clone();
    for read in 1..chunks {
        held.gate.let_through(1);
        wait_until("a chunk", || gate.read() == read);
    }

    let with_number = on(&view, "jsonl", "$.map(r => [r.n, $line])");
    let answer = held.timed(with_number.clone());
    assert_eq!((&answer["text"], facts(&answer).4), (&json!(""), "time"));
    held.gate.open();
    held.index.open();
    let answer = preview(&mut held.tab, with_number);
    assert_eq!(answer["text"], format!("[{last},{last}]\n"));
    assert_eq!(facts(&answer), (1, 1, 0, 0, "all"));
}

/// The same without a filter. No pass has read anything, so nothing is known of numbers.
#[test]
fn a_preview_of_all_records_with_numbers() {
    let mut held = held("a.jsonl", chunks_of_lines(4), hooks());
    let all = held.tab.view(&held.file);
    let fields = on(&all, "jsonl", "$.map(r => [r.n, $line])");
    let answer = held.timed(fields.clone());
    assert_eq!(answer["end"], "time", "{answer}");
    let text = answer["text"].as_str().expect("a text");
    // That the first line is the first one needs no index.
    assert!("[1,1]\n".starts_with(text), "{text}");
    held.index.open();
    let answer = preview(&mut held.tab, fields);
    let text: String = (1..=20).map(|n| format!("[{n},{n}]\n")).collect();
    assert_eq!(answer["text"], text);
}

#[test]
fn a_heavy_record_does_not_hold_a_preview() {
    // The second record has a long text that is read thousands of times.
    let items = vec!["1"; 2_500].join(",");
    let text = "x".repeat(4 << 20);
    let content = format!(
        "{{\"l\":[],\"t\":\"\"}}\n{{\"l\":[{items}],\"t\":\"{text}\"}}\n{{\"l\":[],\"t\":\"\"}}\n"
    );
    let begun = Arc::new(AtomicUsize::new(0));
    let with = Hooks {
        previewed: Some(Arc::clone(&begun)),
        ..hooks()
    };
    let mut held = held("a.jsonl", content, with);
    held.index.open();
    held.gate.open();
    let view = held.tab.view(&held.file);
    let query = "$.map(r => r.l.reduce((a, x) => a + r.t.length, 0))";
    let id = held.tab.send("export.preview", on(&view, "jsonl", query));
    wait_until("the second record", || begun.load(Ordering::SeqCst) == 2);
    held.clock.advance(TIME);
    let answer = held.tab.answer(id);
    assert_eq!(answer["text"], "0\n");
    assert_eq!(facts(&answer), (1, 1, 0, 0, "time"));
}

/// The fields of a profile, all of one type.
fn known(names: &[&str], provisional: bool) -> Profile {
    let field = |name: &&str| Field {
        path: FieldPath(vec![FieldStep::Key((*name).to_owned())]),
        presence: 1.0,
        types: vec![(SeenType::Number, 1.0)],
        values: Vec::new(),
        numbers: None,
        format: None,
    };
    Profile {
        fields: names.iter().map(field).collect(),
        provisional,
        ..Profile::default()
    }
}

#[test]
fn a_preview_of_a_table_without_a_query() {
    // The first profile waits at a gate, and the second one at another.
    let gates = [Gate::new(), Gate::new()];
    let taken = AtomicUsize::new(0);
    let with = Hooks {
        profile: {
            let gates = gates.clone();
            Some(Arc::new(move |_, cancel| {
                let at = taken.fetch_add(1, Ordering::SeqCst).min(1);
                gates[at].wait(cancel);
                Ok(known(&["a", "b"][..=at], at == 0))
            }))
        },
        ..Hooks::default()
    };
    let _opened = gates.clone().map(OpenAtEnd);
    let mut held = held("a.jsonl", "{\"a\":1,\"b\":2}\n", with);
    held.index.open();
    held.gate.open();
    let view = held.tab.view(&held.file);
    let fields = json!({ "view": view["id"], "format": "csv" });

    let (clock, first) = (held.clock.clone(), gates[0].clone());
    wait_until("the first profile", || first.waiting() == 1);
    let id = held.tab.send("export.preview", fields.clone());
    // Those of the session wait for the clock too, but there is none.
    wait_until("the preview", || clock.is_awaited());
    clock.advance(TIME);
    let answer = held.tab.answer(id);
    assert_eq!(answer["text"], "");
    assert_eq!(facts(&answer), (0, 0, 0, 0, "time"));

    // The page hears of the profile although a preview waits for it.
    let id = held.tab.send("export.preview", fields.clone());
    wait_until("the preview", || clock.is_awaited());
    gates[0].open();
    let answer = held.tab.answer(id);
    assert_eq!(
        (&answer["text"], &answer["end"]),
        (&json!("a\r\n1\r\n"), &json!("all"))
    );
    held.tab.event("profile.ready");

    gates[1].open();
    held.tab.event("profile.ready");
    assert_eq!(preview(&mut held.tab, fields)["text"], "a,b\r\n1,2\r\n");
}

/// All of them wait for the first match.
fn waiting_previews() -> (Held, Value) {
    let mut held = held("a.jsonl", chunks_of_lines(4), hooks());
    held.index.open();
    let view = held.tab.filter(&held.file, "n > 5");
    let fields = on(&view, "jsonl", "$.map(r => r.n)");
    (held, fields)
}

#[test]
fn a_newer_preview_ends_the_older_one() {
    let (mut held, fields) = waiting_previews();
    let mut other = held.server.tab();
    let view = other.filter(&held.file, "n > 6");
    let of_other = other.send("export.preview", on(&view, "jsonl", "$.map(r => r.n)"));
    let ids: Vec<u64> = (0..3)
        .map(|_| held.tab.send("export.preview", fields.clone()))
        .collect();
    for &id in &ids[..2] {
        assert_eq!(held.tab.answer(id)["code"], "cancelled");
    }
    let server = held.server.running();
    wait_until("both previews", || running_previews(server) == 2);
    held.gate.open();
    let answer = held.tab.answer(ids[2]);
    assert!(
        answer["text"]
            .as_str()
            .expect("a text")
            .starts_with("6\n7\n")
    );
    let answer = other.answer(of_other);
    assert!(
        answer["text"]
            .as_str()
            .expect("a text")
            .starts_with("7\n8\n")
    );
}

#[test]
fn a_preview_takes_no_place_of_an_export() {
    let gate = Gate::new();
    let with = Hooks {
        flush_gate: Some(gate.clone()),
        ..hooks()
    };
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(3), with);
    let _opened = OpenAtEnd(gate.clone());
    let view = tab.view(&file);
    let fields = on(&view, "jsonl", "$.map(r => r.n)");
    let exports = [0, 1].map(|n| {
        let path = format!("out/{n}");
        tab.send("export", at(fields.clone(), &path))
    });
    wait_until("both exports", || gate.waiting() == 2);
    assert_eq!(preview(&mut tab, fields)["text"], "1\n2\n3\n");
    gate.open();
    for id in exports {
        assert_eq!(tab.answer(id)["records"], 3);
    }
    drop(server);
}

#[test]
fn a_preview_can_be_stopped() {
    let (mut held, fields) = waiting_previews();
    let id = held.tab.send("export.preview", fields);
    wait_until("the preview", || {
        running_previews(held.server.running()) == 1
    });
    held.tab.ask("cancel", json!({ "target": id }));
    assert_eq!(held.tab.answer(id)["code"], "cancelled");
    wait_until("its thread", || {
        running_previews(held.server.running()) == 0
    });
}

/// Only few run at once, whoever asks. One that waits for its place ends in time too.
#[test]
fn few_previews_run_at_once() {
    let (mut held, fields) = waiting_previews();
    let mut others: Vec<Tab> = (0..5).map(|_| held.server.tab()).collect();
    let file = held.file.clone();
    let ids: Vec<u64> = others
        .iter_mut()
        .map(|tab| {
            let view = tab.filter(&file, "n > 5");
            tab.send("export.preview", on(&view, "jsonl", "$.map(r => r.n)"))
        })
        .collect();
    let server = held.server.running();
    wait_until("four previews", || running_previews(server) == 4);
    // Without a place its query is not even read, or this would be an error.
    let wrong = on(&json!({ "id": fields["view"] }), "jsonl", "$.map(");
    wait_until("five previews", || asked_previews(server) == 5);
    // One that is too long is refused at once.
    let long = "$".repeat(QUERY_MOST + 1);
    let long = on(&json!({ "id": fields["view"] }), "jsonl", &long);
    assert_eq!(held.tab.refused("export.preview", long), "query");
    wait_until("the end of that one", || asked_previews(server) == 5);
    let id = held.tab.send("export.preview", wrong);
    // Else the time of one could begin after the clock was turned.
    wait_until("six previews", || asked_previews(server) == 6);
    assert_eq!(running_previews(server), 4);
    held.clock.advance(TIME);
    others.push(std::mem::replace(&mut held.tab, held.server.silent_tab()));
    for (tab, id) in others.iter_mut().zip(ids.into_iter().chain([id])) {
        let answer = tab.answer(id);
        assert_eq!(
            (&answer["end"], &answer["looked"]),
            (&json!("time"), &json!(0)),
            "{answer}"
        );
    }
    wait_until("the threads", || running_previews(server) == 0);
}

#[test]
fn a_preview_ends_with_its_view() {
    let (mut held, fields) = waiting_previews();
    let running = |held: &Held, count: usize| {
        let server = held.server.running();
        wait_until("the threads", || running_previews(server) == count);
    };
    let id = held.tab.send("export.preview", fields.clone());
    running(&held, 1);
    held.tab
        .ask("view.close", json!({ "view": fields["view"] }));
    assert_eq!(held.tab.answer(id)["code"], "not_open");
    running(&held, 0);

    let view = held.tab.filter(&held.file, "n > 5");
    let fields = on(&view, "jsonl", "$.map(r => r.n)");
    let mut other = held.server.tab();
    let view = other.filter(&held.file, "n > 5");
    other.send("export.preview", on(&view, "jsonl", "$.map(r => r.n)"));
    running(&held, 1);
    drop(other);
    running(&held, 0);

    let id = held.tab.send("export.preview", fields);
    running(&held, 1);
    // A preview is no export, so nobody is asked.
    held.tab
        .ask("session.create", json!({ "name": "x", "files": "none" }));
    assert_eq!(held.tab.answer(id)["code"], "not_open");
    running(&held, 0);
    wait_until("the passes", || load(held.server.running()).passes == 0);
}

#[test]
fn an_index_that_fails_ends_a_preview() {
    for filter in [None, Some(". > 1")] {
        // A server for each: an index that has failed is begun again at any time.
        let index = Gate::new();
        let with = Hooks {
            index_gate: Some(index.clone()),
            index_failure: Some(std::io::ErrorKind::TimedOut),
            ..hooks()
        };
        let (server, mut tab, file) = opened("a.json", "[1,2,3]", with);
        let _opened = OpenAtEnd(index.clone());
        let view = match filter {
            Some(filter) => tab.filter(&file, filter),
            None => tab.view(&file),
        };
        let id = tab.send("export.preview", on(&view, "jsonl", "$.map(r => r)"));
        wait_until("the preview", || running_previews(server.running()) == 1);
        index.open();
        assert_eq!(tab.answer(id)["code"], "read_failed");
    }
}

#[test]
fn a_preview_in_a_stage() {
    let content = "{\"n\":1,\"a\":1}\n{\"n\":2,\"a\":2}\n{\"n\":3\n{\"n\":4,\"a\":1}\n";
    let (_server, mut tab, file) = opened("a.jsonl", content, hooks());
    for (rest, text, looked, skipped) in [(false, "n\n1\n4\n", 2, 0), (true, "n\n2\n", 2, 1)] {
        let within = json!([{ "text": "a == 1", "rest": rest }]);
        let spec = json!({ "mode": "filter", "text": "", "within": within });
        let fields = json!({ "file": file["id"], "container": [], "spec": spec });
        let view = tab.ask("view.open", fields)["view"].take();
        let answer = preview(&mut tab, on(&view, "tsv", "$.map(r => ({n: r.n}))"));
        assert_eq!(answer["text"], text);
        assert_eq!(
            facts(&answer),
            (looked - skipped, looked, skipped, 0, "all")
        );
    }
}

/// A document is read while its preview waits for the end of a record.
#[test]
fn a_preview_of_an_object() {
    let (_server, mut tab, file) = opened("a.json", "{\"x\": {\"a\": 1}, \"y\\n\": 2}", hooks());
    let view = tab.view(&file);
    let answer = preview(&mut tab, on(&view, "jsonl", "$.map(r => [$key, $line, r])"));
    assert_eq!(answer["text"], "[\"x\",1,{\"a\":1}]\n[\"y\\n\",2,2]\n");
    let answer = preview(&mut tab, on(&view, "jsonl", ""));
    assert_eq!(answer["text"], "{\"a\": 1}\n2\n");
}

// ---------------------------------------------------------------- the analysis

fn analyzed(tab: &mut Tab, file: &Value, container: Value, text: &str, format: &str) -> Value {
    let fields = json!({
        "file": file["id"], "container": container, "text": text,
        "cursor": text.encode_utf16().count(), "format": format,
    });
    tab.ask("query.analyze", fields)
}

fn labels(answer: &Value) -> Vec<&str> {
    let offers = answer["completions"].as_array().expect("a list");
    offers
        .iter()
        .map(|offer| offer["label"].as_str().expect("a text"))
        .collect()
}

#[test]
fn a_query_is_analysed() {
    let content = "{\"level\":\"error\",\"user\":{\"id\":1}}\n";
    let (server, mut tab, file) = opened("a.jsonl", content, Hooks::default());
    tab.ask(
        "profile.get",
        json!({ "file": file["id"], "container": [] }),
    );
    let all = json!([]);

    let text = "$.map(r => ({id: r.id, who: {n: r.user.id}})) // all";
    let answer = analyzed(&mut tab, &file, all.clone(), text, "csv");
    assert_eq!(answer["error"], json!(null));
    assert_eq!(answer["columns"], json!(["id", "who.n"]));
    assert_eq!(answer["whole"], false);
    let tokens = answer["tokens"].as_array().expect("a list");
    let kinds: Vec<&str> = tokens
        .iter()
        .map(|token| token["type"].as_str().expect("a kind"))
        .collect();
    assert_eq!(tokens[0], json!({ "start": 0, "end": 1, "type": kinds[0] }));
    assert!(
        kinds.contains(&"name") && kinds.last() == Some(&"comment"),
        "{kinds:?}"
    );

    let answer = analyzed(
        &mut tab,
        &file,
        all.clone(),
        "$.map(r => Object.keys(r))",
        "csv",
    );
    assert_eq!(
        answer["error"]["message"],
        "A table needs a query that ends in {…} with fixed names."
    );
    assert_eq!(
        (&answer["error"]["start"], &answer["error"]["end"]),
        (&json!(2), &json!(5))
    );
    assert_eq!(answer.get("columns"), None);
    let answer = analyzed(
        &mut tab,
        &file,
        all.clone(),
        "$.map(r => Object.keys(r))",
        "json",
    );
    assert_eq!(
        (&answer["error"], &answer["whole"]),
        (&json!(null), &json!(true))
    );

    let answer = analyzed(&mut tab, &file, all.clone(), "$.map(r => r.", "jsonl");
    assert!(answer["error"]["message"].is_string());
    assert_eq!(labels(&answer)[..2], ["level", "user"]);
    let answer = analyzed(&mut tab, &file, all.clone(), "", "jsonl");
    assert_eq!(answer["error"], json!(null));
    assert_eq!(labels(&answer)[0], queries::START_FROM_FIELDS.as_str());
    assert!(
        !labels(&analyzed(
            &mut tab,
            &file,
            all.clone(),
            "$.map(r => $",
            "jsonl"
        ))
        .contains(&"$key")
    );

    // Above the limit nobody looks at it, as in the demo.
    let long = format!("$.map(r => r){}", " ".repeat(QUERY_MOST));
    let answer = analyzed(&mut tab, &file, all, &long, "jsonl");
    let error = json!({ "start": 0, "end": 0, "message": queries::TOO_LONG.as_str() });
    assert_eq!((&answer["error"], &answer["tokens"]), (&error, &json!([])));

    // The members of an object have names. And without a profile there are no fields.
    let path = server.write("in/b.json", "{\"x\": [{\"a\": 1}]}");
    let file = tab.open(&path);
    tab.indexed(&file);
    let answer = analyzed(&mut tab, &file, json!([]), "$.map(r => $", "jsonl");
    assert!(labels(&answer).contains(&"$key"), "{answer}");
    let answer = analyzed(&mut tab, &file, json!(["1"]), "$.map(r => r.", "jsonl");
    assert!(!labels(&answer).contains(&"a"), "{answer}");
    let gone = json!({ "file": file["id"], "container": ["5"], "text": "$", "cursor": 1 });
    assert_eq!(tab.refused("query.analyze", gone), "container_gone");
}

#[test]
fn an_analysis_of_a_query_leaves_the_filter_bar_alone() {
    let (_server, mut tab, file) = opened("a.jsonl", numbered_lines(3), hooks());
    for _ in 0..20 {
        let fields =
            |text: &str| json!({ "file": file["id"], "container": [], "text": text, "cursor": 1 });
        let filter = tab.send("analyze", fields("n > 1"));
        let query = tab.send("query.analyze", fields("$.map(r => r)"));
        assert_eq!(tab.answer(filter)["error"], json!(null));
        assert_eq!(tab.answer(query)["error"], json!(null));
    }
}

/// Exports have the threads that compile, and as many wait for one: with a query that takes
/// long, since its pattern names all letters again and again.
#[test]
fn the_analysis_of_another_tab_does_not_wait() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(3), hooks());
    let view = tab.view(&file);
    let query = format!("$.filter(r => /{}/i.test(r.s))", "\\PL".repeat(2_700));
    for n in 0..4 {
        let path = format!("out/{n}");
        tab.send("export", at(on(&view, "jsonl", &query), &path));
    }
    let running = server.running();
    wait_until("four exports", || planned_exports(running) == 4);
    let mut other = server.tab();
    let answer = analyzed(&mut other, &file, json!([]), "$.map(r => r)", "jsonl");
    assert_eq!(answer["error"], json!(null));
    let fields = json!({ "file": file["id"], "container": [], "text": "n > 1", "cursor": 1 });
    assert_eq!(other.ask("analyze", fields)["error"], json!(null));
    // An analysis that waits for its turn behind them comes when three have ended.
    assert!(planned_exports(running) >= 2);
}

/// A tab that reads nothing gets no more work done, and the others go on.
#[test]
fn many_requests_of_a_tab_that_reads_nothing() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(3), hooks());
    let view = tab.view(&file);
    let text = "(".repeat(QUERY_MOST);
    let analyze = json!({ "file": file["id"], "container": [], "text": text, "cursor": 1 });
    for n in 0..250 {
        match n % 3 {
            0 => tab.send("query.analyze", analyze.clone()),
            1 => tab.send("export.preview", on(&view, "jsonl", "$.map(r => r.n)")),
            _ => tab.send("export", at(on(&view, "jsonl", "$.map(r => r.n)"), "out/a")),
        };
    }
    let mut other = server.tab();
    let file = other.open(file["path"].as_str().expect("a path"));
    let view = other.view(&file);
    assert_eq!(
        preview(&mut other, on(&view, "jsonl", "$.map(r => r.n)"))["text"],
        "1\n2\n3\n"
    );
    let unsent = load(server.running()).unsent_bytes;
    // The room of a tab, and an answer that was put in line when there was some.
    assert!(unsent < 24 << 20, "{unsent}");
}

/// The page sends both while a query is typed.
#[test]
fn an_analysis_and_a_preview_do_not_end_each_other() {
    let (mut held, fields) = waiting_previews();
    let id = held.tab.send("export.preview", fields);
    let server = held.server.running();
    wait_until("the preview", || running_previews(server) == 1);
    let file = held.file.clone();
    let answer = analyzed(&mut held.tab, &file, json!([]), "$.map(r => r)", "jsonl");
    assert_eq!(answer["error"], json!(null));
    held.gate.open();
    let answer = held.tab.answer(id);
    let text = answer["text"].as_str().expect("the beginning");
    assert!(text.starts_with("6\n7\n"), "{text}");
}

/// A drive that hangs while a record is read, and one that is slow: nothing is waited for
/// when the time is up.
#[test]
fn a_read_does_not_hold_a_preview() {
    let reads = PassGate::new();
    let with = Hooks {
        preview_gate: Some(reads.clone()),
        ..hooks()
    };
    let mut held = held("a.jsonl", numbered_lines(9), with);
    let _opened = OpenPassesAtEnd(reads.clone());
    held.index.open();
    held.gate.open();
    let view = held.tab.view(&held.file);
    for (format, query, text) in [
        ("jsonl", "$.map(r => r.n)", "1\n2\n"),
        ("json", "$.map(r => r.n)", "[\n1,\n2"),
        ("jsonl", "$", "{\"n\":1}\n{\"n\":2}\n"),
        ("csv", "$.map(r => ({n: r.n}))", "n\r\n1\r\n2\r\n"),
    ] {
        reads.let_through(2);
        let before = reads.read();
        let id = held.tab.send("export.preview", on(&view, format, query));
        wait_until("the third record", || {
            reads.read() == before + 2 && reads.waiting() == 1
        });
        held.clock.advance(TIME);
        let answer = held.tab.answer(id);
        assert_eq!(
            (&answer["text"], facts(&answer)),
            (&json!(text), (2, 2, 0, 0, "time"))
        );

        // Its thread is still there, so the next one of the tab gets none, and is in time too.
        let id = held.tab.send("export.preview", on(&view, format, query));
        held.tab.settle();
        let clock = held.clock.clone();
        wait_until("the next preview", || clock.is_awaited());
        held.tab.settle();
        clock.advance(TIME);
        assert_eq!(held.tab.answer(id)["looked"], 0);
        assert_eq!(
            (reads.waiting(), running_previews(held.server.running())),
            (1, 1)
        );
        reads.let_through(1);
        let server = held.server.running();
        wait_until("the end of the thread", || running_previews(server) == 0);
    }
    reads.open();
    let answer = preview(&mut held.tab, on(&view, "json", "$.filter(r => r.n > 8)"));
    assert_eq!(answer["text"], "[\n{\"n\":9}");
}

/// Records above 64 MiB, which only an export without a query reads.
#[test]
fn a_preview_counts_large_records_as_its_export_does() {
    let long = "x".repeat(65 << 20);
    let content = format!(
        "{{\"n\":1}}\n{{\"n\":0,\"s\":\"{long}\"}}\n{{\"n\":3}}\n{{\"n\":\"{long}\n{{\"n\":5}}\n"
    );
    let (server, mut tab, file) = opened("a.jsonl", &content, hooks());
    let (all, some) = (tab.view(&file), tab.filter(&file, "n > 0"));
    let query = "$.map(r => r.n)";
    for (view, format, query, expected) in [
        // The second one is shown as far as there is room, and is the last.
        (&all, "jsonl", "$", (2, 2, 0, 0, "limit")),
        (&all, "json", "$", (2, 2, 0, 0, "limit")),
        (&all, "jsonl", query, (3, 5, 0, 2, "all")),
        (&some, "jsonl", "$", (3, 3, 0, 2, "all")),
        (&some, "json", "$", (3, 3, 0, 2, "all")),
        (&some, "jsonl", query, (3, 3, 0, 2, "all")),
        // Up to the first output only the first of the two was passed over.
        (
            &some,
            "jsonl",
            "$.flatMap(r => \"1\".padStart(39, \"1\").split(\"\")).filter(x => $line > 1)",
            (20, 2, 0, 1, "limit"),
        ),
    ] {
        let fields = on(view, format, query);
        let answer = preview(&mut tab, fields.clone());
        assert_eq!(facts(&answer), expected, "{fields}");
        let answered = tab.ask("export", fields.clone());
        let id = answered["download"].as_str().expect("an id");
        let whole = server.get(&format!("/download/{id}"), &[&server.own_cookie()]);
        let text = answer["text"].as_str().expect("a text");
        let text = text.strip_suffix('…').unwrap_or(text);
        assert!(whole.body.starts_with(text.as_bytes()), "{fields}");
        if expected.4 == "all" {
            let of_export = (&answered["records"], &answered["failed"]);
            assert_eq!(
                of_export,
                (&answer["outputs"], &answer["failed"]),
                "{fields}"
            );
        }
    }
    // One that is broken at its end is no item of an array, and that is known before.
    let last = tab.filter(&file, "$line > 3");
    let answer = preview(&mut tab, on(&last, "json", "$"));
    assert_eq!(answer["text"], "[\n{\"n\":5}");
    assert_eq!(facts(&answer), (1, 2, 1, 0, "all"));
}

/// The page hears it although nobody watches the disk.
#[test]
fn a_file_that_was_rewritten_has_no_preview() {
    let with = Hooks {
        no_watcher: true,
        ..hooks()
    };
    let content: String = (0..200).map(|n| format!("{{\"n\":{n:0>90}}}\n")).collect();
    for query in ["$", "$.filter(r => false)"] {
        let (server, mut tab, file) = opened("a.jsonl", &content, with.clone());
        let view = tab.view(&file);
        tab.indexed(&file);
        // The same size, but no line starts where one did.
        fs::write(server.path("in/a.jsonl"), "1".repeat(content.len())).expect("a file");
        let error = error(&mut tab, "export.preview", on(&view, "json", query));
        assert_eq!(error["code"], "changed", "{error}");
        tab.next_that("file.changed", |message| {
            message["ev"] == "file.changed" && message["what"] == "changed"
        });
    }
}

/// A page of records is 1,024 of them, and those of a filter that are too large to be tested
/// are looked for page by page, in one chunk after the other.
#[test]
fn a_large_view_is_counted_to_its_end() {
    let long = "x".repeat(65 << 20);
    // The large one is the last that begins in its chunk, on the third page.
    let part = format!("{}{{\"s\":\"{long}\"}}\n", "{\"n\":0}\n".repeat(2_500));
    let matches = "{\"n\":1}\n".repeat(30);
    let lines = format!("{part}{part}{matches}{{\"s\":\"{long}\"}}\n");
    // Of the two large members the second one is behind the last match that is shown, in the
    // same chunk.
    let members: String = (0..30).map(|n| format!("\"m{n}\":1,")).collect();
    let object = format!("{{\"a\":\"{long}\",{members}\"z\":\"{long}\"}}");
    for (name, content, filter, before, all) in [
        ("a.jsonl", lines, "n > 0", 2, 3),
        ("a.json", object, ". > 0", 1, 2),
    ] {
        let (_server, mut tab, file) = opened(name, content, hooks());
        let view = tab.filter(&file, filter);
        let answer = preview(&mut tab, on(&view, "jsonl", "$"));
        assert_eq!(facts(&answer), (20, 20, 0, before, "limit"), "{name}");
        let answer = preview(&mut tab, on(&view, "jsonl", "$.filter(r => false)"));
        assert_eq!(facts(&answer), (0, 30, 0, all, "all"), "{name}");
    }
}

/// Held before the output, and before the record, with which a preview reaches its limit.
/// The time ends it when it is up before that, and the limit when it comes first.
#[test]
fn a_preview_says_what_ended_it() {
    let reads = PassGate::new();
    let with = Hooks {
        preview_gate: Some(reads.clone()),
        ..hooks()
    };
    let mut held = held("a.jsonl", numbered_lines(1_001), with);
    let _opened = OpenPassesAtEnd(reads.clone());
    held.index.open();
    held.gate.open();
    let view = held.tab.view(&held.file);
    for (query, most, outputs) in [
        ("$.map(r => r.n)", 20, 20),
        ("$.filter(r => false)", 1_000, 0),
    ] {
        for is_in_time in [false, true] {
            let before = reads.read();
            reads.let_through(most - 1);
            let id = held.tab.send("export.preview", on(&view, "jsonl", query));
            wait_until("the last record", || {
                reads.read() == before + most - 1 && reads.waiting() == 1
            });
            let answer = if is_in_time {
                // The last moment of its time, and the last record.
                held.clock.advance(TIME - Duration::from_nanos(1));
                reads.let_through(1);
                let answer = held.tab.answer(id);
                held.clock.advance(Duration::from_nanos(1));
                answer
            } else {
                held.clock.advance(TIME);
                let answer = held.tab.answer(id);
                reads.let_through(1);
                answer
            };
            let (looked, end) = if is_in_time {
                (most, "limit")
            } else {
                (most - 1, "time")
            };
            let outputs = if outputs == 0 { 0 } else { looked as u64 };
            assert_eq!(
                facts(&answer),
                (outputs, looked as u64, 0, 0, end),
                "{query}"
            );
            let server = held.server.running();
            wait_until("the end of the thread", || running_previews(server) == 0);
        }
    }
}

/// Bytes behind the end change nothing for lines. A document that grew is another one.
#[test]
fn a_document_that_grew_has_no_preview() {
    for (name, content, more, expected) in [
        ("a.jsonl", "1\n2\n", "3\n", json!("1\n2\n")),
        ("a.json", "[1,2]", " ", json!(null)),
    ] {
        let with = Hooks {
            no_watcher: true,
            ..hooks()
        };
        let (server, mut tab, file) = opened(name, content, with);
        let view = tab.view(&file);
        tab.indexed(&file);
        fs::write(
            server.path(&format!("in/{name}")),
            format!("{content}{more}"),
        )
        .expect("a file");
        let id = tab.send("export.preview", on(&view, "jsonl", "$"));
        let answer = tab.answer(id);
        assert_eq!(answer["text"], expected, "{answer}");
        if expected.is_null() {
            assert_eq!(answer["code"], "changed");
        }
    }
}

/// Its text is ready, and only the number of what could not be tested is missing. No large
/// record is read for that: the pass gate counts the chunks that are.
#[test]
fn a_ready_preview_reads_no_large_record_again() {
    let long = "x".repeat(65 << 20);
    let small: String = (1..40).map(|n| format!("{{\"n\":{n}}}\n")).collect();
    let content = format!("{{\"s\":\"{long}\"}}\n{small}");
    let mut held = held("a.jsonl", content, hooks());
    held.index.open();
    held.gate.open();
    let view = held.tab.filter(&held.file, "n > 0");
    held.tab.counted(&view);
    let read = held.gate.read();
    let answer = preview(&mut held.tab, on(&view, "jsonl", "$"));
    assert_eq!(facts(&answer), (20, 20, 0, 1, "limit"));
    assert_eq!(held.gate.read(), read);
}

/// With changes among the first records, in all formats, with a filter and without. The
/// records marked deleted are not even counted as looked at.
#[test]
fn a_preview_is_the_beginning_of_an_export_with_changes() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks());
    let some = tab.filter(&file, "n > 2");
    tab.counted(&some);
    let of = |kind: &str, id: &str| json!({ "kind": kind, "container": [], "id": id });
    let mut changes = vec![
        json!({ "kind": "set", "container": [], "id": "0", "path": ["n"], "text": "70" }),
        json!({ "kind": "insert", "container": [], "after": null, "text": "{\"n\":100}" }),
        json!({ "kind": "insert", "container": [], "after": "16", "text": "{\"n\": 101}" }),
        json!({ "kind": "replace", "container": [], "id": "24", "text": "{\"n\":0}" }),
        json!({ "kind": "rename", "container": [], "id": "32", "path": ["n"], "to": "m" }),
    ];
    changes.push(of("delete", "8"));
    changes.push(of("delete", "40"));
    for change in changes {
        tab.ask(
            "change.add",
            json!({ "file": file["id"], "change": change }),
        );
    }
    for (view, looked) in [(tab.view(&file), 9), (some, 7)] {
        for (format, query) in [
            ("jsonl", "$"),
            ("json", "$"),
            ("jsonl", "$.map(r => [$line, r])"),
            ("csv", "$.map(r => ({n: r.n, m: r.m}))"),
        ] {
            let fields = on(&view, format, query);
            let answer = preview(&mut tab, fields.clone());
            assert_eq!(facts(&answer), (looked, looked, 0, 0, "all"), "{fields}");
            let text = answer["text"].as_str().expect("a text");
            let text = text.to_owned() + if format == "json" { "\n]\n" } else { "" };
            assert_eq!(exported(&server, &mut tab, &fields), text, "{fields}");
        }
    }
}

/// The preview says what an export would leave out, as the records look now.
#[test]
fn a_preview_leaves_out_what_is_broken_now() {
    let (_server, mut tab, file) = opened("a.jsonl", "1\n{\"n\":\n3\n", hooks());
    let view = tab.view(&file);
    let fields = json!({ "view": view["id"], "format": "json" });
    let before = preview(&mut tab, fields.clone());
    assert_eq!(facts(&before), (2, 3, 1, 0, "all"));
    let mend = json!({ "kind": "replace", "container": [], "id": "2", "text": "2" });
    tab.ask("change.add", json!({ "file": file["id"], "change": mend }));
    let after = preview(&mut tab, fields);
    assert_eq!(facts(&after), (3, 3, 0, 0, "all"));
    assert_eq!(after["text"], "[\n1,\n2,\n3");
}

// ------------------------------------------------------------- the profile of now

/// With the real profile.
fn sampled() -> Hooks {
    Hooks {
        profile: None,
        ..hooks()
    }
}

fn step(tab: &mut Tab, file: &Value, op: &str) {
    tab.ask(op, json!({ "file": file["id"] }));
}

fn add(tab: &mut Tab, file: &Value, change: Value) -> Value {
    let fields = json!({ "file": file["id"], "change": change });
    tab.ask("change.add", fields)["seq"].clone()
}

/// The fields that the next `profile.get` names, and how many records it knows.
fn fields_of(tab: &mut Tab, file: &Value, container: &Value) -> (Vec<String>, Value, Value) {
    let fields = json!({ "file": file["id"], "container": container });
    let profile = tab.ask("profile.get", fields);
    let all = profile["fields"].as_array().expect("a list");
    let name = |field: &Value| field["path"].as_str().expect("a path").to_owned();
    let mut names: Vec<String> = all.iter().map(name).collect();
    names.sort();
    (names, profile["sampled"].clone(), profile["whole"].clone())
}

/// A bulk change that comes or goes tells each tab of a new profile, once, and it has the fields
/// of then. A change of one record tells nothing.
#[test]
fn the_profile_follows_a_bulk_change() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), sampled());
    let mut other = server.tab();
    let root = json!([]);
    // Whichever comes first: the answer or the event.
    let before = fields_of(&mut tab, &file, &root);
    assert_eq!(before, (vec!["n".to_owned()], json!(9), json!(true)));
    let view = tab.filter(&file, "n > 6");
    tab.counted(&view);
    other.settle();
    for one in [&mut tab, &mut other] {
        one.waiting.clear();
    }
    let mut follows = |tab: &mut Tab, what: &str, names: &[&str]| {
        for one in [&mut *tab, &mut other] {
            let ready = one.event("profile.ready");
            assert_eq!(
                (&ready["file"], &ready["container"]),
                (&file["id"], &root),
                "{what}"
            );
            let (now, sampled, whole) = fields_of(one, &file, &root);
            assert_eq!(
                (now, sampled, whole),
                (
                    names.iter().map(|name| (*name).to_owned()).collect(),
                    json!(9),
                    json!(true)
                ),
                "{what}"
            );
            one.settle();
            let names = one.names();
            assert!(
                !names.contains(&"\"profile.ready\"".to_owned()),
                "{what}: {names:?}"
            );
        }
    };
    let bulk = |action: Value| json!({ "kind": "bulk", "view": view["id"], "action": action });
    let set = json!({
        "kind": "replace", "container": [], "id": "0", "text": "{\"n\":1,\"one\":1}",
    });
    add(&mut tab, &file, set.clone());
    // A table takes one of its own for it, and nobody is told of that one.
    let table = json!({ "view": view["id"], "format": "csv" });
    assert_eq!(
        preview(&mut tab, table)["text"],
        "n,one\r\n7,\r\n8,\r\n9,\r\n"
    );
    let seq = add(
        &mut tab,
        &file,
        bulk(json!({ "op": "set", "path": "b", "text": "1" })),
    );
    // Only one, though two changes were made: that of one record tells nothing.
    follows(&mut tab, "a bulk change", &["b", "n", "one"]);
    step(&mut tab, &file, "change.undo");
    follows(&mut tab, "undo", &["n", "one"]);
    step(&mut tab, &file, "change.redo");
    follows(&mut tab, "redo", &["b", "n", "one"]);
    tab.ask("change.revert", json!({ "file": file["id"], "seq": seq }));
    follows(&mut tab, "revert", &["n", "one"]);
    step(&mut tab, &file, "change.undo");
    follows(&mut tab, "undo of the revert", &["b", "n", "one"]);
    step(&mut tab, &file, "change.discard");
    follows(&mut tab, "discard", &["n"]);
    // Nothing of it is a bulk change.
    add(&mut tab, &file, set);
    step(&mut tab, &file, "change.undo");
    step(&mut tab, &file, "change.redo");
    step(&mut tab, &file, "change.discard");
    tab.count_that(&view, "the count of now", |count| count["done"] == true);
    // It comes behind them, and it is the only one.
    let gone = json!({ "op": "delete" });
    add(&mut tab, &file, bulk(gone));
    for one in [&mut tab, &mut other] {
        one.event("profile.ready");
        assert_eq!(
            fields_of(one, &file, &root),
            (vec!["n".to_owned()], json!(6), json!(true))
        );
        one.settle();
        assert!(!one.names().contains(&"\"profile.ready\"".to_owned()));
    }
}

/// A list in the file has a profile of its own when somebody has asked for it, and it follows,
/// too: here a bulk change of the records around it.
#[test]
fn the_profile_of_a_list_follows() {
    let content = "[{\"l\":[{\"a\":1},{\"a\":2}]},{\"n\":1}]";
    let (_server, mut tab, file) = opened("a.json", content, sampled());
    tab.indexed(&file);
    let list = json!(["1", "l"]);
    tab.view_in(&file, list.clone());
    let names = |of: &[&str]| of.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
    assert_eq!(fields_of(&mut tab, &file, &list).0, names(&["a"]));
    let view = tab.filter(&file, "exists(l)");
    tab.counted(&view);
    tab.settle();
    tab.waiting.clear();
    let action = json!({ "op": "rename", "path": "l[].a", "to": "z" });
    add(
        &mut tab,
        &file,
        json!({ "kind": "bulk", "view": view["id"], "action": action }),
    );
    let ready = |tab: &mut Tab, container: &Value| {
        tab.next_that("profile.ready", |message| {
            message["ev"] == "profile.ready" && message["container"] == *container
        });
    };
    ready(&mut tab, &list);
    ready(&mut tab, &json!([]));
    assert_eq!(fields_of(&mut tab, &file, &list).0, names(&["z"]));
}

/// The columns of a table without a query are the fields of now, also right behind the change:
/// the old profile would name one that is gone.
#[test]
fn a_table_has_the_columns_of_now() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(3), sampled());
    fields_of(&mut tab, &file, &json!([]));
    let view = tab.filter(&file, "$bytes > 0");
    for (from, to) in [("n", "m"), ("m", "o"), ("o", "p")] {
        tab.count_that(&view, "the count of now", |count| count["done"] == true);
        let action = json!({ "op": "rename", "path": from, "to": to });
        add(
            &mut tab,
            &file,
            json!({ "kind": "bulk", "view": view["id"], "action": action }),
        );
        let fields = json!({ "view": view["id"], "format": "tsv" });
        let answer = preview(&mut tab, fields.clone());
        assert_eq!(answer["text"], format!("{to}\n1\n2\n3\n"));
        assert_eq!(
            exported(&server, &mut tab, &fields),
            format!("{to}\n1\n2\n3\n")
        );
    }
}

/// They would take the thousand records that a preview looks at.
#[test]
fn a_preview_does_not_look_at_deleted_records() {
    let (_server, mut tab, file) = opened("a.jsonl", numbered_lines(1_003), hooks());
    let most = tab.filter(&file, "n <= 1000");
    tab.counted(&most);
    let action = json!({ "op": "delete" });
    add(
        &mut tab,
        &file,
        json!({ "kind": "bulk", "view": most["id"], "action": action }),
    );
    for view in [tab.view(&file), tab.filter(&file, "n > 0")] {
        let answer = preview(&mut tab, json!({ "view": view["id"], "format": "jsonl" }));
        assert_eq!(facts(&answer), (3, 3, 0, 0, "all"));
        assert_eq!(answer["text"], "{\"n\":1001}\n{\"n\":1002}\n{\"n\":1003}\n");
    }
}

/// A record that is too large to be read is tested by its size, and that is the size of now.
#[test]
fn a_large_record_is_counted_by_its_size_of_now() {
    let large = format!("{{\"n\":1,\"x\":\"{}\"}}", "x".repeat(65 << 20));
    let (server, mut tab, file) = opened("a.jsonl", format!("{large}\n{{\"n\":2}}\n"), hooks());
    let view = tab.filter(&file, &format!("$bytes <= {} and n > 0", large.len()));
    // Only its text would tell.
    assert_eq!(tab.counted(&view)["skipped"], 1);
    let fields = json!({ "view": view["id"], "format": "jsonl" });
    let failed = |server: &Server, tab: &mut Tab| {
        let mut to = fields.clone();
        to["path"] = json!(server.path("out.jsonl").to_string_lossy());
        to["overwrite"] = json!(true);
        let answer = tab.ask("export", to);
        (answer["records"].clone(), answer["failed"].clone())
    };
    assert_eq!(failed(&server, &mut tab), (json!(1), json!(1)));
    let set = json!({
        "kind": "set", "container": [], "id": "0", "path": ["n"], "text": "10",
    });
    add(&mut tab, &file, set);
    tab.count_that(&view, "the count of now", |count| {
        count["done"] == true && count["skipped"] == 0
    });
    assert_eq!(failed(&server, &mut tab), (json!(1), json!(0)));
}

// ------------------------------------------- the columns are of the moment of the rows

/// The preview of a table without a query and the file itself, which are the same.
fn table(server: &Server, tab: &mut Tab, view: &Value) -> String {
    let fields = json!({ "view": view["id"], "format": "csv" });
    let shown = preview(tab, fields.clone());
    let file = exported(server, tab, &fields);
    let text = shown["text"].as_str().expect("a text");
    assert!(file.starts_with(text) && !text.is_empty(), "{text}\n{file}");
    file
}

/// No bulk change is among them, so nobody has taken the profile again.
#[test]
fn a_table_has_the_fields_of_single_changes() {
    let content: String = (0..5)
        .map(|n| format!("{{\"a\":{n},\"b\":\"x\"}}\n"))
        .collect();
    let (server, mut tab, file) = opened("a.jsonl", &content, sampled());
    fields_of(&mut tab, &file, &json!([]));
    let id = |line: usize| (line * content.len() / 5).to_string();
    let views = [tab.view(&file), tab.filter(&file, "$bytes > 0")];
    let of = |kind: &str| json!({ "kind": kind, "container": [] });
    let mut replace = of("replace");
    (replace["id"], replace["text"]) = (json!(id(0)), json!("{\"a\":1,\"new\":\"VALUE\"}"));
    let mut rename = of("rename");
    rename["id"] = json!(id(1));
    (rename["path"], rename["to"]) = (json!(["a"]), json!("renamed"));
    let mut insert = of("insert");
    (insert["after"], insert["text"]) = (Value::Null, json!("{\"fresh\":1}"));
    for change in [replace, rename, insert] {
        add(&mut tab, &file, change);
    }
    for view in &views {
        let file = table(&server, &mut tab, view);
        let (head, rows) = file.split_once("\r\n").expect("a line");
        let names: std::collections::BTreeSet<&str> = head.split(',').collect();
        assert_eq!(names, ["a", "b", "fresh", "new", "renamed"].into());
        assert!(rows.contains("VALUE"), "{file}");
    }
}

/// In a file that is only sampled, a change can lie where nobody looks.
#[test]
fn a_table_has_the_fields_of_changes_outside_of_the_sample() {
    let line = |n: usize| format!("{{\"n\":{n:05}}}\n").replace(":0", ":1");
    let content: String = (0..30_000).map(line).collect();
    let (server, mut tab, file) = opened("a.jsonl", &content, sampled());
    let view = tab.view(&file);
    let bytes = line(0).len();
    // Of each 150 records the first 100 are sampled.
    let changed = (140 * bytes).to_string();
    let text = "{\"n\":1,\"far\":2}";
    add(
        &mut tab,
        &file,
        json!({ "kind": "replace", "container": [], "id": changed, "text": text }),
    );
    let after = (290 * bytes).to_string();
    let insert =
        json!({ "kind": "insert", "container": [], "after": after, "text": "{\"new\":3}" });
    add(&mut tab, &file, insert);
    let written = table(&server, &mut tab, &view);
    let head = written.lines().next().expect("a line");
    assert_eq!(head, "n,far,new");
    assert_eq!(written.lines().nth(141), Some("1,2,"));
}

/// The state of the rows is taken, and then steps come before the fields are known.
#[test]
fn the_columns_and_the_rows_are_of_one_state() {
    let gate = Gate::new();
    let hooks = Hooks {
        folder_gate: Some(gate.clone()),
        ..sampled()
    };
    gate.open();
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks);
    let _opened = OpenAtEnd(gate.clone());
    let view = tab.filter(&file, "$bytes > 0");
    tab.counted(&view);
    let rename = |from: &str, to: &str| {
        let action = json!({ "op": "rename", "path": from, "to": to });
        json!({ "kind": "bulk", "view": view["id"], "action": action })
    };
    let begun = |tab: &mut Tab, name: &str| {
        gate.close();
        let passes = load(server.running()).passes;
        let fields = json!({ "view": view["id"], "format": "tsv" });
        let id = tab.send("export", at(fields, name));
        wait_until("its state", || load(server.running()).passes > passes);
        id
    };
    // Of the file without changes, before a bulk change.
    let first = begun(&mut tab, "out/a.tsv");
    add(&mut tab, &file, rename("n", "zz"));
    gate.open();
    assert_eq!(tab.answer(first)["records"], 9);
    tab.count_that(&view, "the count of now", |count| count["done"] == true);
    // With that change, before it is taken back.
    let second = begun(&mut tab, "out/b.tsv");
    step(&mut tab, &file, "change.undo");
    gate.open();
    assert_eq!(tab.answer(second)["records"], 9);
    let numbers: String = (1..=9).map(|n| format!("{n}\n")).collect();
    for (name, head) in [("out/a.tsv", "n"), ("out/b.tsv", "zz")] {
        let text = fs::read_to_string(server.path(name)).expect("a file");
        assert_eq!(text, format!("{head}\n{numbers}"));
    }
}
