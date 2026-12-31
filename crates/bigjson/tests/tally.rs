//! `tally.*`: the counts of many files, some at a time.

mod support;

use std::collections::{BTreeMap, HashMap};
use std::fs::OpenOptions;
use std::io::Write;
use std::time::{Duration, Instant};

use bigjson::server::testing::{Gate, Hooks, PassGate, guessed_filter_bytes, load};
use bigjson_core::limits::{GIB, TALLY_FILES_AT_ONCE, TALLY_FILES_MAX};
use bigjson_text::filters;
use serde_json::{Value, json};
use support::indexes::pass_threads;
use support::server::{
    LINES_PER_CHUNK, OpenAtEnd, OpenPassesAtEnd, Place, Server, chunks_of_lines, numbered_lines,
    wait_until,
};
use support::tab::{Tab, window, with_filter};

/// A tab with open files.
struct Page {
    server: Server,
    tab: Tab,
    files: Vec<Value>,
}

/// The events of a tally up to one with `done`.
struct Told {
    /// The last count of each file, by its id.
    counts: BTreeMap<u64, Value>,
    /// The files in the order in which they were done.
    ended: Vec<u64>,
    events: usize,
}

fn id(file: &Value) -> u64 {
    file["id"].as_u64().expect("a number")
}

/// The fields of a `tally.open`. A text that begins with `?` has a search in front of the
/// filter: `?word?level == 1`.
fn tally(files: &[Value], text: &str) -> Value {
    let files: Vec<Value> = files
        .iter()
        .map(|file| json!({ "file": file["id"] }))
        .collect();
    json!({ "files": files, "spec": spec(text) })
}

fn spec(text: &str) -> Value {
    let Some((search, text)) = text.strip_prefix('?').and_then(|text| text.split_once('?')) else {
        return json!({ "mode": "filter", "text": text });
    };
    let within = json!([{ "text": search, "search": true }]);
    json!({ "mode": "filter", "text": text, "within": within })
}

impl Page {
    fn new(contents: &[&[u8]]) -> Self {
        Self::with(contents, Hooks::default())
    }

    fn with(contents: &[&[u8]], hooks: Hooks) -> Self {
        let place = Place::new();
        let paths: Vec<String> = (0..)
            .zip(contents)
            .map(|(at, content)| place.write(&format!("{at:03}.jsonl"), content))
            .collect();
        let server = place.start_with(&[], hooks);
        let mut tab = server.tab();
        let files: Vec<Value> = paths.iter().map(|path| tab.open(path)).collect();
        for file in &files {
            tab.indexed(file);
        }
        Self { server, tab, files }
    }

    fn open(&mut self, text: &str) -> u64 {
        let answer = self.tab.ask("tally.open", tally(&self.files, text));
        answer["tally"].as_u64().expect("a number")
    }

    fn counts(&mut self, tally: u64) -> Value {
        self.tab.next_that("the counts of a tally", |message| {
            message["ev"] == "tally.counts" && message["tally"] == tally
        })
    }

    fn told(&mut self, tally: u64) -> Told {
        let mut told = Told {
            counts: BTreeMap::new(),
            ended: Vec::new(),
            events: 0,
        };
        loop {
            let event = self.counts(tally);
            told.events += 1;
            for count in event["counts"].as_array().expect("a list") {
                let file = count["file"].as_u64().expect("a number");
                if count["done"] == true {
                    told.ended.push(file);
                }
                told.counts.insert(file, count.clone());
            }
            if event["done"] == true {
                return told;
            }
        }
    }

    /// What one more round says: it is about this file alone.
    fn only(&mut self, tally: u64, file: usize) -> Value {
        let mut told = self.told(tally);
        let id = id(&self.files[file]);
        let count = told.counts.remove(&id).expect("the file is told");
        assert!(
            told.counts.is_empty(),
            "others were told: {:?}",
            told.counts
        );
        assert_eq!(told.ended, [id], "it is counted once");
        count
    }

    /// The first one of a file. A page changes only what it shows.
    fn change(&mut self, file: usize, text: &str) {
        let shown = self.files[file].clone();
        let view = self.tab.view(&shown);
        let change = json!({
            "kind": "set", "container": [], "id": "0", "path": [], "text": text,
        });
        let fields = json!({ "file": self.files[file]["id"], "change": change });
        self.tab.ask("change.add", fields);
        self.tab.ask("view.close", json!({ "view": view["id"] }));
    }

    fn of_file(&mut self, op: &str, file: usize) -> Value {
        let fields = json!({ "file": self.files[file]["id"] });
        self.tab.ask(op, fields)
    }

    /// Nothing of a tally is in line after a while in which the server has worked.
    fn hears_nothing(&mut self) {
        self.tab.listen(Duration::from_millis(400));
        let is_told = |message: &Value| message["ev"] == "tally.counts";
        assert!(
            !self.tab.waiting.iter().any(is_told),
            "{:?}",
            self.tab.names()
        );
    }

    fn passes(&self) -> usize {
        load(self.server.running()).passes
    }
}

fn gated() -> (Hooks, PassGate) {
    let gate = PassGate::new();
    let hooks = Hooks {
        pass_gate: Some(gate.clone()),
        ..Hooks::default()
    };
    (hooks, gate)
}

fn mixed(seed: u64, index: u64) -> u64 {
    let mixed = (seed ^ index).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    mixed ^ (mixed >> 29)
}

