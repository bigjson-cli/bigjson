//! Answers the tests of a condition from the columns of one chunk.

use super::known::Question;
use super::plan::{Part, Reads, Served};
use super::sets::Sets;
use super::{ChunkColumns, Decided, Plan};
use crate::cancel::Cancel;
use crate::column::{Column, FIRST_TEXT, MISSING, Outcome, Records, TOO_LONG, UNKNOWN};
use crate::cond::eval::{Held, Known, test_known};
use crate::cond::fan::inside;
use crate::cond::outside::{Core, Outside};
use crate::cond::program::{Logic, Program, Test};
use crate::cond::value::Val;
use crate::cond::watch::Watch;
use crate::error::Error;
use crate::path::PathStep;

type Picker = <Core as Outside>::Picker;

pub(super) fn decide(
    program: &Program<Picker>,
    plan: &Plan,
    columns: &dyn ChunkColumns,
    cancel: &Cancel,
) -> Result<Decided, Error> {
    if plan.paths.len() != program.scope.paths.len() {
        return Err(Error::Fault);
    }
    let watch = Watch::new(cancel);
    let mut chunk = Chunk {
        paths: &program.scope.paths,
        served: &plan.paths,
        columns,
        records: columns.records(),
        cancel,
        watch: &watch,
        values: vec![Val::Missing; plan.paths.len()],
        held: Held::default(),
    };
    let sets = chunk.logic(&program.logic, &plan.logic)?;
    // What was left out because of the signal can have changed the result.
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    Ok(chunk.decided(&sets))
}

struct Chunk<'a> {
    /// Those of the program.
    paths: &'a [Vec<PathStep>],
    served: &'a [Option<Served>],
    columns: &'a dyn ChunkColumns,
    records: &'a Records,
    cancel: &'a Cancel,
    watch: &'a Watch<'a>,
    /// What each path of the program leads to in the record or the text that is being
    /// tested. Only those that the test reads are set.
    values: Vec<Val<'a>>,
    /// Stays empty, because the text of a record is not known here.
    held: Held<'a>,
}

impl<'a> Chunk<'a> {
    fn decided(&self, sets: &Sets) -> Decided {
        let count = self.records.len() as usize;
        let words = self.records.valid().iter().zip(self.records.broken());
        let words = words.enumerate().map(|(at, (valid, broken))| {
            let (yes, no) = (sets.can_be_true[at], sets.can_be_false[at]);
            let other = no | sets.can_be_unknown[at];
            // The last word has bits behind the last record.
            let exist = u64::MAX >> (64 - (count - at * 64).min(64));
            (yes & !other, yes & other | exist & !(valid | broken))
        });
        let (matches, open) = words.unzip();
        Decided { matches, open }
    }

    fn logic(&mut self, logic: &'a Logic<Picker>, part: &Part) -> Result<Sets, Error> {
        match (logic, part) {
            (Logic::Test(test), Part::Test(reads)) => self.test(test, reads),
            (Logic::Not(logic), Part::Not(part)) => Ok(self.logic(logic, part)?.negated()),
            (Logic::Rest(logic), Part::Rest(part)) => Ok(self.logic(logic, part)?.rest()),
            (Logic::All(logics), Part::All(parts)) => {
                self.join(logics, parts, Sets::and, Sets::is_all_false)
            }
            (Logic::Any(logics), Part::Any(parts)) => {
                self.join(logics, parts, Sets::or, Sets::is_all_true)
            }
            // The plan of another condition.
            _ => Err(Error::Fault),
        }
    }

    /// Joins the parts until the others change nothing any more.
    fn join(
        &mut self,
        logics: &'a [Logic<Picker>],
        parts: &[Part],
        join: fn(&Sets, &Sets) -> Sets,
        is_decided: fn(&Sets) -> bool,
    ) -> Result<Sets, Error> {
        if logics.len() != parts.len() {
            return Err(Error::Fault);
        }
        let mut pairs = logics.iter().zip(parts);
        let (logic, part) = pairs.next().ok_or(Error::Fault)?;
        let mut joined = self.logic(logic, part)?;
        for (logic, part) in pairs {
            if is_decided(&joined) {
                break;
            }
            joined = join(&joined, &self.logic(logic, part)?);
            joined.note(self.watch)?;
        }
        Ok(joined)
    }

