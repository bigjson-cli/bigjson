//! The syntax tree of a query (Queries reference, "Grammar").
//!
//! `parser` makes it, `run` runs it, `columns` and `analysis` look at it. Places are bytes
//! of the text.
//!
//! **Chains are flat.** `a + a + a`, `&&`, `||`, `??` and `r.a.b[0].trim()` are lists and not
//! boxes inside boxes: a text of [`QUERY_MAX_BYTES`](crate::limits::QUERY_MAX_BYTES) holds
//! more than 100,000 links, and they do not count as levels. Whoever reads, runs, looks at
//! or drops the tree goes over a chain with a loop, and calls itself only for the levels
//! that [`QUERY_MAX_DEPTH`](crate::limits::QUERY_MAX_DEPTH) counts.
//!
//! **Places.** Parentheses around a value leave no node. The place of a value alone is that of
//! the value; a node of several parts goes from the first token of the first part to the last
//! token of the last one, with the parentheses of its parts.
//!
//! A template without `${…}` stays an [`Expr::Template`], with one part or, when it is
//! empty, with none.
//!
//! `length` is a [`LinkKind::Member`] with the name `length`: what it means is decided when
//! the value is there. `r[-1]` is an [`LinkKind::At`] with a [`Expr::Negative`].

use crate::cond::inside::Inner;
use crate::cond::{Arithmetic, Kind, MetaField, Number, Pattern};
use crate::path::PathStep;

pub(super) struct Tree {
    pub(super) steps: Vec<Step>,
}
/// `.map(r => …)` or `.filter(…)` behind the `$`.
pub(super) struct Step {
    pub(super) does: Does,
    /// The name of the step in the text.
    pub(super) start: usize,
    pub(super) end: usize,
}
pub(super) enum Does {
    /// Boxed, as in a link: there can be 100,000 of those, and most are small.
    Filter(Box<Condition>),
    Map(Function),
    FlatMap(Function),
}

/// What stands in the `( )` of `filter`, `some`, `every` and `find`.
pub(super) struct Condition {
    pub(super) inner: Inner,
    /// Those that it tests with.
    pub(super) patterns: Vec<Pattern>,
    /// How many conditions stand before it in the text.
    pub(super) index: usize,
    /// How many names hold around it.
    pub(super) names: usize,
    /// Whether it is that of a step that gets the record.
    pub(super) is_of_record: bool,
}