#[test]
fn a_tally_counts_like_views() {
    let contents: Vec<String> = (0..40)
        .map(|file| {
            let lines = mixed(7, file) % 60;
            let line = |line: u64| match mixed(file, line) % 6 {
                0 => format!("{{\"n\":{line},\"level\":\"error\"}}\n"),
                1 => format!("{{\"n\":{line},\"level\":\"info\",\"tags\":[1,\"é\"]}}\r\n"),
                2 => "broken {\n".to_owned(),
                3 => "\n".to_owned(),
                _ => format!("{{\"n\":{line}}}\n"),
            };
            (0..lines).map(line).collect()
        })
        .collect();
    let bytes: Vec<&[u8]> = contents.iter().map(String::as_bytes).collect();
    let mut page = Page::new(&bytes);
    let files = page.files.clone();
    for text in [
        "level == \"error\"",
        "n > 10 and missing(level)",
        "not $valid",
        "$line % 3 == 1",
        "\"é\"",
        "n >= 0 or not (n >= 0)",
        "?ERR?",
        "?é?n > 5",
        "?broken?not $valid",
    ] {
        // Everything stands in one chunk, so the bytes are the lines with their ends.
        let one = page.open(text);
        let told = page.told(one);
        assert_eq!(told.counts.len(), files.len());
        for (file, content) in files.iter().zip(&contents) {
            let fields = json!({ "file": file["id"], "container": [], "spec": spec(text) });
            let view = page.tab.ask("view.open", fields)["view"].take();
            let of_view = page.tab.counted(&view);
            let of_tally = &told.counts[&id(file)];
            assert_eq!(of_tally["matched"], of_view["matched"], "{text}");
            assert_eq!(of_tally["checked"], of_view["checked"], "{text}");
            assert_eq!(of_tally["rev"], 0);
            assert_eq!(of_tally.get("failed"), None);
            if ["level == \"error\"", "?ERR?"].contains(&text) {
                let is_match = |line: &&str| line.contains("error");
                let mut size: usize = content
                    .split_inclusive('\n')
                    .filter(is_match)
                    .map(str::len)
                    .sum();
                // The last record of a chunk ends with its text.
                size -= usize::from(content.lines().last().is_some_and(|last| is_match(&last)));
                assert_eq!(of_tally["bytes"], size);
            }
            page.tab.ask("view.close", json!({ "view": view["id"] }));
        }
    }
}

#[test]
fn the_files_come_in_their_order() {
    const FILES: usize = 20;
    let lines = numbered_lines(3);
    let (hooks, gate) = gated();
    let mut page = Page::with(&[lines.as_bytes(); FILES], hooks);
    let _open = OpenPassesAtEnd(gate.clone());
    // Not the order in which they were opened.
    page.files.reverse();
    let order: HashMap<u64, usize> = page.files.iter().map(id).zip(0..).collect();
    let one = page.open("n > 1");
    wait_until("the first files", || page.passes() == TALLY_FILES_AT_ONCE);
    let mut ended = 0;
    while ended < FILES {
        assert!(page.passes() <= TALLY_FILES_AT_ONCE);
        gate.let_through(1);
        let mut round = 0;
        while round == 0 {
            let event = page.counts(one);
            for count in event["counts"].as_array().expect("a list") {
                if count["done"] == true {
                    let place = order[&count["file"].as_u64().expect("a number")];
                    // Those that were before it are done, or were at work beside it.
                    assert!(place < ended + TALLY_FILES_AT_ONCE, "{place} after {ended}");
                    round += 1;
                }
            }
        }
        assert_eq!(round, 1, "one chunk is one file");
        ended += round;
    }
}

#[test]
fn many_small_files() {
    let lines = numbered_lines(5);
    let mut page = Page::new(&[lines.as_bytes(); TALLY_FILES_MAX]);
    // Before it is asked for: the first event can come before its answer was read.
    let begun = Instant::now();
    let one = page.open("n > 2");
    let told = page.told(one);
    let most = 1 + begun.elapsed().as_millis() / 100;
    assert!(told.events as u128 <= most, "{} in {most}", told.events);
    assert_eq!(told.counts.len(), TALLY_FILES_MAX);
    assert!(
        told.counts
            .values()
            .all(|count| { (&count["matched"], &count["checked"]) == (&json!(3), &json!(5)) })
    );
    // What is not held is inside the limit of the passes.
    assert_eq!(page.passes(), 0);
}

#[test]
fn a_new_tally_ends_the_old_one() {
    let lines = numbered_lines(3);
    let (hooks, gate) = gated();
    let mut page = Page::with(&[lines.as_bytes(); 20], hooks);
    let _open = OpenPassesAtEnd(gate.clone());
    let first = page.open("n > 1");
    wait_until("the first files", || page.passes() == TALLY_FILES_AT_ONCE);
    let all = std::mem::take(&mut page.files);
    page.files = all[..1].to_vec();
    let second = page.open("n > 2");
    assert_ne!(first, second);
    // What came before the answer.
    page.tab.waiting.clear();
    // None of the old ones is left when the answer comes.
    assert!(page.passes() <= 1, "{}", page.passes());
    gate.open();
    assert_eq!(page.told(second).counts.len(), 1);
    page.tab.settle();
    let is_old = |message: &Value| message["ev"] == "tally.counts";
    assert!(!page.tab.waiting.iter().any(is_old));

    page.files = all;
    // In the middle of its events, too.
    for round in 0..40 {
        let old = page.open(&format!("n > {round}"));
        if round % 2 == 0 {
            page.counts(old);
        }
        let new = page.open("n == 1");
        page.tab.waiting.clear();
        loop {
            let event = page.tab.event("tally.counts");
            assert_eq!(event["tally"], new);
            if event["done"] == true {
                break;
            }
        }
        page.tab.settle();
        assert!(page.tab.waiting.iter().all(|event| event["tally"] != old));
    }

    // One that is closed says nothing more, and an old number closes nothing.
    gate.close();
    let last = page.open("n > 0");
    page.tab.ask("tally.close", json!({ "tally": second }));
    wait_until("the files", || page.passes() == TALLY_FILES_AT_ONCE);
    page.tab.ask("tally.close", json!({ "tally": last }));
    page.tab.waiting.clear();
    assert_eq!(page.passes(), 0);
    gate.open();
    page.hears_nothing();
}

