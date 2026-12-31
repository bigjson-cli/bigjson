//! `conditions`: a chain of conditions against its links and against its copy as one text, and
//! each condition against the same one inside of a query.
//!
//! The input is the texts of the links, split at byte 0. A link that begins with `!` is a
//! rest.

use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{
    ChainError, Condition, ConditionError, Content, Link, Subject, analyze, compile, compile_chain,
    joined_text,
};
use bigjson_core::kind::ContainerKind;
use bigjson_core::limits::{QUERY_PATTERNS_MAX, TESTED_RECORD_MAX_BYTES};
use bigjson_core::pass::Candidate;
use bigjson_core::query::{self, Outputs};
use bigjson_core::save::{Made, Maker};
use bigjson_core::scan::validate;
use bigjson_core::table::{Form, Format, Missing};
use bigjson_text::filters;

/// The regular expressions of a condition, and of a chain (Conditions reference, 14.6).
const PATTERNS_MAX: u64 = 100;

/// A sentence of the oracle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conditions {
    /// The error of `analyze` is that of `compile`.
    Analyze,
    /// `cannot_match` never holds for a match.
    CannotMatch,
    /// A chain equals its links one by one.
    Links,
    /// A chain equals its joined text.
    Joined,
    /// A chain of links that all compile is refused only for too many regular
    /// expressions, and only when its links can hold them.
    Refused,
    /// A chain with a link that does not compile is refused at that link.
    Broken,
    /// A query reads what the filter bar reads.
    Query,
    /// And keeps the same records.
    Step,
}

