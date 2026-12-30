//! What is pending in the bytes of the file, and how new edits join it.
//!
//! There are three sets: new texts in the place of values and names ([`Put`]), records that
//! are marked deleted ([`Gone`]), and new records in groups, one for each place ([`Group`]).
//! They never overlap, except that anything can lie inside of a deleted record: that is how
//! the record looked when it was deleted.
//!
//! A part of the file is read with its [`Piece`]s. The first set gives them as it is. For
//! the records that go or come in a list [`State::pieces`] works out which commas go or come
//! with them, from what lay beside each in the file. So it does not matter in which order
//! neighbours are deleted.
//!
//! Bulk changes stand beside the sets. What they make of a record is worked out when it is
//! looked at (`settle`), into a state of its own that holds only the record. When a single
//! change comes on top, that becomes a part of the sets, and [`Fixed`] says so.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::sync::Arc;

use crate::overlay::changes::bulk::Bulk;
use crate::overlay::changes::sorted::{Placed, Sorted};
use crate::overlay::{Seen, Splice};
use crate::scan::text::is_space;
use crate::span::Span;

/// The container that a record lies in: where its value starts. `None` is the file itself.
pub(super) type List = Option<u64>;

/// Which value it is, whatever the way to it is by now: where its first byte came from. A
/// value that takes the place of another one goes on being that one: see [`Names`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Which {
    /// It starts there in the file.
    File(u64),
    /// It starts there in the text that the change with this number has brought. A bulk
    /// change brings its text to many places, and `anchor` tells them apart: see
    /// [`Which::anchor`]. For a single change it is 0.
    Text { seq: u64, at: u64, anchor: u64 },
}

impl Which {
    /// A number that stands for this value, and for no other one.
    pub fn anchor(self) -> u64 {
        let (kind, seq, at, anchor) = match self {
            Self::File(at) => (0_u8, 0, at, 0),
            Self::Text { seq, at, anchor } => (1, seq, at, anchor),
        };
        // A bulk change can ask for a million of them.
        let mut hash = DefaultHasher::new();
        (kind, seq, at, anchor).hash(&mut hash);
        hash.finish()
    }

    /// Whether only one value can ever have this name. A bulk change can bring its text to
    /// another value of the same object when earlier changes are taken back.
    fn is_unique(self) -> bool {
        !matches!(self, Self::Text { anchor: 1.., .. })
    }

    /// Whether both are the same place in the text of one change.
    pub fn is_beside(self, other: Self) -> bool {
        let place = |which| match which {
            Self::File(_) => None,
            Self::Text { seq, at, .. } => Some((seq, at)),
        };
        place(self).is_some_and(|own| place(other) == Some(own))
    }
}

/// All that a value is called, the newest first. The last one is that of its own beginning. Each
/// change that puts its text there gives it one more. When an earlier change is taken back, that
/// text can be somewhere else, or be a new member and take the place of nothing. It is still that
/// value: so a later change belongs to it by the newest name that is left.
#[derive(Clone, Debug, Default)]
pub(super) struct Names {
    all: Arc<[Which]>,
    /// Where the text of a bulk change stands in which the value began. `None`: its last name is
    /// that of no other value.
    within: Option<Arc<Brought>>,
}

impl std::ops::Deref for Names {
    type Target = [Which];

    fn deref(&self) -> &[Which] {
        &self.all
    }
}

/// The pairs of [`Brought`] that were compared, by where they are. The value whose place a text took
/// and the object around it can both have begun in one older text, and so on. Each text is looked at
/// once: otherwise there would be more ways to it with each text inside of another.
type Compared = HashSet<(*const Brought, *const Brought)>;

impl PartialEq for Names {
    fn eq(&self, other: &Self) -> bool {
        self.is_equal(other, &mut Compared::new())
    }
}

impl Eq for Names {}

impl<const N: usize> From<[Which; N]> for Names {
    fn from(all: [Which; N]) -> Self {
        Self {
            all: all.into(),
            within: None,
        }
    }
}

impl Names {
    /// Where the names begin that the value had before the text came by which it has the one at
    /// `index`. `None`: that is its beginning.
    fn before(&self, index: usize) -> Option<usize> {
        let mut rest = (index + 1)..self.len();
        rest.find(|at| !self[*at].is_beside(self[index]))
    }

    /// Whether these can be the names of one value at two moments, between which an earlier change
    /// was taken back. Each list counts from a place on.
    /// `known` are the pairs that need no second look: one that cannot be ends all of it.
    fn can_be(&self, from: usize, there: &Self, there_from: usize, known: &mut Compared) -> bool {
        let (own, other) = (&self[from..], &there[there_from..]);
        let (Some(first), Some(other_first)) = (own.last(), other.last()) else {
            return true;
        };
        match (first.is_unique(), other_first.is_unique()) {
            (true, true) => first == other_first,
            (true, false) => other.iter().any(|one| own.contains(one)),
            // It began as a member that a bulk change has added, and goes on being that one when
            // the text takes the place of a value.
            (false, true) => true,
            (false, false) => match (&self.within, &there.within) {
                (Some(own), Some(other)) => own.can_be(other, known),
                _ => true,
            },
        }
    }

    /// The same for a value that is there and has the name at `index`, too. `before` is what the
    /// text with that name has taken the place of there, and `brought` where that text stands.
    fn is_same(
        &self,
        index: usize,
        before: Option<(&Self, usize)>,
        brought: Option<&Brought>,
    ) -> bool {
        if self[index].is_unique() {
            return true;
        }
        match (self.before(index), before) {
            (Some(from), Some((there, there_from))) => {
                self.can_be(from, there, there_from, &mut Compared::new())
            }
            (Some(_), None) => true,
            (None, _) => match (&self.within, brought) {
                (Some(own), Some(other)) => own.can_be(other, &mut Compared::new()),
                _ => true,
            },
        }
    }

    /// Whether a value that begins with this part has one of the texts with these numbers, and can be
    /// this value. It is another one when both began where no other value did.
    pub fn can_have(&self, part: &Part, texts: &BTreeSet<u64>) -> bool {
        // A text that takes the place of a value starts with it.
        if part.from != 0 {
            return false;
        }
        let there = part.replaced();
        let is_of = |one: &Which| matches!(one, Which::Text { seq, .. } if texts.contains(seq));
        if !texts.contains(&part.seq) && !there.is_some_and(|names| names.iter().any(is_of)) {
            return false;
        }
        match (self.last(), there.and_then(|names| names.last())) {
            (Some(own), Some(there)) => own == there || !own.is_unique() || !there.is_unique(),
            _ => true,
        }
    }

    fn is_equal(&self, other: &Self, known: &mut Compared) -> bool {
        self.all == other.all
            && match (&self.within, &other.within) {
                (Some(own), Some(other)) => own.is_equal(other, known),
                (own, other) => own.is_none() && other.is_none(),
            }
    }
}

/// A value can be changed very often, but it keeps not more names: the newest ones, and that of
/// its beginning. The one before is among them, and leads to those before that. In the text of a
/// bulk change each value has one name for each of those of the object around that text.
pub(super) const NAMES_MAX: usize = 32;

/// So many of them: the newest ones, and the last.
fn some_of<T>(mut all: impl ExactSizeIterator<Item = T>, most: usize) -> Vec<T> {
    if all.len() <= most {
        return all.collect();
    }
    let mut some: Vec<T> = all.by_ref().take(most - 1).collect();
    some.extend(all.last());
    some
}

