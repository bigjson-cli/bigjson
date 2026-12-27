//! What the bulk changes make of a part of the file.
//!
//! A bulk change is an action with a set of records. Here it is worked out for one record, on
//! top of what lies in it already and in the order of the numbers, into a state that holds
//! only this record. Whoever reads that state needs to know nothing of bulk changes.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use crate::cancel::Cancel;
use crate::container::{Container, Direction, End, LongRecords, Place as At, Query, Record, Walk};
use crate::error::Error;
use crate::kind::FileKind;
use crate::limits::{CURRENT_SPLICES_MAX, TESTED_RECORD_MAX_BYTES};
use crate::overlay::changes::Action;
use crate::overlay::changes::bulk::{Bulk, Stands, record_around, text_with};
use crate::overlay::changes::join::{
    Difference, Fixed, Fresh, Gone, Group, Hull, Joined, List, Mapped, New, Part, Piece, Put, Side,
    Slot, SlotSwap, State, Swallowing, Swap, edited, joined,
};
use crate::overlay::changes::read::{read, side_before, side_behind};
use crate::overlay::changes::single::Tail;
use crate::overlay::changes::sorted::{Placed, Sorted};
use crate::overlay::{Current, Seen, Splice};
use crate::scan::machine::{Machine, Step};
use crate::source::ReadAt;
use crate::span::Span;

/// A record of the file.
#[derive(Clone, Copy, Debug)]
pub(super) struct Of {
    pub list: List,
    /// With its name.
    pub start: u64,
    pub text: Span,
    pub stands: Stands,
}

impl Of {
    /// `None` when its end is not known yet.
    pub fn record(list: List, record: &Record) -> Option<Self> {
        Some(Self {
            list,
            start: record.start,
            text: record.text()?,
            stands: Stands::Number(record.number.exact()),
        })
    }

    pub fn span(&self) -> Span {
        Span::new(self.start, self.text.end)
    }
}

/// Gets a record, and its text in the file if that was read.
pub(super) type Each<'e> = dyn FnMut(&Of, Option<&[u8]>) -> Result<(), Error> + 'e;

/// What the result is for.
#[derive(Clone, Copy)]
pub(super) enum Purpose<'a> {
    /// Somebody looks at it.
    Look,
    /// A change is made on top of it. It says from where each byte came.
    View,
    /// It is written to a file. What single changes have seen is compared where a bulk change
    /// takes their place.
    Write {
        file: &'a dyn ReadAt,
        kind: FileKind,
    },
    /// It becomes a part of the sets. It says the same, and what was seen.
    Fix { file: &'a dyn ReadAt, tail: Tail },
}

/// What bulk changes make of one record.
pub(super) enum Outcome {
    /// It is as it was before them.
    Nothing,
    /// Nothing was in it, and these are in it now. They count in the file.
    Splices(Vec<Splice>),
    /// All that lies in it now.
    State(State),
}

/// Works out bulk changes.
#[derive(Clone, Copy)]
pub(super) struct Settling<'a> {
    pub purpose: Purpose<'a>,
    /// Only those with a lower number.
    pub below: u64,
    pub cancel: &'a Cancel,
}

/// The records around a part of the file that bulk changes have in their sets.
#[derive(Default)]
pub(super) struct Around {
    /// The outermost one whose text a bulk change can change. All that lies in it is worked
    /// out together.
    pub unit: Option<Of>,
    /// Those that are too large for it.
    pub too_large: Vec<Of>,
    /// A bulk change has marked one of them deleted.
    pub is_deleted: bool,
}

impl<'a> Settling<'a> {
    /// For somebody who looks at the records as they are now.
    pub fn to_look(cancel: &'a Cancel) -> Self {
        Self {
            purpose: Purpose::Look,
            below: u64::MAX,
            cancel,
        }
    }

    fn go_on(&self) -> Result<(), Error> {
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(())
    }

