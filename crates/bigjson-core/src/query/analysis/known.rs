//! What is known of a value before the cursor (Queries reference, 15.2).
//!
//! It is found from the end of the value to its start, and only for a value that somebody
//! asks for. A name leads to the value that its function is given, and that one can hold
//! names again; a budget and a depth end that for a text that is made to go on for long.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::collections::hash_map::Entry;

use bigjson_text::filters;

use super::structure::{Link, Role, Structure};
use super::work::{count, limits};
use crate::cond::{About, Shape};
use crate::path::FieldStep;
use crate::profile::{Field, Profile, SeenType};

/// How many steps are taken for one analysis, besides some for each token and field. A text
/// can ask for the same value over and over. Beyond it nothing is sure any more.
const STEPS: usize = 50_000;

/// How many steps for each token and each field.
const STEPS_FOR_EACH: usize = 4;

/// The letters of names have an account of their own: they can be many, and they cost little.
/// So much is there besides some for each letter of the text and of the profile.
const LETTERS: usize = 1024 * 1024;

const LETTERS_FOR_EACH: usize = 2;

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
    /// The budget or the depth has ended before it was found out. It is not the same as
    /// nothing: whoever goes on with it does not know either, and offers nothing. An offer
    /// that is left out is no harm, a wrong one is.
    Unsure,
}

// ------------------------------------------------------------------ the profile

/// The fields of a profile as a tree. The record is the first one.
pub(super) struct Fields<'a> {
    nodes: Vec<Node<'a>>,
    /// The members of each node by a part of their names: the last one that has it.
    places: HashMap<(usize, Digest), usize>,
    /// The length of all their names.
    letters: usize,
}

struct Node<'a> {
    /// `None` for one that the profile does not list: the record, and the items of a list
    /// when fields inside of them are listed.
    field: Option<&'a Field>,
    name: &'a str,
    /// How many steps lead to it from the record.
    depth: usize,
    /// Another member of the same node with the same digest.
    twin: Option<usize>,
    /// Those with a name, in their order.
    members: Vec<usize>,
    items: Option<usize>,
}

/// The length of a name, and its first and its last bytes. A profile can have 40 MB of names,
/// and to read them all takes a tenth of a second at each key.
type Digest = (usize, [u8; 8], [u8; 8]);

fn digest(name: &str) -> Digest {
    let bytes = name.as_bytes();
    let (mut first, mut last) = ([0; 8], [0; 8]);
    let count = bytes.len().min(8);
    first[..count].copy_from_slice(&bytes[..count]);
    last[..count].copy_from_slice(&bytes[bytes.len() - count..]);
    (bytes.len(), first, last)
}

/// `None` leads to the items of a list.
type Step<'a> = Option<&'a str>;

impl<'a> Fields<'a> {
    /// Goes over the profile once. Each field stands there once, behind those that it is
    /// inside of, so no name is compared but theirs.
    pub(super) fn new(profile: &'a Profile) -> Self {
        let mut fields = Self {
            nodes: Vec::with_capacity(profile.fields.len() + 1),
            places: HashMap::with_capacity(profile.fields.len()),
            letters: 0,
        };
        fields.nodes.push(Node::new("", 0));
        // The way to the field before.
        let mut way: Vec<(Step<'a>, usize)> = Vec::new();
        for field in &profile.fields {
            let count = field.path.0.len();
            for (depth, step) in field.path.0.iter().enumerate() {
                let step = match step {
                    FieldStep::Key(name) => Some(name.as_str()),
                    FieldStep::Each | FieldStep::Position(_) => None,
                };
                let is_new = depth + 1 == count && step.is_some();
                if is_new || way.get(depth).is_none_or(|(known, _)| *known != step) {
                    way.truncate(depth);
                    let parent = way.last().map_or(0, |(_, node)| *node);
                    way.push((step, fields.enter(parent, step)));
                }
            }
            way.truncate(count);
            if let Some((_, node)) = way.last() {
                fields.nodes[*node].field = Some(field);
            }
        }
        fields
    }

    fn enter(&mut self, parent: usize, step: Step<'a>) -> usize {
        let node = self.nodes.len();
        let mut new = Node::new(step.unwrap_or_default(), self.nodes[parent].depth + 1);
        if let Some(name) = step {
            self.letters += name.len();
            new.twin = self.places.insert((parent, digest(name)), node);
            self.nodes[parent].members.push(node);
        } else {
            self.nodes[parent].items = Some(node);
        }
        self.nodes.push(new);
        node
    }

    pub(super) fn field(&self, node: usize) -> Option<&'a Field> {
        self.nodes[node].field
    }