/// The names that a value keeps. Of each text the last one goes on being its name when the object
/// around it, or the value whose place it took, gets another text: it comes from the beginning of
/// that one. So the others of the older texts go first.
fn kept_of(all: &[Which]) -> Vec<Which> {
    let is_last = |at: usize| all.get(at + 1).is_none_or(|next| !next.is_beside(all[at]));
    let lasts = (0..all.len()).filter(|at| is_last(*at)).count();
    let mut others = NAMES_MAX.saturating_sub(lasts);
    let mut kept = Vec::with_capacity(all.len().min(lasts + others));
    for (at, name) in all.iter().enumerate() {
        if is_last(at) {
            kept.push(*name);
        } else if others > 0 {
            others -= 1;
            kept.push(*name);
        }
    }
    some_of(kept.into_iter(), NAMES_MAX)
}

/// To what a change has brought its text.
#[derive(Debug)]
pub(super) struct Brought {
    /// See [`Which::Text`]: one for each name of the object that got the text as a member, or
    /// else of the value whose place it took. None for a single change.
    pub anchors: Box<[u64]>,
    /// The names of the value whose place it took.
    pub replaced: Option<Names>,
    /// The names of the object, when a text has come to it or to what is around it.
    pub around: Option<Names>,
}

impl Brought {
    /// Whether the text can be there for the same value at two moments. A member that it adds
    /// goes on being the value whose place it has taken at another moment.
    fn can_be(&self, there: &Self, known: &mut Compared) -> bool {
        if !known.insert((self, there)) {
            return true;
        }
        let mut is_same = |one: &Option<Names>, other: &Option<Names>| match (one, other) {
            (Some(one), Some(other)) => one.can_be(0, other, 0, known),
            _ => true,
        };
        is_same(&self.replaced, &there.replaced) && is_same(&self.around, &there.around)
    }

    fn is_equal(&self, other: &Self, known: &mut Compared) -> bool {
        if std::ptr::eq(self, other) || !known.insert((self, other)) {
            return true;
        }
        let mut is_same = |one: &Option<Names>, other: &Option<Names>| match (one, other) {
            (Some(one), Some(other)) => one.is_equal(other, known),
            (one, other) => one.is_none() && other.is_none(),
        };
        self.anchors == other.anchors
            && is_same(&self.replaced, &other.replaced)
            && is_same(&self.around, &other.around)
    }
}

impl PartialEq for Brought {
    fn eq(&self, other: &Self) -> bool {
        self.is_equal(other, &mut Compared::new())
    }
}

impl Eq for Brought {}

/// A run of bytes in a new text that came with one change. A text with many edits has very
/// many of them, so they are small.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Part {
    /// Where it starts in the new text. It ends where the next one starts.
    pub start: u64,
    pub seq: u64,
    /// Where it starts in the text of that change.
    pub from: u64,
    /// One for all parts of a text.
    pub brought: Option<Arc<Brought>>,
}

impl Part {
    /// The text of a change as it brought it.
    pub fn whole(seq: u64, replaced: Option<Names>) -> Self {
        let brought = replaced.map(|names| Brought {
            anchors: Box::default(),
            replaced: Some(names),
            around: None,
        });
        Self {
            start: 0,
            seq,
            from: 0,
            brought: brought.map(Arc::new),
        }
    }

    /// The same for a bulk change. `around` are the names of the object, or of the value.
    pub fn of_bulk(seq: u64, around: &Names, replaced: Option<Names>) -> Self {
        let anchors = some_of(around.iter(), NAMES_MAX);
        let brought = Brought {
            anchors: anchors.into_iter().map(|which| which.anchor()).collect(),
            replaced,
            // An object of the file is told by its name alone.
            around: (around.len() > 1 || around.within.is_some()).then(|| around.clone()),
        };
        Self {
            brought: Some(Arc::new(brought)),
            ..Self::whole(seq, None)
        }
    }

    fn anchors(&self) -> &[u64] {
        match &self.brought {
            Some(brought) if !brought.anchors.is_empty() => &brought.anchors,
            _ => &[0],
        }
    }

    /// Whether it is, or has taken the place of, a member that a bulk change with a number below
    /// this one has added.
    pub fn is_new_member(&self, below: u64) -> bool {
        let replaced = self.brought.as_ref().and_then(|one| one.replaced.as_ref());
        match replaced.and_then(|names| names.last()) {
            Some(Which::Text { seq, anchor, .. }) => *seq < below && *anchor != 0,
            Some(Which::File(_)) => false,
            None => self.seq < below && self.anchors()[0] != 0,
        }
    }

    /// The names of the value whose place it took, if this is its beginning.
    fn replaced(&self) -> Option<&Names> {
        self.brought
            .as_ref()?
            .replaced
            .as_ref()
            .filter(|_| self.from == 0)
    }
}

/// A new text with its parts.
pub(super) type Sourced = (Arc<[u8]>, Box<[Part]>);

/// The value that starts at `at` in a text of these parts.
pub(super) fn which_at(parts: &[Part], at: u64) -> Option<Names> {
    let index = parts
        .partition_point(|part| part.start <= at)
        .checked_sub(1)?;
    let part = &parts[index];
    let inside = at - part.start;
    let replaced = part.replaced().filter(|_| inside == 0);
    let own = part.anchors().iter().map(|anchor| Which::Text {
        seq: part.seq,
        at: part.from + inside,
        anchor: *anchor,
    });
    let older = replaced.into_iter().flat_map(|names| names.iter().copied());
    let all: Vec<Which> = own.chain(older).collect();
    let within = match replaced {
        Some(names) => names.within.clone(),
        None => part.brought.clone().filter(|one| !one.anchors.is_empty()),
    };
    Some(Names {
        all: kept_of(&all).into(),
        within,
    })
}

/// Where the value with the name at `index` starts in a text of these parts, which has so many
/// bytes.
pub(super) fn place_of(parts: &[Part], size: u64, names: &Names, index: usize) -> Option<u64> {
    let which = names[index];
    let ends = parts.iter().skip(1).map(|next| next.start).chain([size]);
    parts.iter().zip(ends).find_map(|(part, end)| {
        if let Some(there) = part.replaced()
            && let Some(at) = there.iter().position(|one| *one == which)
        {
            let before = there.before(at).map(|from| (there, from));
            let within = there.within.as_deref().filter(|_| before.is_none());
            if names.is_same(index, before, within) {
                return Some(part.start);
            }
        }
        let Which::Text { seq, at, anchor } = which else {
            return None;
        };
        let inside = at.checked_sub(part.from)?;
        let is_here =
            part.seq == seq && inside < end - part.start && part.anchors().contains(&anchor);
        let brought = part.brought.as_deref();
        let before = brought.and_then(|one| one.replaced.as_ref());
        let before = before.map(|there| (there, 0));
        (is_here && names.is_same(index, before, brought)).then_some(part.start + inside)
    })
}

/// An edit that is about to be joined, with what it brings from where.
#[derive(Clone, Debug)]
pub(super) struct Fresh {
    pub splice: Splice,
    pub parts: Box<[Part]>,
}

impl Fresh {
    /// The text of one change.
    pub fn whole(splice: Splice, part: Part) -> Self {
        Self {
            splice,
            parts: [part].into(),
        }
    }
}

/// A text that is put together of others, with what came from where.
#[derive(Default)]
struct Pieced {
    text: Vec<u8>,
    parts: Vec<Part>,
}

impl Pieced {
    /// Adds the bytes of `span` of a text.
    fn add(&mut self, text: &[u8], parts: &[Part], span: Span) {
        if span.is_empty() {
            return;
        }
        let start = self.text.len() as u64;
        let first = parts.partition_point(|part| part.start <= span.start);
        for part in &parts[first.saturating_sub(1)..] {
            if part.start >= span.end {
                break;
            }
            let cut = span.start.saturating_sub(part.start);
            self.parts.push(Part {
                start: start + (part.start + cut - span.start),
                seq: part.seq,
                from: part.from + cut,
                brought: part.brought.clone(),
            });
        }
        self.text.extend_from_slice(&text[span.range()]);
    }
}

