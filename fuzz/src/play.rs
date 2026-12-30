//! Reads an input as a file and a list of steps, makes the steps in the program and in the
//! [`Model`], and compares the two.
//!
//! An input: two bytes for the sizes, the file up to byte 0, then four bytes for each step.
//! The names and values of the steps come from short lists, so that the steps meet.

use std::num::NonZeroUsize;
use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Record};
use bigjson_core::doc::Containers;
use bigjson_core::error::Error;
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::{ContainerKind, FileKind};
use bigjson_core::overlay::changes::{
    Action, Changes, NewChange, Overlay, Place, Refused, Step as Asked,
};
use bigjson_core::overlay::{Edits, Frozen, Look, Mark};
use bigjson_core::path::{ContainerPath, FieldPath, FieldStep, PathStep};
use bigjson_core::record::RecordId;
use bigjson_core::source::{ReadAt, first_record_offset};
use bigjson_core::span::Span;

use crate::model::{
    Act, Change, Differs, Does, Id, Model, Name, Not, Origin, Step, Value, last_named, read, record,
};
use crate::pieces::{Pieces, records};

/// What the model says is not what the program does.
pub(crate) type Checked = Result<(), String>;

macro_rules! ensure {
    ($holds:expr, $($message:tt)+) => {
        if !$holds {
            return Err(format!($($message)+));
        }
    };
}

pub(crate) use ensure;

/// An answer of the program that is changed, so that a test sees its sentence fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Changed {
    /// Every record looks as in the model.
    Record,
    /// Every byte that no change touches is the same.
    Byte,
    /// The same records are deleted.
    Mark,
    /// The new records are those of the model, in their order.
    New,
    /// A step is refused exactly when the spec refuses it.
    Refused,
    /// The list names the changes of the model.
    List,
    /// The changes that have lost their value are marked.
    Rests,
    /// The file as it would be written has the records of the model.
    File,
    /// Its line ends, and what stands between its records, stay.
    Between,
    /// After undo of everything the file is as it was.
    Undone,
}

/// Most steps are about the first two, so that renames, deletions, bulk changes and what is
/// taken back meet on one name.
const NAMES: [&str; 8] = ["n", "o", "a", "b", "n", "o", "n", "o"];

/// The last one is no JSON.
const TEXTS: [&str; 18] = [
    "null",
    "1",
    "2",
    "\"n\"",
    "{}",
    "[]",
    "{\"n\":1}",
    "{\"n\":1,\"o\":{}}",
    "[1,{\"n\":2},{\"o\":3}]",
    "{\"a\":[{\"n\":1},{\"o\":2}],\"n\":[]}",
    " {\n \"n\" : 1 ,\r\n\t\"o\": [ ] }",
    "{\"n\":1,\"n\":2,\"o\":{\"n\":{}}}",
    "1.0",
    "\"\\u006e\\\\\\\"\"",
    "-0e1",
    "[[],[{\"o\":1}]]",
    "{ \"b\" :1}",
    "{\"n\":",
];

const STEPS_MAX: usize = 40;

/// The containers that are opened.
const PLACES_MAX: usize = 8;

/// The ways into a record that a single change can take.
const WAYS_MAX: usize = 48;

const PIECES: [u64; 8] = [1, 3, 8, 20, 50, 200, 1_000, 4_000_000];

/// What an input holds.
pub(crate) struct Input {
    pub(crate) kind: FileKind,
    pub(crate) file: Vec<u8>,
    piece: u64,
    pub(crate) threads: usize,
    /// Whether the file is saved under another name.
    pub(crate) is_other_name: bool,
    steps: Vec<[u8; 4]>,
}

impl Input {
    pub(crate) fn read(data: &[u8]) -> Option<Self> {
        let (&[sizes, more], rest) = data.split_first_chunk()?;
        let end = rest.iter().position(|byte| *byte == 0);
        let (file, steps) = rest.split_at(end.unwrap_or(rest.len()));
        let steps = steps.get(1..).unwrap_or_default();
        let file = made_long(file, sizes & 0x10 != 0, more & 0x3f);
        // Not so many pieces that nothing but them is looked at.
        let piece = PIECES[usize::from(sizes >> 1 & 7)].max(file.len() as u64 / 200);
        Some(Self {
            kind: if sizes & 1 == 0 {
                FileKind::Jsonl
            } else {
                FileKind::Json
            },
            file,
            piece,
            threads: if more >> 6 == 3 { 2 } else { 1 },
            is_other_name: sizes & 0x20 != 0,
            steps: steps
                .chunks_exact(4)
                .map(|step| [step[0], step[1], step[2], step[3]])
                .take(STEPS_MAX)
                .collect(),
        })
    }
}

/// The first `~` stands for so many letters that what follows lies at the border of a read:
/// those have 16 KiB, or 64.
fn made_long(file: &[u8], is_longer: bool, less: u8) -> Vec<u8> {
    let Some(at) = file.iter().position(|byte| *byte == b'~') else {
        return file.to_vec();
    };
    let border = if is_longer { 64 * 1024 } else { 16 * 1024 };
    let mut long = file[..at].to_vec();
    long.resize(border - usize::from(less), b'x');
    long.extend(&file[at + 1..]);
    long
}

/// A container of the file that can be on the screen.
struct Open {
    place: Place,
    pieces: Arc<Pieces>,
    /// The value in the model.
    name: Name,
}

/// The list at one moment, and what it makes of the file.
#[derive(Clone)]
struct State {
    list: Vec<Change>,
    model: Model,
}

pub(crate) struct Play {
    input: Input,
    file: Arc<Pieces>,
    /// Where the first record starts: behind a byte-order mark.
    first: u64,
    /// The document is one value that is no list and no object.
    is_one_value: bool,
    has_syntax_error: bool,
    places: Vec<Open>,
    changes: Changes,
    base: Model,
    states: Vec<State>,
    now: usize,
    next: u64,
    /// The number of each change in the program, and the id of its new record.
    numbers: Vec<(u64, u64, Option<RecordId>)>,
    changed: Option<Changed>,
}

