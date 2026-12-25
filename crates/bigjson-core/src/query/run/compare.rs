//! Calculating and comparing (Queries reference, sections 5 and 6), and `is`.
//!
//! What both sides have as JSON is compared by `cond`, so that a query and a condition never
//! disagree. Only made lists and objects are compared here.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::rc::Rc;

use super::eval::{Run, Scope};
use super::got::{Got, Held};
use super::read::{from_number, has_member, is_list, is_object, kids, members, number, text};
use super::work::{Res, Work};
use crate::cond::{self, Arithmetic, Kind, Number, Val};
use crate::kind::ValueKind;
use crate::query::tree::{Node, Test};
use crate::query::{Raw, Value};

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
        let is_so = match test {
            Test::Equal => equal(&left, &right, self.work),
            Test::NotEqual => equal(&left, &right, self.work).map(|is_equal| !is_equal),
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

/// A value that is no made list and no made object, as `cond` has it.
fn as_val<'v>(value: &'v Value<'_>, work: &Work<'_>) -> Res<Option<Val<'v>>> {
    Ok(Some(match value {
        Value::Missing => Val::Missing,
        Value::Null => Val::Null,
        Value::Boolean(value) => Val::Boolean(*value),
        Value::Number(number) => Val::Number(*number),
        Value::Text(text) => {
            work.read_beyond(text.len())?;
            Val::Text(Cow::Borrowed(text))
        }
        Value::Json(kind, raw) => {
            work.read_beyond(raw.bytes().len())?;
            Val::Json(*kind, raw.bytes())
        }
        Value::List(_) | Value::Object(_) => return Ok(None),
    }))
}

fn is_of_kind(value: &Value<'_>, kind: Kind, work: &Work<'_>) -> Res<bool> {
    if let Some(val) = as_val(value, work)? {
        let is_kind = cond::is_of_kind(&val, kind, work.watch());
        work.check()?;
        return Ok(is_kind);
    }
    // A made list or object is judged as `JSON.stringify` would write it.
    Ok(match (kind, value) {
        (Kind::Type(ValueKind::Array), _) => is_list(value),
        (Kind::Type(ValueKind::Object), _) => is_object(value),
        (Kind::Empty, Value::List(items)) => items.is_empty(),
        (Kind::Empty, Value::Object(members)) => {
            work.spend_each(members.len())?;
            members
                .iter()
                .all(|(_, value)| matches!(value, Value::Missing))
        }
        (Kind::Unique, Value::List(_)) => {
            let json = work.json(value)?.unwrap_or_default();
            work.read_beyond(json.len())?;
            let val = Val::Json(ValueKind::Array, json.as_bytes());
            let is_unique = cond::is_of_kind(&val, kind, work.watch());
            work.check()?;
            is_unique
        }
        _ => false,
    })
}

fn order(a: &Value<'_>, b: &Value<'_>, work: &Work<'_>) -> Res<Option<Ordering>> {
    let (Some(a), Some(b)) = (as_val(a, work)?, as_val(b, work)?) else {
        return Ok(None);
    };
    let watch = work.watch();
    let order = cond::order(&cond::read(a, watch), &cond::read(b, watch), watch);
    work.check()?;
    Ok(order)
}

/// Whether two values are equal by `==`.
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
    let same_kind = |is: fn(&Value<'_>) -> bool| is(a) && is(b);
    match (&**a, &**b) {
        (Value::Missing, Value::Missing) => return Ok(true),
        (Value::List(a), Value::List(b)) if Rc::ptr_eq(a, b) => return Ok(true),
        (Value::Object(a), Value::Object(b)) if Rc::ptr_eq(a, b) => return Ok(true),
        _ => {}
    }
    if let (Some(a), Some(b)) = (as_val(a, work)?, as_val(b, work)?) {
        let watch = work.watch();
        let is_equal = cond::equal(&cond::read(a, watch), &cond::read(b, watch), watch);
        work.check()?;
        return Ok(is_equal);
    }
    if same_kind(is_list) {
        let (a, b) = (items(a, work)?, items(b, work)?);
        if a.len() != b.len() {
            return Ok(false);
        }
        // The first items are compared first.
        open.extend(a.into_iter().zip(b).rev());
        return Ok(true);
    }
    if same_kind(is_object) {
        let (mut a, mut b) = (named(a, work)?, named(b, work)?);
        if a.len() != b.len() {
            return Ok(false);
        }
        a.sort_unstable_by(|(a, _), (b, _)| a.cmp(b));
        b.sort_unstable_by(|(a, _), (b, _)| a.cmp(b));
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
                work.spend(1)?;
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
