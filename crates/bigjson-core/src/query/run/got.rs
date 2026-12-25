//! Values in the hands of a query that runs: borrowed where that is possible, and with a
//! bound for how many made lists and objects are around each other in them.

use std::collections::HashMap;
use std::ops::Deref;
use std::rc::Rc;

use super::work::{Res, Stop, Work};
use crate::limits::{KIB, QUERY_VALUE_MAX_DEPTH};
use crate::query::Value;

/// A value, or one that somebody else holds.
#[derive(Clone, Debug)]
pub(super) enum Held<'e, 'a> {
    Own(Value<'a>),
    Ref(&'e Value<'a>),
}

impl<'a> Deref for Held<'_, 'a> {
    type Target = Value<'a>;

    fn deref(&self) -> &Value<'a> {
        match self {
            Self::Own(value) => value,
            Self::Ref(value) => value,
        }
    }
}

/// What a part of a query gives.
///
/// [`Value`] does not know how deep it is. So its depth goes beside it, as a bound: an item
/// can be one level less deep than its list, or much less. Only a bound above the limit is
/// worth looking at the whole value, and then it is exact again.
#[derive(Clone, Debug)]
pub(super) struct Got<'e, 'a> {
    pub(super) held: Held<'e, 'a>,
    /// At least the made lists and objects around each other in it, this one included. 0 for
    /// what is not made of others.
    pub(super) levels: usize,
}

impl<'a> Deref for Got<'_, 'a> {
    type Target = Value<'a>;

    fn deref(&self) -> &Value<'a> {
        &self.held
    }
}

fn is_made(value: &Value<'_>) -> bool {
    matches!(value, Value::List(_) | Value::Object(_))
}

impl<'e, 'a> Got<'e, 'a> {
    /// A value that is no made list and no made object.
    pub(super) fn flat(value: Value<'a>) -> Self {
        Self {
            held: Held::Own(value),
            levels: 0,
        }
    }

    pub(super) fn missing() -> Self {
        Self::flat(Value::Missing)
    }

    pub(super) fn boolean(value: bool) -> Self {
        Self::flat(Value::Boolean(value))
    }

    /// `levels` is a bound for a value that can be made.
    pub(super) fn new(held: Held<'e, 'a>, levels: usize) -> Self {
        let levels = if is_made(&held) { levels } else { 0 };
        Self { held, levels }
    }

    pub(super) fn borrowed(value: &'e Value<'a>, levels: usize) -> Self {
        Self::new(Held::Ref(value), levels)
    }

    /// A list or an object that was just made, with the largest bound of what is in it.
    pub(super) fn made(value: Value<'a>, inside: usize, work: &Work<'_>) -> Res<Self> {
        let mut levels = inside + 1;
        if levels > QUERY_VALUE_MAX_DEPTH {
            levels = levels_of(&value, work)?;
            if levels > QUERY_VALUE_MAX_DEPTH {
                return Err(Stop::Failed);
            }
        }
        Ok(Self::new(Held::Own(value), levels))
    }

    /// The bound for a value inside of this one.
    pub(super) fn inside(&self) -> usize {
        self.levels.saturating_sub(1)
    }

    pub(super) fn into_value(self, work: &Work<'_>) -> Res<Value<'a>> {
        match self.held {
            Held::Own(value) => Ok(value),
            Held::Ref(value) => work.copy(value),
        }
    }

    /// One of the values inside of this one, which `find` shows.
    pub(super) fn take(
        self,
        find: impl for<'v> Fn(&'v Value<'a>) -> Option<&'v Value<'a>>,
        work: &Work<'_>,
    ) -> Res<Self> {
        let levels = self.inside();
        let found = match &self.held {
            Held::Ref(value) => find(value).map(Held::Ref),
            Held::Own(value) => find(value)
                .map(|value| work.copy(value))
                .transpose()?
                .map(Held::Own),
        };
        Ok(found.map_or_else(Self::missing, |held| Self::new(held, levels)))
    }
}

/// What a value is made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Size {
    /// The made lists and objects around each other.
    levels: usize,
    /// All items and all members that are there, each as often as a text of the value has it.
    /// That can be far more than there are in memory.
    parts: u64,
    /// The bytes of the JSON in it that is handed on, counted in the same way.
    json: u64,
}

