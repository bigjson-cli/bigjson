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

use std::sync::Arc;

use crate::overlay::changes::sorted::{Placed, Sorted};
use crate::overlay::{Seen, Splice};
use crate::span::Span;

/// The container that a record lies in: where its value starts. `None` is the file itself.
pub(super) type List = Option<u64>;

/// A new text in the place of a value or of a name.
#[derive(Debug)]
pub(super) struct Put {
    /// The bytes of the file that go. It is empty only for a line without a byte.
    pub span: Span,
    pub text: Arc<[u8]>,
    /// The last change that made it.
    pub seq: u64,
    pub seen: Seen,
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
    pub seen: Seen,
    pub tail: Option<u64>,
}

/// The place of the new records that follow one record, or that stand at the start.
#[derive(Debug)]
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
        }
    }
}

impl Difference {
    pub fn of_slots(slots: SlotSwap) -> Self {
        Self::Parts {
            puts: Swap::default(),
            gone: Swap::default(),
            slots: vec![slots],
        }
    }
}

/// All that is pending.
#[derive(Clone, Default)]
pub(super) struct State {
    pub puts: Sorted<Put>,
    pub gone: Sorted<Gone>,
    pub groups: Sorted<Group>,
    /// How many slots all groups have.
    slots: usize,
    /// How many entries lie in a last line without a line end.
    tails: usize,
}

impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State")
            .field("puts", &self.puts.iter().collect::<Vec<_>>())
            .field("gone", &self.gone.iter().collect::<Vec<_>>())
            .field("groups", &self.groups.iter().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

/// A change of the text of a part of the file, worked out.
#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub splice: Splice,
    /// The new records in its text.
    pub news: Vec<NewPart>,
    /// Records go or come in it. Otherwise it is a [`Put`].
    pub is_run: bool,
}

