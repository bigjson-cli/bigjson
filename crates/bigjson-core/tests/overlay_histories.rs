//! `edits/histories.json` has histories that the demo server goes through as well, so that both
//! say the same. Each has the `kind` of its file, `lines` or `object`, its `records` (of an object
//! `[name, text]`), and `steps`. A step has what is done, by the places of the records and the
//! numbers of the changes, from 1, and then what is there: `now`, for each record its text, of an
//! object with its name, or `null` for one that is deleted, and `rests`.
//!
//! A record is named by `[record]`, or by `[record, …path, member]` in a list or an object inside.

mod overlay_support;

#[path = "usage_overlay/model.rs"]
mod model;

use std::path::PathBuf;

use bigjson_core::cancel::Cancel;
use bigjson_core::overlay::Mark;
use bigjson_core::overlay::changes::{Action, NewChange, Place, Step};
use bigjson_core::path::PathStep;
use bigjson_core::record::RecordId;
use serde_json::{Value, json};

use model::Chance;
use overlay_support::{Opened, document, field, item, key, lines, now, records, set, set_of};

const HISTORIES: usize = 160;

fn file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/edits/histories.json")
}

struct Play {
    open: Opened,
    starts: Vec<u64>,
}

impl Play {
    fn new(history: &Value) -> Self {
        let records = history["records"].as_array().expect("a list");
        let open = if history["kind"] == "lines" {
            let text = |one: &Value| one.as_str().expect("a text").to_owned() + "\n";
            lines(&records.iter().map(text).collect::<String>())
        } else {
            let text = |one: &Value| format!("{}:{}", one[0], one[1].as_str().expect("a text"));
            let all: Vec<String> = records.iter().map(text).collect();
            document(&format!("{{{}}}", all.join(",")))
        };
        let starts = records_of(&open.root());
        Self { open, starts }
    }

    /// The container of a record, and its id.
    fn find(&self, way: &Value) -> (Place, u64) {
        let way = way.as_array().expect("a way");
        let (last, around) = way.split_last().expect("a step");
        let last = last.as_u64().expect("a place") as usize;
        let Some((first, steps)) = around.split_first() else {
            return (self.open.root(), self.starts[last]);
        };
        let first = self.starts[first.as_u64().expect("a place") as usize];
        let place = self
            .open
            .inside(first, &path_of(&Value::from(steps.to_vec())));
        let start = records_of(&place)[last];
        (place, start)
    }

    /// Whether the step was made, and nothing stood in its way.
    fn step(&mut self, step: &Value) -> bool {
        let text = |name: &str| step[name].as_str().expect("a text").to_owned();
        let change = match step["do"].as_str().expect("a kind") {
            "undo" => return self.open.undo(),
            "redo" => return self.open.redo(),
            "revert" => {
                let seq = step["seq"].as_u64().expect("a number");
                return self.open.step(Step::Revert(seq)).is_ok();
            }
            "bulk" => {
                let root = self.open.root();
                let seen = self.open.seen(&root);
                let there =
                    |(_, (mark, _)): &(usize, &overlay_support::Seen)| *mark != Some(Mark::Deleted);
                let all: Vec<usize> = seen
                    .iter()
                    .enumerate()
                    .filter(there)
                    .map(|(at, _)| at)
                    .collect();
                let name = || field(&text("path"));
                let action = match step["op"].as_str().expect("an action") {
                    "set" => Action::Set {
                        path: name(),
                        text: text("text"),
                    },
                    "remove" => Action::Remove { path: name() },
                    "rename" => Action::Rename {
                        path: name(),
                        to: text("to"),
                    },
                    _ => Action::Delete,
                };
                let applied = self.open.try_bulk(&root, set_of(&root, &all, &[]), action);
                return applied.is_ok_and(|applied| applied.is_changed);
            }
            "set" => set(&path_of(&step["path"]), &text("text")),
            "rename" => NewChange::Rename {
                path: path_of(&step["path"]),
                to: text("to"),
                nth: step["nth"].as_u64(),
            },
            _ => NewChange::Delete,
        };
        let (place, start) = self.find(&step["at"]);
        let applied = self.open.add(&place, Some(RecordId::File(start)), change);
        applied.is_ok_and(|applied| applied.is_changed)
    }

    /// What is there after a step.
    fn look(&self, is_object: bool) -> (Value, Value) {
        let root = self.open.root();
        let overlay = self.open.changes.overlay();
        let bytes = root.container.bytes();
        let all = records(&root).into_iter().zip(self.open.seen(&root));
        let shown = all.map(|(record, (mark, text))| {
            if mark == Some(Mark::Deleted) {
                return Value::Null;
            }
            if !is_object {
                return text.into();
            }
            let own = now(&overlay, &root, &record).and_then(|now| now.key);
            let name = own.unwrap_or_else(|| {
                let key = record.key.expect("a member has a name");
                let key = bytes.read_span(key).expect("the file can be read");
                bigjson_core::scan::decode_string(&key).into_owned()
            });
            json!([name, text])
        });
        let shown: Vec<Value> = shown.collect();
        let all: Vec<u64> = self.open.changes.list().map(|entry| entry.seq).collect();
        let rests = self.open.changes.resting(&all, &Cancel::new());
        let mut rests: Vec<u64> = rests.expect("it is read").into_iter().collect();
        rests.sort_unstable();
        (shown.into(), rests.into())
    }
}

fn records_of(place: &Place) -> Vec<u64> {
    records(place).iter().map(|record| record.start).collect()
}

fn path_of(path: &Value) -> Vec<PathStep> {
    let step = |step: &Value| match step.as_u64() {
        Some(position) => item(position),
        None => key(step.as_str().expect("a name")),
    };
    path.as_array().expect("a path").iter().map(step).collect()
}