    /// The bulk changes that count, over containers of a kind, in runs over one container.
    fn runs<'s>(
        &self,
        state: &'s State,
        is_wanted: impl Fn(&Bulk) -> bool,
    ) -> Vec<Vec<&'s Arc<Bulk>>> {
        let mut runs: Vec<Vec<&Arc<Bulk>>> = Vec::new();
        for bulk in &*state.bulks {
            if bulk.seq >= self.below || !is_wanted(bulk) || state.rests(bulk.list, bulk.seq) {
                continue;
            }
            match runs.last_mut() {
                Some(run) if run[0].list == bulk.list => run.push(bulk),
                _ => runs.push(vec![bulk]),
            }
        }
        runs
    }

    /// Those of `bulks`, which are over the container of a record, that do something with it. A
    /// record that is too large for them, or in which bulk changes over a list have too many
    /// records, is only deleted.
    pub fn on_record<'b>(
        &self,
        state: &State,
        bulks: &[&'b Arc<Bulk>],
        of: &Of,
    ) -> Result<Vec<&'b Arc<Bulk>>, Error> {
        let mut on = self.on(state, bulks, of.start, of.stands)?;
        if on.iter().all(|bulk| bulk.is_delete()) {
            return Ok(on);
        }
        let is_plain = of.text.len() <= TESTED_RECORD_MAX_BYTES && !state.is_touched(of.text);
        if !is_plain && state.size_of(of.text) > TESTED_RECORD_MAX_BYTES {
            on.retain(|bulk| bulk.is_delete());
        } else {
            on.retain(|bulk| bulk.is_delete() || !is_crowded(state, of.text, bulk.seq, None));
        }
        Ok(on)
    }

    /// Those of `bulks` that have a record in their set and were not worked out there yet.
    fn on<'b>(
        &self,
        state: &State,
        bulks: &[&'b Arc<Bulk>],
        start: u64,
        stands: Stands,
    ) -> Result<Vec<&'b Arc<Bulk>>, Error> {
        let mut on = Vec::new();
        for bulk in bulks {
            if !state.is_fixed(start, bulk.seq) && bulk.holds(start, stands, self.cancel)? {
                on.push(*bulk);
            }
        }
        Ok(on)
    }

    /// The records around a place that bulk changes have in their sets, but for the container
    /// `inside`: its records do not count.
    pub fn around(
        &self,
        state: &State,
        place: Span,
        inside: Option<List>,
    ) -> Result<Around, Error> {
        let mut around = Around::default();
        let mut known: Vec<List> = Vec::new();
        for bulk in &*state.bulks {
            let extent = bulk.extent();
            // A container without a start is the file: its first record can start with it.
            let holds =
                bulk.list.is_none_or(|start| start < place.start) && place.start < extent.end;
            if bulk.seq >= self.below
                || !holds
                || inside == Some(bulk.list)
                || known.contains(&bulk.list)
            {
                continue;
            }
            known.push(bulk.list);
            let record = record_around(&*bulk.at.container, place, self.cancel)?;
            let Some(record) = record.and_then(|record| Of::record(bulk.list, &record)) else {
                continue;
            };
            let same: Vec<&Arc<Bulk>> = state
                .bulks
                .iter()
                .filter(|one| {
                    one.list == bulk.list && one.seq < self.below && !state.rests(one.list, one.seq)
                })
                .collect();
            let all = self.on(state, &same, record.start, record.stands)?;
            let on = self.on_record(state, &same, &record)?;
            around.is_deleted |= on.iter().any(|bulk| bulk.is_delete());
            if on.iter().all(|bulk| bulk.is_delete()) {
                if on.len() < all.len() {
                    around.too_large.push(record);
                }
            } else if around.unit.is_none_or(|unit| record.start < unit.start) {
                around.unit = Some(record);
            }
        }
        Ok(around)
    }

    /// A record as the bulk changes leave it that have it in their set, and those over the
    /// containers in it: the part of the state in it, worked out. `None`: they change nothing.
    /// Containers that begin at `limit` or behind it are left out. `raw` is the text of the
    /// record in the file, if somebody has read it.
    pub fn record(
        &self,
        state: &State,
        of: &Of,
        raw: Option<&[u8]>,
        limit: u64,
    ) -> Result<Option<State>, Error> {
        let is_inside = |list: List| {
            list.is_some_and(|start| of.text.start <= start && start < of.text.end.min(limit))
        };
        let is_wanted = |bulk: &Bulk| bulk.list == of.list || is_inside(bulk.list);
        if !state.bulks.iter().any(|bulk| is_wanted(bulk)) {
            return Ok(None);
        }
        let mut local: Option<State> = None;
        for run in self.runs(state, is_wanted) {
            if run[0].list == of.list {
                let on = self.on_record(state, &run, of)?;
                if !on.is_empty() {
                    let before = local.take().unwrap_or_else(|| state.cut(of.span()));
                    local = Some(self.acts(before, of, &on, (raw, false))?);
                }
            } else {
                let before = local.take().unwrap_or_else(|| state.cut(of.span()));
                local = Some(self.inner(state, before, &run, of, limit)?);
            }
        }
        Ok(local)
    }

    /// The same for many records, one after the other: most have nothing in them, and no
    /// container inside of them has bulk changes. Then the text alone tells what comes out.
    pub fn outcome(&self, state: &State, of: &Of, raw: Option<&[u8]>) -> Result<Outcome, Error> {
        let mut on: Vec<&Arc<Bulk>> = Vec::new();
        let mut is_plain = true;
        for bulk in &*state.bulks {
            if bulk.list.is_some_and(|start| of.text.contains(start)) && bulk.list != of.list {
                is_plain = false;
                break;
            }
            if bulk.list == of.list
                && bulk.seq < self.below
                && !state.is_fixed(of.start, bulk.seq)
                && bulk.holds(of.start, of.stands, self.cancel)?
            {
                on.push(bulk);
            }
        }
        is_plain &= of.text.len() <= TESTED_RECORD_MAX_BYTES;
        if is_plain && on.is_empty() {
            return Ok(Outcome::Nothing);
        }
        if let (true, Some(raw)) = (is_plain, raw)
            && !on.iter().any(|bulk| bulk.is_delete())
            && !state.is_deleted(of.start)
            && !state.is_touched(of.text)
        {
            let splices = self.acts_on_text(of, &on, raw)?;
            return Ok(if splices.is_empty() {
                Outcome::Nothing
            } else {
                Outcome::Splices(splices)
            });
        }
        let state = self.record(state, of, raw, u64::MAX)?;
        Ok(state.map_or(Outcome::Nothing, Outcome::State))
    }

    /// The splices in the file that bulk changes make of a record in which nothing else lies.
    fn acts_on_text(
        &self,
        of: &Of,
        bulks: &[&Arc<Bulk>],
        raw: &[u8],
    ) -> Result<Vec<Splice>, Error> {
        let mut pieces: Vec<Piece> = Vec::new();
        let mut text: Option<Vec<u8>> = None;
        for (index, bulk) in bulks.iter().enumerate() {
            self.go_on()?;
            let now = text.as_deref().unwrap_or(raw);
            let Some(mut splices) = bulk.act(now, self.cancel)? else {
                continue;
            };
            let is_last = index + 1 == bulks.len();
            if is_last && pieces.is_empty() {
                for splice in &mut splices {
                    splice.span = splice.span.moved(of.text.start);
                }
                return Ok(splices);
            }
            let after = (!is_last).then(|| text_with(now, &splices));
            let whole = |splice| Fresh::whole(splice, Part::whole(bulk.seq, None));
            let fresh: Vec<Fresh> = splices.into_iter().map(whole).collect();
            let puts = joined(of.text, &pieces, &fresh).puts;
            // Both are in order, and there can be very many.
            let mut old = std::mem::take(&mut pieces).into_iter().peekable();
            for Swallowing { hull, text, parts } in puts {
                let span = hull.span;
                let is_before = |piece: &Piece| {
                    let one = piece.splice.span;
                    !hull.takes(one) && (one.start, one.end) < (span.start, span.end)
                };
                while let Some(piece) = old.next_if(is_before) {
                    pieces.push(piece);
                }
                while old.next_if(|piece| hull.takes(piece.splice.span)).is_some() {}
                if span.is_empty() && text.is_empty() {
                    continue;
                }
                let put = Put {
                    span,
                    text: Arc::clone(&text),
                    parts,
                    seq: bulk.seq,
                    seen: None,
                    tail: None,
                };
                pieces.push(Piece {
                    splice: Splice { span, text },
                    news: Vec::new(),
                    put: Some(Arc::new(put)),
                    lead: 0,
                    seen: Vec::new(),
                });
            }
            pieces.extend(old);
            text = after;
        }
        Ok(pieces.into_iter().map(|piece| piece.splice).collect())
    }

    /// Bulk changes over one container in a record.
    fn inner(
        &self,
        state: &State,
        local: State,
        run: &[&Arc<Bulk>],
        of: &Of,
        limit: u64,
    ) -> Result<State, Error> {
        let list = run[0].list;
        let run: Vec<&Arc<Bulk>> = run
            .iter()
            .filter(|bulk| !local.rests(list, bulk.seq))
            .copied()
            .collect();
        if run.is_empty() {
            return Ok(local);
        }
        let mut all = Swaps::default();
        let mut texts = SharedTexts::default();
        let mut count = 0;
        let within = Span::new(of.text.start, of.text.end.min(limit));
        self.each(&run, within, &mut |record, raw| {
            let on = self.on(state, &run, record.start, record.stands)?;
            if on.is_empty() {
                return Ok(());
            }
            let (before_len, first_put) = (all.len(), all.puts_put.len());
            if !self.set_or_delete(&local, record, &on, raw, &mut all)? {
                let before = local.cut(record.span());
                let after = self.acts(before.clone(), record, &on, (raw, true))?;
                all.add(difference(&before, &after));
            }
            count += all.len() - before_len;
            texts.share(&mut all.puts_put[first_put..]);
            // The writer is not kept waiting for a record that nobody can open.
            if matches!(self.purpose, Purpose::Write { .. }) {
                return Ok(());
            }
            check_count(count)
        })?;
        Ok(local.with(&all.difference(), false))
    }

    /// The short way for most records of a large set: nothing is in them, and bulk changes only
    /// set values, or one deletes the record. `false`: it has to go the long way.
    fn set_or_delete(
        &self,
        local: &State,
        of: &Of,
        bulks: &[&Arc<Bulk>],
        raw: Option<&[u8]>,
        all: &mut Swaps,
    ) -> Result<bool, Error> {
        let needs_origins = matches!(self.purpose, Purpose::View | Purpose::Fix { .. });
        if needs_origins || local.is_deleted(of.start) || local.is_touched(of.text) {
            return Ok(false);
        }
        if let [bulk] = bulks
            && bulk.is_delete()
        {
            all.gone_put.push(Arc::new(self.gone(bulk, of, true)?));
            return Ok(true);
        }
        let is_set = |bulk: &&Arc<Bulk>| matches!(bulk.action, Action::Set { .. });
        let (true, Some(raw)) = (bulks.iter().all(is_set), raw) else {
            return Ok(false);
        };
        let seq = bulks.last().map_or(0, |bulk| bulk.seq);
        for Splice { span, text } in self.acts_on_text(of, bulks, raw)? {
            all.puts_put.push(Arc::new(Put {
                span,
                text,
                parts: Box::default(),
                seq,
                seen: None,
                tail: None,
            }));
        }
        Ok(true)
    }

    /// All records that start in a part of the file and lie in a chunk in which one of the
    /// bulk changes has some.
    pub fn each(&self, run: &[&Arc<Bulk>], within: Span, each: &mut Each<'_>) -> Result<(), Error> {
        let Some(first) = run.first() else {
            return Ok(());
        };
        let container = &first.at.container;
        // Not those of whoever is at work with the record around: it can hold them.
        let (alone, long) = (Mutex::new(()), LongRecords::default());
        let _awake = long.stay_awake();
        let from = container.chunk_at(within.start).unwrap_or(0);
        for index in from..container.chunks().known {
            let Some(chunk) = container.chunk(index) else {
                break;
            };
            if chunk.span.start >= within.end {
                break;
            }
            if !run.iter().any(|bulk| bulk.is_in(chunk.span)) {
                continue;
            }
            self.go_on()?;
            let how = Walk {
                cancel: self.cancel,
                alone: &alone,
                long: &long,
            };
            let mut is_over = false;
            let walked = container.walk(&chunk, how, &mut |walked| {
                let record = &walked.record;
                is_over |= record.start >= within.end;
                if is_over || record.start < within.start {
                    return Ok(());
                }
                let text = record.text().ok_or(Error::Fault)?;
                let of = Of {
                    list: first.list,
                    start: record.start,
                    text,
                    stands: Stands::InChunk(chunk.span.start, walked.position),
                };
                each(&of, walked.text)
            });
            walked?;
        }
        Ok(())
    }

    /// Bulk changes that have one record in their set, one after the other, on top of what
    /// lies in it.
    pub fn acts(
        &self,
        mut local: State,
        of: &Of,
        bulks: &[&Arc<Bulk>],
        (raw, is_inner): (Option<&[u8]>, bool),
    ) -> Result<State, Error> {
        let mut text: Option<Vec<u8>> = None;
        let deleted = local.gone.get(of.start).cloned();
        for bulk in bulks {
            self.go_on()?;
            let gone = local.gone.get(of.start);
            if gone.is_some_and(|gone| gone.seq < bulk.seq) {
                break;
            }
            if bulk.is_delete() {
                if gone.is_none() {
                    let mut all = Swaps::default();
                    all.gone_put.push(Arc::new(self.gone(bulk, of, is_inner)?));
                    local = local.with(&all.difference(), false);
                }
                continue;
            }
            let pieces = local.pieces(of.text, u64::MAX);
            let now = match &text {
                Some(text) => text.as_slice(),
                None => match raw.filter(|_| pieces.is_empty()) {
                    Some(raw) => raw,
                    None => {
                        let bytes = bulk.at.container.bytes();
                        match self.text_now(bytes, of.text, &pieces)? {
                            Some(read) => text.insert(read),
                            None => continue,
                        }
                    }
                },
            };
            let Some(splices) = bulk.act(now, self.cancel)? else {
                continue;
            };
            // Only when another one follows.
            let after =
                (bulks.len() > 1 || cfg!(debug_assertions)).then(|| text_with(now, &splices));
            let (splices, out) = self.members_out(&local, (of, bulk), now, &pieces, splices)?;
            let fresh = match self.purpose {
                Purpose::View | Purpose::Fix { .. } => {
                    let mapped = Mapped::new(of.text, &pieces);
                    bulk.brought(now, splices, |at| mapped.which(at))?
                }
                _ => {
                    let brought = Part::whole(bulk.seq, None);
                    let whole = |splice| Fresh::whole(splice, brought.clone());
                    splices.into_iter().map(whole).collect()
                }
            };
            local = self.put(&local, bulk.seq, joined(of.text, &pieces, &fresh))?;
            if !out.is_empty() {
                let all = Swaps {
                    gone_put: out,
                    ..Swaps::default()
                };
                local = local.with(&all.difference(), false);
            }
            #[cfg(debug_assertions)]
            self.check(&local, of, bulk, after.as_deref())?;
            text = after;
        }
        // It was deleted later. A new text for all of it does not take that along.
        if let Some(gone) = deleted.filter(|_| !local.is_deleted(of.start)) {
            let mut all = Swaps::default();
            all.gone_put.push(gone);
            local = local.with(&all.difference(), false);
        }
        Ok(local)
    }

    /// The sets say the same as the text that the action has made.
    #[cfg(debug_assertions)]
    fn check(
        &self,
        local: &State,
        of: &Of,
        bulk: &Bulk,
        expected: Option<&[u8]>,
    ) -> Result<(), Error> {
        let pieces = local.pieces(of.text, u64::MAX);
        let now = self.text_now(bulk.at.container.bytes(), of.text, &pieces)?;
        debug_assert!(
            now.as_deref() == expected,
            "{:?} gives {:?} and not {:?}",
            bulk.action,
            now.as_deref().map(String::from_utf8_lossy),
            expected.map(String::from_utf8_lossy),
        );
        Ok(())
    }

    /// Members that an action takes out of an object of the file are records of it that are
    /// deleted, whichever way they go. So the commas beside them are worked out like those of
    /// all others. Members that a bulk change has added are only text. The answer is what is
    /// left to do in the text, and the records that go.
    fn members_out(
        &self,
        local: &State,
        (of, bulk): (&Of, &Bulk),
        now: &[u8],
        pieces: &[Piece],
        splices: Vec<Splice>,
    ) -> Result<(Vec<Splice>, Vec<Arc<Gone>>), Error> {
        let takes_out = |splice: &Splice| splice.text.is_empty() && !splice.span.is_empty();
        if !splices.iter().any(takes_out) {
            return Ok((splices, Vec::new()));
        }
        let mut left = Vec::with_capacity(splices.len());
        let mut gone = Vec::new();
        let mut splices = splices.into_iter().peekable();
        let bytes = bulk.at.container.bytes();
        let mapped = Mapped::new(of.text, pieces);
        members_of(now, bulk.depth(), &mut |object, members| {
            let mut here = Vec::new();
            while let Some(splice) = splices.next_if(|one| one.span.start < object.end) {
                here.push(splice);
            }
            let start = match origin(&mapped, object.start) {
                Origin::File(start) if here.iter().any(takes_out) => start,
                _ => {
                    left.extend(here);
                    return Ok(());
                }
            };
            let origins: Vec<Origin> = members
                .iter()
                .map(|member| origin(&mapped, member.start))
                .collect();
            let list = Some(start);
            let is_of_file = |origin: &Origin| matches!(origin, Origin::File(_));
            let has_deleted = || {
                let mut deleted = local.gone.from(start);
                let end = mapped.end(object.end);
                deleted
                    .by_ref()
                    .take_while(|gone| gone.span.start < end)
                    .any(|gone| gone.list == list)
            };
            if !origins.iter().any(is_of_file) && !has_deleted() {
                left.extend(here);
                return Ok(());
            }
            for splice in here {
                if !takes_out(&splice) {
                    left.push(splice);
                    continue;
                }
                let is_in = |member: &Span| {
                    splice.span.start <= member.start && member.end <= splice.span.end
                };
                // One that stays behind some that go takes over the comma of the first of them.
                // Between records of the file that is so in any case.
                let first = members.iter().position(is_in);
                let next = members.iter().rposition(is_in).map(|last| last + 1);
                let comma = match (first, next.and_then(|next| origins.get(next))) {
                    (Some(first), Some(Origin::Text(text)))
                        if first > 0 && is_of_file(&origins[first]) =>
                    {
                        let next = next.map_or(text.end, |next| members[next].start);
                        let comma = Span::new(members[first - 1].end, members[first].start);
                        Some(Splice {
                            span: Span::new(text.start, next),
                            text: now[comma.range()].into(),
                        })
                    }
                    _ => None,
                };
                let has_comma = comma.is_some();
                left.extend(comma);
                let mut added: Option<Span> = None;
                for (member, origin) in members.iter().zip(&origins) {
                    match origin {
                        _ if !is_in(member) => {}
                        Origin::File(from) => {
                            let end = mapped.end(member.end);
                            let span = Span::new(*from, end);
                            gone.push(Arc::new(self.member_gone(&*bytes, bulk.seq, list, span)?));
                        }
                        Origin::Text(text) => {
                            let start = added.map_or(member.start, |added| added.start);
                            let is_followed = next.is_some_and(|next| next < members.len());
                            added = Some(if is_followed {
                                Span::new(start, splice.span.end)
                            } else {
                                // White space of the file can stand behind the last one.
                                let from = splice.span.start.max(text.start);
                                Span::new(start.min(from), member.end)
                            });
                        }
                    }
                }
                if let Some(span) = added.filter(|_| !has_comma) {
                    left.push(Splice { span, ..splice });
                }
            }
            Ok(())
        })?;
        left.extend(splices);
        Ok((left, gone))
    }

    fn member_gone(
        &self,
        bytes: &dyn ReadAt,
        seq: u64,
        list: List,
        span: Span,
    ) -> Result<Gone, Error> {
        let before = side_before(bytes, span.start, self.cancel)?;
        let after = side_behind(bytes, span.end, self.cancel)?;
        let (seen, tail) = self.seen_there(span)?;
        Ok(Gone {
            span,
            list,
            before,
            after,
            seq,
            seen,
            tail,
        })
    }

    /// What was seen of something that becomes a part of the sets.
    fn seen_there(&self, span: Span) -> Result<(Option<Seen>, Option<u64>), Error> {
        Ok(match self.purpose {
            Purpose::Fix { file, tail } => (
                Some(Seen::around(file, span, self.cancel)?),
                tail.holds(span.start),
            ),
            _ => (None, None),
        })
    }

    /// The records of a container that bulk changes have marked deleted, and nothing else.
    pub fn deletes(&self, state: &State, list: List, extent: Span) -> Result<Difference, Error> {
        let mut all = Swaps::default();
        for run in self.runs(state, |bulk| bulk.list == list && bulk.is_delete()) {
            self.each(&run, extent, &mut |record, _| {
                let on = self.on(state, &run, record.start, record.stands)?;
                if let Some(bulk) = on.first() {
                    all.gone_put.push(Arc::new(self.gone(bulk, record, true)?));
                }
                check_count(all.gone_put.len())
            })?;
        }
        all.gone_put.sort_by_key(|gone| gone.span.start);
        Ok(all.difference())
    }

    /// The text of a record as it looks now. `None`: it is too large.
    fn text_now(
        &self,
        bytes: Arc<dyn ReadAt>,
        span: Span,
        pieces: &[Piece],
    ) -> Result<Option<Vec<u8>>, Error> {
        let splices = pieces.iter().map(|piece| piece.splice.clone()).collect();
        let now = Current::new(bytes, span, splices);
        if now.size() > TESTED_RECORD_MAX_BYTES {
            return Ok(None);
        }
        read(&now, Span::new(0, now.size()), self.cancel).map(Some)
    }

    /// Takes in what was joined.
    fn put(&self, local: &State, seq: u64, joined: Joined) -> Result<State, Error> {
        let mut all = Swaps::default();
        for one in joined.puts {
            let taken = local.taken_by(&one.hull);
            let seen = match self.purpose {
                Purpose::Look | Purpose::View => None,
                Purpose::Write { file, .. } => seen_of(&taken, one.hull.span, file, self.cancel)?,
                Purpose::Fix { file, .. } => {
                    seen_of(&taken, one.hull.span, file, self.cancel)?;
                    Some(Seen::around(file, one.hull.span, self.cancel)?)
                }
            };
            let tail = match self.purpose {
                Purpose::Fix { tail, .. } => tail.holds(one.hull.span.start),
                _ => None,
            };
            all.add(taken);
            all.put(one, seq, seen, tail);
        }
        for (part, edits) in joined.news {
            let (text, parts) = edited(&part.new, &edits);
            let new = Arc::new(New { text, parts, seq });
            let group = local.groups.get(part.gap).ok_or(Error::Fault)?;
            all.slots
                .push(swap_of(group, part.sequence, Some(new)).ok_or(Error::Fault)?);
        }
        Ok(local.with(&all.difference(), false))
    }

    /// The mark of a record that a bulk change deletes.
    pub fn gone(&self, bulk: &Bulk, of: &Of, is_inner: bool) -> Result<Gone, Error> {
        let bytes = bulk.at.container.bytes();
        let (before, after) = match self.purpose {
            Purpose::Write {
                kind: FileKind::Jsonl,
                ..
            } if of.list.is_none() => {
                let start = bulk.at.container.extent().span.start;
                line_sides(&*bytes, start, of.text, self.cancel)?
            }
            // Nobody looks at the list from outside.
            Purpose::Look | Purpose::View | Purpose::Fix { .. } if !is_inner => {
                (Side::Nothing, Side::Nothing)
            }
            _ => sides(&*bulk.at.container, &*bytes, of, self.cancel)?,
        };
        let (seen, tail) = self.seen_there(of.span())?;
        Ok(Gone {
            span: of.span(),
            list: of.list,
            before,
            after,
            seq: bulk.seq,
            seen,
            tail,
        })
    }

    /// The parts of the sets that belong to a record, as they are when the bulk changes with a
    /// lower number are a part of them, and the mark that says so.
    pub fn fixed(&self, state: &State, around: &Around) -> Result<Option<FixedAround>, Error> {
        if around.unit.is_none() && around.too_large.is_empty() {
            return Ok(None);
        }
        let mut all = Swaps::default();
        let mut region = None;
        if let Some(unit) = &around.unit {
            let before = state.cut(unit.span());
            if let Some(after) = self.record(state, unit, None, u64::MAX)? {
                all.add(difference(&before, &after));
            }
            region = Some(unit.span());
        }
        let marks = around.too_large.iter().map(|of| (of, false));
        let mut marks: Vec<_> = marks
            .chain(around.unit.iter().map(|of| (of, true)))
            .collect();
        marks.sort_by_key(|(of, _)| of.start);
        for (of, is_deep) in marks {
            all.fixed_out.extend(state.fixed.get(of.start).cloned());
            all.fixed_put.push(Arc::new(Fixed {
                span: of.span(),
                seq: self.below,
                is_deep,
            }));
        }
        let fixed_out = all.fixed_out.clone();
        let fixed_put = all.fixed_put.clone();
        Ok(Some(FixedAround {
            state: state.with(&all.difference(), false),
            region,
            fixed_out,
            fixed_put,
        }))
    }
}

