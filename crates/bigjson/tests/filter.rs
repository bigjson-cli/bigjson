//! Views with a filter: their windows, their count, and how they end (design
//! spec, section 8, "The pass", and section 12, "Rules for windows").

mod support;

use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::sync::Arc;
use std::time::Instant;

use bigjson::server::testing::{
    Gate, Hooks, Load, PassGate, guessed_filter_bytes, indexed_chunks, load,
};
use bigjson_core::limits::{
    CHUNK_BYTES, DENSITY_PARTS, GIB, MIB, PASS_SPARE_CORES, PROGRESS_EVENTS_PER_SECOND,
    TESTED_RECORD_MAX_BYTES,
};
use bigjson_core::profile::Profile;
use bigjson_text::{files, filters, terminal};
use serde_json::{Value, json};
use support::indexes::{
    LOGS_PER_CHUNK, any_size, errors_in, field_files, fields, gated, index, listed, log, logs, of,
    ready, with_logs,
};
use support::server::{
    LINES_PER_CHUNK, OpenAtEnd, OpenPassesAtEnd, Place, Server, chunks_of_lines, numbered_lines,
    replace_unnoticed, saved_file, wait_until,
};
use support::tab::{Tab, each, window, with_filter};

/// The records of a chunk of [`chunks_of_lines`].
const LINES: u64 = LINES_PER_CHUNK as u64;

/// The threads that test chunks. So many chunks are taken before a gate, before
/// anybody can wish for another one.
fn pass_threads() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    cores.saturating_sub(PASS_SPARE_CORES).max(1)
}

fn without_profile(hooks: Hooks) -> Hooks {
    Hooks {
        profile: Some(Arc::new(|_, _| Ok(Profile::default()))),
        ..hooks
    }
}

/// A server, a tab and an open file.
fn opened(name: &str, content: impl AsRef<[u8]>, hooks: Hooks) -> (Server, Tab, Value) {
    let server = Place::new().start_with(&[], without_profile(hooks));
    let path = server.write(name, content);
    let mut tab = server.tab();
    let file = tab.open(&path);
    (server, tab, file)
}

/// The same with so many chunks and a gate before each. The last value opens it
/// at the end: it has to be dropped before the server.
fn held(chunks: usize) -> (PassGate, Server, Tab, Value, OpenPassesAtEnd) {
    let gate = PassGate::new();
    let hooks = Hooks {
        pass_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let (server, tab, file) = opened("a.jsonl", chunks_of_lines(chunks), hooks);
    (gate.clone(), server, tab, file, OpenPassesAtEnd(gate))
}

/// `{"n": …}` of each record.
fn numbers(records: &[Value]) -> Vec<u64> {
    let number = |record: &Value| {
        let text: Value = serde_json::from_str(record["text"].as_str()?).ok()?;
        text["n"].as_u64()
    };
    records
        .iter()
        .map(|record| number(record).expect("n"))
        .collect()
}

fn start() -> Value {
    json!({ "fraction": 0 })
}

fn sum(ticks: &Value) -> u64 {
    let ticks = ticks.as_array().expect("a list");
    ticks
        .iter()
        .map(|tick| tick.as_u64().expect("a number"))
        .sum()
}

fn has_message(tab: &Tab, name: &str) -> bool {
    tab.waiting.iter().any(|message| message["ev"] == name)
}

// ------------------------------------------------------------------- opening

#[test]
fn a_filter_names_the_texts_to_mark() {
    let (_server, mut tab, file) = opened("a.jsonl", numbered_lines(3), Hooks::default());
    let view = tab.filter(&file, "msg contains \"a\"");
    assert_eq!(
        view["highlights"],
        json!([{ "kind": "text", "text": "a", "ignoreCase": false }])
    );
    let view = tab.filter(&file, "msg icontains \"a\" and b matches /x+/i");
    assert_eq!(
        view["highlights"],
        json!([
            { "kind": "text", "text": "a", "ignoreCase": true },
            { "kind": "pattern", "pattern": "x+", "flags": "i" },
        ])
    );
    let view = tab.filter(&file, "level == \"a\"");
    assert_eq!(view.get("highlights"), None);
}

#[test]
fn a_wrong_filter_changes_nothing() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(30), Hooks::default());
    let older = tab.filter(&file, "n > 10");
    let before = load(server.running()).passes;
    for (text, code, start, end) in [
        ("level ==", "filter", 8, 8),
        ("a matches /(?=b)/", "regex", 10, 17),
        // Blanks before it count, as in the text that was typed.
        ("  a matches /(?=b)/", "regex", 12, 19),
    ] {
        let id = tab.send("view.open", with_filter(&file, json!([]), text));
        let error = tab.answer(id);
        assert_eq!(
            (&error["ev"], &error["code"]),
            (&json!("error"), &json!(code))
        );
        assert_eq!(
            error["span"],
            json!({ "start": start, "end": end }),
            "{text}"
        );
        let message = error["message"].as_str().expect("a sentence");
        assert!(
            !message.is_empty() && !message.contains("column"),
            "{message}"
        );
    }
    assert_eq!(load(server.running()).passes, before);
    let id = tab.send("view.window", window(&older, start(), 1, 200));
    assert_eq!(
        numbers(&tab.whole_window(id).0),
        (11..=30).collect::<Vec<_>>()
    );
}

#[test]
fn a_filter_that_is_too_long_is_refused() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(3), Hooks::default());
    // It would compile, however long it is.
    let too_long = format!("n > 1{}", " ".repeat(MIB as usize + 1 - 5));
    let id = tab.send("view.open", with_filter(&file, json!([]), &too_long));
    let error = tab.answer(id);
    assert_eq!(
        (&error["code"], &error["message"]),
        (&json!("filter"), &json!(filters::TOO_LONG.as_str()))
    );
    assert_eq!(load(server.running()).passes, 0);
    let view = tab.filter(&file, &too_long[..too_long.len() - 1]);
    assert_eq!(tab.counted(&view)["matched"], 2);
    // Also when the same condition is open, without the blanks.
    let fields = with_filter(&file, json!([]), &too_long);
    assert_eq!(tab.refused("view.open", fields), "filter");
}

/// So many expressions that each fill what a thread keeps for its searches: more
/// than half of what all filters may take, but not all of it.
/// Each is long as well: with one thread, as on 2 cores, the 100 that count would
/// else not come to that.
fn heavy(name: &str) -> String {
    let one = |n: usize| format!("n matches /{name}{n}[a-c].{{1400}}x/");
    let mut text = one(0);
    for n in 1..300 {
        let longer = format!("{text} or {}", one(n));
        if guessed_filter_bytes(&longer, pass_threads()) > 9 * GIB / 10 {
            break;
        }
        text = longer;
    }
    text
}

#[test]
fn heavy_filters_have_a_limit() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), Hooks::default());
    assert!(guessed_filter_bytes(&heavy("a"), pass_threads()) > GIB / 2);
    let mut other = server.tab();
    let first = tab.filter(&file, &heavy("a"));
    let refused = |tab: &mut Tab, text: &str| {
        let id = tab.send("view.open", with_filter(&file, json!([]), text));
        tab.answer(id)["message"].clone()
    };
    assert_eq!(refused(&mut other, &heavy("b")), filters::NO_ROOM.as_str());
    // A small one is always allowed, and so is another view of the same.
    other.filter(&file, "n == 1");
    let same = other.filter(&file, &heavy("a"));
    // The page opens the new view before it closes the old one. But another tab
    // needs the old one here.
    assert_eq!(refused(&mut tab, &heavy("b")), filters::NO_ROOM.as_str());
    other.ask("view.close", json!({ "view": same["id"] }));
    let second = tab.filter(&file, &heavy("b"));
    // The old one did not go.
    assert_eq!(refused(&mut tab, &heavy("c")), filters::NO_ROOM.as_str());
    tab.ask("view.close", json!({ "view": first["id"] }));
    let third = tab.filter(&file, &heavy("c"));
    for view in [second, third] {
        tab.ask("view.close", json!({ "view": view["id"] }));
    }
    other.filter(&file, &heavy("d"));
}

