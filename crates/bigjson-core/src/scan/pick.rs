//! The paths of a [`Picker`](super::Picker) as a tree, and the walk along it.

use std::collections::HashMap;

use crate::cancel::Cancel;
use crate::kind::ValueKind;
use crate::limits::CHUNK_BYTES;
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

    pub(super) fn paths(&self) -> usize {
        self.paths
    }
}

/// What [`Walk::next`] came to.
pub(super) enum Reached {
    /// The end of a value that the paths start at. What they lead to in it was
    /// found.
    Value(Value),
    /// The end of the text.
    End,
    Fault(JsonError),
    /// The signal was set.
    Stopped,
}

/// Reads a text once and finds what the paths lead to.
pub(super) struct Walk<'a> {
    text: &'a [u8],
    machine: Machine,
    /// Asked before each further piece of the text.
    cancel: Option<&'a Cancel>,
    /// The end of the piece that is being read.
    end: usize,
    /// The depth of the values that the paths start at.
    root: u64,
    /// The values around the current place, from the outermost on, as far as the
    /// tree goes with them. A value at depth `root + n` is a child of the last
    /// of them only when there are `n`.
    open: Around,
    /// How many entries of what is found were written since the signal was
    /// asked.
    written: usize,
}

/// The signal is asked after so many. One name can stand for many paths, and it
/// can come again and again.
const WRITTEN_MAX: usize = 4_096;

/// The first values around a place, which most paths need no more of, are held
/// without memory of their own: to ask for it costs as much as reading a short
/// record.
#[derive(Default)]
struct Around {
    few: [Open; 3],
    more: Vec<Open>,
    count: usize,
}

impl Around {
    #[inline]
    fn push(&mut self, value: Open) {
        match self.few.get_mut(self.count) {
            Some(place) => *place = value,
            None => self.more.push(value),
        }
        self.count += 1;
    }

    #[inline]
    fn pop(&mut self) -> Option<Open> {
        self.count = self.count.checked_sub(1)?;
        self.few
            .get(self.count)
            .copied()
            .or_else(|| self.more.pop())
    }

    #[inline]
    fn last_mut(&mut self) -> Option<&mut Open> {
        let last = self.count.checked_sub(1)?;
        if last < self.few.len() {
            self.few.get_mut(last)
        } else {
            self.more.last_mut()
        }
    }
}

/// A value on the way that a node stands for.
#[derive(Clone, Copy)]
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

impl Default for Open {
    fn default() -> Self {
        Self {
            node: 0,
            start: 0,
            kind: ValueKind::Null,
            member: None,
            items: 0,
            passed: 0,
        }
    }
}

impl<'a> Walk<'a> {
    /// The paths start at the value of the text.
    pub(super) fn value(text: &'a [u8], cancel: Option<&'a Cancel>) -> Self {
        Self::new(text, cancel, 0)
    }

    /// The paths start at each item of the array in the text.
    pub(super) fn items(text: &'a [u8], cancel: Option<&'a Cancel>) -> Self {
        Self::new(text, cancel, 1)
    }

    fn new(text: &'a [u8], cancel: Option<&'a Cancel>, root: u64) -> Self {
        Self {
            text,
            machine: Machine::strict(0),
            cancel,
            end: next_end(text, 0),
            root,
            open: Around::default(),
            written: 0,
        }
    }