/// From where something in a text comes that starts at a place.
enum Origin {
    /// It starts there in the file, or stands in the place of what does.
    File(u64),
    /// It is in this part of the text, which a change has brought.
    Text(Span),
}

/// Where a value or a member starts in the file that starts at `at` in a text. Members whose
/// name is another one start with it.
fn origin(mapped: &Mapped<'_>, at: u64) -> Origin {
    match mapped.place(at) {
        Ok(place) => Origin::File(place),
        Err((piece, text)) => {
            let is_name = at == text.start && !piece.splice.span.is_empty();
            let is_value = matches!(piece.splice.text.first(), Some(b'[' | b'{'));
            if is_name && !is_value {
                Origin::File(piece.splice.span.start)
            } else {
                Origin::Text(text)
            }
        }
    }
}

/// Gets the place of an object and those of its members.
type EachObject<'e> = dyn FnMut(Span, &[Span]) -> Result<(), Error> + 'e;

/// Calls `each` for every object at a depth of a valid text, with its members.
fn members_of(text: &[u8], depth: u64, each: &mut EachObject<'_>) -> Result<(), Error> {
    let mut machine = Machine::strict(0);
    let mut start = 0;
    let mut name = 0;
    let mut members: Vec<Span> = Vec::new();
    loop {
        match machine.next(text, 0, true) {
            Step::Start {
                at, depth: here, ..
            } if here == depth => {
                start = at;
                members.clear();
            }
            Step::Key { span, depth: here } if here == depth + 1 => name = span.start,
            Step::End { at, depth: here } if here == depth + 1 => {
                members.push(Span::new(name, at));
            }
            Step::End { at, depth: here } if here == depth => {
                each(Span::new(start, at), &members)?;
            }
            Step::Done => return Ok(()),
            Step::More | Step::Fault(_) => return Err(Error::Fault),
            _ => {}
        }
    }
}

