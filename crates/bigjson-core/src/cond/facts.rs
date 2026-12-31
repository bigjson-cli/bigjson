//! What a condition reads, and the texts to mark in the view.

use std::collections::HashMap;

use super::tree::{Function, Literal, Origin, TextTest, Tree};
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
    facts.test(tree, Place::Record);
    // A path that starts at a computed value reads no field of its own, and one
    // that is longer than the limit is not listed. Both still make the result
    // depend on whether the record is valid.
    if facts.has_path && facts.reads.fields.is_empty() {
        facts.reads.fields.push(FieldPath::default());
    }
    facts.reads.meta.sort_by_key(|field| *field as u8);
    (facts.reads, facts.highlights)
}

/// The meta fields that a condition reads whose `.` is something else than the record.
pub(super) fn meta_of_value(tree: &Tree) -> Vec<MetaField> {
    let mut facts = Facts::default();
    facts.test(tree, Place::Computed);
    facts.reads.meta.sort_by_key(|field| *field as u8);
    facts.reads.meta
}

#[derive(Default)]
struct Facts<'t> {
    reads: Reads,
    paths: Paths<'t>,
    /// The memory that the fields need.
    bytes: usize,
    highlights: Vec<Highlight>,
    has_path: bool,
}

/// Where the paths of a condition start.
#[derive(Clone, Copy)]
enum Place {
    Record,
    /// At the items of `any`, `all`, `count` or `sum`, which this path of [`Paths`]
    /// leads to. Those of an object have the same path as those of an array.
    Items(usize),
    /// At items that are not values of the record, such as those of
    /// `lower(tags[*])`.
    Computed,
}

/// Where a path begins that stands at this place.
fn begin(origin: &Origin, place: Place) -> Place {
    match origin {
        Origin::Item => place,
        Origin::Record => Place::Record,
        Origin::Name(_) | Origin::Json(_) => Place::Computed,
    }
}

/// The paths of a condition as a tree, in which paths that begin alike share
/// their beginning. A path inside `any` begins with all of the path around it,
/// so to write it out for each name would need time and memory for the square of
/// the text.
struct Paths<'t> {
    /// The first one is the path without steps.
    nodes: Vec<Node<'t>>,
    /// The node one step from another.
    next: HashMap<(usize, &'t FieldStep), usize>,
}

struct Node<'t> {
    /// The last step, and the path before it.
    last: Option<(usize, &'t FieldStep)>,
    /// The memory that the path needs when it is written out.
    bytes: usize,
    /// Whether it is one of the fields.
    is_field: bool,
}

impl Default for Paths<'_> {
    fn default() -> Self {
        let root = Node {
            last: None,
            bytes: 0,
            is_field: false,
        };
        Self {
            nodes: vec![root],
            next: HashMap::new(),
        }
    }
}

impl<'t> Paths<'t> {
    /// The path that goes on from another with these steps.
    fn go(&mut self, from: usize, steps: &'t [FieldStep]) -> usize {
        steps.iter().fold(from, |from, step| {
            *self.next.entry((from, step)).or_insert_with(|| {
                let name = match step {
                    FieldStep::Key(name) => name.len() + NAME_BYTES,
                    _ => 0,
                };
                self.nodes.push(Node {
                    last: Some((from, step)),
                    bytes: self.nodes[from].bytes + size_of::<FieldStep>() + name,
                    is_field: false,
                });
                self.nodes.len() - 1
            })
        })
    }

    fn written_out(&self, path: usize) -> FieldPath {
        let last = |path: usize| self.nodes[path].last;
        let back = std::iter::successors(last(path), |&(before, _)| last(before));
        let mut steps: Vec<_> = back.map(|(_, step)| step.clone()).collect();
        steps.reverse();
        steps.shrink_to_fit();
        FieldPath(steps)
    }
}

impl<'t> Facts<'t> {
    /// A node where a test is expected.
    fn test(&mut self, tree: &'t Tree, place: Place) {
        match tree {
            Tree::Or(parts) | Tree::And(parts) => {
                for part in parts {
                    self.test(part, place);
                }
            }
            Tree::Not(inner) | Tree::Rest(inner) | Tree::Group(inner) => self.test(inner, place),
            Tree::Literal(Literal::String(text)) => {
                self.search(place);
                self.mark(text, false);
            }
            Tree::Regex(pattern) => {
                self.search(place);
                self.mark_pattern(pattern);
            }
            Tree::Seen(text, _) => {
                self.search(place);
                self.meta(MetaField::Key);
                self.mark(text, true);
            }
            Tree::SeenIn(seen) => {
                self.value(&seen.value, place);
                if seen.key.is_some() {
                    self.meta(MetaField::Key);
                }
                self.mark(&seen.text, true);
            }
            other => self.value(other, place),
        }
    }

