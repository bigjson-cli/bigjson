//! What a filter says in the filter bar, it says in a query (Conditions reference, 17.1): the
//! cases of the reference and random conditions, in both places.
//!
//! The rules of 17.1 are written here from the reference, and not taken from the code.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{
    Completion, Content, STACK_BYTES, Subject, TextSpan, Token, TokenKind, analyze, compile,
};
use bigjson_core::doc::Containers;
use bigjson_core::kind::ContainerKind;
use bigjson_core::pass::Candidate;
use bigjson_core::profile::{Profile, profile};
use bigjson_core::query::{self, Outputs};
use bigjson_core::save::{Made, Maker};
use bigjson_core::scan::validate;
use bigjson_core::table::{Form, Format, Missing};
use proptest::prelude::*;
use serde_json::Value;

#[path = "../src/cond/plain.rs"]
#[allow(dead_code, reason = "the tests of conditions use all of it")]
mod plain_conditions;

use plain_conditions::{LINE, samples};

/// Why a case is not run inside of a query.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeftOut {
    /// The record is not valid JSON. The query skips it.
    Broken,
    /// Its `(` and `)` do not close one another.
    Open,
    /// It begins as `r => …` does.
    OldForm,
}

struct Case {
    condition: String,
    record: String,
    expect: Value,
}

fn cases() -> Vec<Case> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conditions/cases.json");
    let text = fs::read_to_string(path).expect("the file is there");
    let cases: Vec<Value> = serde_json::from_str(&text).expect("an array");
    let case = |case: &Value| {
        let text = |name: &str| case[name].as_str().expect("a text").to_owned();
        Case {
            condition: text("condition"),
            record: text("record"),
            expect: case["expect"].clone(),
        }
    };
    cases.iter().map(case).collect()
}

/// Runs a test on a thread with the stack that a query needs.
fn with_a_stack(test: impl FnOnce() + Send) {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(STACK_BYTES);
        let thread = thread.spawn_scoped(scope, test).expect("a thread");
        if let Err(panic) = thread.join() {
            std::panic::resume_unwind(panic);
        }
    });
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The text of a place in UTF-16 units.
fn part(text: &str, span: TextSpan) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    String::from_utf16_lossy(&units[span.start..span.end])
}

/// The tokens of section 2, each with its text.
fn tokens(condition: &str) -> Vec<(TokenKind, String)> {
    let tokens = analyze(condition, 0, ContainerKind::List, None).tokens;
    let tokens = tokens.iter();
    tokens
        .map(|token| (token.kind, part(condition, token.span)))
        .collect()
}

/// Whether each `)` has its `(`, and whether each `(` has its `)`.
fn closes(condition: &str) -> (bool, bool) {
    let mut open = 0;
    for (kind, text) in tokens(condition) {
        match (kind, text.as_str()) {
            (TokenKind::Punctuation, "(") => open += 1,
            (TokenKind::Punctuation, ")") if open == 0 => return (false, false),
            (TokenKind::Punctuation, ")") => open -= 1,
            _ => {}
        }
    }
    (true, open == 0)
}

/// Whether a text begins as the old form does: a word, or words in `( )`, and `=>`.
fn is_old_form(condition: &str) -> bool {
    let Some((names, _)) = condition.split_once("=>") else {
        return false;
    };
    let names = names.trim();
    let inside = names.strip_prefix('(').and_then(|it| it.strip_suffix(')'));
    let is_word = |name: &str| {
        let mut signs = name.trim().chars();
        signs
            .next()
            .is_some_and(|it| it.is_alphabetic() || it == '_')
            && signs.all(|it| it.is_alphanumeric() || it == '_')
    };
    inside.map_or_else(|| is_word(names), |names| names.split(',').all(is_word))
}

fn left_out(case: &Case) -> Option<LeftOut> {
    if is_old_form(&case.condition) {
        Some(LeftOut::OldForm)
    } else if closes(&case.condition) != (true, true) {
        Some(LeftOut::Open)
    } else if validate(case.record.as_bytes()).is_err() {
        // What cannot be read is refused in the same way on every record.
        (case.expect != "error").then_some(LeftOut::Broken)
    } else {
        None
    }
}

