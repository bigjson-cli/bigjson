use super::*;
use crate::cond::columns::chunks::TestChunk;
use crate::cond::{Content, Highlight, MetaField, Subject, compile};
use crate::limits::TESTED_RECORD_MAX_BYTES;
use crate::truth::Truth;

fn link(text: &str) -> Link<'_> {
    Link {
        text,
        is_rest: false,
    }
}

fn rest(text: &str) -> Link<'_> {
    Link {
        text,
        is_rest: true,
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
        "These stages have more than 100 regular expressions"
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

/// Until the text of a chain can be written, that is said and nothing wrong is given.
#[test]
fn the_text_of_a_chain_is_refused_for_now() {
    let error = joined_text(&[link("a"), rest("b")]).err();
    let message = error.map(|error| error.to_string());
    let expected = "This version of bigjson cannot do this yet.";
    assert_eq!(message.as_deref(), Some(expected));
}