#[test]
fn a_tally_follows_its_files() {
    let lines = numbered_lines(3);
    let mut page = Page::new(&[lines.as_bytes(); 3]);
    let one = page.open("n > 1");
    let told = page.told(one);
    assert!(told.counts.values().all(|count| count["matched"] == 2));
    assert!(told.counts.values().all(|count| count["bytes"] == 15));

    page.change(1, "{\"n\":9}");
    let count = page.only(one, 1);
    assert_eq!((&count["matched"], &count["rev"]), (&json!(3), &json!(1)));
    // As large as it is in the file.
    assert_eq!(count["bytes"], 23);
    page.of_file("change.undo", 1);
    let count = page.only(one, 1);
    assert_eq!((&count["matched"], &count["rev"]), (&json!(2), &json!(2)));

    page.change(1, "{\"n\":10}");
    assert_eq!(page.only(one, 1)["matched"], 3);
    page.of_file("save", 1);
    let count = page.only(one, 1);
    assert_eq!(
        (&count["matched"], &count["bytes"]),
        (&json!(3), &json!(24))
    );

    let mut file = OpenOptions::new()
        .append(true)
        .open(page.server.path("002.jsonl"))
        .expect("the file is there");
    file.write_all(b"{\"n\":4}\n{\"n\":0}\n")
        .expect("it is written");
    drop(file);
    let mut count = page.only(one, 2);
    if count["checked"] == 4 {
        // It was looked at between the two lines.
        count = page.only(one, 2);
    }
    assert_eq!(
        (&count["matched"], &count["checked"]),
        (&json!(3), &json!(5))
    );
    assert_eq!(count["bytes"], 24);

    page.server.write("000.jsonl", "{\"n\":7}\n");
    page.of_file("file.reload", 0);
    let count = page.only(one, 0);
    assert_eq!(
        (&count["matched"], &count["checked"]),
        (&json!(1), &json!(1))
    );

    page.of_file("file.close", 0);
    page.hears_nothing();
    // The others go on.
    page.change(1, "{\"n\":1}");
    assert_eq!(page.only(one, 1)["matched"], 2);
    assert_eq!(page.passes(), 0);
}

/// A step tests what differs, whether or not a view has gone on before.
#[test]
fn a_step_reads_no_chunk_again() {
    const CHUNKS: usize = 6;
    let lines = chunks_of_lines(CHUNKS);
    let (hooks, gate) = gated();
    let mut page = Page::with(&[&lines], hooks);
    let _open = OpenPassesAtEnd(gate.clone());
    gate.open();
    let one = page.open("n > 1");
    page.told(one);
    assert_eq!(gate.read(), CHUNKS);
    let all = (CHUNKS * LINES_PER_CHUNK) as u64;
    for round in 1..4 {
        page.change(0, &format!("{{\"n\":{}}}", round * 5));
        assert_eq!(page.only(one, 0)["matched"], all);
        page.of_file("change.undo", 0);
        assert_eq!(page.only(one, 0)["matched"], all - 1);
        assert_eq!(gate.read(), CHUNKS, "round {round}");
    }
    let file = page.files[0].clone();
    let view = page.tab.filter(&file, "n > 1");
    page.tab.counted(&view);
    for round in 1..4 {
        page.change(0, &format!("{{\"n\":{}}}", round * 5));
        assert_eq!(page.only(one, 0)["matched"], all);
        page.tab
            .count_that(&view, "the count of the step", |count| {
                count["matched"] == all && count["done"] == true
            });
        page.of_file("change.undo", 0);
        assert_eq!(page.only(one, 0)["matched"], all - 1);
        page.tab.count_that(&view, "the count without it", |count| {
            count["matched"] == all - 1 && count["done"] == true
        });
    }
    // Whichever of the two is quicker, the other one goes on from there.
    assert_eq!(gate.read(), CHUNKS);
}

/// As in the page: a view of each file has the filter of the tally. It can have finished the
/// next pass before the tally comes to it, and then nobody calls the tally.
#[test]
fn a_view_with_the_same_filter_takes_no_count_away() {
    let lines = numbered_lines(3);
    let mut page = Page::new(&[lines.as_bytes(); 3]);
    for file in page.files.clone() {
        page.tab.view(&file);
        page.tab.filter(&file, "n > 1");
        page.tab.filter(&file, "n > 1");
    }
    let one = page.open("n > 1");
    page.told(one);
    let mut revs = [0; 3];
    for step in 0..150_u64 {
        let at = usize::try_from(step % 3).expect("it is small");
        let shown = &page.files[at];
        let change = json!({
            "kind": "set", "container": [], "id": "0", "path": [],
            "text": format!("{{\"n\":{}}}", 10 + step),
        });
        let fields = json!({ "file": shown["id"], "change": change });
        let file = shown["id"].clone();
        page.tab.ask("change.add", fields);
        revs[at] += 1;
        let is_it = |count: &Value| {
            count["file"] == file && count["rev"] == revs[at] && count["done"] == true
        };
        let is_told = |message: &Value| {
            let counts = message["counts"].as_array();
            message["ev"] == "tally.counts" && counts.is_some_and(|all| all.iter().any(is_it))
        };
        // Nothing else happens meanwhile that would wake the tally.
        page.tab
            .next_that(&format!("count of step {step}"), is_told);
        page.tab.waiting.clear();
    }
}

