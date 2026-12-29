//! Which fields of a record a query reads, found once for all records.
//!
//! A chain that begins with the record, such as `r.a.b[0].trim()`, begins with links that a
//! [`Picker`](crate::scan::Picker) can follow: members and positions that the text of the
//! query fixes. The picker finds all of them in one walk over the record.

use std::collections::HashMap;

use crate::path::PathStep;
use crate::query::tree::{Condition, Does, Expr, Link, LinkKind, Member, Node, Step, Tree};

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

/// What a condition reads that is picked: its paths, by their places in [`Places::paths`].
#[derive(Default)]
pub(super) struct OfCondition {
    /// For each path of the record.
    pub(super) record: Vec<usize>,
    /// For each path that begins at a name, when that is the name of a step and has the record.
    pub(super) names: Vec<Option<usize>>,
}

/// What a query reads.
#[derive(Default)]
pub(super) struct Places {
    /// Each once.
    pub(super) paths: Vec<Vec<PathStep>>,
    known: HashMap<Vec<PathStep>, usize>,
    /// In the order of the text.
    places: Vec<Place>,
    /// By [`Condition::index`].
    conditions: Vec<OfCondition>,
    /// The path of the record itself, when the query needs it.
    pub(super) record: Option<usize>,
}

impl Places {
    pub(super) fn of(tree: &Tree) -> Self {
        let mut places = Self::default();
        // The steps behind a function do not get the record any more. But a condition can read
        // it everywhere.
        let mut gets_record = true;
        for step in &tree.steps {
            match &step.does {
                Does::Filter(condition) => places.read(condition, gets_record),
                Does::Map(function) | Does::FlatMap(function) => {
                    places.visit(&function.body, gets_record);
                    gets_record = false;
                }
            }
        }
        if gets_record {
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

    /// What is picked for a condition.
    pub(super) fn of_condition(&self, condition: &Condition) -> &OfCondition {
        &self.conditions[condition.index]
    }

    /// `gets_record`: whether the outermost name is the record.
    fn read(&mut self, condition: &Condition, gets_record: bool) {
        let record = condition.inner.record_paths().iter();
        let record = record.map(|path| self.path(path.clone())).collect();
        let names = condition.reads_of_names();
        let names = names.map(|(name, steps)| {
            let is_record = gets_record && name == 0;
            is_record.then(|| self.path(steps.to_vec()))
        });
        let names = names.collect();
        let known = self.conditions.len().max(condition.index + 1);
        self.conditions.resize_with(known, OfCondition::default);
        self.conditions[condition.index] = OfCondition { record, names };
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
    fn visit(&mut self, node: &Node, gets_record: bool) {
        let mut is_picked = false;
        match &node.expr {
            Expr::Name(0) if gets_record => self.needs_record(),
            Expr::Chain(first, links) => {
                if gets_record && matches!(first.expr, Expr::Name(0)) {
                    is_picked = self.follow(links);
                }
                for link in links {
                    if let LinkKind::Keep(_, condition) = &link.kind {
                        self.read(condition, gets_record);
                    }
                }
            }
            _ => {}
        }
        node.each_child(&mut |child| {
            // The first child of a chain is what it begins with.
            if !std::mem::take(&mut is_picked) {
                self.visit(child, gets_record);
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
    for function in tree.steps.iter().filter_map(Step::function) {
        visit(&function.body, &mut plain);
    }
    plain.sort_unstable();
    plain
}