/// A new record in the text of a [`Piece`].
#[derive(Clone, Debug)]
pub(super) struct NewPart {
    pub gap: GapKey,
    pub sequence: u64,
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
            .filter(|group| group.is_shown())
            .peekable();
        let mut pieces = Vec::new();
        let mut run: Option<Run<'_>> = None;
        // What lies in a deleted record goes with it.
        let mut deleted_to = 0;
        loop {
            let at = |offset: Option<u64>| offset.unwrap_or(u64::MAX);
            let of_group = at(groups.peek().map(|group| group.gap.at));
            let of_gone = at(gone.peek().map(|gone| gone.span.start));
            let of_put = at(puts.peek().map(|put| put.span.start));
            // At one place the new records come first: they stand at the start of the list.
            if of_group <= of_gone.min(of_put)
                && let Some(group) = groups.next()
            {
                if group.gap.at < deleted_to {
                    continue;
                }
                match &mut run {
                    Some(run) if run.holds(group) => run.news.push(group),
                    _ => pieces.extend(run.replace(Run::new(group)).map(Run::piece)),
                }
            } else if of_gone <= of_put
                && let Some(gone) = gone.next()
            {
                if gone.span.start < deleted_to {
                    continue;
                }
                deleted_to = gone.span.end;
                match &mut run {
                    Some(run) if run.after == Side::Record(gone.span.start) => run.go_on(gone),
                    _ => pieces.extend(run.replace(Run::of_gone(gone)).map(Run::piece)),
                }
            } else if let Some(put) = puts.next() {
                if put.span.start < deleted_to {
                    continue;
                }
                pieces.extend(run.take().map(Run::piece));
                pieces.push(Piece {
                    splice: Splice {
                        span: put.span,
                        text: Arc::clone(&put.text),
                    },
                    news: Vec::new(),
                    is_run: false,
                });
            } else {
                break;
            }
        }
        pieces.extend(run.map(Run::piece));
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
        let (puts, gone, slots) = match difference {
            Difference::Parts { puts, gone, slots } => (puts, gone, slots),
            Difference::Everything(state) if is_back => return state.clone(),
            Difference::Everything(_) => return Self::default(),
        };
        let mut tails = self.tails;
        let mut groups = self.groups.clone();
        let mut slot_count = self.slots;
        for swap in slots {
            let key = swap.gap.key();
            let old = groups.get(key).cloned();
            let (out, put) = turned(&swap.out, &swap.put, is_back);
            let mut slots = old.as_ref().map_or(Vec::new(), |old| old.slots.to_vec());
            slots.splice(swap.at..swap.at + out.len(), put.iter().cloned());
            slot_count = slot_count + put.len() - out.len();
            let new = (!slots.is_empty()).then(|| {
                Arc::new(Group {
                    gap: Arc::clone(old.as_ref().map_or(&swap.gap, |old| &old.gap)),
                    slots: slots.into(),
                })
            });
            tails += tails_in(new.as_slice(), |group| group.gap.tail);
            tails -= tails_in(old.as_slice(), |group| group.gap.tail);
            groups = groups.with(old.as_slice(), new.as_slice());
        }
        let (puts_out, puts_put) = turned(&puts.out, &puts.put, is_back);
        let (gone_out, gone_put) = turned(&gone.out, &gone.put, is_back);
        tails += tails_in(puts_put, |put| put.tail) + tails_in(gone_put, |gone| gone.tail);
        tails -= tails_in(puts_out, |put| put.tail) + tails_in(gone_out, |gone| gone.tail);
        Self {
            puts: self.puts.with(puts_out, puts_put),
            gone: self.gone.with(gone_out, gone_put),
            groups,
            slots: slot_count,
            tails,
        }
    }

    /// Everything inside of `span`, to be taken out. The slots of the new records stay. So do
    /// texts that are put in at one of its ends: they are beside it.
    pub fn inside(&self, span: Span) -> Difference {
        self.taken_by(&Hull {
            span,
            takes_start: false,
            takes_end: false,
        })
    }

    /// Everything that a new text swallows.
    pub fn taken_by(&self, hull: &Hull) -> Difference {
        let span = hull.span;
        let is_taken = |put: Span| {
            span_holds(span, put)
                || put.is_empty()
                    && (hull.takes_start && put.start == span.start
                        || hull.takes_end && put.start == span.end)
        };
        let puts = self.puts.from((span.start, span.start));
        let gone = self.gone.from(span.start);
        let groups = self.groups.from(GapKey::from(span.start + 1));
        Difference::Parts {
            puts: Swap {
                out: puts
                    .take_while(|put| put.span.start <= span.end)
                    .filter(|put| is_taken(put.span))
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

/// Records side by side that go, and the new ones between and beside them.
struct Run<'s> {
    /// The first and the last one that go.
    gone: Option<Span>,
    news: Vec<&'s Arc<Group>>,
    /// The place, when none goes.
    at: u64,
    before: Side,
    after: Side,
}

impl<'s> Run<'s> {
    fn new(group: &'s Arc<Group>) -> Self {
        Self {
            gone: None,
            news: vec![group],
            at: group.gap.at,
            before: group.gap.before,
            after: group.gap.behind,
        }
    }

    fn of_gone(gone: &Gone) -> Self {
        Self {
            gone: Some(gone.span),
            news: Vec::new(),
            at: gone.span.start,
            before: gone.before,
            after: gone.after,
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
    }

    fn piece(self) -> Piece {
        let mut news = NewText::default();
        let span = match (self.gone, self.before, self.after) {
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
            is_run: true,
        }
    }
}

/// Where the commas of new records stand.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Commas {
    Before,
    Between,
    Behind,
}

/// New records as one text.
#[derive(Default)]
struct NewText {
    text: Vec<u8>,
    parts: Vec<NewPart>,
}

impl NewText {
    fn add(&mut self, groups: &[&Arc<Group>], commas: Commas) {
        for group in groups {
            for (sequence, new) in group.shown() {
                let is_first = self.parts.is_empty();
                if commas == Commas::Before || commas == Commas::Between && !is_first {
                    self.text.extend_from_slice(&group.gap.comma);
                }
                let start = self.text.len() as u64;
                self.text.extend_from_slice(&new.text);
                self.parts.push(NewPart {
                    gap: group.gap.key(),
                    sequence,
                    span: Span::new(start, self.text.len() as u64),
                });
                if commas == Commas::Behind {
                    self.text.extend_from_slice(&group.gap.comma);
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

/// Edits of a text with its pieces, as they are in the file.
#[derive(Debug, Default)]
pub(super) struct Joined {
    /// In order. Each takes the place of everything inside of its span.
    pub puts: Vec<(Hull, Arc<[u8]>)>,
    /// Edits of new records, in the bytes of their own texts.
    pub news: Vec<(NewPart, Vec<Splice>)>,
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
            && !self.piece.is_run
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
pub(super) fn joined(base: Span, pieces: &[Piece], edits: &[Splice]) -> Joined {
    let mut size = 0;
    let mut at = base.start;
    let shown: Vec<Shown<'_>> = pieces
        .iter()
        .map(|piece| {
            let Splice { span, text } = &piece.splice;
            let start = size + span.start - at;
            size = start + text.len() as u64;
            at = span.end;
            let text = Span::new(start, size);
            Shown { piece, text }
        })
        .collect();
    let mut all = Joined::default();
    let mut edits = edits;
    while let Some(first) = edits.first() {
        // Edits that meet the same piece belong together, and so do pieces that meet the
        // same edit.
        let from = shown.partition_point(|one| {
            one.text.end < first.span.start
                || one.text.end == first.span.start && !one.is_met_by(first.span)
        });
        let mut to = from;
        let mut count = 0;
        while let Some(edit) = edits.get(count)
            && (count == 0 || to > from && shown[to - 1].is_met_by(edit.span))
        {
            while shown.get(to).is_some_and(|one| one.is_met_by(edit.span)) {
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
    edits: &[Splice],
    all: &mut Joined,
) {
    let (Some(first), Some(last)) = (edits.first(), edits.last()) else {
        return;
    };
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
        all.puts.push((hull, Arc::clone(&first.text)));
        return;
    };
    if let [one] = pieces {
        let new_of = |edit: &Splice| one.new_around(edit.span);
        if edits.iter().all(|edit| new_of(edit).is_some()) {
            for edit in edits {
                let Some(new) = new_of(edit) else { return };
                let start = one.text.start + new.span.start;
                let inside = Splice {
                    span: Span::new(edit.span.start - start, edit.span.end - start),
                    text: Arc::clone(&edit.text),
                };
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
    let text = if first.span == Span::new(start, end) {
        Arc::clone(&first.text)
    } else {
        let mut text = Vec::new();
        let stays = |part: Span, text: &mut Vec<u8>| {
            for one in pieces {
                let start = part.start.max(one.text.start);
                let end = part.end.min(one.text.end);
                if start < end {
                    let inside = Span::new(start - one.text.start, end - one.text.start);
                    text.extend_from_slice(&one.piece.splice.text[inside.range()]);
                }
            }
        };
        let mut at = start;
        for edit in edits {
            stays(Span::new(at, edit.span.start), &mut text);
            text.extend_from_slice(&edit.text);
            at = edit.span.end;
        }
        stays(Span::new(at, end), &mut text);
        text.into()
    };
    let hull = Hull {
        span,
        takes_start: first_met.piece.splice.span == Span::new(span.start, span.start),
        takes_end: last_met.piece.splice.span == Span::new(span.end, span.end),
    };
    all.puts.push((hull, text));
}

/// A text with splices that count in it.
pub(super) fn spliced(text: &[u8], splices: &[Splice]) -> Vec<u8> {
    let (mut new, mut at) = (Vec::with_capacity(text.len()), 0);
    for splice in splices {
        let span = splice.span.range();
        new.extend_from_slice(&text[at..span.start]);
        new.extend_from_slice(&splice.text);
        at = span.end;
    }
    new.extend_from_slice(&text[at..]);
    new
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen() -> Seen {
        Seen {
            span: Span::default(),
            hash: [0; 32],
        }
    }

    fn put(span: Span, text: &Arc<[u8]>) -> Arc<Put> {
        Arc::new(Put {
            span,
            text: Arc::clone(text),
            seq: 1,
            seen: seen(),
            tail: None,
        })
    }

    /// Edits of any part of a text, one step after the other, and more than one in a step:
    /// the splices of the first text always make what a plain string becomes.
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
            let mut plain = file[base.range()].to_vec();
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
                let joined = joined(base, &pieces, &edits);
                assert!(joined.news.is_empty());
                met += usize::from(!pieces.is_empty() && joined.puts.len() < edits.len());
                for (hull, text) in &joined.puts {
                    let Difference::Parts { puts, .. } = state.taken_by(hull) else {
                        panic!("a part of it goes");
                    };
                    state.puts = state.puts.with(&puts.out, &[put(hull.span, text)]);
                }
                plain = spliced(&plain, &edits);
                let pieces = state.pieces(base, u64::MAX);
                let splices: Vec<Splice> = pieces.into_iter().map(|one| one.splice).collect();
                assert!(
                    splices
                        .windows(2)
                        .all(|two| two[0].span.end <= two[1].span.start)
                );
                let all = splices.iter().map(|splice| Splice {
                    span: Span::new(splice.span.start - start, splice.span.end - start),
                    text: Arc::clone(&splice.text),
                });
                let now = spliced(&file[base.range()], &all.collect::<Vec<_>>());
                assert_eq!(now, plain, "case {case}, step {step}: {edits:?}");
            }
        }
        assert!(met > 400, "edits meet each other too seldom: {met}");
    }
}