    /// Reads on to the end of the next value that the paths start at. `found`
    /// has one entry for each path, and nothing in it.
    #[inline]
    pub(super) fn next(&mut self, tree: &Tree, found: &mut [Option<Value>]) -> Reached {
        let (text, root) = (self.text, self.root);
        let open = &mut self.open;
        loop {
            let is_last = self.end == text.len();
            match self.machine.next(&text[..self.end], 0, is_last) {
                Step::Key { span, depth } if open.count as u64 + root == depth => {
                    if let Some(parent) = open.last_mut() {
                        let names = &tree.nodes[parent.node].names;
                        parent.member =
                            names.find(&text[span.range()], self.machine.name_is_plain());
                        // An earlier member with the name no longer counts.
                        if let Some(member) = parent.member {
                            let through = &tree.nodes[member].through;
                            for &path in through {
                                found[path] = None;
                            }
                            self.written += through.len();
                        } else {
                            self.machine.skip_plain_value(&text[..self.end], 0);
                        }
                    }
                }
                Step::Start { at, kind, depth } if open.count as u64 + root == depth => {
                    let node = match open.last_mut() {
                        None => Some(0),
                        Some(parent) if parent.kind == ValueKind::Object => parent.member,
                        Some(parent) => {
                            let position = parent.items;
                            parent.items += 1;
                            let next = tree.nodes[parent.node].positions.get(parent.passed);
                            let found = next.filter(|(at, _)| *at == position);
                            parent.passed += usize::from(found.is_some());
                            found.map(|&(_, child)| child)
                        }
                    };
                    if let Some(node) = node {
                        open.push(Open {
                            node,
                            start: at,
                            kind,
                            ..Open::default()
                        });
                    }
                }
                Step::End { at, depth } if open.count as u64 + root == depth + 1 => {
                    if let Some(open_value) = open.pop() {
                        let value = Value {
                            span: Span::new(open_value.start, at),
                            kind: open_value.kind,
                        };
                        for &path in &tree.nodes[open_value.node].ends {
                            found[path] = Some(value);
                        }
                        self.written += tree.nodes[open_value.node].ends.len();
                        if self.written >= WRITTEN_MAX {
                            self.written = 0;
                            if self.cancel.is_some_and(Cancel::is_cancelled) {
                                return Reached::Stopped;
                            }
                        }
                        if open.count == 0 {
                            return Reached::Value(value);
                        }
                    }
                }
                // Inside a value that no path leads to.
                Step::Key { .. } => {
                    self.machine.skip_plain_value(&text[..self.end], 0);
                }
                Step::More => {
                    if self.cancel.is_some_and(Cancel::is_cancelled) {
                        return Reached::Stopped;
                    }
                    self.end = next_end(text, self.end);
                }
                Step::Done => return Reached::End,
                Step::Fault(error) => return Reached::Fault(error),
                _ => {}
            }
        }
    }
}

