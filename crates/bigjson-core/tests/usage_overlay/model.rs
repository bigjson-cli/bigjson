//! A plain model of pending changes. It keeps the file as a tree of texts, without a place in
//! any file, and makes the whole list of changes again from its start after each step.
//!
//! The spacing of a new text is not looked at here: no comma and no colon of these files has a
//! space behind it, so every new text stays as compact as it was typed.

#![allow(dead_code, reason = "each of two tests uses a part of it")]

use std::collections::BTreeMap;
use std::sync::Arc;

use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use bigjson_core::overlay::text::is_same_but_for_space;
use bigjson_core::path::{FieldStep, PathStep};
use bigjson_core::scan::validate;

/// Numbers by chance, the same for the same seed.
pub struct Chance(pub u64);

impl Chance {
    pub fn below(&mut self, most: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % most.max(1) as u64) as usize
    }

    pub fn of<'a, T>(&mut self, all: &'a [T]) -> &'a T {
        let at = self.below(all.len());
        &all[at]
    }
}

/// Which value it is, whatever the way to it: the text that brought it, 0 for the file or the
/// number of a change, and its place among the values there.
pub type Which = (u64, u64);

/// All that a value is called, the newest first. One that takes the place of another one goes on
/// being that one. It is also that of the change that has put it there: without the other one it
/// is still there, as a new member or in the place of a third one.
pub type Names = Vec<Name>;

#[derive(Clone, Debug)]
pub struct Name {
    pub which: Which,
    /// Of the text of a bulk change, which can come to more than one value of an object: where it
    /// stands. `None`: no other value is ever called so.
    text: Option<Arc<Text>>,
}

/// Where the text of a bulk change stands.
#[derive(Debug)]
struct Text {
    /// The names of the value whose place it has taken. Empty for a new member.
    replaced: Names,
    /// Those of the object, or of the value itself.
    around: Names,
}

impl Name {
    fn own(which: Which) -> Self {
        Self { which, text: None }
    }

    /// Whether a value that was called `self` is the one that is called `now`. The number alone
    /// does not tell it: the text can have come to a value that was another one before.
    fn is(&self, now: &Self) -> bool {
        self.which == now.which && self.is_there(now)
    }

    fn is_there(&self, now: &Self) -> bool {
        match (&self.text, &now.text) {
            (Some(own), Some(now)) => {
                can_be(&own.replaced, &now.replaced) && can_be(&own.around, &now.around)
            }
            _ => true,
        }
    }
}

/// Whether one value can have been called `was` and then, without some change, `now`. The last
/// name is that of its beginning.
fn can_be(was: &[Name], now: &[Name]) -> bool {
    let (Some(first), Some(first_now)) = (was.last(), now.last()) else {
        return true;
    };
    match (&first.text, &first_now.text) {
        (None, None) => first.which == first_now.which,
        (None, Some(_)) => {
            let has = |name: &Name| was.iter().any(|one| one.which == name.which);
            now.iter().any(has)
        }
        (Some(_), None) => true,
        (Some(_), Some(_)) => first.is_there(first_now),
    }
}

/// A value, or a line that is none.
#[derive(Clone, Debug)]
pub struct Node {
    pub names: Names,
    /// Where it starts in the file. `None`: it came with a change.
    pub start: Option<u64>,
    /// What stands before it in a line, and behind it.
    beside: (String, String),
    pub body: Body,
}

#[derive(Clone, Debug)]
pub enum Body {
    /// Neither a list nor an object. It may be no JSON.
    Plain(String),
    List(Children),
}

#[derive(Clone, Debug)]
pub struct Children {
    pub is_object: bool,
    pub all: Vec<Child>,
    /// What stands between the last one and the bracket, in the file.
    tail: String,
    /// What a member brings that is added to an empty object: it stands behind it.
    behind: String,
    /// The white space of an empty object is another one.
    is_other: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    There,
    Deleted,
    /// Its number.
    New(u64),
    /// A new one that is gone.
    Ghost(u64),
    /// A member that a bulk change has added.
    Added,
}

#[derive(Clone, Debug)]
pub struct Child {
    /// Where it starts in the file: at its name, if it has one.
    pub start: Option<u64>,
    /// What stands before it, from the bracket or the last child on, in the file. For a new
    /// one the comma that it brings.
    before: String,
    /// The name as it is written, and what stands from there to the value.
    name: Option<(String, String)>,
    /// The name is another one.
    pub is_renamed: bool,
    pub node: Node,
    pub state: State,
}

fn decoded(literal: &str) -> String {
    bigjson_core::scan::decode_string(literal.as_bytes()).into_owned()
}

impl Child {
    /// Whether it was in the list from the first, and was not put into it.
    fn is_first(&self) -> bool {
        matches!(self.state, State::There | State::Deleted)
    }

    pub fn is_shown(&self) -> bool {
        matches!(self.state, State::There | State::New(_) | State::Added)
    }

    pub fn name(&self) -> Option<String> {
        self.name.as_ref().map(|(literal, _)| decoded(literal))
    }

    /// Whether a record of the file is another one than there.
    pub fn is_touched(&self) -> bool {
        self.is_renamed || self.node.is_touched()
    }

    fn text(&self) -> String {
        match &self.name {
            Some((name, colon)) => format!("{name}{colon}{}", self.node.text()),
            None => self.node.text(),
        }
    }
}