/// Measures values. A part that is shared is looked at once.
#[derive(Default)]
struct Measure {
    /// By the address: whatever is measured stays where it is meanwhile.
    known: HashMap<*const (), Size>,
    /// What was gone over.
    seen: u64,
}

impl Measure {
    /// It calls itself for each level, of which there are at most one more than
    /// [`QUERY_VALUE_MAX_DEPTH`].
    fn size(&mut self, value: &Value<'_>) -> Size {
        let (address, is_shared) = match value {
            Value::List(items) => (Rc::as_ptr(items).cast(), Rc::strong_count(items) > 1),
            Value::Object(members) => (Rc::as_ptr(members).cast(), Rc::strong_count(members) > 1),
            Value::Json(_, raw) => {
                return Size {
                    json: raw.bytes().len() as u64,
                    ..Size::default()
                };
            }
            _ => return Size::default(),
        };
        if let Some(size) = is_shared.then(|| self.known.get(&address)).flatten() {
            return *size;
        }
        let mut size = Size::default();
        match value {
            Value::List(items) => items.iter().for_each(|item| self.add(item, &mut size)),
            Value::Object(members) => {
                for (_, value) in members.iter() {
                    if matches!(value, Value::Missing) {
                        self.seen += 1;
                    } else {
                        self.add(value, &mut size);
                    }
                }
            }
            _ => {}
        }
        size.levels += 1;
        if is_shared {
            self.known.insert(address, size);
        }
        size
    }

    fn add(&mut self, part: &Value<'_>, size: &mut Size) {
        self.seen += 1;
        let inside = self.size(part);
        size.levels = size.levels.max(inside.levels);
        size.parts = size.parts.saturating_add(inside.parts).saturating_add(1);
        size.json = size.json.saturating_add(inside.json);
    }
}

fn levels_of(value: &Value<'_>, work: &Work<'_>) -> Res<usize> {
    let mut measure = Measure::default();
    let size = measure.size(value);
    work.spend(measure.seen)?;
    Ok(size.levels)
}

/// How many items and members a JSON text of the value has, outside of what is handed on as
/// it is written. Each takes at least two bytes.
pub(in crate::query) fn parts_of(value: &Value<'_>) -> u64 {
    Measure::default().size(value).parts
}

/// The steps for going over a value to write it: its parts, members that are not there, and the
/// JSON in it, of which the blanks are read and not written.
pub(super) fn steps_to_write(value: &Value<'_>) -> u64 {
    let mut measure = Measure::default();
    let size = measure.size(value);
    size.parts
        .max(measure.seen)
        .saturating_add(size.json.div_ceil(KIB))
}

/// The names that hold at a place of the text, from the inside.
pub(super) struct Names<'f, 'e, 'a> {
    value: &'e Value<'a>,
    levels: usize,
    /// How many stand around this one.
    index: usize,
    outer: Option<&'f Names<'f, 'e, 'a>>,
}

impl<'f, 'e, 'a> Names<'f, 'e, 'a> {
    pub(super) fn new(
        (value, levels): (&'e Value<'a>, usize),
        outer: Option<&'f Names<'f, 'e, 'a>>,
    ) -> Self {
        Self {
            value,
            levels,
            index: outer.map_or(0, |outer| outer.index + 1),
            outer,
        }
    }

    /// The value of a name, by its place from the outside.
    pub(super) fn get(&self, index: usize) -> Got<'e, 'a> {
        let mut names = self;
        while names.index != index {
            match names.outer {
                Some(outer) => names = outer,
                None => return Got::missing(),
            }
        }
        Got::borrowed(names.value, names.levels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cancel::Cancel;
    use crate::query::run::LIMITS;

    #[test]
    fn levels_count_a_shared_part_once() {
        let cancel = Cancel::new();
        let work = Work::new(&cancel, &LIMITS);
        let list = |items| Value::List(Rc::new(items));
        let shared = (0..60).fold(list(vec![]), |inner, _| list(vec![inner.clone(), inner]));
        assert_eq!(levels_of(&shared, &work), Ok(61));
        assert_eq!(parts_of(&shared), (1 << 61) - 2);
        let object = Value::Object(Rc::new(vec![
            ("a".into(), list(vec![Value::Null, list(vec![Value::Null])])),
            ("b".into(), list(vec![])),
        ]));
        assert_eq!(levels_of(&object, &work), Ok(3));
        assert_eq!(parts_of(&object), 5);
    }
}
