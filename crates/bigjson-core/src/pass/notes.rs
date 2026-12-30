//! What a test notes beside its verdicts, and what a chunk keeps of that.

use crate::error::Error;

/// What a test notes about one record beside its verdict. The pass empties it before it asks
/// about the next record, and counts what is in it only for a record that counts itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notes {
    /// Numbers of the test's own.
    kinds: Vec<u32>,
    is_untested: bool,
}

impl Notes {
    /// The record is of this kind. The test says it once for each record and kind, and it has
    /// at most a few thousand different kinds: each chunk keeps those of its records.
    pub fn add_kind(&mut self, kind: u32) {
        self.kinds.push(kind);
    }

    /// The record was read and could not be tested to its end. It counts as too large to
    /// test, it is no match, and it has no kind, whatever else the test says.
    pub fn is_not_tested(&mut self) {
        self.is_untested = true;
    }

    /// For the next record, or because nothing of this one counts.
    #[inline(always)]
    pub(super) fn clear(&mut self) {
        self.kinds.clear();
        self.is_untested = false;
    }

    #[inline(always)]
    pub(super) fn says_untested(&self) -> bool {
        self.is_untested
    }
}

/// How many records have each kind, going up by the number of the kind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Kinds(Vec<(u32, u32)>);

impl Kinds {
    pub(super) fn of(kinds: &[(u32, u32)]) -> Self {
        Self(kinds.to_vec())
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// One more record.
    #[inline(always)]
    pub(super) fn add(&mut self, notes: &Notes) {
        // A filter notes none, and this is asked for each record.
        if !notes.kinds.is_empty() {
            self.add_all(&notes.kinds);
        }
    }

    #[inline(never)]
    fn add_all(&mut self, kinds: &[u32]) {
        for kind in kinds {
            match self.0.binary_search_by_key(kind, |one| one.0) {
                Ok(at) => self.0[at].1 += 1,
                Err(at) => self.0.insert(at, (*kind, 1)),
            }
        }
    }

    /// A record that was added goes.
    ///
    /// # Errors
    ///
    /// [`Error::Changed`]: it was not added like this. The same text always gets the same
    /// notes, so the file has another text there now.
    pub(super) fn take_out(&mut self, notes: &Notes) -> Result<(), Error> {
        for kind in &notes.kinds {
            let at = self.0.binary_search_by_key(kind, |one| one.0);
            let at = at.map_err(|_| Error::Changed)?;
            let records = &mut self.0[at].1;
            // One with 0 stays until the end: the record often has this kind again.
            *records = records.checked_sub(1).ok_or(Error::Changed)?;
        }
        Ok(())
    }

    /// Those that a record has.
    pub(super) fn finish(mut self) -> Box<[(u32, u32)]> {
        self.0.retain(|&(_, records)| records > 0);
        self.0.into()
    }
}
