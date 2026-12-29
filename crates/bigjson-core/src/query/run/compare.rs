//! Calculating and comparing (Queries reference, sections 5 and 6), and `is`.
//!
//! What both sides have as JSON is compared by `cond`, so that a query and a condition never
//! disagree. Only made lists and objects are compared here.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::rc::Rc;

use super::eval::{Run, Scope};
use super::got::{Got, Held};
use super::read::{
    from_number, has_member, is_true, kids, kind_of, members, number, sort_by_name, text,
};
use super::work::{Res, Work};
use crate::cond::{self, Arithmetic, Kind, Number, Val};
use crate::kind::ValueKind;
use crate::query::tree::{Expr, Node, Test};
use crate::query::{Raw, Value};
use crate::scan::text::is_space;

impl<'a> Run<'_, 'a> {
    #[inline(never)]
    pub(super) fn calculation<'e>(
        &self,
        first: &'a Node,
        others: &'a [(Arithmetic, Node)],
        names: Scope<'_, 'e, 'a>,
    ) -> Res<Got<'e, 'a>> {
        let mut result = self.node(first, names)?;
        for (operator, node) in others {
            let other = self.node(node, names)?;
            self.work.spend(1)?;
            result = Got::flat(self.calculate(result, *operator, &other)?);
        }
        Ok(result)
    }

    fn calculate(
        &self,
        left: Got<'_, 'a>,
        operator: Arithmetic,
        right: &Value<'a>,
    ) -> Res<Value<'a>> {
        if let Some(a) = number(&left, self.work)? {
            let b = number(right, self.work)?;
            return Ok(from_number(b.and_then(|b| a.calculate(operator, b))));
        }
        if operator != Arithmetic::Add {
            return Ok(Value::Missing);
        }
        let Some(right) = text(right, self.work)? else {
            return Ok(Value::Missing);
        };
        // A long sum of texts goes on in the memory of its first part.
        if let Held::Own(Value::Text(Cow::Owned(mut left))) = left.held {
            self.work.text(right.len())?;
            left.push_str(&right);
            return Ok(Value::Text(Cow::Owned(left)));
        }
        let Some(left) = text(&left, self.work)? else {
            return Ok(Value::Missing);
        };
        let length = left.len().saturating_add(right.len());
        self.work.text(length)?;
        let mut made = String::with_capacity(length);
        made.push_str(&left);
        made.push_str(&right);
        Ok(Value::Text(Cow::Owned(made)))
    }

    #[inline(never)]
    pub(super) fn test<'e>(
        &self,
        test: Test,
        sides: &'a [Node; 2],
        names: Scope<'_, 'e, 'a>,
    ) -> Res<Got<'e, 'a>> {
        let left = self.node(&sides[0], names)?;
        let right = self.node(&sides[1], names)?;
        let ordered =
            |fits: fn(Ordering) -> bool| Ok(order(&left, &right, self.work)?.is_some_and(fits));
        // What is not there equals nothing. Only the word `undefined` asks for it.
        let asks = sides
            .iter()
            .any(|side| matches!(side.expr, Expr::Undefined));
        let equals = || match (&*left, &*right) {
            (Value::Missing, _) | (_, Value::Missing) if !asks => Ok(false),
            (left, right) => equal(left, right, self.work),
        };
        let is_so = match test {
            Test::Equal => equals(),
            Test::NotEqual => equals().map(|is_equal| !is_equal),
            Test::Less => ordered(Ordering::is_lt),
            Test::LessOrEqual => ordered(Ordering::is_le),
            Test::Greater => ordered(Ordering::is_gt),
            Test::GreaterOrEqual => ordered(Ordering::is_ge),
            Test::In => match text(&left, self.work)? {
                Some(name) => has_member(&right, &name, self.work),
                None => Ok(false),
            },
        };
        Ok(Got::boolean(is_so?))
    }

    #[inline(never)]
    pub(super) fn is<'e>(
        &self,
        value: &'a Node,
        kind: Kind,
        names: Scope<'_, 'e, 'a>,
    ) -> Res<Got<'e, 'a>> {
        let value = self.node(value, names)?;
        Ok(Got::boolean(is_of_kind(&value, kind, self.work)?))
    }
}

