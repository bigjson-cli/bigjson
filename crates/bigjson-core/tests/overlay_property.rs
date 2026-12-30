//! All that the overlay says, against a model that keeps every record as a text of its own
//! and plays the list of changes from its start.

mod overlay_support;

#[path = "usage_overlay/model.rs"]
mod model;

use std::collections::BTreeMap;
use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::error::ErrorCode;
use bigjson_core::overlay::Mark;
use bigjson_core::overlay::changes::{Action, NewChange, Overlay, Place, Refused, Step};
use bigjson_core::path::{ContainerPath, FieldPath, FieldStep, PathStep};
use bigjson_core::record::RecordId;

use model::{Act, Chance, Child, Doing, How, Id, List, Model, Node, Not, State, Steps};
use overlay_support::{
    Opened, document, insert, item, key, lines, named, new_ones, now, records, rename, rename_nth,
    replace, saved, seen, set, set_of,
};

/// How everything looks to the model at one moment: each record of the file by its
/// container and offset, the new ones of each container, and the whole file.
#[derive(Clone, Debug, PartialEq)]
struct Looks {
    records: Vec<((List, u64), Look)>,
    new: Vec<(List, Vec<(u64, String)>)>,
    text: String,
    /// The way to each container that is still there.
    ways: Vec<(u64, Option<Vec<PathStep>>)>,
}

/// A record: its mark, its text and its name if that is another one. No text: nobody knows
/// how it looked in a value that was replaced.
type Look = (Option<Mark>, Option<String>, Option<String>);

/// What the random steps are most often about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum About {
    /// Files and steps of every kind.
    All,
    /// Objects in which names occur more than once, and renames of one member and of all.
    Names,
    /// Small objects in which the same few names go and come, and old steps that are taken back one
    /// by one, so that a name leads to one member and then to another.
    Reverts,
}

/// A random file, opened and as a model, with all its containers.
struct Case {
    open: Opened,
    file: Model,
    text: String,
    places: Vec<(List, Place)>,
    is_document: bool,
}

impl Case {
    fn new(chance: &mut Chance, is_document: bool, about: About) -> Self {
        let text = match about {
            About::All => model::file(chance, is_document),
            About::Names => model::doubled(chance, is_document),
            About::Reverts => model::small(chance, is_document),
        };
        let (open, file) = if is_document {
            (document(&text), Model::document(&text))
        } else {
            (lines(&text), Model::lines(&text))
        };
        let mut places = vec![(None, open.root())];
        for (start, (record, steps)) in file.containers() {
            places.push((Some(start), open.inside(record, &steps)));
        }
        Self {
            open,
            file,
            text,
            places,
            is_document,
        }
    }

    fn looks(&self, now: &Model) -> Looks {
        let mut all = Looks {
            records: Vec::new(),
            new: Vec::new(),
            text: self.whole(now),
            ways: Vec::new(),
        };
        for (list, _) in &self.places {
            let (original, _) = self.file.list(*list).expect("the file has it");
            let current = now.list(*list);
            for record in &original.all {
                let start = record.start.expect("it is in the file");
                let look = match &current {
                    None => (Some(Mark::Deleted), None, None),
                    Some((children, is_gone)) => {
                        let mut all = children.all.iter();
                        let child = all.find(|child| child.start == Some(start));
                        let child = child.expect("records of the file stay in their list");
                        let mark = if *is_gone || child.state == State::Deleted {
                            Some(Mark::Deleted)
                        } else {
                            child.is_touched().then_some(Mark::Edited)
                        };
                        let name = child.is_renamed.then(|| child.name()).flatten();
                        (mark, Some(child.node.text()), name.filter(|_| !is_gone))
                    }
                };
                all.records.push(((*list, start), look));
            }
            let new = current.iter().filter(|(_, is_gone)| !is_gone);
            let new = new.flat_map(|(children, _)| &children.all);
            let new = new.filter_map(|child| match child.state {
                State::New(number) => Some((number, child.node.text())),
                _ => None,
            });
            all.new.push((*list, new.collect()));
            if let Some(start) = list {
                all.ways.push((*start, way_to(&now.root.all, *start)));
            }
        }
        all
    }