/// A new text in the place of a value or of a name, or members that a bulk change has added.
#[derive(Clone, Debug)]
pub(super) struct Put {
    /// The bytes of the file that go. It is empty for a line without a byte, and for members
    /// that were added: these stand behind the last one of the object, each with the comma
    /// before it.
    pub span: Span,
    pub text: Arc<[u8]>,
    pub parts: Box<[Part]>,
    /// The last change that made it.
    pub seq: u64,
    /// `None` for what a bulk change makes of the bytes that are there.
    pub seen: Option<Seen>,
    /// The size of the file, when this lies in its last line and that has no line end.
    pub tail: Option<u64>,
}

/// What lies beside a record in the file, on one side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    /// The next record of the list: where it ends if it lies before, where it starts if it
    /// lies behind.
    Record(u64),
    /// The bracket: where the inside of the list starts, or ends.
    Bracket(u64),
    /// Nothing that belongs to the list. So for lines, and at a syntax error.
    Nothing,
}

/// A record of the file that is marked deleted.
#[derive(Debug)]
pub(super) struct Gone {
    /// With its name.
    pub span: Span,
    pub list: List,
    pub before: Side,
    pub after: Side,
    pub seq: u64,
    pub seen: Option<Seen>,
    pub tail: Option<u64>,
}

/// A record in which single changes stand on top of bulk changes. What those had made of it
/// is in the sets.
#[derive(Debug)]
pub(super) struct Fixed {
    /// With its name.
    pub span: Span,
    /// So it was with all bulk changes that have a lower number.
    pub seq: u64,
    /// Also with those over the containers in it. Otherwise only with those over the
    /// container of the record, which leave it alone because it is too large.
    pub is_deep: bool,
}

/// The place of the new records that follow one record, or that stand at the start.
#[derive(Clone, Debug)]
pub(super) struct Gap {
    /// The end of that record, or the start of the inside of the list.
    pub at: u64,
    pub list: List,
    /// The offset of that record.
    pub after: Option<u64>,
    /// Its number, when the index knew it.
    pub number: Option<u64>,
    pub before: Side,
    pub behind: Side,
    /// What stands between two records here. Not for lines.
    pub comma: Box<[u8]>,
    /// The white space in a list that is empty.
    pub space: Box<[u8]>,
    /// What the line begins with on which a new record starts. `None` in a file of lines.
    pub lead: Option<Box<[u8]>>,
    pub seen: Seen,
    pub tail: Option<u64>,
}

/// A new record.
#[derive(Debug)]
pub(super) struct New {
    pub text: Arc<[u8]>,
    pub parts: Box<[Part]>,
    /// The last change that made it.
    pub seq: u64,
}

/// A place for a new record. It stays when the record goes, so that what was put in behind
/// it keeps its place, and so does the record if it comes back.
#[derive(Clone, Debug)]
pub(super) struct Slot {
    pub sequence: u64,
    pub new: Option<Arc<New>>,
}

/// All new records of one [`Gap`], in their order.
#[derive(Debug)]
pub(super) struct Group {
    pub gap: Arc<Gap>,
    pub slots: Box<[Slot]>,
}

/// Where a [`Group`] stands. The start of the file and the end of an empty first line are
/// one offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct GapKey {
    pub at: u64,
    pub is_after_record: bool,
}

impl GapKey {
    fn from(at: u64) -> Self {
        Self {
            at,
            is_after_record: false,
        }
    }
}

impl Gap {
    /// Whether new lines of a file stand there, and no values.
    fn is_line(&self) -> bool {
        self.list.is_none() && self.lead.is_none()
    }

    pub fn key(&self) -> GapKey {
        GapKey {
            at: self.at,
            is_after_record: self.after.is_some(),
        }
    }
}

impl Placed for Put {
    type Key = (u64, u64);

    fn key(&self) -> Self::Key {
        (self.span.start, self.span.end)
    }

    fn end(&self) -> u64 {
        self.span.end
    }
}

impl Placed for Gone {
    type Key = u64;

    fn key(&self) -> u64 {
        self.span.start
    }

    fn end(&self) -> u64 {
        self.span.end
    }
}

impl Placed for Fixed {
    type Key = u64;

    fn key(&self) -> u64 {
        self.span.start
    }

    fn end(&self) -> u64 {
        self.span.end
    }
}

impl Placed for Group {
    type Key = GapKey;

    fn key(&self) -> GapKey {
        self.gap.key()
    }

    fn end(&self) -> u64 {
        self.gap.at
    }
}

impl Group {
    /// The records that are there.
    pub fn shown(&self) -> impl Iterator<Item = (u64, &Arc<New>)> {
        self.slots
            .iter()
            .filter_map(|slot| Some((slot.sequence, slot.new.as_ref()?)))
    }

    pub fn is_shown(&self) -> bool {
        self.slots.iter().any(|slot| slot.new.is_some())
    }
}

/// Entries that go and entries that come.
#[derive(Debug)]
pub(super) struct Swap<T> {
    pub out: Box<[Arc<T>]>,
    pub put: Box<[Arc<T>]>,
}

impl<T> Default for Swap<T> {
    fn default() -> Self {
        Self {
            out: Box::default(),
            put: Box::default(),
        }
    }
}

/// The same for a part of the slots of a group.
#[derive(Debug)]
pub(super) struct SlotSwap {
    pub gap: Arc<Gap>,
    /// The first slot that goes or comes.
    pub at: usize,
    pub out: Box<[Slot]>,
    pub put: Box<[Slot]>,
}

/// What lies between two states, so that one is made of the other in both directions.
#[derive(Debug)]
pub(super) enum Difference {
    Parts {
        puts: Swap<Put>,
        gone: Swap<Gone>,
        slots: Vec<SlotSwap>,
        fixed: Swap<Fixed>,
        bulks: Swap<Bulk>,
    },
    /// All goes.
    Everything(State),
}

impl Default for Difference {
    fn default() -> Self {
        Self::Parts {
            puts: Swap::default(),
            gone: Swap::default(),
            slots: Vec::new(),
            fixed: Swap::default(),
            bulks: Swap::default(),
        }
    }
}

impl Difference {
    pub fn of_slots(slots: SlotSwap) -> Self {
        Self::Parts {
            puts: Swap::default(),
            gone: Swap::default(),
            slots: vec![slots],
            fixed: Swap::default(),
            bulks: Swap::default(),
        }
    }

    /// The bulk changes that come or go.
    pub fn bulks(&self) -> Vec<Arc<Bulk>> {
        match self {
            Self::Parts { bulks, .. } => bulks.out.iter().chain(&bulks.put).cloned().collect(),
            Self::Everything(state) => state.bulks.to_vec(),
        }
    }
}

/// All that is pending.
#[derive(Clone)]
pub(super) struct State {
    pub puts: Sorted<Put>,
    pub gone: Sorted<Gone>,
    pub groups: Sorted<Group>,
    pub fixed: Sorted<Fixed>,
    /// In the order of their numbers.
    pub bulks: Arc<[Arc<Bulk>]>,
    /// How many slots all groups have.
    slots: usize,
    /// How many entries lie in a last line without a line end.
    tails: usize,
}

impl Default for State {
    fn default() -> Self {
        Self {
            puts: Sorted::default(),
            gone: Sorted::default(),
            groups: Sorted::default(),
            fixed: Sorted::default(),
            bulks: Arc::new([]),
            slots: 0,
            tails: 0,
        }
    }
}

impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State")
            .field("puts", &self.puts.iter().collect::<Vec<_>>())
            .field("gone", &self.gone.iter().collect::<Vec<_>>())
            .field("groups", &self.groups.iter().collect::<Vec<_>>())
            .field("fixed", &self.fixed.iter().collect::<Vec<_>>())
            .field("bulks", &self.bulks)
            .finish_non_exhaustive()
    }
}

