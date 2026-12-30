//! What was found out about a chunk: as it is kept, and while it is made or changed.

use super::density::Density;
use super::matches::{Collector, Matches};
use super::notes::Kinds;
use crate::container::Container;
use crate::span::Span;

/// Up to so many broken matches of a chunk are kept with their places. So the matches stay
/// the only thing that grows with the records (design spec, section 8, "The pass").
pub(super) const BROKEN_PLACES_MAX: usize = 8;

/// What is kept of a chunk that was tested. The passes of a view before and after a change
/// share it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Checked {
    pub(super) span: Span,
    /// The records of the file, those included that are marked deleted.
    pub(super) records: u32,
    /// Those that count.
    pub(super) matches: Matches,
    pub(super) matched: u32,
    /// The bytes that these take in the file: see [`Count`](super::Count).
    pub(super) matched_bytes: u64,
    /// The positions of those that were too large, or were not tested to their end.
    pub(super) too_large: Box<[u32]>,
    /// The positions of those that count and are above the size up to which a record is read.
    pub(super) large: Box<[u32]>,
    pub(super) broken: Broken,
    pub(super) density: Density,
    /// How many of those that are not marked deleted have each kind, going up by its number.
    pub(super) kinds: Box<[(u32, u32)]>,
    /// Where the file ended, when the last record ended with it and not with a
    /// line end. When the file grows, that record can go on, although it may start
    /// many chunks before the end.
    pub(super) open_end: Option<u64>,
    /// Whether the test did the chunk as a whole.
    pub(super) is_answered: bool,
    /// `None`: what is listed is what matches, and nothing is marked deleted.
    pub(super) changed: Option<Box<Changed>>,
}

/// What pending changes have done to the list of a chunk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Changed {
    /// The records on the screen: they match, or are marked deleted and match, or are kept.
    listed: Matches,
    listed_count: u32,
    /// Marked deleted.
    deleted: Matches,
    deleted_count: u32,
    /// Those of the deleted that would be kept if they were restored.
    hidden: Matches,
    /// Whether anything is kept, or hidden.
    has_kept: bool,
}

/// Which matches are broken records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Broken {
    /// These.
    Few(Box<[u32]>),
    /// All that match, so many.
    All(u32),
    /// So many. The text of a match tells whether it is one of them.
    Many(u32),
}

impl Broken {
    pub(super) fn count(&self) -> u32 {
        match self {
            Self::Few(places) => places.len() as u32,
            &(Self::All(count) | Self::Many(count)) => count,
        }
    }
}

impl Checked {
    /// The bytes that it takes.
    pub(super) fn bytes(&self) -> u64 {
        let places = match &self.broken {
            Broken::Few(places) => size_of_val(&**places),
            Broken::All(_) | Broken::Many(_) => 0,
        };
        let changed = self.changed.as_deref().map_or(0, |changed| {
            let sets = [&changed.listed, &changed.deleted, &changed.hidden];
            size_of::<Changed>() as u64 + sets.map(Matches::bytes).iter().sum::<u64>()
        });
        let large = size_of_val(&*self.too_large) + size_of_val(&*self.large);
        let own = size_of::<Self>() + places + large + size_of_val(&*self.kinds);
        own as u64 + self.matches.bytes() + self.density.bytes() + changed
    }

    /// The bytes of the chunk, if the test did it as a whole.
    pub(super) fn answered_bytes(&self) -> u64 {
        if self.is_answered { self.span.len() } else { 0 }
    }

    /// Whether the container has other records in this chunk now.
    pub(super) fn is_stale(&self, index: u64, container: &dyn Container) -> bool {
        container.chunk(index).map(|chunk| chunk.span) != Some(self.span)
            || self
                .open_end
                .is_some_and(|end| end != container.extent().span.end)
    }

    /// The records as they are now.
    pub(super) fn left(&self) -> u32 {
        let deleted = self.changed.as_deref().map(|changed| changed.deleted_count);
        self.records - deleted.unwrap_or(0)
    }

    /// What a search looks through: all that is listed, or only what counts.
    pub(super) fn shown(&self, only_counted: bool) -> &Matches {
        match &self.changed {
            Some(changed) if !only_counted => &changed.listed,
            _ => &self.matches,
        }
    }