    fn test(&mut self, test: &'a Test<Picker>, reads: &Reads) -> Result<Sets, Error> {
        let broken_is_unknown = test.uses.is_some_and(|uses| uses.path);
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let first = self.columns.first();
        if reads.record || reads.line && first.is_none() {
            return Ok(self.open(broken_is_unknown));
        }
        let mut answer = None;
        if let Some(question) = Question::of(&test.kind, self.served) {
            let summary = self.columns.summary(question.field)?;
            self.go_on()?;
            let summary = summary.filter(|summary| summary.is_for(self.records.len()));
            let Some(summary) = summary else {
                return Ok(self.open(broken_is_unknown));
            };
            answer = question.answer(summary);
            // A value that was not kept can be anything, and only the column says which
            // records have one.
            if let Some(result) = answer
                && !summary.too_long
            {
                return Ok(self.same(result, None));
            }
        }
        let mut columns = Vec::with_capacity(reads.fields.len());
        for &field in &reads.fields {
            let column = self.columns.column(field)?;
            self.go_on()?;
            match column {
                Some(column) if column.is_for(self.records.len()) => columns.push((field, column)),
                _ => return Ok(self.open(broken_is_unknown)),
            }
        }
        match columns[..] {
            [(_, column)] if !reads.line && !reads.bytes => {
                self.each_text(test, reads, column, answer)
            }
            [] if !reads.line && !reads.bytes => {
                let valid = self.is_true(test, true, 0, None)?;
                let broken = if broken_is_unknown {
                    None
                } else {
                    Some(self.is_true(test, false, 0, None)?)
                };
                Ok(self.same(valid, broken))
            }
            _ => self.each_record(test, reads, &columns, broken_is_unknown),
        }
    }

    /// Asked after each question to the columns, which can read a file.
    fn go_on(&self) -> Result<(), Error> {
        if self.cancel.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }

    /// Only the record itself can tell.
    fn open(&self, broken_is_unknown: bool) -> Sets {
        let valid = self.records.valid().to_vec();
        let nothing = vec![0; valid.len()];
        let broken = self.records.broken();
        if broken_is_unknown {
            Sets {
                can_be_true: valid.clone(),
                can_be_false: valid,
                can_be_unknown: broken.to_vec(),
            }
        } else {
            let read = valid
                .iter()
                .zip(broken)
                .map(|(valid, broken)| valid | broken);
            let read: Vec<_> = read.collect();
            Sets {
                can_be_true: read.clone(),
                can_be_false: read,
                can_be_unknown: nothing,
            }
        }
    }

    /// One result for all valid records, and one for all broken ones. `None` is
    /// unknown.
    fn same(&self, valid: bool, broken: Option<bool>) -> Sets {
        let nothing = vec![0; self.records.valid().len()];
        let mut sets = Sets {
            can_be_true: nothing.clone(),
            can_be_false: nothing.clone(),
            can_be_unknown: nothing,
        };
        let mut add = |result: Option<bool>, records: &[u64]| {
            let set = match result {
                Some(true) => &mut sets.can_be_true,
                Some(false) => &mut sets.can_be_false,
                None => &mut sets.can_be_unknown,
            };
            for (word, more) in set.iter_mut().zip(records) {
                *word |= more;
            }
        };
        add(Some(valid), self.records.valid());
        add(broken, self.records.broken());
        sets
    }

