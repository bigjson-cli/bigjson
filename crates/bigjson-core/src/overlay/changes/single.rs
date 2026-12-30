//! What one change of one record does to all that is pending.

use std::collections::BTreeSet;
use std::sync::Arc;

use sha2::{Digest, Sha256};

use crate::cancel::Cancel;
use crate::container::{Container, Direction, Place as At, Query, Record};
use crate::error::Error;
use crate::kind::{ContainerKind, FileKind};
use crate::limits::{
    CHANGE_TEXT_MAX_BYTES, CHANGE_TEXT_MAX_CHARS, DUPLICATE_MAX_BYTES, NESTED_INDEX_ABOVE_BYTES,
    SEEN_MAX_BYTES, TESTED_RECORD_MAX_BYTES,
};
use crate::overlay::changes::bulk::{Bulk, Stands};
use crate::overlay::changes::join::{
    Difference, Fate, Fresh, Gap, GapKey, Gone, Joined, List, Mapped, NAMES_MAX, Names, New, Part,
    Piece, Put, Side, Slot, SlotSwap, Sourced, State, Which, edited, joined, place_of, shown_in,
    which_at,
};
use crate::overlay::changes::read::{
    Level, Search, end_of, find, indent_of, line_lead, name_before, names, next_byte, nth_member,
    own_name, read, side_before, way_to,
};
use crate::overlay::changes::rests::is_gone;
use crate::overlay::changes::settle::{
    FixedAround, Of, Purpose, Settling, Swaps, behind, difference, seen_in, swap_of,
};
use crate::overlay::changes::{NewChange, Place, Refused};
use crate::overlay::text::{Act, Style, act, name_text, respaced};
use crate::overlay::{Current, Seen, Splice};
use crate::path::{ContainerPath, FieldPath, FieldStep, PathStep};
use crate::record::RecordId;
use crate::scan::{decode_string, validate};
use crate::source::ReadAt;
use crate::span::Span;

/// So many bytes before and behind a change are compared, too.
const SEEN_BESIDE_BYTES: u64 = 512;

/// A text that is in memory.
struct InMemory(Arc<[u8]>);

impl ReadAt for InMemory {
    fn size(&self) -> u64 {
        self.0.len() as u64
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let rest = usize::try_from(offset).ok().and_then(|at| self.0.get(at..));
        let rest = rest.unwrap_or_default();
        let count = rest.len().min(buffer.len());
        buffer[..count].copy_from_slice(&rest[..count]);
        Ok(count)
    }
}

impl Seen {
    /// The bytes of the file around a change, as they are now.
    pub(super) fn around(file: &dyn ReadAt, span: Span, cancel: &Cancel) -> Result<Self, Error> {
        let start = span.start.saturating_sub(SEEN_BESIDE_BYTES);
        let end = file.size().min(span.end.saturating_add(SEEN_BESIDE_BYTES));
        let span = Span::new(start, end.min(start + SEEN_MAX_BYTES).max(start));
        let hash = Sha256::digest(read(file, span, cancel)?).into();
        Ok(Self { span, hash })
    }

    /// Whether they are still the same.
    pub(super) fn check(&self, file: &dyn ReadAt, cancel: &Cancel) -> Result<(), Error> {
        let now: [u8; 32] = Sha256::digest(read(file, self.span, cancel)?).into();
        if now == self.hash {
            Ok(())
        } else {
            Err(Error::Changed)
        }
    }
}

/// Where a file of lines ends, at one moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Tail {
    /// The size of the file.
    pub size: u64,
    /// Where its last line starts, when that has no line end: it can still go on.
    pub start: Option<u64>,
}

impl Tail {
    pub fn of(
        file: &dyn Container,
        kind: FileKind,
        known: Option<Self>,
        cancel: &Cancel,
    ) -> Result<Self, Error> {
        let bytes = file.bytes();
        let size = bytes.size();
        if let Some(known) = known.filter(|known| known.size == size) {
            return Ok(known);
        }
        let mut last = [b'\n'];
        if kind == FileKind::Jsonl && size > file.extent().span.start {
            bytes.read_at(size - 1, &mut last)?;
        }
        let start = if last == [b'\n'] {
            None
        } else {
            let query = Query {
                from: At::Offset(size),
                direction: Direction::Backward,
                count: 1,
                inclusive: true,
            };
            let found = file.records(&query, cancel)?;
            found.records.last().map(|record| record.start)
        };
        Ok(Self { size, start })
    }

    /// The size of the file, when something that starts there needs its last line as it is.
    pub fn holds(&self, start: u64) -> Option<u64> {
        self.start.filter(|tail| *tail <= start).map(|_| self.size)
    }
}

/// A record that is changed.
#[derive(Clone, Debug)]
pub(super) enum Target {
    /// One of the file, with the place of its text.
    File {
        start: u64,
        key: Option<Span>,
        text: Span,
    },
    New {
        gap: GapKey,
        sequence: u64,
    },
}

/// The part of the file, or the new record, that a change depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Reach {
    pub span: Span,
    /// The number of the new record. `span` is then its place.
    pub new: Option<u64>,
}

impl Reach {
    /// Whether one of two changes can notice the other.
    pub fn meets(self, other: Self) -> bool {
        match (self.new, other.new) {
            (Some(one), Some(other)) => one == other,
            (None, None) => {
                self.span == other.span
                    || self.span.start < other.span.end && other.span.start < self.span.end
            }
            (Some(_), None) => other.has_inside(self.span.start),
            (None, Some(_)) => self.has_inside(other.span.start),
        }
    }

    fn has_inside(self, place: u64) -> bool {
        self.span.start < place && place < self.span.end
    }
}

/// A member that is renamed.
#[derive(Clone, Debug)]
pub(super) struct Member {
    pub object: Names,
    pub value: Names,
}

/// What a change does, so that it can be done again.
#[derive(Debug)]
pub(super) enum Does {
    Set {
        /// The way to the value when the change was made. It is only shown: the change stays
        /// with its value, wherever that is by now.
        path: Box<[PathStep]>,
        which: Names,
        /// As it is spaced in its place.
        text: Arc<[u8]>,
    },
    Rename {
        path: Box<[PathStep]>,
        /// `None`: the record itself, and no other one.
        which: Option<Member>,
        /// Only this member, and not all that have its name.
        is_one: bool,
        to: Box<str>,
    },
    Replace {
        text: Arc<[u8]>,
    },
    Insert {
        gap: Arc<Gap>,
        sequence: u64,
        text: Arc<[u8]>,
        is_copy: bool,
    },
    /// `None`: the record is a new one.
    Delete {
        gone: Option<Arc<Gone>>,
    },
    /// To all records of a set.
    Bulk(Arc<Bulk>),
}

/// A change in the list.
#[derive(Debug)]
pub(super) struct Change {
    pub seq: u64,
    pub at: Arc<Place>,
    pub list: List,
    /// `None` for one that makes a record, and for a bulk change.
    pub target: Option<Target>,
    /// `None` for a bulk change.
    pub record: Option<RecordId>,
    pub number: Option<u64>,
    pub reach: Reach,
    pub does: Does,
    /// For the list: the texts before and after, cut.
    pub before: Box<str>,
    pub after: Box<str>,
    /// The bytes around it when it was made.
    pub seen: Option<Seen>,
    /// A copy of a new record: the two share one text.
    pub is_text_shared: bool,
}

impl std::fmt::Debug for Place {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Place").field(&self.path).finish()
    }
}

