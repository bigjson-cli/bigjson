//! A condition inside of a query: `$.filter(level == "error")` (Queries reference, 3).
//!
//! It is cut, read and tested here, by the rules of conditions. Which query it stands in,
//! which names hold there and what its values are is known by the caller alone.
//!
//! All places are bytes, counted from the start of the whole query.

use std::ops::Range;

use bigjson_text::{Text, filters};

use super::eval::{Held, Surrounding};
use super::facts::{facts, meta_of_value};
use super::lexer::{Compile, Lexeme, Mistake, is_space, tokens_from};
use super::outside::{Core, Outside};
use super::parser::{Around, parse_within};
use super::program::{NamePath, Program, program, program_of_value};
use super::{MetaField, Subject, TokenKind, Val, Watch};
use crate::path::PathStep;

/// The tokens of a condition.
pub(crate) struct Piece {
    tokens: Vec<Lexeme>,
    close: Option<usize>,
}

/// A mistake, and what to underline.
#[derive(Clone, Debug)]
pub(crate) struct Fault {
    pub(crate) message: Text,
    pub(crate) place: Range<usize>,
}

impl From<Mistake> for Fault {
    fn from(mistake: Mistake) -> Self {
        Self {
            message: mistake.message,
            place: mistake.start..mistake.end,
        }
    }
}

/// Cuts the condition that begins at `from`, directly behind a `(`, up to the `)` that
/// closes this one or to the end of the text. It never fails.
///
/// `compile` gets the source and the flags of each regular expression, in their order. It
/// counts them, and its message becomes the mistake of that token.
pub(crate) fn cut(text: &str, from: usize, compile: Compile<'_>) -> Piece {
    let (tokens, close) = tokens_from(text, from, compile);
    Piece { tokens, close }
}

impl Piece {
    /// The `)` that ends the condition. `None` when the text ends before it.
    pub(crate) fn close(&self) -> Option<usize> {
        self.close
    }

    /// The tokens for the editor, in their order.
    pub(crate) fn colours(&self) -> impl Iterator<Item = (Range<usize>, TokenKind)> {
        let tokens = self.tokens.iter();
        tokens.map(|token| (token.start..token.end, token.kind.colour()))
    }

    /// The first token that cannot be read. It counts among those of the whole query, of
    /// which the leftmost one is the error, before anything that [`read`] says.
    pub(crate) fn first_bad(&self) -> Option<Fault> {
        Mistake::first(&self.tokens).map(Fault::from)
    }
}

/// What `.` and a bare text or pattern look at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Looks {
    /// At the record of the file: a step behind which only other `filter` stand.
    Record,
    /// At what the step before gave.
    Value,
    /// At an item of a list, which has a position: a method.
    Item,
}

/// A condition of a query. Several threads can test values with it at once.
pub(crate) struct Inner {
    program: Program<<Core as Outside>::Picker>,
    meta: Vec<MetaField>,
}

/// Reads a condition. `text` is that of the whole query, and `names` are those that hold
/// around the condition, the innermost first. One that comes twice counts at its first
/// place.
///
/// # Errors
///
/// The first mistake. What is missing at the end is marked at the `)`, or at the end of
/// the text when there is none. Then a condition without a mistake lacks its `)`.
pub(crate) fn read(
    text: &str,
    piece: &Piece,
    names: &[&str],
    looks: Looks,
) -> Result<Inner, Fault> {
    let around = Around {
        names,
        has_value: looks != Looks::Record,
        is_item: looks == Looks::Item,
    };
    let end = match piece.close {
        Some(close) => (close, close + 1),
        None => {
            let end = text.trim_end_matches(is_space).len();
            (end, end)
        }
    };
    let tree = parse_within(text, &piece.tokens, end, around, Core::DAY_EXISTS);
    let tree = tree?;
    if piece.close.is_none() {
        return Err(Fault {
            message: filters::missing(')'),
            place: end.0..end.1,
        });
    }
    Ok(if looks == Looks::Record {
        Inner {
            program: program::<Core>(&tree),
            meta: facts(&tree).0.meta,
        }
    } else {
        Inner {
            program: program_of_value::<Core>(&tree),
            meta: meta_of_value(&tree),
        }
    })
}

impl Inner {
    /// The meta fields that it reads, as [`Reads::meta`](super::Reads::meta).
    pub(crate) fn meta(&self) -> &[MetaField] {
        &self.meta
    }

    /// What it reads of the record: with `$record`, and when it looks at the record also
    /// with every other path.
    pub(crate) fn record_paths(&self) -> &[Vec<PathStep>] {
        &self.program.scope.paths
    }