impl Children {
    /// The place of one of the members with a name, from 1.
    fn nth(&self, name: &str, nth: u64) -> Option<usize> {
        let mut all = self.all.iter().enumerate();
        let has = |(_, child): &(usize, &Child)| {
            child.is_shown() && child.name().as_deref() == Some(name)
        };
        let index = usize::try_from(nth.checked_sub(1)?).ok()?;
        all.by_ref().filter(has).nth(index).map(|(place, _)| place)
    }

    /// The text between the brackets.
    pub fn text(&self) -> String {
        let (shown, tail) = self.rendered();
        let mut text = String::new();
        for (before, place) in shown {
            text += &before;
            text += &self.all[place].text();
        }
        text + &tail
    }

    /// The places of all that are shown, each with what stands before it, and what stands
    /// behind the last one.
    fn rendered(&self) -> (Vec<(String, usize)>, String) {
        let is_added = |place: &usize| self.all[*place].state == State::Added;
        let mut added = (0..self.all.len()).filter(is_added).peekable();
        let (mut shown, mut tail) = self.rendered_without_added();
        let mut of_file = self.all.iter().filter(|child| child.is_first());
        if let Some(first) = added.next_if(|_| shown.is_empty()) {
            let before = &self.all[first].before;
            let lead = match of_file.next() {
                // The bracket is the only neighbour.
                None => {
                    tail = self.behind.clone();
                    self.tail.clone()
                }
                // It was added when the others were there: only its comma goes with them.
                Some(one) if before.trim_start().starts_with(',') => {
                    tail = self.tail.clone();
                    one.before.clone()
                }
                Some(_) => String::new(),
            };
            shown.push((lead, first));
        }
        shown.extend(added.map(|place| (self.all[place].before.clone(), place)));
        (shown, tail)
    }

    /// The same without the members that were added. Each comma is looked up where it stands
    /// in the file.
    fn rendered_without_added(&self) -> (Vec<(String, usize)>, String) {
        let of_file: Vec<&Child> = self.all.iter().filter(|child| child.is_first()).collect();
        let shown: Vec<(usize, &Child)> = self
            .all
            .iter()
            .enumerate()
            .filter(|(_, child)| child.is_shown() && child.state != State::Added)
            .collect();
        let lead = of_file.first().map_or("", |first| first.before.as_str());
        if shown.is_empty() {
            // All that lies between the brackets goes with the last one.
            let is_empty = of_file.is_empty();
            let tail = if is_empty { &self.tail } else { "" };
            return (Vec::new(), tail.to_owned());
        }
        // What stands in the file behind the last record of it before this place.
        let behind = |place: usize| {
            let before = self.all[..place].iter().filter(|child| child.is_first());
            let next = of_file.get(before.count());
            next.map_or(self.tail.as_str(), |next| next.before.as_str())
        };
        let mut all = Vec::new();
        for (index, (place, child)) in shown.iter().enumerate() {
            if let Some(&(last_place, last)) = index.checked_sub(1).map(|last| &shown[last]) {
                // New ones that stand where records went take the place of these, and the
                // commas around that place stay.
                let of_file = |(_, child): &&(usize, &Child)| child.is_first();
                let from = shown[..index].iter().rev().find(of_file);
                let to = shown[index..].iter().find(of_file);
                let from = from.map_or(0, |(from, _)| *from);
                let to = to.map_or(self.all.len(), |(to, _)| *to);
                let has_deleted = self.all[from..to]
                    .iter()
                    .any(|child| child.state == State::Deleted);
                let is_after_record = self.all[..last_place].iter().any(|child| child.is_first());
                let before = match (last.is_first(), child.is_first()) {
                    (true, true) => behind(last_place + 1),
                    (true, false) if has_deleted => behind(last_place + 1),
                    (_, false) => &child.before,
                    (false, true) if has_deleted || is_after_record => behind(*place),
                    (false, true) => &last.before,
                };
                all.push((before.to_owned(), *place));
            } else {
                let lead = if of_file.is_empty() { &self.tail } else { lead };
                all.push((lead.to_owned(), *place));
            }
        }
        (all, self.tail.clone())
    }

    /// The comma that a new record brings which stands behind `after`, or at the start.
    fn comma(&self, after: Option<usize>) -> String {
        let of_file: Vec<(usize, &Child)> = self
            .all
            .iter()
            .enumerate()
            .filter(|(_, child)| child.is_first())
            .collect();
        let index = match after {
            None => 0,
            Some(after) => of_file
                .iter()
                .rposition(|(place, _)| *place <= after)
                .unwrap_or(0),
        };
        let own = of_file.get(index);
        if let Some((_, next)) = of_file.get(index + 1) {
            next.before.clone()
        } else if index > 0 {
            own.map_or(String::new(), |(_, own)| own.before.clone())
        } else {
            format!(",{}", own.map_or("", |(_, own)| own.before.as_str()))
        }
    }
}

impl Node {
    pub fn text(&self) -> String {
        let (before, behind) = &self.beside;
        let inside = match &self.body {
            Body::Plain(text) => text.clone(),
            Body::List(children) if children.is_object => format!("{{{}}}", children.text()),
            Body::List(children) => format!("[{}]", children.text()),
        };
        format!("{before}{inside}{behind}")
    }

