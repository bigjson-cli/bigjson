//! Runs a query on one record (Queries reference, sections 4 to 10 and 14).
//!
//! `places` finds the fields that the text names, and a [`Picker`] picks them out of each
//! record. `eval` works out the parts of the query, with `lists`, `keep`, `texts`, `calls`
//! and `compare` for what they do. `read` looks inside of values, `got` holds them, and `work`
//! counts what all of it costs.

mod calls;
mod compare;
mod eval;
mod got;
mod keep;
mod lists;
mod places;
mod read;
#[cfg(test)]
mod tests;
mod texts;
mod work;

use self::eval::Run;
use self::got::{Got, Held};
use self::places::{Places, plain_objects};
use self::read::{add_items, is_list};
use super::tree::{Condition, Does, Expr, LinkKind, Node, Tree};
use super::{Query, Value};
use crate::cancel::Cancel;
use crate::cond::{Pattern, Watch};
use crate::error::Error;
use crate::pass::Candidate;
use crate::scan::Picker;

pub(super) use self::got::parts_of;
pub(super) use self::work::{LIMITS, Limits, Res, Stop, Work};

/// How the run on a record has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ran {
    /// To its end.
    Done,
    /// The record is not one valid JSON value. `each` was not called.
    Broken,
    /// It was not read for its size, or a limit was reached. `each` may have been called.
    Failed,
}

/// Up to so many picked values are held on the stack.
const FEW: usize = 8;

/// What a query needs to run, made for its first record.
pub(super) struct Prepared {
    picker: Picker,
    places: Places,
    plain_objects: Vec<usize>,
}

impl Prepared {
    fn new(tree: &Tree, cancel: &Cancel) -> Res<Self> {
        for step in &tree.steps {
            match &step.does {
                Does::Filter(condition) => warm_up_condition(condition, cancel)?,
                Does::Map(function) | Does::FlatMap(function) => warm_up(&function.body, cancel)?,
            }
        }
        let places = Places::of(tree);
        Ok(Self {
            picker: Picker::new(&places.paths),
            places,
            plain_objects: plain_objects(tree),
        })
    }
}

/// The first search of a pattern costs more than the others. No record has to pay for it.
/// The largest pattern takes about a tenth of a second, so the signal is asked before each.
fn warm_up(node: &Node, cancel: &Cancel) -> Res<()> {
    match &node.expr {
        Expr::Matches(pattern, _) => search_once(pattern, cancel)?,
        Expr::Chain(_, links) => {
            for link in links {
                if let LinkKind::Keep(_, condition) = &link.kind {
                    warm_up_condition(condition, cancel)?;
                }
            }
        }
        _ => {}
    }
    let mut ended = Ok(());
    node.each_child(&mut |child| {
        if ended.is_ok() {
            ended = warm_up(child, cancel);
        }
    });
    ended
}

fn warm_up_condition(condition: &Condition, cancel: &Cancel) -> Res<()> {
    let mut patterns = condition.patterns.iter();
    patterns.try_for_each(|pattern| search_once(pattern, cancel))
}

fn search_once(pattern: &Pattern, cancel: &Cancel) -> Res<()> {
    if cancel.is_cancelled() {
        return Err(Stop::Cancelled);
    }
    pattern.search.is_match("", &Watch::new(cancel));
    Ok(())
}