/// A value that is no made list and no made object, as `cond` has it. All of it is counted as
/// read: `cond` counts only the pieces of a list, and no more than 4 MiB of a text.
fn as_val<'v>(value: &'v Value<'_>, work: &Work<'_>) -> Res<Option<Val<'v>>> {
    Ok(Some(match value {
        Value::Missing => Val::Missing,
        Value::Null | Value::Json(ValueKind::Null, _) => Val::Null,
        Value::Boolean(_) | Value::Json(ValueKind::Boolean, _) => Val::Boolean(is_true(value)),
        Value::Number(_) | Value::Json(ValueKind::Number, _) => {
            number(value, work)?.map_or(Val::Missing, Val::Number)
        }
        Value::Text(_) | Value::Json(ValueKind::String, _) => match text(value, work)? {
            Some(text) => {
                work.read_beyond(text.len())?;
                Val::Text(text.into_cow())
            }
            None => Val::Missing,
        },
        Value::Json(kind, raw) => {
            work.read(raw.bytes().len())?;
            Val::Json(*kind, raw.bytes())
        }
        Value::List(_) | Value::Object(_) => return Ok(None),
    }))
}

fn is_of_kind(value: &Value<'_>, kind: Kind, work: &Work<'_>) -> Res<bool> {
    let known = kind_of(value);
    // What a value is not is known without reading it.
    let needed = match kind {
        Kind::Type(kind) => return Ok(known == Some(kind)),
        Kind::Empty => return is_empty_kind(value, work),
        Kind::Integer => ValueKind::Number,
        Kind::Unique => ValueKind::Array,
        Kind::Format(_) | Kind::Json => ValueKind::String,
    };
    if known != Some(needed) {
        return Ok(false);
    }
    let made;
    let val = match as_val(value, work)? {
        Some(val) => val,
        // A made list is judged as `JSON.stringify` would write it.
        None => {
            made = work.json(value)?.unwrap_or_default();
            work.read(made.len())?;
            Val::Json(ValueKind::Array, made.as_bytes())
        }
    };
    if let Val::Json(_, json) = &val {
        // Each item is remembered. Counted before, so that there are fewer of them.
        for item in kids(json, work) {
            item?;
        }
    }
    let is_kind = cond::is_of_kind(&val, kind, work.watch());
    // It says anything when there is no work left.
    work.check()?;
    Ok(is_kind)
}

/// Whether a value is an empty text, list or object. One of JSON is not read beyond its first
/// sign: its first item can be all of it.
fn is_empty_kind(value: &Value<'_>, work: &Work<'_>) -> Res<bool> {
    Ok(match value {
        Value::Text(text) => text.is_empty(),
        Value::Json(ValueKind::String, raw) => raw.bytes().len() == 2,
        Value::Json(ValueKind::Array | ValueKind::Object, raw) => {
            let inside = &raw.bytes()[1..];
            let blanks = inside.iter().take_while(|&&byte| is_space(byte)).count();
            work.read(blanks)?;
            matches!(inside.get(blanks), Some(b']' | b'}'))
        }
        Value::List(items) => items.is_empty(),
        // As `JSON.stringify` would write it.
        Value::Object(members) => {
            work.spend_each(members.len())?;
            let mut members = members.iter();
            members.all(|(_, value)| matches!(value, Value::Missing))
        }
        _ => false,
    })
}

fn order(a: &Value<'_>, b: &Value<'_>, work: &Work<'_>) -> Res<Option<Ordering>> {
    match (kind_of(a), kind_of(b)) {
        (Some(ValueKind::Number), Some(ValueKind::Number))
        | (Some(ValueKind::String), Some(ValueKind::String)) => {}
        _ => return Ok(None),
    }
    let (Some(a), Some(b)) = (as_val(a, work)?, as_val(b, work)?) else {
        return Ok(None);
    };
    let order = cond::order(&a, &b, work.watch());
    work.check()?;
    Ok(order)
}