    fn is_touched(&self) -> bool {
        let Body::List(children) = &self.body else {
            return self.start.is_none();
        };
        self.start.is_none()
            || children.is_other
            || children.all.iter().any(|child| match child.state {
                State::There => child.is_touched(),
                State::Deleted | State::New(_) | State::Added => true,
                State::Ghost(_) => false,
            })
    }

    pub fn children(&self) -> Option<&Children> {
        match &self.body {
            Body::List(children) => Some(children),
            Body::Plain(_) => None,
        }
    }

    fn children_mut(&mut self) -> Option<&mut Children> {
        match &mut self.body {
            Body::List(children) => Some(children),
            Body::Plain(_) => None,
        }
    }

    /// Reads a valid text. `base` is where it starts in the file.
    pub fn read(text: &str, base: Option<u64>, source: u64) -> Self {
        let mut reader = Reader {
            text,
            at: 0,
            base,
            source,
            count: 0,
        };
        let before = reader.space();
        let mut node = reader.value();
        node.beside = (before, reader.space());
        assert_eq!(reader.at, text.len(), "{text}");
        node
    }

    /// A line, whatever it holds.
    fn line(text: &str, base: u64) -> Self {
        if validate(text.as_bytes()).is_ok() {
            return Self::read(text, Some(base), 0);
        }
        Self {
            names: vec![Name::own((0, base))],
            start: Some(base),
            beside: Default::default(),
            body: Body::Plain(text.to_owned()),
        }
    }

    /// Whether there is a value with this path. Of doubled names each one counts: a path
    /// cannot say which it means.
    pub fn has_way(&self, path: &[PathStep]) -> bool {
        let Some((step, rest)) = path.split_first() else {
            return true;
        };
        let Some(children) = self.children() else {
            return false;
        };
        let mut shown = children.all.iter().filter(|child| child.is_shown());
        match step {
            PathStep::Key(name) => {
                shown.any(|child| child.name().as_ref() == Some(name) && child.node.has_way(rest))
            }
            PathStep::Position(position) => {
                let child = shown.nth(*position as usize);
                child.is_some_and(|child| !children.is_object && child.node.has_way(rest))
            }
        }
    }

    fn is(&self, name: &Name) -> bool {
        self.names.iter().any(|own| name.is(own))
    }

    /// The first of these names that a value here has.
    fn name_here(&mut self, names: &[Name]) -> Option<Name> {
        let mut names = names.iter();
        names.find(|name| self.find(name).is_some()).cloned()
    }

    /// The value itself, if it is there.
    fn find(&mut self, which: &Name) -> Option<&mut Self> {
        if self.is(which) {
            return Some(self);
        }
        let mut all = self.children_mut()?.all.iter_mut();
        all.find_map(|child| child.is_shown().then(|| child.node.find(which))?)
    }

    /// The object in which it is a member.
    fn owner_of(&mut self, which: &Name) -> Option<&mut Children> {
        let children = self.children_mut()?;
        let is_it = |child: &Child| child.is_shown() && child.node.is(which);
        if children.is_object && children.all.iter().any(is_it) {
            return Some(children);
        }
        let mut all = children.all.iter_mut();
        all.find_map(|child| child.is_shown().then(|| child.node.owner_of(which))?)
    }

    /// The value that a step leads to, if it is shown.
    pub fn child(&self, step: &PathStep) -> Option<&Self> {
        let children = self.children()?;
        let mut shown = children.all.iter().filter(|child| child.is_shown());
        let child = match step {
            PathStep::Key(name) if children.is_object => {
                shown.rfind(|child| child.name().as_ref() == Some(name))
            }
            PathStep::Position(at) if !children.is_object => shown.nth(*at as usize),
            _ => None,
        };
        Some(&child?.node)
    }

    /// The value that a path leads to.
    fn follow(&mut self, path: &[PathStep]) -> Option<&mut Self> {
        let Some((step, rest)) = path.split_first() else {
            return Some(self);
        };
        let children = self.children_mut()?;
        let is_object = children.is_object;
        let mut shown = children.all.iter_mut().filter(|child| child.is_shown());
        let child = match step {
            PathStep::Key(name) if is_object => {
                shown.rfind(|child| child.name().as_ref() == Some(name))
            }
            PathStep::Position(position) if !is_object => shown.nth(*position as usize),
            _ => None,
        };
        child?.node.follow(rest)
    }
}

struct Reader<'t> {
    text: &'t str,
    at: usize,
    base: Option<u64>,
    source: u64,
    /// Values that have started.
    count: u64,
}

