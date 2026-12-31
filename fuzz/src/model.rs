//! A file in memory on which the changes of section 10 of the design spec are made, one
//! after the other. It is written from the spec and shares nothing with the program but the
//! question whether a text is valid.
//!
//! A value keeps its text and the white space around it, so that every byte can be compared
//! that no change has moved. Where the spec does not fix a space, the object or list around
//! it is `loose`.
//!
//! A change belongs to a value and not to the way to it. So each value has [`Name`]s, and a
//! change that is made again on another state looks for them.

use std::rc::Rc;

use bigjson_core::scan::{decode_string, validate};

/// Where a value was born, and in whose place it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Name {
    /// It began at this offset of the file.
    File(u64),
    /// The file itself.
    Root,
    /// It was at this offset in the text that the change with this number has brought.
    Text { seq: u64, at: u64 },
    /// The same for a bulk change, which brings its text to many places. This one stands in
    /// the place of the value with this mark.
    Instead { seq: u64, at: u64, of: u64 },
    /// The object with this mark has got it from the bulk change.
    Member { seq: u64, at: u64, of: u64 },
}

/// A short form of a name.
fn mark(name: Name) -> u64 {
    let (kind, seq, at, of) = match name {
        Name::File(at) => (1, 0, at, 0),
        Name::Root => (2, 0, 0, 0),
        Name::Text { seq, at } => (3, seq, at, 0),
        Name::Instead { seq, at, of } => (4, seq, at, of),
        Name::Member { seq, at, of } => (5, seq, at, of),
    };
    [kind, seq, at, of]
        .into_iter()
        .fold(0xcbf2_9ce4_8422_2325, |hash: u64, part| {
            (hash ^ part)
                .wrapping_mul(0x9e37_79b9_7f4a_7c15)
                .rotate_left(29)
        })
}

/// The value with which a value began. Two values with one name are the same one only when
/// they can have begun as one.
#[derive(Debug)]
pub(crate) enum Start {
    /// In the file, or in the text of a change of one value.
    Own(Name),
    /// In the text of a bulk change, which took the place of the first value, or was put into
    /// the object as a new member.
    Brought {
        instead: Option<Rc<Who>>,
        owner: Rc<Who>,
    },
}

/// The value that a change belongs to: its names, the newest one last.
#[derive(Clone, Debug)]
pub(crate) struct Who {
    names: Vec<Name>,
    start: Rc<Start>,
}

/// The texts of bulk changes that a value has got, by their numbers, and what each was put to.
type Texts = Vec<(u64, Rc<Start>)>;

impl Who {
    /// Whether the value that has this name now, too, can be this one. "An edit never goes to
    /// another value", but the text of a bulk change can come back as a new member, and is the
    /// same value there.
    fn is(&self, now: &Value, name: Name) -> bool {
        let (Name::Instead { seq, .. } | Name::Member { seq, .. }) = name else {
            return true;
        };
        // What they were before that text came.
        let before = |names: &[Name]| {
            let is_of_it = |name: &Name| {
                matches!(name, Name::Instead { seq: own, .. } | Name::Member { seq: own, .. }
                    if *own == seq)
            };
            names.iter().position(is_of_it).unwrap_or(names.len())
        };
        let (own, other) = (before(&self.names), before(&now.names));
        if own > 0 && other == 0 {
            return true;
        }
        // This one began in that text, and there the text has taken the place of a value. What
        // that value was before says nothing: the two are one when the text was put to one place.
        if own == 0
            && other > 0
            && let Some((_, text)) = now.texts.iter().find(|(own, _)| *own == seq)
        {
            return can_be((&[], &self.start), (&[], text));
        }
        can_be(
            (&self.names[..own], &self.start),
            (&now.names[..other], &now.start),
        )
    }
}

