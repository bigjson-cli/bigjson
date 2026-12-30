//! The records that are not in the file. They are tested as a chunk of their own, which
//! belongs to no bytes.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::Candidate;
use super::board::Said;
use super::chunk::Job;
use super::density::Density;
use super::notes::{Kinds, Notes};
use super::past::PastNew;
use crate::error::Error;
use crate::limits::TESTED_RECORD_MAX_BYTES;
use crate::overlay::{Inserted, Laid};
use crate::record::RecordId;

/// What a test says of them.
#[derive(Default)]
pub(super) struct New {
    /// In their order on the screen.
    records: Vec<(Inserted, Said)>,
    pub(super) matched: u64,
    pub(super) too_large: u64,
    /// Those that match and are above the size up to which a record is read.
    pub(super) large: u64,
    pub(super) broken: u64,
    /// At the places of the records before them.
    pub(super) density: Density,
    /// How many of them have each kind.
    pub(super) kinds: Box<[(u32, u32)]>,
    /// Those that have matched since the filter was applied, also when they are not there
    /// at the moment.
    once: Arc<HashSet<RecordId>>,
    /// Whether some of those do not match now, or are not there.
    pub(super) has_kept: bool,
}

impl New {
    /// How many there are.
    pub(super) fn count(&self) -> u64 {
        self.records.len() as u64
    }

    /// The bytes that it takes. The texts belong to the changes.
    pub(super) fn bytes(&self) -> u64 {
        let own = self.records.len() * size_of::<(Inserted, Said)>()
            + self.once.capacity() * size_of::<RecordId>()
            + size_of_val(&*self.kinds);
        own as u64 + self.density.bytes()
    }

    /// Those that are on the screen, each with whether it is only kept.
    pub(super) fn listed(&self) -> Vec<(RecordId, bool)> {
        let listed = self.records.iter().filter_map(|(new, said)| {
            let is_match = matches!(said, Said::Match { .. });
            (is_match || self.once.contains(&new.id)).then_some((new.id, !is_match))
        });
        listed.collect()
    }

    /// Those that count.
    pub(super) fn matches(&self) -> impl Iterator<Item = RecordId> {
        let matches = self.records.iter();
        let matches = matches.filter(|(_, said)| matches!(said, Said::Match { .. }));
        matches.map(|(new, _)| new.id)
    }

    /// Those that have matched so far.
    fn matched_so_far(&self) -> Arc<HashSet<RecordId>> {
        if self.matches().all(|id| self.once.contains(&id)) {
            return Arc::clone(&self.once);
        }
        let mut all = HashSet::clone(&self.once);
        all.extend(self.matches());
        Arc::new(all)
    }
}

impl Job {
    /// Tests the new records, but not those again whose text is the one that was tested.
    pub(super) fn test_new(&self, past: &PastNew) -> Result<New, Error> {
        let known = past.known.as_deref();
        let before = match self.history.laid(past.since) {
            // Nobody has tested them at the moment from which on they are kept.
            Some(before) if known.is_none() || !past.goes_on => {
                Some(self.test_all(&**before, known)?)
            }
            _ => None,
        };
        let once = match (&before, known) {
            (Some(before), _) => before.matched_so_far(),
            (None, Some(known)) if past.goes_on => known.matched_so_far(),
            (None, _) => Arc::default(),
        };
        // For the count, which reads nothing.
        self.laid.inserted(&self.cancel)?;
        self.laid.deleted();
        let mut new = self.test_all(&*self.laid, before.as_ref().or(known))?;
        let still = new.matches().filter(|id| once.contains(id)).count();
        new.has_kept = still < once.len();
        new.once = once;
        Ok(new)
    }

    fn test_all(&self, laid: &dyn Laid, known: Option<&New>) -> Result<New, Error> {
        let inserted = laid.inserted(&self.cancel)?;
        let known = known.filter(|_| !inserted.is_empty());
        let mut kinds = known.map_or_else(Kinds::default, |known| Kinds::of(&known.kinds));
        let has_kinds = !kinds.is_empty();
        let known = known.map_or(&[][..], |known| &known.records);
        let mut known: HashMap<RecordId, &(Inserted, Said)> =
            known.iter().map(|one| (one.0.id, one)).collect();
        let mut notes = Notes::default();
        let mut new = New {
            records: Vec::with_capacity(inserted.len()),
            ..New::default()
        };
        for one in inserted {
            if self.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let said = match known.get(&one.id) {
                // The comparison looks at the bytes only when it is another piece of memory.
                Some((before, said))
                    if Arc::ptr_eq(&before.text, &one.text) || before.text == one.text =>
                {
                    known.remove(&one.id);
                    *said
                }
                _ => {
                    let said = self.ask(&as_candidate(one), &mut notes)?;
                    kinds.add(&notes);
                    said
                }
            };
            match said {
                Said::No => {}
                Said::TooLarge => new.too_large += 1,
                Said::Match {
                    is_broken,
                    is_large,
                } => {
                    new.matched += 1;
                    new.large += u64::from(is_large);
                    new.broken += u64::from(is_broken);
                    new.density.add(one.after.unwrap_or(0));
                }
            }
            new.records.push((one.clone(), said));
        }
        if has_kinds {
            // These are gone, or have another text. To keep the kinds of each record would
            // These are gone, or have another text. With the kinds beside each record they need
            // not be asked again, but that can take far more room than the texts.
            for (gone, _) in known.values() {
                if self.cancel.is_cancelled() {
                    return Err(Error::Cancelled);
                }
                self.ask(&as_candidate(gone), &mut notes)?;
                kinds.take_out(&notes)?;
            }
        }
        new.kinds = kinds.finish();
        new.density.shrink();
        Ok(new)
    }
}

fn as_candidate(new: &Inserted) -> Candidate<'_> {
    Candidate {
        // It is in memory already, so it needs no place among the long ones.
        text: Some(&*new.text).filter(|text| text.len() as u64 <= TESTED_RECORD_MAX_BYTES),
        bytes: new.text.len() as u64,
        number: None,
        key: None,
    }
}