    /// The number of those.
    pub(super) fn shown_count(&self, only_counted: bool) -> u32 {
        match &self.changed {
            Some(changed) if !only_counted => changed.listed_count,
            _ => self.matched,
        }
    }

    /// Whether a record that is listed does not match any more.
    pub(super) fn is_kept(&self, position: u32) -> bool {
        self.changed.as_deref().is_some_and(|changed| {
            changed.has_kept
                && changed.listed.has(position)
                && !changed.deleted.has(position)
                && !self.matches.has(position)
        })
    }

    /// Whether anything is kept or would be.
    pub(super) fn has_kept(&self) -> bool {
        self.changed
            .as_deref()
            .is_some_and(|changed| changed.has_kept)
    }
}

/// What a test says about one record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Said {
    No,
    /// It matches. `is_broken`: it is not one valid JSON value.
    /// `is_large`: it is above the size up to which a record is read.
    Match {
        is_broken: bool,
        is_large: bool,
    },
    /// It was too large to be read, or to be tested to its end. The result is unknown.
    TooLarge,
}

/// What became of a record that is looked at with its pending changes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Seen {
    pub(super) said: Said,
    pub(super) is_deleted: bool,
}

impl Seen {
    pub(super) fn matches(self) -> bool {
        matches!(self.said, Said::Match { .. })
    }
}

/// What was found in a chunk so far. The records can come in any order. It is quick when
/// they come in that of the file.
pub(super) struct Board {
    /// Whoever adds a match or takes one out counts its bytes: only he knows where it ends.
    pub(super) matched_bytes: u64,
    matches: Collector,
    density: Density,
    too_large: Vec<u32>,
    large: Vec<u32>,
    broken: Collector,
    /// The number of broken matches, when their places are not known.
    many_broken: Option<u32>,
    /// Marked deleted, and match.
    struck: Collector,
    deleted: Collector,
    /// These have matched since the filter was applied. They stay listed when they do not
    /// any more.
    pub(super) once: Collector,
    pub(super) kinds: Kinds,
}

impl Board {
    pub(super) fn new(cell: u64) -> Self {
        Self {
            matched_bytes: 0,
            matches: Collector::default(),
            density: Density::new(cell),
            too_large: Vec::new(),
            large: Vec::new(),
            broken: Collector::default(),
            many_broken: None,
            struck: Collector::default(),
            deleted: Collector::default(),
            once: Collector::default(),
            kinds: Kinds::default(),
        }
    }

    /// Goes on from what is known.
    pub(super) fn of(checked: &Checked) -> Self {
        let matches = Collector::of(&checked.matches);
        let mut board = Self::new(1);
        match &checked.broken {
            Broken::Few(places) => places.iter().for_each(|&at| board.broken.add(at)),
            Broken::All(_) => board.broken = matches.clone(),
            &Broken::Many(count) => board.many_broken = Some(count),
        }
        if let Some(changed) = &checked.changed {
            board.deleted = Collector::of(&changed.deleted);
            board.struck = Collector::of(&changed.listed);
            board.once = board.struck.clone();
            board.struck.keep_only(&board.deleted);
            board.once.leave_out(&board.deleted);
            board.once.leave_out(&matches);
            board.once.join(&Collector::of(&changed.hidden));
        }
        board.matched_bytes = checked.matched_bytes;
        board.matches = matches;
        board.density = checked.density.clone();
        board.too_large = checked.too_large.to_vec();
        board.large = checked.large.to_vec();
        board.kinds = Kinds::of(&checked.kinds);
        board
    }

    /// The record at `position` matches.
    #[inline]
    pub(super) fn add_match(&mut self, position: u32, start: u64, is_broken: bool) {
        self.matches.add(position);
        self.density.add(start);
        if is_broken {
            match &mut self.many_broken {
                Some(count) => *count += 1,
                None => self.broken.add(position),
            }
        }
    }

    /// Takes in what a test says of a record that is not marked deleted.
    #[inline]
    pub(super) fn add(&mut self, position: u32, start: u64, said: Said) {
        match said {
            Said::No => {}
            Said::Match {
                is_broken,
                is_large,
            } => {
                self.add_match(position, start, is_broken);
                if is_large {
                    self.large.push(position);
                }
            }
            Said::TooLarge => self.too_large.push(position),
        }
    }