    /// The file as it is written.
    fn whole(&self, now: &Model) -> String {
        if self.is_document {
            let brackets = if self.text.starts_with('{') {
                ("{", "}")
            } else {
                ("[", "]")
            };
            return format!("{}{}{}", brackets.0, now.root.text(), brackets.1);
        }
        // All lines of these files have the same line end. The last one may have none.
        let line_end = if self.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let shown = now.root.all.iter().filter(|child| child.is_shown());
        let all: Vec<String> = shown.map(|child| child.node.text()).collect();
        let mut text = all.join(line_end);
        if !all.is_empty() && self.text.ends_with('\n') {
            text += line_end;
        }
        text
    }

    /// What the overlay says of all that.
    fn check(&self, overlay: &Arc<Overlay>, expected: &Looks, threads: usize) {
        let mut left = expected.records.iter();
        for ((_, place), (_, new)) in self.places.iter().zip(&expected.new) {
            // It compares the marks, too.
            let all = seen(overlay, place);
            for (record, (mark, text)) in records(place).iter().zip(all) {
                let ((_, start), look) = left.next().expect("the model has as many");
                assert_eq!(record.start, *start);
                assert_eq!(mark, look.0, "the mark of {start}");
                if let Some(expected) = &look.1 {
                    assert_eq!(text, *expected, "the text of {start}");
                }
                let Some(now) = now(overlay, place, record) else {
                    continue;
                };
                assert_eq!(now.key, look.2, "the name of {start}");
                if look.1.is_some() && mark == Some(Mark::Edited) {
                    assert!(!now.changed.is_empty() || now.key.is_some());
                    for path in now.changed.iter().filter(|path| !path.is_empty()) {
                        let value = Node::read(&text, None, 0);
                        assert!(value.has_way(path), "{path:?} in {text}");
                    }
                }
            }
            let numbers = new_ones(overlay, place).into_iter().map(|(id, text)| {
                let number = id.rsplit('+').next().and_then(|number| number.parse().ok());
                (number.expect("an id ends with a number"), text)
            });
            assert_eq!(numbers.collect::<Vec<(u64, String)>>(), *new);
        }
        assert!(left.next().is_none());
        let written = saved(overlay, &self.text.as_bytes().to_vec(), threads);
        assert_eq!(written, expected.text, "the file");
        for ((start, way), (_, place)) in expected.ways.iter().zip(&self.places[1..]) {
            let after = overlay.path_after(&place.path, Some(77), &Cancel::new());
            let after = after.expect("the file can be read");
            let expected = way
                .clone()
                .map(|steps| ContainerPath::Inside { record: 77, steps });
            assert_eq!(after, expected, "the way to {start}");
        }
    }

    /// Whatever looks different is named. More may be named.
    fn check_differs(
        &self,
        (before, old): (&Arc<Overlay>, &Looks),
        (after, new): (&Arc<Overlay>, &Looks),
    ) {
        for (list, place) in &self.places {
            let numbers = named(place, &*after.differs_from(before, place));
            let ids = after.touched_since(before, place, 1_000, &Cancel::new());
            let ids = ids.expect("the file can be read");
            let of_list = |looks: &Looks| {
                let records = looks.records.iter().filter(|((own, _), _)| own == list);
                records.cloned().collect::<Vec<_>>()
            };
            for (index, (one, other)) in of_list(old).iter().zip(&of_list(new)).enumerate() {
                if one == other {
                    continue;
                }
                assert!(numbers.contains(&(index as u64 + 1)), "{one:?} {other:?}");
                let id = RecordId::File(one.0.1);
                assert!(ids.as_ref().is_none_or(|ids| ids.contains(&id)));
            }
            let new_of = |looks: &Looks| {
                let mut all = looks.new.iter().filter(|(own, _)| own == list);
                all.next().map_or(Vec::new(), |(_, new)| new.clone())
            };
            let (one, other) = (new_of(old), new_of(new));
            let is_named = |number: u64| {
                let is_it = |id: &RecordId| matches!(id, RecordId::Inserted { sequence, .. } if *sequence == number);
                ids.as_ref().is_none_or(|ids| ids.iter().any(is_it))
            };
            let differing = one.iter().filter(|new| !other.contains(new));
            for (number, _) in differing.chain(other.iter().filter(|new| !one.contains(new))) {
                assert!(is_named(*number), "{number}");
            }
        }
    }

