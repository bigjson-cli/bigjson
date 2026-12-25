//! What is known of a value before the cursor (Queries reference, 15.2).
//!
//! It is found from the end of the value to its start, and only for a value that somebody
//! asks for. A name leads to the value that its function is given, and that one can hold
//! names again; a budget and a depth end that for a text that is made to go on for long.

use std::cell::Cell;
use std::collections::HashMap;
use std::collections::hash_map::Entry;

use super::structure::{Link, Role, Structure};
use super::work::count;
use crate::path::FieldStep;
use crate::profile::{Field, Profile, SeenType};

/// How many steps are taken for one analysis, besides some for each token and field. A text
/// can ask for the same value over and over. Beyond it nothing is known.
const BUDGET: usize = 50_000;

/// How many steps for each token and each field.
const BUDGET_FOR_EACH: usize = 4;

/// What it costs to look at a name: 1, and more for a long one.
fn price(name: &str) -> usize {
    1 + name.len() / 16
}

/// How often a name can lead to another value.
const DEPTH_MAX: usize = 200;

/// What is known of a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Known {
    Nothing,
    /// The values of a field: its place in [`Fields`].
    Field(usize),
    /// `{…}` in the text: the place of its `{`.
    Object(usize),
    /// A list that was made, with its items.
    List(Box<Known>),
}

// ------------------------------------------------------------------ the profile

/// The fields of a profile as a tree. The record is the first one.
pub(super) struct Fields<'a> {
    nodes: Vec<Node<'a>>,
    places: HashMap<(usize, Step<'a>), usize>,
    /// The price of all their names.
    price: usize,
}

struct Node<'a> {
    /// `None` for one that the profile does not list: the record, and the items of a list
    /// when fields inside of them are listed.
    field: Option<&'a Field>,
    /// Those with a name, in their order.
    members: Vec<(&'a str, usize)>,
}

/// `None` leads to the items of a list.
type Step<'a> = Option<&'a str>;

impl<'a> Fields<'a> {
    /// Goes over the profile once.
    pub(super) fn new(profile: &'a Profile) -> Self {
        let mut fields = Self {
            nodes: vec![Node {
                field: None,
                members: Vec::new(),
            }],
            places: HashMap::with_capacity(profile.fields.len()),
            price: 0,
        };
        // The way to the field before: the next one mostly begins as it does.
        let mut way: Vec<(Step<'a>, usize)> = Vec::new();
        for field in &profile.fields {
            let steps = field.path.0.iter().map(|step| match step {
                FieldStep::Key(name) => Some(name.as_str()),
                FieldStep::Each | FieldStep::Position(_) => None,
            });
            let mut depth = 0;
            for step in steps {
                if way.get(depth).is_none_or(|(known, _)| *known != step) {
                    way.truncate(depth);
                    let parent = way.last().map_or(0, |(_, node)| *node);
                    way.push((step, fields.enter(parent, step)));
                }
                depth += 1;
            }
            way.truncate(depth);
            if let Some((_, node)) = way.last() {
                fields.nodes[*node].field = Some(field);
            }
        }
        fields
    }

    fn enter(&mut self, parent: usize, step: Step<'a>) -> usize {
        match self.places.entry((parent, step)) {
            Entry::Occupied(place) => *place.get(),
            Entry::Vacant(place) => {
                let node = self.nodes.len();
                place.insert(node);
                self.nodes.push(Node {
                    field: None,
                    members: Vec::new(),
                });
                self.price += step.map_or(1, price);
                if let Some(name) = step {
                    self.nodes[parent].members.push((name, node));
                }
                node
            }
        }
    }

    pub(super) fn field(&self, node: usize) -> Option<&'a Field> {
        self.nodes[node].field
    }

