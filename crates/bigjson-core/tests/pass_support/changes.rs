//! Pending changes for the tests of the pass: a map of texts, which needs no list of changes.
//! And a model that says what a view has to show of them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use proptest::prelude::*;

use super::base::cancel::Cancel;
use super::base::container::{Chunk, Container, Direction, End, Place, Query, Record};
use super::base::error::Error;
use super::base::overlay::{Current, Differs, Inserted, Laid, Look, Mark, Marks, Now, Splice};
use super::base::pass::{Candidate, Count, Filtered, News, Notes, RecordTest, Verdict};
use super::base::record::RecordId;
use super::base::scan::{decode_string, validate};
use super::base::span::Span;

/// What is pending for a record of the file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edit {
    pub text: Option<Arc<[u8]>>,
    pub name: Option<String>,
    pub is_deleted: bool,
}

/// All that is pending at one moment, by the start of each record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub edits: BTreeMap<u64, Edit>,
    pub new: Vec<Inserted>,
}

#[derive(Clone, Debug)]
pub enum Act {
    Set(usize, Vec<u8>),
    Rename(usize, String),
    Delete(usize),
    /// Takes the mark away.
    Restore(usize),
    /// Drops all that is pending for a record.
    Revert(usize),
    /// Behind this record, or before all.
    Insert(Option<usize>, Vec<u8>),
    /// A new record gets another text.
    SetNew(usize, Vec<u8>),
    DropNew(usize),
}

/// A step, as a view is told of it.
#[derive(Clone)]
pub struct Change {
    pub laid: Arc<dyn Laid>,
    pub differs: Arc<dyn Differs>,
    pub rev: u64,
}

/// The records that were asked for, each with the `rev` of the moment.
pub type Asked = Arc<Mutex<Vec<(u64, u64)>>>;

/// A container and what is pending in it.
pub struct World {
    pub container: Arc<dyn Container>,
    /// Where each record starts.
    pub starts: Arc<Vec<u64>>,
    pub state: State,
    pub rev: u64,
    /// Records that each step names as well, although they are what they were.
    pub named_too: Vec<u64>,
    pub asked: Asked,
    sequence: u64,
}

pub fn all_records(container: &dyn Container) -> Vec<Record> {
    let mut records: Vec<Record> = Vec::new();
    loop {
        let last = records.last().map(|record| record.start);
        let query = Query {
            from: last.map_or(Place::Offset(0), Place::Record),
            direction: Direction::Forward,
            count: 1_000,
            inclusive: last.is_none(),
        };
        let found = container.records(&query, &Cancel::new()).expect("it reads");
        records.extend(found.records);
        if found.end != End::More {
            return records;
        }
    }
}

impl World {
    pub fn new(container: &Arc<dyn Container>) -> Self {
        let mut world = Self {
            container: Arc::clone(container),
            starts: Arc::default(),
            state: State::default(),
            rev: 0,
            named_too: Vec::new(),
            asked: Arc::default(),
            sequence: 0,
        };
        world.look_again();
        world
    }

    /// After the file has grown.
    pub fn look_again(&mut self) {
        let records = all_records(&*self.container);
        self.starts = Arc::new(records.iter().map(|record| record.start).collect());
    }

    fn edit(&mut self, record: usize) -> &mut Edit {
        self.state.edits.entry(self.starts[record]).or_default()
    }