fn made(text: &str, record: &str, number: u64) -> Result<String, Made> {
    let read = query::compile(text).unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let form = Form::new(Format::Jsonl, Missing::Omit, Vec::new());
    let candidate = Candidate {
        text: Some(record.as_bytes()),
        bytes: record.len() as u64,
        number: Some(number),
        key: None,
    };
    let mut out = Vec::new();
    let made = Outputs::new(Arc::new(read), form).make(&candidate, &mut out, &Cancel::new());
    match made.expect("nothing stops it") {
        Made::Outputs(_) => Ok(String::from_utf8(out).expect("UTF-8")),
        other => Err(other),
    }
}

/// JSON without the white space outside of its texts.
fn compact(json: &str) -> String {
    let (mut is_text, mut is_escape) = (false, false);
    let mut signs = json.to_owned();
    signs.retain(|sign| {
        let stays = is_text || !sign.is_ascii_whitespace();
        if is_text {
            is_text = is_escape || sign != '"';
            is_escape = !is_escape && sign == '\\';
        } else {
            is_text = sign == '"';
        }
        stays
    });
    signs
}

/// The error of a condition, as it is in the query `before` + the condition + `behind`.
fn moved_error(condition: &str, before: &str, behind: &str) -> (String, Option<TextSpan>) {
    let error = compile(condition).err().expect("it is wrong");
    let (message, span) = (error.to_string(), error.span());
    let (by, length) = (units(before), units(condition));
    let (mut start, mut end) = (span.start + by, span.end + by);
    if span.start == span.end {
        (start, end) = (length + by, length + by + 1);
    }
    if message.starts_with("Missing closing") {
        end = length + by + units(behind);
    }
    (message, Some(TextSpan { start, end }))
}

/// The places in which a condition can stand.
const PLACES: &[(&str, &str)] = &[
    ("$.filter(", ")"),
    ("$.map(zz => zz).filter(", ")"),
    ("$.map(zz => [zz].filter(", "))"),
    ("$.map(zz => ({\"é😀\": [zz]?.some(", ")}))"),
    ("$.filter(true).flatMap(zz => [zz].every(", ").a)"),
    ("$.map(zz => [zz].find(", "))"),
];

/// The cases that no query can hold, with the reason. One too many fails the test, as one too
/// few does.
const LEFT_OUT: &[(&str, LeftOut)] = &[
    ("$valid == false", LeftOut::Broken),
    ("\"err\"", LeftOut::Broken),
    (
        "$raw matches /lev/ and $bytes == 13 and $line == 1",
        LeftOut::Broken,
    ),
    ("level == \"error\"", LeftOut::Broken),
    ("level != \"error\"", LeftOut::Broken),
    ("not (level == \"error\")", LeftOut::Broken),
    ("missing(level)", LeftOut::Broken),
    ("level or $valid == false", LeftOut::Broken),
    ("level or $valid", LeftOut::Broken),
    ("level and $valid == false", LeftOut::Broken),
    ("not (level and $valid)", LeftOut::Broken),
    ("not (level and $valid == false)", LeftOut::Broken),
    ("level or not level", LeftOut::Broken),
    ("$line == level", LeftOut::Broken),
    ("not any(tags, \"x\")", LeftOut::Broken),
    ("not \"timeout\"", LeftOut::Broken),
    ("(a == 1", LeftOut::Open),
    ("a == 1)", LeftOut::Open),
    ("$line % 2 == 1", LeftOut::Broken),
    ("not (a + 1 == 2)", LeftOut::Broken),
    ("not ($record.level == \"error\")", LeftOut::Broken),
    ("$record is object or $valid == false", LeftOut::Broken),
    ("not (sum(items, qty) == 1)", LeftOut::Broken),
    ("missing(json($raw).level)", LeftOut::Broken),
    ("missing(json(level).a)", LeftOut::Broken),
    ("r => r.a == 1", LeftOut::OldForm),
];