    /// All that the profile lists inside of a node, and itself, with the steps from it on. They
    /// stand behind it in the order of the profile.
    fn inside(&self, node: usize) -> impl Iterator<Item = (&'a [FieldStep], &'a Field)> {
        let depth = self.nodes[node].depth;
        let behind = self.nodes[node + 1..].iter();
        let behind = behind.take_while(move |inner| inner.depth > depth);
        let all = std::iter::once(&self.nodes[node]).chain(behind);
        all.filter_map(move |inner| {
            let field = inner.field?;
            Some((&field.path.0[depth..], field))
        })
    }

    /// The members of a node with their names.
    fn members(&self, node: usize) -> impl ExactSizeIterator<Item = (&'a str, usize)> {
        let members = self.nodes[node].members.iter();
        members.map(|member| (self.nodes[*member].name, *member))
    }

    fn items(&self, node: usize) -> Known {
        self.nodes[node].items.map_or(Known::Nothing, Known::Field)
    }

    fn kinds(&self, node: usize) -> Kinds {
        let has = |kind: SeenType| {
            let types = self.nodes[node].field.map_or(&[][..], |field| &field.types);
            types.iter().any(|(seen, _)| *seen == kind)
        };
        let has_items = self.nodes[node].items.is_some();
        let is_listed = self.nodes[node].field.is_some();
        // Nothing is seen in the records.
        let is_open = !is_listed && !has_items && self.nodes[node].members.is_empty();
        Kinds {
            is_list: is_open || has_items || has(SeenType::Array),
            is_text: is_open || has(SeenType::String),
        }
    }
}

