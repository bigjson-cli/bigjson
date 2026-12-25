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
