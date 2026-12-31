//! The texts that a record must hold to match, so that a record without them can
//! be skipped before it is read as JSON (design spec, section 8, "Speed-ups").

use std::cmp::Reverse;

use memchr::memmem::Finder;

use super::MetaField;
use super::lexer::Comparison;
use super::tree::{Literal, Origin, TextTest, Tree};

/// The most texts of which one must stand in the record. It has to be looked
/// through for each of them, so with many of them a test costs no more.
const TEXTS_MAX: usize = 8;

/// The most groups of texts that are looked for.
const GROUPS_MAX: usize = 2;

/// Groups of texts. A record that matches has a text of each group in it.
pub(super) struct Needs(Vec<Vec<Finder<'static>>>);

impl Needs {
    pub(super) fn new(tree: &Tree) -> Self {
        let finder = |text: &str| Finder::new(text).into_owned();
        let groups = groups(tree).into_iter().take(GROUPS_MAX);
        Self(
            groups
                .map(|group| group.into_iter().map(finder).collect())
                .collect(),
        )
    }

    /// Whether the record surely does not match.
    pub(super) fn are_missing(&self, record: &[u8]) -> bool {
        let is_missing = |text: &Finder<'_>| text.find(record).is_none();
        self.0.iter().any(|group| group.iter().all(is_missing))
            // With an escape, a text can be there and look different.
            && memchr::memchr(b'\\', record).is_none()
    }
}

/// What a node needs where a test is expected, the most telling group first.
/// Nothing is said of a node that is not known here.
fn groups(tree: &Tree) -> Vec<Vec<&str>> {
    match tree {
        Tree::Group(inner) => groups(inner),
        Tree::And(parts) => {
            let mut all: Vec<_> = parts.iter().flat_map(groups).collect();
            // Few texts, and long ones, are missing most often.
            all.sort_by_key(|group| {
                let shortest = group.iter().map(|text| text.len()).min();
                (group.len(), Reverse(shortest))
            });
            all.truncate(GROUPS_MAX);
            all
        }
        // One group of each side together: whichever side is true, a text of it
        // is there.
        Tree::Or(parts) => {
            let mut together = Vec::new();
            for part in parts {
                let Some(group) = groups(part).into_iter().next() else {
                    return Vec::new();
                };
                together.extend(group);
                together.sort_unstable();
                together.dedup();
                if together.len() > TEXTS_MAX {
                    return Vec::new();
                }
            }
            vec![together]
        }
        Tree::Literal(Literal::String(text)) => needed(text),
        Tree::Compare(Comparison::Equal, left, right) if is_in_the_record(left) => literal(right),
        Tree::Text(TextTest::Contains | TextTest::Startswith | TextTest::Endswith, left, right)
            if is_in_the_record(left) =>
        {
            literal(right)
        }
        // Also `Tree::Seen`: the key of a member can have its text, and is not at hand here.
        _ => Vec::new(),
    }
}

/// Whether the values of an operand stand in the text of the record as they are.
fn is_in_the_record(operand: &Tree) -> bool {
    match operand {
        Tree::Group(inner) => inner.is_value() && is_in_the_record(inner),
        // What `json` makes of a text need not stand in the record as it is.
        Tree::Path(Origin::Item | Origin::Record, _) | Tree::Meta(MetaField::Raw) => true,
        _ => false,
    }
}

fn literal(operand: &Tree) -> Vec<Vec<&str>> {
    match operand {
        Tree::Group(inner) if inner.is_value() => literal(inner),
        Tree::Literal(Literal::String(text)) => needed(text),
        _ => Vec::new(),
    }
}

/// U+FFFD can be read where the record has other bytes. The empty text is in
/// every record.
fn needed(text: &str) -> Vec<Vec<&str>> {
    if text.is_empty() || text.contains(char::REPLACEMENT_CHARACTER) {
        Vec::new()
    } else {
        vec![vec![text]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cond::{Content, Subject, compile, parse, stand_in::StandIn};
    use crate::truth::Truth;

    fn cannot_match(condition: &str, record: &str) -> bool {
        let compiled = compile(condition).unwrap_or_else(|error| panic!("{condition}: {error}"));
        let skipped = compiled.cannot_match(record.as_bytes());
        let truth = compiled.test(&Subject {
            content: Content::Text(record.as_bytes()),
            number: None,
            key: Some("ab"),
        });
        assert!(!skipped || truth != Truth::True, "{condition} on {record}");
        skipped
    }

    /// Texts of all kinds, with and without what the conditions here look for.
    const RECORDS: [&str; 8] = [
        r#"{"level":"warn"}"#,
        r#"{"level":"error"}"#,
        r#"{"level":"\u0065rror"}"#,
        r#"{"a":"AB"}"#,
        r#"{"a":"x"}"#,
        "{}",
        "",
        "no JSON",
    ];

    #[test]
    fn a_record_without_the_text_is_skipped() {
        for (record, expected) in [(RECORDS[0], true), (RECORDS[1], false), (RECORDS[2], false)] {
            for condition in [
                r#"level == "error""#,
                r#"(level) = ("error")"#,
                r#"level contains "error""#,
                r#"level startswith "error""#,
                r#"level endswith "error""#,
                r#""error""#,
                r#"$raw contains "error""#,
                r#"level and "error" and $bytes > 1"#,
            ] {
                assert_eq!(cannot_match(condition, record), expected, "{condition}");
            }
        }
    }

    #[test]
    fn nothing_is_skipped_under_not() {
        for condition in [
            r#"not (level == "error")"#,
            r#"level != "error""#,
            "missing(level)",
            r#"not "error""#,
            r#"level not in ["error"]"#,
            r#"level in ["error"]"#,
            r#"level icontains "error""#,
            "level matches /error/",
            r#"all(level, . == "error")"#,
            r#"count(level, . == "error") == 0"#,
            r#"any(level, "error")"#,
            r#"(level == "error") == false"#,
            r#"level == """#,
            r#"level == b"#,
            r#"any(level, "x" == $record.level)"#,
            r#"sum(level, .) == "error""#,
            r#"text(level) == "error""#,
            r#"any(., $name == "error")"#,
        ] {
            for record in RECORDS {
                assert!(!cannot_match(condition, record), "{condition} on {record}");
            }
        }
    }

    #[test]
    fn nothing_is_skipped_for_what_is_not_in_the_text() {
        for (condition, record) in [
            (r#"$key == "ab""#, "{}"),
            (r#"lower(a) == "ab""#, r#"{"a":"AB"}"#),
            (r#"type(a) == "string""#, r#"{"a":"x"}"#),
            ("\"\u{fffd}\"", "\"x\""),
            // As it is written there, `text` leaves the blanks out.
            (r#"text(a) == "[1,2]""#, r#"{"a":[1, 2]}"#),
            (r#"text(a) == "2""#, r#"{"a":2.0}"#),
            (r#"json(lower($raw)).a == "x""#, r#"{"A":"X"}"#),
            (r#"json(a) == "b""#, r#"{"a":"\"b\""}"#),
            (r#"json(a).b == "c""#, r#"{"a":"{\"b\":\"c\"}"}"#),
        ] {
            assert!(!cannot_match(condition, record), "{condition}");
        }
    }

    #[test]
    fn both_sides_of_or_are_needed() {
        let condition = r#"a == "x" or b == "y""#;
        assert!(!cannot_match(condition, r#"{"a":"x"}"#));
        assert!(!cannot_match(condition, r#"{"b":"y"}"#));
        assert!(cannot_match(condition, r#"{"a":"z","b":"z"}"#));
        assert!(!cannot_match(r#"a == "x" or b == 1"#, r#"{"b":1}"#));
        // One part of each `and` stands for its side.
        let nested = r#"(a == 1 and b == "xx") or (c == "y" and d == "yyy")"#;
        assert!(cannot_match(nested, r#"{"b":"x","c":"y"}"#));
        assert!(!cannot_match(nested, r#"{"b":"x","d":"yyy"}"#));
    }

    #[test]
    fn a_text_with_special_characters_is_not_a_reason() {
        for (condition, records) in [
            (r#"a == "x\"y""#, [r#"{"a":"x\"y"}"#, r#"{"a":"x\u0022y"}"#]),
            (r#"a == "é""#, [r#"{"a":"é"}"#, r#"{"a":"\u00e9"}"#]),
        ] {
            for record in records {
                assert_eq!(
                    compile(condition)
                        .map(|c| c.test(&Subject {
                            content: Content::Text(record.as_bytes()),
                            number: None,
                            key: None,
                        }))
                        .ok(),
                    Some(Truth::True)
                );
                assert!(!cannot_match(condition, record), "{condition} on {record}");
            }
        }
        assert!(cannot_match(r#"a == "é""#, r#"{"a":"e"}"#));
    }

    /// However long a condition is, few texts are looked for.
    #[test]
    fn few_texts_are_looked_for() {
        let texts = |operator: &str, count: usize| {
            let parts: Vec<_> = (0..count).map(|at| format!("a == \"x{at}\"")).collect();
            let tree = parse::<StandIn>(&parts.join(operator)).expect("it compiles");
            Needs::new(&tree).0.iter().map(Vec::len).collect::<Vec<_>>()
        };
        assert_eq!(texts(" or ", TEXTS_MAX), [TEXTS_MAX]);
        assert_eq!(texts(" or ", TEXTS_MAX + 1), [0; 0]);
        assert_eq!(texts(" and ", 1_000), [1; GROUPS_MAX]);
    }
}