/// The user types on while the server still compiles the filter before.
#[test]
fn a_heavy_filter_replaces_one_that_is_not_there_yet() {
    let (_server, mut tab, file) = opened("a.jsonl", numbered_lines(9), Hooks::default());
    let ids = ["a", "b"].map(|name| {
        let fields = with_filter(&file, json!([]), &heavy(name));
        tab.send("view.open", fields)
    });
    for id in ids {
        let answer = tab.answer(id);
        assert!(answer["view"].is_object(), "{answer}");
    }
}

/// Only a filter of the same list is replaced.
#[test]
fn a_heavy_filter_in_another_list_needs_its_own_room() {
    let text = "{\"items\":[1,2]}\n{\"items\":[3]}\n";
    let (_server, mut tab, file) = opened("a.jsonl", text, Hooks::default());
    let first = tab.filter(&file, &heavy("a"));
    let inside = with_filter(&file, json!(["0", "items"]), &heavy("b"));
    let id = tab.send("view.open", inside.clone());
    assert_eq!(tab.answer(id)["code"], "filter");
    tab.ask("view.close", json!({ "view": first["id"] }));
    let id = tab.send("view.open", inside);
    assert!(tab.answer(id)["view"].is_object());
}

/// Not even what is wrong with it is said: to compile it takes the memory.
#[test]
fn a_filter_that_is_too_heavy_is_not_compiled() {
    let (_server, mut tab, file) = opened("a.jsonl", numbered_lines(9), Hooks::default());
    let text = "n matches /[a-c].{1400}x/ or ".repeat(1_000);
    assert!(guessed_filter_bytes(&text, pass_threads()) > GIB);
    let id = tab.send("view.open", with_filter(&file, json!([]), &text));
    let answer = tab.answer(id);
    assert_eq!(answer["code"], "filter");
    assert_eq!(answer["message"], filters::NEEDS_TOO_MUCH_MEMORY.as_str());
}

/// Each character of a search stands for itself, so what looks like an expression is none.
#[test]
fn a_search_is_not_as_heavy_as_a_filter() {
    let (_server, mut tab, file) = opened("a.jsonl", numbered_lines(9), Hooks::default());
    let text = "n matches /[a-c].{1400}x/ or ".repeat(100);
    assert!(guessed_filter_bytes(&text, pass_threads()) > GIB);
    let mut fields = with_filter(&file, json!([]), "");
    fields["spec"]["within"] = json!([{ "text": text, "search": true }]);
    let view = tab.ask("view.open", fields)["view"].take();
    assert_eq!(tab.counted(&view)["matched"], 0);
}

/// The number of matches is on screen, and stays there.
#[test]
fn a_count_that_is_done_survives_a_change() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), Hooks::default());
    let (request, view) = open_view(&mut tab, &file, "n > 3");
    assert_eq!(tab.counted(&view)["matched"], 6);
    let mut lines = OpenOptions::new()
        .write(true)
        .open(server.path("a.jsonl"))
        .expect("the file is there");
    lines.write_all(b"[\"x\"]").expect("it is written");
    drop(lines);
    assert_eq!(tab.event("file.changed")["what"], "changed");
    // Its passes have ended when a window fails.
    let fields = window(&view, start(), 1, 1);
    let until = Instant::now() + support::PATIENCE;
    loop {
        let id = tab.send("view.window", fields.clone());
        if tab.answer(id)["code"] == "changed" {
            break;
        }
        assert!(Instant::now() < until, "the pass goes on");
    }
    tab.ask("cancel", json!({ "target": request }));
    // A later view of the tab has its last count, so the task of this one had its
    // turn, too.
    let later = tab.filter(&file, "n > 4");
    tab.count_that(&later, "the end", |count| {
        count["done"] == true || count["cancelled"] == true
    });
    tab.settle();
    let of_view = |message: &&Value| message["ev"] == "view.count" && message["view"] == view["id"];
    let more = tab.waiting.iter().filter(of_view).count();
    assert_eq!(more, 0, "{:?}", tab.names());
}

/// The result of a filter is kept by its name. It is never one of the file from before.
#[test]
fn a_filter_is_counted_anew_in_a_file_that_was_replaced() {
    for name in ["a.jsonl", "a.json"] {
        let list = |numbers: std::ops::Range<u64>| {
            let lines: Vec<String> = numbers.map(|n| format!("{{\"n\":{n}}}")).collect();
            match name {
                "a.jsonl" => lines.join("\n") + "\n",
                _ => format!("[{}]", lines.join(",\n")),
            }
        };
        let (server, mut tab, mut file) = opened(name, list(1..500), Hooks::default());
        for (from, to) in [(1_000, 1_600), (2_000, 2_500)] {
            let old = tab.filter(&file, "n > 3");
            let before = tab.counted(&old)["matched"].take();
            tab.window(&old, start(), 1, 10);
            let new = server.write("new", list(from..to));
            std::fs::rename(new, server.path(name)).expect("it is replaced");
            assert_eq!(tab.event("file.changed")["what"], "changed");
            // The view of before gives no more. Applied again, the filter is counted again: over
            // the old file, which can still be read.
            let id = tab.send("view.window", window(&old, start(), 1, 10));
            assert_eq!(tab.answer(id)["code"], "changed", "{name}");
            let again = tab.filter(&file, "n > 3");
            assert_eq!(tab.counted(&again)["matched"], before, "{name}");
            file = tab.ask("file.reload", json!({ "file": file["id"] }))["file"].take();
            let new = tab.filter(&file, "n > 3");
            let id = tab.send("view.window", window(&new, start(), 1, 200));
            let first: Vec<u64> = (from..from + 200).collect();
            assert_eq!(numbers(&tab.whole_window(id).0), first, "{name}");
            let id = tab.send(
                "view.window",
                window(&new, json!({ "fraction": 1 }), -1, 100),
            );
            let last: Vec<u64> = (to - 100..to).collect();
            assert_eq!(numbers(&tab.whole_window(id).0), last, "{name}");
            assert_eq!(tab.counted(&new)["matched"], to - from, "{name}");
        }
    }
}

#[test]
fn an_empty_filter_is_none() {
    let (_server, mut tab, file) = opened("a.jsonl", numbered_lines(30), Hooks::default());
    for text in ["", "  ", "\t\n\u{a0}"] {
        let view = tab.filter(&file, text);
        let answer = tab.window(&view, start(), 1, 200);
        assert_eq!(
            (each(&answer, "id").len(), &answer["checked"]),
            (30, &json!(0))
        );
        tab.settle();
        assert!(!has_message(&tab, "view.count"), "{:?}", tab.names());
    }
}

#[test]
fn a_schema_view_is_refused() {
    let (_server, mut tab, file) = opened("a.jsonl", numbered_lines(3), Hooks::default());
    let spec = json!({ "mode": "schema", "schema": "{}", "show": "violations" });
    let id = tab.send(
        "view.open",
        json!({ "file": file["id"], "container": [], "spec": spec }),
    );
    let error = tab.answer(id);
    assert_eq!(
        (&error["code"], &error["message"]),
        (&json!("internal"), &json!(terminal::NOT_YET.as_str()))
    );
}