/// Whether bulk changes over the containers in a part of the file have so many records there
/// that it is not worked out together with what is around it. `more`: one that is about to
/// come, with the number of its records.
pub(super) fn is_crowded(state: &State, within: Span, below: u64, more: Option<&Bulk>) -> bool {
    let is_in = |bulk: &&Bulk| {
        let start = bulk.list.filter(|start| within.contains(*start));
        start.is_some() && bulk.seq < below
    };
    // Of one container each record counts once.
    let mut lists: BTreeMap<List, u64> = BTreeMap::new();
    let all = state.bulks.iter().map(|bulk| &**bulk).chain(more);
    for bulk in all.filter(is_in) {
        let progress = bulk.at.container.progress();
        let count = lists.entry(bulk.list).or_default();
        *count = (*count + bulk.count_in_file()).min(progress.records);
    }
    let sum = lists.values().sum::<u64>();
    sum > CURRENT_SPLICES_MAX as u64
}

/// So much is worked out for one look at the most: it stands in memory.
fn check_count(count: usize) -> Result<(), Error> {
    if count > CURRENT_SPLICES_MAX {
        return Err(Error::TooLarge {
            bytes: count as u64,
            limit: CURRENT_SPLICES_MAX as u64,
        });
    }
    Ok(())
}

/// A state in which the bulk changes around a place are worked out.
pub(super) struct FixedAround {
    pub state: State,
    /// The part of the file in which something was worked out.
    region: Option<Span>,
    fixed_out: Vec<Arc<Fixed>>,
    fixed_put: Vec<Arc<Fixed>>,
}