/// Opens a file, and gives the offset of its first record.
fn open(
    kind: FileKind,
    bytes: &Arc<Vec<u8>>,
    containers: &Containers,
) -> Option<(Arc<dyn Container>, u64)> {
    let first = first_record_offset(&**bytes).ok()?;
    let bytes = Arc::clone(bytes);
    let file: Arc<dyn Container> = match kind {
        FileKind::Jsonl => Arc::new(Lines::new(bytes, first, None)),
        FileKind::Json => containers.document(bytes, first).ok()?,
    };
    file.index(&Cancel::new()).expect("the index is made");
    Some((file, first))
}

impl Play {
    /// `None` when the program would not open the file.
    pub(crate) fn new(input: Input, changed: Option<Changed>) -> Option<Self> {
        let bytes = Arc::new(input.file.clone());
        let containers = Containers::new();
        let (inner, first) = open(input.kind, &bytes, &containers)?;
        let is_lines = input.kind == FileKind::Jsonl;
        let file = Arc::new(Pieces::new(Arc::clone(&inner), input.piece, is_lines));
        let slots = file.records().iter().map(|one| {
            let text = one.text().expect("the index is complete");
            let key = one.key.map(|key| &bytes[key.range()]);
            record(one.start, key, &bytes[text.range()], text.start)
        });
        let is_object = file.kind() == ContainerKind::Object;
        let base = Model::new(Value::of_records(is_object, slots.collect()));
        let first_byte = bytes[first as usize..]
            .iter()
            .find(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
        let mut places = vec![Open {
            place: Place {
                path: ContainerPath::File,
                container: Arc::clone(&file) as _,
            },
            pieces: Arc::clone(&file),
            name: Name::Root,
        }];
        for (path, name) in inner_places(&base.root) {
            let opened = containers.open(&*inner, &path, &Cancel::new());
            let opened = opened.expect("a list or an object of the file opens");
            let pieces = Arc::new(Pieces::new(opened, input.piece, false));
            let container = Arc::clone(&pieces) as _;
            places.push(Open {
                place: Place { path, container },
                pieces,
                name,
            });
        }
        let state = State {
            list: Vec::new(),
            model: base.clone(),
        };
        Some(Self {
            changes: Changes::new(Arc::clone(&file) as _, input.kind),
            is_one_value: !is_lines && !matches!(first_byte, Some(b'[' | b'{')),
            has_syntax_error: file.syntax_error().is_some(),
            input,
            file,
            first,
            places,
            base,
            states: vec![state],
            now: 0,
            next: 1,
            numbers: Vec::new(),
            changed,
        })
    }

    fn state(&self) -> &State {
        &self.states[self.now]
    }

    pub(crate) fn overlay(&self) -> Arc<Overlay> {
        self.changes.overlay()
    }

    /// Makes all steps. After each it looks at the file and at one of the lists in it, and
    /// after the last one at everything.
    pub(crate) fn go(&mut self) -> Checked {
        let last = self.input.steps.len();
        if last == 0 {
            return self.look();
        }
        for at in 0..last {
            let step = self.input.steps[at];
            self.step(step)
                .and_then(|()| {
                    if at + 1 == last {
                        self.look()
                    } else {
                        self.glance(at)
                    }
                })
                .map_err(|message| format!("{message}\nafter step {}, {step:?}", at + 1))?;
        }
        Ok(())
    }

    /// Makes all steps.
    pub(crate) fn make_all(&mut self) -> Checked {
        for at in 0..self.input.steps.len() {
            self.step(self.input.steps[at])?;
        }
        Ok(())
    }

    /// Takes back every step. Then the file is as it was.
    pub(crate) fn undo_all(&mut self) -> Checked {
        while self.now > 0 {
            self.undo()?;
        }
        let mut new = self.written(1);
        if self.changed == Some(Changed::Undone) {
            new.push(b' ');
        }
        ensure!(
            new == self.input.file,
            "after undo of everything the file is as it was: {}",
            String::from_utf8_lossy(&new)
        );
        self.look()
    }

    // ------------------------------------------------------------------------ steps

    fn step(&mut self, [kind, to, what, which]: [u8; 4]) -> Checked {
        // One half is in the file itself, and most of the others in its first list or object.
        let place = match to & 7 {
            0..=3 => 0,
            4 | 5 => 1 % self.places.len(),
            _ => usize::from(kind >> 4) % self.places.len(),
        };
        // And most are about one of the first records.
        let to = if to & 0x80 == 0 { to & 0x0f } else { to };
        let text = TEXTS[usize::from(which) % TEXTS.len()];
        let name = NAMES[usize::from(which) % NAMES.len()];
        match kind & 15 {
            0 | 1 => self.single(place, to >> 3, what, |_| Single::Set(text)),
            2 => self.single(place, to >> 3, what, |_| Single::Rename(name, which >> 3)),
            3 => self.single(place, to >> 3, 0, |_| Single::Set(text)),
            4 => self.single(place, to >> 3, 0, |_| Single::Rename(name, 0)),
            5 => self.insert(place, to >> 3, Some(text)),
            6 => self.insert(place, to >> 3, None),
            7 => self.delete(place, to >> 3),
            8 | 9 => self.bulk(place, to >> 3, Act::Set(path(what), text)),
            10 => {
                let act = match which & 7 {
                    7 => Act::Delete,
                    _ => Act::Remove(path(what)),
                };
                self.bulk(place, to >> 3, act)
            }
            11 => self.bulk(place, to >> 3, Act::Rename(path(what), name)),
            12 | 13 => self.revert(usize::from(what)),
            14 => {
                if which & 3 == 0 {
                    self.redo()
                } else {
                    self.undo()
                }
            }
            _ => match which & 15 {
                0 => self.discard(),
                1..=5 => self.redo(),
                _ => self.revert(usize::from(what & 3)),
            },
        }
    }

    /// The id of a record on the screen, from what the input says. Now and then none.
    fn record(&self, place: usize, which: u8) -> Option<Id> {
        let model = &self.state().model;
        let way = model.find_any(self.places[place].name)?;
        let shown = |slot: &&crate::model::Slot| match slot.id {
            Id::File(_) => true,
            Id::New(_) => slot.is_there(),
            Id::None => false,
        };
        let value = model.at(&way);
        if !value.is_of_file {
            // Its records are no more on the screen, but a request can still name them.
            let all = self.places[place].pieces.records();
            let at = usize::from(which) % all.len().max(1);
            return all.get(at).map(|one| Id::File(one.start));
        }
        let all: Vec<Id> = value.slots().iter().filter(shown).map(|s| s.id).collect();
        all.get(usize::from(which) % all.len().max(1)).copied()
    }

    fn id_of(&self, id: Id) -> RecordId {
        match id {
            Id::File(start) => RecordId::File(start),
            Id::New(seq) => {
                let found = self.numbers.iter().find(|(own, ..)| *own == seq);
                found.and_then(|(.., id)| *id).expect("it has an id")
            }
            Id::None => unreachable!("it is no record on the screen"),
        }
    }

    /// The way to a record, or why it cannot be changed.
    fn way_to(&self, place: usize, id: Id) -> Result<Vec<usize>, Not> {
        let model = &self.state().model;
        let mut way = model.find(&[self.places[place].name])?;
        let list = model.at(&way);
        if !list.is_of_file {
            return Err(Not::Gone);
        }
        let at = list.slots().iter().position(|slot| slot.id == id);
        way.push(at.ok_or(Not::Gone)?);
        if model.is_deleted(&way) {
            return Err(Not::Deleted);
        }
        Ok(way)
    }

    fn single(
        &mut self,
        place: usize,
        which: u8,
        what: u8,
        of: impl Fn(&Self) -> Single,
    ) -> Checked {
        let single = of(self);
        let Some(id) = self.record(place, which) else {
            return Ok(());
        };
        let model = &self.state().model;
        let way = self.way_to(place, id);
        let in_new = match id {
            Id::New(seq) => Some(seq),
            _ => None,
        };
        // Where to in the record, as it looks now.
        let (inner, steps) = match &way {
            Ok(way) => {
                let mut ways = ways_in(model.at(way));
                ways.swap_remove(usize::from(what) % ways.len())
            }
            Err(_) if what & 1 == 1 => (Vec::new(), vec![PathStep::Key("n".to_owned())]),
            Err(_) => (Vec::new(), Vec::new()),
        };
        let is_object = self.places[place].pieces.kind() == ContainerKind::Object;
        let (expected, change) = match single {
            Single::Set(text) => {
                let change = if steps.is_empty() {
                    NewChange::Replace { text: text.into() }
                } else {
                    let text = text.into();
                    NewChange::Set { path: steps, text }
                };
                let expected = way.and_then(|mut way| {
                    way.extend(inner);
                    let Some(new) = read(text.as_bytes(), 0, &[Origin::Text(0)]) else {
                        return Ok(None);
                    };
                    if new.text() == model.at(&way).text() && !model.at(&way).is_broken() {
                        return Err(Not::Same);
                    }
                    Ok(Some(Does::Set {
                        on: model.who(&way),
                        text: text.to_owned(),
                    }))
                });
                (expected, change)
            }
            Single::Rename(to, nth) => {
                let is_member = match steps.last() {
                    Some(last) => matches!(last, PathStep::Key(_)),
                    None => is_object,
                };
                let is_record = steps.is_empty();
                let mut is_all = !is_record;
                let mut number = None;
                let expected = way.map(|mut way| {
                    way.extend(inner);
                    if !is_member {
                        return None;
                    }
                    if !is_record && nth & 1 == 1 {
                        // One of the members with this name.
                        let (at, around) = way.split_last_mut().expect("a member");
                        let slots = model.at(around).slots();
                        let name = |at: usize| slots[at].key.as_ref().map(|key| &key.name);
                        let same: Vec<usize> = (0..slots.len())
                            .filter(|one| slots[*one].is_there() && name(*one) == name(*at))
                            .collect();
                        let one = usize::from(nth >> 1) % same.len();
                        *at = same[one];
                        number = Some(one as u64 + 1);
                        is_all = false;
                    }
                    Some(Does::Rename {
                        on: model.who(&way),
                        to,
                        is_all,
                    })
                });
                let change = NewChange::Rename {
                    path: steps,
                    to: to.to_owned(),
                    nth: number,
                };
                (expected, change)
            }
        };
        self.add(place, Some(id), in_new, expected, change)
    }

    fn delete(&mut self, place: usize, which: u8) -> Checked {
        let Some(id) = self.record(place, which) else {
            return Ok(());
        };
        let in_new = match id {
            Id::New(seq) => Some(seq),
            _ => None,
        };
        let expected = self.way_to(place, id).map(|way| {
            Some(Does::Delete {
                on: self.state().model.who(&way),
            })
        });
        self.add(place, Some(id), in_new, expected, NewChange::Delete)
    }

    /// A new record, or a copy when there is no text.
    fn insert(&mut self, place: usize, which: u8, text: Option<&str>) -> Checked {
        // One of eight at the start.
        let is_first = text.is_some() && which & 7 == 7;
        let after = if is_first {
            None
        } else {
            self.record(place, which)
        };
        if after.is_none() && text.is_none() {
            return Ok(());
        }
        let model = &self.state().model;
        let is_root = place == 0;
        let list = model.find(&[self.places[place].name]);
        let list = list.and_then(|way| {
            let is_there = model.at(&way).is_of_file;
            if is_there { Ok(way) } else { Err(Not::Gone) }
        });
        let expected = list.and_then(|way| {
            if model.at(&way).is_object() || is_root && self.is_one_value {
                return Ok(None);
            }
            let bytes = match text {
                Some(text) => text.as_bytes().to_vec(),
                None => {
                    let way = self.way_to(place, after.expect("a copy has a record"))?;
                    if model.at(&way).is_broken() {
                        return Ok(None);
                    }
                    model.at(&way).text()
                }
            };
            if read(&bytes, 0, &[Origin::Text(0)]).is_none() {
                return Ok(None);
            }
            Ok(Some(Does::Insert {
                list: model.names(&way),
                after,
                text: bytes,
                is_ghost: false,
            }))
        });
        let change = match text {
            Some(text) => NewChange::Insert { text: text.into() },
            None => NewChange::Duplicate,
        };
        self.add(place, after, None, expected, change)
    }

    /// Asks both for a change. `expected` is what the model makes, `Ok(None)` when the spec
    /// refuses it for another reason than its place.
    fn add(
        &mut self,
        place: usize,
        id: Option<Id>,
        in_new: Option<u64>,
        expected: Result<Option<Does>, Not>,
        change: NewChange,
    ) -> Checked {
        let said = format!("{:?} {}", id, told(&change));
        let own = id.and_then(|id| self.way_to(place, id).ok());
        let own = own.map(|way| self.state().model.at(&way).first_name());
        let asked = Asked::Add {
            at: self.places[place].place.clone(),
            record: id.map(|id| self.id_of(id)),
            change,
        };
        self.make(asked, in_new, own, expected, &said)
    }

    fn bulk(&mut self, place: usize, which: u8, act: Act) -> Checked {
        let is_json = match &act {
            Act::Set(_, text) => read(text.as_bytes(), 0, &[Origin::Text(0)]).is_some(),
            _ => true,
        };
        let model = &self.state().model;
        let open = &self.places[place];
        let list = model.find(&[open.name]);
        let list = list.and_then(|way| {
            let is_there = model.at(&way).is_of_file;
            if is_there { Ok(way) } else { Err(Not::Gone) }
        });
        // Every record, or those at some places.
        let is_in = |at: usize| which >> 2 == 0 || which >> (at % 5) & 1 == 1;
        let set: Vec<Id> = match &list {
            Ok(way) => {
                let slots = model.at(way).slots().iter();
                let there = slots.filter(|slot| slot.is_there() && slot.id != Id::None);
                let chosen = there.enumerate().filter(|(at, _)| is_in(*at));
                chosen.map(|(_, slot)| slot.id).collect()
            }
            Err(_) => open.pieces.records()[..open.pieces.records().len().min(1)]
                .iter()
                .map(|one| Id::File(one.start))
                .collect(),
        };
        if set.is_empty() {
            return Ok(());
        }
        let chunks = open.pieces.all_chunks().iter().map(|chunk| {
            let here = &open.pieces.records()[open.pieces.of_chunk(chunk)];
            let chosen = (0..).zip(here);
            let chosen = chosen.filter(|(_, one)| set.contains(&Id::File(one.start)));
            let chosen = chosen.map(|(at, _)| at).collect();
            (*chunk, here.len() as u32, chosen)
        });
        let new = set.iter().filter(|id| matches!(id, Id::New(_)));
        let new = new.map(|id| self.id_of(*id)).collect();
        let frozen = Frozen::from_positions(chunks.collect(), new);
        let action = match &act {
            Act::Set(path, text) => Action::Set {
                path: field(path),
                text: (*text).to_owned(),
            },
            Act::Remove(path) => Action::Remove { path: field(path) },
            Act::Rename(path, to) => Action::Rename {
                path: field(path),
                to: (*to).to_owned(),
            },
            Act::Delete => Action::Delete,
        };
        let said = format!("{act:?} in {set:?}");
        let expected = list.map(|way| {
            is_json.then(|| Does::Bulk {
                list: model.names(&way),
                set,
                act,
            })
        });
        let asked = Asked::Bulk {
            at: open.place.clone(),
            set: frozen,
            action,
            label: "a > 1".into(),
        };
        self.make(asked, None, None, expected, &said)
    }

    /// Makes a step in both.
    fn make(
        &mut self,
        asked: Asked,
        in_new: Option<u64>,
        record: Option<Name>,
        expected: Result<Option<Does>, Not>,
        said: &str,
    ) -> Checked {
        let seq = self.next;
        let mut model = self.state().model.clone();
        let expected = expected.and_then(|does| {
            let Some(does) = does else { return Ok(None) };
            let change = Change {
                seq,
                in_new,
                record,
                does,
            };
            match model.make(&change) {
                // It found its records, and that they have nothing to change is no fault.
                Ok(()) => Ok(Some(change)),
                Err(not) => Err(not),
            }
        });
        let made = match self.changes.prepare(asked, &Cancel::new()) {
            Ok(prepared) => Ok(self.changes.apply(prepared)),
            Err(refused) => Err(refused),
        };
        if self.changed == Some(Changed::Refused) && made.is_ok() {
            return Err(format!(
                "a step is refused when the spec refuses it: {said}"
            ));
        }
        let wrong = |what: &str| {
            let made = made.as_ref().map(|made| made.is_changed);
            Err(format!(
                "a step is refused when the spec refuses it: {what}: {said}: {made:?}"
            ))
        };
        if self.has_syntax_error && matches!(made, Err(Refused::NameTaken)) {
            // The name can stand behind the last good record: `{"a":1,"o"`.
            return Ok(());
        }
        match (&made, expected) {
            (Err(Refused::File(Error::Fault)), _) => return wrong("a fault of the program"),
            (Ok(made), Ok(Some(change))) if made.is_changed => {
                let number = made.seq.ok_or("a change has a number")?;
                self.numbers.push((seq, number, made.id));
                self.next += 1;
                let mut list = self.state().list.clone();
                list.push(change);
                self.push(State { list, model });
            }
            (Ok(made), Err(Not::Same)) if !made.is_changed => {}
            (Err(Refused::NameTaken), Err(Not::Taken))
            | (Err(Refused::IsDeleted), Err(Not::Deleted)) => {}
            (Err(_), Err(Not::Gone) | Ok(None)) => {}
            // Two things are wrong, and one of them is told.
            (Err(Refused::NotJson(_)), Err(Not::Deleted)) => {}
            (_, Err(not)) => return wrong(&format!("it is {not:?}")),
            (_, Ok(None)) => return wrong("it cannot be made"),
            (_, Ok(Some(_))) => return wrong("it can be made"),
        }
        Ok(())
    }

    fn push(&mut self, state: State) {
        self.states.truncate(self.now + 1);
        self.states.push(state);
        self.now += 1;
    }

    /// Asks the program for a step, and whether it has changed something.
    fn ask(&mut self, step: Asked) -> Result<bool, String> {
        let prepared = self.changes.prepare(step, &Cancel::new());
        let prepared = prepared.map_err(|refused| format!("a step back is refused: {refused}"))?;
        Ok(self.changes.apply(prepared).is_changed)
    }

    fn undo(&mut self) -> Checked {
        let is_changed = self.ask(Asked::Undo)?;
        ensure!(is_changed == (self.now > 0), "undo: {is_changed}");
        self.now = self.now.saturating_sub(1);
        Ok(())
    }

    fn redo(&mut self) -> Checked {
        let is_changed = self.ask(Asked::Redo)?;
        let has_next = self.now + 1 < self.states.len();
        ensure!(is_changed == has_next, "redo: {is_changed}");
        self.now += usize::from(has_next);
        Ok(())
    }

    fn discard(&mut self) -> Checked {
        let is_changed = self.ask(Asked::Discard)?;
        let is_some = self.pending().next().is_some();
        ensure!(is_changed == is_some, "discard: {is_changed}");
        if is_some {
            let model = self.base.clone();
            self.push(State {
                list: Vec::new(),
                model,
            });
        }
        Ok(())
    }

    /// The changes that are in the list, the oldest first.
    fn pending(&self) -> impl Iterator<Item = &Change> {
        let is_there =
            |change: &&Change| !matches!(change.does, Does::Insert { is_ghost: true, .. });
        self.state().list.iter().filter(is_there)
    }

    fn number(&self, seq: u64) -> u64 {
        let found = self.numbers.iter().find(|(own, ..)| *own == seq);
        found.expect("the change was made").1
    }

    /// Takes back the change at this place in the list, and plays the others anew.
    fn revert(&mut self, which: usize) -> Checked {
        let count = self.pending().count();
        if count == 0 {
            let refused = self.changes.prepare(Asked::Revert(1), &Cancel::new());
            ensure!(refused.is_err(), "nothing is there to revert");
            return Ok(());
        }
        let gone = self.pending().nth(which % count).expect("it is there").seq;
        let is_changed = self.ask(Asked::Revert(self.number(gone)))?;
        ensure!(is_changed, "revert does nothing");
        let mut list = Vec::new();
        for change in &self.state().list {
            // The later edits of a new record go with it.
            if change.in_new == Some(gone) {
                continue;
            }
            let mut change = change.clone();
            if change.seq == gone {
                let Does::Insert { is_ghost, .. } = &mut change.does else {
                    continue;
                };
                *is_ghost = true;
            }
            list.push(change);
        }
        let mut model = self.base.clone();
        for change in &list {
            // One that has lost its value rests.
            let _ = model.make(change);
        }
        self.push(State { list, model });
        Ok(())
    }

    // -------------------------------------------------------------------- comparing

    /// The records of the file, those of one of the lists in it, and what is pending.
    fn glance(&self, which: usize) -> Checked {
        let overlay = self.changes.overlay();
        self.look_at(&overlay, &self.places[0])?;
        if let Some(open) = self.places.get(1 + which % self.places.len()) {
            self.look_at(&overlay, open)?;
        }
        self.look_at_list()
    }

    fn look(&self) -> Checked {
        let overlay = self.changes.overlay();
        for open in &self.places {
            self.look_at(&overlay, open)?;
        }
        self.look_at_list()?;
        self.compare_file(&self.written(self.input.threads))
    }

    fn look_at_list(&self) -> Checked {
        let mut listed: Vec<u64> = self.changes.list().map(|entry| entry.seq).collect();
        if self.changed == Some(Changed::List) {
            listed.push(0);
        }
        let own: Vec<u64> = self.pending().map(|one| self.number(one.seq)).collect();
        ensure!(
            listed == own,
            "the list has the changes of the model: {listed:?} and {own:?}"
        );
        ensure!(
            self.changes.can_undo() == (self.now > 0)
                && self.changes.can_redo() == (self.now + 1 < self.states.len()),
            "there is a step to undo or to redo"
        );
        let rests = self.changes.resting(&listed, &Cancel::new());
        let mut rests: Vec<u64> = rests.expect("the file is read").into_iter().collect();
        rests.sort_unstable();
        if self.changed == Some(Changed::Rests) {
            rests.push(0);
        }
        let model = &self.state().model;
        let own = self.pending().filter(|change| model.rests(change));
        let own: Vec<u64> = own.map(|change| self.number(change.seq)).collect();
        ensure!(
            rests == own,
            "the changes that have lost their value rest: {rests:?} and {own:?}"
        );
        Ok(())
    }

    /// Every record of a container.
    fn look_at(&self, overlay: &Arc<Overlay>, open: &Open) -> Checked {
        let model = &self.state().model;
        let never = Cancel::new();
        let laid = overlay.over(&open.place);
        let list = model.find(&[open.name]).map(|way| model.at(&way));
        let list = list.ok().filter(|list| list.is_of_file);
        let is_gone = laid.is_gone(&never).expect("the file is read");
        ensure!(
            is_gone == list.is_none(),
            "a list is gone with what it lies in: {:?}: {is_gone}",
            open.place.path
        );
        let bytes = open.place.container.bytes();
        let mut deleted = Vec::new();
        for one in open.pieces.records() {
            let now = laid.now(one, Look::Whole, &never);
            let now = now.map_err(|error| format!("a record is read: {error}"))?;
            let slot = list.and_then(|list| {
                let mut slots = list.slots().iter();
                slots.find(|slot| slot.id == Id::File(one.start))
            });
            let mut mark = now.as_ref().map(|now| now.mark);
            if self.changed == Some(Changed::Mark) {
                mark = Some(Mark::Deleted);
            }
            let is_deleted = slot.is_none_or(|slot| slot.is_deleted);
            ensure!(
                (mark == Some(Mark::Deleted)) == is_deleted,
                "the same records are deleted: {:?} {}: {mark:?}",
                open.place.path,
                one.start
            );
            deleted.push((is_deleted, mark.is_some()));
            let Some(slot) = slot.filter(|slot| !slot.is_deleted) else {
                continue;
            };
            let mut text = match &now {
                Some(now) => whole(&now.text),
                None => read_in(&*bytes, one.text().expect("the index is complete")),
            };
            match self.changed {
                Some(Changed::Record) => text.extend(b"1"),
                Some(Changed::Byte) if slot.value.is_holder() => text.insert(1, b' '),
                _ => {}
            }
            same_text(&slot.value, &text, || {
                format!("{:?} {}", open.place.path, one.start)
            })?;
            if let Some(key) = &slot.key {
                let shown = now.and_then(|now| now.key).unwrap_or_else(|| {
                    let own = read_in(&*bytes, one.key.expect("a member has a name"));
                    bigjson_core::scan::decode_string(&own).into_owned()
                });
                ensure!(
                    shown == key.name,
                    "every record is that of the model: its name {shown:?}, not {:?}",
                    key.name
                );
            }
        }
        self.look_at_marks(&*laid, open, &deleted)?;

        let inserted = laid.inserted(&never).expect("the file is read");
        let mut shown: Vec<RecordId> = inserted.iter().map(|new| new.id).collect();
        if self.changed == Some(Changed::New) {
            shown.push(RecordId::File(0));
        }
        let slots = list.map(Value::slots).unwrap_or_default();
        let new = slots
            .iter()
            .filter(|slot| slot.is_there() && matches!(slot.id, Id::New(_)));
        let new: Vec<_> = new.collect();
        let own: Vec<RecordId> = new.iter().map(|slot| self.id_of(slot.id)).collect();
        ensure!(
            shown == own,
            "the new records are those of the model: {shown:?}, not {own:?}"
        );
        for (slot, one) in new.iter().zip(inserted) {
            same_text(&slot.value, &one.text, || format!("the new {}", one.id))?;
        }
        Ok(())
    }

    /// The marks of the pieces say the same as the records one by one.
    fn look_at_marks(
        &self,
        laid: &dyn bigjson_core::overlay::Laid,
        open: &Open,
        records: &[(bool, bool)],
    ) -> Checked {
        for chunk in open.pieces.all_chunks() {
            let marks = laid.marks(chunk, &Cancel::new());
            let marks = marks.expect("the file is read").unwrap_or_default();
            let has = |words: &[u64], at: usize| {
                let word = words.get(at / 64).copied().unwrap_or(0);
                word >> (at % 64) & 1 == 1
            };
            for (at, place) in open.pieces.of_chunk(chunk).enumerate() {
                let marked = (has(&marks.deleted, at), has(&marks.touched, at));
                ensure!(
                    marked == records[place],
                    "the same records are deleted: the marks of a piece: {:?} {place}: {marked:?}",
                    open.place.path
                );
            }
        }
        let count = records.iter().filter(|(is_deleted, _)| *is_deleted).count();
        ensure!(
            laid.deleted() == count as u64,
            "the same records are deleted: {} and {count}",
            laid.deleted()
        );
        Ok(())
    }

    /// The file with its changes, put together from what the writer gets.
    pub(crate) fn written(&self, threads: usize) -> Vec<u8> {
        let threads = NonZeroUsize::new(threads).expect("a thread");
        let mut edits: Box<dyn Edits> = self.changes.overlay().edits(threads);
        let old = &self.input.file;
        let (mut new, mut at) = (Vec::with_capacity(old.len()), 0);
        while let Some(edit) = edits.next(&Cancel::new()).expect("the file is read") {
            let span = edit.splice.span.range();
            new.extend(&old[at..span.start]);
            new.extend(&*edit.splice.text);
            at = span.end;
        }
        new.extend(&old[at..]);
        new
    }

    /// Opens a new file, and compares it with the model.
    pub(crate) fn compare_file(&self, new: &[u8]) -> Checked {
        let old = &self.input.file;
        let root = &self.state().model.root;
        let is_lines = self.input.kind == FileKind::Jsonl;
        let slots = root.slots();
        let there: Vec<_> = slots.iter().filter(|slot| slot.is_there()).collect();
        let line_end = |text: &[u8]| text.ends_with(b"\n");
        if is_lines
            && !line_end(old)
            && there
                .last()
                .is_some_and(|slot| slot.value.text().is_empty())
        {
            // Without a line end behind it an empty line is no line.
            return Ok(());
        }
        if is_lines && old.ends_with(b"\r") {
            // The last byte of the last line, and with a line end behind it a part of that.
            return Ok(());
        }
        let is_first = |id: Id| slots.first().is_some_and(|slot| slot.id == id);
        if is_lines
            && there.first().is_some_and(|slot| !is_first(slot.id))
            && !matches!(first_record_offset(&new.to_vec()), Ok(first) if first == self.first)
        {
            // A broken line that begins like a byte-order mark, or like UTF-16, is now the first
            // one, and whoever opens the file takes its bytes for that.
            return Ok(());
        }
        if !self.can_be_read_again() {
            return self.compare_rest(new);
        }
        if let (true, Some(slot)) = (self.is_one_value, there.first()) {
            // A new value can be a list, whose items would be the records.
            let one = self.file.records()[0];
            let end = one.text_end.expect("the index is complete");
            let text = new.strip_prefix(&old[..one.start as usize]);
            let text = text.and_then(|text| text.strip_suffix(&old[end as usize..]));
            let text = text.ok_or("what stands between the records stays: around the value")?;
            return same_text(&slot.value, text, || {
                "the new file has the records of the model".to_owned()
            });
        }
        let bytes = Arc::new(new.to_vec());
        let opened = open(self.input.kind, &bytes, &Containers::new());
        let (file, first) = opened.ok_or("the new file has the records of the model: it opens")?;
        ensure!(
            first == self.first,
            "what stands between the records stays: the byte-order mark"
        );
        let mut found: Vec<Record> = records(&*file);
        if self.changed == Some(Changed::File) {
            found.pop();
        }
        let shown = || String::from_utf8_lossy(new).into_owned();
        ensure!(
            found.len() == there.len(),
            "the new file has the records of the model: {} and {}: {}",
            found.len(),
            there.len(),
            shown()
        );
        if !there.is_empty() {
            ensure!(
                file.syntax_error().is_some() == self.has_syntax_error,
                "the new file has the records of the model: a syntax error: {}",
                shown()
            );
        }
        for (slot, one) in there.iter().zip(&found) {
            let text = &new[one.text().expect("the index is complete").range()];
            same_text(&slot.value, text, || {
                format!("the new file has the records of the model: {}", shown())
            })?;
            if let (Some(key), Some(span)) = (&slot.key, one.key) {
                let name = bigjson_core::scan::decode_string(&new[span.range()]);
                ensure!(
                    name == key.name,
                    "the new file has the records of the model: the name {name:?}: {}",
                    shown()
                );
            }
        }
        self.compare_between(new, &there, &found, is_lines)
    }

    /// Whether the records of the new file are those of the model. What stands behind a syntax
    /// error is copied, and with another record before it, or none, it can mean something else:
    /// `1` in the place of `{}` in `[{}2` is the number 12.
    fn can_be_read_again(&self) -> bool {
        let root = &self.state().model.root;
        let old = self.base.root.slots().last();
        let last = root.slots().iter().rfind(|slot| !slot.is_ghost);
        let is_same = old.map(|slot| slot.value.text()) == last.map(|slot| slot.value.text());
        !self.has_syntax_error || !root.is_loose() && is_same
    }

    /// Everything behind the last good record is copied unchanged.
    fn compare_rest(&self, new: &[u8]) -> Checked {
        let old = &self.input.file;
        let last = self.file.records().last();
        let mut slots = self.state().model.root.slots().iter();
        let is_there = slots.rfind(|slot| !slot.is_ghost).is_some_and(|slot| {
            // A new or a deleted one takes a comma with it.
            slot.is_there() && matches!(slot.id, Id::File(_))
        });
        let end = last.and_then(|last| last.text_end).filter(|_| is_there);
        let rest = end.map_or(&[][..], |end| &old[end as usize..]);
        ensure!(
            new.ends_with(rest),
            "what stands between the records stays: behind the syntax error: {}",
            String::from_utf8_lossy(new)
        );
        Ok(())
    }

    /// What stands between the records of the new file.
    fn compare_between(
        &self,
        new: &[u8],
        there: &[&crate::model::Slot],
        found: &[Record],
        is_lines: bool,
    ) -> Checked {
        let old = &self.input.file;
        let olds = self.file.records();
        let place = |id: Id| match id {
            Id::File(start) => olds.iter().position(|one| one.start == start),
            _ => None,
        };
        let end = |one: &Record| one.text_end.expect("the index is complete") as usize;
        let differs = |what: &str| {
            let new = String::from_utf8_lossy(new);
            Err(format!(
                "what stands between the records stays: {what}: {new}"
            ))
        };
        if self.changed == Some(Changed::Between) {
            return differs("a test");
        }
        let (Some(first), Some(last)) = (there.first(), there.last()) else {
            return Ok(());
        };
        if place(first.id) == Some(0) {
            let before = |text: &[u8], one: &Record| text[..one.start as usize].to_vec();
            if before(old, &olds[0]) != before(new, &found[0]) {
                return differs("before the first one");
            }
        }
        if place(last.id).is_some_and(|at| at + 1 == olds.len()) {
            let last = (olds.last(), found.last());
            let (Some(own), Some(other)) = last else {
                unreachable!("there is a last one")
            };
            if old[end(own)..] != new[end(other)..] {
                return differs("behind the last one");
            }
        }
        for (pair, two) in there.windows(2).zip(found.windows(2)) {
            let between = &new[end(&two[0])..two[1].start as usize];
            if let (Some(one), Some(next)) = (place(pair[0].id), place(pair[1].id))
                && one + 1 == next
                && old[end(&olds[one])..olds[next].start as usize] != *between
            {
                return differs("two neighbours");
            }
            if !is_lines {
                continue;
            }
            // A line has the line end that it had.
            if let Some(one) = place(pair[0].id) {
                let own = &old[end(&olds[one])..];
                let own = &own[..own
                    .iter()
                    .position(|byte| *byte == b'\n')
                    .map_or(0, |at| at + 1)];
                if !own.is_empty() && own != between {
                    return differs("the line end of a line");
                }
            }
        }
        if let Some(what) = self.compare_around_new(new, there, found, is_lines) {
            return differs(what);
        }
        if is_lines && !olds.is_empty() && old.ends_with(b"\n") != new.ends_with(b"\n") {
            return differs("the last line end");
        }
        Ok(())
    }

    /// "A new record takes the line end of the record before it", and "an inserted item takes the
    /// separator used between its neighbors" (section 11). `None`: it is so.
    fn compare_around_new(
        &self,
        new: &[u8],
        there: &[&crate::model::Slot],
        found: &[Record],
        is_lines: bool,
    ) -> Option<&'static str> {
        let old = &self.input.file;
        let olds = self.file.records();
        let slots = self.state().model.root.slots();
        let end = |one: &Record| one.text_end.expect("the index is complete") as usize;
        // The record of the file at which a record stands: itself, or the one before it.
        let at = |id: Id| {
            let place = slots.iter().position(|slot| slot.id == id);
            let before = slots[..=place.expect("it is there")].iter().rev();
            let start = before.map(|slot| slot.id).find_map(|id| match id {
                Id::File(start) => Some(start),
                _ => None,
            })?;
            olds.iter().position(|one| one.start == start)
        };
        let behind = |at: usize| {
            let next = olds.get(at + 1)?;
            Some(&old[end(&olds[at])..next.start as usize])
        };
        let is_new = |id: Id| matches!(id, Id::New(_));
        for (pair, two) in there.windows(2).zip(found.windows(2)) {
            let between = &new[end(&two[0])..two[1].start as usize];
            let (one, next) = (pair[0].id, pair[1].id);
            if is_lines {
                // At the start it is that of the line behind it.
                let own = olds.get(at(one).unwrap_or(0));
                let own = own.map(|own| &old[end(own)..]).unwrap_or_default();
                let size = own.iter().position(|byte| *byte == b'\n');
                let size = size.map_or(0, |at| at + 1);
                if is_new(one) && size > 0 && own[..size] != *between {
                    return Some("the line end of a new line");
                }
                continue;
            }
            // A deleted one takes a separator with it, and it is not said which one.
            let is_beside = match (at(one), at(next)) {
                (None, None) => true,
                (None, Some(other)) => other == 0 && !is_new(next),
                (Some(own), Some(other)) => own == other || own + 1 == other && !is_new(next),
                _ => false,
            };
            let own = at(one).unwrap_or(0);
            let own = behind(own).or_else(|| behind(own.checked_sub(1)?));
            if (is_new(one) || is_new(next)) && is_beside && own.is_some_and(|own| own != between) {
                return Some("the separator of a new item");
            }
        }
        None
    }