#[test]
fn every_case_says_the_same_in_a_query() {
    with_a_stack(|| {
        let mut wrong = Vec::new();
        let mut left = Vec::new();
        let mut counts = (0, 0, 0);
        for case in cases() {
            let condition = case.condition.as_str();
            let why = left_out(&case);
            if let Some(why) = why {
                left.push((condition.to_owned(), why));
            }
            let text = format!("$.filter({condition})");
            if why == Some(LeftOut::Broken) {
                assert_eq!(
                    made(&text, &case.record, 1),
                    Err(Made::Broken),
                    "{condition}"
                );
            }
            if why.is_some() {
                continue;
            }
            if case.expect == "error" {
                // White space at the end is a part of the condition.
                for condition in [condition, &format!("{condition}  ")] {
                    for (before, behind) in PLACES {
                        let text = format!("{before}{condition}{behind}");
                        let found = query::compile(&text).map(|_| ());
                        let found = found.map_err(|error| (error.message.to_string(), error.span));
                        let expected = Err(moved_error(condition, before, behind));
                        // A method has both names: they are those of its item.
                        let is_place = before.contains("[zz]")
                            && ["$index", "$name"]
                                .iter()
                                .any(|name| condition.contains(name));
                        if found != expected && !is_place {
                            wrong.push(format!("{text}: {found:?}, and not {expected:?}"));
                        }
                    }
                }
                counts.0 += 1;
                continue;
            }
            let (keeps, nothing) = (compact(&case.record) + "\n", String::new());
            let expected = if case.expect == true {
                counts.1 += 1;
                &keeps
            } else {
                counts.2 += 1;
                &nothing
            };
            let found = made(&text, &case.record, 1);
            if found.as_ref() != Ok(expected) {
                wrong.push(format!("{text} on {}: {found:?}", case.record));
            }
        }
        assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
        let expected: Vec<_> = LEFT_OUT
            .iter()
            .map(|(text, why)| ((*text).to_owned(), *why))
            .collect();
        assert_eq!(left, expected, "{counts:?}");
    });
}

/// What the profile knows of all records of the cases together, so that many fields fit.
fn known(cases: &[Case]) -> Profile {
    let records: Vec<_> = cases
        .iter()
        .filter(|case| case.record.starts_with('{'))
        .filter(|case| validate(case.record.as_bytes()).is_ok())
        .map(|case| case.record.as_str())
        .collect();
    let document = Arc::new(format!("[{}]", records.join(",")).into_bytes());
    let list = Containers::new().document(document, 0).expect("it opens");
    profile(&*list, &Cancel::new()).expect("it reads")
}

/// The most offers of a query (Queries reference, 15). Conditions have no such limit.
const OFFERS_MAX: usize = 100;

fn moved_offers(offers: Vec<Completion>, by: usize) -> Vec<Completion> {
    let move_one = |mut offer: Completion| {
        offer.replace.start += by;
        offer.replace.end += by;
        offer
    };
    offers.into_iter().take(OFFERS_MAX).map(move_one).collect()
}