impl FixedAround {
    /// What lies between `base`, of which this was made, and this with one more difference.
    /// That one lies in the region, if there is one.
    pub fn with(self, base: &State, more: Difference) -> Difference {
        let mut all = match self.region {
            None => more,
            Some(region) => {
                let after = self.state.with(&more, false);
                difference(&base.cut(region), &after.cut(region))
            }
        };
        if let Difference::Parts { fixed, .. } = &mut all {
            *fixed = Swap {
                out: self.fixed_out.into(),
                put: self.fixed_put.into(),
            };
        }
        all
    }
}

/// The bytes around a new text that takes the place of all in `taken`. Those of what goes are
/// compared first: nobody looks at them any more. `None`: nothing goes that was seen.
fn seen_of(
    taken: &Difference,
    span: Span,
    file: &dyn ReadAt,
    cancel: &Cancel,
) -> Result<Option<Seen>, Error> {
    let seen = seen_in(taken);
    for one in &seen {
        one.check(file, cancel)?;
    }
    if seen.is_empty() {
        return Ok(None);
    }
    Seen::around(file, span, cancel).map(Some)
}

/// What the changes have seen that go with a difference.
pub(super) fn seen_in(taken: &Difference) -> Vec<&Seen> {
    let Difference::Parts {
        puts, gone, slots, ..
    } = taken
    else {
        return Vec::new();
    };
    let of_puts = puts.out.iter().filter_map(|put| put.seen.as_ref());
    let of_gone = gone.out.iter().filter_map(|gone| gone.seen.as_ref());
    let of_slots = slots.iter().map(|slots| &slots.gap.seen);
    of_puts.chain(of_gone).chain(of_slots).collect()
}

