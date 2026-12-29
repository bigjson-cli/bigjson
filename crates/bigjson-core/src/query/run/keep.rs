//! `filter`, `some`, `every` and `find`: which records and which items a condition keeps (Queries
//! reference, 6.2 to 6.4).
//!
//! `cond` tests them, so that a condition says the same here and in the filter bar. A value of
//! the file is handed to it as it is written, and a made one as its JSON.

use std::borrow::Cow;

use super::calls::as_calculated;
use super::eval::{Run, Scope};
use super::got::{Got, Held};
use super::read::{each_item, is_list};
use super::work::{Res, Work};
use crate::cond::inside::{self, follow};
use crate::cond::{Content, MetaField, Subject, Val};
use crate::kind::ValueKind;
use crate::query::Value;
use crate::query::tree::{Condition, Keep};

/// Up to so many values that a condition reads of the record are held on the stack.
const FEW: usize = 4;

impl<'a> Run<'_, 'a> {
    /// Whether the condition of a step keeps what the step gets. `None`: that is the record, and
    /// the condition looks at its text.
    pub(super) fn keeps(&self, condition: &'a Condition, value: Option<&Value<'a>>) -> Res<bool> {
        self.with_picked(condition, |found| {
            let watch = self.work.watch();
            let asked = condition.inner.on(self.subject(), found, &[], watch);
            self.reads_the_text(condition)?;
            let mut json = None;
            let is_kept = match value {
                None => asked.keeps_record(),
                Some(value) => asked.keeps(inside::Value {
                    value: &looked_at(value, &mut json, self.work)?,
                    position: None,
                    found: None,
                }),
            };
            // It says anything when there is no work left.
            self.work.check()?;
            Ok(is_kept)
        })
    }

    /// `filter`, `some`, `every` and `find` of a list.
    #[inline(never)]
    pub(super) fn keep<'e>(
        &self,
        got: Got<'e, 'a>,
        keep: Keep,
        condition: &'a Condition,
        names: Scope<'_, 'e, 'a>,
    ) -> Res<Got<'e, 'a>> {
        if !is_list(&got) {
            return Ok(Got::missing());
        }
        let (work, inside) = (self.work, got.inside());
        let mut kept = Vec::new();
        let mut levels = 0;
        // Of `some`, `every` and `find`: the item that has decided.
        let mut decided = None;
        let made = self.made_names(condition, names)?;
        let of_names = self.of_names(condition, names, &made)?;
        self.with_picked(condition, |found| {
            let asked = condition
                .inner
                .on(self.subject(), found, &of_names, work.watch());
            each_item(&got, work, &mut |at, item| {
                self.reads_the_text(condition)?;
                let mut json = None;
                let is_true = asked.keeps(inside::Value {
                    value: &looked_at(item, &mut json, work)?,
                    position: Some(at as u64),
                    found: None,
                });
                work.check()?;
                match keep {
                    Keep::Filter if is_true => {
                        levels = levels.max(Got::borrowed(item, inside).levels);
                        work.items(1)?;
                        kept.push(work.copy(item)?);
                    }
                    Keep::Filter => {}
                    Keep::Find if is_true => {
                        decided = Some(work.copy(item)?);
                        return Ok(false);
                    }
                    Keep::Some | Keep::Every if is_true != (keep == Keep::Every) => {
                        decided = Some(Value::Null);
                        return Ok(false);
                    }
                    _ => {}
                }
                Ok(true)
            })
        })?;
        Ok(match keep {
            Keep::Filter => self.made_list(kept, levels)?,
            Keep::Some => Got::boolean(decided.is_some()),
            Keep::Every => Got::boolean(decided.is_none()),
            Keep::Find => match decided {
                Some(item) => Got::new(Held::Own(item), inside),
                None => Got::missing(),
            },
        })
    }

    /// The record of the file, which is valid.
    fn subject(&self) -> Subject<'a> {
        Subject {
            content: Content::Text(self.text),
            number: self.record.number,
            key: self.record.key,
        }
    }

    /// Counts what a search in the text of the record reads beyond the part that `cond` counts.
    fn reads_the_text(&self, condition: &Condition) -> Res<()> {
        if condition.inner.meta().contains(&MetaField::Raw) {
            self.work.read_beyond(self.text.len())?;
        }
        Ok(())
    }

    /// Hands on what the picker has found for a condition.
    fn with_picked<T>(
        &self,
        condition: &Condition,
        run: impl FnOnce(&[Val<'a>]) -> Res<T>,
    ) -> Res<T> {
        let paths = &self.places.of_condition(condition).record[..];
        let value = |path: &usize| match self.picked(*path) {
            Some((kind, json)) => Val::Json(kind, json),
            None => Val::Missing,
        };
        self.work.spend_each(paths.len())?;
        let mut few = [const { Val::Missing }; FEW];
        if paths.len() > FEW {
            return run(&paths.iter().map(value).collect::<Vec<_>>());
        }
        for (place, path) in few.iter_mut().zip(paths) {
            *place = value(path);
        }
        run(&few[..paths.len()])
    }

    /// The JSON of the made lists and objects among the values of the names that a condition
    /// uses, each once, by the places of the names.
    fn made_names(
        &self,
        condition: &Condition,
        names: Scope<'_, '_, 'a>,
    ) -> Res<Vec<(usize, String)>> {
        let mut made: Vec<(usize, String)> = Vec::new();
        for (name, _) in condition.reads_of_names() {
            let value = names.get(name);
            if matches!(*value, Value::List(_) | Value::Object(_))
                && !made.iter().any(|(known, _)| *known == name)
            {
                made.push((name, self.work.json(&value)?.unwrap_or_default()));
            }
        }
        Ok(made)
    }

    /// What the paths lead to that begin at the names around a condition. `made` has the JSON
    /// of those that are made.
    fn of_names<'v>(
        &'v self,
        condition: &'v Condition,
        names: Scope<'_, 'v, 'a>,
        made: &'v [(usize, String)],
    ) -> Res<Vec<Val<'v>>> {
        let picked = &self.places.of_condition(condition).names;
        let mut values = Vec::with_capacity(picked.len());
        for ((name, steps), path) in condition.reads_of_names().zip(picked) {
            self.work.spend(1)?;
            if let Some(path) = path {
                let picked = self.picked(*path);
                values.push(picked.map_or(Val::Missing, |(kind, json)| Val::Json(kind, json)));
                continue;
            }
            let value = match made.iter().find(|(known, _)| *known == name) {
                Some((_, json)) => json_of(json),
                None => match names.get(name).held {
                    Held::Ref(value) => as_it_is(value, self.work)?,
                    // Only a value that is not there is not held by the name.
                    Held::Own(_) => Val::Missing,
                },
            };
            values.push(follow(value, steps, self.work.watch()));
            self.work.check()?;
        }
        Ok(values)
    }
}

