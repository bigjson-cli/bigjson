//! Looking inside of values: the children of JSON, one level at a time, texts and numbers.

use std::borrow::Cow;
use std::ops::{Deref, Range};
use std::rc::Rc;

use super::got::{Got, Held};
use super::work::{Res, Work};
use crate::cond::Number;
use crate::kind::ValueKind;
use crate::limits::KIB;
use crate::query::{Raw, Value};
use crate::scan::text::is_name;
use crate::scan::{Child, Children, children_within, decode_string};

/// Up to so many names are compared one with the other.
const FEW_NAMES: usize = 16;

/// The members of an object, each name once.
pub(super) type Members<'a> = Vec<(Cow<'a, str>, Value<'a>)>;

/// Of the children that an access such as `[i]`, `.name` or `length` goes over, so many are
/// one step. A list of single digits has 512 of them in each KiB, and reading one takes far
/// longer than two bytes of a text. But a query may look up a price among ten thousand for each
/// item of a list, so they cannot cost what they do in a method.
const PASSED_OVER: u64 = 8;

/// The children of a list or an object of JSON, as they are read. They are counted, and so is
/// what was read of the text.
pub(super) struct Kids<'t, 'c> {
    children: Children<'t>,
    work: &'t Work<'c>,
    length: u64,
    /// The KiB that were counted.
    counted: u64,
    /// The children so far, and how many of them are one step.
    gone: u64,
    each: u64,
}

impl Kids<'_, '_> {
    fn read_up_to(&mut self, end: u64, more: u64) -> Res<()> {
        let read = end.div_ceil(KIB);
        let new = read.saturating_sub(self.counted);
        self.counted += new;
        if new + more > 0 {
            self.work.spend(new + more)
        } else {
            Ok(())
        }
    }
}

impl Iterator for Kids<'_, '_> {
    type Item = Res<Child>;

    #[inline]
    fn next(&mut self) -> Option<Res<Child>> {
        // The JSON is valid, so there is no fault.
        if let Some(Ok(child)) = self.children.next() {
            let step = u64::from(self.gone.is_multiple_of(self.each));
            self.gone += 1;
            let read = self.read_up_to(child.value.span.end, step);
            return Some(read.map(|()| child));
        }
        // It also ends when the signal is set.
        let ended = self
            .read_up_to(self.length, 0)
            .and_then(|()| self.work.check());
        ended.err().map(Err)
    }
}

/// The text of a value, held as long as possible.
pub(super) enum Text<'t, 'a> {
    /// As long as the record or the query.
    Long(&'a str),
    Short(&'t str),
    Own(String),
}

impl Deref for Text<'_, '_> {
    type Target = str;

    fn deref(&self) -> &str {
        match self {
            Self::Long(text) => text,
            Self::Short(text) => text,
            Self::Own(text) => text,
        }
    }
}

impl<'t, 'a: 't> Text<'t, 'a> {
    pub(super) fn into_cow(self) -> Cow<'t, str> {
        match self {
            Self::Long(text) => Cow::Borrowed(text),
            Self::Short(text) => Cow::Borrowed(text),
            Self::Own(text) => Cow::Owned(text),
        }
    }
}

