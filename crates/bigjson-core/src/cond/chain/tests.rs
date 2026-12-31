use bigjson_text::filters;

use super::*;
use crate::cond::columns::chunks::TestChunk;
use crate::cond::{Content, Highlight, MetaField, Subject, compile};
use crate::growth::assert_grows_with_its_size;
use crate::limits::TESTED_RECORD_MAX_BYTES;
use crate::truth::Truth;

fn link(text: &str) -> Link<'_> {
    Link {
        text,
        is_rest: false,
        is_search: false,
        search_in: None,
    }
}

fn rest(text: &str) -> Link<'_> {
    Link {
        text,
        is_rest: true,
        is_search: false,
        search_in: None,
    }
}

fn chain(links: &[Link<'_>]) -> Condition {
    compile_chain(links).unwrap_or_else(|error| panic!("{links:?}: {error}"))
}

fn refused(links: &[Link<'_>]) -> ChainError {
    compile_chain(links).err().expect("it does not compile")
}

/// Valid, broken, not UTF-8 and empty records, and the last one is too large to test.
fn records() -> Vec<Subject<'static>> {
    let texts: [&[u8]; 10] = [
        br#"{"a":1,"b":1,"level":"error"}"#,
        br#"{"a":1,"b":2,"level":"info","msg":"timeout"}"#,
        br#"{"a":2,"b":1}"#,
        br#"{"a":null,"tags":["x","y"]}"#,
        br#"{"a":1,"b":"#,
        b"panic: timeout",
        b"{\"a\":\"\xff\"}",
        b"[1,2]",
        b"5",
        b"",
    ];
    let texts = texts.into_iter().map(Content::Text);
    let too_large = Content::TooLarge {
        bytes: TESTED_RECORD_MAX_BYTES + 1,
    };
    let contents = texts.chain([too_large]).enumerate();
    contents
        .map(|(at, content)| Subject {
            content,
            number: Some(at as u64 + 1),
            key: None,
        })
        .collect()
}

const TEXTS: [&str; 20] = [
    "a == 1",
    "b == 1",
    "a != 1",
    "not (a == 1)",
    "missing(b)",
    "level == \"error\"",
    "level in [\"error\", \"info\"]",
    "msg contains \"time\"",
    "msg icontains \"TIME\"",
    "\"timeout\"",
    "/pan+ic/i",
    "not \"timeout\"",
    "$valid",
    "$valid == false",
    "$line > 5",
    "$bytes > 20",
    "any(tags, . == \"x\")",
    "level == \"error\" or \"panic\"",
    "a == 1 and (b == 1 or $line < 3)",
    ". is object",
];

#[test]
fn one_link_is_a_filter() {
    for text in TEXTS {
        let alone = compile(text).expect("it compiles");
        let chain = chain(&[link(text)]);
        assert_eq!(chain.reads(), alone.reads(), "{text}");
        assert_eq!(chain.highlights(), alone.highlights(), "{text}");
        for subject in records() {
            let expected = alone.test(&subject);
            assert_eq!(chain.test(&subject), expected, "{text} on {subject:?}");
            if let Content::Text(record) = subject.content {
                assert_eq!(chain.cannot_match(record), alone.cannot_match(record));
            }
        }
    }
}

/// The records of a chain are those that every link alone lets through.
#[test]
fn a_chain_is_its_links_one_by_one() {
    let links: Vec<_> = TEXTS
        .into_iter()
        .flat_map(|it| [link(it), rest(it)])
        .collect();
    let records = records();
    // Bit `n`: the link lets record `n` through.
    let lets_through = links.iter().map(|link| {
        let alone = compile(link.text).expect("it compiles");
        let records = records.iter().enumerate();
        let through = records.filter(|(_, subject)| alone.test(subject).is_true() != link.is_rest);
        through.fold(0_u32, |bits, (at, _)| bits | 1 << at)
    });
    let lets_through: Vec<_> = lets_through.collect();
    let check = |places: &[usize]| {
        let of: Vec<_> = places.iter().map(|&at| links[at]).collect();
        let condition = chain(&of);
        let through = places.iter().map(|&at| lets_through[at]);
        let through = through.fold(u32::MAX, |all, one| all & one);
        for (at, subject) in records.iter().enumerate() {
            let is_match = condition.test(subject) == Truth::True;
            assert_eq!(is_match, through >> at & 1 == 1, "{of:?} on {subject:?}");
            if let Content::Text(record) = subject.content {
                assert!(!(is_match && condition.cannot_match(record)), "{of:?}");
            }
        }
    };
    for a in 0..links.len() {
        check(&[a]);
        for b in 0..links.len() {
            check(&[a, b]);
            check(&[a, b, (a * 7 + b * 3) % links.len()]);
        }
    }
}

/// On columns, too. The property is in a test of its own.
#[test]
fn a_chain_is_answered_from_columns() {
    let texts = [r#"{"a":1,"b":2}"#, r#"{"a":1,"b":1}"#, r#"{"a":"#, "{}"];
    let chunk = TestChunk::of(&texts, "a b");
    for (links, matches) in [
        (&[link("a == 1"), rest("b == 1")][..], 0b0001),
        (&[rest("a == 2"), rest("b == 1")], 0b1101),
        (&[rest("a == 1"), link("$valid")], 0b1000),
    ] {
        let condition = chain(links);
        let decided = chunk.decide(&condition).expect("an index serves it");
        let decided = decided.expect("nothing stops it");
        assert_eq!(chunk.first_mistake(&condition, &decided), None, "{links:?}");
        assert_eq!(
            (&*decided.matches, &*decided.open),
            (&[matches][..], &[0][..])
        );
    }
}

#[test]
fn an_error_stays_in_its_link() {
    let error = refused(&[
        link("a == 1"),
        link("é \u{1f600} =="),
        link("a matches /(?=b)/"),
    ]);
    let alone = compile("é \u{1f600} ==").err();
    assert_eq!((error.link, Some(error.error)), (1, alone));

    let error = refused(&[link("a == 1"), rest("b == 1"), link("a matches /(?=b)/")]);
    assert_eq!(error.link, 2);
    assert_eq!(error.error.span(), TextSpan { start: 10, end: 17 });
    assert!(matches!(error.error, ConditionError::Pattern { .. }));
    assert_eq!(error.to_string(), error.error.to_string());

    for (links, place) in [(&[][..], 0), (&[link("a"), link(" ")], 1)] {
        let error = refused(links);
        assert_eq!((error.link, Some(error.error)), (place, compile("").err()));
    }
}

#[test]
fn patterns_count_in_the_whole_chain() {
    let patterns = |count: usize| vec!["/a/"; count].join(" or ");
    let (sixty, forty) = (patterns(60), patterns(40));
    chain(&[link(&sixty), rest(&forty)]);
    chain(&[link(&sixty), link("a == 1"), link(&forty)]);

    // Before it are 40 times 7 letters, and one more that needs two units.
    let more = format!("\u{1f600} or {}", patterns(41));
    let more = more.replacen('\u{1f600}', "\"\u{1f600}\"", 1);
    let error = refused(&[link(&sixty), link(&more)]);
    let start = 4 + 4 + 40 * 7;
    let span = TextSpan {
        start,
        end: start + 3,
    };
    assert_eq!((error.link, error.error.span()), (1, span));
    assert!(matches!(error.error, ConditionError::Pattern { .. }));
    assert_eq!(
        error.to_string(),
        filters::too_many_stage_patterns(100).to_string()
    );
    // Nothing is left for a third one.
    let error = refused(&[link(&sixty), link(&forty), link("/b/")]);
    assert_eq!((error.link, error.error.span().start), (2, 0));
    // One link alone says it as a filter does.
    let alone = compile(&patterns(101)).err();
    let error = refused(&[link(&patterns(101))]);
    assert_eq!((error.link, Some(error.error)), (0, alone));
}

#[test]
fn the_last_link_is_marked() {
    let marked = [Highlight::Text {
        text: "b".to_owned(),
        ignore_case: false,
    }];
    for last in [link("\"b\""), rest("\"b\"")] {
        let condition = chain(&[link("\"a\" or /x/"), last]);
        assert_eq!(condition.highlights(), marked, "{last:?}");
        assert_eq!(chain(&[last]).highlights(), marked, "{last:?}");
    }
    let none = chain(&[link("\"a\""), link("a == 1")]);
    assert_eq!(none.highlights(), []);
}

#[test]
fn the_fields_of_all_links_are_read() {
    let condition = chain(&[link("a == 1"), rest("b == 1 or $line > 2"), link("a == 2")]);
    let fields: Vec<_> = condition
        .reads()
        .fields
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(fields, ["a", "b"]);
    assert_eq!(condition.reads().meta, [MetaField::Line]);
}

fn text_of(links: &[Link<'_>]) -> String {
    joined_text(links).unwrap_or_else(|error| panic!("{links:?}: {error}"))
}

#[test]
fn a_chain_as_text() {
    for (text, expected) in [
        (
            r#"level == "error""#,
            r#"(not (level == "error") or $valid == false or $bytes > 67108864)"#,
        ),
        (r#""timeout""#, r#"(not ("timeout") or $bytes > 67108864)"#),
        ("$line > 5", "(not ($line > 5))"),
        (
            r#"level == "error" or "panic""#,
            r#"(not (level == "error" or "panic") or $valid == false and not ($bytes < 0 or "panic") or $bytes > 67108864)"#,
        ),
        (
            r#"not (a or "x") and b"#,
            r#"(not (not (a or "x") and b) or $valid == false and not (not ($bytes >= 0 or "x") and $bytes < 0) or $bytes > 67108864)"#,
        ),
        // Some tests are known of a record that is too large, and others are not.
        (
            r#"$line > 5 or "x""#,
            r#"(not ($line > 5 or "x") or $bytes > 67108864 and not ($line > 5 or $bytes < 0))"#,
        ),
        // Both words, each with a text of its own.
        (
            "$key == \"k\" and not $valid or a",
            "(not ($key == \"k\" and not $valid or a) \
             or $valid == false and not ($key == \"k\" and not $valid or $bytes < 0) \
             or $bytes > 67108864 and not ($key == \"k\" and not $bytes >= 0 or $bytes < 0))",
        ),
    ] {
        let expected = format!("(service == \"pay\") and {expected}");
        let links = [link("service == \"pay\""), rest(text)];
        assert_eq!(text_of(&links), expected, "{text}");
    }
    assert_eq!(text_of(&[link("a"), link(" b or c ")]), "(a) and (b or c)");
    assert_eq!(text_of(&[rest("$line > 5")]), "(not ($line > 5))");
}

#[test]
fn one_link_is_its_own_text() {
    for text in [" a == 1 ", "a == 1", "\u{feff}\u{a0}a == 1\r\n\u{3000}"] {
        assert_eq!(text_of(&[link(text)]), "a == 1", "{text:?}");
        assert_eq!(text_of(&[link(text), link(text)]), "(a == 1) and (a == 1)");
    }
}

#[test]
fn parts_are_found() {
    for (text, expected) in [
        (
            r#"."and" == 1 and a.or or b"#,
            &[r#"."and" == 1"#, "a.or", "b"][..],
        ),
        (
            r#"a == "x and y" || ' or ' && b"#,
            &[r#"a == "x and y""#, "' or '", "b"],
        ),
        (
            r"a matches /( and |\))/ and /[(/]/i or b",
            &[r"a matches /( and |\))/", "/[(/]/i", "b"],
        ),
        ("a not in [1, 2] and b", &["a not in [1, 2]", "b"]),
        ("a is not string or not b", &["a is not string", "b"]),
        ("not not a", &["a"]),
        ("!(! a)", &["a"]),
        ("((a))", &["a"]),
        ("( a or (b and ( c )) )", &["a", "b", "c"]),
        ("any(a, b and c)", &["any(a, b and c)"]),
        ("not (any(a, (b) or c) and d)", &["any(a, (b) or c)", "d"]),
        ("(a) == 5 or (a)", &["(a) == 5", "a"]),
        ("(a == 1) != (b == 1)", &["(a == 1) != (b == 1)"]),
        ("(a + b) * (c) > 1", &["(a + b) * (c) > 1"]),
        ("a[0] and b[*].c == 1or d", &["a[0]", "b[*].c == 1", "d"]),
        ("/x/ and 6 / 2 > 1 and /y/", &["/x/", "6 / 2 > 1", "/y/"]),
    ] {
        assert_eq!(text::parts(text), expected, "{text}");
    }
}

/// What stands around a test can touch it.
#[test]
fn what_a_test_is_replaced_with_fits() {
    let texts = [
        "a == 1or\"timeout\"",
        "\"timeout\"or a",
        "\"timeout\"or/pan+ic/ and a",
        "!a&&\"panic\"",
        "!(a)||not(b)and\"panic\"",
        "not(a==1)and not(\"x\"or b)",
        "a||\"panic\"&&b",
        "$line>5or a==1and$valid",
        "$line>5or(a==1)and$line<9or(\"x\")",
        "not$valid or$line>5",
        "$line > 11or.a",
        "\u{a0}a\u{a0}or\u{3000}\"panic\"",
    ];
    let records = records();
    for text in texts {
        let links = [rest(text)];
        let (chain, copy) = (chain(&links), text_of(&links));
        let copy_of_it = compile(&copy).unwrap_or_else(|error| panic!("{copy}: {error}"));
        for subject in &records {
            let expected = chain.test(subject).is_true();
            let found = copy_of_it.test(subject).is_true();
            assert_eq!(found, expected, "{copy} on {subject:?}");
        }
    }
}

#[test]
fn the_text_has_the_records_of_the_chain() {
    let links: Vec<_> = TEXTS
        .into_iter()
        .flat_map(|it| [link(it), rest(it)])
        .collect();
    let records = records();
    for a in &links {
        for b in &links {
            let of = [*a, *b];
            let (chain, copy) = (chain(&of), text_of(&of));
            let of_text = compile(&copy).unwrap_or_else(|error| panic!("{copy}: {error}"));
            for subject in &records {
                let expected = chain.test(subject).is_true();
                let found = of_text.test(subject).is_true();
                assert_eq!(found, expected, "{copy} on {subject:?}");
            }
        }
    }
}

#[test]
fn a_chain_that_does_not_compile_has_no_text() {
    let patterns = vec!["/a/"; 60].join(" or ");
    for links in [
        &[][..],
        &[link(" ")],
        &[link("a == 1"), rest("é \u{1f600} ==")],
        &[link("a"), link("a matches /(?=b)/"), link("b ==")],
        &[link(&patterns), rest(&patterns)],
    ] {
        assert_eq!(joined_text(links), Err(refused(links)), "{links:?}");
    }
}

#[test]
fn the_text_can_be_too_much_for_one_filter() {
    let deep = |levels: usize| format!("{}a{}", "(".repeat(levels), ")".repeat(levels));
    let nots = format!("{}(\"x\" or a)", "not ".repeat(198));
    // What can be answered of a record that is broken, or too large, is there twice.
    let patterns = |test: &str| vec![test; 60].join(" or ");
    let on_key = format!("{} or \"x\"", patterns("$key matches /a/"));
    let on_text = format!("{} or a", patterns("/a/"));
    for (text, is_deep) in [
        (deep(199), true),
        (nots, true),
        (on_key, false),
        (on_text, false),
    ] {
        chain(&[rest(&text)]);
        let copy = text_of(&[rest(&text)]);
        let error = compile(&copy).err().expect("it is too much");
        let of_patterns = matches!(error, ConditionError::Pattern { .. });
        assert_eq!(of_patterns, !is_deep, "{error}");
    }
    // `(not (…))` adds three levels, and 200 are allowed.
    compile(&text_of(&[rest(&deep(197))])).expect("it compiles");
}

/// With a search for the end of each parenthesis, or through all tests for each test,
/// this needs minutes.
#[test]
fn a_long_chain_is_written_quickly() {
    let of_tests = |count| vec!["a"; count].join(" or ");
    let of_parentheses = |count| vec!["(\"x\") and (a)"; count].join(" or ");
    let in_parentheses =
        |count| format!("{}{}{}", "(".repeat(190), of_tests(count), ")".repeat(190));
    let texts: [(usize, &dyn Fn(usize) -> String); 3] = [
        (60_000, &of_tests),
        (40_000, &of_parentheses),
        (60_000, &in_parentheses),
    ];
    for (most, text) in texts {
        assert_grows_with_its_size(most, |count| {
            let text = text(count);
            let start = crate::growth::worked();
            let copy = text_of(&[rest(&text), rest(&text)]);
            let time = crate::growth::worked() - start;
            assert!(copy.len() > 2 * text.len());
            time
        });
    }
}
