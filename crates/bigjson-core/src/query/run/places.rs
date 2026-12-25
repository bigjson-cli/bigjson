//! Which fields of a record a query reads, found once for all records.
//!
//! A chain that begins with the record, such as `r.a.b[0].trim()`, begins with links that a
//! [`Picker`](crate::scan::Picker) can follow: members and positions that the text of the
//! query fixes. The picker finds all of them in one walk over the record.

use std::collections::HashMap;

use crate::path::PathStep;
use crate::query::tree::{Expr, Link, LinkKind, Member, Node, StepKind, Tree};

/// Where a chain goes on, for each chain that begins with the record.
pub(super) struct Place {
    /// Where the first link of the chain begins in the text. No other chain has it.
    link: usize,
    /// The path that was picked.
    pub(super) path: usize,
    /// How many links it stands for.
    pub(super) links: usize,
    /// The path up to the first position in it, and its number of links. A position can
    /// mean a character of a text, which no picker finds: when the path leads to nothing, the
    /// links are followed from here.
    pub(super) before: Option<(usize, usize)>,
}

/// What a query reads.
#[derive(Default)]
pub(super) struct Places {
    /// Each once.
    pub(super) paths: Vec<Vec<PathStep>>,
    known: HashMap<Vec<PathStep>, usize>,
    /// In the order of the text.
    places: Vec<Place>,
    /// The path of the record itself, when the query needs it.
    pub(super) record: Option<usize>,
}

impl Places {
    pub(super) fn of(tree: &Tree) -> Self {
        let mut places = Self::default();
        let mut hands_on = true;
        for step in &tree.steps {
            places.visit(&step.function.body);
            if step.kind != StepKind::Filter {
                // The steps behind it do not see the record any more.
                hands_on = false;
                break;
            }
        }
        if hands_on {
            places.needs_record();
        }
        places.places.sort_unstable_by_key(|place| place.link);
        places.known = HashMap::new();
        places
    }

    /// The place of a chain, by its first link.
    pub(super) fn find(&self, links: &[Link]) -> Option<&Place> {
        let link = links.first()?.start;
        let found = self.places.binary_search_by_key(&link, |place| place.link);
        found.ok().map(|at| &self.places[at])
    }

    fn needs_record(&mut self) {
        let record = self.path(Vec::new());
        self.record = Some(record);
    }

    fn path(&mut self, path: Vec<PathStep>) -> usize {
        let next = self.paths.len();
        let index = *self.known.entry(path.clone()).or_insert(next);
        if index == next {
            self.paths.push(path);
        }
        index
    }

    /// Calls itself only for the levels of the text.
    fn visit(&mut self, node: &Node) {
        let mut is_picked = false;
        match &node.expr {
            Expr::Name(0) => self.needs_record(),
            Expr::Chain(first, links) if matches!(first.expr, Expr::Name(0)) => {
                is_picked = self.follow(links);
            }
            _ => {}
        }
        node.each_child(&mut |child| {
            // The first child of a chain is what it begins with.
            if !std::mem::take(&mut is_picked) {
                self.visit(child);
            }
        });
    }

    /// `false` when the first link cannot be picked.
    fn follow(&mut self, links: &[Link]) -> bool {
        let steps: Vec<_> = links.iter().map_while(step).collect();
        let count = steps.len();
        if count == 0 {
            return false;
        }
        let position = steps
            .iter()
            .position(|step| matches!(step, PathStep::Position(_)));
        let before = position.map(|at| (self.path(steps[..at].to_vec()), at));
        let path = self.path(steps);
        self.places.push(Place {
            link: links[0].start,
            path,
            links: count,
            before,
        });
        true
    }
}

/// The step of a path that a link is. `length` can be that of a list or a text.
fn step(link: &Link) -> Option<PathStep> {
    match &link.kind {
        LinkKind::Member(name) if name != "length" => Some(PathStep::Key(name.clone())),
        LinkKind::At(node) => match &node.expr {
            Expr::Number(number) => {
                let position = u64::try_from(number.position()?).ok()?;
                Some(PathStep::Position(position))
            }
            _ => None,
        },
        _ => None,
    }
}

/// Finds the objects of a text whose members all have names of their own and no `...`
/// among them, by their places in the text, which go up. Their members need no comparing.
pub(super) fn plain_objects(tree: &Tree) -> Vec<usize> {
    fn visit(node: &Node, plain: &mut Vec<usize>) {
        if let Expr::Object(members) = &node.expr {
            let names = members.iter().map(|member| match member {
                Member::Named(name, _) => Some(name.as_str()),
                Member::Spread(_) => None,
            });
            let names: Option<Vec<&str>> = names.collect();
            if let Some(mut names) = names {
                names.sort_unstable();
                if names.windows(2).all(|pair| pair[0] != pair[1]) {
                    plain.push(node.start);
                }
            }
        }
        node.each_child(&mut |child| visit(child, plain));
    }
    let mut plain = Vec::new();
    for step in &tree.steps {
        visit(&step.function.body, &mut plain);
    }
    plain.sort_unstable();
    plain
}