/// Steps come while a file is counted.
#[test]
fn a_step_in_the_middle_of_a_count() {
    let lines = chunks_of_lines(12);
    let (hooks, gate) = gated();
    let mut page = Page::with(&[&lines], hooks);
    let _open = OpenPassesAtEnd(gate.clone());
    let one = page.open("n > 5");
    gate.let_through(3);
    page.tab.next_that("a part of the count", |message| {
        message["ev"] == "tally.counts" && message["counts"][0]["checked"] != 0
    });
    page.change(0, "{\"n\":6}");
    gate.open();
    let told = page.told(one);
    let count = &told.counts[&id(&page.files[0])];
    let all = 12 * LINES_PER_CHUNK as u64;
    assert_eq!(
        (&count["matched"], &count["rev"]),
        (&json!(all - 4), &json!(1))
    );
    assert_eq!(told.ended.len(), 1);
}

/// Whatever moment a step meets, the last count is that of the newest state.
#[test]
fn no_step_is_missed() {
    let lines = chunks_of_lines(3);
    let mut page = Page::new(&[&lines]);
    let shown = page.files[0].clone();
    page.tab.view(&shown);
    let all = 3 * LINES_PER_CHUNK as u64;
    let mut rev = 0;
    for round in 0..20 {
        let one = page.open(&format!("n > 1 and n != {}", 1_000 + round));
        for step in 0..=round % 4 {
            if step == 2 {
                page.counts(one);
            }
            let change = json!({
                "kind": "set", "container": [], "id": "0", "path": [],
                "text": format!("{{\"n\":{}}}", rev % 2 * 5),
            });
            page.tab.ask(
                "change.add",
                json!({ "file": shown["id"], "change": change }),
            );
            rev += 1;
        }
        loop {
            let event = page.counts(one);
            let Some(count) = event["counts"].get(0) else {
                continue;
            };
            if event["done"] == true && count["rev"] == rev {
                // The first of the steps has set 0.
                assert_eq!(count["matched"], all - rev % 2, "round {round}");
                break;
            }
        }
    }
}

/// Nothing is wrong with a file that is read again or closed while it is counted.
#[test]
fn a_file_goes_in_the_middle_of_a_count() {
    // One for each thread.
    let chunks = pass_threads().max(12);
    let (large, small) = (chunks_of_lines(chunks), numbered_lines(3));
    let (hooks, gate) = gated();
    let mut page = Page::with(&[&large, &large, small.as_bytes()], hooks);
    let _open = OpenPassesAtEnd(gate.clone());
    let one = page.open("n > 1");
    wait_until("the threads", || gate.waiting() == pass_threads());
    page.of_file("file.reload", 0);
    page.of_file("file.close", 1);
    gate.open();
    let told = page.told(one);
    let all = (chunks * LINES_PER_CHUNK) as u64;
    let count = &told.counts[&id(&page.files[0])];
    assert_eq!(
        (&count["matched"], count.get("failed")),
        (&json!(all - 1), None)
    );
    // Nobody could count it, or a part of it was told before.
    let closed = told.counts.get(&id(&page.files[1]));
    assert!(closed.is_none_or(|count| count["failed"] == true || count["done"] == false));
    assert_eq!(told.counts[&id(&page.files[2])]["matched"], 2);
}

/// The page hears of a step once, and not first that the old count begins again.
#[test]
fn a_step_is_told_once() {
    let lines = numbered_lines(3);
    let mut page = Page::new(&[lines.as_bytes(); 2]);
    let one = page.open("n > 1");
    page.told(one);
    for n in 10..15 {
        // The next event may be told at once.
        std::thread::sleep(Duration::from_millis(150));
        page.change(0, &format!("{{\"n\":{n}}}"));
        let told = page.told(one);
        assert_eq!((told.events, told.counts.len()), (1, 1));
    }
}

/// A count that waits for the next event is not told when its file is closed meanwhile, also
/// when the news of that are late. And an event without a count says nothing.
#[test]
fn nothing_is_told_of_a_closed_file() {
    let lines = numbered_lines(3);
    let late = Gate::new();
    let hooks = Hooks {
        list_gate: Some(late.clone()),
        ..Hooks::default()
    };
    let mut page = Page::with(&[lines.as_bytes(); 8], hooks);
    let _open = OpenAtEnd(late);
    let one = page.open("n > 1");
    page.told(one);
    for closed in 1..8 {
        // From this event on there is a pause, and what is counted then waits.
        page.change(0, &format!("{{\"n\":{}}}", closed + 10));
        page.only(one, 0);
        page.change(closed, "{\"n\":9}");
        std::thread::sleep(Duration::from_millis(30));
        let fields = json!({ "file": page.files[closed]["id"], "drop": 1 });
        page.tab.ask("file.close", fields);
        page.tab.waiting.clear();
        page.hears_nothing();
    }
}

/// The old state of a file that is read again ends its count early. That is no fault to tell.
#[test]
fn a_file_that_is_read_again_does_not_fail() {
    // One for each thread.
    let lines = chunks_of_lines(pass_threads().max(12));
    let (hooks, gate) = gated();
    let mut page = Page::with(&[&lines], hooks);
    let _open = OpenPassesAtEnd(gate.clone());
    let one = page.open("n > 1");
    wait_until("the threads", || gate.waiting() == pass_threads());
    page.of_file("file.reload", 0);
    page.hears_nothing();
    gate.open();
    let told = page.told(one);
    assert_eq!(told.counts[&id(&page.files[0])].get("failed"), None);
}