impl Reader<'_> {
    fn space(&mut self) -> String {
        let rest = &self.text[self.at..];
        let end = rest.len() - rest.trim_start_matches([' ', '\t', '\n', '\r']).len();
        self.at += end;
        rest[..end].to_owned()
    }

    fn start(&self) -> Option<u64> {
        self.base.map(|base| base + self.at as u64)
    }

    fn plain(&mut self) -> String {
        let rest = &self.text[self.at..];
        let end = if let Some(inside) = rest.strip_prefix('"') {
            // No text here has an escaped quote.
            inside.find('"').expect("a text ends") + 2
        } else {
            rest.find([' ', '\t', '\n', '\r', ',', ']', '}', ':'])
                .unwrap_or(rest.len())
        };
        self.at += end;
        rest[..end].to_owned()
    }

    fn value(&mut self) -> Node {
        let start = self.start();
        let which = (self.source, start.unwrap_or(self.count));
        self.count += 1;
        let is_object = self.text[self.at..].starts_with('{');
        if !is_object && !self.text[self.at..].starts_with('[') {
            return Node {
                names: vec![Name::own(which)],
                start,
                beside: Default::default(),
                body: Body::Plain(self.plain()),
            };
        }
        self.at += 1;
        let mut all = Vec::new();
        let mut before = self.space();
        let tail = loop {
            match self.text.as_bytes()[self.at] {
                b']' | b'}' => break before,
                b',' => {
                    self.at += 1;
                    before = format!("{before},{}", self.space());
                }
                _ => {
                    let start = self.start();
                    let name = is_object.then(|| {
                        let name = self.plain();
                        let mut colon = self.space();
                        self.at += 1;
                        colon = format!("{colon}:{}", self.space());
                        (name, colon)
                    });
                    all.push(Child {
                        start,
                        before: std::mem::take(&mut before),
                        name,
                        is_renamed: false,
                        node: self.value(),
                        state: State::There,
                    });
                    before = self.space();
                }
            }
        };
        self.at += 1;
        Node {
            names: vec![Name::own(which)],
            start,
            beside: Default::default(),
            body: Body::List(Children {
                is_object,
                all,
                tail,
                behind: String::new(),
                is_other: false,
            }),
        }
    }
}

/// A record in a container, as a change names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Id {
    File(u64),
    New(u64),
}

/// Where a container starts. `None` is the file.
pub type List = Option<u64>;

#[derive(Clone, Debug)]
pub enum Doing {
    Set(Vec<PathStep>, String),
    /// Only one of the members with the name, from 1; `None`: all of them.
    Rename(Vec<PathStep>, String, Option<u64>),
    Replace(String),
    /// The number and the text of the new record.
    Insert(u64, String),
    /// The same, and it takes the text of the record.
    Duplicate(u64),
    Delete,
    /// To these records of the list.
    Bulk(Vec<Id>, Act),
}

/// What a bulk change does to each of its records.
#[derive(Clone, Debug)]
pub enum Act {
    Set(Vec<FieldStep>, String),
    Remove(Vec<FieldStep>),
    Rename(Vec<FieldStep>, String),
    Delete,
}

#[derive(Clone, Debug)]
pub struct Change {
    /// The value that a path led to when the change was made.
    pub which: Option<Names>,
    pub seq: u64,
    pub list: List,
    pub record: Option<Id>,
    pub doing: Doing,
}

/// How a change is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    First,
    /// On top of other changes than at first. A path is not followed again: a change belongs
    /// to the value that it has changed.
    Again,
    /// Only the place of its record.
    Reverted,
}

/// Why a change does nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Not {
    Deleted,
    ListGone,
    NoRecord,
    Broken,
    NameTaken,
    IsObject,
    /// It would change the spacing only.
    Same,
}

/// The file with some changes.
#[derive(Clone, Debug)]
pub struct Model {
    /// The file as a list of its records.
    pub root: Children,
    has_lines: bool,
}

impl Model {
    pub fn lines(text: &str) -> Self {
        let mut at = 0;
        let lines = text.split_inclusive('\n').map(|line| {
            let start = at;
            at += line.len() as u64;
            let line = line.strip_suffix('\n').unwrap_or(line);
            let line = line.strip_suffix('\r').unwrap_or(line);
            Child {
                start: Some(start),
                before: String::new(),
                name: None,
                is_renamed: false,
                node: Node::line(line, start),
                state: State::There,
            }
        });
        Self {
            root: Children {
                is_object: false,
                all: lines.collect(),
                tail: String::new(),
                behind: String::new(),
                is_other: false,
            },
            has_lines: true,
        }
    }

    pub fn document(text: &str) -> Self {
        let Body::List(root) = Node::read(text, Some(0), 0).body else {
            panic!("the root is a list or an object");
        };
        Self {
            root,
            has_lines: false,
        }
    }

    /// All containers of the file, with the way to each: the record of the file, and the
    /// steps in it.
    pub fn containers(&self) -> BTreeMap<u64, (u64, Vec<PathStep>)> {
        fn go(
            node: &Node,
            record: u64,
            steps: &mut Vec<PathStep>,
            all: &mut BTreeMap<u64, (u64, Vec<PathStep>)>,
        ) {
            let Some(children) = node.children() else {
                return;
            };
            all.insert(
                node.start.expect("it is in the file"),
                (record, steps.clone()),
            );
            for (at, child) in children.all.iter().enumerate() {
                // A path does not lead to the first of doubled names.
                let name = child.name();
                let is_last = children.all[at + 1..].iter().all(|one| one.name() != name);
                let step = match name {
                    Some(_) if !is_last => continue,
                    Some(name) => PathStep::Key(name),
                    None => PathStep::Position(at as u64),
                };
                steps.push(step);
                go(&child.node, record, steps, all);
                steps.pop();
            }
        }
        let mut all = BTreeMap::new();
        for child in &self.root.all {
            let record = child.start.expect("it is in the file");
            go(&child.node, record, &mut Vec::new(), &mut all);
        }
        all
    }

