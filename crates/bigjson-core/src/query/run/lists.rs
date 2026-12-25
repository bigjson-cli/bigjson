//! The methods of lists, and what those of lists and of texts have in common (Queries
//! reference, section 8).

use std::ops::Range;

use super::compare::{equal, position};
use super::eval::{Run, Scope, is_nothing};
use super::got::Got;
use super::read::{add_items, count_items, each_item, is_list, is_true, item, text};
use super::texts;
use super::work::Res;
use crate::cond::Number;
use crate::query::Value;
use crate::query::tree::{Each, Function, Method, Node};

impl<'a> Run<'_, 'a> {
    /// `map`, `filter` and the other methods that ask a function about each item.
    #[inline(never)]
    pub(super) fn each<'e>(
        &self,
        got: Got<'e, 'a>,
        each: Each,
        function: &'a Function,
        names: Scope<'_, 'e, 'a>,
    ) -> Res<Got<'e, 'a>> {
        if !is_list(&got) {
            return Ok(Got::missing());
        }
        let (work, inside) = (self.work, got.inside());
        let mut made = Vec::new();
        let mut levels = 0;
        // Of `some`, `every` and `find`: the item that has decided.
        let mut decided = None;
        each_item(&got, work, &mut |at, item| {
            let at = Value::Number(Number::count(at as u64));
            let result = self.call(function, Some(names), &[(item, inside), (&at, 0)])?;
            match each {
                Each::Map => {
                    levels = levels.max(result.levels);
                    work.items(1)?;
                    made.push(result.into_value(work)?);
                }
                Each::FlatMap if is_list(&result) => {
                    levels = levels.max(result.inside());
                    add_items(&mut made, result.held, work)?;
                }
                Each::FlatMap => {
                    levels = levels.max(result.levels);
                    work.items(1)?;
                    made.push(result.into_value(work)?);
                }
                Each::Filter => {
                    if is_true(&result) {
                        levels = levels.max(Got::borrowed(item, inside).levels);
                        work.items(1)?;
                        made.push(work.copy(item)?);
                    }
                }
                Each::Some | Each::Every | Each::Find => {
                    if is_true(&result) != (each == Each::Every) {
                        let item = if each == Each::Find {
                            item
                        } else {
                            &Value::Null
                        };
                        decided = Some(work.copy(item)?);
                        return Ok(false);
                    }
                }
            }
            Ok(true)
        })?;
        Ok(match each {
            Each::Map | Each::FlatMap | Each::Filter => self.made_list(made, levels)?,
            Each::Some => Got::boolean(decided.is_some()),
            Each::Every => Got::boolean(decided.is_none()),
            Each::Find => match decided {
                Some(item) => Got::new(super::got::Held::Own(item), inside),
                None => Got::missing(),
            },
        })
    }

    #[inline(never)]
    pub(super) fn reduce<'e>(
        &self,
        got: Got<'e, 'a>,
        function: &'a Function,
        start: Option<&'a Node>,
        names: Scope<'_, 'e, 'a>,
    ) -> Res<Got<'e, 'a>> {
        if !is_list(&got) {
            return Ok(Got::missing());
        }
        let (work, inside) = (self.work, got.inside());
        let mut result = match start {
            Some(start) => {
                let start = self.node(start, names)?;
                let levels = start.levels;
                Some((start.into_value(work)?, levels))
            }
            None => None,
        };
        each_item(&got, work, &mut |at, item| {
            let next = match &result {
                None => Got::borrowed(item, inside),
                Some((before, levels)) => {
                    let at = Value::Number(Number::count(at as u64));
                    let values = [(before, *levels), (item, inside), (&at, 0)];
                    // What it gives can borrow from these.
                    let next = self.call(function, Some(names), &values)?;
                    let levels = next.levels;
                    result = Some((next.into_value(work)?, levels));
                    return Ok(true);
                }
            };
            let levels = next.levels;
            result = Some((next.into_value(work)?, levels));
            Ok(true)
        })?;
        Ok(match result {
            Some((value, levels)) => Got::new(super::got::Held::Own(value), levels),
            None => Got::missing(),
        })
    }

    #[inline(never)]
    pub(super) fn method<'e>(
        &self,
        got: Got<'e, 'a>,
        method: Method,
        arguments: &'a [Node],
        names: Scope<'_, 'e, 'a>,
    ) -> Res<Got<'e, 'a>> {
        // All arguments are worked out, also when nothing fits.
        let mut values = Vec::with_capacity(arguments.len());
        for argument in arguments {
            values.push(self.node(argument, names)?);
        }
        if !is_list(&got) {
            let value = match text(&got, self.work)? {
                Some(text) => texts::method(text, method, &values, self.work)?,
                None => Value::Missing,
            };
            // The parts of a text are texts.
            return Ok(Got::new(super::got::Held::Own(value), 1));
        }
        match method {
            Method::At => self.item_from_an_end(got, &values),
            Method::Concat => self.concat(got, values),
            Method::Includes => self.includes(&got, &values[0]),
            Method::Join => self.join(&got, values.first()),
            Method::Slice => self.slice(&got, &values),
            _ => Ok(Got::missing()),
        }
    }

    fn item_from_an_end<'e>(&self, got: Got<'e, 'a>, values: &[Got<'e, 'a>]) -> Res<Got<'e, 'a>> {
        let Some(at) = position(&values[0], self.work)? else {
            return Ok(Got::missing());
        };
        let from_start = if at < 0 {
            let count = count_items(&got, self.work)?;
            usize::try_from(at.unsigned_abs())
                .ok()
                .and_then(|back| count.checked_sub(back))
        } else {
            usize::try_from(at).ok()
        };
        match from_start {
            Some(at) => item(got, at, self.work),
            None => Ok(Got::missing()),
        }
    }

    fn concat<'e>(&self, got: Got<'e, 'a>, values: Vec<Got<'e, 'a>>) -> Res<Got<'e, 'a>> {
        let mut levels = got.inside();
        let mut made = Vec::new();
        add_items(&mut made, got.held, self.work)?;
        for value in values {
            if is_list(&value) {
                levels = levels.max(value.inside());
                add_items(&mut made, value.held, self.work)?;
            } else {
                levels = levels.max(value.levels);
                self.work.items(1)?;
                made.push(value.into_value(self.work)?);
            }
        }
        self.made_list(made, levels)
    }

    fn includes<'e>(&self, list: &Value<'a>, wanted: &Value<'a>) -> Res<Got<'e, 'a>> {
        let mut is_there = false;
        each_item(list, self.work, &mut |_, item| {
            is_there = equal(item, wanted, self.work)?;
            Ok(!is_there)
        })?;
        Ok(Got::boolean(is_there))
    }

    fn join<'e>(&self, list: &Value<'a>, between: Option<&Got<'e, 'a>>) -> Res<Got<'e, 'a>> {
        let between = match between {
            Some(between) => text(between, self.work)?,
            None => Some(super::read::Text::Long(",")),
        };
        let Some(between) = between else {
            return Ok(Got::missing());
        };
        let mut made = String::new();
        each_item(list, self.work, &mut |at, item| {
            if at > 0 {
                self.work.text(between.len())?;
                made.push_str(&between);
            }
            if !is_nothing(item)
                && let Some(text) = self.as_text(item)?
            {
                self.work.text(text.len())?;
                made.push_str(&text);
            }
            Ok(true)
        })?;
        Ok(Got::flat(Value::Text(made.into())))
    }

    fn slice<'e>(&self, got: &Got<'e, 'a>, values: &[Got<'e, 'a>]) -> Res<Got<'e, 'a>> {
        let count = count_items(got, self.work)?;
        let Some(range) = range(count, values, self.work)? else {
            return Ok(Got::missing());
        };
        let mut made = Vec::new();
        if let Value::List(items) = &**got {
            let items = &items[range];
            self.work.spend_each(items.len())?;
            self.work.items(items.len())?;
            made.reserve_exact(items.len());
            for item in items {
                made.push(self.work.copy(item)?);
            }
        } else if !range.is_empty() {
            each_item(got, self.work, &mut |at, item| {
                if at >= range.start {
                    self.work.items(1)?;
                    made.push(item.clone());
                }
                Ok(at + 1 < range.end)
            })?;
        }
        self.made_list(made, got.inside())
    }
}

/// What `slice` takes of so many items or characters. `None` when an argument that is given
/// is no whole number.
pub(super) fn range(
    count: usize,
    values: &[Got<'_, '_>],
    work: &super::work::Work<'_>,
) -> Res<Option<Range<usize>>> {
    let mut ends = [0, count];
    for (end, value) in ends.iter_mut().zip(values) {
        let Some(at) = position(value, work)? else {
            return Ok(None);
        };
        let distance = usize::try_from(at.unsigned_abs()).unwrap_or(usize::MAX);
        *end = if at < 0 {
            count.saturating_sub(distance)
        } else {
            count.min(distance)
        };
    }
    let [from, to] = ends;
    Ok(Some(from..to.max(from)))
}