    pub fn act(&mut self, acts: impl IntoIterator<Item = Act>) -> Change {
        let before = self.state.clone();
        for act in acts {
            match act {
                Act::Set(at, text) => self.edit(at).text = Some(text.into()),
                Act::Rename(at, name) => self.edit(at).name = Some(name),
                Act::Delete(at) => self.edit(at).is_deleted = true,
                Act::Restore(at) => self.edit(at).is_deleted = false,
                Act::Revert(at) => {
                    self.state.edits.remove(&self.starts[at]);
                }
                Act::Insert(after, text) => {
                    self.sequence += 1;
                    let after = after.map(|at| self.starts[at]);
                    let id = RecordId::Inserted {
                        after,
                        sequence: self.sequence,
                    };
                    // `None` is less than every offset.
                    let behind = self.state.new.partition_point(|new| new.after <= after);
                    let text = text.into();
                    self.state.new.insert(behind, Inserted { id, after, text });
                }
                Act::SetNew(at, text) => self.state.new[at].text = text.into(),
                Act::DropNew(at) => {
                    self.state.new.remove(at);
                }
            }
        }
        self.state.edits.retain(|_, edit| *edit != Edit::default());
        self.step_from(&before)
    }

    /// Undo, redo, discard.
    pub fn go_to(&mut self, state: State) -> Change {
        let before = std::mem::replace(&mut self.state, state);
        self.step_from(&before)
    }

    fn step_from(&mut self, before: &State) -> Change {
        self.rev += 1;
        let edits = &self.state.edits;
        let all = before.edits.keys().chain(edits.keys());
        let changed = all.filter(|start| before.edits.get(start) != edits.get(start));
        let named: BTreeSet<u64> = changed.chain(&self.named_too).copied().collect();
        Change {
            laid: self.laid(),
            differs: Arc::new(Between {
                starts: Arc::clone(&self.starts),
                named,
            }),
            rev: self.rev,
        }
    }

    pub fn laid(&self) -> Arc<dyn Laid> {
        Arc::new(Over {
            container: Arc::clone(&self.container),
            starts: Arc::clone(&self.starts),
            state: self.state.clone(),
            rev: self.rev,
            asked: Arc::clone(&self.asked),
        })
    }

    /// The records of the file whose text was asked for since the last time.
    pub fn take_asked(&self) -> Vec<(u64, u64)> {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        let mut asked = std::mem::take(&mut *asked);
        asked.sort_unstable();
        asked
    }
}

/// The bits of some records of a chunk, all of which start in it.
fn bits<'a>(
    starts: &[u64],
    chunk: &Chunk,
    wanted: impl Iterator<Item = &'a u64>,
) -> Option<Vec<u64>> {
    let first = starts.partition_point(|&start| start < chunk.span.start);
    let mut words = Vec::new();
    for start in wanted {
        let position = starts.partition_point(|other| other < start) - first;
        if words.len() <= position / 64 {
            words.resize(position / 64 + 1, 0);
        }
        words[position / 64] |= 1 << (position % 64);
    }
    (!words.is_empty()).then_some(words)
}

struct Over {
    container: Arc<dyn Container>,
    starts: Arc<Vec<u64>>,
    state: State,
    rev: u64,
    asked: Asked,
}

impl Laid for Over {
    fn is_empty(&self) -> bool {
        self.state == State::default()
    }

    fn marks(&self, chunk: &Chunk, _: &Cancel) -> Result<Option<Arc<Marks>>, Error> {
        let edits = || self.state.edits.range(chunk.span.start..chunk.span.end);
        let deleted = edits().filter(|(_, edit)| edit.is_deleted);
        let deleted = bits(&self.starts, chunk, deleted.map(|(start, _)| start));
        let touched = bits(&self.starts, chunk, edits().map(|(start, _)| start));
        Ok(touched.map(|touched| {
            Arc::new(Marks {
                touched,
                deleted: deleted.unwrap_or_default(),
            })
        }))
    }

    fn now(&self, record: &Record, _: Look, _: &Cancel) -> Result<Option<Now>, Error> {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.push((self.rev, record.start));
        let Some(edit) = self.state.edits.get(&record.start) else {
            return Ok(None);
        };
        let span = record.text().expect("it has an end");
        let splice = edit.text.iter().map(|text| Splice {
            span,
            text: Arc::clone(text),
        });
        Ok(Some(Now {
            mark: if edit.is_deleted {
                Mark::Deleted
            } else {
                Mark::Edited
            },
            text: Current::new(self.container.bytes(), span, splice.collect()),
            key: edit.name.clone(),
            changed: vec![Vec::new()],
        }))
    }