    /// The container that starts there, and whether a record around it is marked deleted.
    /// `None`: a value around it is another one.
    pub fn list(&self, list: List) -> Option<(&Children, bool)> {
        fn go(children: &Children, start: u64) -> Option<(&Children, bool)> {
            children.all.iter().find_map(|child| {
                let inside = child.node.children()?;
                let (found, is_deleted) = if child.node.start == Some(start) {
                    (inside, false)
                } else {
                    go(inside, start)?
                };
                Some((found, is_deleted || child.state == State::Deleted))
            })
        }
        match list {
            None => Some((&self.root, false)),
            Some(start) => go(&self.root, start),
        }
    }

    fn list_mut(&mut self, list: List) -> Option<&mut Children> {
        fn go(children: &mut Children, start: u64) -> Option<&mut Children> {
            children.all.iter_mut().find_map(|child| {
                let is_it = child.node.start == Some(start);
                let inside = child.node.children_mut()?;
                if is_it {
                    Some(inside)
                } else {
                    go(inside, start)
                }
            })
        }
        match list {
            None => Some(&mut self.root),
            Some(start) => go(&mut self.root, start),
        }
    }

    /// Makes a change, or says why not. The answer is the value to which its path leads.
    pub fn make(&mut self, change: &Change, how: How) -> Result<Option<Names>, Not> {
        let is_reverted = how == How::Reverted;
        let has_lines = change.list.is_none() && self.has_lines;
        let is_deleted = self.list(change.list).ok_or(Not::ListGone)?.1;
        if is_deleted && !is_reverted {
            return Err(Not::Deleted);
        }
        let list = self.list_mut(change.list).ok_or(Not::ListGone)?;
        if list.is_object && matches!(change.doing, Doing::Insert(..) | Doing::Duplicate(_)) {
            return Err(Not::IsObject);
        }
        if let Doing::Bulk(ids, act) = &change.doing {
            for child in &mut list.all {
                let id = match child.state {
                    State::There => child.start.map(Id::File),
                    State::New(number) => Some(Id::New(number)),
                    _ => None,
                };
                if id.is_some_and(|id| ids.contains(&id)) {
                    child.act(act, change.seq);
                }
            }
            return Ok(None);
        }
        let place = change.record.map(|record| {
            list.all
                .iter()
                .position(|child| match (record, child.state) {
                    (Id::File(start), _) => child.start == Some(start),
                    (Id::New(number), State::New(own)) => number == own,
                    (Id::New(number), State::Ghost(own)) => {
                        number == own && matches!(change.doing, Doing::Insert(..))
                    }
                    _ => false,
                })
        });
        let place = match place {
            Some(None) => return Err(Not::NoRecord),
            Some(Some(place)) => Some(place),
            None => None,
        };
        let (number, text) = match &change.doing {
            Doing::Insert(number, text) => (*number, text.clone()),
            Doing::Duplicate(number) => {
                let original = &list.all[place.ok_or(Not::NoRecord)?];
                if original.state == State::Deleted {
                    return Err(Not::Deleted);
                }
                let text = original.node.text();
                if validate(text.as_bytes()).is_err() {
                    return Err(Not::Broken);
                }
                (*number, text)
            }
            _ => return Self::edit(list, place.ok_or(Not::NoRecord)?, change, how),
        };
        let comma = if has_lines {
            String::new()
        } else {
            list.comma(place)
        };
        let node = Node::read(&text, None, change.seq);
        let new = Child {
            start: None,
            before: comma,
            name: None,
            is_renamed: false,
            node,
            state: if is_reverted {
                State::Ghost(number)
            } else {
                State::New(number)
            },
        };
        list.all.insert(place.map_or(0, |place| place + 1), new);
        Ok(None)
    }

    fn edit(
        list: &mut Children,
        place: usize,
        change: &Change,
        how: How,
    ) -> Result<Option<Names>, Not> {
        if list.all[place].state == State::Deleted {
            return Err(Not::Deleted);
        }
        if let (Doing::Rename(path, to, nth), true) = (&change.doing, list.is_object)
            && path.is_empty()
        {
            let from = list.all[place].name().ok_or(Not::NoRecord)?;
            if how == How::First && nth.is_some_and(|nth| list.nth(&from, nth) != Some(place)) {
                return Err(Not::NoRecord);
            }
            rename(list, &from, to, Some(place))?;
            return Ok(None);
        }
        let child = &mut list.all[place];
        let is_valid = validate(child.node.text().as_bytes()).is_ok();
        let put = |node: &mut Node, text: &str, is_valid: bool| {
            let is_same =
                is_valid && is_same_but_for_space(node.text().as_bytes(), text.as_bytes());
            if is_same && how == How::First {
                return Err(Not::Same);
            }
            // What stands beside the value in its line stays, and it goes on being that value.
            let beside = std::mem::take(&mut node.beside);
            let names = std::mem::take(&mut node.names);
            *node = Node::read(text, None, change.seq);
            node.names.extend(names.iter().cloned());
            if is_valid {
                node.beside = beside;
            }
            Ok(Some(names))
        };
        // The value that is changed, or the member whose name is.
        let mut value = |path: &[PathStep]| {
            if how == How::Again {
                return change.which.clone().ok_or(Not::NoRecord);
            }
            if path.is_empty() {
                return Err(Not::NoRecord);
            }
            if !is_valid {
                return Err(Not::Broken);
            }
            Ok(child.node.follow(path).ok_or(Not::NoRecord)?.names.clone())
        };
        match &change.doing {
            Doing::Set(path, text) => {
                let names = value(path)?;
                let which = child.node.name_here(&names).ok_or(Not::NoRecord)?;
                put(child.node.find(&which).ok_or(Not::NoRecord)?, text, true)
            }
            Doing::Rename(path, to, nth) => {
                let mut names = value(path)?;
                if let (Some(nth), How::First) = (nth, how) {
                    let owner = child.node.owner_of(&names[0]).ok_or(Not::NoRecord)?;
                    let Some(PathStep::Key(from)) = path.last() else {
                        return Err(Not::NoRecord);
                    };
                    let place = owner.nth(from, *nth).ok_or(Not::NoRecord)?;
                    names = owner.all[place].node.names.clone();
                }
                let which = child.node.name_here(&names).ok_or(Not::NoRecord)?;
                let owner = child.node.owner_of(&which).ok_or(Not::NoRecord)?;
                let mut all = owner.all.iter();
                let place = all.position(|child| child.is_shown() && child.node.is(&which));
                let place = place.ok_or(Not::NoRecord)?;
                let from = owner.all[place].name().ok_or(Not::NoRecord)?;
                rename(owner, &from, to, nth.map(|_| place))?;
                Ok(Some(names))
            }
            Doing::Replace(text) => put(&mut child.node, text, is_valid),
            _ => {
                child.state = match child.state {
                    State::New(number) => State::Ghost(number),
                    _ => State::Deleted,
                };
                Ok(None)
            }
        }
    }
}