/// The user looks at a file that was just changed, so it does not wait for those in line.
#[test]
fn a_changed_file_goes_first() {
    const FILES: usize = 20;
    let lines = numbered_lines(3);
    let (hooks, gate) = gated();
    let mut page = Page::with(&[lines.as_bytes(); FILES], hooks);
    let _open = OpenPassesAtEnd(gate.clone());
    let one = page.open("n > 1");
    gate.let_through(1);
    let first = page.counts(one)["counts"][0]["file"].clone();
    let at = page.files.iter().position(|file| file["id"] == first);
    page.change(at.expect("one of them"), "{\"n\":9}");
    // A thread at the gate has another file already, so it takes a few more.
    let is_it = |count: &Value| count["file"] == first && count["rev"] == 1;
    let mut is_told = false;
    while !is_told {
        gate.let_through(1);
        let counts = page.counts(one)["counts"].take();
        is_told = counts.as_array().expect("a list").iter().any(is_it);
    }
    assert!(gate.read() <= 2 + pass_threads(), "{}", gate.read());
}

#[test]
fn a_file_that_cannot_be_counted() {
    let hooks = Hooks {
        no_watcher: true,
        ..Hooks::default()
    };
    let lines = numbered_lines(3);
    let large = numbered_lines(1_000);
    let mut page = Page::with(
        &[lines.as_bytes(), large.as_bytes(), lines.as_bytes()],
        hooks,
    );
    let path = page.server.write("one.json", "{\"a\":{\"n\":2},\"m\":3}");
    let object = page.tab.open(&path);
    let path = page.server.write(
        "cut.json",
        format!("{{\"a\":[{large}]}}", large = "1,".repeat(999) + "1"),
    );
    let broken = page.tab.open(&path);
    let path = page.server.write("list.json", "[{\"n\":2},{\"n\":1}]");
    let list = page.tab.open(&path);
    page.files.extend([object.clone(), list.clone(), broken]);
    for name in ["001.jsonl", "cut.json"] {
        let cut = OpenOptions::new()
            .write(true)
            .open(page.server.path(name))
            .expect("the file is there");
        cut.set_len(10).expect("it is cut");
    }
    page.of_file("file.close", 2);
    let one = page.open("n > 1");
    let told = page.told(one);
    let failed = |at: usize| told.counts[&id(&page.files[at])]["failed"] == true;
    assert_eq!(
        [0, 1, 2, 3, 4, 5].map(failed),
        [false, true, true, false, false, true]
    );
    assert_eq!(told.counts[&id(&page.files[0])]["matched"], 2);
    assert_eq!(told.counts[&id(&list)]["matched"], 1);
    // The keys of an object are its records.
    let of_object = &told.counts[&id(&object)];
    assert_eq!(
        (&of_object["matched"], &of_object["checked"]),
        (&json!(1), &json!(2))
    );
    // The page hears what is wrong with the one that was cut, and it can be read again.
    assert_eq!(page.tab.event("file.changed")["what"], "changed");
    page.of_file("file.reload", 1);
    let count = page.only(one, 1);
    assert_eq!(count.get("failed"), None);
    assert_eq!(count["checked"], 2);
}

#[test]
fn a_tally_of_nothing() {
    let lines = numbered_lines(3);
    let mut page = Page::new(&[lines.as_bytes()]);
    for blank in [" \t ", "? \t? "] {
        let blank = tally(&page.files, blank);
        assert_eq!(page.tab.refused("tally.open", blank), "bad_request");
    }
    let too_many = vec![page.files[0].clone(); TALLY_FILES_MAX + 1];
    let too_many = tally(&too_many, "n > 1");
    assert_eq!(page.tab.refused("tally.open", too_many), "bad_request");
    page.hears_nothing();
    // Without a file there is nothing to wait for, and one that is named twice is counted once.
    let none = page.tab.ask("tally.open", tally(&[], "n > 1"));
    let told = page.told(none["tally"].as_u64().expect("a number"));
    assert_eq!((told.counts.len(), told.events), (0, 1));
    let twice = vec![page.files[0].clone(); 2];
    let twice = page.tab.ask("tally.open", tally(&twice, "n > 1"));
    let told = page.told(twice["tally"].as_u64().expect("a number"));
    assert_eq!((told.counts.len(), told.ended.len()), (1, 1));
}

#[test]
fn a_refused_filter_is_said_once() {
    let lines = numbered_lines(3);
    let mut page = Page::new(&[lines.as_bytes(); 3]);
    let request = page.tab.send("tally.open", tally(&page.files, "level =="));
    let error = page.tab.answer(request);
    assert_eq!(
        (&error["ev"], &error["code"]),
        (&json!("error"), &json!("filter"))
    );
    let fields = with_filter(&page.files[0], json!([]), "level ==");
    let of_view = page.tab.send("view.open", fields);
    let of_view = page.tab.answer(of_view);
    assert!(error["span"].is_object(), "{error}");
    assert_eq!(
        (&error["span"], &error["message"]),
        (&of_view["span"], &of_view["message"])
    );
    page.hears_nothing();
}

