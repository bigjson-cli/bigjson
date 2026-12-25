//! The syntax tree made ready for testing records.
//!
//! Here it is decided for each node whether a test or a value is expected, and
//! the paths are shared out. A path is cut before its first `[*]` or negative
//! position. [`Outside::pick`] gets the part before it, once for all paths that
//! have the same; the rest is walked item by item.
//!
//! `P` is [`Outside::Picker`] everywhere.

use std::collections::HashMap;
use std::marker::PhantomData;
use std::mem::take;
use std::sync::Arc;

use memchr::memmem::Finder;

use super::MetaField;
use super::lexer::{Arithmetic, Comparison};
use super::outside::Outside;
use super::search::Search;
use super::tree::{Function, Kind, Literal, TextTest, Tree};
use crate::path::{FieldStep, PathStep};

/// A condition that is ready.
pub(super) struct Program<P> {
    pub(super) logic: Logic<P>,
    pub(super) scope: Scope<P>,
    /// Whether the result can depend on the record being valid.
    pub(super) checks: bool,
}

/// The paths that start at the same place: the record, or the item of one call
/// of `any`, `all` or `count`.
pub(super) struct Scope<P> {
    pub(super) picker: P,
    /// The parts of the paths that the picker gets, each once.
    pub(super) paths: Vec<Vec<PathStep>>,
}

/// Tests, joined.
pub(super) enum Logic<P> {
    Any(Vec<Logic<P>>),
    All(Vec<Logic<P>>),
    Not(Box<Logic<P>>),
    /// See [`Tree::Rest`].
    Rest(Box<Logic<P>>),
    Test(Box<Test<P>>),
}

/// The smallest part between `and`, `or`, `not` and the parentheses around them.
pub(super) struct Test<P> {
    pub(super) kind: TestKind<P>,
    /// `None` for a test inside another one. Whether it can be answered is
    /// decided once, for the whole outer test.
    pub(super) uses: Option<Uses>,
}

/// What stands anywhere in a test, whether it is looked at or not (Conditions
/// reference, section 11).
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Uses {
    /// A path.
    pub(super) path: bool,
    /// `$valid`, `$raw` or a text search.
    pub(super) content: bool,
    /// `$line`, `$bytes` or `$key`, which are known without the content.
    pub(super) place: bool,
}

pub(super) enum TestKind<P> {
    Compare(Comparison, Operand<P>, Operand<P>),
    In {
        value: Operand<P>,
        negated: bool,
        list: Vec<Literal>,
    },
    Text(TextTest, Operand<P>, Operand<P>),
    Matches(Operand<P>, Arc<Search>),
    Is {
        value: Operand<P>,
        negated: bool,
        kind: Kind,
    },
    /// A text alone.
    Search(Finder<'static>),
    /// A regular expression alone.
    SearchPattern(Arc<Search>),
    /// Any other value alone.
    Bare(Operand<P>),
}

pub(super) enum Operand<P> {
    Literal(Literal),
    /// A regular expression where a value is expected: it counts as missing.
    Missing,
    Meta(MetaField),
    Path {
        /// Which entry of [`Scope::paths`] the path starts with.
        start: usize,
        /// The steps after that.
        rest: Vec<FieldStep>,
    },
    /// A function of one value.
    Call(Function, Box<Operand<P>>),
    /// `any`, `all` or `count`.
    Items(Box<Items<P>>),
    Calculation(Box<Operand<P>>, Vec<(Arithmetic, Operand<P>)>),
    Negative(Box<Operand<P>>),
    /// A test where a value is expected: true or false.
    Logic(Box<Logic<P>>),
}

pub(super) struct Items<P> {
    pub(super) function: Function,
    pub(super) array: Operand<P>,
    pub(super) condition: Logic<P>,
    pub(super) scope: Scope<P>,
}

/// Makes a condition ready.
pub(super) fn program<O: Outside>(tree: &Tree) -> Program<O::Picker> {
    let mut builder = Builder::<O>::default();
    let logic = builder.logic(tree);
    Program {
        logic,
        checks: builder.checks,
        scope: builder.paths.scope::<O>(),
    }
}

/// The paths of a scope, with the place of each.
#[derive(Default)]
struct Paths(HashMap<Vec<PathStep>, usize>);

impl Paths {
    /// The place of a path, which is added when it is new.
    fn place(&mut self, path: Vec<PathStep>) -> usize {
        let next = self.0.len();
        *self.0.entry(path).or_insert(next)
    }