impl Change {
    pub fn of_bulk(bulk: Arc<Bulk>) -> Self {
        Self {
            seq: bulk.seq,
            at: Arc::clone(&bulk.at),
            list: bulk.list,
            target: None,
            record: None,
            number: None,
            // Its records are told by its set.
            reach: Reach {
                span: Span::default(),
                new: None,
            },
            before: Box::default(),
            after: Box::default(),
            seen: None,
            is_text_shared: false,
            does: Does::Bulk(bulk),
        }
    }

    pub fn bulk(&self) -> Option<&Arc<Bulk>> {
        match &self.does {
            Does::Bulk(bulk) => Some(bulk),
            _ => None,
        }
    }

    /// The new record that it makes.
    pub fn makes(&self) -> Option<u64> {
        match self.does {
            Does::Insert { sequence, .. } => Some(sequence),
            _ => None,
        }
    }

    /// The new record that it changes.
    pub fn edits(&self) -> Option<u64> {
        match self.target {
            Some(Target::New { sequence, .. }) => Some(sequence),
            _ => None,
        }
    }
}

/// A change that was worked out.
pub(super) struct Made {
    pub change: Change,
    pub difference: Difference,
}

/// Works out changes on top of a state.
#[derive(Clone, Copy)]
pub(super) struct Maker<'a> {
    /// What the change becomes a part of.
    pub base: &'a State,
    /// The same, with all that bulk changes make of the part of the file that is looked at.
    pub state: &'a State,
    pub kind: FileKind,
    pub tail: Tail,
    /// The number of the change.
    pub seq: u64,
    /// The file as it is now. A container that was opened before it has grown reads an older
    /// and shorter one.
    pub file: &'a dyn ReadAt,
    pub cancel: &'a Cancel,
}