/// A change of the text of a part of the file, worked out.
#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub splice: Splice,
    /// The new records in its text.
    pub news: Vec<NewPart>,
    /// `None`: records go or come in it.
    pub put: Option<Arc<Put>>,
    /// So many bytes at the start of the text of `put` are left out: the comma of a member
    /// that was added to an object whose other ones are gone.
    pub lead: usize,
    /// What was seen around the records that go or come.
    pub seen: Vec<Seen>,
}

/// A new record in the text of a [`Piece`].
#[derive(Clone, Debug)]
pub(super) struct NewPart {
    pub gap: GapKey,
    pub list: List,
    /// The record of the file that it follows.
    pub after: Option<u64>,
    pub sequence: u64,
    pub new: Arc<New>,
    /// Counts from the start of the text.
    pub span: Span,
}

/// What stands in the way of an edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fate {
    /// A record around it, or the record itself, is marked deleted.
    Deleted,
    /// It lay in a value that is another one now.
    Replaced,
}

impl State {
    /// The bytes that the sets take, about, without their entries.
    pub fn bytes(&self) -> u64 {
        self.puts.bytes()
            + self.gone.bytes()
            + self.groups.bytes()
            + self.fixed.bytes()
            + size_of_val(&*self.bulks) as u64
            + (self.slots * size_of::<Slot>()) as u64
    }

    /// Whether something lies in a last line without a line end, or behind it.
    pub fn has_tail(&self) -> bool {
        self.tails > 0
    }

    /// What has become of a container. The file itself is always there.
    pub fn fate_of_list(&self, list: List) -> Option<Fate> {
        let start = list?;
        if self.gone.is_over(start + 1, start) {
            return Some(Fate::Deleted);
        }
        // They do not lie in one another, so only the last one before can reach over it.
        // A name is no container, so it is the value, or one around it.
        self.puts
            .is_over((start, u64::MAX), start)
            .then_some(Fate::Replaced)
    }

    /// What has become of a record of a container that is there.
    pub fn is_deleted(&self, record: u64) -> bool {
        self.gone.get(record).is_some()
    }

    /// Whether a bulk change over a container does nothing: the container is not there when
    /// it is the turn of the change.
    pub fn rests(&self, list: List, seq: u64) -> bool {
        let Some(start) = list else {
            return false;
        };
        let is_gone = |gone: &Gone| gone.seq < seq && gone.span.end > start;
        self.gone.has_before(start + 1, start, is_gone)
            || self.puts.is_over((start, u64::MAX), start)
    }

    /// Whether what a bulk change makes of a record is in the sets already.
    pub fn is_fixed(&self, record: u64, seq: u64) -> bool {
        let holds = |fixed: &Fixed| {
            let is_in = fixed.span.start == record || fixed.is_deep && record < fixed.span.end;
            fixed.seq > seq && is_in
        };
        !self.fixed.is_empty()
            && (self.fixed.get(record).is_some_and(|fixed| holds(fixed))
                || self.fixed.has_before(record, record, holds))
    }

    /// The size of a part of the file as it looks with all but the bulk changes.
    pub fn size_of(&self, span: Span) -> u64 {
        let pieces = self.pieces(span, u64::MAX);
        let (out, put) = pieces.iter().fold((0, 0), |(out, put), piece| {
            let Splice { span, text } = &piece.splice;
            (out + span.len(), put + text.len() as u64)
        });
        span.len() - out + put
    }

    /// A state that has only what lies in `span`, and the same bulk changes. Of a record that
    /// starts there, also that it is deleted.
    pub fn cut(&self, span: Span) -> Self {
        let empty = Self {
            bulks: Arc::clone(&self.bulks),
            ..Self::default()
        };
        let Difference::Parts {
            puts, gone, fixed, ..
        } = self.inside(span)
        else {
            return empty;
        };
        let groups: Vec<Arc<Group>> = self
            .groups
            .from(GapKey::from(span.start + 1))
            .take_while(|group| group.gap.at < span.end)
            .cloned()
            .collect();
        let tails = tails_in(&puts.out, |put| put.tail)
            + tails_in(&gone.out, |gone| gone.tail)
            + tails_in(&groups, |group| group.gap.tail);
        Self {
            puts: empty.puts.with(&[], &puts.out),
            gone: empty.gone.with(&[], &gone.out),
            fixed: empty.fixed.with(&[], &fixed.out),
            slots: groups.iter().map(|group| group.slots.len()).sum(),
            groups: empty.groups.with(&[], &groups),
            bulks: empty.bulks,
            tails,
        }
    }

    /// Everything in this state, in the order of the file.
    pub fn events(&self) -> impl Iterator<Item = Event> {
        let mut puts = self.puts.iter().cloned().map(Event::Put).peekable();
        let mut gone = self.gone.iter().cloned().map(Event::Gone).peekable();
        let mut groups = self.groups.iter().cloned().map(Event::Group).peekable();
        std::iter::from_fn(move || {
            let at = |event: Option<&Event>| event.map_or((u64::MAX, 3), Event::place);
            let (of_put, of_gone) = (at(puts.peek()), at(gone.peek()));
            let of_group = at(groups.peek());
            if of_group < of_gone.min(of_put) {
                groups.next()
            } else if of_gone <= of_put {
                gone.next()
            } else {
                puts.next()
            }
        })
    }

    /// Everything that lies in `span`, as splices in the order of the file. Something that
    /// begins at `limit` or behind it is left out.
    ///
    /// A record that starts where the span does is the one that is looked at. That it is
    /// deleted itself does not count.
    pub fn pieces(&self, span: Span, limit: u64) -> Vec<Piece> {
        let is_before = |at: u64| at < span.end && at < limit;
        let mut puts = self
            .puts
            .from((span.start, span.start))
            .take_while(|put| put.span.start <= span.end && put.span.start < limit)
            .filter(|put| span_holds(span, put.span))
            .peekable();
        let mut gone = self
            .gone
            .from(span.start + 1)
            .take_while(|gone| is_before(gone.span.start))
            .peekable();
        let mut groups = self
            .groups
            .from(GapKey::from(span.start + 1))
            .take_while(|group| is_before(group.gap.at))
            .peekable();
        let mut pieces = Vec::new();
        let mut runs = Runs::default();
        loop {
            let at = |offset: Option<u64>| offset.unwrap_or(u64::MAX);
            let of_group = at(groups.peek().map(|group| group.gap.at));
            let of_gone = at(gone.peek().map(|gone| gone.span.start));
            let of_put = at(puts.peek().map(|put| put.span.start));
            // At one place the new records come first: they stand at the start of the list.
            let next = if of_group <= of_gone.min(of_put) {
                groups.next().map(|group| Event::Group(Arc::clone(group)))
            } else if of_gone <= of_put {
                gone.next().map(|gone| Event::Gone(Arc::clone(gone)))
            } else {
                puts.next().map(|put| Event::Put(Arc::clone(put)))
            };
            let Some(next) = next else {
                break;
            };
            runs.push(next, &mut pieces);
        }
        runs.finish(&mut pieces);
        pieces
    }

    /// Whether anything lies in `span`, as [`pieces`](Self::pieces) sees it.
    pub fn is_touched(&self, span: Span) -> bool {
        let is_put = self
            .puts
            .from((span.start, span.start))
            .take_while(|put| put.span.start <= span.end)
            .any(|put| span_holds(span, put.span));
        is_put
            || self
                .gone
                .from(span.start + 1)
                .next()
                .is_some_and(|gone| gone.span.start < span.end)
            || self
                .groups
                .from(GapKey::from(span.start + 1))
                .take_while(|group| group.gap.at < span.end)
                .any(|group| group.is_shown())
    }

