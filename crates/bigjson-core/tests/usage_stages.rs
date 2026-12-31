//! How a caller works with stages: a chain of conditions as one, and as one text.

use bigjson_core::cond::{ChainError, Condition, Content, Link, Subject};
use bigjson_core::cond::{compile, compile_chain, joined_text};
use bigjson_core::error::ErrorCode;

const RECORDS: [&str; 5] = [
    r#"{"level":"error","service":"pay"}"#,
    r#"{"level":"error","service":"auth"}"#,
    r#"{"level":"info"}"#,
    r#"{"level":"error","service":"#,
    "",
];

/// The places of the records that match.
fn matches(condition: &Condition) -> Vec<usize> {
    let is_match = |at: &usize| {
        let subject = Subject {
            content: Content::Text(RECORDS[*at].as_bytes()),
            number: Some(*at as u64 + 1),
            key: None,
        };
        condition.test(&subject).is_true()
    };
    (0..RECORDS.len()).filter(is_match).collect()
}

#[test]
fn sort_records_by_stages() {
    let stage = |text, is_rest| Link {
        text,
        is_rest,
        is_search: false,
        search_in: None,
    };
    let errors = stage(r#"level == "error""#, false);
    let pay = r#"service == "pay""#;
    for (chain, expected, text) in [
        (&[errors][..], &[0, 1][..], r#"level == "error""#),
        (
            &[errors, stage(pay, false)],
            &[0],
            r#"(level == "error") and (service == "pay")"#,
        ),
        (
            &[errors, stage(pay, true)],
            &[1],
            r#"(level == "error") and (not (service == "pay") or $valid == false or $bytes > 67108864)"#,
        ),
        // The rest has the broken records too.
        (
            &[stage(r#"level == "error""#, true)],
            &[2, 3, 4],
            r#"(not (level == "error") or $valid == false or $bytes > 67108864)"#,
        ),
    ] {
        let condition = compile_chain(chain).expect("it compiles");
        assert_eq!(matches(&condition), expected, "{chain:?}");
        let copy = joined_text(chain).expect("it compiles");
        assert_eq!(copy, text);
        assert_eq!(matches(&compile(&copy).expect("it compiles")), expected);
    }
}

#[test]
fn an_error_names_its_stage() {
    let link = |text| Link {
        text,
        is_rest: false,
        is_search: false,
        search_in: None,
    };
    let chain = [link("a == 1"), link("b ==")];
    let ChainError { link, error } = joined_text(&chain).expect_err("it does not compile");
    assert_eq!((link, error.code()), (1, ErrorCode::Filter));
    assert_eq!(error.span().start, 4);
}