/// The value that a condition looks at. `json` keeps that of a made list or object.
fn looked_at<'v>(
    value: &'v Value<'_>,
    json: &'v mut Option<String>,
    work: &Work<'_>,
) -> Res<Val<'v>> {
    if let Value::List(_) | Value::Object(_) = value {
        *json = work.json(value)?;
        return Ok(json.as_deref().map_or(Val::Missing, json_of));
    }
    as_it_is(value, work)
}

/// A list or an object that was written.
fn json_of(json: &str) -> Val<'_> {
    let kind = if json.starts_with('[') {
        ValueKind::Array
    } else {
        ValueKind::Object
    };
    Val::Json(kind, json.as_bytes())
}

/// A value that is no made list and no made object.
fn as_it_is<'v>(value: &'v Value<'_>, work: &Work<'_>) -> Res<Val<'v>> {
    Ok(match value {
        Value::Null => Val::Null,
        Value::Boolean(value) => Val::Boolean(*value),
        // As its JSON says it: a fraction that a double does not have is not written.
        Value::Number(number) => as_calculated(*number).map_or(Val::Missing, Val::Number),
        Value::Text(text) => {
            work.read_beyond(text.len())?;
            Val::Text(Cow::Borrowed(text))
        }
        Value::Json(kind, raw) => {
            work.read_beyond(raw.bytes().len())?;
            Val::Json(*kind, raw.bytes())
        }
        Value::Missing | Value::List(_) | Value::Object(_) => Val::Missing,
    })
}