    /// The other state of a step. `is_back` undoes it.
    pub fn with(&self, difference: &Difference, is_back: bool) -> Self {
        let (puts, gone, slots, fixed, bulks) = match difference {
            Difference::Parts {
                puts,
                gone,
                slots,
                fixed,
                bulks,
            } => (puts, gone, slots, fixed, bulks),
            Difference::Everything(state) if is_back => return state.clone(),
            Difference::Everything(_) => return Self::default(),
        };
        let mut tails = self.tails;
        let mut slot_count = self.slots;
        // Each group is taken out and put in once, however many of its slots change.
        let mut groups: BTreeMap<GapKey, (Arc<Gap>, Vec<Slot>)> = BTreeMap::new();
        for swap in slots {
            let (_, slots) = groups.entry(swap.gap.key()).or_insert_with_key(|key| {
                let old = self.groups.get(*key);
                (
                    Arc::clone(old.map_or(&swap.gap, |old| &old.gap)),
                    old.map_or(Vec::new(), |old| old.slots.to_vec()),
                )
            });
            let (out, put) = turned(&swap.out, &swap.put, is_back);
            slots.splice(swap.at..swap.at + out.len(), put.iter().cloned());
            slot_count = slot_count + put.len() - out.len();
        }
        let old_groups: Vec<_> = groups
            .keys()
            .filter_map(|key| self.groups.get(*key).cloned())
            .collect();
        let new_groups: Vec<_> = groups
            .into_values()
            .filter(|(_, slots)| !slots.is_empty())
            .map(|(gap, slots)| {
                Arc::new(Group {
                    gap,
                    slots: slots.into(),
                })
            })
            .collect();
        tails += tails_in(&new_groups, |group| group.gap.tail);
        tails -= tails_in(&old_groups, |group| group.gap.tail);
        let (fixed_out, fixed_put) = turned(&fixed.out, &fixed.put, is_back);
        let (bulks_out, bulks_put) = turned(&bulks.out, &bulks.put, is_back);
        tails += tails_in(bulks_put, |bulk| bulk.tail);
        tails -= tails_in(bulks_out, |bulk| bulk.tail);
        let bulks = if bulks_out.is_empty() && bulks_put.is_empty() {
            Arc::clone(&self.bulks)
        } else {
            let stays = |bulk: &&Arc<Bulk>| bulks_out.iter().all(|out| out.seq != bulk.seq);
            let mut bulks: Vec<_> = self.bulks.iter().filter(stays).cloned().collect();
            bulks.extend_from_slice(bulks_put);
            bulks.sort_by_key(|bulk| bulk.seq);
            bulks.into()
        };
        let (puts_out, puts_put) = turned(&puts.out, &puts.put, is_back);
        let (gone_out, gone_put) = turned(&gone.out, &gone.put, is_back);
        tails += tails_in(puts_put, |put| put.tail) + tails_in(gone_put, |gone| gone.tail);
        tails -= tails_in(puts_out, |put| put.tail) + tails_in(gone_out, |gone| gone.tail);
        Self {
            puts: self.puts.with(puts_out, puts_put),
            gone: self.gone.with(gone_out, gone_put),
            groups: self.groups.with(&old_groups, &new_groups),
            fixed: self.fixed.with(fixed_out, fixed_put),
            bulks,
            slots: slot_count,
            tails,
        }
    }

    /// Everything inside of `span`, to be taken out. The slots of the new records stay. So do
    /// texts that are put in at one of its ends: they are beside it.
    pub fn inside(&self, span: Span) -> Difference {
        let mut all = self.taken_by(&Hull {
            span,
            takes_start: false,
            takes_end: false,
        });
        if let Difference::Parts { fixed, .. } = &mut all {
            fixed.out = self.fixed_in(span).cloned().collect();
        }
        all
    }

    fn fixed_in(&self, span: Span) -> impl Iterator<Item = &Arc<Fixed>> {
        self.fixed
            .from(span.start)
            .take_while(move |fixed| fixed.span.start <= span.end)
            .filter(move |fixed| fixed.span.end <= span.end)
    }

    /// Everything that a new text swallows. When it takes the place of a whole record, what
    /// was fixed for the record stays so.
    pub fn taken_by(&self, hull: &Hull) -> Difference {
        let span = hull.span;
        let puts = self.puts.from((span.start, span.start));
        let gone = self.gone.from(span.start);
        let groups = self.groups.from(GapKey::from(span.start + 1));
        Difference::Parts {
            fixed: Swap {
                out: self
                    .fixed_in(span)
                    .filter(|fixed| fixed.span != span)
                    .cloned()
                    .collect(),
                put: Box::default(),
            },
            bulks: Swap::default(),
            puts: Swap {
                out: puts
                    .take_while(|put| put.span.start <= span.end)
                    .filter(|put| hull.takes(put.span))
                    .cloned()
                    .collect(),
                put: Box::default(),
            },
            gone: Swap {
                out: gone
                    .take_while(|gone| gone.span.start <= span.end)
                    .filter(|gone| gone.span.end <= span.end)
                    .cloned()
                    .collect(),
                put: Box::default(),
            },
            slots: groups
                .take_while(|group| group.gap.at < span.end)
                .filter(|group| group.is_shown())
                .map(|group| SlotSwap {
                    gap: Arc::clone(&group.gap),
                    at: 0,
                    out: group.slots.clone(),
                    put: group.slots.iter().map(Slot::emptied).collect(),
                })
                .collect(),
        }
    }
}

impl Slot {
    /// The place without its record.
    pub fn emptied(&self) -> Self {
        Self {
            sequence: self.sequence,
            new: None,
        }
    }
}

/// What goes and what comes.
pub(super) fn turned<'a, T>(out: &'a [T], put: &'a [T], is_back: bool) -> (&'a [T], &'a [T]) {
    if is_back { (put, out) } else { (out, put) }
}

fn tails_in<T>(entries: &[Arc<T>], tail: impl Fn(&T) -> Option<u64>) -> usize {
    entries.iter().filter(|entry| tail(entry).is_some()).count()
}

/// Whether a new text at `put` changes the value that lies at `value`. See
/// [`Splice::is_in`]; a line without a byte is another one when a text is put there.
pub(super) fn span_holds(value: Span, put: Span) -> bool {
    if put.is_empty() {
        value == put || value.start < put.start && put.start < value.end
    } else {
        value.start <= put.start && put.end <= value.end
    }
}

/// Something that is pending, at its place in the file.
#[derive(Clone, Debug)]
pub(super) enum Event {
    Put(Arc<Put>),
    /// What a bulk change puts there.
    Text(Splice),
    Gone(Arc<Gone>),
    Group(Arc<Group>),
}

impl Event {
    /// Where it comes among the others. New records at the start of a list come before its
    /// first record, and those behind a record without a byte after it.
    pub fn place(&self) -> (u64, u8) {
        match self {
            Self::Put(put) => (put.span.start, 1),
            Self::Text(splice) => (splice.span.start, 1),
            Self::Gone(gone) => (gone.span.start, 1),
            Self::Group(group) => (group.gap.at, if group.gap.after.is_some() { 2 } else { 0 }),
        }
    }
}

/// Makes splices of what is pending, in the order of the file: which commas go and come with
/// records is known only when their neighbours are.
#[derive(Default)]
pub(super) struct Runs {
    run: Option<Run>,
    /// The last record that is deleted. What lies in it goes with it.
    deleted: Option<Span>,
}

impl Runs {
    /// Whether something that starts there lies in a deleted record.
    fn is_deleted(&self, at: u64) -> bool {
        self.deleted.is_some_and(|deleted| at < deleted.end)
    }

    /// The same for a new text. It can stand in a line without a byte.
    fn is_put_deleted(&self, put: Span) -> bool {
        self.is_deleted(put.start) || self.deleted == Some(put)
    }