    /// Takes in a record with its pending changes.
    pub(super) fn put(&mut self, position: u32, start: u64, seen: Seen) {
        if !seen.is_deleted {
            self.add(position, start, seen.said);
            return;
        }
        self.deleted.add(position);
        if seen.matches() {
            self.struck.add(position);
        }
    }

    /// Whether the text that was counted must tell if this match is a broken record.
    pub(super) fn asks_if_broken(&self, position: u32) -> bool {
        self.many_broken.is_some() && self.matches.has(position)
    }

    /// Takes out what is known of a record. `was_broken` is asked for only when
    /// [`asks_if_broken`](Self::asks_if_broken) says so.
    pub(super) fn take_out(&mut self, position: u32, start: u64, was_broken: bool) {
        if self.matches.remove(position) {
            self.density.remove(start);
        }
        self.broken.remove(position);
        if let (Some(count), true) = (&mut self.many_broken, was_broken) {
            *count -= 1;
        }
        self.too_large.retain(|&at| at != position);
        self.large.retain(|&at| at != position);
        self.struck.remove(position);
        self.deleted.remove(position);
    }

    /// The positions of those that count.
    pub(super) fn counted(&self) -> impl Iterator<Item = u32> {
        self.matches.places()
    }

    /// Whether a record is among those that count.
    pub(super) fn counts(&self, position: u32) -> bool {
        self.matches.has(position)
    }

    /// Whether a record matched when it was counted, marked deleted or not.
    pub(super) fn has_matched(&self, position: u32) -> bool {
        self.matches.has(position) || self.struck.has(position)
    }

    /// What is kept of the chunk with so many records.
    pub(super) fn finish(self, span: Span, records: u32) -> Checked {
        let Self {
            matched_bytes,
            matches,
            mut density,
            mut too_large,
            mut large,
            broken,
            many_broken,
            struck,
            deleted,
            mut once,
            kinds,
        } = self;
        density.shrink();
        too_large.sort_unstable();
        large.sort_unstable();
        let matched = matches.count();
        let broken = match many_broken {
            Some(count) if count == matched && count > 0 => Broken::All(count),
            Some(count) if count > 0 => Broken::Many(count),
            None if broken.count() == matched && matched > 0 => Broken::All(matched),
            None if broken.count() as usize > BROKEN_PLACES_MAX => Broken::Many(broken.count()),
            _ => Broken::Few(broken.finish(records).from(0).collect()),
        };
        once.leave_out(&matches);
        let changed = (deleted.count() > 0 || once.count() > 0).then(|| {
            let has_kept = once.count() > 0;
            let mut hidden = once.clone();
            hidden.keep_only(&deleted);
            let mut listed = once;
            listed.leave_out(&deleted);
            listed.join(&matches);
            listed.join(&struck);
            Box::new(Changed {
                listed_count: listed.count(),
                listed: listed.finish(records),
                deleted_count: deleted.count(),
                deleted: deleted.finish(records),
                hidden: hidden.finish(records),
                has_kept,
            })
        });
        Checked {
            span,
            records,
            matched,
            matched_bytes,
            matches: matches.finish(records),
            too_large: too_large.into(),
            large: large.into(),
            broken,
            density,
            kinds: kinds.finish(),
            open_end: None,
            is_answered: false,
            changed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The limit for all results counts what changes have made of them, too.
    #[test]
    fn the_bytes_of_changes_count() {
        const RECORDS: u32 = 8_000;
        let said = |position: u32| match position % 4 {
            0 => Said::No,
            _ => Said::Match {
                is_broken: false,
                is_large: false,
            },
        };
        let mut board = Board::new(1);
        for position in 0..RECORDS {
            let seen = Seen {
                said: said(position),
                // Of the deleted ones half do not match, and would be kept.
                is_deleted: position % 2 == 0,
            };
            board.put(position, u64::from(position), seen);
            board.once.add(position);
        }
        let with = board.finish(Span::new(0, 100_000), RECORDS);
        let mut without = with.clone();
        let changed = without.changed.take().expect("there are some");
        // One bit for each record says what is listed, what is deleted and what is hidden.
        let sets = [&changed.listed, &changed.deleted, &changed.hidden];
        assert_eq!(sets.map(Matches::bytes), [u64::from(RECORDS) / 8; 3]);
        let more = 3 * u64::from(RECORDS) / 8 + size_of::<Changed>() as u64;
        assert_eq!(with.bytes(), without.bytes() + more);
    }
}
