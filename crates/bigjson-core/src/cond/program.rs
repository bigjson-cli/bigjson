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
use std::sync::Arc;

use memchr::memmem::Finder;

use super::MetaField;
use super::lexer::{Arithmetic, Comparison};
use super::outside::Outside;
use super::search::Search;
use super::tree::{Function, ItemField, Kind, Literal, Origin, TextTest, Tree};
use crate::path::{FieldStep, PathStep};

/// A condition that is ready.
pub(super) struct Program<P> {
    pub(super) logic: Logic<P>,
    /// The paths that start at the record, also those inside of calls.
    pub(super) scope: Scope<P>,
    /// Those that start at the value that the condition looks at, when that is something
    /// else than the record.
    pub(super) value: Option<Scope<P>>,
    /// Those that start at the names around the condition, each once.
    pub(super) names: Vec<NamePath>,
    /// Whether the result can depend on the record being valid.
    pub(super) checks: bool,
    /// The searches in one value that must all find something for the condition to be true.
    pub(super) sought: Vec<Sought>,
}

/// A search in one value: what a record must have before its fields are looked for.
pub(super) struct Sought {
    pub(super) key: Option<String>,
    pub(super) search: Arc<Search>,
}

/// The paths that start at the same place: the record, or the item of one call
/// of `any`, `all`, `count` or `sum`.
pub(super) struct Scope<P> {
    pub(super) picker: P,
    /// The parts of the paths that the picker gets, each once.
    pub(super) paths: Vec<Vec<PathStep>>,
}

/// What a condition of a query reads of a name that holds around it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NamePath {
    /// The place of the name among those that hold, from the inside.
    pub(crate) name: usize,
    /// The steps to the value that is needed, up to the first `[*]` or negative position.
    pub(crate) steps: Vec<PathStep>,
    /// The name also stands there without any step behind it.
    pub(crate) is_alone: bool,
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
    /// `$valid`, `$raw` or a text search. The search of the page can still find its text in
    /// the key.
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
    /// See [`Tree::Seen`].
    Seen(Arc<Search>),
    /// See [`SeenIn`](super::tree::SeenIn).
    SeenIn {
        key: Option<String>,
        value: Operand<P>,
        search: Arc<Search>,
    },
    /// Any other value alone.
    Bare(Operand<P>),
}

pub(super) enum Operand<P> {
    Literal(Literal),
    /// A regular expression where a value is expected: it counts as missing.
    Missing,
    Meta(MetaField),
    Item(ItemField),
    Path {
        /// Which entry of [`Scope::paths`] the path starts with.
        start: usize,
        /// The steps after that.
        rest: Vec<FieldStep>,
    },
    /// The same from the record on, inside of a call.
    OfRecord {
        start: usize,
        rest: Vec<FieldStep>,
    },
    /// The same from a name on. `start` is an entry of [`Program::names`].
    OfName {
        start: usize,
        rest: Vec<FieldStep>,
    },
    /// Steps into each value of an operand.
    Inside(Box<Operand<P>>, Vec<FieldStep>),
    /// A function of one value.
    Call(Function, Box<Operand<P>>),
    /// `any`, `all`, `count` or `sum`.
    Items(Box<Items<P>>),
    Calculation(Box<Operand<P>>, Vec<(Arithmetic, Operand<P>)>),
    Negative(Box<Operand<P>>),
    /// A test where a value is expected: true or false.
    Logic(Box<Logic<P>>),
}

impl<P> Operand<P> {
    /// Whether another test stands in it. Its value is a small one then: a truth value or
    /// a number, or a text of one.
    pub(super) fn holds_a_test(&self) -> bool {
        let mut inner = self;
        while let Self::Call(_, value) | Self::Inside(value, _) = inner {
            inner = value;
        }
        matches!(inner, Self::Items(_) | Self::Logic(_))
    }
}

pub(super) struct Items<P> {
    pub(super) function: Function,
    pub(super) array: Operand<P>,
    pub(super) each: Each<P>,
    pub(super) scope: Scope<P>,
}

/// What is worked out for each item.
pub(super) enum Each<P> {
    Test(Logic<P>),
    /// A value to add.
    Add(Operand<P>),
}

/// Makes a condition ready.
pub(super) fn program<O: Outside>(tree: &Tree) -> Program<O::Picker> {
    built::<O>(tree, false)
}