    /// Takes in the next one, and gives what is settled by it.
    pub fn push(&mut self, event: Event, pieces: &mut Vec<Piece>) {
        match event {
            Event::Group(group) => {
                if self.is_deleted(group.gap.at) || !group.is_shown() {
                    return;
                }
                match &mut self.run {
                    Some(run) if run.holds(&group) => run.news.push(group),
                    _ => pieces.extend(self.run.replace(Run::new(group)).map(Run::piece)),
                }
            }
            Event::Gone(gone) => {
                if self.is_deleted(gone.span.start) {
                    return;
                }
                self.deleted = Some(gone.span);
                match &mut self.run {
                    Some(run) if run.after == Side::Record(gone.span.start) => run.go_on(&gone),
                    _ => pieces.extend(self.run.replace(Run::of_gone(&gone)).map(Run::piece)),
                }
            }
            Event::Put(put) => {
                if self.is_put_deleted(put.span) {
                    return;
                }
                let lead = self.end_run(put.span, pieces, &put.text).unwrap_or(0);
                let text = match lead {
                    0 => Arc::clone(&put.text),
                    lead => put.text[lead..].into(),
                };
                pieces.push(Piece {
                    splice: Splice {
                        span: put.span,
                        text,
                    },
                    news: Vec::new(),
                    put: Some(put),
                    lead,
                    seen: Vec::new(),
                });
            }
            Event::Text(mut splice) => {
                if self.is_put_deleted(splice.span) {
                    return;
                }
                if let Some(lead) = self.end_run(splice.span, pieces, &splice.text) {
                    splice.text = splice.text[lead..].into();
                }
                pieces.push(Piece {
                    splice,
                    news: Vec::new(),
                    put: None,
                    lead: 0,
                    seen: Vec::new(),
                });
            }
        }
    }

    /// Ends the run before a new text at `span`. When all members of an object are gone and
    /// the text adds one, the comma before it goes with them: the answer is its length.
    fn end_run(&mut self, span: Span, pieces: &mut Vec<Piece>, text: &[u8]) -> Option<usize> {
        let mut run = self.run.take()?;
        let lead = match (run.gone, run.before, run.after) {
            (Some(gone), Side::Bracket(_), Side::Bracket(end))
                if span.is_empty() && (gone.end..=end).contains(&span.start) =>
            {
                comma_before(text)
            }
            _ => None,
        };
        if lead.is_some() {
            // The white space at both brackets stays.
            run.after = Side::Record(span.start);
        }
        pieces.push(run.piece());
        lead
    }

    pub fn finish(self, pieces: &mut Vec<Piece>) {
        pieces.extend(self.run.map(Run::piece));
    }
}

/// The size of the comma that a text begins with, and of the white space around it.
fn comma_before(text: &[u8]) -> Option<usize> {
    let spaces = |from: usize| {
        let rest = text[from..].iter();
        from + rest.take_while(|byte| is_space(**byte)).count()
    };
    let comma = spaces(0);
    (text.get(comma) == Some(&b',')).then(|| spaces(comma + 1))
}

/// Records side by side that go, and the new ones between and beside them.
struct Run {
    /// The first and the last one that go.
    gone: Option<Span>,
    news: Vec<Arc<Group>>,
    /// The place, when none goes.
    at: u64,
    before: Side,
    after: Side,
    seen: Vec<Seen>,
}

impl Run {
    fn new(group: Arc<Group>) -> Self {
        Self {
            gone: None,
            at: group.gap.at,
            before: group.gap.before,
            after: group.gap.behind,
            seen: Vec::new(),
            news: vec![group],
        }
    }

    fn of_gone(gone: &Gone) -> Self {
        Self {
            gone: Some(gone.span),
            news: Vec::new(),
            at: gone.span.start,
            before: gone.before,
            after: gone.after,
            seen: gone.seen.iter().cloned().collect(),
        }
    }

    /// Whether a group stands behind the last record that goes.
    fn holds(&self, group: &Group) -> bool {
        self.gone.is_some_and(|gone| gone.end == group.gap.at)
    }

    /// The next record goes, too.
    fn go_on(&mut self, gone: &Gone) {
        let start = self.gone.map_or(gone.span.start, |first| first.start);
        self.gone = Some(Span::new(start, gone.span.end));
        self.after = gone.after;
        self.seen.extend(gone.seen.clone());
    }

    fn piece(mut self) -> Piece {
        let of_news = self.news.iter().map(|group| group.gap.seen.clone());
        self.seen.extend(of_news);
        let mut news = NewText::default();
        let is_lines = self.news.first().is_some_and(|group| group.gap.is_line());
        let span = match (self.gone, self.before, self.after) {
            // Each new line brings its own line end, and those that go take theirs along.
            (Some(gone), _, Side::Record(next)) if is_lines => {
                news.add(&self.news, Commas::Behind);
                Span::new(gone.start, next)
            }
            (Some(gone), ..) if is_lines => {
                news.add(&self.news, Commas::BehindButLast);
                gone
            }
            (Some(gone), ..) if !self.news.is_empty() => {
                news.add(&self.news, Commas::Between);
                gone
            }
            (Some(gone), _, Side::Record(next)) => Span::new(gone.start, next),
            (Some(gone), Side::Record(last), _) => Span::new(last, gone.end),
            (Some(_), Side::Bracket(start), Side::Bracket(end)) => Span::new(start, end),
            (Some(gone), ..) => gone,
            (None, Side::Record(_), _) => {
                news.add(&self.news, Commas::Before);
                Span::new(self.at, self.at)
            }
            (None, _, Side::Record(next)) => {
                news.add(&self.news, Commas::Behind);
                Span::new(next, next)
            }
            (None, ..) => {
                news.add(&self.news, Commas::Between);
                // As for the first member of an object: the white space in an empty list
                // stands before and behind it.
                for group in &self.news {
                    news.text.extend_from_slice(&group.gap.space);
                }
                match self.after {
                    Side::Bracket(end) => Span::new(end, end),
                    _ => Span::new(self.at, self.at),
                }
            }
        };
        Piece {
            splice: Splice {
                span,
                text: news.text.into(),
            },
            news: news.parts,
            put: None,
            lead: 0,
            seen: self.seen,
        }
    }
}

/// Where the commas of new records stand.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Commas {
    Before,
    Between,
    Behind,
    BehindButLast,
}

/// New records as one text.
#[derive(Default)]
struct NewText {
    text: Vec<u8>,
    parts: Vec<NewPart>,
}

impl NewText {
    fn add(&mut self, groups: &[Arc<Group>], commas: Commas) {
        let mut behind: &[u8] = &[];
        for group in groups {
            for (sequence, new) in group.shown() {
                let is_first = self.parts.is_empty();
                self.text.extend_from_slice(std::mem::take(&mut behind));
                if commas == Commas::Before || commas == Commas::Between && !is_first {
                    self.text.extend_from_slice(&group.gap.comma);
                }
                let start = self.text.len() as u64;
                self.text.extend_from_slice(&new.text);
                self.parts.push(NewPart {
                    gap: group.gap.key(),
                    list: group.gap.list,
                    after: group.gap.after,
                    sequence,
                    new: Arc::clone(new),
                    span: Span::new(start, self.text.len() as u64),
                });
                match commas {
                    Commas::Behind => self.text.extend_from_slice(&group.gap.comma),
                    Commas::BehindButLast => behind = &group.gap.comma,
                    Commas::Before | Commas::Between => {}
                }
            }
        }
    }
}

/// The bytes of the file that a new text takes the place of.
#[derive(Clone, Copy, Debug)]
pub(super) struct Hull {
    pub span: Span,
    /// It takes a text along that was put in at its start, before the first byte.
    pub takes_start: bool,
    /// The same at its end.
    pub takes_end: bool,
}

impl Hull {
    /// Whether a new text that was there goes.
    pub fn takes(&self, put: Span) -> bool {
        span_holds(self.span, put)
            || put.is_empty()
                && (self.takes_start && put.start == self.span.start
                    || self.takes_end && put.start == self.span.end)
    }
}