impl<'a> Text<'_, 'a> {
    /// A part of it as a value.
    pub(super) fn part(&self, range: Range<usize>, work: &Work<'_>) -> Res<Value<'a>> {
        Ok(Value::Text(match self {
            Self::Long(text) => Cow::Borrowed(&text[range]),
            _ => {
                work.text(range.len())?;
                Cow::Owned(self[range].to_owned())
            }
        }))
    }

    pub(super) fn into_value(self, work: &Work<'_>) -> Res<Value<'a>> {
        match self {
            Self::Own(text) => Ok(Value::Text(Cow::Owned(text))),
            text => text.part(0..text.len(), work),
        }
    }
}

/// The text that a JSON string stands for. What is written without an escape is not copied.
pub(super) fn decoded<'t>(literal: &'t [u8], work: &Work<'_>) -> Res<Cow<'t, str>> {
    work.read(literal.len())?;
    let text = decode_string(literal);
    if let Cow::Owned(text) = &text {
        work.text(text.len())?;
    }
    Ok(text)
}

/// The text of a value. `None` for another kind of value.
pub(super) fn text<'t, 'a>(value: &'t Value<'a>, work: &Work<'_>) -> Res<Option<Text<'t, 'a>>> {
    Ok(Some(match value {
        Value::Text(Cow::Borrowed(text)) => Text::Long(text),
        Value::Text(Cow::Owned(text)) => Text::Short(text),
        Value::Json(ValueKind::String, Raw::Record(literal)) => match decoded(literal, work)? {
            Cow::Borrowed(text) => Text::Long(text),
            Cow::Owned(text) => Text::Own(text),
        },
        Value::Json(ValueKind::String, raw) => match decoded(raw.bytes(), work)? {
            Cow::Borrowed(text) => Text::Short(text),
            Cow::Owned(text) => Text::Own(text),
        },
        _ => return Ok(None),
    }))
}

/// The number of a value. `None` for another kind of value. One of the file can be infinite.
pub(super) fn number(value: &Value<'_>, work: &Work<'_>) -> Res<Option<Number>> {
    Ok(match value {
        Value::Number(number) => Some(*number),
        Value::Json(ValueKind::Number, raw) => {
            let digits = raw.bytes();
            work.read(digits.len())?;
            Some(Number::written(
                std::str::from_utf8(digits).unwrap_or_default(),
            ))
        }
        _ => None,
    })
}

/// A number as a result. An infinite one is not there.
pub(super) fn from_number<'a>(number: Option<Number>) -> Value<'a> {
    match number {
        Some(number) if number.as_double().is_finite() => Value::Number(number),
        _ => Value::Missing,
    }
}

pub(super) fn is_true(value: &Value<'_>) -> bool {
    match value {
        Value::Boolean(is_true) => *is_true,
        Value::Json(ValueKind::Boolean, raw) => raw.bytes() == b"true",
        _ => false,
    }
}

/// Whether a value is *empty* (Queries reference, 6.1).
pub(super) fn is_empty(value: &Value<'_>, work: &Work<'_>) -> Res<bool> {
    Ok(match value {
        Value::Missing | Value::Null | Value::Json(ValueKind::Null, _) => true,
        Value::Boolean(_) | Value::Json(ValueKind::Boolean, _) => !is_true(value),
        Value::Text(text) => text.is_empty(),
        Value::Json(ValueKind::String, raw) => raw.bytes().len() == 2,
        Value::Number(_) | Value::Json(ValueKind::Number, _) => {
            number(value, work)?.is_some_and(|number| number.equals(Number::count(0)))
        }
        _ => false,
    })
}

pub(super) fn is_list(value: &Value<'_>) -> bool {
    matches!(value, Value::List(_) | Value::Json(ValueKind::Array, _))
}

/// What kind of value it is. `None` for one that is not there.
pub(super) fn kind_of(value: &Value<'_>) -> Option<ValueKind> {
    Some(match value {
        Value::Missing => return None,
        Value::Null => ValueKind::Null,
        Value::Boolean(_) => ValueKind::Boolean,
        Value::Number(_) => ValueKind::Number,
        Value::Text(_) => ValueKind::String,
        Value::Json(kind, _) => *kind,
        Value::List(_) => ValueKind::Array,
        Value::Object(_) => ValueKind::Object,
    })
}

pub(super) fn is_object(value: &Value<'_>) -> bool {
    matches!(value, Value::Object(_) | Value::Json(ValueKind::Object, _))
}

/// For what goes over all of them. Each one is a step.
pub(super) fn kids<'t, 'c>(json: &'t [u8], work: &'t Work<'c>) -> Kids<'t, 'c> {
    kids_in_steps(json, 1, work)
}

/// For an access, see [`PASSED_OVER`].
fn passed_over<'t, 'c>(json: &'t [u8], work: &'t Work<'c>) -> Kids<'t, 'c> {
    kids_in_steps(json, PASSED_OVER, work)
}

fn kids_in_steps<'t, 'c>(json: &'t [u8], each: u64, work: &'t Work<'c>) -> Kids<'t, 'c> {
    Kids {
        children: children_within(json, Some(work.cancel())),
        work,
        length: json.len() as u64,
        counted: 0,
        gone: 0,
        each,
    }
}

fn value_of<'a>(raw: &Raw<'a>, child: &Child) -> Value<'a> {
    Value::Json(child.value.kind, raw.part(child.value.span))
}

