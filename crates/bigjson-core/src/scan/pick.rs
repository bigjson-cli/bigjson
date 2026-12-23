//! The paths of a [`Picker`](super::Picker) as a tree, and the walk along it.

use std::collections::HashMap;

use crate::kind::ValueKind;
use crate::path::PathStep;
use crate::scan::machine::{Machine, Step};
use crate::scan::names::Names;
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
    names: Names,
    /// In the order of the positions.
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
    /// How many positions of the node lie before the next item.
    passed: usize,
}

impl Tree {
    pub(super) fn new(paths: &[Vec<PathStep>]) -> Self {
        let mut tree = Self {
            nodes: vec![Node::default()],
            paths: paths.len(),
        };
        // The child of each node at each position.
        let mut positions = HashMap::new();
        for (index, path) in paths.iter().enumerate() {
            let mut node = 0;
            tree.nodes[node].through.push(index);
            for step in path {
                let new = tree.nodes.len();
                let known = match step {
                    PathStep::Key(name) => tree.nodes[node].names.find_text(name.as_bytes()),
                    PathStep::Position(at) => positions.get(&(node, *at)).copied(),
                };
                node = known.unwrap_or_else(|| {
                    match step {
                        PathStep::Key(name) => tree.nodes[node].names.add(name, new),
                        PathStep::Position(at) => {
                            positions.insert((node, *at), new);
                            tree.nodes[node].positions.push((*at, new));
                        }
                    }
                    tree.nodes.push(Node::default());
                    new
                });
                tree.nodes[node].through.push(index);
            }
            tree.nodes[node].ends.push(index);
        }
        for node in &mut tree.nodes {
            node.positions.sort_unstable();
        }
        tree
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
                        parent.member = names.find(&text[span.range()], machine.name_is_plain());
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
                            let next = self.nodes[parent.node].positions.get(parent.passed);
                            let found = next.filter(|(at, _)| *at == position);
                            parent.passed += usize::from(found.is_some());
                            found.map(|&(_, child)| child)
                        }
                    };
                    open.extend(node.map(|node| Open {
                        node,
                        start: at,
                        kind,
                        member: None,
                        items: 0,
                        passed: 0,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str) -> PathStep {
        PathStep::Key(name.to_owned())
    }

    /// The texts at some paths, picked with these paths alone and beside many
    /// others.
    fn picked(paths: &[Vec<PathStep>], text: &str) -> Vec<Option<String>> {
        let pick = |paths: &[Vec<PathStep>]| {
            let mut found = Vec::new();
            let result = Tree::new(paths).pick(text.as_bytes(), &mut found);
            result.unwrap_or_else(|error| panic!("{text}: {error}"));
            let texts = found.iter().map(|value| {
                let value = value.as_ref()?;
                Some(text[value.span.range()].to_owned())
            });
            texts.collect::<Vec<_>>()
        };
        let alone = pick(paths);
        let others = (0..100).map(|at| vec![key(&format!("other {at}"))]);
        let many: Vec<_> = paths.iter().cloned().chain(others).collect();
        let mut beside = pick(&many);
        assert!(beside.drain(paths.len()..).all(|other| other.is_none()));
        assert_eq!(alone, beside);
        alone
    }

    #[test]
    fn many_paths_are_made_quickly() {
        let start = std::time::Instant::now();
        let names = (0..100_000).map(|at| vec![key(&format!("f{at}"))]);
        let positions = (0..100_000).map(|at| vec![PathStep::Position(at)]);
        for paths in [names.collect::<Vec<_>>(), positions.collect()] {
            assert_eq!(Tree::new(&paths).nodes.len(), 100_001);
        }
        assert!(start.elapsed().as_secs() < 3, "{:?}", start.elapsed());
    }

    #[test]
    fn a_name_with_escapes_is_found() {
        let paths = [vec![key("a\"b")], vec![key("é")]];
        for name in [r#""a\"b""#, r#""\u0061\"b""#] {
            let found = picked(&paths, &format!("{{{name}:1}}"));
            assert_eq!(found, [Some("1".to_owned()), None], "{name}");
        }
        for name in [r#""\u00e9""#, r#""é""#] {
            let found = picked(&paths, &format!("{{{name}:1}}"));
            assert_eq!(found, [None, Some("1".to_owned())], "{name}");
        }
    }

    #[test]
    fn a_name_is_not_the_text_of_an_escape() {
        let paths = [vec![key(r"\u0061")], vec![key("a")]];
        let found = picked(&paths, r#"{"\u0061":1}"#);
        assert_eq!(found, [None, Some("1".to_owned())]);
        let found = picked(&paths, r#"{"\\u0061":1}"#);
        assert_eq!(found, [Some("1".to_owned()), None]);
    }

    #[test]
    fn names_of_equal_length_differ() {
        let paths = ["aaaa", "aaab", "baaa"].map(|name| vec![key(name)]);
        let found = picked(&paths, r#"{"baaa":3,"aaab":2,"aaaa":1,"abaa":4}"#);
        assert_eq!(found, ["1", "2", "3"].map(|value| Some(value.to_owned())));
    }

    #[test]
    fn positions_are_found_in_any_order() {
        let paths = [7, 0, 3, 0, 9].map(|at| vec![PathStep::Position(at)]);
        let found = picked(&paths, "[10,11,12,13,14,15,16,17]");
        let expected = [Some("17"), Some("10"), Some("13"), Some("10"), None];
        assert_eq!(found, expected.map(|value| value.map(str::to_owned)));
    }
}