    /// Where the records of the file start.
    pub(crate) fn starts(&self) -> Vec<u64> {
        self.file.records().iter().map(|one| one.start).collect()
    }

    /// Where each record is in the new file. One whose first byte was replaced is left out:
    /// that byte is in no new file. `None` when the records of the new file are not those of
    /// the model.
    pub(crate) fn places_after(&self, new: &[u8]) -> Option<Vec<(Id, Option<u64>)>> {
        let root = &self.state().model.root;
        if self.is_one_value || !self.can_be_read_again() {
            return None;
        }
        let bytes = Arc::new(new.to_vec());
        let (file, first) = open(self.input.kind, &bytes, &Containers::new())?;
        if first != self.first {
            return None;
        }
        let found = records(&*file);
        let slots = root.slots().iter();
        let there = slots.clone().filter(|slot| slot.is_there());
        if there.count() != found.len() {
            // An empty line at the end: see `compare_file`.
            return None;
        }
        let mut found = found.iter();
        let mut all = Vec::new();
        for slot in slots {
            // One that is deleted and new was never there.
            if slot.is_ghost || slot.is_deleted && matches!(slot.id, Id::New(_)) {
                continue;
            }
            let at = slot.is_there().then(|| found.next()).flatten();
            let has_first_byte = match &slot.key {
                Some(key) => !key.is_new,
                None => slot.value.is_of_file || matches!(slot.id, Id::New(_)),
            };
            // The first byte of an empty line is its line end, and a new record behind it is put
            // in before that. The place that is told is then behind the new one. The server does
            // not ask for these places: it has its own, which know such lines.
            let is_empty = slot.is_there() && slot.value.text().is_empty();
            if (has_first_byte && !is_empty) || slot.is_deleted {
                all.push((slot.id, at.map(|one| one.start)));
            }
        }
        Some(all)
    }