    fn members(&self, node: usize) -> &[(&'a str, usize)] {
        &self.nodes[node].members
    }

    fn inside(&self, node: usize, step: Step<'_>) -> Known {
        let place = self.places.get(&(node, step));
        place.map_or(Known::Nothing, |node| Known::Field(*node))
    }

    fn kinds(&self, node: usize) -> Kinds {
        let has = |kind: SeenType| {
            let types = self.nodes[node].field.map_or(&[][..], |field| &field.types);
            types.iter().any(|(seen, _)| *seen == kind)
        };
        let has_items = self.places.contains_key(&(node, None));
        let is_listed = self.nodes[node].field.is_some();
        // Nothing is seen in the records.
        let is_open = !is_listed && !has_items && self.nodes[node].members.is_empty();
        Kinds {
            is_list: is_open || has_items || has(SeenType::Array),
            is_text: is_open || has(SeenType::String),
        }
    }
}

/// Which methods a value has: those of a list, those of a text, or both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Kinds {
    pub(super) is_list: bool,
    pub(super) is_text: bool,
}

// ------------------------------------------------------------------- the values

/// Finds what is known of the values in a text.
pub(super) struct Finder<'a> {
    pub(super) structure: &'a Structure<'a>,
    pub(super) fields: Option<&'a Fields<'a>>,
    left: Cell<usize>,
}

/// Where the value of a member comes from.
#[derive(Clone, Copy)]
pub(super) enum Source {
    Field(usize),
    /// The first token of the value in the text, and the one behind it.
    Text(usize, usize),
}

/// A part of a made object.
enum Part<'a> {
    Named(&'a str, Source),
    /// `...x`, with the tokens of `x`.
    Spread(usize, usize),
}

impl<'a> Finder<'a> {
    pub(super) fn new(structure: &'a Structure<'a>, fields: Option<&'a Fields<'a>>) -> Self {
        let names = fields.map_or(0, |fields| fields.price);
        let all = structure.len() + price(structure.text) + names;
        Self {
            structure,
            fields,
            left: Cell::new(BUDGET + BUDGET_FOR_EACH * all),
        }
    }

    /// Takes one step of the budget. `false` when there is none.
    fn go_on(&self) -> bool {
        self.take(1)
    }

    fn take(&self, steps: usize) -> bool {
        count(steps);
        let left = self.left.get();
        self.left.set(left.saturating_sub(steps));
        left > 0
    }

    /// What is known of the value that ends with a token, and where that value begins. It is
    /// a chain at most: for `a + b` the value is `b`.
    pub(super) fn value_before(&self, last: usize, depth: usize) -> (Known, usize) {
        if depth > DEPTH_MAX || !self.go_on() {
            return (Known::Nothing, last);
        }
        let mut links = Vec::new();
        let mut at = last;
        while let Some((link, before)) = self.structure.link(at) {
            if !self.go_on() {
                return (Known::Nothing, at);
            }
            links.push(link);
            at = before;
        }
        let (mut known, start) = self.first_value(at, depth);
        for link in links.iter().rev() {
            known = match link {
                Link::Member(name) => self.member(&known, name, depth),
                Link::Method(name, call) => self.result(known, name, *call),
                Link::Other => Known::Nothing,
            };
        }
        (known, start)
    }

    /// What is known of the value between two tokens. Nothing when it is no chain.
    fn value(&self, mut first: usize, mut end: usize, depth: usize) -> Known {
        // Parentheses can stand around it, any number of them.
        while end > first + 1
            && self.structure.symbol(first) == Some("(")
            && self.structure.partner(first) == Some(end - 1)
            && self.go_on()
        {
            first += 1;
            end -= 1;
        }
        if end <= first {
            return Known::Nothing;
        }
        match self.value_before(end - 1, depth) {
            (known, start) if start == first => known,
            _ => Known::Nothing,
        }
    }

