//! The profile of usual files stays as it is, byte for byte.
//!
//! The files in `tests/profile/` were written by the code from before the limit of values
//! and the places for long records (commit `e178eff`). They are not made anew when a test
//! fails: a file whose records are not long has the same profile whatever is done to make
//! that of long ones faster.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};

use super::{Field, Profile, Scalar, SeenType, profile};
use crate::cancel::Cancel;
use crate::container::Container;
use crate::doc::Containers;
use crate::jsonl::Lines;

fn scalar(value: &Scalar) -> Value {
    match value {
        Scalar::Null => json!("null"),
        Scalar::Boolean(value) => json!(value),
        // So that a number is told from a text.
        Scalar::Number(text) => json!({ "number": text }),
        Scalar::String(text) => json!(text),
    }
}

fn field(field: &Field) -> Value {
    let seen = |seen: &SeenType| format!("{seen:?}");
    json!({
        "path": field.path.to_string(),
        "presence": field.presence,
        "types": field.types.iter().map(|(kind, share)| json!([seen(kind), share])).collect::<Vec<_>>(),
        "values": field.values.iter().map(|value| json!([scalar(&value.value), value.share])).collect::<Vec<_>>(),
        "numbers": field.numbers.as_ref().map(|numbers| json!([
            numbers.minimum, numbers.median, numbers.p95, numbers.maximum, numbers.estimated
        ])),
        "format": field.format.map(|(format, share)| json!([format.name(), share])),
    })
}

/// All of a profile, with a line for each thing in it. `list` writes the things of the list
/// that is open, and opens the next one.
fn as_json(profile: &Profile) -> String {
    let mut text = format!(
        "{{\"sampled\":{},\"whole\":{},\"provisional\":{},\"partly\":{},\n\"fields\":[",
        profile.sampled, profile.whole, profile.provisional, profile.partly
    );
    let mut list = |name: &str, all: Vec<Value>| {
        let all: Vec<String> = all.iter().map(|one| format!("\n{one}")).collect();
        write!(text, "{}],\n\"{name}\":[", all.join(",")).expect("it is written");
    };
    list("members", profile.fields.iter().map(field).collect());
    let members = profile.members.iter().flatten().map(|member| {
        json!([
            member.start,
            member.name,
            format!("{:?}", member.seen),
            member.children
        ])
    });
    list("suggestions", members.collect());
    let suggestions = profile.suggestions.iter().map(|suggestion| {
        json!([
            format!("{:?}", suggestion.group),
            suggestion.text,
            suggestion.share,
            suggestion.field.as_ref().map(ToString::to_string)
        ])
    });
    list("end", suggestions.collect());
    text.push_str("]}\n");
    text
}

/// Numbers that look random, the same each time (SplitMix64).
struct Dice(u64);

impl Dice {
    fn below(&mut self, end: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (mixed ^ (mixed >> 31)) % end
    }