    fn inserted(&self, _cancel: &Cancel) -> Result<&[Inserted], Error> {
        Ok(&self.state.new)
    }

    fn deleted(&self) -> u64 {
        let edits = self.state.edits.values();
        edits.filter(|edit| edit.is_deleted).count() as u64
    }
}

struct Between {
    starts: Arc<Vec<u64>>,
    named: BTreeSet<u64>,
}

impl Differs for Between {
    fn in_chunk(&self, chunk: &Chunk, _: &Cancel) -> Result<Option<Arc<Vec<u64>>>, Error> {
        let named = self.named.range(chunk.span.start..chunk.span.end);
        Ok(bits(&self.starts, chunk, named).map(Arc::new))
    }
}

/// The same view after a change.
pub fn follow(filtered: &Filtered, change: &Change) -> Filtered {
    follow_with(filtered, change, false, Arc::new(|| ()))
}

pub fn follow_with(filtered: &Filtered, change: &Change, is_settled: bool, news: News) -> Filtered {
    let (laid, differs) = (Arc::clone(&change.laid), Arc::clone(&change.differs));
    filtered.after_change(laid, differs, change.rev, is_settled, news)
}

// ------------------------------------------------------------------ the model

/// What a view of the records as they look now has to say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub total: u64,
    pub matched: u64,
    pub broken: u64,
    /// Where the matches lie.
    pub places: Vec<u64>,
    /// The records of the file that are on the screen, and whether each is only kept.
    pub listed: Vec<(u64, bool)>,
    /// The new ones.
    pub new: Vec<(RecordId, bool)>,
    /// Those of the file that count.
    pub counted: Vec<u64>,
}

/// What has matched since the filter was applied.
#[derive(Clone, Debug, Default)]
pub struct Once {
    pub file: BTreeSet<u64>,
    pub new: BTreeSet<String>,
}

impl World {
    /// Tests every record as it looks now, one after the other. `once` is what has matched
    /// before; what matches now is added to it.
    pub fn shown(&self, test: &dyn RecordTest, once: &mut Once) -> Shown {
        let mut shown = Shown::default();
        let ask = |candidate: &Candidate<'_>| {
            let verdict = test.test(candidate, &Cancel::new()).expect("it ends");
            verdict.truth.is_true()
        };
        self.in_file(&mut |start, candidate, is_deleted| {
            let is_match = ask(candidate);
            if is_match {
                once.file.insert(start);
            }
            shown.total += u64::from(!is_deleted);
            if is_match && !is_deleted {
                shown.matched += 1;
                let text = candidate.text.expect("it is small");
                shown.broken += u64::from(validate(text).is_err());
                shown.places.push(start);
                shown.counted.push(start);
            }
            if is_match || (once.file.contains(&start) && !is_deleted) {
                shown.listed.push((start, !is_match));
            }
        });
        for new in &self.state.new {
            let is_match = ask(&candidate_of(new));
            if is_match {
                once.new.insert(new.id.to_string());
                shown.matched += 1;
                shown.broken += u64::from(validate(&new.text).is_err());
                shown.places.push(new.after.unwrap_or(0));
            }
            shown.total += 1;
            if once.new.contains(&new.id.to_string()) {
                shown.new.push((new.id, !is_match));
            }
        }
        shown.places.sort_unstable();
        shown
    }

    /// The records of the file as they look now: where each starts, and whether it is marked
    /// deleted.
    fn in_file(&self, each: &mut dyn FnMut(u64, &Candidate<'_>, bool)) {
        let bytes = self.container.bytes();
        for (record, number) in all_records(&*self.container).iter().zip(1..) {
            let edit = self.state.edits.get(&record.start).cloned();
            let edit = edit.unwrap_or_default();
            let text = match &edit.text {
                Some(text) => text.to_vec(),
                None => bytes
                    .read_span(record.text().expect("it has an end"))
                    .expect("it reads"),
            };
            let key = record.key.map(|key| {
                let key = bytes.read_span(key).expect("it reads");
                decode_string(&key).into_owned()
            });
            let candidate = Candidate {
                text: Some(&text),
                bytes: text.len() as u64,
                number: Some(number),
                key: edit.name.as_deref().or(key.as_deref()),
            };
            each(record.start, &candidate, edit.is_deleted);
        }
    }

    /// How many records have each kind, asked one after the other: those that are not marked
    /// deleted, and the new ones. `of` gives the kinds of one record.
    pub fn kinds(&self, of: impl Fn(&Candidate<'_>) -> Vec<u32>) -> Vec<(u32, u64)> {
        let mut all: BTreeMap<u32, u64> = BTreeMap::new();
        let mut add = |kinds: Vec<u32>| {
            for kind in kinds {
                *all.entry(kind).or_default() += 1;
            }
        };
        self.in_file(&mut |_, candidate, is_deleted| {
            if !is_deleted {
                add(of(candidate));
            }
        });
        let new = self.state.new.iter();
        new.for_each(|new| add(of(&candidate_of(new))));
        all.into_iter().collect()
    }
}

fn candidate_of(new: &Inserted) -> Candidate<'_> {
    Candidate {
        text: Some(&new.text),
        bytes: new.text.len() as u64,
        number: None,
        key: None,
    }
}

