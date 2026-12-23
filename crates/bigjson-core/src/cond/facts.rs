//! What a condition reads, and the texts to mark in the view.

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};

use super::tree::{Function, Literal, TextTest, Tree};
use super::{Highlight, MetaField, Reads};
use crate::path::{FieldPath, FieldStep};

/// The most fields that are listed, and the most memory for them. A path inside
/// `any` is as long as the text before it and the text of its own together, so
/// without a limit the list grows with the square of the text.
const FIELDS_MAX: usize = 1_000;
const FIELDS_MAX_BYTES: usize = 1024 * 1024;

/// About what the system adds to the memory of a short name.
const NAME_BYTES: usize = 16;

/// Looks through a condition once, from left to right.
pub(super) fn facts(tree: &Tree) -> (Reads, Vec<Highlight>) {
    let mut facts = Facts::default();
    facts.test(tree, &Place::Record);
    // A path that starts at a computed value reads no field of its own, and one
    // that is longer than the limit is not listed. Both still make the result
    // depend on whether the record is valid.
    if facts.has_path && facts.reads.fields.is_empty() {
        facts.reads.fields.push(FieldPath::default());
    }
    facts.reads.meta.sort_by_key(|field| *field as u8);
    (facts.reads, facts.highlights)
}

#[derive(Default)]
struct Facts {
    reads: Reads,
    /// The places of the fields in `reads`, by the hashes of their paths. A path
    /// inside `any` can be long, so it is not held a second time.
    known: HashMap<u64, Vec<usize>>,
    /// The memory that the fields need.
    bytes: usize,
    hasher: RandomState,
    highlights: Vec<Highlight>,
    has_path: bool,
}

/// Where the paths of a condition start.
enum Place {
    Record,
    /// At the items of `any`, `all` or `count`, which this path leads to.
    Items(Vec<FieldStep>),
    /// At items that are not values of the record, such as those of
    /// `lower(tags[*])`.
    Computed,
}

impl Facts {
    /// A node where a test is expected.
    fn test(&mut self, tree: &Tree, place: &Place) {
        match tree {
            Tree::Or(parts) | Tree::And(parts) => {
                for part in parts {
                    self.test(part, place);
                }
            }
            Tree::Not(inner) | Tree::Group(inner) => self.test(inner, place),
            Tree::Literal(Literal::String(text)) => {
                self.search(place);
                self.mark(text, false);
            }
            Tree::Regex(pattern) => {
                self.search(place);
                self.mark_pattern(pattern);
            }
            other => self.value(other, place),
        }
    }

    /// A node where a value is expected.
    fn value(&mut self, tree: &Tree, place: &Place) {
        match tree {
            Tree::Or(_) | Tree::And(_) | Tree::Not(_) => self.test(tree, place),
            Tree::Group(inner) if inner.is_value() => self.value(inner, place),
            Tree::Group(inner) => self.test(inner, place),
            Tree::Compare(_, left, right) => {
                self.value(left, place);
                self.value(right, place);
            }
            Tree::Text(test, left, right) => {
                self.value(left, place);
                match (&**right, test) {
                    (Tree::Literal(Literal::String(text)), TextTest::Contains) => {
                        self.mark(text, false);
                    }
                    (Tree::Literal(Literal::String(text)), TextTest::Icontains) => {
                        self.mark(text, true);
                    }
                    _ => self.value(right, place),
                }
            }
            Tree::Matches(value, pattern) => {
                self.value(value, place);
                self.mark_pattern(pattern);
            }
            Tree::In { value, .. } | Tree::Is { value, .. } | Tree::Negative(value) => {
                self.value(value, place);
            }
            Tree::Calculation(first, others) => {
                self.value(first, place);
                for (_, other) in others {
                    self.value(other, place);
                }
            }
            Tree::Meta(field) => self.meta(*field),
            Tree::Path(steps) => {
                self.has_path = true;
                // After the first field that is left out, nothing is added.
                if !self.reads.more
                    && let Some(steps) = place.path(steps)
                {
                    self.field(steps);
                }
            }
            Tree::Call(function, arguments) => self.call(*function, arguments, place),
            Tree::Literal(_) | Tree::Regex(_) => {}
        }
    }

    fn call(&mut self, function: Function, arguments: &[Tree], place: &Place) {
        self.value(&arguments[0], place);
        if function.tests_items() {
            self.test(&arguments[1], &place.items_of(&arguments[0]));
        }
    }

    fn field(&mut self, steps: Vec<FieldStep>) {
        let path = FieldPath(steps);
        let fields = &mut self.reads.fields;
        let alike = self.known.entry(self.hasher.hash_one(&path)).or_default();
        if alike.iter().any(|&at| fields[at] == path) {
            return;
        }
        let names = path.0.iter().map(|step| match step {
            FieldStep::Key(name) => name.len() + NAME_BYTES,
            _ => 0,
        });
        self.bytes += size_of_val(&path.0[..]) + names.sum::<usize>();
        if fields.len() == FIELDS_MAX || self.bytes > FIELDS_MAX_BYTES {
            self.reads.more = true;
            return;
        }
        alike.push(fields.len());
        fields.push(path);
    }

    fn meta(&mut self, field: MetaField) {
        if !self.reads.meta.contains(&field) {
            self.reads.meta.push(field);
        }
    }

    /// A text search. Outside `any`, `all` and `count` it reads the raw text.
    fn search(&mut self, place: &Place) {
        if matches!(place, Place::Record) {
            self.meta(MetaField::Raw);
        }
    }