    fn one<'a>(&mut self, of: &[&'a str]) -> &'a str {
        let at = self.below(of.len() as u64);
        of[usize::try_from(at).expect("small")]
    }

    /// Any value, with lists and objects of up to `levels` levels.
    fn value(&mut self, levels: u32) -> String {
        match self.below(if levels == 0 { 8 } else { 12 }) {
            0 => self.one(&["true", "false", "null"]).to_owned(),
            1 => self.below(40).to_string(),
            2 => format!("-{}.{}", self.below(1_000), self.below(100)),
            3 => self
                .one(&[
                    "0",
                    "-0",
                    "0.0",
                    "1.0",
                    "1e2",
                    "9007199254740993",
                    "18446744073709551615",
                    "1e400",
                    "12345678901234567890123",
                ])
                .to_owned(),
            4 => format!("\"user{}@example.com\"", self.below(80)),
            5 => format!(
                "\"2026-0{}-1{}T08:30:00Z\"",
                1 + self.below(9),
                self.below(10)
            ),
            6 => self
                .one(&[
                    "\"\"",
                    "\"a \\\"b\\\" \\u00e9\\n\"",
                    "\"é€😀\"",
                    "\"https:\\/\\/example.com\\/a\"",
                    "\"123\"",
                    "\"info\"",
                    "\"123e4567-e89b-12d3-a456-426614174000\"",
                ])
                .to_owned(),
            7 => format!("\"{}\"", "long text ".repeat(self.size(600))),
            8 | 9 => {
                let items: Vec<String> =
                    (0..self.below(5)).map(|_| self.value(levels - 1)).collect();
                format!("[{}]", items.join(" , "))
            }
            _ => self.object(levels - 1),
        }
    }

    fn size(&mut self, end: u64) -> usize {
        usize::try_from(self.below(end)).expect("small")
    }

    /// Names come twice now and then, also written in another way.
    fn object(&mut self, levels: u32) -> String {
        let members: Vec<String> = (0..self.below(7))
            .map(|_| {
                let name = self.one(&[
                    "id",
                    "level",
                    "\\u0069d",
                    "items",
                    "user name",
                    "a.b",
                    "é",
                    "",
                    "tags",
                    "x",
                ]);
                format!("\"{name}\": {}", self.value(levels))
            })
            .collect();
        format!("{{{}}}", members.join(", "))
    }
}

/// Records of all kinds, some of them broken.
fn records(count: u64, with_broken: bool) -> Vec<String> {
    let mut dice = Dice(7);
    (0..count)
        .map(|number| match dice.below(40) {
            0 if with_broken => format!("{{\"id\":{number},\"level\":"),
            1 if with_broken => "{\"broken\":[1,2,{\"deep\":01}]}".to_owned(),
            2 => dice.value(2),
            _ => {
                let (level, more) = (dice.one(&["info", "warn"]), dice.object(1));
                format!("{{\"number\":{number},\"level\":\"{level}\",\"more\":{more}}}")
            }
        })
        .collect()
}

fn of_lines(bytes: Vec<u8>) -> Profile {
    of(&Lines::new(Arc::new(bytes), 0, None))
}

fn of_document(text: String) -> Profile {
    let root = Containers::new().document(Arc::new(text.into_bytes()), 0);
    of(&*root.expect("it opens"))
}

fn of(container: &dyn Container) -> Profile {
    profile(container, &Cancel::new()).expect("it reads")
}

#[test]
fn usual_files_have_the_same_profile() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let fixture = |name: &str| {
        let path = folder.join("../../xtask/tests/fixtures").join(name);
        std::fs::read(path).expect("the fixture is there")
    };
    let list = format!("[{}]", records(2_000, false).join(",\n"));
    let members = records(900, false).into_iter().enumerate();
    let members: Vec<String> = members
        .map(|(at, record)| format!("\"m{at}\":{record}"))
        .collect();
    let profiles = [
        ("events", of_lines(fixture("events.jsonl"))),
        ("orders", of_lines(fixture("orders.jsonl"))),
        ("users", of_lines(fixture("users.jsonl"))),
        ("clickstream", of_lines(fixture("clickstream.jsonl"))),
        (
            "lines",
            of_lines(records(2_000, true).join("\n").into_bytes()),
        ),
        ("list", of_document(list)),
        (
            "object",
            of_document(format!("{{{}}}", members.join(",\n"))),
        ),
    ];
    for (name, profile) in profiles {
        let path = folder.join(format!("tests/profile/{name}.json"));
        let expected = std::fs::read_to_string(&path).expect("the expected profile is there");
        let found = as_json(&profile);
        let mut lines = found.lines().zip(expected.lines()).enumerate();
        if let Some((at, (found, expected))) = lines.find(|(_, (one, other))| one != other) {
            panic!("{name}, line {}: {found}\nand not {expected}", at + 1);
        }
        assert!(found == expected, "{name}: one is longer");
    }
}