/// Whether one value can have had the names of `was`, and those of `now` without some change.
fn can_be(was: (&[Name], &Start), now: (&[Name], &Start)) -> bool {
    let whole = |was: &Who, now: &Who| can_be((&was.names, &was.start), (&now.names, &now.start));
    match (was.1, now.1) {
        (Start::Own(was), Start::Own(now)) => was == now,
        // That one is a member that a bulk change has added. The value can only be it when it had
        // got the text of that change, too.
        (Start::Own(_), Start::Brought { .. }) => now.0.iter().any(|name| was.0.contains(name)),
        (Start::Brought { .. }, Start::Own(_)) => true,
        (
            Start::Brought { instead, owner },
            Start::Brought {
                instead: instead_now,
                owner: owner_now,
            },
        ) => match (instead, instead_now) {
            (Some(was), Some(now)) => whole(was, now),
            // It was added as a new member. Its text can take the place of a value then, wherever
            // that has come from: also of one in the file, as above.
            (None, Some(_)) => true,
            _ => whole(owner, owner_now),
        },
    }
}

/// The id of a record on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Id {
    /// A record of the file.
    File(u64),
    /// A new one, by the number of its change.
    New(u64),
    /// It is seen only in the record around it.
    None,
}

#[derive(Clone, Debug)]
pub(crate) struct Key {
    pub(crate) raw: Vec<u8>,
    pub(crate) name: String,
    /// A rename has written it.
    pub(crate) is_new: bool,
}

/// A member or an item.
#[derive(Clone, Debug)]
pub(crate) struct Slot {
    pub(crate) id: Id,
    pub(crate) key: Option<Key>,
    /// White space before it, behind the name, behind the `:`, and behind the value.
    gaps: [Vec<u8>; 4],
    /// Of a member that a bulk change has added.
    added: Option<Added>,
    pub(crate) value: Value,
    pub(crate) is_deleted: bool,
    /// Its insert was taken back. It only holds the place for those that followed it.
    pub(crate) is_ghost: bool,
}

/// "An added member takes the spacing of the member before it."
#[derive(Clone, Debug)]
struct Added {
    /// Around the `:`.
    colon: [Vec<u8>; 2],
    /// Before the name. `None` behind the first member, which has no comma before it: the spec
    /// does not say what becomes of its space.
    before: Option<Vec<u8>>,
}

impl Slot {
    /// Whether it is a part of the text now.
    pub(crate) fn is_there(&self) -> bool {
        !self.is_deleted && !self.is_ghost
    }