/// What lies beside a record of a list.
pub(super) fn sides(
    container: &dyn Container,
    bytes: &dyn ReadAt,
    of: &Of,
    cancel: &Cancel,
) -> Result<(Side, Side), Error> {
    let before = side_before(bytes, of.start, cancel)?;
    let after = behind(container, bytes, (of.start, of.text.end), cancel)?;
    Ok((before, after))
}

/// What lies behind a record that starts and ends there.
pub(super) fn behind(
    container: &dyn Container,
    bytes: &dyn ReadAt,
    (start, end): (u64, u64),
    cancel: &Cancel,
) -> Result<Side, Error> {
    let side = side_behind(bytes, end, cancel)?;
    let Side::Record(next) = side else {
        return Ok(side);
    };
    if container.progress().done && container.syntax_error().is_none() {
        return Ok(side);
    }
    // In a document with a syntax error it can be anything.
    let query = Query {
        from: At::Record(start),
        direction: Direction::Forward,
        count: 1,
        inclusive: false,
    };
    let found = container.records(&query, cancel)?;
    Ok(match found.records.first() {
        Some(record) if record.start == next => side,
        None if found.end == End::Pending => side,
        _ => Side::Nothing,
    })
}

/// The same for a line, whose neighbours begin and end with its line ends. Behind the last
/// line end there is a line without a byte that nobody sees.
pub(super) fn line_sides(
    bytes: &dyn ReadAt,
    first: u64,
    line: Span,
    cancel: &Cancel,
) -> Result<(Side, Side), Error> {
    let before = match line_end_before(bytes, first, line.start, cancel)? {
        0 => Side::Bracket(line.start),
        size => Side::Record(line.start - size),
    };
    let after = match line_end_at(bytes, line.end, cancel)? {
        0 => Side::Nothing,
        size => Side::Record(line.end + size),
    };
    Ok((before, after))
}