/// The eight records: valid, broken, empty, not UTF-8, too large.
const RECORDS: [Subject<'static>; 8] = [
    record(
        br#"{"a":1,"b":"x","c":[1,2,3],"level":"error","msg":"timeout out","items":[{"price":2,"qty":3}],"when":"2026-12-15T08:00:00Z","p":"{\"a\":[1,{\"b\":2}]}"}"#,
        Some(1),
        None,
    ),
    record(
        br#"{"a":"ab","b":null,"c":{"d":true},"level":"warn","msg":"x\u0061y","n":-2.5,"items":[],"a b":"2026-12-14"}"#,
        Some(2),
        Some("k"),
    ),
    record(br#""error""#, Some(3), None),
    record(br#"[1,"a",true,false,null,{}]"#, None, Some("a")),
    record(br#"{"a":1,"b":"#, Some(5), None),
    record(b"", Some(6), None),
    record(b"{\"a\":1,\"b\":\"\xff\",\"level\":\"error\"}", Some(7), None),
    Subject {
        content: Content::TooLarge {
            bytes: TESTED_RECORD_MAX_BYTES + 1,
        },
        number: Some(8),
        key: Some("large"),
    },
];

const fn record(
    text: &'static [u8],
    number: Option<u64>,
    key: Option<&'static str>,
) -> Subject<'static> {
    Subject {
        content: Content::Text(text),
        number,
        key,
    }
}

pub fn conditions(data: &[u8]) {
    conditions_with(data, None);
}

pub fn conditions_with(data: &[u8], fault: Option<Conditions>) {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let links: Vec<Link<'_>> = text
        .split('\0')
        .map(|text| match text.strip_prefix('!') {
            Some(text) => Link {
                text,
                is_rest: true,
                is_search: false,
                search_in: None,
            },
            None => Link {
                text,
                is_rest: false,
                is_search: false,
                search_in: None,
            },
        })
        .collect();

    let alone: Vec<_> = links.iter().map(|link| one(link.text, fault)).collect();
    let mut chain = compile_chain(&links);
    if let Some(first) = alone.iter().position(Result::is_err) {
        let refused = chain.err().filter(|_| fault != Some(Conditions::Broken));
        let is_at_it = refused.as_ref().is_some_and(|refused| {
            // The limit of the whole chain can be met before that link, or in it.
            (refused.link == first && alone[first].as_ref().err() == Some(&refused.error))
                || (refused.link <= first && is_of_too_many_patterns(text, &refused.error))
        });
        assert!(
            is_at_it,
            "a chain with a broken link is refused at it: link {first}, {refused:?}"
        );
        return;
    }
    let alone: Vec<_> = alone.into_iter().flatten().collect();
    if fault == Some(Conditions::Refused) {
        let deep = compile(&"(".repeat(1000)).err().expect("it is too deep");
        chain = Err(ChainError {
            link: 0,
            error: deep,
        });
    }
    let chain = match chain {
        Ok(chain) => chain,
        Err(refused) => {
            assert!(
                is_of_too_many_patterns(text, &refused.error),
                "sound links are refused only for their regular expressions: {refused:?}"
            );
            return;
        }
    };
    cannot_match(&chain, fault);

    let joined = joined_text(&links).expect("a chain is its joined text: it has no text");
    let joined = match compile(&joined) {
        Ok(joined) => Some(joined),
        Err(error) => {
            assert!(
                is_a_limit_of_one_text(&error),
                "a chain is its joined text: {error:?} in {joined:?}"
            );
            None
        }
    };

    for subject in &RECORDS {
        let whole = chain.test(subject).is_true();
        let mut by_links = links
            .iter()
            .zip(&alone)
            .all(|(link, condition)| condition.test(subject).is_true() != link.is_rest);
        by_links ^= fault == Some(Conditions::Links);
        assert_eq!(whole, by_links, "a chain is its links: {subject:?}");
        if let Some(joined) = &joined {
            let as_text = joined.test(subject).is_true() != (fault == Some(Conditions::Joined));
            assert_eq!(whole, as_text, "a chain is its joined text: {subject:?}");
        }
    }
}

/// Compiles and analyses one link.
fn one(text: &str, fault: Option<Conditions>) -> Result<Condition, ConditionError> {
    let compiled = compile(text);
    let cursor = text.encode_utf16().count() / 2;
    let mut error = analyze(text, cursor, ContainerKind::List, None).error;
    if fault == Some(Conditions::Analyze) {
        error = match error {
            Some(_) => None,
            None => compile("(").err(),
        };
    }
    // A text of white space alone has no error for the editor.
    if !text.chars().all(is_space) {
        let expected = compiled.as_ref().err();
        assert_eq!(
            error.as_ref(),
            expected,
            "analyze has the error of compile: {text:?}"
        );
    }
    if let Ok(condition) = &compiled {
        cannot_match(condition, fault);
        in_a_query(text, condition, fault);
    }
    compiled
}

/// What a filter says in the filter bar, it says in `$.filter(…)`.
fn in_a_query(text: &str, condition: &Condition, fault: Option<Conditions>) {
    // Only a query has this limit, and a regular expression stands between two `/`.
    if text.matches('/').count() > 2 * QUERY_PATTERNS_MAX {
        return;
    }
    let read = query::compile(&format!("$.filter({text})"))
        .ok()
        .filter(|_| fault != Some(Conditions::Query));
    let read = read.unwrap_or_else(|| panic!("a query reads what the filter bar reads: {text:?}"));
    let form = Form::new(Format::Jsonl, Missing::Omit, Vec::new());
    let outputs = Outputs::new(Arc::new(read), form);
    for subject in &RECORDS {
        let Content::Text(record) = subject.content else {
            continue;
        };
        if validate(record).is_err() {
            continue;
        }
        let candidate = Candidate {
            text: Some(record),
            bytes: record.len() as u64,
            number: subject.number,
            key: subject.key,
        };
        let mut out = Vec::new();
        let made = outputs.make(&candidate, &mut out, &Cancel::new());
        // Only a query has a limit of work.
        if !matches!(made, Ok(Made::Outputs(_))) {
            continue;
        }
        let is_kept = condition.test(subject).is_true() != (fault == Some(Conditions::Step));
        assert_eq!(
            is_kept,
            !out.is_empty(),
            "a query keeps the same records: {text:?} on {subject:?}"
        );
    }
}

fn cannot_match(condition: &Condition, fault: Option<Conditions>) {
    for subject in &RECORDS {
        let Content::Text(text) = subject.content else {
            continue;
        };
        if condition.test(subject).is_true() {
            let cannot = condition.cannot_match(text) || fault == Some(Conditions::CannotMatch);
            assert!(!cannot, "cannot_match holds for no match: {subject:?}");
        }
    }
}

/// Whether a chain was refused for the limit of its regular expressions, rightly: a
/// regular expression stands between two `/`.
fn is_of_too_many_patterns(text: &str, error: &ConditionError) -> bool {
    error.to_string() == filters::too_many_stage_patterns(PATTERNS_MAX).as_str()
        && text.matches('/').count() > 200
}

/// Whether a joined text was refused for a limit that the links of its chain keep, each
/// alone. The dictionary has the words, so that they can change.
fn is_a_limit_of_one_text(error: &ConditionError) -> bool {
    let message = error.to_string();
    message == filters::NESTED_TOO_DEEPLY.as_str()
        || message == filters::too_many_patterns(PATTERNS_MAX).as_str()
}

/// White space as the language has it (Conditions reference, section 2).
fn is_space(character: char) -> bool {
    matches!(character,
        '\t'..='\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}'
        | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}
