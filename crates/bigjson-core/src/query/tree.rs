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

#![allow(
    dead_code,
    reason = "reading, running and analysing need different parts"
)]

use crate::cond::{Arithmetic, Kind, MetaField, Number, Pattern};

pub(super) struct Tree {
    pub(super) steps: Vec<Step>,
}
/// `.map(r => …)` behind the `$`.
pub(super) struct Step {
    pub(super) kind: StepKind,
    pub(super) function: Function,
    /// The name of the step in the text.
    pub(super) start: usize,
    pub(super) end: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StepKind {
    Filter,
    Map,
    FlatMap,
}

/// An arrow function. Its names are the last ones of those that its body sees.
pub(super) struct Function {
    pub(super) names: usize,
    pub(super) body: Box<Node>,
}
pub(super) struct Node {
    pub(super) expr: Expr,
    pub(super) start: usize,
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
    Every,
    Filter,
    Find,
    FlatMap,
    Map,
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
    /// the links of a chain, and the bodies of functions.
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
            LinkKind::Member(_) => {}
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

impl Tree {
    /// Whether a value of the query reads `$line`.
    pub(super) fn reads_the_number(&self) -> bool {
        let is_line = |node: &Node| matches!(node.expr, Expr::Meta(MetaField::Line));
        self.steps
            .iter()
            .any(|step| step.function.body.holds(&is_line))
    }

    /// Whether the record itself stands where it is needed as a whole (Queries reference,
    /// 14.3). It is the name of a step as long as all steps before it are filters.
    pub(super) fn needs_whole_record(&self) -> bool {
        for step in &self.steps {
            if step.function.body.holds(&takes_the_record_apart) {
                return true;
            }
            if step.kind != StepKind::Filter {
                break;
            }
        }
        false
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
                Some(LinkKind::Method(..) | LinkKind::Each(..) | LinkKind::Reduce(..)) => true,
            };
            let is_argument = |link: &Link| match &link.kind {
                LinkKind::Method(_, arguments) => arguments.iter().any(is_record),
                LinkKind::Reduce(_, Some(start)) => is_record(start),
                _ => false,
            };
            is_whole && is_record(first) || links.iter().any(is_argument)
        }
        _ => false,
    }
}