/// The same for a condition whose `.` is something else than the record.
pub(super) fn program_of_value<O: Outside>(tree: &Tree) -> Program<O::Picker> {
    built::<O>(tree, true)
}

fn built<O: Outside>(tree: &Tree, has_value: bool) -> Program<O::Picker> {
    let mut builder = Builder::<O>::default();
    if has_value {
        builder.inside.push(Paths::default());
    }
    let logic = builder.logic(tree);
    let value = builder.inside.pop();
    let mut names: Vec<_> = builder.names.into_iter().collect();
    names.sort_unstable_by_key(|(_, (place, _))| *place);
    let names = names
        .into_iter()
        .map(|((name, steps), (_, is_alone))| NamePath {
            name,
            steps,
            is_alone,
        });
    Program {
        logic,
        value: value.map(Paths::scope::<O>),
        scope: builder.record.scope::<O>(),
        names: names.collect(),
        checks: builder.checks,
        sought: sought(tree),
    }
}

fn sought(tree: &Tree) -> Vec<Sought> {
    let parts = match tree {
        Tree::And(parts) => &parts[..],
        one => std::slice::from_ref(one),
    };
    let sought = parts.iter().filter_map(|part| match part {
        Tree::SeenIn(seen) => Some(Sought {
            key: seen.key.clone(),
            search: seen.pattern.search.clone(),
        }),
        _ => None,
    });
    sought.collect()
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
    /// The paths that start at the record.
    record: Paths,
    /// Those of the scopes that are being built inside of it, the innermost last.
    inside: Vec<Paths>,
    /// The paths that start at names: the place of each, and whether one of them has no
    /// step at all.
    names: HashMap<(usize, Vec<PathStep>), (usize, bool)>,
    /// What the outermost test that is being built holds so far. `None` between
    /// the tests.
    uses: Option<Uses>,
    checks: bool,
    outside: PhantomData<O>,
}

impl<O> Default for Builder<O> {
    fn default() -> Self {
        Self {
            record: Paths::default(),
            inside: Vec::new(),
            names: HashMap::new(),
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
            Tree::Seen(_, pattern) => {
                self.note(|uses| uses.content = true);
                TestKind::Seen(pattern.search.clone())
            }
            Tree::SeenIn(seen) => TestKind::SeenIn {
                key: seen.key.clone(),
                value: self.operand(&seen.value),
                search: seen.pattern.search.clone(),
            },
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
            Tree::Item(field) => Operand::Item(*field),
            Tree::Path(origin, steps) => self.path(origin, steps),
            Tree::Call(function, arguments) if function.goes_over_items() => {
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

    fn path(&mut self, origin: &Origin, steps: &[FieldStep]) -> Operand<O::Picker> {
        if let Origin::Json(call) = origin {
            // The steps read nothing of the record. What the text comes from can be a path.
            return Operand::Inside(Box::new(self.operand(call)), steps.to_vec());
        }
        self.note(|uses| uses.path = true);
        self.checks = true;
        let picked = |step: &FieldStep| match step {
            FieldStep::Key(name) => Some(PathStep::Key(name.clone())),
            FieldStep::Position(at) => u64::try_from(*at).ok().map(PathStep::Position),
            FieldStep::Each => None,
        };
        let start: Vec<_> = steps.iter().map_while(picked).collect();
        let rest = steps[start.len()..].to_vec();
        match origin {
            Origin::Name(name) => {
                let next = self.names.len();
                let known = self.names.entry((*name, start));
                let (start, is_alone) = known.or_insert((next, false));
                *is_alone |= steps.is_empty();
                Operand::OfName {
                    start: *start,
                    rest,
                }
            }
            Origin::Record => Operand::OfRecord {
                start: self.record.place(start),
                rest,
            },
            _ => {
                let paths = self.inside.last_mut().unwrap_or(&mut self.record);
                let start = paths.place(start);
                Operand::Path { start, rest }
            }
        }
    }

    fn items(&mut self, function: Function, arguments: &[Tree]) -> Operand<O::Picker> {
        let array = self.operand(&arguments[0]);
        self.inside.push(Paths::default());
        let each = if function == Function::Sum {
            Each::Add(self.operand(&arguments[1]))
        } else {
            Each::Test(self.logic(&arguments[1]))
        };
        let paths = self.inside.pop().unwrap_or_default();
        Operand::Items(Box::new(Items {
            function,
            array,
            each,
            scope: paths.scope::<O>(),
        }))
    }
}