/// The number of a value in a text that a bulk change has put in many places: `owner` is the
/// object that got it as a member, or else the value whose place it took. It has one for each
/// name of that.
fn number_of(owner: Which, count: u64) -> u64 {
    let mut hasher = DefaultHasher::new();
    (owner, count).hash(&mut hasher);
    hasher.finish()
}

impl Child {
    fn act(&mut self, act: &Act, seq: u64) {
        if let Act::Delete = act {
            self.state = match self.state {
                State::New(number) => State::Ghost(number),
                _ => State::Deleted,
            };
            return;
        }
        if validate(self.node.text().as_bytes()).is_err() {
            return;
        }
        let (Act::Set(path, _) | Act::Remove(path) | Act::Rename(path, _)) = act else {
            return;
        };
        self.node.act(path, act, seq);
    }
}

impl Node {
    /// The text of a bulk change as a value. `replaced` are the names of the one whose place it
    /// takes.
    fn brought(text: &str, seq: u64, owner: &[Name], replaced: Names) -> Self {
        fn number(node: &mut Node, owner: &[Name], text: &Arc<Text>) {
            let (seq, count) = node.names[0].which;
            let called = |owner: &Name| Name {
                which: (seq, number_of(owner.which, count)),
                text: Some(Arc::clone(text)),
            };
            node.names = owner.iter().map(called).collect();
            for child in node.children_mut().into_iter().flat_map(|one| &mut one.all) {
                number(&mut child.node, owner, text);
            }
        }
        let mut node = Self::read(text, None, seq);
        let stands = Text {
            replaced: replaced.clone(),
            around: owner.to_vec(),
        };
        number(&mut node, owner, &Arc::new(stands));
        node.names.extend(replaced);
        node
    }

    fn replace(&mut self, text: &str, seq: u64, owner: &[Name]) {
        if is_same_but_for_space(self.text().as_bytes(), text.as_bytes()) {
            return;
        }
        let beside = std::mem::take(&mut self.beside);
        let names = std::mem::take(&mut self.names);
        *self = Self::brought(text, seq, owner, names);
        self.beside = beside;
    }

    fn act(&mut self, path: &[FieldStep], act: &Act, seq: u64) {
        let names = self.names.clone();
        let Some((step, rest)) = path.split_first() else {
            if let Act::Set(_, text) = act {
                self.replace(text, seq, &names);
            }
            return;
        };
        let Some(children) = self.children_mut() else {
            return;
        };
        if let FieldStep::Key(name) = step {
            if !children.is_object {
                return;
            }
            if rest.is_empty() {
                children.act(name, act, seq, &names);
                return;
            }
            let mut shown = children.all.iter_mut().filter(|child| child.is_shown());
            let last = shown.rfind(|child| child.name().as_ref() == Some(name));
            if let Some(child) = last {
                child.node.act(rest, act, seq);
            }
            return;
        }
        if children.is_object {
            return;
        }
        let mut shown: Vec<&mut Child> = children
            .all
            .iter_mut()
            .filter(|child| child.is_shown())
            .collect();
        let count = shown.len() as i64;
        for (index, child) in shown.iter_mut().enumerate() {
            let is_it = match step {
                FieldStep::Position(position) => {
                    index as i64 == *position || index as i64 == *position + count
                }
                _ => true,
            };
            if is_it {
                child.node.act(rest, act, seq);
            }
        }
    }
}