/// An arrow function. Its names are the last ones of those that its body sees.
pub(super) struct Function {
    pub(super) names: usize,
    pub(super) body: Box<Node>,
}
pub(super) struct Node {
    pub(super) expr: Expr,
    pub(super) start: usize,
    #[cfg_attr(not(test), expect(dead_code, reason = "only the tests ask for it"))]
    pub(super) end: usize,
}
pub(super) enum Expr {
    Undefined,
    Null,
    Boolean(bool),
    Number(Number),
    Text(String),
    Template(Vec<Part>),
    List(Vec<Item>),
    Object(Vec<Member>),
    /// `Line`, `Key` or `Bytes`.
    Meta(MetaField),
    /// The place of a name among those that hold here, from the outside: 0 is that of
    /// the step.
    Name(usize),
    /// `r.a[0].trim().b`: a value, and what is done with it from the left. At least one link.
    Chain(Box<Node>, Vec<Link>),
    Not(Box<Node>),
    Negative(Box<Node>),
    /// `a + b - c`, `a * b / c`: from the left. At least one more.
    Calculation(Box<Node>, Vec<(Arithmetic, Node)>),
    Test(Test, Box<[Node; 2]>),
    /// `a && b && c`: at least two, as for the next two.
    And(Vec<Node>),
    Or(Vec<Node>),
    /// `a ?? b ?? c`.
    Else(Vec<Node>),
    /// `c ? a : b`.
    Choice(Box<[Node; 3]>),
    Call(Call, Vec<Node>),
    Is(Box<Node>, Kind),
    Matches(Pattern, Box<Node>),
}
/// One link of a chain.
pub(super) struct Link {
    pub(super) kind: LinkKind,
    /// From its `.`, `?.` or `[`.
    pub(super) start: usize,
    #[cfg_attr(not(test), expect(dead_code, reason = "only the tests ask for it"))]
    pub(super) end: usize,
}
pub(super) enum LinkKind {
    /// `.a`, `["a"]`.
    Member(String),
    /// `[x]`, also `[0]`.
    At(Node),
    Method(Method, Vec<Node>),
    /// A method that asks a function about each item.
    Each(Each, Function),
    /// A method that asks a condition about each item.
    Keep(Keep, Box<Condition>),
    Reduce(Function, Option<Node>),
}
pub(super) enum Part {
    Text(String),
    Value(Node),
}
pub(super) enum Item {
    One(Node),
    Spread(Node),
}
pub(super) enum Member {
    Named(String, Node),
    Spread(Node),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Test {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    In,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Method {
    At,
    Concat,
    EndsWith,
    Includes,
    Join,
    PadStart,
    ReplaceAll,
    Slice,
    Split,
    StartsWith,
    ToLowerCase,
    ToUpperCase,
    Trim,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Each {
    FlatMap,
    Map,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Keep {
    Every,
    Filter,
    Find,
    Some,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Call {
    Number,
    String,
    ArrayIsArray,
    JsonParse,
    JsonStringify,
    ObjectEntries,
    ObjectFromEntries,
    ObjectKeys,
    ObjectValues,
    MathAbs,
    MathCeil,
    MathFloor,
    MathMax,
    MathMin,
    MathRound,
    MathTrunc,
}

impl Node {
    /// Shows every node directly inside of this one, in the order of the text: also those in
    /// the links of a chain, and the bodies of functions. A condition has none.
    pub(super) fn each_child<'a>(&'a self, see: &mut dyn FnMut(&'a Node)) {
        match &self.expr {
            Expr::Undefined
            | Expr::Null
            | Expr::Boolean(_)
            | Expr::Number(_)
            | Expr::Text(_)
            | Expr::Meta(_)
            | Expr::Name(_) => {}
            Expr::Template(parts) => {
                for part in parts {
                    if let Part::Value(node) = part {
                        see(node);
                    }
                }
            }
            Expr::List(items) => {
                for item in items {
                    let (Item::One(node) | Item::Spread(node)) = item;
                    see(node);
                }
            }
            Expr::Object(members) => {
                for member in members {
                    let (Member::Named(_, node) | Member::Spread(node)) = member;
                    see(node);
                }
            }
            Expr::Chain(first, links) => {
                see(first);
                for link in links {
                    link.each_child(see);
                }
            }
            Expr::Not(node) | Expr::Negative(node) | Expr::Is(node, _) | Expr::Matches(_, node) => {
                see(node);
            }
            Expr::Calculation(first, others) => {
                see(first);
                others.iter().for_each(|(_, node)| see(node));
            }
            Expr::Test(_, sides) => sides.iter().for_each(see),
            Expr::And(parts) | Expr::Or(parts) | Expr::Else(parts) | Expr::Call(_, parts) => {
                parts.iter().for_each(see);
            }
            Expr::Choice(parts) => parts.iter().for_each(see),
        }
    }

    /// Whether this node or one inside of it passes a test.
    pub(super) fn holds(&self, test: &dyn Fn(&Node) -> bool) -> bool {
        let mut found = test(self);
        if !found {
            self.each_child(&mut |child| found = found || child.holds(test));
        }
        found
    }
}

impl Link {
    fn each_child<'a>(&'a self, see: &mut dyn FnMut(&'a Node)) {
        match &self.kind {
            LinkKind::Member(_) | LinkKind::Keep(..) => {}
            LinkKind::At(node) => see(node),
            LinkKind::Method(_, arguments) => arguments.iter().for_each(see),
            LinkKind::Each(_, function) => see(&function.body),
            LinkKind::Reduce(function, start) => {
                see(&function.body);
                if let Some(start) = start {
                    see(start);
                }
            }
        }
    }
}

impl Condition {
    /// What it reads of the names around it: the place of each name as [`Expr::Name`] has it,
    /// and the steps behind it.
    pub(super) fn reads_of_names(&self) -> impl Iterator<Item = (usize, &[PathStep])> {
        let paths = self.inner.name_paths().iter();
        // It counts them from the inside.
        paths.map(|path| (self.names - 1 - path.name, &path.steps[..]))
    }

    fn reads_the_number(&self) -> bool {
        self.inner.meta().contains(&MetaField::Line)
    }

    /// Whether the name of the step stands in it alone, without a step behind it.
    fn takes_the_record(&self) -> bool {
        let mut paths = self.inner.name_paths().iter();
        paths.any(|path| path.is_alone && self.names - 1 - path.name == 0)
    }
}

impl Step {
    /// `None` for a filter.
    pub(super) fn function(&self) -> Option<&Function> {
        match &self.does {
            Does::Filter(_) => None,
            Does::Map(function) | Does::FlatMap(function) => Some(function),
        }
    }
}

impl Tree {
    /// Whether a value or a condition of the query reads `$line`.
    pub(super) fn reads_the_number(&self) -> bool {
        let is_line = |node: &Node| match &node.expr {
            Expr::Meta(MetaField::Line) => true,
            Expr::Chain(_, links) => links.iter().any(|link| match &link.kind {
                LinkKind::Keep(_, condition) => condition.reads_the_number(),
                _ => false,
            }),
            _ => false,
        };
        self.steps.iter().any(|step| match &step.does {
            Does::Filter(condition) => condition.reads_the_number(),
            Does::Map(function) | Does::FlatMap(function) => function.body.holds(&is_line),
        })
    }

    /// Whether the record itself stands where it is needed as a whole (Queries reference,
    /// 14.3). It is the name of a step as long as all steps before it are filters.
    pub(super) fn needs_whole_record(&self) -> bool {
        // A filter is tested on the text of the record, as that of the filter bar is.
        let shapes = self.steps.iter().find_map(Step::function);
        shapes.is_some_and(|function| function.body.holds(&takes_the_record_apart))
    }
}

/// Whether the name of the step stands directly in a node where all of it is looked at.
fn takes_the_record_apart(node: &Node) -> bool {
    let is_record = |node: &Node| matches!(node.expr, Expr::Name(0));
    match &node.expr {
        Expr::Template(parts) => parts
            .iter()
            .any(|part| matches!(part, Part::Value(value) if is_record(value))),
        Expr::List(items) => items
            .iter()
            .any(|item| matches!(item, Item::Spread(value) if is_record(value))),
        Expr::Object(members) => members
            .iter()
            .any(|member| matches!(member, Member::Spread(value) if is_record(value))),
        Expr::Calculation(first, others) => {
            is_record(first) || others.iter().any(|(_, other)| is_record(other))
        }
        Expr::Test(_, sides) => sides.iter().any(is_record),
        Expr::Call(_, arguments) => arguments.iter().any(is_record),
        Expr::Is(value, _) | Expr::Matches(_, value) => is_record(value),
        Expr::Chain(first, links) => {
            let is_whole = match links.first().map(|link| &link.kind) {
                None | Some(LinkKind::Member(_)) => false,
                Some(LinkKind::At(position)) => !matches!(position.expr, Expr::Number(_)),
                Some(
                    LinkKind::Method(..)
                    | LinkKind::Each(..)
                    | LinkKind::Keep(..)
                    | LinkKind::Reduce(..),
                ) => true,
            };
            let is_argument = |link: &Link| match &link.kind {
                LinkKind::Method(_, arguments) => arguments.iter().any(is_record),
                LinkKind::Reduce(_, Some(start)) => is_record(start),
                LinkKind::Keep(_, condition) => condition.takes_the_record(),
                _ => false,
            };
            is_whole && is_record(first) || links.iter().any(is_argument)
        }
        _ => false,
    }
}