/// Shows each item of a list with its position, until `see` says `false`. Any other value has
/// none.
pub(super) fn each_item<'a>(
    list: &Value<'a>,
    work: &Work<'_>,
    see: &mut dyn FnMut(usize, &Value<'a>) -> Res<bool>,
) -> Res<()> {
    match list {
        Value::List(items) => {
            for (at, item) in items.iter().enumerate() {
                work.spend(1)?;
                if !see(at, item)? {
                    break;
                }
            }
        }
        Value::Json(ValueKind::Array, raw) => {
            for (at, child) in kids(raw.bytes(), work).enumerate() {
                if !see(at, &value_of(raw, &child?))? {
                    break;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// Appends the items of a list to another one.
pub(super) fn add_items<'a>(
    items: &mut Vec<Value<'a>>,
    list: Held<'_, 'a>,
    work: &Work<'_>,
) -> Res<()> {
    if let Value::List(more) = &*list {
        work.spend_each(more.len())?;
        work.items(more.len())?;
        // Many lists are as long as what is added to them, or longer than what follows.
        items.reserve(more.len());
        if let Held::Own(Value::List(more)) = list {
            match Rc::try_unwrap(more) {
                Ok(more) => items.extend(more),
                Err(more) => {
                    for item in more.iter() {
                        items.push(work.copy(item)?);
                    }
                }
            }
        } else {
            for item in more.iter() {
                items.push(work.copy(item)?);
            }
        }
        return Ok(());
    }
    each_item(&list, work, &mut |_, item| {
        work.items(1)?;
        items.push(item.clone());
        Ok(true)
    })
}

/// How many items a list has, for a method. 0 for any other value.
pub(super) fn count_items(list: &Value<'_>, work: &Work<'_>) -> Res<usize> {
    match list {
        Value::List(items) => Ok(items.len()),
        Value::Json(ValueKind::Array, raw) => count(kids(raw.bytes(), work)),
        _ => Ok(0),
    }
}

fn count(kids: Kids<'_, '_>) -> Res<usize> {
    let mut count = 0;
    for child in kids {
        child?;
        count += 1;
    }
    Ok(count)
}

/// The item at a position of a list, or the character at one of a text.
pub(super) fn item<'e, 'a>(got: Got<'e, 'a>, position: usize, work: &Work<'_>) -> Res<Got<'e, 'a>> {
    match &*got {
        Value::List(_) => got.take(
            |list| match list {
                Value::List(items) => items.get(position),
                _ => None,
            },
            work,
        ),
        Value::Json(ValueKind::Array, raw) => {
            // Not with `nth`, which goes over an error.
            for (at, child) in passed_over(raw.bytes(), work).enumerate() {
                let child = child?;
                if at == position {
                    return Ok(Got::flat(value_of(raw, &child)));
                }
            }
            Ok(Got::missing())
        }
        value => {
            let Some(text) = text(value, work)? else {
                return Ok(Got::missing());
            };
            // A character has at most four bytes.
            work.read(text.len().min(position.saturating_mul(4)))?;
            let Some((at, character)) = text.char_indices().nth(position) else {
                return Ok(Got::missing());
            };
            let part = text.part(at..at + character.len_utf8(), work)?;
            Ok(Got::flat(part))
        }
    }
}

/// The member of an object with a name, or the `length` of a list or a text.
pub(super) fn member<'e, 'a>(got: Got<'e, 'a>, name: &str, work: &Work<'_>) -> Res<Got<'e, 'a>> {
    match &*got {
        Value::Object(members) => {
            // Comparing names is quick, but there can be a million of them.
            work.spend_each(members.len() / 64)?;
            compares_name(name, members, work)?;
            got.take(
                |object| match object {
                    Value::Object(members) => {
                        let mut members = members.iter();
                        members
                            .find(|(other, _)| other == name)
                            .map(|(_, value)| value)
                    }
                    _ => None,
                },
                work,
            )
        }
        Value::Json(ValueKind::Object, raw) => {
            let json = raw.bytes();
            let mut found = None;
            for child in passed_over(json, work) {
                let child = child?;
                // The last one counts.
                if child
                    .key
                    .is_some_and(|key| is_name(&json[key.range()], name))
                {
                    found = Some(child);
                }
            }
            Ok(found.map_or_else(Got::missing, |child| Got::flat(value_of(raw, &child))))
        }
        _ if name != "length" => Ok(Got::missing()),
        value => Ok(match length(value, work)? {
            Some(length) => Got::flat(Value::Number(Number::count(length as u64))),
            None => Got::missing(),
        }),
    }
}

/// The items of a list or the characters of a text.
fn length(value: &Value<'_>, work: &Work<'_>) -> Res<Option<usize>> {
    match value {
        Value::List(items) => return Ok(Some(items.len())),
        Value::Json(ValueKind::Array, raw) => {
            return count(passed_over(raw.bytes(), work)).map(Some);
        }
        _ => {}
    }
    let Some(text) = text(value, work)? else {
        return Ok(None);
    };
    work.read(text.len())?;
    Ok(Some(text.chars().count()))
}

/// Counts what it takes to look for a name among those of a made object. Only names of the
/// same length are read.
fn compares_name(name: &str, members: &[(Cow<'_, str>, Value<'_>)], work: &Work<'_>) -> Res<()> {
    if name.len().saturating_mul(members.len()) < KIB as usize {
        return Ok(());
    }
    let alike = members
        .iter()
        .filter(|(other, _)| other.len() == name.len());
    work.read(name.len().saturating_mul(alike.count()))
}

/// Counts what it takes to compare each name with so many others.
fn compares_names<V>(names: &[(Cow<'_, str>, V)], others: usize, work: &Work<'_>) -> Res<()> {
    let bytes: usize = names.iter().map(|(name, _)| name.len()).sum();
    work.read(bytes.saturating_mul(others))
}

/// How many others a name is compared with when so many are sorted.
fn others_in_sorting(count: usize) -> usize {
    count.max(1).ilog2() as usize + 1
}

/// Sorts what has names of its own by them.
pub(super) fn sort_by_name<V>(named: &mut [(Cow<'_, str>, V)], work: &Work<'_>) -> Res<()> {
    compares_names(named, others_in_sorting(named.len()), work)?;
    named.sort_unstable_by(|(a, _), (b, _)| a.cmp(b));
    Ok(())
}

/// Whether an object has a member with a name. `false` for any other value.
pub(super) fn has_member(value: &Value<'_>, name: &str, work: &Work<'_>) -> Res<bool> {
    match value {
        Value::Object(members) => {
            work.spend_each(members.len())?;
            compares_name(name, members, work)?;
            Ok(members.iter().any(|(other, _)| other == name))
        }
        Value::Json(ValueKind::Object, raw) => {
            let json = raw.bytes();
            for child in kids(json, work) {
                let key = child?.key;
                if key.is_some_and(|key| is_name(&json[key.range()], name)) {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        _ => Ok(false),
    }
}

/// The members of an object, each name once. `None` for any other value.
pub(super) fn members<'a>(value: &Value<'a>, work: &Work<'_>) -> Res<Option<Members<'a>>> {
    let mut found = Vec::new();
    match value {
        Value::Object(members) => {
            // A name takes about as much as an item.
            work.spend_each(2 * members.len())?;
            work.items(2 * members.len())?;
            found.reserve_exact(members.len());
            for (name, value) in members.iter() {
                if let Cow::Owned(name) = name {
                    work.text(name.len())?;
                }
                found.push((name.clone(), work.copy(value)?));
            }
            Ok(Some(found))
        }
        Value::Json(ValueKind::Object, raw) => {
            let json = raw.bytes();
            for child in kids(json, work) {
                let child = child?;
                work.spend(1)?;
                work.items(2)?;
                let key = child.key.unwrap_or_default();
                let name = match raw {
                    Raw::Record(json) => decoded(&json[key.range()], work)?,
                    Raw::Parsed(..) => match decoded(&json[key.range()], work)? {
                        Cow::Borrowed(name) => {
                            work.text(name.len())?;
                            Cow::Owned(name.to_owned())
                        }
                        Cow::Owned(name) => Cow::Owned(name),
                    },
                };
                found.push((name, value_of(raw, &child)));
            }
            each_once(found, work).map(Some)
        }
        _ => Ok(None),
    }
}

/// Keeps each name at its first place, with its last value.
pub(super) fn each_once<'a>(mut members: Members<'a>, work: &Work<'_>) -> Res<Members<'a>> {
    if members.len() < 2 {
        return Ok(members);
    }
    if members.len() <= FEW_NAMES {
        // Each one with half of the others.
        compares_names(&members, members.len().div_ceil(2), work)?;
        let mut at = 1;
        while at < members.len() {
            let first = members[..at]
                .iter()
                .position(|(name, _)| *name == members[at].0);
            match first {
                Some(first) => {
                    let (_, value) = members.remove(at);
                    members[first].1 = value;
                }
                None => at += 1,
            }
        }
        return Ok(members);
    }
    compares_names(&members, others_in_sorting(members.len()), work)?;
    let mut order: Vec<usize> = (0..members.len()).collect();
    order.sort_unstable_by(|&a, &b| members[a].0.cmp(&members[b].0).then(a.cmp(&b)));
    let mut is_gone = vec![false; members.len()];
    // The first and the last place of each name that comes again.
    let mut twice = Vec::new();
    for same in order.chunk_by(|&a, &b| members[a].0 == members[b].0) {
        if let [first, .., last] = *same {
            twice.push((first, last));
            same[1..].iter().for_each(|&at| is_gone[at] = true);
        }
    }
    if !twice.is_empty() {
        for (first, last) in twice {
            members[first].1 = std::mem::replace(&mut members[last].1, Value::Missing);
        }
        let mut is_gone = is_gone.into_iter();
        members.retain(|_| !is_gone.next().unwrap_or_default());
    }
    Ok(members)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cancel::Cancel;
    use crate::query::run::LIMITS;

    #[test]
    fn a_name_keeps_its_first_place_and_its_last_value() {
        for others in [0, 3, 40] {
            let names = ["b", "a", "b", "c", "a", "b"].map(str::to_owned);
            let others = (0..others).map(|at| format!("other {at}"));
            let names = names.into_iter().chain(others.clone());
            let members = names
                .enumerate()
                .map(|(at, name)| (Cow::Owned(name), Value::Number(Number::count(at as u64))))
                .collect();
            let cancel = Cancel::new();
            let once = each_once(members, &Work::new(&cancel, &LIMITS)).expect("it is little work");
            let mut found = once.iter().map(|(name, value)| match value {
                Value::Number(number) => (name.to_string(), number.to_json()),
                _ => panic!("{name} has lost its value"),
            });
            let first = [("b", "5"), ("a", "4"), ("c", "3")];
            for (name, number) in first {
                let expected = (name.to_owned(), number.to_owned());
                assert_eq!(found.next(), Some(expected));
            }
            assert!(found.map(|(name, _)| name).eq(others));
        }
    }
}