/// The search of a window goes before the count of a tally.
#[test]
fn the_user_goes_first() {
    let (large, small) = (chunks_of_lines(60), numbered_lines(3));
    let (hooks, gate) = gated();
    let mut page = Page::with(&[&large, small.as_bytes()], hooks);
    let _open = OpenPassesAtEnd(gate.clone());
    let shown = page.files.remove(1);
    let one = page.open("n > 1");
    wait_until("the threads", || gate.waiting() == pass_threads());
    let request = page
        .tab
        .send("view.open", with_filter(&shown, json!([]), "n > 2"));
    let view = page.tab.answer(request)["view"].take();
    // Without its count nothing but the window asks for a chunk of this file.
    page.tab.ask("cancel", json!({ "target": request }));
    let from = json!({ "fraction": 0 });
    let id = page.tab.send("view.window", window(&view, from, 1, 10));
    assert_eq!(page.tab.answer(id)["end"], "pending");
    // Those at the gate have their chunks already. One thread alone goes on: of several, one
    // that has taken its chunk later can come to the gate first.
    let come = gate.arrived();
    gate.let_through(1);
    wait_until("the next chunk", || gate.arrived() > come);
    // It is that of the window, and the last one that goes through now.
    gate.let_through(pass_threads());
    let part = loop {
        let part = page.tab.late(id);
        if part["end"] != "pending" {
            break part;
        }
    };
    assert_eq!(part["records"].as_array().map(Vec::len), Some(1), "{part}");
    gate.open();
    assert_eq!(page.told(one).counts.len(), 1);
}

#[test]
fn it_leaves_with_its_tab() {
    let lines = numbered_lines(3);
    let (hooks, gate) = gated();
    let mut page = Page::with(&[lines.as_bytes(); 20], hooks);
    let _open = OpenPassesAtEnd(gate.clone());
    let mut other = page.server.tab();
    let file = page.files[0].clone();
    page.open(&heavy("a"));
    wait_until("the first files", || page.passes() == TALLY_FILES_AT_ONCE);
    let refused = |tab: &mut Tab| {
        let id = tab.send("view.open", with_filter(&file, json!([]), &heavy("b")));
        tab.answer(id)["message"] == filters::NO_ROOM.as_str()
    };
    assert!(refused(&mut other), "the condition takes its room");
    let Page { server, tab, .. } = page;
    drop(tab);
    wait_until("the end of the passes", || {
        load(server.running()).passes == 0
    });
    wait_until("the end of the condition", || {
        let mut tab = server.tab();
        !refused(&mut tab)
    });
}

/// A view and the tally of its tab get the next heavy filter one after the other. The tally of
/// another tab still needs its own.
#[test]
fn a_view_and_its_tally_change_together() {
    let lines = numbered_lines(3);
    let mut page = Page::new(&[lines.as_bytes(); 2]);
    let file = page.files[0].clone();
    let mut old = page.tab.filter(&file, &heavy("a"));
    page.open(&heavy("a"));
    for name in ["b", "c"] {
        let new = page.tab.filter(&file, &heavy(name));
        page.tab.ask("view.close", json!({ "view": old["id"] }));
        page.open(&heavy(name));
        old = new;
    }
    // Also when the tally comes first.
    page.open(&heavy("d"));
    let new = page.tab.filter(&file, &heavy("d"));
    page.tab.ask("view.close", json!({ "view": old["id"] }));

    let mut other = page.server.tab();
    other.ask("tally.open", tally(&page.files, &heavy("d")));
    let fields = with_filter(&file, json!([]), &heavy("e"));
    let request = page.tab.send("view.open", fields);
    assert_eq!(
        page.tab.answer(request)["message"],
        filters::NO_ROOM.as_str()
    );
    page.tab.ask("view.close", json!({ "view": new["id"] }));
}

/// The user types another heavy filter: the tally of the one before makes room for the next.
#[test]
fn a_tally_takes_the_room_of_the_one_before() {
    let lines = numbered_lines(3);
    let mut page = Page::new(&[lines.as_bytes(); 3]);
    for name in ["a", "b", "c"] {
        let one = page.open(&heavy(name));
        assert_eq!(page.told(one).counts.len(), 3);
    }
}

/// A filter that takes more than half of the memory that all together may take.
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
    assert!(guessed_filter_bytes(&text, pass_threads()) > GIB / 2);
    text
}

// ------------------------------------------------------- a file that is one object

/// Opens documents behind the files of the page, each with a name of its own.
fn with_documents(page: &mut Page, contents: &[&str]) {
    for (at, content) in contents.iter().enumerate() {
        let path = page.server.write(&format!("document{at}.json"), content);
        let file = page.tab.open(&path);
        page.tab.indexed(&file);
        page.files.push(file);
    }
}

/// What a tally and a view of the same file say, which has to be the same.
fn like_its_view(page: &mut Page, file: usize, text: &str, of_tally: &Value) {
    let fields = json!({ "file": page.files[file]["id"], "container": [], "spec": spec(text) });
    let view = page.tab.ask("view.open", fields)["view"].take();
    let of_view = page.tab.counted(&view);
    for field in ["matched", "checked"] {
        assert_eq!(of_tally[field], of_view[field], "{field} of {text}");
    }
    assert_eq!(of_tally.get("failed"), None, "{text}");
    page.tab.ask("view.close", json!({ "view": view["id"] }));
}

/// Changes the key at a place of an object. A page changes only what it shows.
fn change_key(page: &mut Page, file: usize, at: usize, mut change: Value) {
    let shown = page.files[file].clone();
    let view = page.tab.view(&shown);
    let answer = page.tab.window(&view, json!({ "fraction": 0 }), 1, 10);
    change["container"] = json!([]);
    change["id"] = answer["records"][at]["id"].clone();
    let fields = json!({ "file": shown["id"], "change": change });
    page.tab.ask("change.add", fields);
    page.tab.ask("view.close", json!({ "view": view["id"] }));
}

