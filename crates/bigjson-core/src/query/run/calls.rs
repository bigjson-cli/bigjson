//! The functions of the language (Queries reference, section 9).

use std::borrow::Cow;
use std::rc::Rc;

use super::eval::{Run, Scope};
use super::got::Got;
use super::read::{
    self, Text, each_item, each_once, from_number, is_list, is_true, item, members, number, text,
};
use super::work::{Res, Stop, Work};
use crate::cond::{Arithmetic, Number};
use crate::formats::Format;
use crate::kind::ValueKind;
use crate::query::lexer::is_space;
use crate::query::tree::{Call, Node};
use crate::query::{Raw, Value};
use crate::scan::validate_within;

impl<'a> Run<'_, 'a> {
    #[inline(never)]
    pub(super) fn function<'e>(
        &self,
        call: Call,
        arguments: &'a [Node],
        names: Scope<'_, 'e, 'a>,
    ) -> Res<Got<'e, 'a>> {
        if matches!(call, Call::MathMin | Call::MathMax) {
            let mut numbers = Vec::with_capacity(arguments.len());
            for argument in arguments {
                numbers.push(number(&*self.node(argument, names)?, self.work)?);
            }
            return Ok(Got::flat(extreme(call == Call::MathMax, &numbers)));
        }
        let got = self.node(&arguments[0], names)?;
        self.call_with(call, got)
    }

    #[inline(never)]
    fn call_with<'e>(&self, call: Call, got: Got<'e, 'a>) -> Res<Got<'e, 'a>> {
        let work = self.work;
        Ok(match call {
            Call::Number => return to_number(got, work),
            Call::String => Got::flat(match self.as_text(&got)? {
                Some(text) => text.into_value(work)?,
                None => Value::Missing,
            }),
            Call::ArrayIsArray => Got::boolean(is_list(&got)),
            Call::JsonParse => Got::flat(parse(&got, work)?),
            Call::JsonStringify => Got::flat(match work.json(&got)? {
                Some(json) => Value::Text(Cow::Owned(json)),
                None => Value::Missing,
            }),
            Call::ObjectKeys | Call::ObjectValues | Call::ObjectEntries => {
                return self.of_object(call, &got);
            }
            Call::ObjectFromEntries => return from_entries(&got, work),
            Call::MathAbs => Got::flat(of_number(&got, work, |number| {
                if number.as_double() < 0.0 {
                    number.negative()
                } else {
                    as_calculated(number)
                }
            })?),
            Call::MathCeil => {
                Got::flat(of_number(&got, work, |number| rounded(number, f64::ceil))?)
            }
            Call::MathFloor => {
                Got::flat(of_number(&got, work, |number| rounded(number, f64::floor))?)
            }
            Call::MathRound => Got::flat(of_number(&got, work, |number| rounded(number, round))?),
            Call::MathTrunc => {
                Got::flat(of_number(&got, work, |number| rounded(number, f64::trunc))?)
            }
            // They take more than one.
            Call::MathMax | Call::MathMin => Got::missing(),
        })
    }

    fn of_object<'e>(&self, call: Call, got: &Got<'e, 'a>) -> Res<Got<'e, 'a>> {
        let work = self.work;
        let Some(members) = members(got, work)? else {
            return Ok(Got::missing());
        };
        let inside = got.inside();
        let mut made = Vec::with_capacity(members.len());
        for (name, value) in members {
            made.push(match call {
                Call::ObjectKeys => Value::Text(name),
                Call::ObjectValues => value,
                _ => {
                    // A list with two items.
                    work.spend(2)?;
                    work.items(3)?;
                    Value::List(Rc::new(vec![Value::Text(name), value]))
                }
            });
        }
        let levels = match call {
            Call::ObjectKeys => 0,
            Call::ObjectValues => inside,
            _ => inside + 1,
        };
        self.made_list(made, levels)
    }
}

/// A number as a calculation gives it: whole when its double is.
pub(super) fn as_calculated(number: Number) -> Option<Number> {
    number.calculate(Arithmetic::Add, Number::count(0))
}

