//! The codes and the texts of errors.

use std::collections::HashSet;
use std::io;
use std::path::PathBuf;

use bigjson_core::error::{Error, ErrorCode};
use bigjson_core::query::{QueryError, TextSpan};
use bigjson_text::{Text, queries};

#[test]
fn every_error_has_its_code_and_its_sentence() {
    let path = || PathBuf::from("data/big.jsonl");
    let cases = [
        (
            Error::NotFound { path: path() },
            "not_found",
            "No file at data/big.jsonl",
        ),
        (
            Error::NoPermission { path: path() },
            "no_permission",
            "You are not allowed to read data/big.jsonl",
        ),
        (
            Error::IsFolder { path: path() },
            "is_folder",
            "data/big.jsonl is a folder",
        ),
        (
            Error::Encoding { found: "UTF-16" },
            "encoding",
            "This file is UTF-16. bigjson reads UTF-8 only.",
        ),
        (
            Error::BadId {
                place: "8421376".to_owned(),
            },
            "bad_id",
            "This record is no longer there",
        ),
        (
            Error::ContainerGone,
            "container_gone",
            "This list is no longer there",
        ),
        (
            Error::TooLarge {
                bytes: 20,
                limit: 16,
            },
            "too_large",
            "This is too large: 20 B. The limit is 16 B.",
        ),
        (
            Error::TooLarge {
                bytes: 3_000_000,
                limit: 1 << 20,
            },
            "too_large",
            "This is too large: 3 MB. The limit is 1 MB.",
        ),
        (
            Error::TooLarge {
                bytes: (1 << 20) + 1,
                limit: 1 << 20,
            },
            "too_large",
            "This is too large: 1,048,577 B. The limit is 1,048,576 B.",
        ),
        (
            Error::Changed,
            "changed",
            "The file changed since it was opened",
        ),
        (Error::Cancelled, "cancelled", "The request was stopped"),
        (
            Error::from(io::Error::other("the disk is gone")),
            "read_failed",
            "The file cannot be read: the disk is gone",
        ),
        (
            Error::Exists {
                path: PathBuf::from("big.jsonl"),
            },
            "exists",
            "big.jsonl exists",
        ),
        (
            Error::NoSpace { path: path() },
            "no_space",
            "There is not enough space for data/big.jsonl",
        ),
        (
            Error::Write {
                path: path(),
                reason: io::Error::other("the disk is gone"),
            },
            "write_failed",
            "data/big.jsonl cannot be written: the disk is gone",
        ),
        (
            Error::TooLittleSpace {
                needed: 10_737_418_240,
                free: 1_500_000,
            },
            "no_space",
            "Saving needs about 10.7 GB, and 1.5 MB are free",
        ),
        (
            Error::TooLittleSpace {
                needed: 3_000_001,
                free: 3_000_000,
            },
            "no_space",
            "Saving needs about 3,000,001 B, and 3,000,000 B are free",
        ),
        (
            Error::CannotReplace {
                reason: Text::data("This file has more than one name. Use Save as."),
            },
            "cannot_replace",
            "This file has more than one name. Use Save as.",
        ),
        (
            Error::Locked,
            "locked",
            "Another program has this file open",
        ),
        (
            Error::IndexRefused {
                reason: Text::data("The index on level would save too little."),
            },
            "index_refused",
            "The index on level would save too little.",
        ),
        (
            Error::Fault,
            "internal",
            "Something went wrong inside bigjson. Try again.",
        ),
    ];
    for (error, code, sentence) in cases {
        assert_eq!(error.code().as_str(), code);
        assert_eq!(error.to_string(), sentence);
    }
}

#[test]
fn the_codes_of_a_condition_are_spelled_as_in_the_spec() {
    assert_eq!(ErrorCode::Filter.as_str(), "filter");
    assert_eq!(ErrorCode::Regex.as_str(), "regex");
}

#[test]
fn the_code_of_a_query_is_spelled_as_in_the_spec() {
    assert_eq!(ErrorCode::Query.as_str(), "query");
    assert_eq!(ErrorCode::ALL.len(), 20);
}

#[test]
fn the_error_of_a_query_is_its_message() {
    for span in [None, Some(TextSpan { start: 18, end: 19 })] {
        let message = queries::unknown_name("x");
        let error = QueryError { message, span };
        assert_eq!(error.to_string(), queries::unknown_name("x").as_str());
        assert_eq!(error.code(), ErrorCode::Query);
    }
}

#[test]
fn every_code_is_in_the_table() {
    let codes = ErrorCode::ALL.map(ErrorCode::as_str);
    assert_eq!(codes.len(), 20);
    for code in ["cannot_replace", "locked"] {
        assert!(codes.contains(&code), "{code}");
    }
}

#[test]
fn all_codes_are_listed_in_order_and_spelled_differently() {
    for (at, code) in ErrorCode::ALL.into_iter().enumerate() {
        assert_eq!(code as usize, at, "{code:?}");
    }
    assert_eq!(ErrorCode::ALL.last(), Some(&ErrorCode::Internal));
    let spellings: HashSet<_> = ErrorCode::ALL.map(ErrorCode::as_str).into_iter().collect();
    assert_eq!(spellings.len(), ErrorCode::ALL.len());
}

#[test]
fn errors_can_be_sent_to_another_thread() {
    fn sendable<T: Send + Sync + 'static>() {}
    sendable::<Error>();
}