    /// Asks once for each different text. `answer` is the result for all values that
    /// were kept, when the summary knows it.
    fn each_text(
        &mut self,
        test: &'a Test<Picker>,
        reads: &Reads,
        column: &'a Column,
        answer: Option<bool>,
    ) -> Result<Sets, Error> {
        let texts = column.texts();
        let mut outcomes = vec![Outcome::Either; texts.len() + FIRST_TEXT];
        // Of UNKNOWN and TOO_LONG nothing is known.
        if let Some(result) = answer {
            outcomes[MISSING] = result.into();
            outcomes[FIRST_TEXT..].fill(result.into());
        } else {
            let result = |chunk: &mut Self, value: &Val<'a>| {
                chunk.set_values(reads, |_| value.clone());
                chunk.is_true(test, true, 0, None)
            };
            outcomes[MISSING] = result(self, &Val::Missing)?.into();
            for (outcome, text) in outcomes[FIRST_TEXT..].iter_mut().zip(texts) {
                *outcome = result(self, &json(text))?.into();
            }
        }
        let (mut can_be_true, mut can_be_false) = column.spread(&outcomes);
        // For a valid record the column cannot say "broken", unless it is damaged. It is
        // open then.
        for (at, valid) in self.records.valid().iter().enumerate() {
            can_be_true[at] &= valid;
            can_be_false[at] &= valid;
        }
        Ok(Sets {
            can_be_true,
            can_be_false,
            // The test reads a field.
            can_be_unknown: self.records.broken().to_vec(),
        })
    }

    /// Asks for each record, because the test reads more than one thing.
    fn each_record(
        &mut self,
        test: &'a Test<Picker>,
        reads: &Reads,
        columns: &[(usize, &'a Column)],
        broken_is_unknown: bool,
    ) -> Result<Sets, Error> {
        let mut sets = self.open(broken_is_unknown);
        let first = self.columns.first();
        let valid = self.records.valid();
        for (at, &bytes) in self.records.sizes().iter().enumerate() {
            let (word, bit) = (at / 64, 1 << (at % 64));
            let is_valid = valid[word] & bit != 0;
            if !is_valid && (broken_is_unknown || self.records.broken()[word] & bit == 0) {
                continue;
            }
            let numbers = columns.iter().map(|(_, column)| column.number(at));
            if is_valid && numbers.clone().any(|n| n == UNKNOWN || n == TOO_LONG) {
                continue;
            }
            if is_valid {
                self.set_values(reads, |field| {
                    let column = columns.iter().find(|(other, _)| *other == field);
                    let text = column.and_then(|(_, column)| {
                        let text = column.number(at).checked_sub(FIRST_TEXT)?;
                        Some(column.text(text))
                    });
                    text.map_or(Val::Missing, json)
                });
            }
            let number = first.map(|first| first.saturating_add(at as u64));
            let cleared = if self.is_true(test, is_valid, bytes, number)? {
                &mut sets.can_be_false
            } else {
                &mut sets.can_be_true
            };
            cleared[word] &= !bit;
        }
        Ok(sets)
    }

    /// Sets what the paths of a test lead to, from the values of their fields.
    fn set_values(&mut self, reads: &Reads, value: impl Fn(usize) -> Val<'a>) {
        for &path in &reads.paths {
            if let Some(served) = &self.served[path] {
                self.values[path] = inside::<Core>(value(served.field), &served.rest, self.watch);
            }
        }
    }

    /// The result of a test on a record of which everything that it reads is known.
    fn is_true(
        &self,
        test: &'a Test<Picker>,
        valid: bool,
        bytes: u64,
        number: Option<u64>,
    ) -> Result<bool, Error> {
        let known = Known {
            paths: self.paths,
            values: &self.values,
            valid,
            bytes,
            number,
            held: &self.held,
        };
        // It is only unknown when the signal was set.
        test_known::<Core>(test, &known, self.watch).ok_or(Error::Cancelled)
    }
}

/// A text of a column as a value. `read` lets in no text without a type.
fn json(text: &[u8]) -> Val<'_> {
    crate::column::kind_of(text).map_or(Val::Missing, |kind| Val::Json(kind, text))
}