    /// The way in the file to a list or an object that is shown in a record.
    fn check_path_in_file(&self, chance: &mut Chance, now: &Model, overlay: &Arc<Overlay>) {
        let (list, place) = chance.of(&self.places);
        let Some((children, false)) = now.list(*list) else {
            return;
        };
        let there = |child: &&Child| child.state == State::There;
        let all: Vec<&Child> = children.all.iter().filter(there).collect();
        if all.is_empty() {
            return;
        }
        let child = *chance.of(&all);
        let path = random_path(chance, &child.node, 3);
        let mut node = &child.node;
        for step in &path {
            match node.child(step) {
                Some(next) => node = next,
                None => return,
            }
        }
        if bigjson_core::scan::validate(child.node.text().as_bytes()).is_err() {
            return;
        }
        let record = RecordId::File(child.start.expect("it is in the file"));
        let found = overlay.path_in_file(place, record, &path, &Cancel::new());
        let found = found.expect("the file can be read");
        let start = node.start.filter(|_| node.children().is_some());
        let expected = start.and_then(|start| {
            let mut all = self.places.iter();
            Some(all.find(|(list, _)| *list == Some(start))?.1.path.clone())
        });
        assert_eq!(found, expected, "{path:?} in {}", child.node.text());
    }
}

/// The way to the container that starts there in the file, among all that is shown.
fn way_to(records: &[Child], start: u64) -> Option<Vec<PathStep>> {
    fn go(node: &Node, start: u64, way: &mut Vec<PathStep>) -> bool {
        if node.start == Some(start) && node.children().is_some() {
            return true;
        }
        let Some(children) = node.children() else {
            return false;
        };
        let shown = children.all.iter().filter(|child| child.is_shown());
        for (index, child) in shown.enumerate() {
            way.push(child.name().map_or(item(index as u64), PathStep::Key));
            if go(&child.node, start, way) {
                return true;
            }
            way.pop();
        }
        false
    }
    let mut way = Vec::new();
    let mut shown = records.iter().filter(|child| child.is_shown());
    shown
        .any(|child| go(&child.node, start, &mut way))
        .then_some(way)
}

/// A way into a value of the model that mostly leads somewhere.
fn random_path(chance: &mut Chance, node: &Node, stop: usize) -> Vec<PathStep> {
    let mut path = Vec::new();
    let mut node = node;
    while let Some(children) = node.children() {
        let shown: Vec<_> = children.all.iter().filter(|one| one.is_shown()).collect();
        if chance.below(stop) == 0 && !path.is_empty() {
            break;
        }
        if shown.is_empty() || chance.below(15) == 0 {
            let steps = [key("a"), item(0), item(7), key("none")];
            path.push(chance.of(&steps).clone());
            break;
        }
        let at = chance.below(shown.len());
        path.push(match shown[at].name() {
            Some(name) => key(&name),
            None => item(at as u64),
        });
        node = &shown[at].node;
    }
    path
}

/// A path of a bulk change that leads somewhere in one of the records.
fn random_field(chance: &mut Chance, node: &Node) -> Vec<FieldStep> {
    let mut path: Vec<FieldStep> = random_path(chance, node, 4)
        .into_iter()
        .map(|step| match step {
            PathStep::Key(name) => FieldStep::Key(name),
            PathStep::Position(position) => match chance.below(4) {
                0 => FieldStep::Position(position as i64),
                1 => FieldStep::Position(-1),
                _ => FieldStep::Each,
            },
        })
        .collect();
    // Most often it is about a member.
    if chance.below(4) > 0 && !matches!(path.last(), Some(FieldStep::Key(_))) {
        path.push(FieldStep::Key((*chance.of(&["a", "b", "c"])).to_owned()));
    }
    path
}

const TEXTS: [&str; 9] = [
    "1",
    "\"new\"",
    "null",
    "{\"k\":1,\"m\":[2,3]}",
    "[4,[5],{\"k\":6}]",
    "[]",
    "{}",
    // No space behind a comma or a colon: the model does not know how that changes the
    // spacing of what comes later.
    " {\t\"a\" :[\t7 ,8\t]\t} ",
    "{\"b\":0,\"b\":1}",
];

const NAMES: [&str; 5] = ["a", "b", "c", "d", "new name"];

