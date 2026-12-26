//! What a pass knows of the moments before it.
//!
//! A pass is about one moment: the pending changes as they were then. It takes over what
//! the pass before it has found, and a chunk that was counted at an earlier moment is
//! tested again where the two differ. When steps come quickly, that moment is not always
//! the one just before.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use super::board::Checked;
use super::matches::Collector;
use super::new::New;
use crate::cancel::Cancel;
use crate::container::Chunk;
use crate::error::Error;
use crate::overlay::{Differs, Laid};

/// What is known of a chunk that is not done.
#[derive(Clone, Default)]
pub(super) struct Past {
    /// What was found in it.
    pub(super) checked: Option<Arc<Checked>>,
    /// Whether that is in the sums of the pass. It is as long as the container has these
    /// records.
    pub(super) is_counted: bool,
    /// The moment at which it was found.
    pub(super) at: u32,
    /// A record that has matched at this moment, or was found to match later, stays listed.
    /// It is behind `at` when all changes were discarded in between.
    pub(super) since: u32,
}

impl Past {
    pub(super) fn records(&self) -> u32 {
        self.checked.as_deref().map_or(0, |checked| checked.records)
    }

    /// The moments whose pending changes it needs.
    fn moments(&self) -> impl Iterator<Item = u32> {
        let counted = self.checked.is_some().then_some(self.at);
        counted.into_iter().chain([self.since])
    }
}

/// What is known of the records that are not in the file, before they are tested again.
#[derive(Clone, Default)]
pub(super) struct PastNew {
    pub(super) known: Option<Arc<New>>,
    /// Whether what is kept of `known` counts. Not after all changes were discarded.
    pub(super) goes_on: bool,
    /// As in [`Past`].
    pub(super) since: u32,
}

/// The pending changes of the earlier moments that are still needed.
#[derive(Clone, Default)]
pub(super) struct History {
    /// By the number of the moment, with how often it is needed.
    laid: BTreeMap<u32, (Arc<dyn Laid>, usize)>,
    /// The step from each moment to the next one. The first one starts at `first`, the last
    /// one ends at the moment of the pass.
    steps: VecDeque<Arc<dyn Differs>>,
    first: u32,
}

/// What nobody needs any more. It is dropped when the lock is free.
#[derive(Default)]
pub(super) struct Shed(Vec<Arc<dyn Laid>>, Vec<Arc<dyn Differs>>);

impl Shed {
    pub(super) fn join(&mut self, other: Self) {
        self.0.extend(other.0);
        self.1.extend(other.1);
    }
}

impl History {
    /// That of the next pass. `laid` is the moment that ends now, number `now`.
    pub(super) fn after(&self, now: u32, laid: Arc<dyn Laid>, step: Arc<dyn Differs>) -> Self {
        let mut next = self.clone();
        for (_, needed) in next.laid.values_mut() {
            *needed = 0;
        }
        if next.steps.is_empty() {
            next.first = now;
        }
        next.laid.insert(now, (laid, 0));
        next.steps.push_back(step);
        next
    }

    /// A chunk needs its moments. The one of the pass itself is not in here.
    pub(super) fn need(&mut self, past: &Past) {
        past.moments().for_each(|at| self.need_moment(at));
    }

    pub(super) fn need_moment(&mut self, at: u32) {
        if let Some((_, needed)) = self.laid.get_mut(&at) {
            *needed += 1;
        }
    }

    /// The chunk is done, and needs them no more.
    pub(super) fn let_go(&mut self, past: &Past) -> Shed {
        let mut shed = Shed::default();
        for at in past.moments() {
            shed.join(self.let_go_of_moment(at));
        }
        shed
    }

    pub(super) fn let_go_of_moment(&mut self, at: u32) -> Shed {
        if let Some((_, needed)) = self.laid.get_mut(&at) {
            *needed = needed.saturating_sub(1);
            if *needed == 0 {
                return self.clean();
            }
        }
        Shed::default()
    }

    /// Gives up what nobody needs.
    pub(super) fn clean(&mut self) -> Shed {
        let unused = self.laid.extract_if(.., |_, (_, needed)| *needed == 0);
        let mut shed = Shed(unused.map(|(_, (laid, _))| laid).collect(), Vec::new());
        let end = self.first + self.steps.len() as u32;
        let first = self.laid.keys().next().copied().unwrap_or(end);
        while self.first < first
            && let Some(step) = self.steps.pop_front()
        {
            shed.1.push(step);
            self.first += 1;
        }
        shed
    }

    /// The pending changes of a moment. `None` for that of the pass itself.
    pub(super) fn laid(&self, at: u32) -> Option<&Arc<dyn Laid>> {
        self.laid.get(&at).map(|(laid, _)| laid)
    }

    /// The records of a chunk that may not be the same as at a moment.
    pub(super) fn since(
        &self,
        at: u32,
        chunk: &Chunk,
        cancel: &Cancel,
    ) -> Result<Collector, Error> {
        let mut all = Collector::default();
        let passed = at.saturating_sub(self.first) as usize;
        for step in self.steps.iter().skip(passed) {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if let Some(bits) = step.in_chunk(chunk, cancel)? {
                all.join(&Collector::of_words(&bits));
            }
        }
        Ok(all)
    }

    /// How many moments and steps are held.
    #[cfg(test)]
    pub(super) fn len(&self) -> (usize, usize) {
        (self.laid.len(), self.steps.len())
    }
}

/// Between a moment and itself.
pub(super) struct Nothing;

impl Differs for Nothing {
    fn in_chunk(&self, _: &Chunk, _: &Cancel) -> Result<Option<Arc<Vec<u64>>>, Error> {
        Ok(None)
    }
}