    pub(crate) fn record_id(&self, id: Id) -> RecordId {
        self.id_of(id)
    }

    pub(crate) fn input(&self) -> &Input {
        &self.input
    }
}

/// What one change does to one record.
enum Single {
    Set(&'static str),
    /// To this name. The number chooses one of several members.
    Rename(&'static str, u8),
}

fn told(change: &NewChange) -> String {
    match change {
        NewChange::Set { path, text } => format!("set {path:?} to {text}"),
        NewChange::Rename { path, to, nth } => format!("rename {path:?} {nth:?} to {to}"),
        NewChange::Replace { text } => format!("replace by {text}"),
        NewChange::Insert { text } => format!("insert {text}"),
        NewChange::Duplicate => "duplicate".to_owned(),
        NewChange::Delete => "delete".to_owned(),
    }
}

/// A path of a bulk change.
fn path(what: u8) -> Vec<Step> {
    use Step::{At, Each, Key};
    let name = |bits: u8| Key(NAMES[usize::from(bits & 7)]);
    let last = name(what);
    match what >> 4 {
        0..=7 => vec![last],
        8 => vec![name(what >> 2), last],
        9 => vec![Each, last],
        10 | 11 => vec![name(what >> 2), Each, last],
        12 => vec![name(what >> 2), At(i64::from(what & 3) - 2)],
        13 => vec![At(i64::from(what & 3) - 2)],
        14 => vec![name(what >> 2), Each],
        _ => vec![name(what >> 2), Key("n"), last],
    }
}

fn field(path: &[Step]) -> FieldPath {
    let step = |step: &Step| match step {
        Step::Key(name) => FieldStep::Key((*name).to_owned()),
        Step::At(at) => FieldStep::Position(*at),
        Step::Each => FieldStep::Each,
    };
    FieldPath(path.iter().map(step).collect())
}

/// The lists and objects of the file that a path leads to.
fn inner_places(root: &Value) -> Vec<(ContainerPath, Name)> {
    let mut found = Vec::new();
    for slot in root.slots() {
        let Id::File(record) = slot.id else { continue };
        for (way, steps) in ways_in(&slot.value) {
            let value = way
                .iter()
                .fold(&slot.value, |value, at| &value.slots()[*at].value);
            if value.is_holder() && found.len() < PLACES_MAX {
                found.push((ContainerPath::Inside { record, steps }, value.first_name()));
            }
        }
    }
    found
}

/// The ways to the values in a record as it looks now, its own first. Of members with one
/// name a path means the last one.
fn ways_in(record: &Value) -> Vec<(Vec<usize>, Vec<PathStep>)> {
    let mut found = vec![(Vec::new(), Vec::new())];
    let mut next = 0;
    while next < found.len() {
        let (way, steps) = found[next].clone();
        next += 1;
        let value: &Value = way.iter().fold(record, |value: &Value, at: &usize| {
            &value.slots()[*at].value
        });
        let slots = value.slots();
        let there = (0..slots.len()).filter(|at| slots[*at].is_there());
        for (position, at) in there.enumerate() {
            if found.len() >= WAYS_MAX {
                break;
            }
            let step = match &slots[at].key {
                Some(key) if last_named(slots, &key.name) != Some(at) => continue,
                Some(key) => PathStep::Key(key.name.clone()),
                None => PathStep::Position(position as u64),
            };
            let (mut way, mut steps) = (way.clone(), steps.clone());
            way.push(at);
            steps.push(step);
            found.push((way, steps));
        }
    }
    found
}

fn same_text(value: &Value, text: &[u8], place: impl Fn() -> String) -> Checked {
    let sentence = match value.differs(text) {
        None => return Ok(()),
        Some(Differs::Value) => "every record is that of the model",
        Some(Differs::Bytes) => "every byte that no change touches is the same",
    };
    let own = value.text();
    Err(format!(
        "{sentence}: {}\nprogram: {}\n  model: {}",
        place(),
        String::from_utf8_lossy(text),
        String::from_utf8_lossy(&own)
    ))
}

fn whole(text: &dyn ReadAt) -> Vec<u8> {
    read_in(text, Span::new(0, text.size()))
}

fn read_in(text: &dyn ReadAt, span: Span) -> Vec<u8> {
    text.read_span(span).expect("the text is read")
}