/// A test that notes kinds, without any meaning: they hang on the text and the name.
pub struct Odd;

/// What [`Odd`] says of a record.
#[derive(Debug, Default)]
pub struct OfOdd {
    is_match: bool,
    pub kinds: Vec<u32>,
    pub is_untested: bool,
}

impl Odd {
    pub fn of(record: &Candidate<'_>) -> OfOdd {
        let text = record.text.expect("it is small");
        if Self.cannot_match(text) {
            return OfOdd::default();
        }
        let name = record.key.map_or(0, |key| 3 * key.len() + 1);
        let sum = text.iter().map(|&byte| usize::from(byte)).sum::<usize>() + name;
        let kinds = [40, 3, 17, 5, 29].into_iter().zip(0..);
        let kinds = kinds.filter(|(_, bit)| sum >> bit & 1 == 1);
        OfOdd {
            is_match: !sum.is_multiple_of(3),
            kinds: kinds.map(|(kind, _)| kind).collect(),
            is_untested: sum.is_multiple_of(7),
        }
    }

    /// The kinds that count.
    pub fn counted(record: &Candidate<'_>) -> Vec<u32> {
        let said = Self::of(record);
        if said.is_untested {
            Vec::new()
        } else {
            said.kinds
        }
    }
}

impl RecordTest for Odd {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        self.test_noting(record, cancel, &mut Notes::default())
    }

    fn test_noting(
        &self,
        record: &Candidate<'_>,
        cancel: &Cancel,
        notes: &mut Notes,
    ) -> Result<Verdict, Error> {
        let said = Self::of(record);
        for (kind, at) in said.kinds.into_iter().zip(0..) {
            // A signal can come when half of them are noted.
            if at == 2 && cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            notes.add_kind(kind);
        }
        if said.is_untested {
            notes.is_not_tested();
        }
        Ok(Verdict {
            truth: said.is_match.into(),
            valid: Some(true),
        })
    }

    fn cannot_match(&self, text: &[u8]) -> bool {
        text.len().is_multiple_of(5)
    }

    fn needs_number(&self) -> bool {
        false
    }
}

/// The count of a view that is done is that of the model.
#[track_caller]
pub fn assert_counts(count: &Count, shown: &Shown, extent: Span) {
    assert!(count.done);
    let found = (count.matched, count.checked, count.total, count.broken);
    let expected = (shown.matched, shown.total, Some(shown.total), shown.broken);
    assert_eq!(found, expected, "matched, checked, total, broken");
    // With few matches each is drawn where it is.
    let mut parts = vec![0_u64; count.density.len()];
    for place in &shown.places {
        let distance = place.saturating_sub(extent.start) * parts.len() as u64;
        let part = distance / extent.len().max(1);
        let last = parts.len() - 1;
        parts[last.min(part as usize)] += 1;
    }
    assert!(count.density == parts, "the marks are others");
}

