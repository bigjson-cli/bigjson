//! Which indexed field serves which path of a condition, and which tests can be
//! answered from them.

use super::Plan;
use crate::cond::MetaField;
use crate::cond::program::{Each, Logic, Operand, Program, Test, TestKind};
use crate::path::{FieldPath, FieldStep, PathStep};

/// The indexed field that a path starts with.
pub(super) struct Served {
    /// Its place in the list that [`Condition::plan`](crate::cond::Condition::plan)
    /// was given.
    pub(super) field: usize,
    /// The steps from its value on. None when the path is that field.
    pub(super) rest: Vec<FieldStep>,
}

/// What the tests of a condition read, joined as the tests are.
pub(super) enum Part {
    Any(Vec<Part>),
    All(Vec<Part>),
    Not(Box<Part>),
    Rest(Box<Part>),
    Test(Reads),
}

/// What a test reads.
#[derive(Default)]
pub(super) struct Reads {
    /// Something that no index has: a path without one, the text of the record, or its
    /// key. Then the rest does not matter.
    pub(super) record: bool,
    /// The paths that start at the record, by their places in the program.
    pub(super) paths: Vec<usize>,
    /// The fields that serve them, going up.
    pub(super) fields: Vec<usize>,
    /// `$line`.
    pub(super) line: bool,
    /// `$bytes`.
    pub(super) bytes: bool,
}

pub(super) fn plan<P>(program: &Program<P>, fields: &[FieldPath]) -> Option<Plan> {
    let fields: Vec<_> = fields.iter().map(steps).collect();
    let paths = program.scope.paths.iter();
    let paths: Vec<_> = paths.map(|path| serve(path, &fields)).collect();
    let mut planner = Planner {
        paths: &paths,
        fields: Vec::new(),
    };
    let logic = planner.logic(&program.logic);
    let mut fields = planner.fields;
    fields.sort_unstable();
    fields.dedup();
    (!fields.is_empty()).then_some(Plan {
        fields,
        paths,
        logic,
    })
}

/// The steps to a field, when they lead to at most one value.
fn steps(field: &FieldPath) -> Option<Vec<PathStep>> {
    let step = |step: &FieldStep| match step {
        FieldStep::Key(name) => Some(PathStep::Key(name.clone())),
        FieldStep::Position(at) => u64::try_from(*at).ok().map(PathStep::Position),
        FieldStep::Each => None,
    };
    field.0.iter().map(step).collect()
}

/// The longest field that the path starts with.
fn serve(path: &[PathStep], fields: &[Option<Vec<PathStep>>]) -> Option<Served> {
    let fields = fields.iter().enumerate();
    let fields = fields.filter_map(|(field, steps)| Some((field, steps.as_deref()?)));
    let (field, steps) = fields
        .filter(|(_, steps)| path.starts_with(steps))
        .max_by_key(|(_, steps)| steps.len())?;
    let rest = path[steps.len()..].iter().map(|step| match step {
        PathStep::Key(name) => FieldStep::Key(name.clone()),
        // It was made from such a number.
        PathStep::Position(at) => FieldStep::Position(i64::try_from(*at).unwrap_or(i64::MAX)),
    });
    Some(Served {
        field,
        rest: rest.collect(),
    })
}

struct Planner<'a> {
    paths: &'a [Option<Served>],
    /// Those of all tests that can be answered.
    fields: Vec<usize>,
}

impl Planner<'_> {
    fn logic<P>(&mut self, logic: &Logic<P>) -> Part {
        match logic {
            Logic::Any(parts) => Part::Any(parts.iter().map(|part| self.logic(part)).collect()),
            Logic::All(parts) => Part::All(parts.iter().map(|part| self.logic(part)).collect()),
            Logic::Not(inner) => Part::Not(Box::new(self.logic(inner))),
            Logic::Rest(inner) => Part::Rest(Box::new(self.logic(inner))),
            Logic::Test(test) => Part::Test(self.test(test)),
        }
    }

    fn test<P>(&mut self, test: &Test<P>) -> Reads {
        let mut reads = Reads::default();
        reads.test(&test.kind, false);
        reads.paths.sort_unstable();
        reads.paths.dedup();
        for &path in &reads.paths {
            match &self.paths[path] {
                Some(served) => reads.fields.push(served.field),
                None => reads.record = true,
            }
        }
        reads.fields.sort_unstable();
        reads.fields.dedup();
        if !reads.record {
            self.fields.extend(&reads.fields);
        }
        reads
    }
}

/// `in_item`: inside the second argument of `any`, `all`, `count` or `sum`. A path and a
/// text search look at the item there, but `$raw` and `$record` are still the record.
impl Reads {
    fn logic<P>(&mut self, logic: &Logic<P>, in_item: bool) {
        match logic {
            Logic::Any(parts) | Logic::All(parts) => {
                for part in parts {
                    self.logic(part, in_item);
                }
            }
            Logic::Not(inner) | Logic::Rest(inner) => self.logic(inner, in_item),
            Logic::Test(test) => self.test(&test.kind, in_item),
        }
    }

    fn test<P>(&mut self, test: &TestKind<P>, in_item: bool) {
        match test {
            TestKind::Compare(_, left, right) | TestKind::Text(_, left, right) => {
                self.operand(left, in_item);
                self.operand(right, in_item);
            }
            TestKind::In { value, .. }
            | TestKind::Matches(value, _)
            | TestKind::Is { value, .. }
            | TestKind::Bare(value) => self.operand(value, in_item),
            TestKind::Search(_) | TestKind::SearchPattern(_) | TestKind::Seen(_) => {
                self.record |= !in_item;
            }
            TestKind::SeenIn { key, value, .. } => {
                self.record |= key.is_some();
                self.operand(value, in_item);
            }
        }
    }

    fn operand<P>(&mut self, operand: &Operand<P>, in_item: bool) {
        match operand {
            Operand::Literal(_)
            | Operand::Missing
            | Operand::Item(_)
            | Operand::Meta(MetaField::Valid) => {}
            Operand::Meta(MetaField::Line) => self.line = true,
            Operand::Meta(MetaField::Bytes) => self.bytes = true,
            // Only a query has names, and no index serves one.
            Operand::Meta(MetaField::Raw | MetaField::Key) | Operand::OfName { .. } => {
                self.record = true;
            }
            Operand::OfRecord { start, .. } => self.paths.push(*start),
            Operand::Path { start, .. } => {
                if !in_item {
                    self.paths.push(*start);
                }
            }
            Operand::Call(_, value) | Operand::Negative(value) | Operand::Inside(value, _) => {
                self.operand(value, in_item);
            }
            Operand::Items(items) => {
                self.operand(&items.array, in_item);
                match &items.each {
                    Each::Test(logic) => self.logic(logic, true),
                    Each::Add(value) => self.operand(value, true),
                }
            }
            Operand::Calculation(first, others) => {
                self.operand(first, in_item);
                for (_, other) in others {
                    self.operand(other, in_item);
                }
            }
            Operand::Logic(logic) => self.logic(logic, in_item),
        }
    }
}