    /// The value that a chain begins with, by its last token.
    fn first_value(&self, last: usize, depth: usize) -> (Known, usize) {
        let structure = self.structure;
        if let Some(word) = structure.word(last) {
            let known = if word == "$" && last == 0 {
                Known::List(Box::new(
                    self.fields.map_or(Known::Nothing, |_| Known::Field(0)),
                ))
            } else {
                self.name(word, last, depth)
            };
            return (known, last);
        }
        let Some(first) = structure.partner(last).filter(|first| *first < last) else {
            return (Known::Nothing, last);
        };
        match structure.symbol(last) {
            Some(")") if first > 0 && structure.ends_a_value(first - 1) => {
                (Known::Nothing, first - 1)
            }
            Some(")") => (self.value(first + 1, last, depth + 1), first),
            Some("}") if structure.symbol(first) == Some("{") => (Known::Object(first), first),
            _ => (Known::Nothing, first),
        }
    }

    /// What is known of a name at a place.
    fn name(&self, word: &str, at: usize, depth: usize) -> Known {
        for arrow in self.structure.functions(at) {
            if !self.take(price(word)) {
                break;
            }
            let mut names = self.structure.names(arrow);
            if let Some(name) = names.find(|name| name.text == word) {
                return match name.role {
                    Role::Record | Role::Item => self.item_of(name.call, depth + 1),
                    Role::Position | Role::Result => Known::Nothing,
                };
            }
        }
        Known::Nothing
    }

    /// What is known of the items that a method or a step gives to its function.
    fn item_of(&self, call: usize, depth: usize) -> Known {
        // `x.map(`: the name and the dot stand between.
        let receiver = call.checked_sub(3);
        receiver.map_or(Known::Nothing, |last| {
            self.items(&self.value_before(last, depth).0)
        })
    }

    fn items(&self, known: &Known) -> Known {
        match known {
            Known::List(items) => (**items).clone(),
            Known::Field(node) => self
                .fields
                .map_or(Known::Nothing, |fields| fields.inside(*node, None)),
            Known::Nothing | Known::Object(_) => Known::Nothing,
        }
    }

    /// What is known of what a method or a step gives.
    fn result(&self, receiver: Known, method: &str, call: usize) -> Known {
        let of_a_list = |receiver: &Known| match self.kinds(receiver) {
            Some(kinds) if kinds.is_list => Known::List(Box::new(self.items(receiver))),
            _ => Known::Nothing,
        };
        match method {
            "filter" | "concat" => of_a_list(&receiver),
            // It cuts a text too.
            "slice" if self.kinds(&receiver).is_some_and(|kinds| kinds.is_text) => receiver,
            "slice" => of_a_list(&receiver),
            "find" | "at" => self.items(&receiver),
            "map" => {
                let object = self.structure.body(call);
                let object = object.and_then(|(first, end)| self.object(first, end));
                object.map_or(Known::Nothing, |object| {
                    Known::List(Box::new(Known::Object(object)))
                })
            }
            _ => Known::Nothing,
        }
    }

    /// The `{` of a value that is no more than an object in parentheses.
    fn object(&self, mut first: usize, mut end: usize) -> Option<usize> {
        while end > first + 1 && self.structure.partner(first) == Some(end - 1) && self.go_on() {
            match self.structure.symbol(first) {
                Some("{") => return Some(first),
                Some("(") => {
                    first += 1;
                    end -= 1;
                }
                _ => return None,
            }
        }
        None
    }

    /// Which methods a value has. `None` when nothing is known of it: all can fit.
    pub(super) fn kinds(&self, known: &Known) -> Option<Kinds> {
        match known {
            Known::Nothing => None,
            Known::Field(node) => self.fields.map(|fields| fields.kinds(*node)),
            Known::Object(_) => Some(Kinds {
                is_list: false,
                is_text: false,
            }),
            Known::List(_) => Some(Kinds {
                is_list: true,
                is_text: false,
            }),
        }
    }

    // -------------------------------------------------------------- the members

    /// What is known of a member.
    fn member(&self, of: &Known, name: &str, depth: usize) -> Known {
        let source = self.source_of(of, name, depth);
        source.map_or(Known::Nothing, |source| self.known_from(source, depth + 1))
    }