#[test]
fn an_object_counts_by_its_keys() {
    let members = |count: u64| {
        let member = |n: u64| format!("\"key{n}\":{{\"n\":{n},\"even\":{}}}", n.is_multiple_of(2));
        let members: Vec<String> = (0..count).map(member).collect();
        format!("{{{}}}", members.join(","))
    };
    let lines = numbered_lines(5);
    let mut page = Page::new(&[lines.as_bytes()]);
    let counts = [1, 1_000, 1_001];
    let documents = counts.map(members);
    let documents: Vec<&str> = documents.iter().map(|text| &**text).chain(["{}"]).collect();
    with_documents(&mut page, &documents);
    for text in [
        "n >= 0",
        "n > 2 and even == true",
        "missing(n)",
        "$key == \"key0\"",
        "?KEY99?",
        "?key?n < 7",
        "?true?",
    ] {
        let one = page.open(text);
        let told = page.told(one);
        assert_eq!(told.counts.len(), 5, "{text}");
        for file in 0..5 {
            let count = told.counts[&id(&page.files[file])].clone();
            like_its_view(&mut page, file, text, &count);
            assert_eq!(count["bytes"] == 0, count["matched"] == 0, "{text}");
        }
        let checked = [1, 2, 3, 4].map(|at| told.counts[&id(&page.files[at])]["checked"].clone());
        assert_eq!(
            checked,
            [1, 1_000, 1_001, 0].map(|count| json!(count)),
            "{text}"
        );
        let matched = |at: usize| told.counts[&id(&page.files[at])]["matched"].clone();
        match text {
            "$key == \"key0\"" => {
                assert_eq!([0, 1, 3].map(matched), [json!(0), json!(1), json!(1)])
            }
            // By the name alone: 99, and 990 to 999.
            "?KEY99?" => assert_eq!([0, 2, 3].map(matched), [json!(0), json!(11), json!(11)]),
            _ => {}
        }
    }
}

/// From the name of a key to the name of the next one, and of the last one to its end.
#[test]
fn the_bytes_of_keys() {
    let mut page = Page::new(&[]);
    with_documents(
        &mut page,
        &["{\"a\":{\"n\":1}, \"b\":{\"n\":2}, \"c\":{\"n\":3}}"],
    );
    for (text, bytes) in [("n == 1", 13), ("n == 3", 11), ("n > 0", 37), ("n > 3", 0)] {
        let one = page.open(text);
        assert_eq!(page.only(one, 0)["bytes"], bytes, "{text}");
    }
}

#[test]
fn a_tally_follows_an_object() {
    let lines = numbered_lines(3);
    let mut page = Page::new(&[lines.as_bytes()]);
    with_documents(
        &mut page,
        &["{\"a\":{\"n\":1},\"b\":{\"n\":2},\"c\":\"b\"}"],
    );
    let numbers = |count: &Value| ["matched", "checked", "rev"].map(|field| count[field].clone());
    let text = "?b?";
    let one = page.open(text);
    let told = page.told(one);
    let before = told.counts[&id(&page.files[1])].clone();
    // One by its name, and one by its value.
    assert_eq!(numbers(&before), [json!(2), json!(3), json!(0)]);

    let rename = json!({ "kind": "rename", "path": [], "to": "x" });
    change_key(&mut page, 1, 1, rename);
    let count = page.only(one, 1);
    assert_eq!(numbers(&count), [json!(1), json!(3), json!(1)]);
    like_its_view(&mut page, 1, text, &count);
    page.of_file("change.undo", 1);
    let count = page.only(one, 1);
    assert_eq!(numbers(&count), [json!(2), json!(3), json!(2)]);
    assert_eq!(count["bytes"], before["bytes"]);

    change_key(&mut page, 1, 0, json!({ "kind": "delete" }));
    assert_eq!(numbers(&page.only(one, 1)), [json!(2), json!(2), json!(3)]);
    let set = json!({ "kind": "set", "path": [], "text": "1" });
    change_key(&mut page, 1, 2, set);
    let count = page.only(one, 1);
    assert_eq!(numbers(&count), [json!(1), json!(2), json!(4)]);
    like_its_view(&mut page, 1, text, &count);
    page.of_file("save", 1);
    let count = page.only(one, 1);
    assert_eq!(numbers(&count)[..2], [json!(1), json!(2)]);
    like_its_view(&mut page, 1, text, &count);

    page.server
        .write("document0.json", "{\"b\":1,\"bb\":2,\"cb\":3,\"d\":4}");
    page.of_file("file.reload", 1);
    let count = page.only(one, 1);
    assert_eq!(numbers(&count)[..2], [json!(3), json!(4)]);
    like_its_view(&mut page, 1, text, &count);
    assert_eq!(page.passes(), 0);
}

/// It is read again as another kind in the middle of a count, and back.
#[test]
fn a_list_becomes_an_object_while_it_is_counted() {
    let hooks = Hooks {
        no_watcher: true,
        ..Hooks::default()
    };
    let gate = PassGate::new();
    let hooks = Hooks {
        pass_gate: Some(gate.clone()),
        ..hooks
    };
    let lines = numbered_lines(3);
    let mut page = Page::with(&[lines.as_bytes()], hooks);
    let _open = OpenPassesAtEnd(gate.clone());
    with_documents(&mut page, &["[{\"n\":2},{\"n\":3},{\"n\":4}]"]);
    let one = page.open("n > 1");
    wait_until("both files", || gate.waiting() == 2.min(pass_threads()));
    page.server
        .write("document0.json", "{\"a\":{\"n\":2},\"b\":{\"n\":0}}");
    let answer = page.of_file("file.reload", 1);
    assert_eq!(answer["file"]["holds"], "object", "{answer}");
    gate.open();
    let told = page.told(one);
    let count = &told.counts[&id(&page.files[1])];
    assert_eq!(
        (&count["matched"], &count["checked"]),
        (&json!(1), &json!(2))
    );
    assert_eq!(count.get("failed"), None);
    assert_eq!(told.counts[&id(&page.files[0])]["matched"], 2);

    page.server.write("document0.json", "[{\"n\":2},{\"n\":3}]");
    page.of_file("file.reload", 1);
    let count = page.only(one, 1);
    assert_eq!(
        (&count["matched"], &count["checked"]),
        (&json!(2), &json!(2))
    );
}