#[test]
fn every_case_has_the_same_colours_and_offers_in_a_query() {
    with_a_stack(|| {
        let cases = cases();
        let known = known(&cases);
        let mut wrong = Vec::new();
        let (mut offered, mut many) = (0, 0);
        for case in &cases {
            let condition = case.condition.as_str();
            let length = units(condition);
            let text = format!("$.filter({condition})");
            let is_whole = closes(condition).0;
            if is_whole && !is_old_form(condition) {
                let end = length + 9;
                let expected: Vec<Token> = analyze(condition, 0, ContainerKind::List, None)
                    .tokens
                    .into_iter()
                    .map(|token| {
                        // What is not closed takes the `)` of the query with it.
                        let is_open = token.kind == TokenKind::Error
                            && part(condition, token.span).starts_with(['"', '\'', '/'])
                            && compile(condition).is_err_and(|error| {
                                error.to_string().starts_with("Missing closing")
                                    && error.span() == token.span
                            });
                        Token {
                            kind: token.kind,
                            span: TextSpan {
                                start: token.span.start + 9,
                                end: if is_open { end + 1 } else { token.span.end + 9 },
                            },
                        }
                    })
                    .collect();
                let found = query::analyze(&text, 0, ContainerKind::List, false, None).tokens;
                let found: Vec<Token> = found
                    .into_iter()
                    .filter(|token| token.span.start >= 9 && token.span.start < end)
                    .collect();
                if found != expected {
                    wrong.push(format!("{text}: {found:?}, and not {expected:?}"));
                }
            }
            for cursor in 0..=length {
                let before: Vec<u16> = condition.encode_utf16().take(cursor).collect();
                // A `)` of its own ends the condition there.
                if !closes(&String::from_utf16_lossy(&before)).0 {
                    continue;
                }
                for container in [ContainerKind::List, ContainerKind::Object] {
                    let alone = analyze(condition, cursor, container, Some(&known)).completions;
                    let within = query::analyze(&text, cursor + 9, container, false, Some(&known));
                    let expected = moved_offers(alone, 9);
                    offered += usize::from(!expected.is_empty());
                    many += usize::from(expected.len() == OFFERS_MAX);
                    if within.completions != expected {
                        let labels = |offers: &[Completion]| {
                            let offers = offers.iter().take(12);
                            offers.map(|it| format!("{it:?}")).collect::<Vec<_>>()
                        };
                        wrong.push(format!(
                            "{condition} at {cursor}: {:#?}, and not {:#?}",
                            labels(&within.completions),
                            labels(&expected)
                        ));
                    }
                }
            }
        }
        wrong.truncate(20);
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        assert!(offered > 5_000, "{offered}");
        assert!(many < offered / 2, "{many}");
    });
}

/// Whether a condition is true for a record, in the filter bar.
fn is_kept(condition: &str, record: &str) -> bool {
    let condition = compile(condition).unwrap_or_else(|error| panic!("{condition}: {error:?}"));
    let subject = Subject {
        content: Content::Text(record.as_bytes()),
        number: Some(LINE),
        key: None,
    };
    condition.test(&subject).is_true()
}

/// What stands behind a condition, so that an item is asked for its place too.
const ENDS: &[&str] = &[
    "",
    " and $index > 0",
    " or $index == 1",
    " and $name != \"a\"",
    " or . == $record.of",
];

/// `PROPTEST_CASES`, or a number that takes a few seconds in a debug build.
fn count_of_cases() -> u32 {
    let cases = std::env::var("PROPTEST_CASES").ok();
    cases.and_then(|cases| cases.parse().ok()).unwrap_or(300)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(count_of_cases()))]

    /// The methods of a list and the functions of a condition go over the same items.
    #[test]
    fn some_every_find_and_filter_say_what_any_all_and_count_say(
        asked in samples(),
        others in prop::collection::vec(samples(), 0..3),
        end in prop::sample::select(ENDS),
    ) {
        let items: Vec<_> = [&asked].into_iter().chain(&others)
            .map(|sample| sample.record.as_str())
            .filter(|record| validate(record.as_bytes()).is_ok())
            .collect();
        let condition = format!("({}){end}", asked.condition);
        let record = format!("{{\"of\": 1, \"l\": [{}]}}", items.join(", "));
        let any = is_kept(&format!("any(l, {condition})"), &record);
        let all = is_kept(&format!("all(l, {condition})"), &record);
        let first = (0..items.len())
            .find(|at| is_kept(&format!("any(l, $index == {at} and ({condition}))"), &record));
        let count = (0..=items.len())
            .find(|count| is_kept(&format!("count(l, {condition}) == {count}"), &record));
        let first = first.map_or_else(|| "null".to_owned(), |at| compact(items[at]));
        let query = format!(
            "$.map(zz => [zz.l.some({condition}), zz.l.every({condition}), \
             zz.l.filter({condition}).length, zz.l.find({condition})])"
        );
        let expected = format!("[{any},{all},{},{first}]\n", count.expect("it is one of them"));
        prop_assert_eq!(made(&query, &record, LINE), Ok(expected), "{} on {}", condition, record);
    }
}