/// Edits of a text with its pieces, as they are in the file.
#[derive(Debug, Default)]
pub(super) struct Joined {
    /// In order. Each takes the place of everything inside of its span.
    pub puts: Vec<Swallowing>,
    /// Edits of new records, in the bytes of their own texts.
    pub news: Vec<(NewPart, Vec<Fresh>)>,
}

/// A new text, and what it takes the place of.
#[derive(Debug)]
pub(super) struct Swallowing {
    pub hull: Hull,
    pub text: Arc<[u8]>,
    pub parts: Box<[Part]>,
}

/// A piece, and where its text lies in the text as it looks now.
struct Shown<'p> {
    piece: &'p Piece,
    text: Span,
}

impl Shown<'_> {
    /// Whether an edit changes the text of this piece, or the place that it takes. One that
    /// only lies beside it does not.
    fn is_met_by(&self, edit: Span) -> bool {
        // Two texts that are put in at one place are one.
        let is_at_same_place = edit.is_empty()
            && self.piece.splice.span.is_empty()
            && self.piece.put.is_some()
            && (edit.start == self.text.start || edit.start == self.text.end);
        is_at_same_place || edit.start < self.text.end && self.text.start < edit.end
    }

    /// The new record that an edit changes and does not leave.
    fn new_around(&self, edit: Span) -> Option<&NewPart> {
        self.piece.news.iter().find(|new| {
            let text = new.span.moved(self.text.start);
            span_holds(text, edit)
        })
    }
}

/// Joins edits with what is there. `pieces` are those of the part of the file at `base`,
/// and the edits count in the text that these make of it. They are in order and do not
/// overlap.
pub(super) fn joined(base: Span, pieces: &[Piece], edits: &[Fresh]) -> Joined {
    let shown: Vec<Shown<'_>> = shown_in(base, pieces)
        .map(|(piece, text)| Shown { piece, text })
        .collect();
    let mut all = Joined::default();
    let mut edits = edits;
    while let Some(first) = edits.first() {
        let first = &first.splice;
        // Edits that meet the same piece belong together, and so do pieces that meet the
        // same edit.
        let from = shown.partition_point(|one| {
            one.text.end < first.span.start
                || one.text.end == first.span.start && !one.is_met_by(first.span)
        });
        let mut to = from;
        let mut count = 0;
        while let Some(edit) = edits.get(count)
            && (count == 0 || to > from && shown[to - 1].is_met_by(edit.splice.span))
        {
            while shown
                .get(to)
                .is_some_and(|one| one.is_met_by(edit.splice.span))
            {
                to += 1;
            }
            count += 1;
        }
        let (together, rest) = edits.split_at(count);
        edits = rest;
        join_some(base, &shown, from..to, together, &mut all);
    }
    all
}