/// The end of the piece that starts at `start`. Texts are read in pieces so that
/// the signal is asked between them.
pub(super) fn next_end(text: &[u8], start: usize) -> usize {
    let length = usize::try_from(CHUNK_BYTES).expect("a chunk is in memory");
    text.len().min(start + length)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::{Picker, children, children_within, validate, validate_within};

    fn key(name: &str) -> PathStep {
        PathStep::Key(name.to_owned())
    }

    /// The texts at some paths, picked with these paths alone and beside many
    /// others.
    fn picked(paths: &[Vec<PathStep>], text: &str) -> Vec<Option<String>> {
        let pick = |paths: &[Vec<PathStep>]| {
            let mut found = Vec::new();
            let result = Picker::new(paths).pick(text.as_bytes(), &mut found);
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
        let name = |at: usize| key(&format!("f{at}"));
        let position = |at: usize| PathStep::Position(at as u64);
        let steps: [&dyn Fn(usize) -> PathStep; 2] = [&name, &position];
        for step in steps {
            crate::growth::assert_grows_with_its_size(32_000, |count| {
                let paths: Vec<_> = (0..count).map(|at| vec![step(at)]).collect();
                let start = crate::growth::worked();
                let tree = Tree::new(&paths);
                let time = crate::growth::worked() - start;
                assert_eq!(tree.nodes.len(), count + 1);
                time
            });
        }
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

    #[test]
    fn items_are_picked_while_the_array_is_read() {
        let array = r#" [ {"a":1,"b":[7,8]}, 5, {"a":1,"\u0061":{"b":2}}, [{"a":3}], [], {}, "x",
            {"b":[[1],{"a":2}],"c":{"a":9}}, null ] "#;
        let paths = [
            vec![],
            vec![key("a")],
            vec![key("a"), key("b")],
            vec![key("b"), PathStep::Position(1)],
            vec![PathStep::Position(0), key("a")],
        ];
        let picker = Picker::new(&paths);
        let going = Cancel::new();
        let mut items = picker.items(array.as_bytes(), &going);
        let mut found = Vec::new();
        for child in children(array.as_bytes()) {
            let value = child.expect("it is valid").value;
            assert_eq!(items.next(&mut found), Some(value));
            let mut expected = Vec::new();
            let item = &array.as_bytes()[value.span.range()];
            picker.pick(item, &mut expected).expect("it is valid");
            let moved = expected.into_iter().map(|part| {
                part.map(|part: Value| Value {
                    span: part.span.moved(value.span.start),
                    ..part
                })
            });
            assert_eq!(found, moved.collect::<Vec<_>>());
        }
        assert_eq!(items.next(&mut found), None);
    }

    /// Strings, words and escapes that lie across the borders of the pieces.
    #[test]
    fn a_text_of_several_pieces_is_read_as_one() {
        let chunk = usize::try_from(CHUNK_BYTES).expect("it is small");
        for shift in 0..16 {
            let fill = " ".repeat(chunk - 40 + shift);
            let long = "é\\u0061".repeat(chunk / 6);
            let text = format!(
                r#"{{"b":{fill}"\u00e9\u00e9\u00e9",  "c":[true,false,-12.5e10],"a":"{long}","d":0}}"#
            );
            let found = picked(&["a", "b", "c", "d"].map(|name| vec![key(name)]), &text);
            assert_eq!(found[0].as_ref().map(String::len), Some(long.len() + 2));
            assert_eq!(found[1].as_deref(), Some(r#""\u00e9\u00e9\u00e9""#));
            assert_eq!(found[2].as_deref(), Some("[true,false,-12.5e10]"));
            assert_eq!(found[3].as_deref(), Some("0"));
        }
    }

    #[test]
    fn a_scan_asks_once_for_each_chunk() {
        let cancel = Cancel::new();
        cancel.cancel();
        let chunk = usize::try_from(CHUNK_BYTES).expect("it is small");
        // One long string, and many small values.
        for text in [
            format!("[\"{}\"]", "x".repeat(chunk)),
            format!("[{}1]", "1,".repeat(chunk / 2)),
        ] {
            let text = text.as_bytes();
            let picker = Picker::new(&[vec![key("a")]]);
            assert_eq!(picker.pick_within(text, &mut [None], &cancel), None);
            assert_eq!(validate_within(text, Some(&cancel)), None);
            assert!(children_within(text, Some(&cancel)).count() < chunk / 2);
            let mut items = picker.items(text, &cancel);
            let mut found = Vec::new();
            while items.next(&mut found).is_some() {}
            assert_eq!(found, []);

            let going = Cancel::new();
            assert_eq!(validate_within(text, Some(&going)), Some(validate(text)));
        }
        // A text of one piece is read to its end.
        assert_eq!(validate_within(b"1", Some(&cancel)), Some(validate(b"1")));
    }

    /// To clear what an earlier member led to is work too, and it does not grow
    /// with the text alone.
    #[test]
    fn doubled_names_with_many_paths_ask_the_signal() {
        let cancel = Cancel::new();
        cancel.cancel();
        let below = (0..5_000).map(|at| vec![key("a"), key(&format!("f{at}"))]);
        let at_one_place = vec![vec![key("a")]; 5_000];
        for paths in [below.collect(), at_one_place] {
            let picker = Picker::new(&paths);
            let text = format!(r#"{{{}"a":1}}"#, r#""a":1,"#.repeat(10));
            let mut found = vec![None; paths.len()];
            assert_eq!(
                picker.pick_within(text.as_bytes(), &mut found, &cancel),
                None
            );
            let going = Cancel::new();
            assert_eq!(
                picker.pick_within(text.as_bytes(), &mut found, &going),
                Some(Ok(()))
            );
        }
    }
}
