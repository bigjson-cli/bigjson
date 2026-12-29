//! What is noted of the violations of a record: their kinds, paths and messages (Schema
//! reference, sections 8 and 9).

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use bigjson_text::{Text, schema_reasons as reasons};

use super::super::read::{ItemId, Tree, Types};
use super::super::tape::Tape;
use super::super::{Violation, Violations};
use crate::cond::quoted;
use crate::kind::ValueKind;
use crate::limits::{
    KINDS_PER_RECORD_MAX, VIOLATION_KIND_MAX_BYTES, VIOLATION_MESSAGE_MAX_CHARS,
    VIOLATION_PATH_MAX_BYTES,
};
use crate::path::{FieldPath, FieldStep, PathStep};

#[cfg(test)]
thread_local! {
    /// How many names this thread has written anew for a kind.
    pub(super) static WRITTEN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Over how many values it has gone in search of the way to a violation.
    pub(super) static PASSED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The names on the way from the record to a value, as they stand in a kind.
pub(super) struct Place<'p> {
    around: Option<&'p Place<'p>>,
    /// `None` is a name that the schema does not write.
    name: Option<&'p str>,
    /// The way as a text, made when something is told here for the first time; `None` in it
    /// when it is too long. A million items can break a schema at one place deep inside.
    written: OnceCell<Option<Box<str>>>,
}

impl<'p> Place<'p> {
    /// The record itself.
    pub(super) fn record() -> Self {
        Self {
            around: None,
            name: None,
            written: OnceCell::new(),
        }
    }

    pub(super) fn below(&'p self, name: &'p str) -> Self {
        Self {
            around: Some(self),
            name: Some(name),
            written: OnceCell::new(),
        }
    }

    pub(super) fn any_name(&'p self) -> Self {
        Self {
            around: Some(self),
            name: None,
            written: OnceCell::new(),
        }
    }

    /// The way as the filter writes a path, empty for the record itself. `None` when it is too
    /// long for a kind of its own.
    fn written(&self, names: &mut Names) -> Option<&str> {
        // The ones around are asked from the outermost one on: they can be 1,000.
        let mut missing = Vec::new();
        let mut here = Some(self);
        while let Some(place) = here.filter(|place| place.written.get().is_none()) {
            missing.push(place);
            here = place.around;
        }
        for place in missing.into_iter().rev() {
            place.written.get_or_init(|| match place.around {
                None => Some(Box::default()),
                Some(around) => {
                    let mut way = String::from(around.written.get()?.as_deref()?);
                    names.add(&mut way, place.name).then(|| way.into())
                }
            });
        }
        self.written.get()?.as_deref()
    }
}

/// Names as they stand in a kind. A record can have millions of violations at a few names, and
/// it takes a regular expression to know whether one is a word.
#[derive(Default)]
struct Names {
    known: HashMap<Box<str>, Box<str>>,
}

impl Names {
    /// Adds a name to a way. `false` when the way gets too long.
    fn add(&mut self, way: &mut String, name: Option<&str>) -> bool {
        let Some(name) = name else {
            way.push_str(if way.is_empty() { "*" } else { ".*" });
            return way.len() <= VIOLATION_KIND_MAX_BYTES;
        };
        // It only gets longer.
        if way.len() + name.len() > VIOLATION_KIND_MAX_BYTES {
            return false;
        }
        let made;
        let alone = match self.known.get(name) {
            Some(known) => known,
            None => {
                made = alone(name);
                // More names than kinds are never asked for again: see `Found::add`.
                if self.known.len() < KINDS_PER_RECORD_MAX {
                    self.known.insert(name.into(), made.clone());
                }
                &made
            }
        };
        if !way.is_empty() && !alone.starts_with('.') {
            way.push('.');
        }
        way.push_str(alone);
        way.len() <= VIOLATION_KIND_MAX_BYTES
    }
}

/// A name as a way that begins with it has it.
fn alone(name: &str) -> Box<str> {
    #[cfg(test)]
    WRITTEN.set(WRITTEN.get() + 1);
    let alone = FieldPath(vec![FieldStep::Key(name.to_owned())]).to_string();
    if alone.starts_with(".\"") {
        // Not as a path of the filter has it: a kind has all short escapes of JSON.
        return format!(".{}", quoted(name)).into();
    }
    alone.into()
}

/// The violations of a record so far.
pub(super) struct Found {
    /// So many are described.
    most: usize,
    kinds: Vec<String>,
    /// The same. One record can have a thousand.
    known: HashSet<String>,
    has_others: bool,
    names: Names,
    /// Where they are, and their messages.
    first: Vec<(ItemId, String)>,
}

impl Found {
    pub(super) fn new(most: usize) -> Self {
        Self {
            most,
            kinds: Vec::new(),
            known: HashSet::new(),
            has_others: false,
            names: Names::default(),
            first: Vec::new(),
        }
    }