    /// What it reads of the value that it looks at. Empty when that is the record.
    pub(crate) fn value_paths(&self) -> &[Vec<PathStep>] {
        let value = self.program.value.as_ref();
        value.map_or(&[], |scope| &scope.paths)
    }

    /// What it reads of the names around it.
    pub(crate) fn name_paths(&self) -> &[NamePath] {
        &self.program.names
    }

    /// Makes it ready for one record, and for one value of each name: for a method this is
    /// done once, and then each item of its list is [asked](Asked::keeps).
    ///
    /// `found` has what each of the [`record_paths`](Self::record_paths) leads to in the
    /// text of the `subject`, which is valid, and `names` the same for the
    /// [`name_paths`](Self::name_paths): [`follow`] finds a value. Neither is looked for
    /// here, so a caller can find them once for many items.
    ///
    /// All work is noted in the `watch`. When that says "stop", the answers are wrong, and
    /// the caller has to look at it before it uses one.
    pub(crate) fn on<'r, 't>(
        &'t self,
        subject: Subject<'t>,
        found: &'r [Val<'t>],
        names: &'r [Val<'t>],
        watch: &'t Watch<'t>,
    ) -> Asked<'r, 't> {
        Asked(Surrounding {
            program: &self.program,
            subject,
            found,
            names,
            watch,
            held: Held::default(),
        })
    }
}

/// A condition on one record.
pub(crate) struct Asked<'r, 't>(Surrounding<'r, 't, <Core as Outside>::Picker>);

/// What a condition is asked of.
#[derive(Clone, Copy)]
pub(crate) struct Value<'a> {
    /// The value, or that it is missing. A list or an object is its JSON, a made one that
    /// which `JSON.stringify` writes.
    pub(crate) value: &'a Val<'a>,
    /// Its position in the list, from 0, for a method.
    pub(crate) position: Option<u64>,
    /// What each of the [`value_paths`](Inner::value_paths) leads to, if the caller knows
    /// it. Otherwise they are looked for in the value.
    pub(crate) found: Option<&'a [Val<'a>]>,
}

impl<'t> Asked<'_, 't> {
    /// Whether the condition is true for the record that it looks at.
    pub(crate) fn keeps_record(&self) -> bool {
        self.0.is_true::<Core>(None, None)
    }

    /// Whether the condition is true for a value.
    pub(crate) fn keeps<'a>(&self, value: Value<'a>) -> bool
    where
        't: 'a,
    {
        let place = (value.value, value.position);
        self.0.is_true::<Core>(Some(place), value.found)
    }
}