/// Whether two values are equal by `==`, but for two that are not there: these are equal here,
/// as they are inside of lists and objects and for `includes`.
pub(super) fn equal<'a>(a: &Value<'a>, b: &Value<'a>, work: &Work<'_>) -> Res<bool> {
    // Made values can be a thousand levels deep, and JSON inside of them more, so nothing
    // here calls itself.
    let mut open = Vec::new();
    if !equal_so_far(&Held::Ref(a), &Held::Ref(b), &mut open, work)? {
        return Ok(false);
    }
    while let Some((a, b)) = open.pop() {
        work.spend(1)?;
        if !equal_so_far(&a, &b, &mut open, work)? {
            return Ok(false);
        }
    }
    Ok(true)
}

type Pairs<'v, 'a> = Vec<(Held<'v, 'a>, Held<'v, 'a>)>;

/// `false` when two values are not equal. Otherwise they are when all pairs that are added to
/// `open` are.
fn equal_so_far<'v, 'a>(
    a: &Held<'v, 'a>,
    b: &Held<'v, 'a>,
    open: &mut Pairs<'v, 'a>,
    work: &Work<'_>,
) -> Res<bool> {
    let kind = kind_of(a);
    if kind != kind_of(b) {
        return Ok(false);
    }
    match (&**a, &**b) {
        (Value::Missing, Value::Missing) => return Ok(true),
        (Value::List(a), Value::List(b)) if Rc::ptr_eq(a, b) => return Ok(true),
        (Value::Object(a), Value::Object(b)) if Rc::ptr_eq(a, b) => return Ok(true),
        _ => {}
    }
    if let (Some(a), Some(b)) = (as_val(a, work)?, as_val(b, work)?) {
        let is_equal = cond::equal(&a, &b, work.watch());
        work.check()?;
        return Ok(is_equal);
    }
    if kind == Some(ValueKind::Array) {
        let (a, b) = (items(a, work)?, items(b, work)?);
        if a.len() != b.len() {
            return Ok(false);
        }
        // The first items are compared first.
        open.extend(a.into_iter().zip(b).rev());
        return Ok(true);
    }
    if kind == Some(ValueKind::Object) {
        let (mut a, mut b) = (named(a, work)?, named(b, work)?);
        if a.len() != b.len() {
            return Ok(false);
        }
        sort_by_name(&mut a, work)?;
        sort_by_name(&mut b, work)?;
        for ((name, a), (other, b)) in a.into_iter().zip(b) {
            if name != other {
                return Ok(false);
            }
            open.push((a, b));
        }
        return Ok(true);
    }
    Ok(false)
}

fn items<'v, 'a>(list: &Held<'v, 'a>, work: &Work<'_>) -> Res<Vec<Held<'v, 'a>>> {
    match list {
        Held::Ref(Value::List(items)) => {
            work.spend_each(items.len())?;
            work.items(items.len())?;
            Ok(items.iter().map(Held::Ref).collect())
        }
        // What is owned here is JSON.
        list => {
            let Value::Json(_, raw) = &**list else {
                return Ok(Vec::new());
            };
            let mut items = Vec::new();
            for child in kids(raw.bytes(), work) {
                let child = child?;
                work.items(1)?;
                items.push(part(raw, child.value));
            }
            Ok(items)
        }
    }
}

fn part<'v, 'a>(raw: &Raw<'a>, value: crate::scan::Value) -> Held<'v, 'a> {
    Held::Own(Value::Json(value.kind, raw.part(value.span)))
}

type Named<'v, 'a> = Vec<(Cow<'v, str>, Held<'v, 'a>)>;

fn named<'v, 'a>(object: &Held<'v, 'a>, work: &Work<'_>) -> Res<Named<'v, 'a>> {
    if let Held::Ref(Value::Object(members)) = object {
        work.spend_each(members.len())?;
        work.items(members.len())?;
        let members = members.iter();
        let members = members.map(|(name, value)| (Cow::Borrowed(name.as_ref()), Held::Ref(value)));
        return Ok(members.collect());
    }
    let members = members(object, work)?.unwrap_or_default().into_iter();
    Ok(members
        .map(|(name, value)| (name, Held::Own(value)))
        .collect())
}

/// `Number.position` for a number that has to be there and whole.
pub(super) fn position(value: &Value<'_>, work: &Work<'_>) -> Res<Option<i64>> {
    Ok(number(value, work)?.and_then(Number::position))
}
