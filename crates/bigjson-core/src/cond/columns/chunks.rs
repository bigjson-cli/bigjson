//! Chunks for the tests: records, the columns of some of their fields made as an
//! index makes them, and what the full test says of each record.

use std::cell::RefCell;

use super::{ChunkColumns, Decided, field_path};
use crate::cancel::Cancel;
use crate::column::{Column, ColumnBuilder, RecordState, Records, Summary};
use crate::cond::{Condition, Content, Subject};
use crate::error::Error;
use crate::path::{FieldPath, FieldStep, PathStep};
use crate::scan::Picker;
use crate::truth::Truth;

/// What a [`ChunkColumns`] was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::cond) enum Asked {
    Summary(usize),
    Column(usize),
}

pub(in crate::cond) struct TestChunk {
    texts: Vec<Vec<u8>>,
    /// These were too large to read.
    unread: Vec<bool>,
    records: Records,
    /// The number of the first record.
    number: u64,
    /// Whether the columns know it.
    pub(in crate::cond) knows_number: bool,
    pub(in crate::cond) fields: Vec<FieldPath>,
    /// `None`: the index of the field does not have the chunk.
    pub(in crate::cond) columns: Vec<Option<(Summary, Column)>>,
    asked: RefCell<Vec<Asked>>,
    /// Set at the first question.
    pub(in crate::cond) stops: Option<Cancel>,
}

impl TestChunk {
    /// The record at each place of `unread` was not read.
    pub(in crate::cond) fn new(
        texts: Vec<Vec<u8>>,
        unread: &[usize],
        fields: Vec<FieldPath>,
    ) -> Self {
        let picked = |field: &FieldPath| -> Vec<_> {
            let step = |step: &FieldStep| match step {
                FieldStep::Key(name) => PathStep::Key(name.clone()),
                other => panic!("{other:?} is no name"),
            };
            field.0.iter().map(step).collect()
        };
        let paths: Vec<_> = fields.iter().map(picked).collect();
        let picker = Picker::new(&paths);
        let mut builders: Vec<_> = fields.iter().map(|_| ColumnBuilder::new()).collect();
        let mut records = Records::new(0);
        let (mut found, mut start) = (Vec::new(), 0);
        for (at, text) in texts.iter().enumerate() {
            let state = if unread.contains(&at) {
                RecordState::Unread
            } else if picker.pick(text, &mut found).is_ok() {
                RecordState::Valid
            } else {
                RecordState::Broken
            };
            records.add(start, text.len() as u64, state);
            start += text.len() as u64 + 1;
            for (field, builder) in builders.iter_mut().enumerate() {
                match state {
                    RecordState::Valid => {
                        let value =
                            found[field].map(|value| (value.kind, &text[value.span.range()]));
                        builder.add(value);
                    }
                    _ => builder.add_unknown(),
                }
            }
        }
        Self {
            unread: (0..texts.len()).map(|at| unread.contains(&at)).collect(),
            texts,
            records,
            number: 101,
            knows_number: true,
            fields,
            columns: builders.into_iter().map(|one| Some(one.finish())).collect(),
            asked: RefCell::default(),
            stops: None,
        }
    }

    /// Records from their texts, and fields separated by spaces.
    pub(in crate::cond) fn of(texts: &[&str], fields: &str) -> Self {
        let texts = texts.iter().map(|text| text.as_bytes().to_vec()).collect();
        let fields = fields.split(' ').map(field_path);
        Self::new(
            texts,
            &[],
            fields.map(|field| field.expect("a path")).collect(),
        )
    }

    /// Records with one field `x`, from the JSON of its values.
    pub(in crate::cond) fn of_values(values: &[&str]) -> Self {
        let texts: Vec<_> = values
            .iter()
            .map(|value| format!("{{\"x\":{value}}}"))
            .collect();
        Self::of(&texts.iter().map(|text| &text[..]).collect::<Vec<_>>(), "x")
    }

    /// Puts what was read from the bytes of each part in its place.
    pub(in crate::cond) fn read_again(&mut self) {
        let records = Records::read(0, &self.records.to_bytes());
        self.records = records.expect("they are sound");
        for (summary, column) in self.columns.iter_mut().flatten() {
            *summary = Summary::read(&summary.to_bytes()).expect("they are sound");
            let read = Column::read(self.records.len(), &column.to_bytes());
            *column = read.expect("they are sound");
        }
    }

    /// How many different values each field has.
    pub(in crate::cond) fn different_values(&self) -> Vec<usize> {
        let columns = self.columns.iter().flatten();
        columns.map(|(_, column)| column.texts().len()).collect()
    }

    pub(in crate::cond) fn len(&self) -> usize {
        self.texts.len()
    }

    /// What it was asked for since the last time.
    pub(in crate::cond) fn asked(&self) -> Vec<Asked> {
        self.asked.take()
    }

    /// The result of the full test of a record.
    pub(in crate::cond) fn truth(&self, condition: &Condition, at: usize) -> Truth {
        let text = &self.texts[at];
        let subject = Subject {
            content: if self.unread[at] {
                Content::TooLarge {
                    bytes: text.len() as u64,
                }
            } else {
                Content::Text(text)
            },
            number: Some(self.number + at as u64),
            key: None,
        };
        let tested = condition.test_within(&subject, &Cancel::new());
        tested.expect("nothing stops it").truth
    }

    /// What the columns say, when an index serves the condition.
    pub(in crate::cond) fn decide(&self, condition: &Condition) -> Option<Result<Decided, Error>> {
        let plan = condition.plan(&self.fields)?;
        Some(condition.on_columns(&plan, self, &Cancel::new()))
    }

    /// The first record for which the columns say what the full test does not.
    pub(in crate::cond) fn first_mistake(
        &self,
        condition: &Condition,
        decided: &Decided,
    ) -> Option<String> {
        let words = self.len().div_ceil(64);
        if (decided.matches.len(), decided.open.len()) != (words, words) {
            return Some("the sets have another size".to_owned());
        }
        let has = |bits: &[u64], at: usize| bits[at / 64] >> (at % 64) & 1 == 1;
        for at in 0..words * 64 {
            let (matches, open) = (has(&decided.matches, at), has(&decided.open, at));
            if at >= self.len() {
                if matches || open {
                    return Some(format!("record {at} does not exist"));
                }
                continue;
            }
            let truth = self.truth(condition, at);
            if matches && open || !open && matches != truth.is_true() {
                let text = String::from_utf8_lossy(&self.texts[at]);
                return Some(format!(
                    "record {at} is {truth:?}, matches: {matches}, open: {open}: {text}"
                ));
            }
        }
        None
    }
}

impl TestChunk {
    fn note(&self, asked: Asked) {
        if let Some(cancel) = &self.stops {
            cancel.cancel();
        }
        self.asked.borrow_mut().push(asked);
    }
}

impl ChunkColumns for TestChunk {
    fn records(&self) -> &Records {
        &self.records
    }

    fn first(&self) -> Option<u64> {
        self.knows_number.then_some(self.number)
    }

    fn summary(&self, field: usize) -> Result<Option<&Summary>, Error> {
        self.note(Asked::Summary(field));
        Ok(self.columns[field].as_ref().map(|(summary, _)| summary))
    }

    fn column(&self, field: usize) -> Result<Option<&Column>, Error> {
        self.note(Asked::Column(field));
        Ok(self.columns[field].as_ref().map(|(_, column)| column))
    }
}