    /// A node where a value is expected.
    fn value(&mut self, tree: &'t Tree, place: Place) {
        match tree {
            Tree::Or(_) | Tree::And(_) | Tree::Not(_) | Tree::Rest(_) => self.test(tree, place),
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
            Tree::Path(origin, steps) => {
                if let Origin::Json(call) = origin {
                    // It reads what the text comes from.
                    return self.value(call, place);
                }
                self.has_path = true;
                if let Some(path) = self.path(steps, begin(origin, place)) {
                    self.field(path);
                }
            }
            Tree::Call(function, arguments) => self.call(*function, arguments, place),
            Tree::Literal(_) | Tree::Regex(_) | Tree::Item(_) => {}
            // They only stand where a test is expected.
            Tree::Seen(..) | Tree::SeenIn(_) => {}
        }
    }

    fn call(&mut self, function: Function, arguments: &'t [Tree], place: Place) {
        self.value(&arguments[0], place);
        if function.goes_over_items() {
            let items = self.items_of(&arguments[0], place);
            if function == Function::Sum {
                self.value(&arguments[1], items);
            } else {
                self.test(&arguments[1], items);
            }
        }
    }

    /// A path from the record on. `None` when it starts at a computed value, and
    /// after the first field that is left out: nothing is added then.
    fn path(&mut self, steps: &'t [FieldStep], place: Place) -> Option<usize> {
        // Such a path is not listed, so it need not be known.
        self.reads.more |=
            size_of_val(steps) > FIELDS_MAX_BYTES && !matches!(place, Place::Computed);
        if self.reads.more {
            return None;
        }
        let start = match place {
            Place::Record => 0,
            Place::Items(items) => items,
            Place::Computed => return None,
        };
        Some(self.paths.go(start, steps))
    }

    /// Where the paths start that are tested on each item of `array`.
    fn items_of(&mut self, array: &'t Tree, place: Place) -> Place {
        let (origin, steps) = match array {
            Tree::Group(inner) => return self.items_of(inner, place),
            Tree::Path(origin, steps) => (origin, steps),
            _ => return Place::Computed,
        };
        // The values of a path with `[*]` are the items themselves.
        let each: &[FieldStep] = if steps.contains(&FieldStep::Each) {
            &[]
        } else {
            &[FieldStep::Each]
        };
        let start = begin(origin, place);
        self.path(steps, start).map_or(Place::Computed, |path| {
            Place::Items(self.paths.go(path, each))
        })
    }

    fn field(&mut self, path: usize) {
        let node = &mut self.paths.nodes[path];
        if std::mem::replace(&mut node.is_field, true) {
            return;
        }
        self.bytes += node.bytes;
        if self.reads.fields.len() == FIELDS_MAX || self.bytes > FIELDS_MAX_BYTES {
            self.reads.more = true;
            return;
        }
        self.reads.fields.push(self.paths.written_out(path));
    }

    fn meta(&mut self, field: MetaField) {
        if !self.reads.meta.contains(&field) {
            self.reads.meta.push(field);
        }
    }

    /// A text search. Outside `any`, `all` and `count` it reads the raw text.
    fn search(&mut self, place: Place) {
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
            // The record from inside of a call.
            (
                "any(items, owner == $record.user)",
                vec!["items", "items[].owner", "user"],
            ),
            ("any(a, any($record.b, c))", vec!["a", "b", "b[].c"]),
            ("any(a, any($record.b, $record.c.d))", vec!["a", "b", "c.d"]),
            ("any(5, $record)", vec!["."]),
            ("$record.a", vec!["a"]),
            ("sum(a, b * $index)", vec!["a", "a[].b"]),
            (".[0].a", vec![".[0].a"]),
            // What stands in the text is no field.
            ("json(p).a == 1 and json(p.q)[0]", vec!["p", "p.q"]),
            ("any(json(p).items, qty > $record.min)", vec!["p", "min"]),
            ("json($raw).a == 1", vec![]),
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
        assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
    }

    /// Names below a long path, once each and again and again. Written out, the
    /// paths here have thousands of millions of steps.
    #[test]
    fn long_paths_are_not_written_out_for_each_name() {
        let path = vec!["a"; 10_000].join(".");
        for inner in ["b", "any(b, c) or .", "any(., any(., .))"] {
            let text = format!("any({path}, {})", vec![inner; 20_000].join(" or "));
            let tree = parse::<StandIn>(&text).expect("it compiles");
            let mut found = Facts::default();
            found.test(&tree, Place::Record);
            assert_eq!(found.reads.fields.len(), 2, "{inner}");
            assert!(found.paths.nodes.len() < 10_010, "{inner}");
        }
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
            (
                "json($raw).a and any(a, sum($record.b, $line))",
                vec![MetaField::Line, MetaField::Raw],
            ),
            ("any(a, $index == 1 and $name == \"b\")", vec![]),
            // A text alone is a value there, and no search.
            ("sum(a, \"x\") == 1", vec![]),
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
        // In the text of JSON and in an item that is added.
        assert_eq!(shown("json(a).b contains \"c\""), ["c false"]);
        assert!(shown("sum(a, \"x\") == 1").is_empty());
        assert!(shown("a contains b or a contains 5 or len(\"x\") == 1").is_empty());
    }
}