#[test]
fn a_view_that_is_stopped_while_it_opens_is_not_there() {
    let gate = Gate::new();
    let held = gate.clone();
    let hooks = Hooks {
        before_request: Some(Arc::new(move |op| {
            if op == "view.open" {
                held.wait(&bigjson_core::cancel::Cancel::new());
            }
        })),
        ..Hooks::default()
    };
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(3), hooks);
    let _opened = OpenAtEnd(gate.clone());
    let id = tab.send("view.open", with_filter(&file, json!([]), "n > 1"));
    tab.ask("cancel", json!({ "target": id }));
    assert_eq!(tab.answer(id)["code"], "cancelled");
    gate.open();
    // The next one has the id that the stopped one would have had, or the one
    // after it. Nothing else was said.
    let view = tab.filter(&file, "n > 2");
    tab.counted(&view);
    assert!(!tab.waiting.iter().any(|message| message["re"] == id));
    assert_eq!(load(server.running()).passes, 1);
}

#[test]
fn a_failed_index_ends_the_passes() {
    let hooks = Hooks {
        index_failure: Some(std::io::ErrorKind::TimedOut),
        ..Hooks::default()
    };
    // Without its index a document has no chunks at all.
    let (_server, mut tab, file) = opened("a.json", "[1,2,3]", hooks);
    let view = tab.filter(&file, ". > 1");
    let error = tab.next_that("a fault of the view", |message| {
        message["ev"] == "error" && message["view"] == view["id"]
    });
    assert_eq!(error["code"], "read_failed");
    assert_stopped_once(&mut tab, &view);
    let id = tab.send("view.window", window(&view, start(), 1, 1));
    let mut answer = tab.answer(id);
    if answer["end"] == "pending" {
        answer = tab.late(id);
    }
    assert_eq!(answer["code"], "read_failed");
}

/// The last count says that it has ended early, and nothing follows it. It comes
/// before the reason, so it is in line when that is.
fn assert_stopped_once(tab: &mut Tab, view: &Value) {
    let last = tab.count_that(view, "the last count", |count| count["cancelled"] == true);
    assert_eq!(last["done"], false);
    tab.settle();
    let id = &view["id"];
    let more = tab.waiting.iter();
    let more = more.filter(|message| message["ev"] == "view.count" && message["view"] == *id);
    assert_eq!(more.count(), 0, "{:?}", tab.names());
}