fn of_number<'a>(
    value: &Value<'_>,
    work: &Work<'_>,
    change: impl FnOnce(Number) -> Option<Number>,
) -> Res<Value<'a>> {
    Ok(from_number(number(value, work)?.and_then(change)))
}

/// Whole numbers stay as they are, and exact.
fn rounded(number: Number, round: fn(f64) -> f64) -> Option<Number> {
    if number.is_whole() {
        as_calculated(number)
    } else {
        Number::calculated(round(number.as_double()))
    }
}

/// Up at a half, as JavaScript does. Adding a half first would be wrong for the double
/// below 0.5.
fn round(number: f64) -> f64 {
    let floor = number.floor();
    if number - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

/// `Math.min` or `Math.max`. Of several that are equal the first one counts.
fn extreme<'a>(is_max: bool, numbers: &[Option<Number>]) -> Value<'a> {
    let mut best: Option<Number> = None;
    for number in numbers {
        let Some(number) = *number else {
            return Value::Missing;
        };
        let is_better = best.is_none_or(|best| {
            let order = number.order(best);
            order.is_some_and(|order| if is_max { order.is_gt() } else { order.is_lt() })
        });
        if is_better {
            best = Some(number);
        }
    }
    from_number(best.and_then(as_calculated))
}

fn to_number<'e, 'a>(got: Got<'e, 'a>, work: &Work<'_>) -> Res<Got<'e, 'a>> {
    match &*got {
        Value::Number(_) | Value::Json(ValueKind::Number, _) => return Ok(got),
        Value::Boolean(_) | Value::Json(ValueKind::Boolean, _) => {
            let number = Number::count(u64::from(is_true(&got)));
            return Ok(Got::flat(Value::Number(number)));
        }
        _ => {}
    }
    let Some(text) = text(&got, work)? else {
        return Ok(Got::missing());
    };
    work.read(text.len())?;
    let text = text.trim_matches(is_space);
    if !Format::Numeric.matches(text) {
        return Ok(Got::missing());
    }
    // JSON has no such sign.
    let number = Number::written(text.strip_prefix('+').unwrap_or(text));
    Ok(Got::flat(from_number(Some(number))))
}

fn parse<'a>(value: &Value<'a>, work: &Work<'_>) -> Res<Value<'a>> {
    let Some(text) = text(value, work)? else {
        return Ok(Value::Missing);
    };
    work.read(text.len())?;
    let found = validate_within(text.as_bytes(), Some(work.cancel())).ok_or(Stop::Cancelled)?;
    let Ok(found) = found else {
        return Ok(Value::Missing);
    };
    let json = match text {
        Text::Long(text) => Raw::Record(&text.as_bytes()[found.span.range()]),
        text => {
            work.text(text.len())?;
            Raw::Parsed(Rc::from(&*text), found.span)
        }
    };
    Ok(Value::Json(found.kind, json))
}

fn from_entries<'e, 'a>(got: &Got<'e, 'a>, work: &Work<'_>) -> Res<Got<'e, 'a>> {
    if !is_list(got) {
        return Ok(Got::missing());
    }
    let inside = got.inside();
    let mut made = Vec::new();
    let mut is_right = true;
    each_item(got, work, &mut |_, entry| {
        is_right = false;
        if !is_list(entry) {
            return Ok(false);
        }
        let entry = Got::borrowed(entry, inside);
        let name = item(entry.clone(), 0, work)?;
        let Some(name) = text(&name, work)? else {
            return Ok(false);
        };
        let Value::Text(name) = read::Text::into_value(name, work)? else {
            return Ok(false);
        };
        is_right = true;
        work.spend(1)?;
        work.items(2)?;
        made.push((name, item(entry, 1, work)?.into_value(work)?));
        Ok(true)
    })?;
    if !is_right {
        return Ok(Got::missing());
    }
    let made = Value::Object(Rc::new(each_once(made, work)?));
    Got::made(made, inside.saturating_sub(1), work)
}