/// The model's name for a refusal.
fn is_expected(refused: &Refused, not: Not) -> bool {
    match (refused, not) {
        // In a record that is deleted, and in a value that was replaced before: either.
        (Refused::IsDeleted, Not::Deleted | Not::ListGone)
        | (Refused::IsBroken, Not::Broken)
        | (Refused::NameTaken, Not::NameTaken)
        | (Refused::IsObject, Not::IsObject) => true,
        (Refused::File(error), Not::ListGone) => error.code() == ErrorCode::ContainerGone,
        (Refused::File(error), Not::NoRecord) => error.code() == ErrorCode::BadId,
        _ => false,
    }
}

/// How often the steps of the cases did what they are there for.
#[derive(Default, Debug)]
struct Tally(BTreeMap<&'static str, usize>);

impl Tally {
    fn count(&mut self, what: &'static str, is_it: bool) {
        *self.0.entry(what).or_default() += usize::from(is_it);
    }
}

/// A change to make, for both sides.
enum Next {
    One(NewChange),
    Bulk(Vec<Id>, Action),
}

/// What the test knows of the steps that were made.
struct Known {
    /// All states up to now.
    states: Vec<Steps>,
    /// Where undo and redo stand.
    at: usize,
    seq: u64,
    /// For each new record the one that it follows.
    afters: Vec<Option<u64>>,
}

impl Known {
    fn push(&mut self, next: Steps) {
        self.states.truncate(self.at + 1);
        self.states.push(next);
        self.at += 1;
    }

    fn id(&self, id: Id) -> RecordId {
        match id {
            Id::File(start) => RecordId::File(start),
            Id::New(sequence) => RecordId::Inserted {
                after: self.afters[sequence as usize - 1],
                sequence,
            },
        }
    }
}

fn compact(text: &str) -> String {
    let style = bigjson_core::overlay::text::Style::Line { is_wide: false };
    let text = bigjson_core::overlay::text::respaced(text, &style).expect("it is JSON");
    String::from_utf8(text).expect("it is UTF-8")
}

/// A random step: its record, whether that is a new one that is gone, and the step for the model
/// and for the program.
type Random = (Option<Id>, bool, Doing, Next);

/// A random bulk change of records of a container.
fn random_bulk(
    chance: &mut Chance,
    now: &Model,
    list: List,
    name: Option<&str>,
) -> Option<(Doing, Next)> {
    let (children, _) = now.list(list)?;
    let mut ids = Vec::new();
    let is_all = chance.below(3) == 0;
    let mut one = None;
    for child in &children.all {
        let id = match child.state {
            State::There => Id::File(child.start?),
            State::New(number) => Id::New(number),
            _ => continue,
        };
        if is_all || chance.below(3) > 0 {
            ids.push(id);
            if one.is_none() || chance.below(3) == 0 {
                one = Some(&child.node);
            }
        }
    }
    let mut path = random_field(chance, one?);
    if let Some(name) = name {
        path.truncate(chance.below(2));
        path.push(FieldStep::Key(name.to_owned()));
    }
    let field = FieldPath(path.clone());
    let text = *chance.of(&TEXTS);
    let to = (*chance.of(&NAMES)).to_owned();
    let (act, action) = match chance.below(10) {
        0..4 => {
            let action = Action::Set {
                path: field,
                text: text.to_owned(),
            };
            (Act::Set(path, text.trim().to_owned()), action)
        }
        4..6 => (Act::Remove(path), Action::Remove { path: field }),
        6..9 => {
            let action = Action::Rename {
                path: field,
                to: to.clone(),
            };
            (Act::Rename(path, to), action)
        }
        _ => (Act::Delete, Action::Delete),
    };
    Some((Doing::Bulk(ids.clone(), act), Next::Bulk(ids, action)))
}

/// A rename of one of the members of an object with the same name, or of all of them. Now and
/// then of one that is not there.
fn random_rename(chance: &mut Chance, now: &Model, list: List) -> Option<Random> {
    let (children, _) = now.list(list)?;
    let of_file = |child: &&Child| child.state == State::There;
    let all: Vec<&Child> = children.all.iter().filter(of_file).collect();
    let child = (!all.is_empty()).then(|| *chance.of(&all))?;
    let id = Id::File(child.start.expect("it is in the file"));
    let is_record = children.is_object && chance.below(3) == 0;
    let mut path = Vec::new();
    if !is_record {
        path = random_path(chance, &child.node, 3);
        if !matches!(path.last(), Some(PathStep::Key(_))) {
            path.push(key(chance.of(&["a", "b"])));
        }
    }
    // How many have the name, for a path that leads somewhere.
    let owner = path.split_last().and_then(|(last, way)| {
        let mut way = way.iter();
        let owner = way.try_fold(&child.node, |node, step| node.child(step))?;
        Some((owner.children()?, last))
    });
    let same = owner.map_or(1, |(children, last)| {
        let has = |child: &&Child| {
            child.is_shown() && child.name().map(PathStep::Key).as_ref() == Some(last)
        };
        children.all.iter().filter(has).count()
    });
    let nth = match chance.below(40) {
        0 => Some(0),
        1 => Some(same as u64 + 1),
        2..9 => None,
        _ => Some(1 + chance.below(same) as u64),
    };
    let nth = nth.filter(|_| !is_record || chance.below(8) == 0);
    let to = *chance.of(&["a", "b", "c", "d", "e", "f", "g"]);
    let doing = Doing::Rename(path.clone(), to.to_owned(), nth);
    let change = match nth {
        Some(nth) => rename_nth(&path, to, nth),
        None => rename(&path, to),
    };
    Some((Some(id), false, doing, Next::One(change)))
}

/// A step of [`About::Reverts`]: a member goes, comes or gets another name, or a bulk change or an
/// edit is about one of the same few names.
fn random_small(chance: &mut Chance, case: &Case, now: &Model) -> Option<(usize, Random)> {
    let name = *chance.of(&["a", "b", "c"]);
    let kind = chance.below(10);
    let at = match kind {
        0..5 => chance.below(case.places.len()),
        _ => 0,
    };
    let list = case.places[at].0;
    let (children, _) = now.list(list)?;
    let there = |child: &&Child| child.state == State::There;
    let all: Vec<&Child> = children.all.iter().filter(there).collect();
    let child = (!all.is_empty()).then(|| *chance.of(&all))?;
    let id = child.start.map(Id::File);
    let (doing, change) = match kind {
        0..2 => (Doing::Delete, NewChange::Delete),
        2..5 if children.is_object => (
            Doing::Rename(Vec::new(), name.to_owned(), None),
            rename(&[], name),
        ),
        5..8 => {
            let (doing, next) = random_bulk(chance, now, list, Some(name))?;
            return Some((at, (None, false, doing, next)));
        }
        _ => {
            let path = random_path(chance, &child.node, 3);
            let text = (*chance.of(&["7", "{\"a\":8}", "{}"])).to_owned();
            let change = set(&path, &text);
            (Doing::Set(path, text), change)
        }
    };
    Some((at, (id, false, doing, Next::One(change))))
}

/// A random change of one record, which may not be there.
fn random_change(
    chance: &mut Chance,
    case: &Case,
    now: &Model,
    list: List,
    known: &Known,
) -> Random {
    let (children, _) = case.file.list(list).expect("the file has it");
    let of_file = !children.all.is_empty() && chance.below(3) > 0;
    let count = known.afters.len();
    let record = if of_file {
        let start = chance.of(&children.all).start;
        Some(Id::File(start.expect("it is in the file")))
    } else if count > 0 && chance.below(4) > 0 {
        // A new record of this list or of another one, also one that is gone.
        let shown = now.list(list).map(|(children, _)| children.all.clone());
        let of_new = |child: &Child| match child.state {
            State::New(number) => Some(number),
            _ => None,
        };
        let shown: Vec<u64> = shown.iter().flatten().filter_map(of_new).collect();
        if shown.is_empty() || chance.below(8) == 0 {
            Some(Id::New(1 + chance.below(count) as u64))
        } else {
            Some(Id::New(*chance.of(&shown)))
        }
    } else {
        None
    };
    let node = now.list(list).and_then(|(children, _)| {
        let is_it = |child: &&Child| match record {
            Some(Id::File(start)) => child.start == Some(start),
            Some(Id::New(number)) => child.state == State::New(number),
            None => false,
        };
        Some(children.all.iter().find(is_it)?.node.clone())
    });
    let path = |chance: &mut Chance| match &node {
        Some(node) => random_path(chance, node, 4),
        None => vec![key("a")],
    };
    let text = *chance.of(&TEXTS);
    let number = count as u64 + 1;
    // Without a record, and for a number, most kinds would only be refused.
    let is_plain = node.as_ref().is_some_and(|node| node.children().is_none());
    let is_open = chance.below(12) == 0;
    let kind = match (chance.below(12), record) {
        (kind, _) if is_open => kind,
        (_, None) => 7,
        (0..4, _) if is_plain => 6,
        (kind, _) => kind,
    };
    let (doing, change) = match kind {
        0..4 => {
            let path = path(chance);
            // A value on one line keeps its spacing.
            let is_line = !text.contains(['\n', '\r']);
            let after = if is_line {
                text.trim().to_owned()
            } else {
                compact(text)
            };
            (Doing::Set(path.clone(), after), set(&path, text))
        }
        4 | 5 => {
            let is_member = list.is_none() || chance.below(2) == 0;
            let path = if is_member { Vec::new() } else { path(chance) };
            let to = *chance.of(&NAMES);
            let doing = Doing::Rename(path.clone(), to.to_owned(), None);
            (doing, rename(&path, to))
        }
        6 => (Doing::Replace(compact(text)), replace(text)),
        7 | 8 => (Doing::Insert(number, compact(text)), insert(text)),
        9 => (Doing::Duplicate(number), NewChange::Duplicate),
        _ => (Doing::Delete, NewChange::Delete),
    };
    let is_ghost = matches!(record, Some(Id::New(_))) && node.is_none();
    (record, is_ghost, doing, Next::One(change))
}

/// Makes a random change on both sides and compares what they say.
fn random_step(
    chance: &mut Chance,
    case: &mut Case,
    known: &mut Known,
    (tally, about): (&mut Tally, About),
) {
    let now = known.states[known.at].over(&case.file);
    let small = (about == About::Reverts).then(|| random_small(chance, case, &now));
    let (at, small) = match small {
        None => (chance.below(case.places.len()), None),
        Some(Some((at, small))) => (at, Some(small)),
        Some(None) => return,
    };
    let (list, place) = case.places[at].clone();
    let renamed = if about == About::Names && chance.below(5) < 3 {
        random_rename(chance, &now, list)
    } else {
        small
    };
    let bulk = if renamed.is_none() && chance.below(5) < 2 {
        random_bulk(chance, &now, list, None)
    } else {
        None
    };
    let (record, is_ghost, doing, next) = match (renamed, bulk) {
        (Some(renamed), _) => renamed,
        (_, Some((doing, next))) => (None, false, doing, next),
        _ => random_change(chance, case, &now, list, known),
    };
    let is_one = matches!(doing, Doing::Rename(_, _, Some(_)));
    let mut change = model::Change {
        which: None,
        seq: known.seq + 1,
        list,
        record,
        doing,
    };
    let mut after = now.clone();
    let made = after.make(&change, How::First);
    let made = if is_ghost && made.is_ok() {
        Err(Not::NoRecord)
    } else {
        made
    };
    let is_bulk = matches!(next, Next::Bulk(..));
    let applied = match next {
        Next::One(change) => {
            let id = record.map(|record| known.id(record));
            case.open.add(&place, id, change)
        }
        Next::Bulk(ids, action) => {
            let all = records(&place);
            let places = all.iter().enumerate();
            let places = places.filter(|(_, record)| ids.contains(&Id::File(record.start)));
            let places: Vec<usize> = places.map(|(place, _)| place).collect();
            let is_new = |id: &&Id| matches!(id, Id::New(_));
            let new: Vec<RecordId> = ids.iter().filter(is_new).map(|id| known.id(*id)).collect();
            let set = set_of(&place, &places, &new);
            assert_eq!(set.count(), ids.len() as u64);
            case.open.try_bulk(&place, set, action)
        }
    };
    match (made, applied) {
        (Ok(which), Ok(applied)) => {
            change.which = which;
            known.seq += 1;
            assert!(applied.is_changed, "{change:?}");
            assert_eq!((applied.is_bulk, applied.seq), (is_bulk, Some(known.seq)));
            if let Some(new) = applied.id {
                let RecordId::Inserted { after: file, .. } = new else {
                    panic!("a new record is not in the file");
                };
                known.afters.push(file);
                // Later the copy is made of this text, and not of the record.
                if let Doing::Duplicate(number) = change.doing {
                    let (children, _) = after.list(list).expect("it is there");
                    let is_it = |child: &&Child| child.state == State::New(number);
                    let copy = children.all.iter().find(is_it).expect("a copy");
                    change.doing = Doing::Insert(number, copy.node.text());
                }
            }
            tally.count("made", !is_bulk);
            tally.count("one renamed", is_one);
            tally.count("bulk", is_bulk);
            tally.count("nested bulk", is_bulk && list.is_some());
            let mut steps = known.states[known.at].clone();
            let had_bulk = steps
                .changes
                .iter()
                .any(|one| matches!(one.doing, Doing::Bulk(..)));
            tally.count("on top of a bulk change", had_bulk && !is_bulk);
            steps.changes.push(change);
            known.push(steps);
        }
        (Err(Not::Same), Ok(applied)) => {
            assert!(!applied.is_changed, "{change:?}");
            tally.count("same", true);
        }
        (Err(not), Err(refused)) => {
            assert!(
                is_expected(&refused, not),
                "{refused:?} for {not:?}: {change:?}"
            );
            tally.count("refused", true);
        }
        (expected, got) => panic!("{expected:?}, and not {got:?}: {change:?}"),
    }
}

/// The changes that are said to rest are those whose value or record is gone.
fn check_resting(case: &Case, steps: &Steps, now: &Model, tally: &mut Tally) {
    let all: Vec<u64> = steps.changes.iter().map(|change| change.seq).collect();
    let resting = case.open.changes.resting(&all, &Cancel::new());
    let mut resting: Vec<u64> = resting.expect("nothing stops it").into_iter().collect();
    resting.sort_unstable();
    assert_eq!(resting, steps.resting(now), "{:#?}", steps.changes);
    for change in &steps.changes {
        let is_bulk = matches!(change.doing, Doing::Bulk(..));
        let is_marked = resting.contains(&change.seq);
        tally.count("marked", is_marked && !is_bulk);
        tally.count("marked bulk", is_marked && is_bulk);
    }
}

fn random_steps(seed: u64, tally: &mut Tally, about: About) {
    let mut chance = Chance(seed);
    let mut case = Case::new(&mut chance, seed.is_multiple_of(2), about);
    let mut known = Known {
        states: vec![Steps::default()],
        at: 0,
        seq: 0,
        afters: Vec::new(),
    };
    let is_loud = std::env::var("BIGJSON_TEST_LOUD").is_ok();
    if is_loud {
        eprintln!("{:?}", case.text);
    }
    let first = case.looks(&case.file);
    let mut moments = vec![(case.open.changes.overlay(), first)];
    let count = if about == About::Reverts {
        200
    } else {
        1 + chance.below(40)
    };
    for step in 0..count {
        let what = match chance.below(20) {
            6..9 if about == About::Reverts => 3,
            what => what,
        };
        match what {
            0 | 1 => {
                assert_eq!(case.open.undo(), known.at > 0);
                known.at = known.at.saturating_sub(1);
            }
            2 => {
                let could = known.at + 1 < known.states.len();
                assert_eq!(case.open.redo(), could);
                known.at += usize::from(could);
            }
            3..6 => {
                let changes = &known.states[known.at].changes;
                if changes.is_empty() {
                    continue;
                }
                let reverted = chance.of(changes);
                let seq = reverted.seq;
                let is_bulk = matches!(reverted.doing, Doing::Bulk(..));
                tally.count("reverted", !is_bulk);
                tally.count(
                    "reverted bulk",
                    is_bulk && changes.last().is_some_and(|last| last.seq > seq),
                );
                let mut next = known.states[known.at].clone();
                next.revert(seq);
                if is_loud {
                    eprintln!("revert {seq}");
                }
                assert_eq!(case.open.revert(seq).is_bulk, is_bulk);
                known.push(next);
            }
            6 if chance.below(5) == 0 => {
                let applied = case.open.step(Step::Discard).expect("discarded");
                if applied.is_changed {
                    known.push(Steps::default());
                }
            }
            _ => random_step(&mut chance, &mut case, &mut known, (tally, about)),
        }
        let steps = &known.states[known.at];
        if is_loud {
            eprintln!("step {step}: {:#?}", steps.changes.last());
        }
        let numbers: Vec<u64> = case.open.changes.list().map(|entry| entry.seq).collect();
        assert!(steps.changes.iter().map(|change| change.seq).eq(numbers));
        let now = steps.over(&case.file);
        check_resting(&case, steps, &now, tally);
        let mut rests = case.file.clone();
        for change in &steps.changes {
            tally.count("resting", rests.make(change, How::Again).is_err());
        }
        let looks = case.looks(&now);
        if is_loud {
            eprintln!("{:?}", looks.text);
        }
        let overlay = case.open.changes.overlay();
        // In a long run only the file is compared after most steps.
        if about == About::Reverts && step % 20 > 0 && step + 1 < count {
            let written = saved(&overlay, &case.text.as_bytes().to_vec(), 1);
            assert_eq!(written, looks.text, "the file");
            continue;
        }
        case.check(&overlay, &looks, 1 + (seed as usize + step) % 3);
        case.check_path_in_file(&mut chance, &now, &overlay);
        moments.push((overlay, looks));
        for _ in 0..2 {
            let one = chance.below(moments.len());
            let (one, other) = (&moments[one], &moments[moments.len() - 1]);
            case.check_differs((&one.0, &one.1), (&other.0, &other.1));
        }
    }
    // The old moments look as they did.
    let (overlay, looks) = chance.of(&moments);
    case.check(overlay, looks, 2);
}

/// Cases beyond the first ones that have found a fault, among more than a million.
const FOUND: [u64; 26] = [
    8_117, 17_706, 21_990, 24_364, 33_466, 52_183, 54_634, 57_448, 69_014, 406_994, 592_623,
    850_903, 1_118_032, 1_139_247, 1_152_311, 1_305_015, 1_335_082, 2_435_755, 5_012_103,
    5_026_873, 5_030_422, 5_042_969, 5_046_012, 5_088_008, 5_096_101, 5_113_727,
];

/// Runs so many seeds from the first one on, or what the environment says, and gives what was
/// done. `None` when there are too few of them to count.
fn run(found: &[u64], cases: u64, about: About) -> Option<Tally> {
    let first = std::env::var("BIGJSON_TEST_SEED").ok();
    let count = std::env::var("BIGJSON_TEST_CASES").ok();
    let count = match (count, &first) {
        (Some(count), _) => count.parse().expect("a number"),
        (None, Some(_)) => 1,
        (None, None) => cases,
    };
    let first: u64 = first.map_or(1, |seed| seed.parse().expect("a number"));
    let mut tally = Tally::default();
    let found = found.iter().copied().filter(|_| count == cases);
    for seed in found.chain(first..first + count) {
        let one = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            random_steps(seed, &mut tally, about);
        }));
        if let Err(fault) = one {
            eprintln!("seed {seed}: run it alone with BIGJSON_TEST_SEED={seed}");
            std::panic::resume_unwind(fault);
        }
    }
    println!("{tally:?}");
    (count >= cases).then_some(tally)
}