impl<'a> Node<'a> {
    fn new(name: &'a str, depth: usize) -> Self {
        Self {
            field: None,
            name,
            depth,
            twin: None,
            members: Vec::new(),
            items: None,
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
    /// The steps that are left.
    steps: Cell<usize>,
    /// The letters of names that are left.
    letters: Cell<usize>,
    depth_max: usize,
}

/// Where the value of a member comes from.
#[derive(Clone, Copy)]
pub(super) enum Source {
    Field(usize),
    /// The first token of the value in the text, and the one behind it.
    Text(usize, usize),
}

/// What was found out about a member.
#[derive(Clone, Copy)]
enum Found {
    /// There is none that is known.
    Nothing,
    At(Source),
    Unsure,
}

/// A part of a made object.
enum Part<'a> {
    Named(&'a str, Source),
    /// `...x`, with the tokens of `x`.
    Spread(usize, usize),
}

impl<'a> Finder<'a> {
    pub(super) fn new(structure: &'a Structure<'a>, fields: Option<&'a Fields<'a>>) -> Self {
        let (known, letters) = fields.map_or((0, 0), |fields| (fields.nodes.len(), fields.letters));
        let (steps, letters, depth_max) = limits().unwrap_or((
            STEPS + STEPS_FOR_EACH * (structure.len() + known),
            LETTERS + LETTERS_FOR_EACH * (structure.text.len() + letters),
            DEPTH_MAX,
        ));
        Self {
            structure,
            fields,
            steps: Cell::new(steps),
            letters: Cell::new(letters),
            depth_max,
        }
    }

    /// Takes one step of the budget. `false` when there is none.
    fn go_on(&self) -> bool {
        self.take(1)
    }

    fn take(&self, steps: usize) -> bool {
        count(steps);
        let left = self.steps.get();
        self.steps.set(left.saturating_sub(steps));
        left > 0
    }

    /// Takes a step for a name, and its letters.
    fn look_at(&self, name: &str) -> bool {
        let left = self.letters.get();
        self.letters.set(left.saturating_sub(name.len()));
        left > 0 && self.go_on()
    }

    fn is_spent(&self) -> bool {
        self.steps.get() == 0 || self.letters.get() == 0
    }

    /// What is known of the value that ends with a token, and where that value begins. It is
    /// a chain at most: for `a + b` the value is `b`.
    pub(super) fn value_before(&self, last: usize, depth: usize) -> (Known, usize) {
        if depth > self.depth_max || !self.go_on() {
            return (Known::Unsure, last);
        }
        let mut links = Vec::new();
        let mut at = last;
        while let Some((link, before)) = self.structure.link(at) {
            if !self.go_on() {
                return (Known::Unsure, at);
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
            (Known::Unsure, _) => Known::Unsure,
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
            if !self.look_at(word) {
                return Known::Unsure;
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
    pub(super) fn item_of(&self, call: usize, depth: usize) -> Known {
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
                .map_or(Known::Nothing, |fields| fields.items(*node)),
            Known::Nothing | Known::Object(_) => Known::Nothing,
            Known::Unsure => Known::Unsure,
        }
    }

    /// What is known of what a method or a step gives.
    fn result(&self, receiver: Known, method: &str, call: usize) -> Known {
        let of_a_list = |receiver: &Known| match self.kinds(receiver) {
            Some(kinds) if kinds.is_list => Known::List(Box::new(self.items(receiver))),
            _ => Known::Nothing,
        };
        match method {
            "filter" | "concat" | "slice" | "find" | "at" if receiver == Known::Unsure => receiver,
            "filter" | "concat" => of_a_list(&receiver),
            // It cuts a text too.
            "slice" if self.kinds(&receiver).is_some_and(|kinds| kinds.is_text) => receiver,
            "slice" => of_a_list(&receiver),
            "find" | "at" => self.items(&receiver),
            "map" => {
                let object = self.structure.body(call);
                let object = object.and_then(|(first, end)| self.object(first, end));
                match object {
                    Some(object) => Known::List(Box::new(Known::Object(object))),
                    None if self.is_spent() => Known::Unsure,
                    None => Known::Nothing,
                }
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
            // Of one that is not sure none is offered.
            Known::Object(_) | Known::Unsure => Some(Kinds {
                is_list: false,
                is_text: false,
            }),
            Known::List(_) => Some(Kinds {
                is_list: true,
                is_text: false,
            }),
        }
    }

    // -------------------------------------------------------------- for conditions

    /// What a condition gets to know of a value: the fields in it, each with its path.
    pub(super) fn shape(&self, known: &Known, profile: Option<&'a Profile>) -> Shape<'a> {
        match (known, profile) {
            (Known::Nothing | Known::Unsure, _) => Shape::Nothing,
            (Known::Field(0), Some(profile)) => Shape::Records(profile),
            _ => {
                let mut fields = Vec::new();
                self.put_fields(known, &mut Vec::new(), &mut fields, 0);
                Shape::Fields {
                    fields,
                    is_whole: profile.is_some_and(|profile| profile.whole),
                }
            }
        }
    }

    /// Those of a value at a path. A text can name the same fields over and over, so each takes
    /// a step of the budget; those that are left out are no harm.
    fn put_fields(
        &self,
        known: &Known,
        path: &mut Vec<FieldStep>,
        fields: &mut Vec<(Cow<'a, [FieldStep]>, About<'a>)>,
        depth: usize,
    ) {
        if depth > self.depth_max {
            return;
        }
        match known {
            Known::Nothing | Known::Unsure => {}
            Known::Field(node) => {
                let inside = self.fields.into_iter().flat_map(|all| all.inside(*node));
                for (steps, field) in inside {
                    if !self.go_on() {
                        return;
                    }
                    let steps = if path.is_empty() {
                        Cow::Borrowed(steps)
                    } else {
                        Cow::Owned([path, steps].concat())
                    };
                    fields.push((steps, About::Field(field)));
                }
            }
            Known::Object(_) => {
                for (name, source) in self.members(known) {
                    if !self.look_at(name) {
                        return;
                    }
                    let member = self.known_from(source, 1);
                    if member == Known::Unsure {
                        continue;
                    }
                    path.push(FieldStep::Key(name.to_owned()));
                    // One of the profile brings itself.
                    let is_listed = matches!(member, Known::Field(node)
                        if self.fields.is_some_and(|fields| fields.field(node).is_some()));
                    if !is_listed {
                        fields.push((path.clone().into(), About::Detail(note(&member))));
                    }
                    self.put_fields(&member, path, fields, depth + 1);
                    path.pop();
                }
            }
            Known::List(items) => {
                path.push(FieldStep::Each);
                self.put_fields(items, path, fields, depth + 1);
                path.pop();
            }
        }
    }

    // -------------------------------------------------------------- the members

    /// What is known of a member.
    fn member(&self, of: &Known, name: &str, depth: usize) -> Known {
        match self.source_of(of, name, depth) {
            Found::Nothing => Known::Nothing,
            Found::At(source) => self.known_from(source, depth + 1),
            Found::Unsure => Known::Unsure,
        }
    }

    pub(super) fn known_from(&self, source: Source, depth: usize) -> Known {
        match source {
            Source::Field(node) => Known::Field(node),
            Source::Text(first, end) => self.value(first, end, depth),
        }
    }

    /// Where a member comes from. The last one with the name counts, so one that was found
    /// says nothing when those behind it were not seen.
    fn source_of(&self, of: &Known, name: &str, depth: usize) -> Found {
        if *of == Known::Unsure || depth > self.depth_max || !self.look_at(name) {
            return Found::Unsure;
        }
        match of {
            Known::Field(node) => self.field_in(*node, name),
            Known::Object(object) => {
                let mut found = Found::Nothing;
                let is_whole = self.each_part(*object, &mut |part| match part {
                    // Only names of one length are compared.
                    Part::Named(known, _) if known.len() == name.len() && !self.look_at(name) => {
                        found = Found::Unsure;
                    }
                    Part::Named(known, source) if known == name => found = Found::At(source),
                    Part::Named(..) => {}
                    Part::Spread(first, end) => {
                        let spread = self.value(first, end, depth + 1);
                        match self.source_of(&spread, name, depth + 1) {
                            Found::Nothing => {}
                            other => found = other,
                        }
                    }
                });
                if is_whole { found } else { Found::Unsure }
            }
            _ => Found::Nothing,
        }
    }

    /// The member of a field.
    fn field_in(&self, node: usize, name: &str) -> Found {
        let Some(fields) = self.fields else {
            return Found::Nothing;
        };
        let mut next = fields.places.get(&(node, digest(name))).copied();
        while let Some(member) = next {
            if !self.look_at(name) {
                return Found::Unsure;
            }
            if fields.nodes[member].name == name {
                return Found::At(Source::Field(member));
            }
            next = fields.nodes[member].twin;
        }
        Found::Nothing
    }

    /// The members that are known, each name once: at its first place, with its last value.
    pub(super) fn members(&self, of: &Known) -> Vec<(&'a str, Source)> {
        if let (Known::Field(node), Some(fields)) = (of, self.fields) {
            // Each name once, as the profile has them.
            let members = fields.members(*node);
            count(members.len());
            return members
                .map(|(name, member)| (name, Source::Field(member)))
                .collect();
        }
        let mut members = Members::default();
        self.put_members(of, &mut members, 0);
        members.all
    }

    /// Those that were put in before something that is not sure are not sure either: it can
    /// have others with their names. They are taken out again.
    fn put_members(&self, of: &Known, members: &mut Members<'a>, depth: usize) {
        match of {
            Known::Nothing | Known::List(_) => {}
            Known::Field(node) => {
                let Some(fields) = self.fields else {
                    return;
                };
                for (name, member) in fields.members(*node) {
                    if !self.look_at(name) {
                        *members = Members::default();
                        return;
                    }
                    members.put(name, Source::Field(member));
                }
            }
            Known::Object(object) if depth <= self.depth_max => {
                let is_whole = self.each_part(*object, &mut |part| match part {
                    Part::Named(name, source) => {
                        if self.look_at(name) {
                            members.put(name, source);
                        } else {
                            *members = Members::default();
                        }
                    }
                    Part::Spread(first, end) => {
                        let spread = self.value(first, end, depth + 1);
                        self.put_members(&spread, members, depth + 1);
                    }
                });
                if !is_whole {
                    *members = Members::default();
                }
            }
            Known::Object(_) | Known::Unsure => *members = Members::default(),
        }
    }

    /// Shows the parts of an object in the text, in their order. `false` when the budget has
    /// ended before the last one.
    fn each_part(&self, object: usize, see: &mut dyn FnMut(Part<'a>)) -> bool {
        let structure = self.structure;
        let Some(close) = structure.partner(object) else {
            return true;
        };
        let mut first = object + 1;
        while first < close && !self.is_spent() {
            let (end, steps) = structure.end_of_part(first, close);
            if !self.take(1 + steps) {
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
        first >= close
    }
}

/// The type of a value that no field of the profile is.
pub(super) fn note(known: &Known) -> &'static str {
    match known {
        Known::Nothing | Known::Unsure | Known::Field(_) => "",
        Known::Object(_) => filters::TYPE_OBJ.as_str(),
        Known::List(_) => filters::TYPE_ARR.as_str(),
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