impl Children {
    /// To the members with a name. `owner` is the object itself.
    fn act(&mut self, name: &str, act: &Act, seq: u64, owner: &[Name]) {
        let has =
            |child: &Child, name: &str| child.is_shown() && child.name().as_deref() == Some(name);
        match act {
            Act::Set(_, text) => {
                if let Some(child) = self.all.iter_mut().rfind(|child| has(child, name)) {
                    child.node.replace(text, seq, owner);
                } else {
                    self.add(name, Node::brought(text, seq, owner, Names::new()));
                }
            }
            Act::Remove(_) => {
                let goes: Vec<bool> = self.all.iter().map(|child| has(child, name)).collect();
                self.take_out(&goes);
            }
            Act::Rename(_, to) => {
                if name == to || !self.all.iter().any(|child| has(child, name)) {
                    return;
                }
                let goes: Vec<bool> = self.all.iter().map(|child| has(child, to)).collect();
                self.take_out(&goes);
                for child in &mut self.all {
                    if has(child, name)
                        && let Some((literal, _)) = &mut child.name
                    {
                        *literal = format!("\"{to}\"");
                        child.is_renamed = true;
                    }
                }
            }
            Act::Delete => {}
        }
    }

    /// Behind the last member, and spaced like it.
    fn add(&mut self, name: &str, node: Node) {
        let (shown, tail) = self.rendered();
        let (before, colon) = match shown.last() {
            None => {
                let is_empty = !self.all.iter().any(Child::is_first);
                if is_empty {
                    self.behind = tail;
                }
                (String::new(), ":".to_owned())
            }
            Some((before, last)) => {
                let name = self.all[*last].name.as_ref();
                let colon = name.map_or(String::new(), |(_, colon)| colon.clone());
                let comma = if shown.len() == 1 { "," } else { "" };
                let is_wide = before.is_empty() && colon.ends_with(' ');
                let before = if is_wide { " " } else { before };
                (format!("{comma}{before}"), colon)
            }
        };
        self.all.push(Child {
            start: None,
            before,
            name: Some((format!("\"{name}\""), colon)),
            is_renamed: false,
            node,
            state: State::Added,
        });
    }

    fn take_out(&mut self, goes: &[bool]) {
        if !goes.contains(&true) {
            return;
        }
        // One that stays behind some that go takes over the comma of the first of these.
        let (shown, _) = self.rendered();
        let mut comma: Option<String> = None;
        for (index, (before, place)) in shown.into_iter().enumerate() {
            let child = &mut self.all[place];
            if goes[place] {
                // The first one that is shown can have had a comma that is left out.
                let own = if child.state == State::Added {
                    Some(child.before.clone())
                } else {
                    (index > 0).then_some(before)
                };
                comma = comma.or(own);
                if child.state != State::Added {
                    child.state = State::Deleted;
                }
            } else if let Some(comma) = comma.take()
                && child.state == State::Added
            {
                child.before = comma;
            }
        }
        let mut goes = goes.iter();
        self.all.retain(|child| {
            let goes = *goes.next().expect("one for each");
            !(goes && child.state == State::Added)
        });
        // With the last member all goes that is between the brackets.
        if self.all.is_empty() {
            self.is_other |= !self.tail.is_empty();
            self.tail = String::new();
            self.behind = String::new();
        }
    }
}

/// All members with one name get another one, or only the one at a place.
fn rename(object: &mut Children, from: &str, to: &str, only: Option<usize>) -> Result<(), Not> {
    if from == to {
        return Err(Not::Same);
    }
    let shown = || |child: &&mut Child| child.is_shown();
    if object
        .all
        .iter_mut()
        .filter(shown())
        .any(|child| child.name().as_deref() == Some(to))
    {
        return Err(Not::NameTaken);
    }
    for (place, child) in object.all.iter_mut().enumerate() {
        if child.is_shown()
            && child.name().as_deref() == Some(from)
            && only.is_none_or(|only| only == place)
            && let Some((literal, _)) = &mut child.name
        {
            *literal = format!("\"{to}\"");
            child.is_renamed = true;
        }
    }
    Ok(())
}

/// What the user has done, as the model keeps it: the changes that count, and those that
/// were reverted, which still hold the places of their records.
#[derive(Clone, Debug, Default)]
pub struct Steps {
    pub changes: Vec<Change>,
    pub reverted: Vec<Change>,
}

impl Steps {
    /// The file with all changes, from the first one on. Those without a target rest.
    pub fn over(&self, file: &Model) -> Model {
        let mut all: Vec<(&Change, How)> =
            self.changes.iter().map(|one| (one, How::Again)).collect();
        all.extend(self.reverted.iter().map(|one| (one, How::Reverted)));
        all.sort_by_key(|(change, _)| change.seq);
        let mut model = file.clone();
        for (change, how) in all {
            let _ = model.make(change, how);
        }
        model
    }

    /// The numbers of the changes whose value or record is not there. `now`: the file with all
    /// changes.
    pub fn resting(&self, now: &Model) -> Vec<u64> {
        let is_made = |number: u64| {
            let is_it =
                |change: &Change| matches!(change.doing, Doing::Insert(own, _) if own == number);
            self.changes.iter().any(is_it)
        };
        let is_there = |change: &Change| {
            let Some((children, false)) = now.list(change.list) else {
                return false;
            };
            let child = |id: Id| {
                children.all.iter().find(|child| match (id, child.state) {
                    (Id::File(start), State::There) => child.start == Some(start),
                    (Id::New(number), State::New(own)) => number == own,
                    _ => false,
                })
            };
            match (&change.doing, change.record) {
                (Doing::Delete, _) => true,
                (Doing::Bulk(ids, Act::Delete), _) => ids.iter().any(|id| match id {
                    Id::File(_) => true,
                    Id::New(number) => is_made(*number),
                }),
                (Doing::Bulk(ids, _), _) => ids.iter().any(|id| child(*id).is_some()),
                (Doing::Insert(number, _) | Doing::Duplicate(number), _) => {
                    child(Id::New(*number)).is_some()
                }
                (_, None) => false,
                (doing, Some(record)) => child(record).is_some_and(|child| match doing {
                    Doing::Set(path, _) | Doing::Rename(path, ..) if !path.is_empty() => {
                        let names = change.which.as_deref().unwrap_or_default();
                        child.node.clone().name_here(names).is_some()
                    }
                    _ => true,
                }),
            }
        };
        let resting = self.changes.iter().filter(|change| !is_there(change));
        resting.map(|change| change.seq).collect()
    }