/// What the steps of a path lead to in a value, by the rules of conditions: a step into a
/// text leads to nothing.
pub(crate) fn follow<'a>(value: Val<'a>, steps: &[PathStep], watch: &'a Watch<'a>) -> Val<'a> {
    super::fan::follow_picked::<Core>(value, steps, watch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cancel::Cancel;
    use crate::cond::pattern::Pattern;
    use crate::cond::{Content, read as read_value};
    use crate::kind::ValueKind;

    fn cut_at(text: &str, from: usize) -> Piece {
        cut(text, from, &mut Pattern::new)
    }

    fn inner(text: &str, names: &[&str], looks: Looks) -> Inner {
        let query = format!("({text})");
        let found = read(&query, &cut_at(&query, 1), names, looks);
        found.unwrap_or_else(|fault| panic!("{text}: {}", fault.message))
    }

    fn json(text: &str) -> Val<'_> {
        let kind = crate::column::kind_of(text.as_bytes()).expect("it is a value");
        Val::Json(kind, text.as_bytes())
    }

    fn subject(record: &str) -> Subject<'_> {
        Subject {
            content: Content::Text(record.as_bytes()),
            number: Some(3),
            key: Some("k"),
        }
    }

    /// Asks as a query does: what begins at the record or at a name is found once.
    fn keeps(
        (text, looks): (&str, Looks),
        record: &str,
        names: &[(&str, &str)],
        value: Option<&Val<'_>>,
        position: Option<u64>,
    ) -> bool {
        let words: Vec<_> = names.iter().map(|(name, _)| *name).collect();
        let inner = inner(text, &words, looks);
        let (cancel, whole) = (Cancel::new(), json(record));
        let watch = Watch::new(&cancel);
        let found = inner.record_paths().iter();
        let found: Vec<_> = found
            .map(|steps| follow(whole.clone(), steps, &watch))
            .collect();
        let of_names = inner.name_paths().iter();
        let of_names: Vec<_> = of_names
            .map(|path| follow(json(names[path.name].1), &path.steps, &watch))
            .collect();
        let asked = inner.on(subject(record), &found, &of_names, &watch);
        let Some(value) = value else {
            return asked.keeps_record();
        };
        let answer = asked.keeps(Value {
            value,
            position,
            found: None,
        });
        // The same when the caller has looked into the value.
        let parts = inner.value_paths().iter();
        let parts: Vec<_> = parts
            .map(|steps| follow(value.clone(), steps, &watch))
            .collect();
        let known = asked.keeps(Value {
            value,
            position,
            found: Some(&parts),
        });
        assert_eq!(answer, known, "{text}");
        answer
    }

    #[test]
    fn a_piece_ends_at_its_bracket() {
        for (text, from, close) in [
            ("$.filter(a == 1).map(r => r)", 9, Some(15)),
            ("$.filter()", 9, Some(9)),
            ("$.filter(len(a) > (1)) ", 9, Some(21)),
            // One in a text, in a pattern and behind an open `[`.
            ("$.filter(a == \")\" or /[)]\\)/ or a[) ", 9, Some(34)),
            ("$.filter((a)", 9, None),
            ("$.filter(a == \"x).map(r => r)", 9, None),
            ("$.filter(a matches /x).map(r => r)", 9, None),
        ] {
            assert_eq!(cut_at(text, from).close(), close, "{text}");
        }
        let text = "$.filter(é > 1 or \"b\")";
        let colours: Vec<_> = cut_at(text, 9)
            .colours()
            .map(|(place, kind)| (&text[place], kind))
            .collect();
        let expected = [
            ("é", TokenKind::Field),
            (">", TokenKind::Operator),
            ("1", TokenKind::Number),
            ("or", TokenKind::Keyword),
            ("\"b\"", TokenKind::String),
        ];
        assert_eq!(colours, expected);
    }

    #[test]
    fn the_first_token_that_cannot_be_read() {
        for (text, place) in [
            ("$.filter(a == 1 b)", None),
            ("$.filter(a # ;)", Some(11..12)),
            ("$.filter(a == \"x)  ", Some(14..19)),
            ("$.filter(user-agent)", Some(9..19)),
            ("$.filter(a).map(#)", None),
        ] {
            let bad = cut_at(text, 9).first_bad();
            assert_eq!(bad.map(|fault| fault.place), place, "{text}");
        }
        // The caller counts the patterns and has its own words for them.
        let mut seen = Vec::new();
        let mut compile = |source: &str, flags: &str| {
            seen.push(format!("{source} {flags}"));
            if seen.len() > 1 {
                return Err(filters::unexpected("x"));
            }
            Pattern::new(source, flags)
        };
        let text = "$.filter(/a/i or /b/) /c/";
        let bad = cut(text, 9, &mut compile).first_bad().expect("the second");
        assert_eq!(bad.place, 17..20);
        assert_eq!(bad.message.as_str(), filters::unexpected("x").as_str());
        assert_eq!(seen, ["a i", "b "]);
    }

    #[test]
    fn a_mistake_at_the_end_is_at_the_bracket() {
        for (text, message, place) in [
            (
                "$.filter()",
                filters::EXPECTED_FIELD_OR_VALUE.clone(),
                9..10,
            ),
            (
                "$.filter(a >  ).map(r => r)",
                filters::expected_value_after(">"),
                14..15,
            ),
            ("$.filter(a[1)", filters::missing("]"), 12..13),
            (
                "$.filter(a == 1 b)",
                filters::expected_and_or_before_quoted("b"),
                16..17,
            ),
            // Without a bracket.
            ("$.filter(a == 1  ", filters::missing(")"), 15..15),
            ("$.filter(a >", filters::expected_value_after(">"), 12..12),
            ("$.filter((a > 1)", filters::missing(")"), 16..16),
            (
                "$.filter($index == 1)",
                filters::only_in_items("any, all, count", "sum", "$index"),
                9..15,
            ),
        ] {
            let fault = read(text, &cut_at(text, 9), &[], Looks::Value);
            let fault = fault.err().unwrap_or_else(|| panic!("{text} is read"));
            assert_eq!(fault.message.as_str(), message.as_str(), "{text}");
            assert_eq!(fault.place, place, "{text}");
        }
    }

    #[test]
    fn a_step_at_the_record() {
        let record = r#"{"a": 1, "l": [{"a": 2}], "x": "y"}"#;
        for (text, expected) in [
            ("a == 1", true),
            ("$record.a == .a", true),
            ("any(l, a > $record.a)", true),
            // The text of the record, with its blanks.
            ("\"\\\"a\\\": 1\"", true),
            ("$line == 3 and $key == \"k\" and $bytes == 35", true),
            ("$valid", true),
            ("missing(b)", true),
            ("b != b", true),
            ("b == b", false),
        ] {
            let at = (text, Looks::Record);
            assert_eq!(keeps(at, record, &[], None, None), expected, "{text}");
        }
        let inner = inner("any(l, a > $record.x) and $line > 1", &[], Looks::Record);
        assert_eq!(inner.record_paths().len(), 2);
        assert_eq!(inner.value_paths().len(), 0);
        assert_eq!(inner.meta(), [MetaField::Line]);
    }

    #[test]
    fn an_item_of_a_method() {
        let record = r#"{"limit": 10, "r": 9}"#;
        let r = ("r", r#"{"limit": 15, "l": [1, 2], "o": {"p": 3}}"#);
        let names = [r, ("i", "4"), ("r", "0")];
        let item = r#"{"price": 12, "r": 7, "t": [ 1 , 2 ]}"#;
        for (text, expected) in [
            ("price > r.limit", false),
            ("price > $record.limit", true),
            (".r == 7 and .\"r\" == 7", true),
            ("r.l[*] == 2 and r.l[-1] == 2 and r.l[0] == 1", true),
            ("i == 4 and r.o.p == 3", true),
            ("any(t, . < i and $index == 1 and . == 2)", true),
            ("r is object and missing(r.x)", true),
            ("$index == 6 and missing(.x) and $name is not string", true),
            // The compact text of the item.
            ("\"[1,2]\"", true),
            ("\"limit\"", false),
            ("$raw contains \"limit\" and $line == 3", true),
            (". is object and .t[1] == 2", true),
        ] {
            let at = (text, Looks::Item);
            let found = keeps(at, record, &names, Some(&json(item)), Some(6));
            assert_eq!(found, expected, "{text}");
        }
        for (item, text) in [
            (
                Val::Missing,
                "missing(.) and . != 1 and missing(a) and not \"\"",
            ),
            (json("5"), ". == 5 and missing(a) and /^5$/"),
            (json(r#""a\n""#), "len(.) == 2 and \"a\\n\""),
            (Val::Text("made".into()), "\"ad\" and . startswith \"m\""),
        ] {
            let at = (text, Looks::Item);
            assert!(keeps(at, record, &[], Some(&item), Some(0)), "{text}");
        }
        assert!(keeps(
            ("$record != . and . == $record.limit", Looks::Value),
            record,
            &[],
            Some(&json("10")),
            None
        ));
    }

    #[test]
    fn what_it_reads_of_names() {
        let text = "a == r.b.c and r.b[*] == 1 and any(l, r.b.c == x[-1]) and r.b.c";
        let paths = inner(text, &["x", "r"], Looks::Item);
        let key = |name: &str| PathStep::Key(name.to_owned());
        let path = |name, steps, is_alone| NamePath {
            name,
            steps,
            is_alone,
        };
        assert_eq!(
            paths.name_paths(),
            [
                path(1, vec![key("b"), key("c")], false),
                path(1, vec![key("b")], false),
                path(0, vec![], false),
            ]
        );
        for (text, is_alone) in [("r[*] == 1", false), ("r[*] == r", true), ("r", true)] {
            let paths = inner(text, &["r"], Looks::Item);
            assert_eq!(paths.name_paths(), [path(0, vec![], is_alone)], "{text}");
        }
        assert!(inner("$raw and \"x\"", &[], Looks::Item).meta() == [MetaField::Raw]);
        assert!(inner("\"x\"", &[], Looks::Record).meta() == [MetaField::Raw]);
    }

    /// The work is that of the caller, and what a condition does with a large item counts.
    #[test]
    fn work_is_counted() {
        let inner = inner("any(., . == 7)", &[], Looks::Item);
        let list = format!("[{}1]", "1,".repeat(9_999));
        let (cancel, item) = (Cancel::new(), json(&list));
        let value = Value {
            value: &item,
            position: Some(0),
            found: None,
        };
        for (units, is_spent) in [(1_000, true), (1_000_000, false)] {
            let watch = Watch::limited(&cancel, units);
            assert!(!inner.on(subject("{}"), &[], &[], &watch).keeps(value));
            assert_eq!(watch.is_spent(), is_spent);
        }
        let watch = Watch::new(&cancel);
        assert!(matches!(
            follow(json("[1]"), &[PathStep::Position(0)], &watch),
            Val::Json(ValueKind::Number, b"1")
        ));
        assert!(matches!(
            read_value(
                follow(json("\"ab\""), &[PathStep::Position(0)], &watch),
                &watch
            ),
            Val::Missing
        ));
    }
}