impl Query {
    /// Runs the query on one record and gives each output to `each`, also one that is
    /// not there. Needs the stack of [`STACK_BYTES`](crate::cond::STACK_BYTES).
    ///
    /// A record whose values get larger than 64 MiB waits until no other one in this
    /// program is as large. It is then still that one while `each` is called.
    ///
    /// # Errors
    ///
    /// Those of `each`, and [`Error::Cancelled`] soon after `cancel` is set.
    pub fn run(
        &self,
        record: &Candidate<'_>,
        each: &mut dyn FnMut(&Value<'_>) -> Result<(), Error>,
        cancel: &Cancel,
    ) -> Result<Ran, Error> {
        let mut refused = None;
        let ran = self.run_with(&LIMITS, record, cancel, &mut |output, _| {
            each(output).map_err(|error| {
                refused = Some(error);
                Stop::Refused
            })
        });
        match refused {
            Some(error) => Err(error),
            None => ran,
        }
    }

    /// The same within other limits, for somebody who can end it, and who gets the work of
    /// the record too.
    pub(super) fn run_with(
        &self,
        limits: &Limits,
        record: &Candidate<'_>,
        cancel: &Cancel,
        each: &mut dyn FnMut(&Value<'_>, &Work<'_>) -> Res<()>,
    ) -> Result<Ran, Error> {
        let Some(text) = record.text else {
            return Ok(Ran::Failed);
        };
        let prepared = match self.prepared.get() {
            Some(prepared) => prepared,
            None => {
                // Several threads can come here at once. They share the work for the patterns,
                // and the rest is little.
                let made = Prepared::new(&self.tree, cancel).map_err(|_| Error::Cancelled)?;
                self.prepared.get_or_init(|| made)
            }
        };
        let paths = prepared.places.paths.len();
        let mut few = [None; FEW];
        let mut many;
        let found = if paths <= FEW {
            &mut few[..paths]
        } else {
            many = vec![None; paths];
            &mut many[..]
        };
        let work = Work::new(cancel, limits);
        let picked = prepared.picker.pick_within(text, found, cancel);
        if picked.ok_or(Error::Cancelled)?.is_err() {
            return Ok(Ran::Broken);
        }
        let run = Run {
            places: &prepared.places,
            plain_objects: &prepared.plain_objects,
            record,
            text,
            found,
            work: &work,
        };
        let ended = work
            .read(text.len())
            .and_then(|()| run.steps(&self.tree, each));
        match ended {
            Ok(()) => Ok(Ran::Done),
            Err(Stop::Failed) => Ok(Ran::Failed),
            // Who refuses says why himself.
            Err(Stop::Cancelled | Stop::Refused) => Err(Error::Cancelled),
        }
    }
}

/// A value on its way through the steps, with its levels and the step that it comes to.
struct Coming<'a> {
    step: usize,
    levels: usize,
    values: std::vec::IntoIter<Value<'a>>,
}

impl<'a> Run<'_, 'a> {
    /// Sends the record through all steps. Nothing here calls itself: there can be thousands
    /// of steps.
    fn steps(
        &self,
        tree: &'a Tree,
        each: &mut dyn FnMut(&Value<'_>, &Work<'_>) -> Res<()>,
    ) -> Res<()> {
        let record = match self.places.record {
            Some(path) => self.picked_value(path),
            // Nobody asks for it.
            None => Value::Missing,
        };
        // The lists that a `flatMap` has given. The last one is the innermost.
        let mut open: Vec<_> = self
            .value(tree, 0, Got::flat(record), each)?
            .into_iter()
            .collect();
        while let Some(coming) = open.last_mut() {
            let Some(value) = coming.values.next() else {
                open.pop();
                continue;
            };
            let got = Got::new(Held::Own(value), coming.levels);
            let step = coming.step;
            if let Some(more) = self.value(tree, step, got, each)? {
                open.push(more);
            }
        }
        Ok(())
    }

    /// Sends a value through the steps from one on, up to a `flatMap` that gives a list.
    fn value(
        &self,
        tree: &'a Tree,
        first: usize,
        mut got: Got<'_, 'a>,
        each: &mut dyn FnMut(&Value<'_>, &Work<'_>) -> Res<()>,
    ) -> Res<Option<Coming<'a>>> {
        for (at, step) in tree.steps.iter().enumerate().skip(first) {
            self.work.spend(1)?;
            let function = match &step.does {
                Does::Filter(condition) => {
                    let value = (!condition.is_of_record).then_some(&*got);
                    if !self.keeps(condition, value)? {
                        return Ok(None);
                    }
                    continue;
                }
                Does::Map(function) | Does::FlatMap(function) => function,
            };
            let result = self.call(function, None, &[(&*got, got.levels)])?;
            if matches!(step.does, Does::FlatMap(_)) && is_list(&result) {
                let levels = result.inside();
                let mut values = Vec::new();
                add_items(&mut values, result.held, self.work)?;
                return Ok(Some(Coming {
                    step: at + 1,
                    levels,
                    values: values.into_iter(),
                }));
            }
            let levels = result.levels;
            let value = result.into_value(self.work)?;
            got = Got::new(Held::Own(value), levels);
        }
        each(&got, self.work)?;
        Ok(None)
    }
}