/// The size of the line end that starts there. 0 at the end of the file.
pub(super) fn line_end_at(bytes: &dyn ReadAt, at: u64, cancel: &Cancel) -> Result<u64, Error> {
    let end = bytes.size().min(at + 2);
    let two = read(bytes, Span::new(at.min(end), end), cancel)?;
    match *two {
        [b'\n', ..] => Ok(1),
        [b'\r', b'\n'] => Ok(2),
        [] => Ok(0),
        // Another program has written there.
        _ => Err(Error::Changed),
    }
}

/// The size of the line end before a line. 0 for the first one.
pub(super) fn line_end_before(
    bytes: &dyn ReadAt,
    first: u64,
    at: u64,
    cancel: &Cancel,
) -> Result<u64, Error> {
    if at <= first {
        return Ok(0);
    }
    let start = first.max(at.saturating_sub(2));
    match *read(bytes, Span::new(start, at), cancel)? {
        [b'\r', b'\n'] => Ok(2),
        [.., b'\n'] => Ok(1),
        _ => Err(Error::Changed),
    }
}

/// A new text for a slot of a group.
pub(super) fn swap_of(group: &Group, sequence: u64, new: Option<Arc<New>>) -> Option<SlotSwap> {
    let mut slots = group.slots.iter();
    let index = slots.position(|slot| slot.sequence == sequence)?;
    Some(SlotSwap {
        gap: Arc::clone(&group.gap),
        at: index,
        out: [group.slots[index].clone()].into(),
        put: [Slot { sequence, new }].into(),
    })
}

/// What lies between two states of one part of the file. Entries that both share are the
/// same ones. Marks of what was fixed do not count.
pub(super) fn difference(before: &State, after: &State) -> Difference {
    let mut slots = Vec::new();
    let mut old = before.groups.iter().peekable();
    let mut new = after.groups.iter().peekable();
    loop {
        let (old, new) = match (old.peek(), new.peek()) {
            (None, None) => break,
            (Some(one), Some(other)) if one.key() == other.key() => (old.next(), new.next()),
            (Some(one), Some(other)) if one.key() > other.key() => (None, new.next()),
            (None, _) => (None, new.next()),
            _ => (old.next(), None),
        };
        if let (Some(old), Some(new)) = (old, new)
            && Arc::ptr_eq(old, new)
        {
            continue;
        }
        let slots_of = |group: Option<&Arc<Group>>| -> Box<[Slot]> {
            group.map_or(Box::default(), |group| group.slots.clone())
        };
        let (out, put) = (slots_of(old), slots_of(new));
        let Some(group) = old.or(new) else { break };
        let is_same = |(old, new): &(&Slot, &Slot)| is_same_slot(old, new);
        let first = out.iter().zip(&put).take_while(is_same).count();
        let rest = out[first..].iter().rev().zip(put[first..].iter().rev());
        let last = rest.take_while(is_same).count();
        let (out, put) = (&out[first..out.len() - last], &put[first..put.len() - last]);
        if !out.is_empty() || !put.is_empty() {
            slots.push(SlotSwap {
                gap: Arc::clone(&group.gap),
                at: first,
                out: out.into(),
                put: put.into(),
            });
        }
    }
    let is_same_put = |one: &Put, other: &Put| {
        (one.span, one.seq) == (other.span, other.seq)
            && one.text == other.text
            && one.parts == other.parts
    };
    Difference::Parts {
        puts: without_same(&before.puts, &after.puts, is_same_put),
        gone: without_same(&before.gone, &after.gone, |one: &Gone, other| {
            (one.span, one.seq) == (other.span, other.seq)
        }),
        slots,
        fixed: Swap::default(),
        bulks: Swap::default(),
    }
}