#[test]
fn the_histories_for_the_demo_hold() {
    let text = std::fs::read_to_string(file()).expect("the file is there");
    let all: Vec<Value> = serde_json::from_str(&text).expect("it is a list");
    assert_eq!(all.len(), HISTORIES);
    let (mut rests, mut ones) = (0, 0);
    for (index, history) in all.iter().enumerate() {
        let mut play = Play::new(history);
        for step in history["steps"].as_array().expect("a list") {
            assert!(play.step(step), "history {index}: {step}");
            let (now, resting) = play.look(history["kind"] == "object");
            assert_eq!(now, step["now"], "history {index}: {step}");
            assert_eq!(resting, step["rests"], "history {index}: {step}");
            rests += resting.as_array().map_or(0, Vec::len);
            ones += usize::from(step["nth"].is_u64());
        }
    }
    assert!(rests > HISTORIES && ones > HISTORIES, "{rests}, {ones}");
}

const VALUES: [&str; 5] = [
    "1",
    "\"x\"",
    "{\"a\":1,\"a\":2,\"b\":3}",
    "[{\"a\":4,\"a\":5}]",
    "{\"b\":{\"a\":6,\"a\":7}}",
];

fn object(chance: &mut Chance) -> Vec<Value> {
    let members = 2 + chance.below(4);
    let name = |chance: &mut Chance| *chance.of(&["a", "a", "b", "c"]);
    (0..members)
        .map(|_| json!([name(chance), *chance.of(&VALUES)]))
        .collect()
}

/// A step by chance. Most of those that nobody can make are left out by the caller.
fn random(chance: &mut Chance, play: &Play, is_object: bool, last: u64) -> Value {
    let record = chance.below(play.starts.len());
    let new = *chance.of(&["1", "null", "[2]", "{\"a\":8,\"a\":9}"]);
    let to = *chance.of(&["a", "b", "c", "d", "e"]);
    match chance.below(26) {
        0 => json!({ "do": "undo" }),
        1 | 2 => json!({ "do": "redo" }),
        3 | 4 => json!({ "do": "revert", "seq": 1 + chance.below(last as usize) }),
        6 if !is_object => {
            let path = *chance.of(&["a", "b", "c", "a.b"]);
            match chance.below(4) {
                0 => json!({ "do": "bulk", "op": "set", "path": path, "text": new }),
                1 => json!({ "do": "bulk", "op": "remove", "path": path }),
                _ => json!({ "do": "bulk", "op": "rename", "path": path, "to": to }),
            }
        }
        7 if is_object => json!({ "do": "delete", "at": [record] }),
        8 => json!({ "do": "delete", "at": [record, chance.below(3)] }),
        9..=11 if is_object => {
            json!({ "do": "rename", "at": [record], "path": [], "to": to })
        }
        kind => {
            let at = if chance.below(5) == 0 {
                json!([record, chance.below(4)])
            } else {
                json!([record])
            };
            let paths = [
                json!(["a"]),
                json!(["b"]),
                json!(["a", "a"]),
                json!(["b", "a"]),
                json!(["a", 0, "a"]),
                json!([0, "a"]),
                json!(["c"]),
            ];
            let path = chance.of(&paths).clone();
            if kind > 22 {
                return json!({ "do": "set", "at": at, "path": path, "text": new });
            }
            let mut step = json!({ "do": "rename", "at": at, "path": path, "to": to });
            if chance.below(4) > 0 {
                step["nth"] = (1 + chance.below(3)).into();
            }
            step
        }
    }
}

/// Whether the file has a list or an object there.
fn is_there(play: &Play, way: &Value) -> bool {
    let Some([record, member]) = way.as_array().map(Vec::as_slice) else {
        return true;
    };
    let at = record.as_u64().expect("a place") as usize;
    let root = play.open.root();
    let record = &records(&root)[at];
    let text = record.text().expect("the index is complete");
    let text = root.container.bytes().read_span(text).expect("it is read");
    if !matches!(text.first(), Some(b'[' | b'{')) {
        return false;
    }
    let member = member.as_u64().expect("a place") as usize;
    records_of(&play.open.inside(record.start, &[])).len() > member
}

/// Writes the file: `cargo test -p bigjson-core --test overlay_histories -- --ignored`.
#[test]
#[ignore = "writes a file"]
fn write_the_histories_for_the_demo() {
    let mut chance = Chance(2_026);
    let mut all = Vec::new();
    while all.len() < HISTORIES {
        let is_object = all.len() % 2 == 1;
        let records: Vec<Value> = if is_object {
            object(&mut chance)
        } else {
            (0..1 + chance.below(3))
                .map(|_| {
                    let member =
                        |one: &Value| format!("{}:{}", one[0], one[1].as_str().expect("a text"));
                    let all: Vec<String> = object(&mut chance).iter().map(member).collect();
                    format!("{{{}}}", all.join(",")).into()
                })
                .collect()
        };
        let kind = if is_object { "object" } else { "lines" };
        let mut history = json!({ "kind": kind, "records": records, "steps": [] });
        let mut play = Play::new(&history);
        let mut last = 0;
        let mut steps: Vec<Value> = Vec::new();
        for _ in 0..200 {
            let mut step = random(&mut chance, &play, is_object, last.max(1));
            if steps.len() == 9 {
                break;
            }
            if !is_there(&play, &step["at"]) || !play.step(&step) {
                continue;
            }
            last = last.max(play.open.changes.list().last().map_or(0, |entry| entry.seq));
            (step["now"], step["rests"]) = play.look(is_object);
            steps.push(step);
        }
        history["steps"] = steps.into();
        all.push(history.to_string());
    }
    let text = format!("[\n{}\n]\n", all.join(",\n"));
    std::fs::write(file(), text).expect("it is written");
}