    pub(super) fn known_from(&self, source: Source, depth: usize) -> Known {
        match source {
            Source::Field(node) => Known::Field(node),
            Source::Text(first, end) => self.value(first, end, depth),
        }
    }

    /// Where a member comes from. The last one with the name counts.
    fn source_of(&self, of: &Known, name: &str, depth: usize) -> Option<Source> {
        if !self.take(price(name)) {
            return None;
        }
        match of {
            Known::Field(node) => match self.fields?.inside(*node, Some(name)) {
                Known::Field(member) => Some(Source::Field(member)),
                _ => None,
            },
            Known::Object(object) if depth <= DEPTH_MAX => {
                let mut found = None;
                self.each_part(*object, &mut |part| match part {
                    // Only names of one length are compared.
                    Part::Named(known, _)
                        if known.len() == name.len() && !self.take(price(name)) => {}
                    Part::Named(known, source) if known == name => found = Some(source),
                    Part::Named(..) => {}
                    Part::Spread(first, end) => {
                        let spread = self.value(first, end, depth + 1);
                        found = self.source_of(&spread, name, depth + 1).or(found);
                    }
                });
                found
            }
            _ => None,
        }
    }

    /// The members that are known, each name once: at its first place, with its last value.
    pub(super) fn members(&self, of: &Known) -> Vec<(&'a str, Source)> {
        if let Known::Field(node) = of {
            // Each name once, as the profile has them.
            let members = self.fields.map_or(&[][..], |fields| fields.members(*node));
            count(members.len());
            return members
                .iter()
                .map(|(name, member)| (*name, Source::Field(*member)))
                .collect();
        }
        let mut members = Members::default();
        self.put_members(of, &mut members, 0);
        members.all
    }

    fn put_members(&self, of: &Known, members: &mut Members<'a>, depth: usize) {
        match of {
            Known::Field(node) => {
                let known = self.fields.map_or(&[][..], |fields| fields.members(*node));
                for (name, member) in known {
                    if !self.take(price(name)) {
                        break;
                    }
                    members.put(name, Source::Field(*member));
                }
            }
            Known::Object(object) if depth <= DEPTH_MAX => {
                self.each_part(*object, &mut |part| match part {
                    Part::Named(name, source) => {
                        if self.take(price(name)) {
                            members.put(name, source);
                        }
                    }
                    Part::Spread(first, end) => {
                        let spread = self.value(first, end, depth + 1);
                        self.put_members(&spread, members, depth + 1);
                    }
                });
            }
            _ => {}
        }
    }

    /// Shows the parts of an object in the text, in their order.
    fn each_part(&self, object: usize, see: &mut dyn FnMut(Part<'a>)) {
        let structure = self.structure;
        let Some(close) = structure.partner(object) else {
            return;
        };
        let mut first = object + 1;
        while first < close && self.left.get() > 0 {
            let end = structure.end_of_part(first, close);
            if !self.take(end + 1 - first) {
                break;
            }
            let name = structure.name_in_object(first);
            if structure.symbol(first) == Some("...") {
                see(Part::Spread(first + 1, end));
            } else if let Some(name) = name {
                if structure.symbol(first + 1) == Some(":") {
                    see(Part::Named(name, Source::Text(first + 2, end)));
                } else if end == first + 1 {
                    // `{a}` is `{a: a}`.
                    see(Part::Named(name, Source::Text(first, end)));
                }
            }
            first = end + 1;
        }
    }
}

#[derive(Default)]
struct Members<'a> {
    all: Vec<(&'a str, Source)>,
    places: HashMap<&'a str, usize>,
}

impl<'a> Members<'a> {
    fn put(&mut self, name: &'a str, source: Source) {
        match self.places.entry(name) {
            Entry::Occupied(place) => self.all[*place.get()].1 = source,
            Entry::Vacant(place) => {
                place.insert(self.all.len());
                self.all.push((name, source));
            }
        }
    }
}