/// The new text of a change: as the user gave it, or as it was spaced when the change was
/// made.
#[derive(Clone, Copy)]
enum Input<'t> {
    /// All of a record, or a value with a line end.
    Typed(&'t str),
    /// A value on one line keeps its spacing.
    OneLine(&'t str),
    Spaced(&'t Arc<[u8]>),
}

/// A record as it looks now, or another part of the file.
struct Text {
    /// Its place in the file. For a new record: in its own text.
    base: Span,
    pieces: Vec<Piece>,
    now: Current,
    /// A new record itself.
    own: Option<Arc<New>>,
}

impl Text {
    /// The value that starts at `at` in the text as it looks now.
    fn which(&self, at: u64) -> Option<Names> {
        if let Some(own) = &self.own {
            return which_at(&own.parts, at);
        }
        Mapped::new(self.base, &self.pieces).which(at)
    }

    /// Where a value starts in the text as it looks now, by the newest of its names that is
    /// still there. `None`: it is not there.
    fn place(&self, names: &Names) -> Option<u64> {
        let found = |index| Some((index, self.place_of(names, index)?));
        let (index, place) = (0..names.len()).find_map(found)?;
        // Of so many names some are lost. Then a text that was there can be somewhere else now
        // under a name that nobody knows any more, and the edit belongs to that one.
        let is_lost = names.len() == NAMES_MAX && self.can_be_elsewhere(names, index);
        (!is_lost).then_some(place)
    }

    /// Whether a newer text than the one with the name at `index` can be there, too.
    fn can_be_elsewhere(&self, names: &Names, index: usize) -> bool {
        let is_beside = |pair: &[Which]| pair[0].is_beside(pair[1]);
        let newer = names[..index]
            .iter()
            .filter(|one| !one.is_beside(names[index]));
        let newer: BTreeSet<u64> = newer
            .filter_map(|one| match one {
                Which::Text { seq, .. } => Some(*seq),
                Which::File(_) => None,
            })
            .collect();
        if !newer.is_empty() && self.has_part(|part| names.can_have(part, &newer)) {
            return true;
        }
        // Each text has a name yet while one has two: see `kept_of`. Otherwise whole texts can be
        // lost, and they are older than all that are left, but for the first one.
        index + 1 == NAMES_MAX
            && !names.windows(2).any(is_beside)
            && matches!(names[index - 1], Which::Text { seq, .. } if self.has_new_member(seq))
    }

    /// Whether a member is there that a bulk change with a number below this one has added.
    fn has_new_member(&self, below: u64) -> bool {
        self.has_part(|part| part.is_new_member(below))
    }

    fn has_part(&self, is_it: impl Fn(&Part) -> bool) -> bool {
        let of_pieces = self.pieces.iter().flat_map(|piece| {
            let news = piece.news.iter().map(|new| &new.new.parts);
            piece.put.iter().map(|put| &put.parts).chain(news)
        });
        let mut all = self.own.iter().map(|own| &own.parts).chain(of_pieces);
        all.any(|parts| parts.iter().any(&is_it))
    }

    /// Whether a value is there. Most often it is where it was, so the pieces at that place are
    /// looked at first, and not all: very many changes can lie in one record.
    fn has(&self, names: &Names) -> bool {
        let is_at_its_place = |index: usize| {
            let Which::File(at) = names[index] else {
                return false;
            };
            if at < self.base.start || at >= self.base.end {
                return false;
            }
            let after = (self.pieces).partition_point(|piece| piece.splice.span.start <= at);
            let Some(piece) = after.checked_sub(1).map(|index| &self.pieces[index]) else {
                return names.len() < NAMES_MAX;
            };
            let has = |put: &Put, index| {
                place_of(&put.parts, put.text.len() as u64, names, index).is_some()
            };
            let put = piece.put.as_ref();
            if names.len() < NAMES_MAX {
                return piece.splice.span.end <= at || put.is_some_and(|put| has(put, index));
            }
            // The first name alone does not tell it: see `place`.
            put.is_some_and(|put| (0..index).any(|index| has(put, index)))
        };
        (0..names.len()).any(is_at_its_place) || self.place(names).is_some()
    }

    /// The same by one of its names.
    fn place_of(&self, names: &Names, index: usize) -> Option<u64> {
        if let Some(own) = &self.own {
            return place_of(&own.parts, own.text.len() as u64, names, index);
        }
        let of_file = match names[index] {
            Which::File(at) if at >= self.base.start && at < self.base.end => Some(at),
            _ => None,
        };
        let mut place = of_file.map(|at| at - self.base.start);
        for (piece, text) in shown_in(self.base, &self.pieces) {
            let found = match &piece.put {
                Some(put) => {
                    let found = place_of(&put.parts, put.text.len() as u64, names, index);
                    found.and_then(|at| at.checked_sub(piece.lead as u64))
                }
                None => piece.news.iter().find_map(|new| {
                    let inside = place_of(&new.new.parts, new.span.len(), names, index)?;
                    Some(new.span.start + inside)
                }),
            };
            if let Some(inside) = found {
                return Some(text.start + inside);
            }
            let span = piece.splice.span;
            if let Some(at) = of_file
                && at >= span.start
            {
                // It went with the bytes of the piece, or stands behind them.
                place = (at >= span.end).then(|| text.end + (at - span.end));
            }
        }
        place
    }
}

/// What an edit of a record comes to.
struct Edited {
    difference: Difference,
    seen: Option<Seen>,
    /// The new text as it is spaced.
    text: Arc<[u8]>,
    before: Box<str>,
    /// The value that is another one now.
    which: Names,
    member: Option<Member>,
}

/// The first characters of a text for the list.
fn cut(text: &str) -> Box<str> {
    match text.char_indices().nth(CHANGE_TEXT_MAX_CHARS) {
        Some((end, _)) => format!("{}…", &text[..end]).into(),
        None => text.into(),
    }
}

pub(super) fn cut_bytes(text: &[u8]) -> Box<str> {
    // No character is longer than 4 bytes.
    let most = 4 * (CHANGE_TEXT_MAX_CHARS + 1);
    cut(&String::from_utf8_lossy(&text[..text.len().min(most)]))
}

fn check_size(text: &str) -> Result<(), Error> {
    check_limit(text.len() as u64, CHANGE_TEXT_MAX_BYTES)
}

fn check_limit(bytes: u64, limit: u64) -> Result<(), Error> {
    if bytes > limit {
        return Err(Error::TooLarge { bytes, limit });
    }
    Ok(())
}

fn no_record(place: String) -> Refused {
    Refused::File(Error::BadId { place })
}

/// The container of a place as the changes name it.
pub(super) fn list_of(at: &Place) -> List {
    match at.path {
        ContainerPath::File => None,
        ContainerPath::Inside { .. } => Some(at.container.extent().span.start),
    }
}

/// What a change looks at, beside the records around its container.
enum Scope<'s> {
    Nothing,
    Record(Of),
    /// The names of all members on the screen.
    Names(&'s Place),
}

impl<'a> Maker<'a> {
    fn settling(&self, purpose: Purpose<'a>) -> Settling<'a> {
        Settling {
            purpose,
            below: self.seq,
            cancel: self.cancel,
        }
    }

    fn has_bulks(&self) -> bool {
        self.base.bulks.iter().any(|bulk| bulk.seq < self.seq)
    }

    /// The state with all that bulk changes make of what a change looks at. `None`: nothing.
    fn viewed(&self, list: List, scope: Scope<'_>) -> Result<Option<State>, Refused> {
        if !self.has_bulks() {
            return Ok(None);
        }
        let (settling, base) = (self.settling(Purpose::View), self.base);
        let of_record = |of: &Of| -> Result<Option<State>, Error> {
            let after = settling.record(base, of, None, u64::MAX)?;
            Ok(after.map(|after| {
                let before = base.cut(of.span());
                base.with(&difference(&before, &after), false)
            }))
        };
        if let Some(start) = list {
            let around = settling.around(base, Span::new(start, start), None)?;
            if around.is_deleted {
                return Err(Refused::IsDeleted);
            }
            if let Some(unit) = &around.unit {
                return Ok(of_record(unit)?);
            }
        }
        Ok(match scope {
            Scope::Nothing => None,
            Scope::Record(of) => of_record(&of)?,
            Scope::Names(at) => {
                let extent = at.container.extent().span;
                Some(base.with(&settling.deletes(base, list, extent)?, false))
            }
        })
    }

    /// The bulk changes around a container are worked out, for something that is put into it.
    pub fn fixed_around(&self, list: List) -> Result<Option<FixedAround>, Error> {
        match list {
            None => Ok(None),
            Some(start) => self.fixed(Span::new(start, start), None),
        }
    }

    /// The record around a container that bulk changes have in their sets.
    pub fn unit_around(&self, list: List) -> Result<Option<Of>, Error> {
        let Some(start) = list.filter(|_| self.has_bulks()) else {
            return Ok(None);
        };
        let settling = self.settling(Purpose::View);
        let around = settling.around(self.base, Span::new(start, start), None)?;
        Ok(around.unit)
    }

    /// The same around a change at `place`. `inside`: a container whose own records do not
    /// count, because the change stands between them or takes one of them as a whole.
    fn fixed(&self, place: Span, inside: Option<List>) -> Result<Option<FixedAround>, Error> {
        if !self.has_bulks() {
            return Ok(None);
        }
        let settling = self.settling(Purpose::Fix {
            file: self.file,
            tail: self.tail,
        });
        let around = settling.around(self.base, place, inside)?;
        settling.fixed(self.base, &around)
    }

    /// Whether something can be done in a container.
    pub fn check_place(&self, at: &Place) -> Result<(), Refused> {
        let list = list_of(at);
        let state = self.viewed(list, Scope::Nothing)?;
        self.on(state.as_ref()).check_list(list)
    }

    fn on<'b>(&'b self, state: Option<&'b State>) -> Maker<'b> {
        Maker {
            state: state.unwrap_or(self.state),
            ..*self
        }
    }

    /// Makes a change. `sequence` is the number of the record that it may make. `None`:
    /// only the spacing would be another one.
    pub fn make(
        &self,
        at: &Arc<Place>,
        record: Option<RecordId>,
        change: &NewChange,
        sequence: u64,
    ) -> Result<Option<Made>, Refused> {
        match change {
            NewChange::Set { text, .. }
            | NewChange::Replace { text }
            | NewChange::Insert { text } => check_size(text)?,
            NewChange::Rename { to, .. } => check_size(to)?,
            NewChange::Duplicate | NewChange::Delete => {}
        }
        let list = list_of(at);
        // A new record at the start takes the spacing of the first one, as that looks now.
        let beside = match (change, record) {
            (NewChange::Insert { .. }, None) if self.has_bulks() => self.first(at)?,
            _ => record,
        };
        let scope = match (change, beside) {
            _ if !self.has_bulks() => Scope::Nothing,
            (NewChange::Rename { path, .. }, _) if path.is_empty() => Scope::Names(at),
            // A list that is gone is told first.
            (_, Some(RecordId::File(offset))) => match self.file_record(at, offset) {
                Ok((record, text)) => Scope::Record(Of {
                    list,
                    start: record.start,
                    text,
                    stands: Stands::Number(record.number.exact()),
                }),
                Err(_) => Scope::Nothing,
            },
            _ => Scope::Nothing,
        };
        let state = self.viewed(list, scope)?;
        let maker = self.on(state.as_ref());
        maker.check_list(list)?;
        match change {
            NewChange::Insert { text } => maker.insert(at, record, Some(text), sequence).map(Some),
            NewChange::Duplicate => maker.insert(at, record, None, sequence).map(Some),
            _ => {
                let id = record.ok_or_else(|| no_record("start".to_owned()))?;
                maker.edit(at, id, change)
            }
        }
    }

    fn check_list(&self, list: List) -> Result<(), Refused> {
        match self.state.fate_of_list(list) {
            None => Ok(()),
            Some(Fate::Deleted) => Err(Refused::IsDeleted),
            Some(Fate::Replaced) => Err(Error::ContainerGone.into()),
        }
    }

    /// The first record of a container that the index knows.
    fn first(&self, at: &Place) -> Result<Option<RecordId>, Error> {
        let query = Query {
            from: At::Offset(at.container.extent().span.start),
            direction: Direction::Forward,
            count: 1,
            inclusive: true,
        };
        let found = at.container.records(&query, self.cancel)?;
        let first = found.records.first();
        Ok(first.map(|first| RecordId::File(first.start)))
    }

    /// A record of the file, with its end.
    fn file_record(&self, at: &Place, offset: u64) -> Result<(Record, Span), Refused> {
        let query = Query {
            from: At::Record(offset),
            direction: Direction::Forward,
            count: 1,
            inclusive: true,
        };
        let found = at.container.records(&query, self.cancel)?;
        let record = *found
            .records
            .first()
            .ok_or_else(|| no_record(offset.to_string()))?;
        let end = match record.text_end {
            Some(end) => end,
            // The index of the list is still in it.
            None => {
                let bytes = at.container.bytes();
                let end = end_of(&*bytes, record.text_start, u64::MAX, self.cancel)?;
                end.ok_or(Error::Changed)?
            }
        };
        Ok((record, Span::new(record.text_start, end)))
    }

    /// The slot of a new record of a container, if the record is there.
    fn new_record(
        &self,
        list: List,
        id: RecordId,
    ) -> Result<(Arc<Gap>, usize, &Arc<New>), Refused> {
        let nothing = || no_record(id.to_string());
        let RecordId::Inserted { after, sequence } = id else {
            return Err(nothing());
        };
        // The id does not tell where the record of the file ends. The groups before this one
        // stand inside of that record.
        let start = after.or(list).unwrap_or(0);
        self.state
            .groups
            .from(GapKey {
                at: start,
                is_after_record: false,
            })
            .filter(|group| group.gap.list == list && group.gap.after == after)
            .find_map(|group| {
                let index = group
                    .slots
                    .iter()
                    .position(|slot| slot.sequence == sequence)?;
                let new = group.slots[index].new.as_ref()?;
                Some((Arc::clone(&group.gap), index, new))
            })
            .ok_or_else(nothing)
    }

    /// A record that is there and not marked deleted, with its number.
    fn target(&self, at: &Place, id: RecordId) -> Result<(Target, Option<u64>), Refused> {
        match id {
            RecordId::File(offset) => {
                let (record, text) = self.file_record(at, offset)?;
                let target = Target::File {
                    start: record.start,
                    key: record.key,
                    text,
                };
                Ok((target, record.number.exact()))
            }
            RecordId::Inserted { sequence, .. } => {
                let (gap, ..) = self.new_record(list_of(at), id)?;
                let target = Target::New {
                    gap: gap.key(),
                    sequence,
                };
                Ok((target, gap.number))
            }
        }
    }

    /// Whether the record can be changed.
    fn check_target(&self, target: &Target) -> Result<(), Refused> {
        match target {
            Target::File { start, .. } if self.state.is_deleted(*start) => Err(Refused::IsDeleted),
            Target::New { gap, sequence } if self.slot(*gap, *sequence).is_none() => {
                Err(no_record(sequence.to_string()))
            }
            _ => Ok(()),
        }
    }

    fn slot(&self, gap: GapKey, sequence: u64) -> Option<(Arc<Gap>, usize, &Arc<New>)> {
        let group = self.state.groups.get(gap)?;
        let index = group
            .slots
            .iter()
            .position(|slot| slot.sequence == sequence)?;
        let new = group.slots[index].new.as_ref()?;
        Some((Arc::clone(&group.gap), index, new))
    }

    fn file_text(&self, at: &Place, base: Span) -> Text {
        let pieces = self.state.pieces(base, u64::MAX);
        let splices = pieces.iter().map(|piece| piece.splice.clone()).collect();
        Text {
            base,
            pieces,
            now: Current::new(at.container.bytes(), base, splices),
            own: None,
        }
    }

    fn text_of(&self, at: &Place, target: &Target) -> Result<Text, Refused> {
        let (gap, sequence) = match target {
            Target::File { text, .. } => return Ok(self.file_text(at, *text)),
            Target::New { gap, sequence } => (*gap, *sequence),
        };
        let (_, _, new) = self
            .slot(gap, sequence)
            .ok_or_else(|| no_record(sequence.to_string()))?;
        let base = Span::new(0, new.text.len() as u64);
        let bytes = Arc::new(InMemory(Arc::clone(&new.text)));
        Ok(Text {
            base,
            pieces: Vec::new(),
            now: Current::new(bytes, base, Arc::new([])),
            own: Some(Arc::clone(new)),
        })
    }

    // ------------------------------------------------------------------ edits

    fn edit(
        &self,
        at: &Arc<Place>,
        id: RecordId,
        change: &NewChange,
    ) -> Result<Option<Made>, Refused> {
        let (target, number) = self.target(at, id)?;
        self.check_target(&target)?;
        let reach = match &target {
            Target::File { start, text, .. } => Reach {
                span: Span::new(*start, text.end),
                new: None,
            },
            Target::New { gap, sequence } => Reach {
                span: Span::new(gap.at, gap.at),
                new: Some(*sequence),
            },
        };
        let made = |reach, does, edited: Edited, after: Box<str>| Made {
            change: Change {
                seq: self.seq,
                at: Arc::clone(at),
                list: list_of(at),
                target: Some(target.clone()),
                record: Some(id),
                number,
                reach,
                does,
                before: edited.before,
                after,
                seen: edited.seen,
                is_text_shared: false,
            },
            difference: edited.difference,
        };
        Ok(match change {
            NewChange::Set { path, text } => {
                let edited = self.set(at, &target, path, text)?;
                edited.map(|edited| {
                    let does = Does::Set {
                        path: path.as_slice().into(),
                        which: edited.which.clone(),
                        text: Arc::clone(&edited.text),
                    };
                    let after = cut_bytes(&edited.text);
                    made(reach, does, edited, after)
                })
            }
            NewChange::Replace { text } => {
                let edited = self.replace(at, &target, Input::Typed(text))?;
                edited.map(|edited| {
                    let does = Does::Replace {
                        text: Arc::clone(&edited.text),
                    };
                    let after = cut_bytes(&edited.text);
                    made(reach, does, edited, after)
                })
            }
            NewChange::Rename { path, to, nth } => {
                let edited = self.rename(at, &target, path, (to, *nth))?;
                edited.map(|edited| {
                    let does = Does::Rename {
                        path: path.as_slice().into(),
                        which: edited.member.clone(),
                        is_one: path.is_empty() || nth.is_some(),
                        to: to.as_str().into(),
                    };
                    // What a member on the screen may be called depends on the whole object.
                    let reach = if path.is_empty() {
                        Reach {
                            span: at.container.extent().span,
                            new: None,
                        }
                    } else {
                        reach
                    };
                    made(reach, does, edited, cut(to))
                })
            }
            _ => {
                let gone = self.gone(at, &target)?;
                let edited = Edited {
                    difference: self.delete(list_of(at), &target, gone.as_ref())?,
                    seen: gone.as_ref().and_then(|gone| gone.seen.clone()),
                    text: Arc::default(),
                    before: Box::default(),
                    which: Names::default(),
                    member: None,
                };
                Some(made(reach, Does::Delete { gone }, edited, Box::default()))
            }
        })
    }

    fn set(
        &self,
        at: &Place,
        target: &Target,
        path: &[PathStep],
        text: &str,
    ) -> Result<Option<Edited>, Refused> {
        let now = self.text_of(at, target)?;
        let found = self.find(&now, path)?;
        let input = if text.contains(['\n', '\r']) {
            Input::Typed(text)
        } else {
            Input::OneLine(text)
        };
        self.put_value(at, target, &now, found.value, input)
    }

    /// Where a value is now that a change has found when it was made.
    fn place(text: &Text, which: &Names) -> Result<u64, Refused> {
        // Nobody reads this: the change rests.
        text.place(which).ok_or_else(|| no_record(String::new()))
    }

    fn set_again(
        &self,
        at: &Place,
        target: &Target,
        which: &Names,
        text: &Arc<[u8]>,
    ) -> Result<Option<Edited>, Refused> {
        let now = self.text_of(at, target)?;
        let start = Self::place(&now, which)?;
        let end = end_of(&now.now, start, u64::MAX, self.cancel)?;
        let value = Span::new(start, end.ok_or(Error::Changed)?);
        self.put_value(at, target, &now, value, Input::Spaced(text))
    }

    /// The value at a path, which must have a step: a value on the screen is replaced as a
    /// record.
    fn find(
        &self,
        text: &Text,
        path: &[PathStep],
    ) -> Result<crate::overlay::changes::read::Found, Refused> {
        let place = || match path.last() {
            Some(PathStep::Key(name)) => no_record(cut(name).into()),
            Some(PathStep::Position(position)) => no_record(position.to_string()),
            None => no_record("[]".to_owned()),
        };
        if path.is_empty() {
            return Err(place());
        }
        match find(&text.now, path, self.cancel)? {
            Search::Found(found) => Ok(found),
            Search::Nothing => Err(place()),
            Search::Broken => Err(Refused::IsBroken),
        }
    }

    fn replace(
        &self,
        at: &Place,
        target: &Target,
        input: Input<'_>,
    ) -> Result<Option<Edited>, Refused> {
        let text = self.text_of(at, target)?;
        let whole = Span::new(0, text.now.size());
        self.put_value(at, target, &text, whole, input)
    }

    /// Puts a new text in the place of a value of a record, or of all of it.
    fn put_value(
        &self,
        at: &Place,
        target: &Target,
        text: &Text,
        value: Span,
        input: Input<'_>,
    ) -> Result<Option<Edited>, Refused> {
        let new = match input {
            Input::Spaced(new) => Arc::clone(new),
            Input::OneLine(typed) => {
                validate(typed.as_bytes()).map_err(Refused::NotJson)?;
                typed.trim().as_bytes().into()
            }
            Input::Typed(typed) => {
                let style = self.style(at, target, text, value.start)?;
                respaced(typed, &style).map_err(Refused::NotJson)?.into()
            }
        };
        let old = if value.len() <= TESTED_RECORD_MAX_BYTES {
            Some(read(&text.now, value, self.cancel)?)
        } else {
            None
        };
        // Where the value lies in the old text. A broken one is another text in any case, and
        // so is one that is not read, because it is too large.
        let valid = old.as_ref().and_then(|old| validate(old).ok());
        let value_now = valid.map_or(value, |valid| valid.span.moved(value.start));
        let is_new = !matches!(input, Input::Spaced(_));
        if let (Some(old), Some(_), true) = (&old, valid, is_new) {
            let splices = act(old, &FieldPath::default(), Act::Set(&new), self.cancel)?;
            if splices.is_empty() {
                return Ok(None);
            }
        }
        // A change that is made again brings its text also when only the spacing is another
        // one: later changes can belong to it.
        let edits = [Splice {
            span: value_now,
            text: Arc::clone(&new),
        }];
        let which = text.which(value_now.start);
        let which = which.unwrap_or_else(|| [Which::File(text.base.start)].into());
        let before = match &old {
            Some(old) => cut_bytes(old),
            None => cut_bytes(&read(
                &text.now,
                Span::new(value.start, value.start + SEEN_MAX_BYTES),
                self.cancel,
            )?),
        };
        let brought = Part::whole(self.seq, Some(which.clone()));
        let (difference, seen) = self.join(list_of(at), target, text, (&edits, brought))?;
        Ok(Some(Edited {
            difference,
            seen,
            which,
            member: None,
            text: new,
            before,
        }))
    }

    /// `nth`: only this one of the members with the name.
    fn rename(
        &self,
        at: &Place,
        target: &Target,
        path: &[PathStep],
        (to, nth): (&str, Option<u64>),
    ) -> Result<Option<Edited>, Refused> {
        let Some(last) = path.last() else {
            return self.rename_record(at, target, to, nth);
        };
        let text = self.text_of(at, target)?;
        let found = self.find(&text, path)?;
        let (PathStep::Key(from), Some(owner)) = (last, found.owner) else {
            return Err(no_record("[]".to_owned()));
        };
        let value = match nth {
            None => found.value.start,
            Some(nth) => nth_member(&text.now, owner, (from, nth), self.cancel)?
                .ok_or_else(|| no_record(cut(from).into()))?,
        };
        let which = |at| text.which(at).ok_or(Error::Fault);
        let member = Member {
            object: which(owner)?,
            value: which(value)?,
        };
        let list = list_of(at);
        match nth {
            None => self.rename_all(list, target, &text, (owner, Some(member)), (from, to)),
            Some(_) => self.rename_one(list, target, &text, (owner, value, Some(member)), to),
        }
    }

    /// The member on the screen: all of its object is asked for the names.
    fn rename_record(
        &self,
        at: &Place,
        target: &Target,
        to: &str,
        nth: Option<u64>,
    ) -> Result<Option<Edited>, Refused> {
        let Target::File {
            key: Some(_),
            text: record,
            ..
        } = target
        else {
            return Err(no_record("[]".to_owned()));
        };
        let text = self.file_text(at, at.container.extent().span);
        let value = Self::place(&text, &[Which::File(record.start)].into())?;
        if let Some(nth) = nth {
            // The id says which one it is. A number of another one does not belong to it.
            let name = name_before(&text.now, 0, value, self.cancel)?.ok_or(Error::Changed)?;
            let from = decode_string(&read(&text.now, name, self.cancel)?).into_owned();
            if nth_member(&text.now, 0, (&from, nth), self.cancel)? != Some(value) {
                return Err(no_record(cut(&from).into()));
            }
        }
        self.rename_one(list_of(at), target, &text, (0, value, None), to)
    }

    fn rename_again(
        &self,
        at: &Place,
        target: &Target,
        (member, is_one): (Member, bool),
        to: &str,
    ) -> Result<Option<Edited>, Refused> {
        let text = self.text_of(at, target)?;
        let value = Self::place(&text, &member.value)?;
        let mut owner = text.place(&member.object);
        let mut name = match owner {
            Some(owner) => name_before(&text.now, owner, value, self.cancel)?,
            None => None,
        };
        if name.is_none() {
            // The object that it was in can be another one now: a bulk change that has put its
            // text in place of one value puts it in place of another one, or adds it.
            let way = way_to(&text.now, 0, value, self.cancel)?;
            let last = way.as_deref().and_then(<[Level]>::last);
            (owner, name) = (
                last.map(|level| level.list),
                last.and_then(|level| level.key),
            );
        }
        let (Some(owner), Some(name)) = (owner, name) else {
            return Err(no_record(to.to_owned()));
        };
        let list = list_of(at);
        if is_one {
            return self.rename_one(list, target, &text, (owner, value, Some(member)), to);
        }
        let from = decode_string(&read(&text.now, name, self.cancel)?).into_owned();
        self.rename_all(list, target, &text, (owner, Some(member)), (&from, to))
    }

    /// The member of the object at `owner` whose value starts at `value` gets another name.
    fn rename_one(
        &self,
        list: List,
        target: &Target,
        text: &Text,
        (owner, value, member): (u64, u64, Option<Member>),
        to: &str,
    ) -> Result<Option<Edited>, Refused> {
        let found = own_name(&text.now, owner, value, to, self.cancel)?;
        // Nobody reads this: whoever asks has just found the value there.
        let found = found.ok_or_else(|| no_record(String::new()))?;
        let from = decode_string(&read(&text.now, found.name, self.cancel)?).into_owned();
        if from == to {
            return Ok(None);
        }
        if found.is_taken {
            return Err(Refused::NameTaken);
        }
        let edits = [Splice {
            span: found.name,
            text: name_text(to).into_bytes().into(),
        }];
        self.renamed(list, target, text, (&edits, member), &from)
    }

    /// All members of the object at `owner` with one name get another one.
    fn rename_all(
        &self,
        list: List,
        target: &Target,
        text: &Text,
        (owner, member): (u64, Option<Member>),
        (from, to): (&str, &str),
    ) -> Result<Option<Edited>, Refused> {
        if from == to {
            return Ok(None);
        }
        let names = names(&text.now, owner, from, to, self.cancel)?;
        if names.is_taken {
            return Err(Refused::NameTaken);
        }
        let new: Arc<[u8]> = name_text(to).into_bytes().into();
        let object = Span::new(owner, names.end);
        // Above this size a path means the first of doubled names, so `act` is not asked.
        // What it does is known: all members with the old name get the new one.
        let edits = if names.is_whole && object.len() <= NESTED_INDEX_ABOVE_BYTES {
            let path = FieldPath(vec![FieldStep::Key(from.to_owned())]);
            let object_text = read(&text.now, object, self.cancel)?;
            let mut splices = act(&object_text, &path, Act::Rename(to), self.cancel)?;
            for splice in &mut splices {
                splice.span = splice.span.moved(owner);
            }
            splices
        } else {
            let splice = |span: &Span| Splice {
                span: *span,
                text: Arc::clone(&new),
            };
            names.old.iter().map(splice).collect()
        };
        self.renamed(list, target, text, (&edits, member), from)
    }

    fn renamed(
        &self,
        list: List,
        target: &Target,
        text: &Text,
        (edits, member): (&[Splice], Option<Member>),
        from: &str,
    ) -> Result<Option<Edited>, Refused> {
        let brought = Part::whole(self.seq, None);
        let (difference, seen) = self.join(list, target, text, (edits, brought))?;
        Ok(Some(Edited {
            difference,
            seen,
            text: edits
                .first()
                .map(|edit| Arc::clone(&edit.text))
                .unwrap_or_default(),
            before: cut(from),
            which: Names::default(),
            member,
        }))
    }

    /// Takes edits of the text into what is pending. All of them put in what is `brought`.
    fn join(
        &self,
        list: List,
        target: &Target,
        text: &Text,
        (edits, brought): (&[Splice], Part),
    ) -> Result<(Difference, Option<Seen>), Refused> {
        let whole = |edit: &Splice| Fresh::whole(edit.clone(), brought.clone());
        let edits: Vec<Fresh> = edits.iter().map(whole).collect();
        if let (Some(own), Target::New { gap, sequence }) = (&text.own, target) {
            let place = Span::new(gap.at, gap.at);
            let fixed = self.fixed(place, Some(list))?;
            let new = edited(own, &edits);
            let on = fixed.as_ref().map_or(self.base, |fixed| &fixed.state);
            let difference = self.with_text(on, *gap, *sequence, new)?;
            return Ok((self.on_top(fixed, difference), None));
        }
        let Joined { puts, news } = joined(text.base, &text.pieces, &edits);
        let fixed = match (puts.first(), puts.last(), news.first()) {
            (Some(first), Some(last), _) => {
                let place = Span::new(first.hull.span.start, last.hull.span.end);
                self.fixed(place, None)?
            }
            (_, _, Some((new, _))) => {
                self.fixed(Span::new(new.gap.at, new.gap.at), Some(new.list))?
            }
            _ => None,
        };
        let on = fixed.as_ref().map_or(self.base, |fixed| &fixed.state);
        let mut all = Swaps::default();
        let mut first = None;
        for one in puts {
            let taken = on.taken_by(&one.hull);
            let span = one.hull.span;
            let seen = self.seen_of(&taken, span)?;
            first.get_or_insert_with(|| seen.clone());
            all.add(taken);
            all.put(one, self.seq, Some(seen), self.tail.holds(span.start));
        }
        for (part, edits) in news {
            let new = edited(&part.new, &edits);
            all.add(self.with_text(on, part.gap, part.sequence, new)?);
        }
        Ok((self.on_top(fixed, all.difference()), first))
    }

    /// What a change does beside what was fixed for it.
    fn on_top(&self, fixed: Option<FixedAround>, more: Difference) -> Difference {
        match fixed {
            None => more,
            Some(fixed) => fixed.with(self.base, more),
        }
    }

    /// The bytes around a new text that takes the place of all in `taken`. Those of what
    /// goes are compared first: nobody looks at them any more.
    fn seen_of(&self, taken: &Difference, span: Span) -> Result<Seen, Error> {
        for seen in seen_in(taken) {
            seen.check(self.file, self.cancel)?;
        }
        Seen::around(self.file, span, self.cancel)
    }

    /// A new record gets another text.
    fn with_text(
        &self,
        on: &State,
        gap: GapKey,
        sequence: u64,
        (text, parts): Sourced,
    ) -> Result<Difference, Refused> {
        let new = New {
            text,
            parts,
            seq: self.seq,
        };
        Self::with_new(on, gap, sequence, Some(Arc::new(new)))
    }

    fn with_new(
        on: &State,
        gap: GapKey,
        sequence: u64,
        new: Option<Arc<New>>,
    ) -> Result<Difference, Refused> {
        let group = on.groups.get(gap);
        let swap = group.and_then(|group| swap_of(group, sequence, new));
        let swap = swap.ok_or_else(|| no_record(sequence.to_string()))?;
        Ok(Difference::of_slots(swap))
    }

    // ---------------------------------------------------------------- spacing

    /// How a new text is spaced that begins at `at_value` in the text of a record.
    fn style(
        &self,
        at: &Place,
        target: &Target,
        text: &Text,
        at_value: u64,
    ) -> Result<Style, Refused> {
        let lead = match (self.kind, target) {
            (FileKind::Jsonl, _) => None,
            (FileKind::Json, Target::File { start, .. }) => {
                Some(self.lead_in_file(&*at.container.bytes(), *start)?)
            }
            (FileKind::Json, Target::New { gap, sequence }) => self
                .slot(*gap, *sequence)
                .and_then(|(gap, ..)| gap.lead.clone()),
        };
        let mut style = self.style_of(at, &text.now, lead.as_deref())?;
        // The lines of the value begin like the one on which it stands.
        if let Style::Pretty { base, .. } = &mut style
            && let Some(lead) = line_lead(&text.now, at_value, self.cancel)?
        {
            *base = String::from_utf8_lossy(&lead).into_owned();
        }
        Ok(style)
    }

    /// The spacing of a record. `lead` is what its line begins with, in a document.
    fn style_of(
        &self,
        at: &Place,
        record: &dyn ReadAt,
        lead: Option<&[u8]>,
    ) -> Result<Style, Refused> {
        let beginning = |text: &dyn ReadAt, start: u64| {
            let end = text.size().min(start + CHANGE_TEXT_MAX_BYTES);
            read(text, Span::new(start, end), self.cancel)
        };
        let text = beginning(record, 0)?;
        let style = Style::of(&text, lead);
        if !tells_nothing(&text, &style)
            || matches!((self.kind, list_of(at)), (FileKind::Jsonl, None))
        {
            return Ok(style);
        }
        let file = at.container.bytes();
        let start = at.container.extent().span.start;
        let list = beginning(&*file, start)?;
        let of_list = match lead {
            None => None,
            Some(_) => Some(self.lead_in_file(&*file, start)?),
        };
        let compact = Style::Line { is_wide: false };
        Ok(match (Style::of(&list, of_list.as_deref()), lead) {
            // Each record on a line of its own, and nothing more.
            (Style::Pretty { indent, .. }, _) if indent.is_empty() => compact,
            (
                Style::Pretty {
                    indent, line_end, ..
                },
                Some(lead),
            ) => Style::Pretty {
                indent,
                base: String::from_utf8_lossy(lead).into_owned(),
                line_end,
            },
            (style, _) => style,
        })
    }

    /// What the line begins with on which a record of a document starts.
    fn lead_in_file(&self, file: &dyn ReadAt, at: u64) -> Result<Box<[u8]>, Error> {
        if let Some(lead) = line_lead(file, at, self.cancel)? {
            return Ok(lead);
        }
        // The first line. One that begins far away belongs to a document without lines.
        if at > SEEN_MAX_BYTES {
            return Ok(Box::default());
        }
        Ok(indent_of(&read(file, Span::new(0, at), self.cancel)?))
    }

    // ------------------------------------------- records that come and that go

    /// Whether the records of a container are lines, and not values with commas between.
    fn has_lines(&self, list: List) -> bool {
        self.kind == FileKind::Jsonl && list.is_none()
    }

    /// What lies behind a record in its container.
    fn behind(&self, at: &Place, record: u64, end: u64) -> Result<Side, Refused> {
        let bytes = at.container.bytes();
        Ok(behind(&*at.container, &*bytes, (record, end), self.cancel)?)
    }

    /// The mark of a record of the file. `None` for a new one.
    fn gone(&self, at: &Place, target: &Target) -> Result<Option<Arc<Gone>>, Refused> {
        let Target::File { start, text, .. } = target else {
            return Ok(None);
        };
        let list = list_of(at);
        let file = at.container.bytes();
        let (before, after) = if self.has_lines(list) {
            (Side::Nothing, Side::Nothing)
        } else {
            (
                side_before(&*file, *start, self.cancel)?,
                self.behind(at, *start, text.end)?,
            )
        };
        let span = Span::new(*start, text.end);
        Ok(Some(Arc::new(Gone {
            span,
            list,
            before,
            after,
            seq: self.seq,
            seen: Some(Seen::around(self.file, span, self.cancel)?),
            tail: self.tail.holds(*start),
        })))
    }

    fn delete(
        &self,
        list: List,
        target: &Target,
        gone: Option<&Arc<Gone>>,
    ) -> Result<Difference, Refused> {
        let place = match target {
            Target::File { start, text, .. } => Span::new(*start, text.end),
            Target::New { gap, .. } => Span::new(gap.at, gap.at),
        };
        let fixed = self.fixed(place, Some(list))?;
        let on = fixed.as_ref().map_or(self.base, |fixed| &fixed.state);
        let difference = match (target, gone) {
            (Target::New { gap, sequence }, _) => Self::with_new(on, *gap, *sequence, None)?,
            (Target::File { .. }, Some(gone)) => {
                let mut all = Swaps::default();
                all.gone_put.push(Arc::clone(gone));
                all.difference()
            }
            (Target::File { .. }, None) => return Err(Error::Fault.into()),
        };
        Ok(self.on_top(fixed, difference))
    }

    /// `typed` is the text of the new record. `None`: a copy of `record`.
    fn insert(
        &self,
        at: &Arc<Place>,
        record: Option<RecordId>,
        typed: Option<&str>,
        sequence: u64,
    ) -> Result<Made, Refused> {
        let list = list_of(at);
        if at.container.kind() == ContainerKind::Object {
            return Err(Refused::IsObject);
        }
        let file = at.container.bytes();
        let extent = at.container.extent().span;
        if list.is_none() && self.kind == FileKind::Json {
            let first = next_byte(&*file, extent.start, self.cancel)?;
            if !matches!(first, Some((_, b'['))) {
                return Err(Refused::IsOneValue);
            }
        }
        // The place, and the record whose spacing the new one takes.
        let (gap, index, beside) = match record {
            Some(id) => {
                let (target, number) = self.target(at, id)?;
                match &target {
                    Target::New { gap, sequence } => {
                        let slot = self.slot(*gap, *sequence);
                        let (gap, index, _) = slot.ok_or_else(|| no_record(id.to_string()))?;
                        (gap, index + 1, Some(target))
                    }
                    Target::File { start, text, .. } => {
                        (self.gap_behind(at, *start, *text, number)?, 0, Some(target))
                    }
                }
            }
            None if typed.is_none() => return Err(no_record("start".to_owned())),
            None => {
                let first = self.first(at)?;
                let first = first.map(|first| self.target(at, first)).transpose()?;
                let first = first.map(|(target, _)| target);
                (
                    self.gap_at_start(at, extent.start, first.as_ref())?,
                    0,
                    first,
                )
            }
        };
        let mut is_text_shared = false;
        let text: Arc<[u8]> = match (typed, &beside) {
            (Some(typed), Some(beside)) => {
                let beside = self.text_of(at, beside)?;
                let style = self.style_of(at, &beside.now, gap.lead.as_deref())?;
                respaced(typed, &style).map_err(Refused::NotJson)?.into()
            }
            (Some(typed), None) => respaced(typed, &Style::Line { is_wide: false })
                .map_err(Refused::NotJson)?
                .into(),
            (None, Some(original)) => {
                self.check_target(original)?;
                let original = self.text_of(at, original)?;
                check_limit(original.now.size(), DUPLICATE_MAX_BYTES)?;
                match original.own {
                    Some(own) => {
                        is_text_shared = true;
                        Arc::clone(&own.text)
                    }
                    None => {
                        let whole = Span::new(0, original.now.size());
                        let text = read(&original.now, whole, self.cancel)?;
                        // A broken one is only replaced as a whole, or deleted.
                        if validate(&text).is_err() {
                            return Err(Refused::IsBroken);
                        }
                        text.into()
                    }
                }
            }
            (None, None) => return Err(Error::Fault.into()),
        };
        let new = New {
            text: Arc::clone(&text),
            parts: [Part::whole(self.seq, None)].into(),
            seq: self.seq,
        };
        let difference = Difference::of_slots(SlotSwap {
            gap: Arc::clone(&gap),
            at: index,
            out: Box::default(),
            put: [Slot {
                sequence,
                new: Some(Arc::new(new)),
            }]
            .into(),
        });
        let fixed = self.fixed(Span::new(gap.at, gap.at), Some(list))?;
        let difference = self.on_top(fixed, difference);
        Ok(Made {
            change: Change {
                seq: self.seq,
                at: Arc::clone(at),
                list,
                target: None,
                record: Some(RecordId::Inserted {
                    after: gap.after,
                    sequence,
                }),
                number: gap.number,
                reach: Reach {
                    span: Span::new(gap.at, gap.at),
                    new: Some(sequence),
                },
                before: Box::default(),
                after: cut_bytes(&text),
                seen: Some(gap.seen.clone()),
                is_text_shared,
                does: Does::Insert {
                    gap,
                    sequence,
                    text,
                    is_copy: typed.is_none(),
                },
            },
            difference,
        })
    }

    /// White space, and at most one comma. More than a little of it is not taken over.
    fn between(&self, file: &dyn ReadAt, start: u64, end: u64) -> Result<Box<[u8]>, Error> {
        if end - start > SEEN_MAX_BYTES {
            return Ok(Box::default());
        }
        Ok(read(file, Span::new(start, end), self.cancel)?.into())
    }

    /// What stands between two records at a record: what is behind it, or else before it.
    fn comma(&self, at: &Place, start: u64, end: u64, behind: Side) -> Result<Box<[u8]>, Refused> {
        let file = at.container.bytes();
        let comma = match (behind, side_before(&*file, start, self.cancel)?) {
            (Side::Record(next), _) => self.between(&*file, end, next)?,
            (_, Side::Record(last)) => self.between(&*file, last, start)?,
            (_, Side::Bracket(inside)) => {
                let space = self.between(&*file, inside, start)?;
                [&b","[..], &space].concat().into()
            }
            _ => Box::default(),
        };
        Ok(if comma.is_empty() {
            b",".as_slice().into()
        } else {
            comma
        })
    }

    /// What the line begins with on which a record behind this comma starts.
    fn lead_behind(
        &self,
        at: &Place,
        comma: &[u8],
        start: u64,
    ) -> Result<Option<Box<[u8]>>, Error> {
        if self.kind == FileKind::Jsonl {
            return Ok(None);
        }
        Ok(Some(match comma.iter().rposition(|byte| *byte == b'\n') {
            Some(line_end) => indent_of(&comma[line_end + 1..]),
            None => self.lead_in_file(&*at.container.bytes(), start)?,
        }))
    }

    /// The place behind a record of the file.
    fn gap_behind(
        &self,
        at: &Place,
        start: u64,
        text: Span,
        number: Option<u64>,
    ) -> Result<Arc<Gap>, Refused> {
        let key = GapKey {
            at: text.end,
            is_after_record: true,
        };
        if let Some(group) = self.state.groups.get(key) {
            return Ok(Arc::clone(&group.gap));
        }
        let list = list_of(at);
        let mut gap = Gap {
            at: text.end,
            list,
            after: Some(start),
            number,
            before: Side::Record(text.end),
            behind: Side::Nothing,
            comma: Box::default(),
            space: Box::default(),
            lead: None,
            seen: Seen::around(self.file, Span::new(text.end, text.end), self.cancel)?,
            tail: self.tail.holds(start),
        };
        if !self.has_lines(list) {
            gap.behind = self.behind(at, start, text.end)?;
            gap.comma = self.comma(at, start, text.end, gap.behind)?;
            gap.lead = self.lead_behind(at, &gap.comma, start)?;
        }
        Ok(Arc::new(gap))
    }

    /// The place at the start of a list. `first` is the first record of the file there.
    fn gap_at_start(
        &self,
        at: &Place,
        start: u64,
        first: Option<&Target>,
    ) -> Result<Arc<Gap>, Refused> {
        let (list, file) = (list_of(at), at.container.bytes());
        let inside = if self.has_lines(list) {
            start
        } else {
            start + 1
        };
        let key = GapKey {
            at: inside,
            is_after_record: false,
        };
        if let Some(group) = self.state.groups.get(key) {
            return Ok(Arc::clone(&group.gap));
        }
        let mut gap = Gap {
            at: inside,
            list,
            after: None,
            number: None,
            before: Side::Bracket(inside),
            behind: Side::Nothing,
            comma: Box::default(),
            space: Box::default(),
            lead: None,
            seen: Seen::around(self.file, Span::new(inside, inside), self.cancel)?,
            tail: list.and_then(|start| self.tail.holds(start)),
        };
        if !self.has_lines(list) {
            (gap.behind, gap.comma) = match (next_byte(&*file, inside, self.cancel)?, first) {
                (Some((end, b']')), _) => {
                    gap.space = self.between(&*file, inside, end)?;
                    (Side::Bracket(end), b",".as_slice().into())
                }
                (Some(_), Some(Target::File { start, text, .. })) => {
                    let behind = self.behind(at, *start, text.end)?;
                    let comma = self.comma(at, *start, text.end, behind)?;
                    (Side::Record(*start), comma)
                }
                // The index has not come to the first record, or there is a fault.
                (Some((next, _)), _) => (Side::Record(next), b",".as_slice().into()),
                (None, _) => (Side::Nothing, b",".as_slice().into()),
            };
            gap.lead = self.lead_behind(at, &gap.comma, start)?;
        }
        Ok(Arc::new(gap))
    }

    // ------------------------------------------------------------------ rests

    /// The state in which it is seen what has become of a list. `None`: that of the maker.
    ///
    /// # Errors
    ///
    /// Also when the list is gone: see [`is_gone`].
    pub fn state_of_list(&self, list: List) -> Result<Option<State>, Refused> {
        let state = self.viewed(list, Scope::Nothing)?;
        self.on(state.as_ref()).check_list(list)?;
        Ok(state)
    }

    /// Those of some changes, all of one record, whose value or record is not there.
    pub fn resting_in(&self, changes: &[&Change]) -> Result<Vec<u64>, Refused> {
        let Some(first) = changes.first() else {
            return Ok(Vec::new());
        };
        let all = || changes.iter().map(|change| change.seq).collect();
        let scope = match &first.target {
            Some(Target::File { start, text, .. }) => Scope::Record(Of {
                list: first.list,
                start: *start,
                text: *text,
                stands: Stands::Number(first.number),
            }),
            _ => Scope::Nothing,
        };
        let state = match self.viewed(first.list, scope) {
            Err(refused) => return is_gone(refused).map(|_| all()),
            Ok(state) => state,
        };
        let maker = self.on(state.as_ref());
        if let Err(refused) = maker.check_list(first.list) {
            return is_gone(refused).map(|_| all());
        }
        let mut text: Option<Option<Text>> = None;
        let mut resting = Vec::new();
        for change in changes {
            let (at, target) = (&change.at, change.target.as_ref());
            let is_there = match (&change.does, target) {
                // It says itself that its record goes.
                (Does::Delete { .. }, _) => true,
                (Does::Insert { gap, sequence, .. }, _) => {
                    maker.slot(gap.key(), *sequence).is_some()
                }
                (_, None) => return Err(Error::Fault.into()),
                (does, Some(target)) => {
                    if text.is_none() {
                        let is_there = maker.check_target(target).is_ok();
                        text = Some(is_there.then(|| maker.text_of(at, target)).transpose()?);
                    }
                    match (does, text.as_ref().and_then(Option::as_ref)) {
                        (_, None) => false,
                        (Does::Set { which, .. }, Some(text)) => text.has(which),
                        (
                            Does::Rename {
                                which: Some(member),
                                ..
                            },
                            Some(text),
                        ) => text.has(&member.value),
                        _ => true,
                    }
                }
            };
            if !is_there {
                resting.push(change.seq);
            }
        }
        Ok(resting)
    }

    // ------------------------------------------------------------------ again

    /// Makes a change once more on top of another state. The caller has compared the bytes
    /// around it.
    pub fn again(&self, change: &Change) -> Result<Option<Difference>, Refused> {
        let scope = match (&change.does, &change.target) {
            (Does::Rename { which: None, .. }, _) => Scope::Names(&change.at),
            (_, Some(Target::File { start, text, .. })) => Scope::Record(Of {
                list: change.list,
                start: *start,
                text: *text,
                stands: Stands::Number(change.number),
            }),
            _ => Scope::Nothing,
        };
        let state = self.viewed(change.list, scope)?;
        self.on(state.as_ref()).again_there(change)
    }

    fn again_there(&self, change: &Change) -> Result<Option<Difference>, Refused> {
        self.check_list(change.list)?;
        if let Some(target) = &change.target {
            self.check_target(target)?;
        }
        let edited = match (&change.does, &change.target) {
            (Does::Set { which, text, .. }, Some(target)) => {
                self.set_again(&change.at, target, which, text)?
            }
            (Does::Replace { text }, Some(target)) => {
                self.replace(&change.at, target, Input::Spaced(text))?
            }
            (
                Does::Rename {
                    which, is_one, to, ..
                },
                Some(target),
            ) => match which {
                Some(member) => {
                    self.rename_again(&change.at, target, (member.clone(), *is_one), to)?
                }
                None => self.rename_record(&change.at, target, to, None)?,
            },
            (Does::Delete { gone }, Some(target)) => {
                return self.delete(change.list, target, gone.as_ref()).map(Some);
            }
            (
                Does::Insert {
                    gap,
                    sequence,
                    text,
                    ..
                },
                _,
            ) => {
                let place = Span::new(gap.at, gap.at);
                let fixed = self.fixed(place, Some(change.list))?;
                let on = fixed.as_ref().map_or(self.base, |fixed| &fixed.state);
                let new = (Arc::clone(text), [Part::whole(self.seq, None)].into());
                let difference = self.with_text(on, gap.key(), *sequence, new)?;
                return Ok(Some(self.on_top(fixed, difference)));
            }
            (Does::Bulk(_), _) | (_, None) => return Err(Error::Fault.into()),
        };
        Ok(edited.map(|edited| edited.difference))
    }
}

/// Whether a text has no `:` and no `,` of its own.
fn tells_nothing(text: &[u8], style: &Style) -> bool {
    let is_compact = matches!(style, Style::Line { is_wide: false });
    let Some(text) = std::str::from_utf8(text).ok().filter(|_| is_compact) else {
        return false;
    };
    let spaced = |is_wide| respaced(text, &Style::Line { is_wide }).ok();
    spaced(true).is_some_and(|wide| Some(wide) == spaced(false))
}