    pub fn revert(&mut self, seq: u64) {
        let of = |change: &Change| match change.doing {
            Doing::Insert(number, _) => Some(number),
            _ => None,
        };
        let number = self
            .changes
            .iter()
            .find(|change| change.seq == seq)
            .and_then(of);
        let goes = |change: &Change| {
            let is_edit = !matches!(change.doing, Doing::Insert(..));
            let is_of_it = number.is_some() && change.record == number.map(Id::New);
            change.seq == seq || is_edit && is_of_it
        };
        let gone = self
            .changes
            .iter()
            .filter(|one| goes(one) && of(one).is_some());
        let gone: Vec<Change> = gone.cloned().collect();
        self.reverted.extend(gone);
        self.changes.retain(|change| !goes(change));
    }
}

/// A file by chance. Doubled names, empty lists, white space around all but behind a comma
/// or a colon no space, and in lines some that are broken or empty.
pub fn file(chance: &mut Chance, is_document: bool) -> String {
    let mut text = String::new();
    if is_document {
        let is_object = chance.below(3) == 0;
        container(chance, 0, is_object, &mut text);
        return text;
    }
    let line_end = *chance.of(&["\n", "\n", "\r\n"]);
    let lines = 1 + chance.below(4);
    for line in 0..lines {
        match chance.below(12) {
            0 => {}
            1 => text += "{\"a\":1,}",
            2 => text += "1 2",
            3 => {
                text += " ";
                value(chance, 0, &mut text);
                text += "\t";
            }
            _ => value(chance, 0, &mut text),
        }
        let is_last = line + 1 == lines;
        // An empty line without an end is none.
        if !is_last || text.ends_with('\n') || chance.below(2) == 0 {
            text += line_end;
        }
    }
    text
}

/// One or two objects, as lines or as a document that is one of them, in which few names stand
/// for many members.
pub fn doubled(chance: &mut Chance, is_document: bool) -> String {
    let mut text = String::new();
    for line in 0..if is_document { 1 } else { 1 + chance.below(2) } {
        if line > 0 {
            text.push('\n');
        }
        text.push('{');
        for at in 0..2 + chance.below(5) {
            if at > 0 {
                text.push(',');
            }
            text += &format!("\"{}\":", chance.of(&["a", "a", "b", "\\u0061", "c"]));
            text += chance.of(&[
                "1",
                "null",
                "\"\"",
                "{\"a\":1,\"a\":2}",
                "[{\"a\":3,\"b\":4,\"a\":5}]",
            ]);
        }
        text.push('}');
    }
    text
}

/// One or two small objects with other names, whose values are often objects, too.
pub fn small(chance: &mut Chance, is_document: bool) -> String {
    let object = |chance: &mut Chance| {
        let names = [["a", "b", "c"], ["c", "a", "b"], ["b", "d", "a"]];
        let names = &chance.of(&names)[..1 + chance.below(3)];
        let member = |name: &&str| {
            let value = chance.of(&["1", "{}", "{\"a\":2}", "{\"b\":3,\"a\":{\"a\":4}}"]);
            format!("\"{name}\":{value}")
        };
        let all: Vec<String> = names.iter().map(member).collect();
        format!("{{{}}}", all.join(","))
    };
    if is_document {
        return object(chance);
    }
    let lines = 1 + chance.below(2);
    (0..lines).map(|_| object(chance) + "\n").collect()
}

pub const NAMES: [&str; 5] = ["a", "b", "c", "\\u0061", "long name"];

fn space(chance: &mut Chance, text: &mut String) {
    *text += chance.of(&["", "", "", "\t", "\t\t"]);
}

fn value(chance: &mut Chance, depth: usize, text: &mut String) {
    match chance.below(if depth < 3 { 6 } else { 2 }) {
        0 => *text += chance.of(&["\"x, y\"", "null", "true", "\"\""]),
        1 => *text += &chance.below(100).to_string(),
        kind => container(chance, depth, kind < 4, text),
    }
}

fn container(chance: &mut Chance, depth: usize, is_object: bool, text: &mut String) {
    text.push(if is_object { '{' } else { '[' });
    space(chance, text);
    for at in 0..chance.below(5) {
        if at > 0 {
            *text += chance.of(&["", "", " ", "\t"]);
            text.push(',');
            space(chance, text);
        }
        if is_object {
            *text += &format!("\"{}\"", chance.of(&NAMES));
            space(chance, text);
            text.push(':');
            space(chance, text);
        }
        value(chance, depth + 1, text);
        space(chance, text);
    }
    text.push(if is_object { '}' } else { ']' });
}