    fn is_named(&self, name: &str) -> bool {
        self.is_there() && self.key.as_ref().is_some_and(|key| key.name == name)
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Body {
    /// Not one valid value: only as a record.
    Broken(Vec<u8>),
    /// A text, a number, `true`, `false` or `null`.
    Plain(Vec<u8>),
    /// A list or an object.
    Holder {
        is_object: bool,
        slots: Vec<Slot>,
        /// The white space in it when it was empty.
        inside: Vec<u8>,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct Value {
    /// The first one is where it was born.
    names: Vec<Name>,
    start: Rc<Start>,
    texts: Texts,
    pub(crate) body: Body,
    /// White space between its parts is not known.
    is_loose: bool,
    /// Its text is that of the file, but for changes in it.
    pub(crate) is_of_file: bool,
}

/// Where the names of the values in a text come from.
#[derive(Clone, Copy)]
pub(crate) enum Origin {
    File,
    Text(u64),
    Instead { seq: u64, of: u64 },
    Member { seq: u64, of: u64 },
}

impl Origin {
    fn name(self, at: u64) -> Name {
        match self {
            Self::File => Name::File(at),
            Self::Text(seq) => Name::Text { seq, at },
            Self::Instead { seq, of } => Name::Instead { seq, at, of },
            Self::Member { seq, of } => Name::Member { seq, at, of },
        }
    }
}

/// Reads one valid JSON text.
struct Reader<'a> {
    text: &'a [u8],
    at: usize,
    base: u64,
    origins: &'a [Origin],
    /// That of all values in the text of a bulk change.
    start: Option<Rc<Start>>,
}

impl Reader<'_> {
    fn space(&mut self) -> Vec<u8> {
        let from = self.at;
        while matches!(self.text.get(self.at), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
        self.text[from..self.at].to_vec()
    }

    fn string(&mut self) -> Vec<u8> {
        let from = self.at;
        self.at += 1;
        while self.text[self.at] != b'"' {
            self.at += if self.text[self.at] == b'\\' { 2 } else { 1 };
        }
        self.at += 1;
        self.text[from..self.at].to_vec()
    }

    fn value(&mut self) -> Value {
        let at = self.base + self.at as u64;
        let names: Vec<Name> = self.origins.iter().map(|origin| origin.name(at)).collect();
        let own = || Rc::new(Start::Own(names[0]));
        let start = self.start.clone().unwrap_or_else(own);
        let is_of_file = matches!(self.origins, [Origin::File]);
        let body = match self.text[self.at] {
            b'"' => Body::Plain(self.string()),
            open @ (b'{' | b'[') => self.holder(open == b'{'),
            _ => {
                let from = self.at;
                let is_in = |byte: &u8| !matches!(byte, b',' | b']' | b'}' | b' ' | b'\t'..=b'\r');
                while self.text.get(self.at).is_some_and(is_in) {
                    self.at += 1;
                }
                Body::Plain(self.text[from..self.at].to_vec())
            }
        };
        let texts = self.origins.iter().find_map(|origin| match origin {
            Origin::Instead { seq, .. } | Origin::Member { seq, .. } => Some(*seq),
            Origin::File | Origin::Text(_) => None,
        });
        let texts = texts.map(|seq| (seq, Rc::clone(&start)));
        Value {
            names,
            start,
            texts: texts.into_iter().collect(),
            body,
            is_loose: !is_of_file,
            is_of_file,
        }
    }

    fn holder(&mut self, is_object: bool) -> Body {
        self.at += 1;
        let mut slots = Vec::new();
        let mut before = self.space();
        let mut inside = Vec::new();
        if matches!(self.text[self.at], b'}' | b']') {
            inside = std::mem::take(&mut before);
        } else {
            loop {
                let id = Id::File(self.base + self.at as u64);
                let (mut key, mut behind_key, mut behind_colon) = (None, Vec::new(), Vec::new());
                if is_object {
                    let raw = self.string();
                    let name = decode_string(&raw).into_owned();
                    key = Some(Key {
                        raw,
                        name,
                        is_new: false,
                    });
                    behind_key = self.space();
                    self.at += 1;
                    behind_colon = self.space();
                }
                let value = self.value();
                let behind = self.space();
                slots.push(Slot {
                    id: if value.is_of_file { id } else { Id::None },
                    key,
                    gaps: [before, behind_key, behind_colon, behind],
                    added: None,
                    value,
                    is_deleted: false,
                    is_ghost: false,
                });
                if self.text[self.at] != b',' {
                    break;
                }
                self.at += 1;
                before = self.space();
            }
        }
        self.at += 1;
        Body::Holder {
            is_object,
            slots,
            inside,
        }
    }
}

/// The value of a text, `None` when it is not one valid JSON value.
pub(crate) fn read(text: &[u8], base: u64, origins: &[Origin]) -> Option<Value> {
    read_from(text, base, origins, None)
}

fn read_from(
    text: &[u8],
    base: u64,
    origins: &[Origin],
    start: Option<Rc<Start>>,
) -> Option<Value> {
    validate(text).ok()?;
    let mut reader = Reader {
        text,
        at: 0,
        base,
        origins,
        start,
    };
    let before = reader.space().len();
    if !matches!(origins, [Origin::File]) {
        // The value itself is at 0, however it is spaced.
        reader.text = &text[before..];
        reader.at = 0;
    }
    Some(reader.value())
}

impl Value {
    /// The value of a record of the file.
    pub(crate) fn of_record(text: &[u8], start: u64) -> Self {
        read(text, start, &[Origin::File]).unwrap_or_else(|| Self {
            names: vec![Name::File(start)],
            start: Rc::new(Start::Own(Name::File(start))),
            texts: Texts::new(),
            body: Body::Broken(text.to_vec()),
            is_loose: false,
            is_of_file: true,
        })
    }

    /// The file itself.
    pub(crate) fn of_records(is_object: bool, slots: Vec<Slot>) -> Self {
        Self {
            names: vec![Name::Root],
            start: Rc::new(Start::Own(Name::Root)),
            texts: Texts::new(),
            body: Body::Holder {
                is_object,
                slots,
                inside: Vec::new(),
            },
            is_loose: false,
            is_of_file: true,
        }
    }

    fn who(&self) -> Who {
        Who {
            names: self.names.clone(),
            start: Rc::clone(&self.start),
        }
    }

    pub(crate) fn first_name(&self) -> Name {
        self.names[0]
    }

    pub(crate) fn is_broken(&self) -> bool {
        matches!(self.body, Body::Broken(_))
    }

    pub(crate) fn slots(&self) -> &[Slot] {
        match &self.body {
            Body::Holder { slots, .. } => slots,
            _ => &[],
        }
    }

    fn slots_mut(&mut self) -> &mut Vec<Slot> {
        match &mut self.body {
            Body::Holder { slots, .. } => slots,
            _ => unreachable!("only a holder has slots"),
        }
    }

    /// Whether a member or an item came or went.
    pub(crate) fn is_loose(&self) -> bool {
        self.is_loose
    }

    pub(crate) fn is_object(&self) -> bool {
        let is_object = |body: &Body| matches!(body, Body::Holder { is_object, .. } if *is_object);
        is_object(&self.body)
    }

    pub(crate) fn is_holder(&self) -> bool {
        matches!(self.body, Body::Holder { .. })
    }

    /// Without the white space between its parts.
    pub(crate) fn text(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write(&mut out);
        out
    }

    fn write(&self, out: &mut Vec<u8>) {
        match &self.body {
            Body::Broken(text) | Body::Plain(text) => out.extend(text),
            Body::Holder {
                is_object, slots, ..
            } => {
                out.push(if *is_object { b'{' } else { b'[' });
                let there = slots.iter().filter(|slot| slot.is_there());
                for (at, slot) in there.enumerate() {
                    if at > 0 {
                        out.push(b',');
                    }
                    if let Some(key) = &slot.key {
                        out.extend(&key.raw);
                        out.push(b':');
                    }
                    slot.value.write(out);
                }
                out.push(if *is_object { b'}' } else { b']' });
            }
        }
    }

    /// What differs in the text of the program. `None`: nothing.
    pub(crate) fn differs(&self, text: &[u8]) -> Option<Differs> {
        if let Body::Broken(own) = &self.body {
            return (own != text).then_some(Differs::Value);
        }
        match read(text, 0, &[Origin::Text(0)]) {
            Some(other) => self.compare(&other),
            None => Some(Differs::Value),
        }
    }

    fn compare(&self, other: &Self) -> Option<Differs> {
        let (slots, inside, others, inside_other) = match (&self.body, &other.body) {
            (Body::Plain(own), Body::Plain(other)) => {
                return (own != other).then_some(Differs::Value);
            }
            (
                Body::Holder {
                    is_object,
                    slots,
                    inside,
                },
                Body::Holder {
                    is_object: is_other_object,
                    slots: others,
                    inside: inside_other,
                },
            ) if is_object == is_other_object => (slots, inside, others, inside_other),
            _ => return Some(Differs::Value),
        };
        let there: Vec<&Slot> = slots.iter().filter(|slot| slot.is_there()).collect();
        if there.len() != others.len() {
            return Some(Differs::Value);
        }
        let mut found = None;
        for (slot, other) in there.iter().zip(others) {
            match (&slot.key, &other.key) {
                (Some(key), Some(other)) if key.name != other.name => return Some(Differs::Value),
                (Some(key), Some(other)) if !key.is_new && key.raw != other.raw => {
                    found = Some(Differs::Bytes);
                }
                _ => {}
            }
            match slot.value.compare(&other.value) {
                Some(Differs::Value) => return Some(Differs::Value),
                Some(Differs::Bytes) => found = Some(Differs::Bytes),
                None => {}
            }
            if let Some(Added { colon, before }) = &slot.added {
                // A member that goes takes the space beside it along.
                let is_whole = there.len() == slots.len();
                let is_before = |before: &Vec<u8>| !is_whole || *before == other.gaps[0];
                if colon[..] != other.gaps[1..3] || !before.as_ref().is_none_or(is_before) {
                    found = Some(Differs::Bytes);
                }
            }
            // Of a member of the file its own spaces stay, also when others go.
            let is_of_file = matches!(slot.id, Id::File(_));
            let is_same = |at: usize| slot.gaps[at] == other.gaps[at];
            if is_of_file && !(is_same(1) && is_same(2))
                || !(self.is_loose || is_same(0) && is_same(3))
            {
                found = Some(Differs::Bytes);
            }
        }
        if !self.is_loose && inside != inside_other {
            found = Some(Differs::Bytes);
        }
        found
    }
}

/// Whether a value with this name is in `value`, and the rest of the way to it. With `who`
/// it is one that can be this value.
fn go(value: &Value, name: Name, who: Option<&Who>, way: &mut Vec<usize>) -> bool {
    if value.names.contains(&name) && who.is_none_or(|who| who.is(value, name)) {
        return true;
    }
    for (at, slot) in value.slots().iter().enumerate() {
        if slot.is_ghost {
            continue;
        }
        way.push(at);
        if go(&slot.value, name, who, way) {
            return true;
        }
        way.pop();
    }
    false
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Differs {
    /// Another value.
    Value,
    /// The same value, and a byte that no change touches.
    Bytes,
}

/// A step of a path in a bulk change.
#[derive(Clone, Debug)]
pub(crate) enum Step {
    Key(&'static str),
    At(i64),
    Each,
}

/// What a bulk change does.
#[derive(Clone, Debug)]
pub(crate) enum Act {
    Set(Vec<Step>, &'static str),
    Remove(Vec<Step>),
    Rename(Vec<Step>, &'static str),
    Delete,
}

/// A change in the list. `on` is the value that it belongs to.
#[derive(Clone, Debug)]
pub(crate) enum Does {
    /// Puts the text in the place of the value. A raw edit of a record is that, too.
    Set {
        on: Who,
        text: String,
    },
    /// Gives the member another name, and all with the same name when `is_all`.
    Rename {
        on: Who,
        to: &'static str,
        is_all: bool,
    },
    Delete {
        on: Who,
    },
    Insert {
        /// The list.
        list: Vec<Name>,
        /// The record that it follows.
        after: Option<Id>,
        text: Vec<u8>,
        /// It was taken back.
        is_ghost: bool,
    },
    Bulk {
        list: Vec<Name>,
        set: Vec<Id>,
        act: Act,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct Change {
    pub(crate) seq: u64,
    /// The new record in which it was made.
    pub(crate) in_new: Option<u64>,
    /// The record on the screen in which it was made, by the first name of its value.
    pub(crate) record: Option<Name>,
    pub(crate) does: Does,
}

/// Why nothing was done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Not {
    /// The object has the name already.
    Taken,
    /// The value is not there.
    Gone,
    /// It is in something that is marked deleted.
    Deleted,
    /// Nothing but white space would change.
    Same,
}

/// The file with all changes of a list.
#[derive(Clone, Debug)]
pub(crate) struct Model {
    pub(crate) root: Value,
}

impl Model {
    pub(crate) fn new(root: Value) -> Self {
        Self { root }
    }

    /// The places on the way to a value, and whether one of them is deleted.
    fn find_name(&self, name: Name) -> Option<(Vec<usize>, bool)> {
        let mut way = Vec::new();
        go(&self.root, name, None, &mut way).then(|| {
            let is_deleted = self.is_deleted(&way);
            (way, is_deleted)
        })
    }

    /// The way to a value, also when it is deleted.
    pub(crate) fn find_any(&self, name: Name) -> Option<Vec<usize>> {
        self.find_name(name).map(|(way, _)| way)
    }

    pub(crate) fn is_deleted(&self, way: &[usize]) -> bool {
        let mut value = &self.root;
        way.iter().any(|at| {
            let slot = &value.slots()[*at];
            value = &slot.value;
            slot.is_deleted
        })
    }

    /// The list or the object with one of the names.
    pub(crate) fn find(&self, names: &[Name]) -> Result<Vec<usize>, Not> {
        match names.iter().find_map(|name| self.find_name(*name)) {
            Some((way, false)) => Ok(way),
            Some((_, true)) => Err(Not::Deleted),
            None => Err(Not::Gone),
        }
    }

    /// The value on which a change is made again, in the record in which it was made: the one
    /// with the newest name, since the text of a bulk change goes on being the value that was
    /// edited, and never one that is another value.
    fn find_for(&self, change: &Change, on: &Who) -> Result<Vec<usize>, Not> {
        let (way, is_deleted) = match change.record {
            Some(record) => self.find_name(record).ok_or(Not::Gone)?,
            None => (Vec::new(), false),
        };
        // One that is deleted counts only when no other is there.
        let inside = on.names.iter().rev().filter_map(|name| {
            let mut way = way.clone();
            go(self.at(&way), *name, Some(on), &mut way).then_some(way)
        });
        let (gone, there): (Vec<_>, Vec<_>) = inside.partition(|way| self.is_deleted(way));
        match there.into_iter().next() {
            Some(way) if !is_deleted => Ok(way),
            None if gone.is_empty() => Err(Not::Gone),
            _ => Err(Not::Deleted),
        }
    }

    pub(crate) fn at(&self, way: &[usize]) -> &Value {
        way.iter()
            .fold(&self.root, |value, at| &value.slots()[*at].value)
    }

    fn at_mut(&mut self, way: &[usize]) -> &mut Value {
        way.iter().fold(&mut self.root, |value, at| {
            &mut value.slots_mut()[*at].value
        })
    }

    /// The slot in which a value lies.
    fn slot_mut(&mut self, way: &[usize]) -> &mut Slot {
        let (last, around) = way.split_last().expect("the file lies in nothing");
        &mut self.at_mut(around).slots_mut()[*last]
    }

    pub(crate) fn names(&self, way: &[usize]) -> Vec<Name> {
        self.at(way).names.clone()
    }

    pub(crate) fn who(&self, way: &[usize]) -> Who {
        self.at(way).who()
    }

    /// Makes a change, and says why it does nothing.
    pub(crate) fn make(&mut self, change: &Change) -> Result<(), Not> {
        let seq = change.seq;
        match &change.does {
            Does::Set { on, text } => {
                let way = self.find_for(change, on)?;
                let new = read(text.as_bytes(), 0, &[Origin::Text(seq)]).expect("it is JSON");
                let value = self.at_mut(&way);
                // Made again, the text is put in also when it is the same: later changes can
                // belong to it.
                put(value, new);
                Ok(())
            }
            Does::Rename { on, to, is_all } => {
                let way = self.find_for(change, on)?;
                let (at, around) = way.split_last().expect("a member");
                let object = self.at_mut(around);
                rename_one(object, *at, to, *is_all)
            }
            Does::Delete { on } => {
                let way = self.find_for(change, on)?;
                self.slot_mut(&way).is_deleted = true;
                let around = &way[..way.len() - 1];
                self.at_mut(around).is_loose = true;
                Ok(())
            }
            Does::Insert {
                list,
                after,
                text,
                is_ghost,
            } => {
                let way = self.find(list)?;
                let list = self.at_mut(&way);
                if !list.is_of_file {
                    return Err(Not::Gone);
                }
                let slots = list.slots_mut();
                let place = match after {
                    None => 0,
                    Some(after) => {
                        1 + slots
                            .iter()
                            .position(|slot| slot.id == *after)
                            .ok_or(Not::Gone)?
                    }
                };
                let value = read(text, 0, &[Origin::Text(seq)]).expect("it is JSON");
                slots.insert(
                    place,
                    Slot {
                        id: Id::New(seq),
                        key: None,
                        gaps: Default::default(),
                        added: None,
                        value,
                        is_deleted: false,
                        is_ghost: *is_ghost,
                    },
                );
                list.is_loose |= !is_ghost;
                Ok(())
            }
            Does::Bulk { list, set, act } => {
                let way = self.find(list)?;
                let list = self.at_mut(&way);
                if !list.is_of_file || !list.is_holder() {
                    return Err(Not::Gone);
                }
                let mut is_there = false;
                for slot in list.slots_mut() {
                    if !slot.is_there() || !set.contains(&slot.id) {
                        continue;
                    }
                    is_there = true;
                    match act {
                        Act::Delete => slot.is_deleted = true,
                        _ if slot.value.is_broken() => {}
                        Act::Set(path, text) => set_all(&mut slot.value, path, text, seq),
                        Act::Remove(path) => remove_all(&mut slot.value, path),
                        Act::Rename(path, to) => rename_all(&mut slot.value, path, to),
                    }
                }
                if matches!(act, Act::Delete) && is_there {
                    list.is_loose = true;
                }
                if is_there { Ok(()) } else { Err(Not::Gone) }
            }
        }
    }

    /// Whether a change of the list has lost what it belongs to, in the state after all.
    pub(crate) fn rests(&self, change: &Change) -> bool {
        match &change.does {
            Does::Set { on, .. } | Does::Rename { on, .. } => self.find_for(change, on).is_err(),
            Does::Delete { on } => match self.find_name(on.names[0]) {
                // The record itself is the one that is deleted.
                Some((way, _)) => self.is_deleted(&way[..way.len() - 1]),
                None => true,
            },
            Does::Insert { .. } => {
                let name = Name::Text {
                    seq: change.seq,
                    at: 0,
                };
                self.find_name(name).is_none_or(|(_, deleted)| deleted)
            }
            Does::Bulk { list, set, act } => {
                let Ok(way) = self.find(list) else {
                    return true;
                };
                let list = self.at(&way);
                let is_delete = matches!(act, Act::Delete);
                !list.is_of_file
                    || !list.slots().iter().any(|slot| {
                        !slot.is_ghost && (is_delete || !slot.is_deleted) && set.contains(&slot.id)
                    })
            }
        }
    }
}

/// Puts a new value in the place of another one. It goes on being that one, too.
fn put(value: &mut Value, mut new: Value) {
    let mut names = std::mem::take(&mut value.names);
    names.append(&mut new.names);
    new.names = names;
    let mut texts = std::mem::take(&mut value.texts);
    texts.append(&mut new.texts);
    new.texts = texts;
    new.start = Rc::clone(&value.start);
    *value = new;
}

/// The member at `at` gets the name, and those with its present one when `is_all`.
fn rename_one(object: &mut Value, at: usize, to: &str, is_all: bool) -> Result<(), Not> {
    let slots = object.slots_mut();
    let Some(from) = slots[at].key.as_ref().map(|key| key.name.clone()) else {
        return Err(Not::Gone);
    };
    if from == to {
        return Err(Not::Same);
    }
    if slots.iter().any(|slot| slot.is_named(to)) {
        return Err(Not::Taken);
    }
    for (place, slot) in slots.iter_mut().enumerate() {
        if place == at || is_all && slot.is_named(&from) {
            slot.key = Some(new_key(to));
        }
    }
    Ok(())
}

fn new_key(name: &str) -> Key {
    Key {
        raw: format!("\"{name}\"").into_bytes(),
        name: name.to_owned(),
        is_new: true,
    }
}

/// The last member with a name: the one that a path means.
pub(crate) fn last_named(slots: &[Slot], name: &str) -> Option<usize> {
    slots.iter().rposition(|slot| slot.is_named(name))
}

/// Calls `then` for each value to which all steps but the last one lead.
fn owners(value: &mut Value, path: &[Step], then: &mut dyn FnMut(&mut Value, &Step)) {
    let (first, rest) = path.split_first().expect("a path has a step");
    if rest.is_empty() {
        then(value, first);
        return;
    }
    if !value.is_holder() || value.is_object() != matches!(first, Step::Key(_)) {
        return;
    }
    let slots = value.slots_mut();
    for at in places(slots, first) {
        owners(&mut slots[at].value, rest, then);
    }
}

/// Where a step leads to in an object or a list.
fn places(slots: &[Slot], step: &Step) -> Vec<usize> {
    let there: Vec<usize> = (0..slots.len())
        .filter(|at| slots[*at].is_there())
        .collect();
    match step {
        Step::Key(name) => last_named(slots, name).into_iter().collect(),
        Step::Each => there,
        Step::At(at) => {
            let from = if *at < 0 { there.len() as i64 } else { 0 };
            let at = usize::try_from(from + at).ok();
            at.and_then(|at| there.get(at))
                .copied()
                .into_iter()
                .collect()
        }
    }
}

/// More would double with each bulk change.
const OWNER_NAMES_MAX: usize = 5;

/// The marks by which a value is known as an owner: that of its birth, which can be missing
/// when a change is taken back, and those of its newest names.
fn marks(value: &Value) -> Vec<u64> {
    let newest = value.names.iter().skip(1).rev().take(OWNER_NAMES_MAX);
    let all = value.names.iter().take(1).chain(newest);
    all.map(|name| mark(*name)).collect()
}

fn set_all(record: &mut Value, path: &[Step], text: &str, seq: u64) {
    owners(record, path, &mut |owner, last| {
        if !owner.is_holder() || owner.is_object() != matches!(last, Step::Key(_)) {
            return;
        }
        let object = marks(owner);
        let around = Rc::new(owner.who());
        let brought = |instead| {
            let owner = Rc::clone(&around);
            Some(Rc::new(Start::Brought { instead, owner }))
        };
        let is_object = owner.is_object();
        let found = places(owner.slots(), last);
        for at in &found {
            let value = &mut owner.slots_mut()[*at].value;
            let instead = marks(value);
            let instead = instead.iter().map(|of| Origin::Instead { seq, of: *of });
            let member = object.iter().map(|of| Origin::Member { seq, of: *of });
            let origins: Vec<Origin> = instead.chain(member.filter(|_| is_object)).collect();
            let start = brought(Some(Rc::new(value.who())));
            let new = read_from(text.as_bytes(), 0, &origins, start).expect("it is JSON");
            if new.text() != value.text() {
                put(value, new);
            }
        }
        if let ([], Step::Key(name)) = (&*found, last) {
            let origins = object.iter().map(|of| Origin::Member { seq, of: *of });
            let origins: Vec<Origin> = origins.collect();
            let start = brought(None);
            let value = read_from(text.as_bytes(), 0, &origins, start).expect("it is JSON");
            let mut there = owner.slots().iter().filter(|slot| slot.is_there());
            let is_first = there.clone().count() == 1;
            let added = there.next_back().and_then(|slot| match slot.id {
                Id::File(_) => Some(Added {
                    colon: [slot.gaps[1].clone(), slot.gaps[2].clone()],
                    before: (!is_first).then(|| slot.gaps[0].clone()),
                }),
                _ => slot.added.clone(),
            });
            owner.is_loose = true;
            owner.slots_mut().push(Slot {
                id: Id::None,
                key: Some(new_key(name)),
                gaps: Default::default(),
                added,
                value,
                is_deleted: false,
                is_ghost: false,
            });
        }
    });
}

fn remove_all(record: &mut Value, path: &[Step]) {
    owners(record, path, &mut |owner, last| {
        let Step::Key(name) = last else { return };
        if owner.is_object() {
            remove(owner, name);
        }
    });
}

fn remove(object: &mut Value, name: &str) {
    let mut is_gone = false;
    for slot in object.slots_mut() {
        if slot.is_named(name) {
            slot.is_deleted = true;
            is_gone = true;
        }
    }
    object.is_loose |= is_gone;
}

fn rename_all(record: &mut Value, path: &[Step], to: &str) {
    owners(record, path, &mut |owner, last| {
        let Step::Key(from) = last else { return };
        if !owner.is_object() || from == &to || last_named(owner.slots(), from).is_none() {
            return;
        }
        remove(owner, to);
        for slot in owner.slots_mut() {
            if slot.is_named(from) {
                slot.key = Some(new_key(to));
            }
        }
    });
}

/// A record of the file, for [`Value::of_records`].
pub(crate) fn record(start: u64, key: Option<&[u8]>, text: &[u8], text_start: u64) -> Slot {
    Slot {
        id: Id::File(start),
        key: key.map(|raw| Key {
            raw: raw.to_vec(),
            name: decode_string(raw).into_owned(),
            is_new: false,
        }),
        gaps: Default::default(),
        added: None,
        value: Value::of_record(text, text_start),
        is_deleted: false,
        is_ghost: false,
    }
}
