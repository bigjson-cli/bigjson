//! The paths of a [`Picker`](super::Picker) as a tree, and the walk along it.

use crate::kind::ValueKind;
use crate::path::PathStep;
use crate::scan::machine::{Machine, Step};
use crate::scan::text::is_name;
use crate::scan::{JsonError, Value};
use crate::span::Span;

/// All paths. Two that begin alike share the nodes of their beginning.
pub(super) struct Tree {
    /// The first one is the whole value.
    nodes: Vec<Node>,
    paths: usize,
}

/// A place in a value that a path leads to or through.
#[derive(Default)]
struct Node {
    names: Vec<(String, usize)>,
    positions: Vec<(u64, usize)>,
    /// The paths that end here.
    ends: Vec<usize>,
    /// The paths that end here or further on.
    through: Vec<usize>,
}

/// A value on the way that a node stands for.
struct Open {
    node: usize,
    start: u64,
    kind: ValueKind,
    /// The node of the member whose name was read last.
    member: Option<usize>,
    /// Items that have started.
    items: u64,
}

impl Tree {
    pub(super) fn new(paths: &[Vec<PathStep>]) -> Self {
        let mut tree = Self {
            nodes: vec![Node::default()],
            paths: paths.len(),
        };
        for (index, path) in paths.iter().enumerate() {
            let mut node = 0;
            tree.nodes[node].through.push(index);
            for step in path {
                node = tree.child(node, step);
                tree.nodes[node].through.push(index);
            }
            tree.nodes[node].ends.push(index);
        }
        tree
    }

    /// The node one step from another. It is made when it is not there.
    fn child(&mut self, parent: usize, step: &PathStep) -> usize {
        let new = self.nodes.len();
        let node = &mut self.nodes[parent];
        let child = match step {
            PathStep::Key(name) => find(&node.names, |known| known == name),
            PathStep::Position(position) => find(&node.positions, |known| known == position),
        };
        if let Some(child) = child {
            return child;
        }
        match step {
            PathStep::Key(name) => node.names.push((name.clone(), new)),
            PathStep::Position(position) => node.positions.push((*position, new)),
        }
        self.nodes.push(Node::default());
        new
    }

    pub(super) fn pick(
        &self,
        text: &[u8],
        found: &mut Vec<Option<Value>>,
    ) -> Result<(), JsonError> {
        found.clear();
        found.resize(self.paths, None);
        let result = self.walk(text, found);
        if result.is_err() {
            found.clear();
        }
        result
    }

    fn walk(&self, text: &[u8], found: &mut [Option<Value>]) -> Result<(), JsonError> {
        let mut machine = Machine::strict(0);
        // The values around the current place, from the outermost on, as far as
        // the tree goes with them. A value at depth `n` is a child of the last
        // of them only when there are `n`.
        let mut open: Vec<Open> = Vec::new();
        loop {
            match machine.next(text, 0, true) {
                Step::Key { span, depth } if open.len() as u64 == depth => {
                    if let Some(parent) = open.last_mut() {
                        let names = &self.nodes[parent.node].names;
                        parent.member = find(names, |name| is_name(&text[span.range()], name));
                        // An earlier member with the name no longer counts.
                        for &path in parent.member.iter().flat_map(|&at| &self.nodes[at].through) {
                            found[path] = None;
                        }
                    }
                }
                Step::Start { at, kind, depth } if open.len() as u64 == depth => {
                    let node = match open.last_mut() {
                        None => Some(0),
                        Some(parent) if parent.kind == ValueKind::Object => parent.member,
                        Some(parent) => {
                            let position = parent.items;
                            parent.items += 1;
                            find(&self.nodes[parent.node].positions, |&at| at == position)
                        }
                    };
                    open.extend(node.map(|node| Open {
                        node,
                        start: at,
                        kind,
                        member: None,
                        items: 0,
                    }));
                }
                Step::End { at, depth } if open.len() as u64 == depth + 1 => {
                    if let Some(value) = open.pop() {
                        for &path in &self.nodes[value.node].ends {
                            found[path] = Some(Value {
                                span: Span::new(value.start, at),
                                kind: value.kind,
                            });
                        }
                    }
                }
                Step::Done => return Ok(()),
                Step::Fault(error) => return Err(error),
                _ => {}
            }
        }
    }
}

fn find<T>(children: &[(T, usize)], is: impl Fn(&T) -> bool) -> Option<usize> {
    children
        .iter()
        .find(|(step, _)| is(step))
        .map(|&(_, child)| child)
}