    fn mark(&mut self, text: &str, ignore_case: bool) {
        self.highlights.push(Highlight::Text {
            text: text.to_owned(),
            ignore_case,
        });
    }

    fn mark_pattern(&mut self, pattern: &super::pattern::Pattern) {
        self.highlights.push(Highlight::Pattern {
            pattern: pattern.source.clone(),
            flags: pattern.flags.clone(),
        });
    }
}

impl Place {
    /// A path from the record on. `None` when it starts at a computed value.
    fn path(&self, steps: &[FieldStep]) -> Option<Vec<FieldStep>> {
        match self {
            Self::Record => Some(steps.to_vec()),
            Self::Items(items) => Some([items, steps].concat()),
            Self::Computed => None,
        }
    }

    /// Where the paths start that are tested on each item of `array`.
    fn items_of(&self, array: &Tree) -> Self {
        match array {
            Tree::Group(inner) => self.items_of(inner),
            Tree::Path(steps) => match self.path(steps) {
                Some(mut path) => {
                    // The values of a path with `[*]` are the items themselves.
                    if !steps.contains(&FieldStep::Each) {
                        path.push(FieldStep::Each);
                    }
                    Self::Items(path)
                }
                None => Self::Computed,
            },
            _ => Self::Computed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cond::stand_in::StandIn;
    use crate::cond::{compile, parse};

    fn of(text: &str) -> (Reads, Vec<Highlight>) {
        facts(&parse::<StandIn>(text).unwrap_or_else(|error| panic!("{text}: {error}")))
    }

    #[test]
    fn a_condition_reads_these_fields() {
        for (text, fields) in [
            ("a == b and a", vec!["a", "b"]),
            ("any(a, .)", vec!["a", "a[]"]),
            ("any(a, any(b, c))", vec!["a", "a[].b", "a[].b[].c"]),
            ("any((a), b)", vec!["a", "a[].b"]),
            // The values of the fan are the items.
            ("any(a[*].b, .c)", vec!["a[].b", "a[].b.c"]),
            ("any(lower(a[*]), . == \"x\")", vec!["a[]"]),
            ("any(5, b)", vec!["."]),
            ("(a + -b) * 2 in [1]", vec!["a", "b"]),
            ("type(a or not b) == \"boolean\"", vec!["a", "b"]),
            ("$line == 1", vec![]),
        ] {
            let found: Vec<_> = of(text).0.fields.iter().map(ToString::to_string).collect();
            assert_eq!(found, fields, "{text}");
        }
    }

    #[test]
    fn the_list_of_fields_has_a_limit() {
        let start = std::time::Instant::now();
        let names = |count: usize| {
            let names: Vec<_> = (0..count).map(|at| format!("f{at}")).collect();
            names.join(" or ")
        };
        let deep = vec!["a"; 200].join(".");
        let long = vec!["a"; 100_000].join(".");
        for (text, more) in [
            (format!("any({deep}, {})", names(5_000)), true),
            (names(FIELDS_MAX), false),
            (format!("{0} or {0}", names(FIELDS_MAX)), false),
            (names(FIELDS_MAX + 1), true),
            (long, true),
        ] {
            let condition = compile(&text).expect("it compiles");
            let reads = condition.reads();
            assert_eq!(reads.more, more);
            assert!(!reads.fields.is_empty() && reads.fields.len() <= FIELDS_MAX);
            let held = reads.fields.iter().map(|path| {
                let names = path.0.iter().map(|step| match step {
                    FieldStep::Key(name) => name.capacity(),
                    _ => 0,
                });
                size_of::<FieldPath>()
                    + path.0.capacity() * size_of::<FieldStep>()
                    + names.sum::<usize>()
            });
            let held: usize = held.sum();
            assert!(held < 2 * 1024 * 1024, "{held} bytes");
        }
        // What comes later is still looked at.
        let text = format!("{} or $line == 1 or \"x\"", names(FIELDS_MAX + 1));
        let (reads, marks) = of(&text);
        assert_eq!(reads.meta, [MetaField::Line, MetaField::Raw]);
        assert_eq!(marks.len(), 1);
        assert!(start.elapsed().as_secs() < 3, "{:?}", start.elapsed());
    }

    #[test]
    fn a_condition_reads_these_meta_fields() {
        for (text, meta) in [
            (
                "$key == \"a\" and $line > 1",
                vec![MetaField::Line, MetaField::Key],
            ),
            ("\"x\"", vec![MetaField::Raw]),
            ("not /x/", vec![MetaField::Raw]),
            ("any(a, \"x\")", vec![]),
            ("any(a, $bytes > 1)", vec![MetaField::Bytes]),
            ("\"x\" == a", vec![]),
        ] {
            assert_eq!(of(text).0.meta, meta, "{text}");
        }
    }

    #[test]
    fn these_texts_are_marked() {
        let shown = |text: &str| -> Vec<String> {
            let marks = of(text).1;
            let shown = marks.iter().map(|mark| match mark {
                Highlight::Text { text, ignore_case } => format!("{text} {ignore_case}"),
                Highlight::Pattern { pattern, flags } => format!("/{pattern}/{flags}"),
            });
            shown.collect()
        };
        assert_eq!(
            shown("\"a\" and msg icontains 'b' and x matches /c/i or not (/d/)"),
            ["a false", "b true", "/c/i", "/d/"]
        );
        assert_eq!(
            shown("any(x, \"a\\n\") and y contains \"b\""),
            ["a\n false", "b false"]
        );
        assert!(shown("a startswith \"x\" or a endswith \"y\" or a == \"z\"").is_empty());
        assert!(shown("a contains b or a contains 5 or len(\"x\") == 1").is_empty());
    }
}