/// A step and a view test only what differs in an object, too.
#[test]
fn an_object_is_read_once() {
    let long = "x".repeat(8 * 1_024 * 1_024);
    let document =
        format!("{{\"small\":{{\"n\":2}},\"long\":{{\"n\":3,\"t\":\"{long}\"}},\"end\":0}}");
    let (hooks, gate) = gated();
    let mut page = Page::with(&[], hooks);
    let _open = OpenPassesAtEnd(gate.clone());
    gate.open();
    with_documents(&mut page, &[&document]);
    let one = page.open("n > 1");
    let count = page.only(one, 0);
    assert_eq!(
        (&count["matched"], &count["checked"]),
        (&json!(2), &json!(3))
    );
    assert!(count["bytes"].as_u64() > Some(long.len() as u64));
    let read = gate.read();
    assert!(read > 0);
    // The view takes what the tally has counted, and the next tally what the view has.
    like_its_view(&mut page, 0, "n > 1", &count);
    let one = page.open("n > 1");
    assert_eq!(page.only(one, 0), count);
    let set = json!({ "kind": "set", "path": ["n"], "text": "0" });
    change_key(&mut page, 0, 0, set);
    assert_eq!(page.only(one, 0)["matched"], 1);
    page.of_file("change.undo", 0);
    assert_eq!(page.only(one, 0)["matched"], 2);
    assert_eq!(gate.read(), read);
}

/// A search in the value of a key looks in the field of that name in the files that are lists,
/// and it shares the pass of a view that names the path.
#[test]
fn a_key_is_a_field_in_a_list() {
    let (hooks, gate) = gated();
    let lines =
        b"{\"to\":\"Oslo\",\"a b\":\"Rome\"}\n{\"from\":\"Oslo\"}\n{\"to\":{\"x\":\"oslo\"}}\n";
    let mut page = Page::with(&[lines], hooks);
    let _open = OpenPassesAtEnd(gate.clone());
    gate.open();
    with_documents(
        &mut page,
        &["{\"to\":[\"Oslo\"],\"from\":\"Oslo\",\"a b\":{\"to\":\"Oslo Rome\"}}"],
    );
    let files: Vec<Value> = page
        .files
        .iter()
        .map(|file| json!({ "file": file["id"] }))
        .collect();
    let search = |text: &str, place: Value| {
        json!({
            "mode": "filter", "text": "",
            "within": [{ "text": text, "search": true, "in": place }],
        })
    };
    let matched = |page: &mut Page, spec: Value| {
        let answer = page
            .tab
            .ask("tally.open", json!({ "files": files, "spec": spec }));
        let told = page.told(answer["tally"].as_u64().expect("a number"));
        [0, 1].map(|at| told.counts[&id(&page.files[at])]["matched"].as_u64())
    };
    let key = |key: &str| json!({ "key": key });
    assert_eq!(
        matched(&mut page, search("oslo", key("to"))),
        [Some(2), Some(1)]
    );
    assert_eq!(
        matched(&mut page, search("rome", key("a b"))),
        [Some(1), Some(1)]
    );
    assert_eq!(
        matched(&mut page, search("oslo", key("none"))),
        [Some(0), Some(0)]
    );
    // A path is one in both.
    let path = json!({ "path": "to" });
    assert_eq!(
        matched(&mut page, search("oslo", path.clone())),
        [Some(2), Some(1)]
    );

    // The page names the path when it opens the view of a list.
    let key_again = search("oslo", key("to"));
    assert_eq!(matched(&mut page, key_again), [Some(2), Some(1)]);
    let read = gate.read();
    for (file, place) in [(0, path), (1, key("to"))] {
        let fields = json!({
            "file": page.files[file]["id"], "container": [], "spec": search("oslo", place),
        });
        let view = page.tab.ask("view.open", fields)["view"].take();
        assert_eq!(page.tab.counted(&view)["matched"], [2, 1][file]);
    }
    assert_eq!(gate.read(), read);
}

/// Each of the two filters of such a tally takes the room of the one before.
#[test]
fn a_tally_in_a_key_leaves_its_room() {
    let lines = numbered_lines(3);
    let mut page = Page::new(&[lines.as_bytes()]);
    with_documents(&mut page, &["{\"n\":1}"]);
    let files: Vec<Value> = page
        .files
        .iter()
        .map(|file| json!({ "file": file["id"] }))
        .collect();
    for name in ["a", "b", "c", "d"] {
        let within = json!([{ "text": name, "search": true, "in": { "key": "n" } }]);
        let spec = json!({ "mode": "filter", "text": "n > 1", "within": within });
        let answer = page
            .tab
            .ask("tally.open", json!({ "files": files, "spec": spec }));
        assert_eq!(
            page.told(answer["tally"].as_u64().expect("a number"))
                .counts
                .len(),
            2
        );
    }
    let answer = page.tab.ask("tally.open", tally(&page.files, &heavy("a")));
    assert_eq!(
        page.told(answer["tally"].as_u64().expect("a number"))
            .counts
            .len(),
        2
    );
}