    /// Adds a violation. `missing` is the name of a key that is not there: it is a part of the
    /// kind.
    #[cold]
    pub(super) fn add(
        &mut self,
        at: ItemId,
        place: &Place<'_>,
        missing: Option<&str>,
        keyword: &str,
        message: &dyn Fn() -> Text,
    ) {
        let is_full = self.kinds.len() == KINDS_PER_RECORD_MAX;
        // After that no violation says anything new.
        if !(is_full && self.has_others) {
            match kind(place, missing, keyword, &mut self.names) {
                Some(kind) if self.known.contains(&kind) => {}
                Some(kind) if !is_full => {
                    self.known.insert(kind.clone());
                    self.kinds.push(kind);
                }
                _ => self.has_others = true,
            }
        }
        if self.first.len() < self.most {
            self.first.push((at, short_message(message().into())));
        }
    }

    pub(super) fn finish(self, tape: &Tape, text: &[u8]) -> Violations {
        let first = self.first.into_iter();
        let mut ways = Ways::default();
        Violations {
            kinds: self.kinds,
            has_others: self.has_others,
            first: first
                .map(|(at, message)| Violation {
                    path: ways.path_to(tape, text, at),
                    message,
                })
                .collect(),
        }
    }
}

/// The name of a kind; `None` when its place is too long.
fn kind(
    place: &Place<'_>,
    missing: Option<&str>,
    keyword: &str,
    names: &mut Names,
) -> Option<String> {
    let mut kind = String::from(place.written(names)?);
    if missing.is_some() && !names.add(&mut kind, missing) {
        return None;
    }
    if kind.is_empty() {
        kind.push('.');
    }
    // not a text: a kind is a name in the protocol and in the state of a session
    kind.push_str(" · ");
    kind.push_str(keyword);
    Some(kind)
}

/// Finds the ways to values. Where the last one went on in an array or an object is kept: the
/// violations of a record stand nearly always in its order, and there can be millions of items
/// before them.
#[derive(Default)]
struct Ways {
    last: HashMap<ItemId, (u64, ItemId)>,
}

impl Ways {
    /// The way from the record to a value in it. It ends before the name with which its names
    /// would be too long.
    fn path_to(&mut self, tape: &Tape, text: &[u8], at: ItemId) -> Vec<PathStep> {
        let mut path = Vec::new();
        let mut here = 0;
        let mut bytes = 0;
        while here != at {
            let first = (0, here + 1);
            let last = self.last.get(&here).copied();
            let (mut position, mut kid) = last.filter(|&(_, kid)| kid <= at).unwrap_or(first);
            while tape.item(kid).next <= at {
                #[cfg(test)]
                PASSED.set(PASSED.get() + 1);
                kid = tape.item(kid).next;
                position += 1;
            }
            self.last.insert(here, (position, kid));
            path.push(if tape.kind(here) == ValueKind::Array {
                PathStep::Position(position)
            } else {
                let name = tape.name(text, kid);
                bytes += name.len();
                if bytes > VIOLATION_PATH_MAX_BYTES {
                    break;
                }
                PathStep::Key(name.into_owned())
            });
            here = kid;
        }
        path
    }
}

// ------------------------------------------------------------------ messages

/// NUMBER, VALUE and the like have at most so many characters.
const VALUE_MAX_CHARS: usize = 60;

/// So many values of an `enum` are named.
const VALUES_NAMED_MAX: usize = 5;

fn short_message(message: String) -> String {
    let mut starts = message.char_indices().map(|(at, _)| at);
    let Some(last) = starts.nth(VIOLATION_MESSAGE_MAX_CHARS - 1) else {
        return message;
    };
    match starts.next() {
        Some(_) => format!("{}…", &message[..last]),
        None => message,
    }
}

/// The names of `type`, in the order in which a message lists them.
pub(super) fn expected_types(types: Types) -> String {
    let names = Types::NAMES.into_iter().filter(|name| types.has(name));
    let all = names.map(str::to_owned);
    let all = all.reduce(|some, name| reasons::either(some, name).into());
    all.unwrap_or_default()
}

/// The message of an `enum`.
pub(super) fn none_of(tree: &Tree, choices: &[ItemId]) -> Text {
    if choices.is_empty() {
        return reasons::NOTHING_ALLOWED.clone();
    }
    let named = choices.iter().take(VALUES_NAMED_MAX);
    let named: Vec<String> = named.map(|&choice| short_value(tree, choice)).collect();
    let mut values = named.join(", ");
    if choices.len() > VALUES_NAMED_MAX {
        values.push_str(", …");
    }
    reasons::none_of(values)
}

/// A value of the schema as it is written there, but for white space between its parts. Of a
/// longer one than 60 characters the first ones stay, and no escape is cut.
pub(super) fn short_value(tree: &Tree, at: ItemId) -> String {
    let json = String::from_utf8_lossy(tree.json(at));
    let mut value = String::new();
    let mut length = 0;
    let mut is_text = false;
    let mut rest = json.chars();
    while let Some(first) = rest.next() {
        if !is_text && first.is_ascii_whitespace() {
            continue;
        }
        let mut part = String::from(first);
        if first == '\\' {
            // An escape: it stands in a text.
            let second = rest.next();
            part.extend(second);
            if second == Some('u') {
                part.extend(rest.by_ref().take(4));
            }
        }
        is_text ^= first == '"';
        length += part.chars().count();
        if length > VALUE_MAX_CHARS {
            value.push('…');
            break;
        }
        value.push_str(&part);
    }
    value
}
