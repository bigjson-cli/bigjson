//! How a caller uses `cond`: compile a condition, test records with it, and
//! analyse a text while it is typed.

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{
    Completion, CompletionKind, Condition, Content, Highlight, MetaField, Reads, Subject, Tested,
    TextSpan, TokenKind, analyze, compile,
};
use bigjson_core::error::{Error, ErrorCode};
use bigjson_core::kind::ContainerKind;
use bigjson_core::path::{FieldPath, FieldStep};
use bigjson_core::profile::{Field, Profile, Scalar, SeenType, SeenValue};
use bigjson_core::truth::Truth;
use bigjson_text::filters;

fn condition(text: &str) -> Condition {
    compile(text).unwrap_or_else(|error| panic!("{text}: {error}"))
}

fn line(text: &str) -> Subject<'_> {
    Subject {
        content: Content::Text(text.as_bytes()),
        number: Some(1),
        key: None,
    }
}

fn key(name: &str) -> FieldStep {
    FieldStep::Key(name.to_owned())
}

fn span(start: usize, end: usize) -> TextSpan {
    TextSpan { start, end }
}

#[test]
fn test_records() {
    let errors = condition(r#"level == "error" or $valid == false"#);
    assert_eq!(errors.test(&line(r#"{"level":"error"}"#)), Truth::True);
    assert_eq!(errors.test(&line(r#"{"level":"info"}"#)), Truth::False);
    assert_eq!(
        errors.test(&line(r#"{"level":"#)),
        Truth::True,
        "a broken record"
    );

    let other = condition(r#"level != "error""#);
    assert_eq!(
        other.test(&line("{}")),
        Truth::True,
        "a missing field differs"
    );
    assert_eq!(
        other.test(&line("oops")),
        Truth::Unknown,
        "a broken record has no fields"
    );
}

#[test]
fn a_test_says_whether_the_text_is_valid() {
    let tested = |text: &str, record: &str| {
        let tested = condition(text).test_within(&line(record), &Cancel::new());
        tested.expect("nothing stops it")
    };
    let (whole, broken) = (r#"{"a":1}"#, r#"{"a":1"#);
    let is = |truth, valid| Tested { truth, valid };
    assert_eq!(tested("a = 1", whole), is(Truth::True, Some(true)));
    assert_eq!(tested("a = 1", broken), is(Truth::Unknown, Some(false)));
    assert_eq!(tested("$bytes > 1", whole), is(Truth::True, None));
    assert_eq!(tested("$bytes > 1", broken), is(Truth::True, None));
}

#[test]
fn stop_a_test() {
    let cancel = Cancel::new();
    let clone = cancel.clone();
    assert!(condition("a").test_within(&line("{}"), &cancel).is_ok());
    clone.cancel();
    let stopped = condition("a").test_within(&line("{}"), &cancel);
    assert!(matches!(stopped, Err(Error::Cancelled)), "{stopped:?}");
}

#[test]
fn test_a_record_that_is_too_large() {
    let subject = Subject {
        content: Content::TooLarge { bytes: 70_000_000 },
        number: Some(7),
        key: None,
    };
    assert_eq!(
        condition("$bytes > 1000 and $line == 7").test(&subject),
        Truth::True
    );
    assert_eq!(condition("$valid == true").test(&subject), Truth::Unknown);
    assert_eq!(
        condition("level == 1 and $line == 8").test(&subject),
        Truth::False
    );
}

#[test]
fn test_a_member_and_an_inserted_record() {
    let member = Subject {
        key: Some("user_7"),
        ..line("{\"age\":3}")
    };
    assert_eq!(
        condition(r#"$key startswith "user_" and age == 3"#).test(&member),
        Truth::True
    );
    assert_eq!(
        condition(r#"$key != "a""#).test(&line("{}")),
        Truth::True,
        "missing in a list"
    );
    let inserted = Subject {
        number: None,
        ..line("{}")
    };
    assert_eq!(condition("$line > 0").test(&inserted), Truth::False);
    assert_eq!(condition("$line != 5").test(&inserted), Truth::True);
}

/// The text of a calculated item is the one that JavaScript writes.
#[test]
fn search_in_calculated_items() {
    let record = line(r#"{"sizes":[1125899906842624.25]}"#);
    let even = condition(r#"any(sizes[*] + 0, "1125899906842624.2")"#);
    assert_eq!(even.test(&record), Truth::True);
    let odd = condition(r#"any(sizes[*] + 0, "1125899906842624.3")"#);
    assert_eq!(odd.test(&record), Truth::False);
}

#[test]
fn say_what_a_condition_reads() {
    let filter = condition(
        r#"any(items, price > 1) and "late" and user.name icontains "ada" and $line > 5"#,
    );
    assert_eq!(
        filter.reads(),
        &Reads {
            fields: vec![
                FieldPath(vec![key("items")]),
                FieldPath(vec![key("items"), FieldStep::Each, key("price")]),
                FieldPath(vec![key("user"), key("name")]),
            ],
            meta: vec![MetaField::Line, MetaField::Raw],
            more: false,
        }
    );
    let text = |text: &str, ignore_case| Highlight::Text {
        text: text.to_owned(),
        ignore_case,
    };
    assert_eq!(
        filter.highlights(),
        [text("late", false), text("ada", true)]
    );
}

#[test]
fn say_what_is_wrong() {
    // The first character takes two UTF-16 units, so `b` is unit 10.
    let error = compile(r#""😀" == a b"#)
        .err()
        .expect("it does not compile");
    assert_eq!(error.code(), ErrorCode::Filter);
    assert_eq!(error.span(), span(10, 11));
    assert_eq!(error.to_string(), r#"Expected "and" or "or" before "b""#);

    let error = compile("a matches /(?=x)/")
        .err()
        .expect("it does not compile");
    assert_eq!(error.code(), ErrorCode::Regex);
    assert_eq!(error.span(), span(10, 17));
    assert_eq!(
        error.to_string(),
        "Look-around such as (?=…) is not supported"
    );
}

#[test]
fn a_hundred_patterns_are_enough() {
    let patterns = |count: usize| {
        let parts: Vec<_> = (0..count).map(|at| format!("a matches /x{at}/")).collect();
        parts.join(" or ")
    };
    assert!(compile(&patterns(100)).is_ok());
    for more in ["", " or a matches /y/ or /(/ or"] {
        let text = patterns(101) + more;
        let error = compile(&text).err().expect("it has too many");
        assert_eq!(error.code(), ErrorCode::Regex);
        assert_eq!(
            error.to_string(),
            filters::too_many_patterns(100).to_string()
        );
        let start = text.find("/x100/").expect("it is there");
        assert_eq!(error.span(), span(start, start + 6));
        let analysis = analyze(&text, 0, ContainerKind::List, None);
        assert_eq!(analysis.error, Some(error));
    }
}

/// How a text is searched depends on its length, and what is found does not.
#[test]
fn a_long_text_is_searched_as_a_short_one() {
    for (pattern, end) in [
        (r"(?-u:\B)|x\w*y", "xéy"),
        (r"(?-u:\B)|x[0-9]*y", "x7y"),
        (r"\w+@\w+\.\w+", " ab@éb.c"),
        (r"\bfoo\w*$", " foou"),
        ("[a-m].{100}[0-9]", &format!("m{}7", "z".repeat(100))),
    ] {
        let matches = condition(&format!("a matches /{pattern}/"));
        for times in [4, 7_000, 350_000] {
            let text = "aé".repeat(times) + "a";
            for (end, truth) in [("", Truth::False), (end, Truth::True)] {
                let record = format!(r#"{{"a":"{text}{end}"}}"#);
                assert_eq!(
                    matches.test(&line(&record)),
                    truth,
                    "{pattern}, {times}, {end}"
                );
            }
        }
    }
}

#[test]
fn skip_records_that_cannot_match() {
    let errors = condition(r#"level == "error" and service.name"#);
    assert!(errors.cannot_match(br#"{"level":"info"}"#));
    assert!(!errors.cannot_match(br#"{"level":"error"}"#), "test it");
}

#[test]
fn analyse_a_text_while_it_is_typed() {
    let level = Field {
        path: FieldPath(vec![key("level")]),
        presence: 0.991,
        types: vec![(SeenType::String, 1.0)],
        values: vec![
            SeenValue {
                value: Scalar::String("info".to_owned()),
                share: 0.75,
            },
            SeenValue {
                value: Scalar::String("error".to_owned()),
                share: 0.031,
            },
        ],
        numbers: None,
        format: None,
    };
    let profile = Profile {
        sampled: 1000,
        fields: vec![level],
        ..Profile::default()
    };
    let ask = |text: &str| {
        analyze(
            text,
            text.encode_utf16().count(),
            ContainerKind::List,
            Some(&profile),
        )
    };

    let start = ask("lev");
    assert_eq!(start.error, None);
    assert_eq!(
        start.completions,
        [Completion {
            label: "level".to_owned(),
            kind: CompletionKind::Field,
            detail: "str · ≈99.1%".to_owned(),
            insert: "level ".to_owned(),
            replace: span(0, 3),
        }]
    );

    let value = ask("level == ");
    let kinds: Vec<_> = value
        .tokens
        .iter()
        .map(|token| (token.kind, token.span))
        .collect();
    assert_eq!(
        kinds,
        [
            (TokenKind::Field, span(0, 5)),
            (TokenKind::Operator, span(6, 8))
        ]
    );
    let error = value.error.expect("a value is needed");
    assert_eq!(
        (error.span(), error.to_string()),
        (span(8, 8), filters::expected_value_after("==").to_string())
    );
    let offers: Vec<_> = value
        .completions
        .iter()
        .map(|offer| (offer.insert.as_str(), offer.detail.as_str(), offer.replace))
        .collect();
    assert_eq!(
        offers,
        [
            ("\"info\"", "≈75%", span(9, 9)),
            ("\"error\"", "≈3.1%", span(9, 9))
        ]
    );

    let blank = ask("  ");
    assert_eq!((blank.tokens, blank.error), (vec![], None));
}

/// A figure of this process in bytes, as Linux counts it.
#[cfg(target_os = "linux")]
fn memory(name: &str) -> usize {
    let status = std::fs::read_to_string("/proc/self/status").expect("Linux has it");
    let line = status.lines().find_map(|line| line.strip_prefix(name));
    let number = line.and_then(|line| line.trim_start_matches(':').split_whitespace().next());
    let kib: usize = number.and_then(|kib| kib.parse().ok()).expect("a number");
    kib * 1024
}

/// The memory of `compile` grows with the length of the text and not faster. The
/// tests beside this one need far less than what is left.
#[cfg(target_os = "linux")]
#[test]
fn nested_paths_need_memory_as_the_text_is_long() {
    // The worst shape that is known, `calls` here, needs about 470. See `compile`.
    const FOR_EACH_BYTE: usize = 550;
    // Each level of `any` starts at the end of the paths around it. They may not
    // be written out at each level: that needs gigabytes here.
    let path = vec!["a"; 1_000].join(".");
    let nested = format!(
        "{}a{}",
        format!("any({path}, ").repeat(190),
        ")".repeat(190)
    );
    // A `Picker` of its own for a few short names, again and again.
    let names: Vec<_> = ('a'..='z').chain('A'..='G').map(String::from).collect();
    let call = format!("any(.,{})", names.join("+"));
    let calls = vec![call; nested.len() / 74].join("||");
    // Memory that the first text gave back can hide some of what the second one
    // needs. To write the paths out needs far more than that.
    for (text, more) in [(calls, false), (nested, true)] {
        let before = memory("VmRSS");
        let compiled = condition(&text);
        let added = memory("VmHWM").saturating_sub(before);
        assert_eq!(compiled.reads().more, more);
        assert!(
            added < FOR_EACH_BYTE * text.len(),
            "{added} bytes for a text of {}",
            text.len()
        );
    }
}