fn is_same_slot(one: &Slot, other: &Slot) -> bool {
    one.sequence == other.sequence
        && match (&one.new, &other.new) {
            (Some(one), Some(other)) => {
                Arc::ptr_eq(one, other)
                    || one.seq == other.seq && one.parts == other.parts && one.text == other.text
            }
            (None, None) => true,
            _ => false,
        }
}

/// Leaves out what is in both.
pub(super) fn without_same<T: Placed>(
    out: &Sorted<T>,
    put: &Sorted<T>,
    is_same: impl Fn(&T, &T) -> bool,
) -> Swap<T> {
    let mut goes = Vec::new();
    let mut comes = Vec::new();
    let mut out = out.iter().peekable();
    for new in put.iter() {
        while let Some(old) = out.next_if(|old| old.key() < new.key()) {
            goes.push(Arc::clone(old));
        }
        match out.next_if(|old| old.key() == new.key()) {
            Some(old) if Arc::ptr_eq(old, new) || is_same(old, new) => {}
            old => {
                goes.extend(old.cloned());
                comes.push(Arc::clone(new));
            }
        }
    }
    goes.extend(out.cloned());
    Swap {
        out: goes.into(),
        put: comes.into(),
    }
}

/// The long texts that bulk changes have put into the records of a container. Each of these
/// brings a text of its own, up to 1 MiB, and nearly all are the same.
#[derive(Default)]
struct SharedTexts {
    known: VecDeque<Arc<[u8]>>,
}

impl SharedTexts {
    /// Shorter ones take less than what stands beside them.
    const LONG_BYTES: usize = 64;
    /// They differ in the white space of the objects that get a member.
    const MOST: usize = 16;

    fn share(&mut self, puts: &mut [Arc<Put>]) {
        let long = |put: &&mut Arc<Put>| put.text.len() >= Self::LONG_BYTES;
        for put in puts.iter_mut().filter(long) {
            let Some(put) = Arc::get_mut(put) else {
                continue;
            };
            if let Some(known) = self.known.iter().find(|known| **known == put.text) {
                put.text = Arc::clone(known);
                continue;
            }
            self.known.push_front(Arc::clone(&put.text));
            self.known.truncate(Self::MOST);
        }
    }
}

/// The parts of a [`Difference`], one after the other.
#[derive(Default)]
pub(super) struct Swaps {
    puts_out: Vec<Arc<Put>>,
    puts_put: Vec<Arc<Put>>,
    gone_out: Vec<Arc<Gone>>,
    pub gone_put: Vec<Arc<Gone>>,
    pub slots: Vec<SlotSwap>,
    fixed_out: Vec<Arc<Fixed>>,
    fixed_put: Vec<Arc<Fixed>>,
}

impl Swaps {
    pub fn add(&mut self, more: Difference) {
        if let Difference::Parts {
            puts,
            gone,
            slots,
            fixed,
            ..
        } = more
        {
            self.puts_out.extend(puts.out);
            self.puts_put.extend(puts.put);
            self.gone_out.extend(gone.out);
            self.gone_put.extend(gone.put);
            self.slots.extend(slots);
            self.fixed_out.extend(fixed.out);
            self.fixed_put.extend(fixed.put);
        }
    }

    /// The same with the marks of what was fixed, which are those of two states.
    pub fn add_all(&mut self, more: Difference, before: &State, after: &State) {
        self.add(more);
        let is_same = |one: &Fixed, other: &Fixed| {
            (one.span, one.seq, one.is_deep) == (other.span, other.seq, other.is_deep)
        };
        let fixed = without_same(&before.fixed, &after.fixed, is_same);
        self.fixed_out.extend(fixed.out);
        self.fixed_put.extend(fixed.put);
    }

    /// A new text. One that is empty and takes nothing away is none.
    pub fn put(&mut self, one: Swallowing, seq: u64, seen: Option<Seen>, tail: Option<u64>) {
        let Swallowing {
            hull: Hull { span, .. },
            text,
            parts,
        } = one;
        if span.is_empty() && text.is_empty() {
            return;
        }
        self.puts_put.push(Arc::new(Put {
            span,
            text,
            parts,
            seq,
            seen,
            tail,
        }));
    }

    /// How many entries come.
    fn len(&self) -> usize {
        self.puts_put.len() + self.gone_put.len() + self.slots.len()
    }

    pub fn difference(self) -> Difference {
        fn swap<T>(out: Vec<Arc<T>>, put: Vec<Arc<T>>) -> Swap<T> {
            Swap {
                out: out.into(),
                put: put.into(),
            }
        }
        Difference::Parts {
            puts: swap(self.puts_out, self.puts_put),
            gone: swap(self.gone_out, self.gone_put),
            slots: self.slots,
            fixed: swap(self.fixed_out, self.fixed_put),
            bulks: Swap::default(),
        }
    }
}