    fn scope<O: Outside>(self) -> Scope<O::Picker> {
        let mut paths: Vec<_> = self.0.into_iter().collect();
        paths.sort_unstable_by_key(|(_, place)| *place);
        let paths: Vec<_> = paths.into_iter().map(|(path, _)| path).collect();
        Scope {
            picker: O::picker(&paths),
            paths,
        }
    }
}

struct Builder<O> {
    /// The paths of the scope that is being built.
    paths: Paths,
    /// What the outermost test that is being built holds so far. `None` between
    /// the tests.
    uses: Option<Uses>,
    checks: bool,
    outside: PhantomData<O>,
}

impl<O> Default for Builder<O> {
    fn default() -> Self {
        Self {
            paths: Paths::default(),
            uses: None,
            checks: false,
            outside: PhantomData,
        }
    }
}

impl<O: Outside> Builder<O> {
    /// A node where a test is expected.
    fn logic(&mut self, tree: &Tree) -> Logic<O::Picker> {
        match tree {
            Tree::Or(parts) => Logic::Any(parts.iter().map(|part| self.logic(part)).collect()),
            Tree::And(parts) => Logic::All(parts.iter().map(|part| self.logic(part)).collect()),
            Tree::Not(inner) => Logic::Not(Box::new(self.logic(inner))),
            Tree::Rest(inner) => Logic::Rest(Box::new(self.logic(inner))),
            Tree::Group(inner) => self.logic(inner),
            other => Logic::Test(Box::new(self.test(other))),
        }
    }

    fn test(&mut self, tree: &Tree) -> Test<O::Picker> {
        if self.uses.is_some() {
            return Test {
                kind: self.test_kind(tree),
                uses: None,
            };
        }
        self.uses = Some(Uses::default());
        Test {
            kind: self.test_kind(tree),
            uses: self.uses.take(),
        }
    }

    /// Notes something that the outermost test holds.
    fn note(&mut self, change: impl FnOnce(&mut Uses)) {
        if let Some(uses) = &mut self.uses {
            change(uses);
        }
    }

    fn test_kind(&mut self, tree: &Tree) -> TestKind<O::Picker> {
        match tree {
            Tree::Compare(comparison, left, right) => {
                TestKind::Compare(*comparison, self.operand(left), self.operand(right))
            }
            Tree::In {
                value,
                negated,
                list,
            } => TestKind::In {
                value: self.operand(value),
                negated: *negated,
                list: list.clone(),
            },
            Tree::Text(test, left, right) => {
                TestKind::Text(*test, self.operand(left), self.operand(right))
            }
            Tree::Matches(value, pattern) => {
                TestKind::Matches(self.operand(value), pattern.search.clone())
            }
            Tree::Is {
                value,
                negated,
                kind,
            } => TestKind::Is {
                value: self.operand(value),
                negated: *negated,
                kind: *kind,
            },
            Tree::Literal(Literal::String(text)) => {
                self.note(|uses| uses.content = true);
                TestKind::Search(Finder::new(text).into_owned())
            }
            Tree::Regex(pattern) => {
                self.note(|uses| uses.content = true);
                TestKind::SearchPattern(pattern.search.clone())
            }
            other => TestKind::Bare(self.operand(other)),
        }
    }

    /// A node where a value is expected.
    fn operand(&mut self, tree: &Tree) -> Operand<O::Picker> {
        match tree {
            Tree::Literal(literal) => Operand::Literal(literal.clone()),
            Tree::Regex(_) => Operand::Missing,
            Tree::Meta(field) => {
                self.checks |= *field == MetaField::Valid;
                self.note(|uses| match field {
                    MetaField::Valid | MetaField::Raw => uses.content = true,
                    MetaField::Line | MetaField::Bytes | MetaField::Key => uses.place = true,
                });
                Operand::Meta(*field)
            }
            Tree::Path(steps) => self.path(steps),
            Tree::Call(function, arguments) if function.tests_items() => {
                self.items(*function, arguments)
            }
            Tree::Call(function, arguments) => {
                Operand::Call(*function, Box::new(self.operand(&arguments[0])))
            }
            Tree::Calculation(first, others) => self.calculation(first, others),
            Tree::Negative(inner) => Operand::Negative(Box::new(self.operand(inner))),
            Tree::Group(inner) if inner.is_value() => self.operand(inner),
            other => Operand::Logic(Box::new(self.logic(other))),
        }
    }

    /// A loop and no iterator, because calculations can be nested deeply and each
    /// level of an iterator needs its place on the stack.
    fn calculation(&mut self, first: &Tree, others: &[(Arithmetic, Tree)]) -> Operand<O::Picker> {
        let first = Box::new(self.operand(first));
        let mut ready = Vec::with_capacity(others.len());
        for (operator, other) in others {
            ready.push((*operator, self.operand(other)));
        }
        Operand::Calculation(first, ready)
    }

    fn path(&mut self, steps: &[FieldStep]) -> Operand<O::Picker> {
        self.note(|uses| uses.path = true);
        self.checks = true;
        let picked = |step: &FieldStep| match step {
            FieldStep::Key(name) => Some(PathStep::Key(name.clone())),
            FieldStep::Position(at) => u64::try_from(*at).ok().map(PathStep::Position),
            FieldStep::Each => None,
        };
        let start: Vec<_> = steps.iter().map_while(picked).collect();
        let rest = steps[start.len()..].to_vec();
        Operand::Path {
            start: self.paths.place(start),
            rest,
        }
    }

    fn items(&mut self, function: Function, arguments: &[Tree]) -> Operand<O::Picker> {
        let array = self.operand(&arguments[0]);
        let around = take(&mut self.paths);
        let condition = self.logic(&arguments[1]);
        let paths = std::mem::replace(&mut self.paths, around);
        Operand::Items(Box::new(Items {
            function,
            array,
            condition,
            scope: paths.scope::<O>(),
        }))
    }
}