// --------------------------------------------------------------- random steps

/// A step that knows nothing of the records: places are shares of what there is.
#[derive(Clone, Debug)]
pub struct Plan {
    acts: Vec<(u8, prop::sample::Index, Vec<u8>)>,
    /// 0 to 2: back to an earlier state; 3: drops everything; else: the acts.
    way: u8,
    back: prop::sample::Index,
    /// Whether the view is looked at before the next step.
    pub waits: bool,
}

pub fn plans(
    text: impl Strategy<Value = Vec<u8>> + 'static,
    steps: std::ops::Range<usize>,
) -> impl Strategy<Value = Vec<Plan>> {
    let index = any::<prop::sample::Index>;
    // Some steps change more than a pass reads one by one.
    let acts = prop::collection::vec((0..12_u8, index(), text), 1..12);
    let plan = (acts, 0..12_u8, index(), prop::bool::weighted(0.8));
    let plan = plan.prop_map(|(acts, way, back, waits)| Plan {
        acts,
        way,
        back,
        waits,
    });
    prop::collection::vec(plan, steps)
}

impl World {
    /// Does it, and says whether all changes were dropped.
    pub fn follow_plan(&mut self, plan: &Plan, earlier: &[State]) -> (Change, bool) {
        if plan.way < 3 && !earlier.is_empty() {
            let state = earlier[plan.back.index(earlier.len())].clone();
            return (self.go_to(state), false);
        }
        if plan.way == 3 {
            return (self.go_to(State::default()), true);
        }
        let records = self.starts.len();
        let mut new = self.state.new.len();
        let mut acts = Vec::new();
        for (kind, at, text) in &plan.acts {
            let is_object = self.container.kind() == super::base::kind::ContainerKind::Object;
            let text = text.clone();
            match kind {
                0..=3 if records > 0 => acts.push(Act::Set(at.index(records), text)),
                4 if records > 0 && is_object => {
                    let name = ["a", "b", "é"][text.len() % 3].to_owned();
                    acts.push(Act::Rename(at.index(records), name));
                }
                4 | 5 if records > 0 => acts.push(Act::Delete(at.index(records))),
                6 if records > 0 => acts.push(Act::Restore(at.index(records))),
                7 if records > 0 => acts.push(Act::Revert(at.index(records))),
                // A run of neighbours, as a bulk change makes them.
                8 if records > 0 => {
                    let first = at.index(records);
                    let run = first..records.min(first + 100);
                    acts.extend(run.map(|at| Act::Set(at, text.clone())));
                }
                9 if new > 0 => acts.push(Act::SetNew(at.index(new), text)),
                10 if new > 0 => {
                    new -= 1;
                    acts.push(Act::DropNew(at.index(new + 1)));
                }
                _ if !is_object => {
                    let after = at.index(records + 1).checked_sub(1);
                    new += 1;
                    acts.push(Act::Insert(after, text));
                }
                _ => {}
            }
        }
        (self.act(acts), false)
    }
}

/// Starts of what a search finds, asked in steps of `most`, in the order of the file.
pub fn in_steps(
    direction: Direction,
    mut next: impl FnMut() -> (Vec<(u64, bool)>, End),
) -> Vec<(u64, bool)> {
    let mut found: Vec<(u64, bool)> = Vec::new();
    loop {
        let (part, end) = next();
        match direction {
            Direction::Forward => found.extend(part),
            Direction::Backward => {
                found.splice(0..0, part);
            }
        }
        match end {
            End::End => return found,
            End::More => {}
            End::Pending => panic!("the pass is done"),
        }
    }
}