fn join_some(
    base: Span,
    shown: &[Shown<'_>],
    met: std::ops::Range<usize>,
    edits: &[Fresh],
    all: &mut Joined,
) {
    let (Some(first), Some(last)) = (edits.first(), edits.last()) else {
        return;
    };
    let parts_of_first = &first.parts;
    let (first, last) = (&first.splice, &last.splice);
    // Where a place between the pieces lies in the file.
    let in_file = |at: u64, before: usize| match before.checked_sub(1) {
        None => base.start + at,
        Some(index) => {
            let one = &shown[index];
            one.piece.splice.span.end + (at - one.text.end)
        }
    };
    let pieces = &shown[met.clone()];
    let (Some(first_met), Some(last_met)) = (pieces.first(), pieces.last()) else {
        let start = in_file(first.span.start, met.start);
        let hull = Hull {
            span: Span::new(start, start + first.span.len()),
            takes_start: false,
            takes_end: false,
        };
        all.puts.push(Swallowing {
            hull,
            text: Arc::clone(&first.text),
            parts: parts_of_first.clone(),
        });
        return;
    };
    if let [one] = pieces {
        let new_of = |edit: &Fresh| one.new_around(edit.splice.span);
        if edits.iter().all(|edit| new_of(edit).is_some()) {
            for edit in edits {
                let Some(new) = new_of(edit) else { return };
                let start = one.text.start + new.span.start;
                let mut inside = edit.clone();
                let span = &mut inside.splice.span;
                *span = Span::new(span.start - start, span.end - start);
                match all.news.last_mut() {
                    Some((last, edits)) if last.sequence == new.sequence => edits.push(inside),
                    _ => all.news.push((new.clone(), vec![inside])),
                }
            }
            return;
        }
    }
    // What of the text is not in a piece lies in an edit, so all that stays is in pieces.
    let start = first.span.start.min(first_met.text.start);
    let end = last.span.end.max(last_met.text.end);
    let span = Span::new(
        if first.span.start < first_met.text.start {
            in_file(first.span.start, met.start)
        } else {
            first_met.piece.splice.span.start
        },
        if last.span.end > last_met.text.end {
            in_file(last.span.end, met.end)
        } else {
            last_met.piece.splice.span.end
        },
    );
    let (text, parts) = if first.span == Span::new(start, end) {
        (Arc::clone(&first.text), parts_of_first.clone())
    } else {
        let mut all = Pieced::default();
        let stays = |part: Span, all: &mut Pieced| {
            for one in pieces {
                let start = part.start.max(one.text.start);
                let end = part.end.min(one.text.end);
                if start < end {
                    let inside = Span::new(start - one.text.start, end - one.text.start);
                    // Commas come with no change, and no number of one is 0.
                    let of_run = [Part::whole(0, None)];
                    let Some(put) = &one.piece.put else {
                        all.add(&one.piece.splice.text, &of_run, inside);
                        continue;
                    };
                    let lead = one.piece.lead as u64;
                    all.add(&put.text, &put.parts, inside.moved(lead));
                }
            }
        };
        // A comma that is left out as long as the others are gone goes on being there.
        let lead = first_met.piece.lead;
        if let Some(put) = &first_met.piece.put {
            all.add(&put.text, &put.parts, Span::new(0, lead as u64));
        }
        let mut at = start;
        for Fresh { splice, parts } in edits {
            stays(Span::new(at, splice.span.start), &mut all);
            all.add(&splice.text, parts, whole_of(&splice.text));
            at = splice.span.end;
        }
        stays(Span::new(at, end), &mut all);
        (all.text.into(), all.parts.into())
    };
    let hull = Hull {
        span,
        takes_start: first_met.piece.splice.span == Span::new(span.start, span.start),
        takes_end: last_met.piece.splice.span == Span::new(span.end, span.end),
    };
    all.puts.push(Swallowing { hull, text, parts });
}

fn whole_of(text: &[u8]) -> Span {
    Span::new(0, text.len() as u64)
}

/// The text that pieces make of a part of the file, for many questions about it.
pub(super) struct Mapped<'p> {
    base: Span,
    all: Vec<(&'p Piece, Span)>,
}

impl<'p> Mapped<'p> {
    pub fn new(base: Span, pieces: &'p [Piece]) -> Self {
        Self {
            base,
            all: shown_in(base, pieces).collect(),
        }
    }

    /// Where a place of the text is in the file, or the piece that has it, with the place of
    /// its text.
    pub fn place(&self, at: u64) -> Result<u64, (&'p Piece, Span)> {
        let after = self.all.partition_point(|(_, text)| text.start <= at);
        match after.checked_sub(1).map(|index| self.all[index]) {
            Some((piece, text)) if text.contains(at) => Err((piece, text)),
            Some((piece, text)) => Ok(piece.splice.span.end + (at - text.end)),
            None => Ok(self.base.start + at),
        }
    }

    /// Where a value of the file ends whose last byte stands before `end`.
    pub fn end(&self, end: u64) -> u64 {
        let after = self.all.partition_point(|(_, text)| text.start < end);
        match after.checked_sub(1).map(|index| self.all[index]) {
            Some((piece, text)) => piece.splice.span.end + end.saturating_sub(text.end),
            None => self.base.start + end,
        }
    }

    /// The value that starts at `at`.
    pub fn which(&self, at: u64) -> Option<Names> {
        let (piece, text) = match self.place(at) {
            Ok(place) => return Some([Which::File(place)].into()),
            Err(found) => found,
        };
        let inside = at - text.start;
        if let Some(put) = &piece.put {
            return which_at(&put.parts, inside + piece.lead as u64);
        }
        let new = piece.news.iter().find(|new| new.span.contains(inside))?;
        which_at(&new.new.parts, inside - new.span.start)
    }
}

/// The pieces with their places in the text that they make of the part of the file at `base`.
pub(super) fn shown_in(base: Span, pieces: &[Piece]) -> impl Iterator<Item = (&Piece, Span)> {
    let (mut now, mut file) = (0, base.start);
    pieces.iter().map(move |piece| {
        let start = now + piece.splice.span.start - file;
        now = start + piece.splice.text.len() as u64;
        file = piece.splice.span.end;
        (piece, Span::new(start, now))
    })
}

/// The text of a new record after edits that count in it. See [`joined`].
pub(super) fn edited(new: &New, edits: &[Fresh]) -> Sourced {
    let mut all = Pieced::default();
    let mut at = 0;
    for Fresh { splice, parts } in edits {
        all.add(&new.text, &new.parts, Span::new(at, splice.span.start));
        all.add(&splice.text, parts, whole_of(&splice.text));
        at = splice.span.end;
    }
    all.add(&new.text, &new.parts, Span::new(at, new.text.len() as u64));
    (all.text.into(), all.parts.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(one: &Swallowing) -> Arc<Put> {
        Arc::new(Put {
            span: one.hull.span,
            text: Arc::clone(&one.text),
            parts: one.parts.clone(),
            seq: 1,
            seen: None,
            tail: None,
        })
    }

    /// A list with splices that count in it.
    fn spliced<T: Clone>(list: &[T], splices: &[(Span, Vec<T>)]) -> Vec<T> {
        let mut new = list.to_vec();
        for (span, items) in splices.iter().rev() {
            new.splice(span.range(), items.iter().cloned());
        }
        new
    }

    /// Edits of any part of a text, one step after the other, and more than one in a step:
    /// the splices of the first text always make what a plain string becomes. Each byte knows
    /// from where it came, and is found again by that.
    #[test]
    fn joined_edits_are_those_of_a_string() {
        let mut state = 5_u64;
        let mut next = move |below: u64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) % below
        };
        let mut met = 0;
        for case in 0..15_000 {
            let file: Vec<u8> = (0..next(20)).map(|n| b'a' + n as u8).collect();
            let start = next(file.len() as u64 + 1);
            let base = Span::new(start, start + next(file.len() as u64 - start + 1));
            // Each byte with its origin.
            let of_file: Vec<(u8, Vec<Which>)> = (base.start..base.end)
                .map(|at| (file[at as usize], vec![Which::File(at)]))
                .collect();
            let mut plain = of_file.clone();
            let mut state = State::default();
            for step in 0..1 + next(6) {
                let (mut edits, mut at) = (Vec::new(), 0);
                for edit in 0..1 + next(3) {
                    let start = at + next(plain.len() as u64 - at + 1);
                    let end = start + next((plain.len() as u64 - start + 1).min(5));
                    let digit = b'0' + (3 * step + edit) as u8 % 10;
                    let text: Arc<[u8]> = vec![digit; next(4) as usize].into();
                    // Two at one place would have no order. One that does nothing is none, and
                    // one between two values belongs to what is around them.
                    let is_new = edits
                        .last()
                        .is_none_or(|last: &Splice| last.span.end < start);
                    let is_at_border = start == 0 || start == plain.len() as u64;
                    if is_new && !(start == end && (text.is_empty() || is_at_border)) {
                        let span = Span::new(start, end);
                        edits.push(Splice { span, text });
                        at = end;
                    }
                }
                let pieces = state.pieces(base, u64::MAX);
                // Its first byte goes on being another value.
                let first = Which::Text {
                    seq: 100 + step,
                    at: 0,
                    anchor: 7,
                };
                // As a bulk change does it, whose texts are told apart by their anchors.
                let brought = |edit: &Splice| Part {
                    brought: Some(Arc::new(Brought {
                        anchors: [edit.span.start].into(),
                        replaced: Some([first].into()),
                        around: None,
                    })),
                    ..Part::whole(step + 1, None)
                };
                let fresh = edits
                    .iter()
                    .map(|edit| Fresh::whole(edit.clone(), brought(edit)));
                let fresh: Vec<Fresh> = fresh.collect();
                let joined = joined(base, &pieces, &fresh);
                assert!(joined.news.is_empty());
                met += usize::from(!pieces.is_empty() && joined.puts.len() < edits.len());
                for one in &joined.puts {
                    let Difference::Parts { puts, .. } = state.taken_by(&one.hull) else {
                        panic!("a part of it goes");
                    };
                    state.puts = state.puts.with(&puts.out, &[put(one)]);
                }
                let brought_by = |splice: &Splice| {
                    let bytes = (0..).zip(&*splice.text);
                    let bytes = bytes.map(|(at, byte)| {
                        let own = Which::Text {
                            seq: step + 1,
                            at,
                            anchor: splice.span.start,
                        };
                        (*byte, if at == 0 { vec![own, first] } else { vec![own] })
                    });
                    (splice.span, bytes.collect())
                };
                let edits: Vec<_> = edits.iter().map(brought_by).collect();
                plain = spliced(&plain, &edits);
                let pieces = state.pieces(base, u64::MAX);
                assert!(
                    pieces
                        .windows(2)
                        .all(|two| two[0].splice.span.end <= two[1].splice.span.start)
                );
                let all = pieces.iter().map(|piece| {
                    let Splice { span, text } = &piece.splice;
                    let parts = &piece.put.as_ref().expect("no record goes or comes").parts;
                    let size = text.len() as u64;
                    let bytes = (0..size).map(|at| {
                        let names = which_at(parts, at).expect("a part holds it");
                        // The same text can be there more than once, and then it is the first.
                        let place = place_of(parts, size, &names, 0).expect("it is there");
                        assert_eq!(which_at(parts, place).as_ref(), Some(&names));
                        (text[at as usize], names.to_vec())
                    });
                    let span = Span::new(span.start - start, span.end - start);
                    (span, bytes.collect())
                });
                let now = spliced(&of_file, &all.collect::<Vec<_>>());
                assert_eq!(now, plain, "case {case}, step {step}: {edits:?}");
            }
        }
        assert!(met > 400, "edits meet each other too seldom: {met}");
    }

    /// However many bulk changes have put a text in place of one value, it has so many names:
    /// the newest, and that of its own beginning.
    #[test]
    fn a_value_has_so_many_names() {
        let own: Names = [Which::File(7)].into();
        let mut names = own.clone();
        for seq in 1..=1_000 {
            let part = Part::of_bulk(seq, &own, Some(names.clone()));
            names = which_at(&[part], 0).expect("a value");
            let count = usize::try_from(seq).expect("it is small") + 1;
            assert_eq!(names.len(), count.min(NAMES_MAX));
            assert_eq!(names.last(), Some(&Which::File(7)));
            assert!(matches!(names[0], Which::Text { seq: newest, .. } if newest == seq));
        }
        // What is brought into it has a name for each of these, up to its own limit.
        let part = Part::of_bulk(2_000, &names, None);
        let inside = which_at(&[part], 3).expect("a value");
        assert_eq!(inside.len(), NAMES_MAX);
        let last = Which::Text {
            seq: 2_000,
            at: 3,
            anchor: Which::File(7).anchor(),
        };
        assert_eq!(inside.last(), Some(&last));
    }
}