/// A window that already looks for matches learns the reason, too.
#[test]
fn a_search_learns_why_the_index_has_failed() {
    let (index_gate, gate) = (Gate::new(), PassGate::new());
    let hooks = Hooks {
        index_gate: Some(index_gate.clone()),
        index_failure: Some(std::io::ErrorKind::TimedOut),
        pass_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let (_server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks);
    let _opened = (OpenAtEnd(index_gate.clone()), OpenPassesAtEnd(gate));
    let view = tab.filter(&file, "n > 1");
    let id = tab.send("view.window", window(&view, start(), 1, 1));
    assert_eq!(tab.answer(id)["end"], "pending");
    index_gate.open();
    assert_eq!(tab.late(id)["code"], "read_failed");
    assert_stopped_once(&mut tab, &view);
}

/// The file is shorter than it was, so no pass gets to its end.
#[test]
fn a_filter_on_a_file_that_was_cut_off_has_a_last_count() {
    let (gate, server, mut tab, file, _opened) = held(3);
    let (request, view) = open_view(&mut tab, &file, "n > 0");
    let short = OpenOptions::new().write(true).open(server.path("a.jsonl"));
    let short = short.expect("the file is there");
    short.set_len(CHUNK_BYTES / 2).expect("it is cut off");
    drop(short);
    assert_eq!(tab.event("file.changed")["what"], "changed");
    assert_stopped_once(&mut tab, &view);
    tab.ask("cancel", json!({ "target": request }));

    gate.open();
    let (request, view) = open_view(&mut tab, &file, "n == 5");
    assert_stopped_once(&mut tab, &view);
    tab.ask("cancel", json!({ "target": request }));
    tab.settle();
    assert!(!has_message(&tab, "view.count"), "{:?}", tab.names());
    assert!(!has_message(&tab, "error"), "{:?}", tab.names());
}

/// What a view gives back is given back when it is said to be closed.
#[test]
fn a_view_is_closed_before_the_answer() {
    let gate = Gate::new();
    let hooks = Hooks {
        end_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(9), hooks);
    let _opened = OpenAtEnd(gate.clone());
    let view = tab.filter(&file, "n > 1");
    let id = tab.send("view.close", json!({ "view": view["id"] }));
    wait_until("the end of the view", || gate.waiting() == 1);
    // An answer that was given already would come before this one.
    tab.settle();
    assert!(!tab.waiting.iter().any(|message| message["re"] == id));
    gate.open();
    tab.answer(id);
    assert_eq!(load(server.running()).passes, 0);
}

// ------------------------------------------------------------------- windows

/// Lets the chunks through that the threads have already taken, and the next one of
/// each. The chunk that is wanted most is among those, but the thread that has it
/// is not always the first one at the gate.
fn let_two_each_through(gate: &PassGate) {
    for read in [0, pass_threads()] {
        wait_until("all threads", || {
            gate.read() == read && gate.waiting() == pass_threads()
        });
        gate.let_through(pass_threads());
    }
}

/// The chunks near the place on screen go first.
#[test]
fn a_hint_moves_the_pass() {
    let chunks = 2 * pass_threads() + 6;
    let (gate, _server, mut tab, file, _opened) = held(chunks);
    let view = tab.filter(&file, "n > 0");
    wait_until("all threads", || gate.waiting() == pass_threads());
    let last = (chunks as u64 - 1) * CHUNK_BYTES;
    let hint = json!({ "view": view["id"], "anchor": last.to_string() });
    tab.ask("view.hint", hint);
    let_two_each_through(&gate);
    let read = 2 * pass_threads() as u64 * LINES;
    let count = tab.count_that(&view, "the chunks", |count| count["checked"] == read);
    let ticks = count["ticks"].as_array().expect("a list");
    let in_the_last = ticks[DENSITY_PARTS - DENSITY_PARTS / chunks..].iter();
    let in_the_last: u64 = in_the_last
        .map(|tick| tick.as_u64().expect("a number"))
        .sum();
    assert!(in_the_last > 0, "the last chunk was not read");
}

#[test]
fn a_filter_shows_only_matches() {
    let (_server, mut tab, file) = opened("a.jsonl", numbered_lines(1_000), Hooks::default());
    let view = tab.filter(&file, "n % 10 == 0");
    let all: Vec<u64> = (1..=100).map(|n| 10 * n).collect();
    for (from, dir) in [
        (json!({ "fraction": 0 }), 1),
        (json!({ "fraction": 1 }), -1),
    ] {
        let id = tab.send("view.window", window(&view, from.clone(), dir, 200));
        let (records, last) = tab.whole_window(id);
        assert_eq!(numbers(&records), all, "{from}");
        assert_eq!(last["end"], "end");
        // Its last records may be all that was missing: then more could follow.
        let id = tab.send("view.window", window(&view, from, dir, 60));
        let (records, last) = tab.whole_window(id);
        let nearest = if dir == 1 { &all[..60] } else { &all[40..] };
        assert_eq!(
            (&numbers(&records)[..], &last["end"]),
            (nearest, &Value::Null)
        );
        // The rest, from the record at the far end on.
        let far = if dir == 1 { &records[59] } else { &records[0] };
        let mut rest = window(&view, json!({ "id": far["id"] }), dir, 200);
        rest["inclusive"] = false.into();
        let id = tab.send("view.window", rest);
        let (records, last) = tab.whole_window(id);
        let others = if dir == 1 { &all[60..] } else { &all[..40] };
        assert_eq!(
            (&numbers(&records)[..], &last["end"]),
            (others, &json!("end"))
        );
    }
}

#[test]
fn the_place_of_a_search() {
    // Lines of eight bytes. The fifth starts at 32 of 72.
    let (_server, mut tab, file) = opened("a.jsonl", numbered_lines(9), Hooks::default());
    let view = tab.filter(&file, "n in [2, 5, 8]");
    let mut ask = |from: Value, dir: i32, inclusive: bool| {
        let mut fields = window(&view, from, dir, 1_000);
        fields["inclusive"] = inclusive.into();
        let id = tab.send("view.window", fields);
        let (records, last) = tab.whole_window(id);
        assert_eq!(last["end"], "end");
        numbers(&records)
    };
    for from in [json!({ "id": "32" }), json!({ "fraction": 0.4 })] {
        assert_eq!(ask(from.clone(), 1, true), [5, 8], "{from}");
        assert_eq!(ask(from.clone(), 1, false), [8], "{from}");
        assert_eq!(ask(from.clone(), -1, true), [2, 5], "{from}");
        assert_eq!(ask(from.clone(), -1, false), [2], "{from}");
    }
    // The sixth line does not match.
    assert_eq!(ask(json!({ "id": "40" }), 1, true), [8]);
    assert_eq!(ask(json!({ "id": "40" }), -1, true), [2, 5]);
    assert_eq!(ask(json!({ "fraction": 1 }), 1, true), Vec::<u64>::new());
    for id in ["33", "72", "x"] {
        let fields = window(&view, json!({ "id": id }), 1, 1);
        assert_eq!(tab.refused("view.window", fields), "bad_id", "{id}");
    }
    let none = tab.window(&view, start(), 1, 0);
    assert_eq!((&none["records"], &none["end"]), (&json!([]), &Value::Null));
    // An empty file has no record to start from.
    let path = _server.write("empty.jsonl", "");
    let file = tab.open(&path);
    let view = tab.filter(&file, "n == 1");
    let none = tab.window(&view, start(), 1, 9);
    assert_eq!(
        (&none["records"], &none["end"]),
        (&json!([]), &json!("end"))
    );
    assert_eq!(tab.counted(&view)["total"], 0);
}

#[test]
fn a_window_of_matches_has_four_mib_at_most() {
    let line = |n: u8| format!("\"{n}{}\"\n", "x".repeat(MIB as usize - 3));
    let lines: String = (0..9).map(line).collect();
    let (_server, mut tab, file) = opened("a.jsonl", lines, Hooks::default());
    let view = tab.filter(&file, "$bytes > 9");
    // Then all of them are found at once.
    tab.counted(&view);
    let mut fields = window(&view, start(), 1, 9);
    fields["whole"] = true.into();
    let answer = tab.ask("view.window", fields.clone());
    assert_eq!(
        (each(&answer, "at").len(), &answer["end"]),
        (4, &Value::Null)
    );
    fields["from"] = json!({ "id": answer["records"][3]["id"] });
    fields["inclusive"] = false.into();
    let answer = tab.ask("view.window", fields);
    let first = answer["records"][0]["text"].as_str().expect("a text");
    assert!(first.starts_with("\"4"), "{}", &first[..9]);
}

#[test]
fn a_broken_document_ends_its_matches() {
    let (_server, mut tab, file) = opened("a.json", "[1,2,3,x", Hooks::default());
    let view = tab.filter(&file, ". > 1");
    let id = tab.send("view.window", window(&view, start(), 1, 9));
    let (records, last) = tab.whole_window(id);
    let texts: Vec<_> = records
        .iter()
        .map(|record| record["text"].as_str())
        .collect();
    assert_eq!(
        (texts, &last["end"]),
        (vec![Some("2"), Some("3")], &json!("end"))
    );
    assert_eq!(last["syntaxError"]["offset"], 7);
    let id = tab.send(
        "view.window",
        window(&view, json!({ "fraction": 1 }), -1, 9),
    );
    let (_, last) = tab.whole_window(id);
    assert_eq!(
        (&last["end"], last.get("syntaxError")),
        (&json!("end"), None)
    );
}

#[test]
fn a_window_far_away_is_answered_first() {
    let first = 2 * pass_threads();
    let chunks = 2 * first + 4;
    let (gate, _server, mut tab, file, _opened) = held(chunks);
    let view = tab.filter(&file, "n > 0");
    let last = chunks as u64 * LINES;
    let id = tab.send(
        "view.window",
        window(&view, json!({ "fraction": 1 }), -1, 5),
    );
    let answer = tab.answer(id);
    assert_eq!(
        (&answer["records"], &answer["end"]),
        (&json!([]), &json!("pending"))
    );
    // Those that the threads had already taken, and then the last one.
    let_two_each_through(&gate);
    // There can be news of what was checked before.
    let mut part = tab.late(id);
    while part["records"] == json!([]) {
        part = tab.late(id);
    }
    let records = part["records"].as_array().expect("a list");
    assert_eq!(numbers(records), (last - 4..=last).collect::<Vec<_>>());
    assert_eq!(part["end"], Value::Null);
    let count = tab.count_that(&view, "the count of the first chunks", |count| {
        count["checked"] == first as u64 * LINES
    });
    let share = count["share"].as_f64().expect("a share");
    assert!(share < 0.5 && count["done"] == false, "{share}");
    assert_eq!(gate.read(), first);
}

#[test]
fn a_search_says_how_far_it_is() {
    let chunks = 6;
    let (gate, _server, mut tab, file, _opened) = held(chunks);
    let last = chunks as u64 * LINES;
    let view = tab.filter(&file, &format!("n == {last}"));
    let id = tab.send("view.window", window(&view, start(), 1, 1));
    let answer = tab.answer(id);
    assert_eq!(
        (&answer["records"], &answer["end"], &answer["checked"]),
        (&json!([]), &json!("pending"), &json!(0))
    );
    let mut before = 0;
    for _ in 1..chunks {
        gate.let_through(1);
        let part = tab.late(id);
        assert_eq!(
            (&part["records"], &part["end"]),
            (&json!([]), &json!("pending"))
        );
        let checked = part["checked"].as_u64().expect("a number");
        assert_eq!(checked, before + LINES);
        before = checked;
    }
    gate.let_through(1);
    let part = tab.late(id);
    assert_eq!(numbers(part["records"].as_array().expect("a list")), [last]);
    assert_eq!(part["checked"], last);
}

#[test]
fn a_search_can_be_stopped() {
    let (gate, server, mut tab, file, _opened) = held(4);
    let view = tab.filter(&file, "n == 0");
    let before = load(server.running()).passes;
    let id = tab.send("view.window", window(&view, start(), 1, 1));
    assert_eq!(tab.answer(id)["end"], "pending");
    tab.ask("cancel", json!({ "target": id }));
    assert_eq!(tab.late(id)["code"], "cancelled");
    wait_until("the end of the search", || {
        load(server.running()).passes == before
    });
    gate.open();
    assert_eq!(tab.counted(&view)["checked"], 4 * LINES);
    tab.settle();
    assert!(!tab.waiting.iter().any(|message| message["re"] == id));
}

#[test]
fn go_to_a_number_under_a_filter() {
    let (_server, mut tab, file) = opened("a.jsonl", numbered_lines(1_000), Hooks::default());
    tab.indexed(&file);
    let view = tab.filter(&file, "n % 7 == 0");
    for (number, dir, found) in [
        (500, 1, 504),
        (504, 1, 504),
        (500, -1, 497),
        (9_999, -1, 994),
    ] {
        let from = json!({ "number": number });
        let id = tab.send("view.window", window(&view, from, dir, 1));
        let (records, _) = tab.whole_window(id);
        assert_eq!(numbers(&records), [found], "{number}, {dir}");
        assert_eq!(records[0]["number"], found);
    }
}

#[test]
fn numbers_are_exact_when_the_index_is_done() {
    let chunks = 2 * pass_threads() + 4;
    let (index_gate, gate) = (Gate::new(), PassGate::new());
    let hooks = Hooks {
        index_gate: Some(index_gate.clone()),
        pass_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    let (_server, mut tab, file) = opened("a.jsonl", chunks_of_lines(chunks), hooks);
    let _opened = (OpenAtEnd(index_gate.clone()), OpenPassesAtEnd(gate.clone()));
    let last = chunks as u64 * LINES;
    let view = tab.filter(&file, &format!("n == {last}"));
    let at_the_end = window(&view, json!({ "fraction": 1 }), -1, 1);
    // The pass knows the lines of the first chunks and of the last one, but not
    // how many lie between them.
    wait_until("all threads", || gate.waiting() == pass_threads());
    let id = tab.send("view.window", at_the_end.clone());
    // The search has asked for its chunk before it answers.
    assert_eq!(tab.answer(id)["end"], "pending");
    let_two_each_through(&gate);
    let last_part = tab.next_that("the last part", |message| {
        message["re"] == id && message["end"] != "pending"
    });
    let records = last_part["records"].as_array().expect("a list").clone();
    assert_eq!(numbers(&records), [last]);
    assert_eq!(records[0]["number"], Value::Null);
    assert!(records[0]["estimate"].is_u64(), "{}", records[0]);
    index_gate.open();
    tab.indexed(&file);
    let id = tab.send("view.window", at_the_end);
    let (records, _) = tab.whole_window(id);
    assert_eq!(
        (&records[0]["number"], records[0].get("estimate")),
        (&json!(last), None)
    );
}

#[test]
fn a_filter_on_members() {
    let text = r#"{"apple":1,"bee":2,"av\u006fcado":3}"#;
    let (_server, mut tab, file) = opened("a.json", text, Hooks::default());
    let view = tab.filter(&file, "$key startswith \"a\"");
    assert_eq!(view["kind"], "object");
    let id = tab.send("view.window", window(&view, start(), 1, 9));
    let (records, last) = tab.whole_window(id);
    let keys: Vec<_> = records
        .iter()
        .map(|record| record["key"].as_str())
        .collect();
    assert_eq!(
        (keys, &last["end"]),
        (vec![Some("apple"), Some("avocado")], &json!("end"))
    );
    let count = tab.counted(&view);
    assert_eq!((&count["matched"], &count["total"]), (&json!(2), &json!(3)));
}

#[test]
fn a_filter_in_a_zoomed_container() {
    let lines = "{\"items\":[5,1,7]}\n{\"items\":[9,8,7,6]}\n";
    let (_server, mut tab, file) = opened("a.jsonl", lines, Hooks::default());
    let second = lines.find('\n').expect("a line end") + 1;
    let container = json!([second.to_string(), "items"]);
    let view = tab.filter_in(&file, container, ". > 7");
    let count = tab.counted(&view);
    assert_eq!((&count["matched"], &count["total"]), (&json!(2), &json!(4)));
    let answer = tab.window(&view, start(), 1, 9);
    assert_eq!(each(&answer, "text"), ["9", "8"]);
    assert_eq!(each(&answer, "number"), [1, 2]);
}

// ----------------------------------------------------------------- the count

#[test]
fn the_count_ends_with_done() {
    let (_server, mut tab, file) = opened("a.jsonl", numbered_lines(1_000), Hooks::default());
    tab.indexed(&file);
    let id = tab.send("view.open", with_filter(&file, json!([]), "n > 250"));
    tab.answer(id);
    // What came before the answer.
    tab.waiting.clear();
    let first = tab.next_that("an event", |message| message.get("ev").is_some());
    assert_eq!(first["ev"], "view.count");
    assert_eq!(first.get("cancelled"), None);
    let last = if first["done"] == true {
        first
    } else {
        tab.count_that(&json!({ "id": first["view"] }), "the end", |count| {
            count["done"] == true
        })
    };
    assert_eq!(
        (&last["matched"], &last["checked"], &last["total"]),
        (&json!(750), &json!(1_000), &json!(1_000))
    );
    assert_eq!((&last["share"], &last["broken"]), (&json!(1.0), &json!(0)));
    assert_eq!(last["ticks"].as_array().map(Vec::len), Some(DENSITY_PARTS));
    assert_eq!(sum(&last["ticks"]), 750);
}

/// A file of so many chunks, each a line of zero bytes. It is made without
/// writing them.
fn sparse_chunks(path: &std::path::Path, chunks: u64) {
    let mut file = File::create(path).expect("a file");
    file.set_len(chunks * CHUNK_BYTES).expect("its size");
    // With zero bytes at its start it would be no text.
    file.write_all(b"    ").expect("the start");
    for chunk in 1..=chunks {
        let end = chunk * CHUNK_BYTES - 1;
        file.seek(SeekFrom::Start(end)).expect("a place");
        file.write_all(b"\n").expect("a line end");
    }
}

#[test]
fn counts_are_not_too_frequent() {
    const CHUNKS: u64 = 200;
    let gate = PassGate::new();
    let hooks = without_profile(Hooks {
        pass_gate: Some(gate.clone()),
        // The pass reads every line itself.
        index_gate: Some(Gate::new()),
        ..Hooks::default()
    });
    let server = Place::new().start_with(&["--no-cache"], hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    sparse_chunks(&server.path("a.jsonl"), CHUNKS);
    let mut tab = server.tab();
    let file = tab.open("a.jsonl");
    let begun = Instant::now();
    let view = tab.filter(&file, "$bytes == 1");
    // A search that finds nothing tells how far it is, just as often.
    let search = tab.send("view.window", window(&view, start(), 1, 1));
    assert_eq!(tab.answer(search)["end"], "pending");
    for chunk in 1..=CHUNKS {
        gate.let_through(1);
        wait_until("a chunk", || gate.read() as u64 == chunk);
    }
    let mut events = 0;
    loop {
        let count = tab.count_that(&view, "view.count", |_| true);
        events += 1;
        if count["done"] == true {
            assert_eq!(count["checked"], CHUNKS);
            break;
        }
    }
    // One for each part of a second that has begun, the first and the last one.
    let per_second = u128::from(PROGRESS_EVENTS_PER_SECOND);
    let mut late = 0;
    while tab.late(search)["end"] == "pending" {
        late += 1;
    }
    let most = begun.elapsed().as_millis() * per_second / 1_000 + 2;
    assert!(events <= most, "{events} events, and {most} are allowed");
    assert!(late <= most, "{late} of the search, and {most} are allowed");
    tab.settle();
    assert!(!has_message(&tab, "view.count"));
}

/// Opens a view and gives the id of the request, too.
fn open_view(tab: &mut Tab, file: &Value, text: &str) -> (u64, Value) {
    let id = tab.send("view.open", with_filter(file, json!([]), text));
    (id, tab.answer(id)["view"].take())
}

#[test]
fn a_count_can_be_stopped() {
    let chunks = 3 * pass_threads() + 6;
    let (gate, _server, mut tab, file, _opened) = held(chunks);
    let (id, view) = open_view(&mut tab, &file, "n > 0");
    gate.let_through(1);
    tab.count_that(&view, "the first chunk", |count| count["checked"] == LINES);
    tab.ask("cancel", json!({ "target": id }));
    let last = tab.count_that(&view, "the end", |count| count["cancelled"] == true);
    assert_eq!(
        (&last["done"], &last["checked"]),
        (&json!(false), &json!(LINES))
    );

    gate.open();
    let end = json!({ "fraction": 1 });
    let window = tab.send("view.window", window(&view, end, -1, 3));
    let (records, _) = tab.whole_window(window);
    let all = chunks as u64 * LINES;
    assert_eq!(numbers(&records), (all - 2..=all).collect::<Vec<_>>());
    tab.settle();
    assert!(!has_message(&tab, "view.count"), "{:?}", tab.names());
    // The first one, those that threads had taken, and one of each for the
    // window: they do not know yet that the last chunk is enough.
    assert!(gate.read() <= 2 * pass_threads() + 1, "{}", gate.read());
}

#[test]
fn a_count_that_is_done_cannot_be_stopped() {
    let (gate, _server, mut tab, file, _opened) = held(2);
    let (stopped, view) = open_view(&mut tab, &file, "n > 0");
    for _ in 0..2 {
        tab.ask("cancel", json!({ "target": stopped }));
    }
    tab.count_that(&view, "the end", |count| count["cancelled"] == true);
    gate.open();
    let (done, view) = open_view(&mut tab, &file, "n > 1");
    tab.counted(&view);
    let (plain, _) = {
        let fields = json!({ "file": file["id"], "container": [], "spec": null });
        let id = tab.send("view.open", fields);
        (id, tab.answer(id))
    };
    for target in [stopped, done, done, plain] {
        tab.ask("cancel", json!({ "target": target }));
    }
    tab.settle();
    assert!(!has_message(&tab, "view.count"), "{:?}", tab.names());
    assert!(!has_message(&tab, "error"), "{:?}", tab.names());
}

#[test]
fn a_stopped_count_starts_again_with_a_new_view() {
    let chunks = 2 * pass_threads() + 6;
    let (gate, _server, mut tab, file, _opened) = held(chunks);
    let (id, view) = open_view(&mut tab, &file, "n > 0");
    gate.let_through(2);
    tab.count_that(&view, "two chunks", |count| count["checked"] == 2 * LINES);
    tab.ask("cancel", json!({ "target": id }));
    tab.count_that(&view, "the end", |count| count["cancelled"] == true);

    let again = tab.filter(&file, " n > 0 ");
    tab.ask("view.close", json!({ "view": view["id"] }));
    let first = tab.count_that(&again, "view.count", |_| true);
    assert_eq!(first["checked"], 2 * LINES);
    gate.open();
    let last = tab.counted(&again);
    assert_eq!(last["matched"], chunks as u64 * LINES);
    assert_eq!(gate.read(), chunks);
}

#[test]
fn a_new_filter_stops_the_old_pass() {
    let chunks = pass_threads() + 4;
    let (gate, _server, mut tab, file, _opened) = held(chunks);
    let old = tab.filter(&file, "n > 0");
    wait_until("threads at the old filter", || {
        gate.waiting() == pass_threads()
    });
    let new = tab.filter(&file, "n > 1");
    tab.ask("view.close", json!({ "view": old["id"] }));
    gate.open();
    assert_eq!(tab.counted(&new)["matched"], chunks as u64 * LINES - 1);
    // Each chunk once, and for the new filter only.
    assert_eq!(gate.read(), chunks);
    assert!(
        !tab.waiting
            .iter()
            .any(|event| event["view"] == old["id"] && event["done"] == true)
    );
}

#[test]
fn two_tabs_with_the_same_filter_share_the_work() {
    let chunks = 5;
    let (gate, server, mut tab, file, _opened) = held(chunks);
    let mut other = server.tab();
    let views = [tab.filter(&file, "n > 3"), other.filter(&file, "n > 3")];
    gate.open();
    for (tab, view) in [&mut tab, &mut other].into_iter().zip(&views) {
        assert_eq!(tab.counted(view)["matched"], chunks as u64 * LINES - 3);
    }
    assert_eq!(gate.read(), chunks);
}

#[test]
fn closing_a_tab_ends_its_passes() {
    let (gate, server, mut tab, file, _opened) = held(pass_threads() + 4);
    tab.indexed(&file);
    let before = Load::default();
    wait_until("nothing at work", || load(server.running()) == before);
    let mut other = server.tab();
    let view = other.filter(&file, "n > 0");
    let id = other.send("view.window", window(&view, start(), 1, 1));
    assert_eq!(other.answer(id)["end"], "pending");
    // The view and its window.
    assert_eq!(load(server.running()).passes, 2);
    wait_until("threads at the filter", || gate.waiting() == pass_threads());
    drop(other);
    wait_until("the end of the passes", || load(server.running()) == before);
    wait_until("the end of the work", || gate.waiting() == 0);
    assert_eq!(gate.read(), 0);
}

#[test]
fn a_fault_is_told_and_the_server_goes_on() {
    let message = files::FAULT.as_str();
    let hooks = Hooks {
        pass_fault: true,
        ..Hooks::default()
    };
    let (_server, mut tab, file) = opened("a.jsonl", numbered_lines(30), hooks);
    let all = tab.view(&file);
    let view = tab.filter(&file, "n > 10");
    let error = tab.event("error");
    assert_eq!(
        error,
        json!({ "ev": "error", "code": "internal", "message": message, "view": view["id"] })
    );
    assert_stopped_once(&mut tab, &view);
    let id = tab.send("view.window", window(&view, start(), 1, 1));
    let error = tab.answer(id);
    assert_eq!(
        (&error["code"], &error["message"]),
        (&json!("internal"), &json!(message))
    );
    let answer = tab.window(&all, start(), 1, 200);
    assert_eq!(each(&answer, "at").len(), 30);
    let again = tab.filter(&file, "n > 10");
    assert_eq!(tab.counted(&again)["matched"], 20);
    tab.settle();
    assert!(!has_message(&tab, "error"), "{:?}", tab.names());
}

#[test]
fn a_filter_on_a_growing_file() {
    let (server, mut tab, file) = opened("a.jsonl", numbered_lines(10), Hooks::default());
    let view = tab.filter(&file, "n > 3");
    assert_eq!(tab.counted(&view)["matched"], 7);
    let last = tab.send("view.window", window(&view, json!({ "fraction": 1 }), 1, 9));
    assert_eq!(numbers(&tab.whole_window(last).0), [10]);
    let mut lines = OpenOptions::new()
        .append(true)
        .open(server.path("a.jsonl"))
        .expect("the file is there");
    lines
        .write_all(numbered_lines(5).as_bytes())
        .expect("it is written");
    // macOS tells of it only then.
    drop(lines);
    // One in between is not done, or has the new total already.
    let done = tab.count_that(&view, "the new count", |count| {
        assert!(count["done"] == false || count["total"] == 15, "{count}");
        count["done"] == true
    });
    assert_eq!((&done["matched"], &done["total"]), (&json!(9), &json!(15)));
    let grown = tab.event("file.changed");
    assert_eq!(
        (&grown["what"], &grown["added"]),
        (&json!("grown"), &json!(5))
    );
    let id = tab.send("view.window", window(&view, json!({ "number": 10 }), 1, 9));
    assert_eq!(numbers(&tab.whole_window(id).0), [10, 4, 5]);
}

#[test]
fn a_file_that_changed_in_place_ends_its_pass() {
    let (gate, server, mut tab, file, _opened) = held(pass_threads() + 4);
    let view = tab.filter(&file, "n > 0");
    let waiting = tab.send("view.window", window(&view, start(), 1, 1));
    assert_eq!(tab.answer(waiting)["end"], "pending");
    let mut lines = OpenOptions::new()
        .write(true)
        .open(server.path("a.jsonl"))
        .expect("the file is there");
    lines.write_all(b"[\"x\"]").expect("it is written");
    drop(lines);
    assert_eq!(tab.event("file.changed")["what"], "changed");
    assert_eq!(tab.late(waiting)["code"], "changed");
    let fields = window(&view, start(), 1, 1);
    assert_eq!(tab.refused("view.window", fields), "changed");
    wait_until("the end of the work", || gate.waiting() == 0);
    assert_eq!(gate.read(), 0);
    assert_stopped_once(&mut tab, &view);
    assert!(!has_message(&tab, "error"), "{:?}", tab.names());
    // It is told once, and a filter that is opened now works all the same.
    gate.open();
    let view = tab.filter(&file, "n > 0");
    assert_eq!(tab.counted(&view)["done"], true);
    let hint = json!({ "view": view["id"], "anchor": null, "focus": true });
    tab.ask("view.hint", hint);
    let id = tab.send("view.window", window(&view, start(), 1, 1));
    assert_eq!(tab.whole_window(id).0.len(), 1);
}

#[test]
fn too_large_records_are_told() {
    let size = usize::try_from(TESTED_RECORD_MAX_BYTES + MIB).expect("it fits");
    let large = format!("{{\"n\":1{}}}\n", " ".repeat(size));
    let text = [&large, "{\"n\":1}\n{\"n\":2}\n"].concat();
    let (_server, mut tab, file) = opened("a.jsonl", text, Hooks::default());
    let view = tab.filter(&file, "n == 1");
    let count = tab.counted(&view);
    assert_eq!(
        (&count["skipped"], &count["matched"], &count["checked"]),
        (&json!(1), &json!(1), &json!(3))
    );
    let view = tab.filter(&file, "$line == 1");
    let count = tab.counted(&view);
    assert_eq!(
        (&count["skipped"], &count["matched"]),
        (&json!(0), &json!(1))
    );
}

#[test]
fn a_line_condition_goes_on_when_a_saved_index_is_thrown_away() {
    let hooks = || {
        without_profile(Hooks {
            no_watcher: true,
            ..Hooks::default()
        })
    };
    let lines_of = |content: &[u8]| content.iter().filter(|&&byte| byte == b'\n').count();
    let (old, new) = (saved_file(100_000), saved_file(90_000));
    let place = Place::new();
    place.write("a.jsonl", &old);
    let server = place.start_with(&[], hooks());
    let mut tab = server.tab();
    let file = tab.open("a.jsonl");
    assert_eq!(tab.indexed(&file)["records"], lines_of(&old));

    let place = server.stop();
    replace_unnoticed(&place, &new);
    let server = place.start_with(&[], hooks());
    let mut tab = server.tab();
    let file = tab.open("a.jsonl");
    assert_eq!(file["records"], lines_of(&old), "the saved index is used");
    let view = tab.filter(&file, "$line > 1");
    let count = tab.count_that(&view, "the right count", |count| {
        count["done"] == true && count["total"] == lines_of(&new)
    });
    assert_eq!(count["matched"], lines_of(&new) - 1);
}

// ------------------------------------------------------------- indexes on fields

/// Lines of every kind: other types, doubled names, broken lines, values that are too long
/// to keep, and fields that are missing. Each has 8 KiB, so a chunk has few of them.
fn all_kinds(chunks: u64) -> String {
    let count = chunks * LOGS_PER_CHUNK;
    let line = |n: u64| {
        let record = match n % 23 {
            1 => format!("{{\"n\":{n},\"level\":null}}"),
            2 => format!("{{\"n\":\"{n}\",\"level\":7}}"),
            3 => format!("{{\"level\":\"error\",\"n\":{n},\"level\":\"info\"}}"),
            4 => format!("{{\"n\":{n},\"level\":\"err"),
            5 => format!("{{\"n\":{n}.0,\"level\":[\"error\"]}}"),
            6 => format!("{{\"n\":{n},\"level\":{{\"name\":\"error\"}}}}"),
            7 => format!("{{\"n\":{n},\"level\":\"error{}\"}}", "x".repeat(2_000)),
            8 => format!("[{n}]"),
            9 => format!("{{\"n\":123456789012345678901234567{n},\"level\":\"\\u0065rror\"}}"),
            10 => format!("{{\"n\":{n},\"level\":\"Error\",\"ts\":\"2026-12-15\"}}"),
            11 => String::new(),
            _ => log(n) + "}",
        };
        let blanks = " ".repeat(8 * 1024 - 1 - record.len());
        format!("{record}{blanks}\n")
    };
    (1..=count).map(line).collect()
}

const CONDITIONS: [&str; 32] = [
    "level == \"error\"",
    "level != \"info\"",
    "level in [\"warn\", \"error\"]",
    "level = null",
    "level = 7",
    "missing(level)",
    "exists(level)",
    "level is string",
    "level startswith \"err\"",
    "level icontains \"ERR\"",
    "level matches /^e.*r$/",
    "level.name == \"error\"",
    "not (level == \"error\")",
    "level == \"error\" and n > 1000",
    "level == \"error\" or n > 1000",
    "level == \"error\" and user.id == \"u3\"",
    "level == \"error\" or user.id == \"u3\"",
    "user.id == \"u14\"",
    "n > 300",
    "n >= 100 and n < 200",
    "n == 123456789012345678901234567009",
    "n + 1 == 8",
    "n % 100 == 0",
    "ts >= 2026-12-15T00:10 and ts < 2026-12-15T00:20",
    "ts < 2026-12-16",
    "any(items, price == 9)",
    "len(items) == 2",
    "$line < 700 and level == \"warn\"",
    "$bytes < 40 or level == \"error\"",
    "$valid == false",
    "\"error\"",
    "level == \"error\" and \"u21\"",
];

/// Everything that a page can learn of a filter.
fn answers(tab: &mut Tab, file: &Value, text: &str) -> Value {
    let view = tab.filter(file, text);
    let mut count = tab.counted(&view);
    let ends = [
        (json!({ "fraction": 0 }), 1),
        (json!({ "fraction": 1 }), -1),
    ];
    let windows = ends.map(|(from, dir)| {
        let id = tab.send("view.window", window(&view, from, dir, 20));
        tab.whole_window(id).0
    });
    let to = json!({
        "view": view["id"], "format": "jsonl", "path": "out.jsonl", "overwrite": true,
    });
    let export = tab.ask("export", to);
    tab.ask("view.close", json!({ "view": view["id"] }));
    let told = count.as_object_mut().expect("an object");
    for changing in ["view", "elapsed", "fromIndex"] {
        told.remove(changing);
    }
    json!({ "count": count, "windows": windows, "exported": export["records"] })
}

#[test]
fn an_index_changes_no_answer() {
    const CHUNKS: u64 = 3;
    const FIELDS: [&str; 5] = ["level", "n", "ts", "user.id", "items"];
    let (hooks, gate) = gated();
    let (server, mut tab, file) = with_logs(&all_kinds(CHUNKS), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    let id = file["id"].as_u64().expect("a number");
    let ask = |tab: &mut Tab| -> Vec<(Value, Vec<u8>)> {
        let texts = CONDITIONS.iter();
        let all = texts.map(|text| {
            let answers = answers(tab, &file, text);
            let exported = std::fs::read(server.path("out.jsonl")).expect("the export");
            (answers, exported)
        });
        all.collect()
    };
    gate.open();
    let without = ask(&mut tab);
    gate.close();
    tab.ask("index.create", fields(&file, &json!([]), &FIELDS));
    gate.let_through(1);
    wait_until("half of the index", || {
        FIELDS
            .iter()
            .all(|field| indexed_chunks(server.running(), id, field) == Some(1))
    });
    tab.ask("index.stop", of(&file, &json!([])));
    gate.open();
    let half = ask(&mut tab);
    index(&mut tab, &file, &FIELDS);
    let with = ask(&mut tab);
    for ((text, without), (half, with)) in
        CONDITIONS.iter().zip(&without).zip(half.iter().zip(&with))
    {
        assert_eq!(half.0, without.0, "half an index: {text}");
        assert_eq!(with.0, without.0, "a whole one: {text}");
        assert!(half.1 == without.1 && with.1 == without.1, "{text}");
    }
    // The conditions are of some use here.
    let matched = |(answers, _): &(Value, Vec<u8>)| answers["count"]["matched"].as_u64();
    let count = CHUNKS * LOGS_PER_CHUNK;
    let is_hard = |matched: &Option<u64>| (Some(1)..Some(count)).contains(matched);
    let hard = without.iter().map(matched).filter(is_hard).count();
    assert!(hard > 25, "{hard}");
}

#[test]
fn an_index_reads_nothing() {
    let (hooks, gate) = gated();
    let (_server, mut tab, file) = with_logs(&logs(5), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    gate.open();
    index(&mut tab, &file, &["level"]);
    let read = gate.read();
    let view = tab.filter(&file, "level == \"error\"");
    let count = tab.counted(&view);
    assert_eq!(count["matched"], errors_in(5 * LOGS_PER_CHUNK));
    assert_eq!(count["fromIndex"], 0.8);
    assert_eq!(gate.read() - read, 1);
    assert_eq!(count["checked"], 5 * LOGS_PER_CHUNK);
}

#[test]
fn one_index_serves_while_another_is_built() {
    const CHUNKS: usize = 40;
    let (hooks, gate) = gated();
    let (_server, mut tab, file) = with_logs(&logs(CHUNKS as u64), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    gate.open();
    index(&mut tab, &file, &["n"]);
    gate.close();
    let read = gate.read();
    tab.ask("index.create", fields(&file, &json!([]), &["ts"]));
    wait_until("the build", || gate.waiting() == pass_threads());
    let is_ts = "ts >= 2026-12-15 and ts < 2026-12-16";
    let view = tab.filter(&file, &format!("n % 1000 == 0 and {is_ts}"));
    let list = listed(&mut tab, &file, &json!([]));
    let states = [("n", "ready"), ("ts", "building")];
    let states = states.map(|(field, state)| (field.to_owned(), state.to_owned()));
    assert_eq!(support::indexes::states(&list), states);
    gate.open();
    let count = tab.counted(&view);
    assert_eq!(count["matched"], CHUNKS as u64 * LOGS_PER_CHUNK / 1_000);
    assert!(count["fromIndex"].as_f64() > Some(0.9), "{count}");
    ready(&mut tab, &file, &json!([]));
    // The build reads all but the last chunk, and the filter that one alone.
    assert_eq!(gate.read() - read, CHUNKS);
}

#[test]
fn what_could_be_indexed() {
    let texts = [
        ("level == \"error\"", json!(["level"])),
        (
            "user.id == \"a\" and any(items, price > 1) and items[0].price == 2",
            json!(["user.id", "items"]),
        ),
        ("$line > 3 and $bytes > 1 and \"text\"", json!(null)),
        (". is object or $line > 1", json!(null)),
        (
            "a == 1 or b == 2 or c == 3 or d == 4 or e == 5 or f == 6",
            json!(["a", "b", "c", "d"]),
        ),
    ];
    let place = Place::new();
    place.write("a.jsonl", logs(2));
    place.write("b.json", "{\"few\":[{\"a\":1}]}");
    let server = place.start_with(&["a.jsonl", "b.json"], any_size(Hooks::default()));
    let mut tab = server.tab();
    let hello = tab.ask("hello", json!({}));
    let file = hello["files"][0].clone();
    // Also without a session: the page offers to make one.
    for _ in 0..2 {
        for (text, unindexed) in &texts {
            let view = tab.filter(&file, text);
            assert_eq!(view["unindexed"], *unindexed, "{text}");
        }
        let hello = tab.ask("hello", json!({}));
        if hello.get("session").is_none() {
            tab.ask("session.create", json!({ "name": "a", "files": "current" }));
        }
    }
    // A list in a line can have none.
    let view = tab.filter_in(&file, json!(["0", "items"]), "price > 1");
    assert_eq!(view.get("unindexed"), None);

    index(&mut tab, &file, &["level", "user"]);
    for (text, unindexed) in [
        ("level == \"error\"", json!(null)),
        ("user.id == \"a\" and level.x == 2 and n > 1", json!(["n"])),
    ] {
        let view = tab.filter(&file, text);
        assert_eq!(view["unindexed"], unindexed, "{text}");
    }
    // A small file needs none.
    let server = Place::new().start(&[]);
    server.write("a.jsonl", numbered_lines(9));
    let mut tab = server.tab();
    let file = tab.open("a.jsonl");
    assert_eq!(tab.filter(&file, "n > 1").get("unindexed"), None);
}

/// Changes a byte in the middle of the values of the only indexed field.
fn damage(server: &Server, at: u64) {
    let files = field_files(&server.place.folders().sessions);
    let is_values = |(path, _): &&(std::path::PathBuf, u64)| {
        let name = path.file_name().expect("a name").to_string_lossy();
        name.ends_with(".data") && !name.starts_with("records")
    };
    let (path, _) = files.iter().find(is_values).expect("the values");
    let mut file = OpenOptions::new().read(true).write(true).open(path);
    let file = file.as_mut().expect("the file");
    let mut byte = [0];
    file.seek(SeekFrom::End(-(at.cast_signed())))
        .expect("a place");
    std::io::Read::read_exact(file, &mut byte).expect("a byte");
    file.seek(SeekFrom::End(-(at.cast_signed())))
        .expect("a place");
    file.write_all(&[!byte[0]]).expect("it is written");
}

#[test]
fn a_damaged_index_is_repaired() {
    let (hooks, gate) = gated();
    let (server, mut tab, file) = with_logs(&logs(6), hooks);
    let _opened = OpenPassesAtEnd(gate.clone());
    gate.open();
    index(&mut tab, &file, &["level"]);
    let id = file["id"].as_u64().expect("a number");
    let chunks = || indexed_chunks(server.running(), id, "level");
    assert_eq!(chunks(), Some(5));
    // The last byte of the last piece.
    damage(&server, 1);
    let mut read = gate.read();
    let errors = errors_in(6 * LOGS_PER_CHUNK);
    let view = tab.filter(&file, "level == \"error\"");
    let count = tab.counted(&view);
    assert_eq!(count["matched"], errors);
    assert!(count["fromIndex"].as_f64() < Some(0.7), "{count}");
    // The last chunk and the damaged one, and that once more for the index.
    wait_until("the repair", || chunks() == Some(5));
    ready(&mut tab, &file, &json!([]));
    assert_eq!(gate.read() - read, 3);

    damage(&server, 1);
    read = gate.read();
    // Each has a name of its own, so nothing is kept from the one before.
    for text in [
        "level == 'error'",
        "(level == \"error\")",
        "level = \"error\"",
    ] {
        let view = tab.filter(&file, text);
        assert_eq!(tab.counted(&view)["matched"], errors);
        assert_eq!(chunks(), Some(4), "it is built again and again");
    }
    let list = listed(&mut tab, &file, &json!([]));
    assert_eq!(list["fields"][0]["state"], "ready");
    assert_eq!(gate.read() - read, 6);
}