impl Tally {
    /// Each of these was there often enough.
    fn has(&self, all: &[&str], least: usize) {
        for what in all {
            let count = self.0.get(what).copied().unwrap_or(0);
            assert!(count > least, "{what}: only {count}");
        }
    }
}

/// Each change stays with what it has changed, whatever goes and comes: a single one with its
/// value, a bulk one with its records.
#[test]
fn random_steps_with_bulk_changes_do_what_a_model_does() {
    const CASES: u64 = 1_000;
    let Some(tally) = run(&FOUND, CASES, About::All) else {
        return;
    };
    let all = [
        "made",
        "refused",
        "same",
        "reverted",
        "resting",
        "marked",
        "marked bulk",
        "bulk",
        "nested bulk",
        "on top of a bulk change",
        "reverted bulk",
    ];
    tally.has(&all, CASES as usize / 20);
}

/// Of members with one name each is one of its own: a rename of one leaves the others alone, and
/// stays with it.
#[test]
fn random_renames_among_doubled_names_do_what_a_model_does() {
    const CASES: u64 = 1_000;
    let Some(tally) = run(&[], CASES, About::Names) else {
        return;
    };
    let all = [
        "made",
        "one renamed",
        "refused",
        "same",
        "reverted",
        "resting",
        "marked",
        "bulk",
        "on top of a bulk change",
        "reverted bulk",
    ];
    tally.has(&all, CASES as usize / 20);
}

/// An edit stays with its member while the members around it go, come and take over its name. A long
/// run by hand: `BIGJSON_TEST_CASES=20000`, with `--release`.
#[test]
fn random_reverts_of_old_steps_do_what_a_model_does() {
    const CASES: u64 = 150;
    let Some(tally) = run(&[], CASES, About::Reverts) else {
        return;
    };
    let all = [
        "made",
        "reverted",
        "resting",
        "marked",
        "bulk",
        "on top of a bulk change",
        "reverted bulk",
    ];
    tally.has(&all, CASES as usize / 20);
}
