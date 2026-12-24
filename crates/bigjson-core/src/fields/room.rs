//! The room that all field indexes of the user share.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::Room;
use crate::error::Error;

impl Room {
    /// `used` is what lies on the disk already.
    #[must_use]
    pub fn new(max: u64, used: u64) -> Arc<Self> {
        Arc::new(Self {
            max,
            used: AtomicU64::new(used),
        })
    }

    /// What they take now, in bytes.
    #[must_use]
    pub fn used(&self) -> u64 {
        self.used.load(Ordering::SeqCst)
    }

    /// Takes room for bytes that are about to be written. Nothing is taken when there
    /// is not enough.
    pub(super) fn take(&self, bytes: u64) -> Result<(), Error> {
        let more = |used: u64| used.checked_add(bytes).filter(|&used| used <= self.max);
        let taken = self
            .used
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, more);
        taken.map(|_| ()).map_err(|used| Error::IndexRefused {
            reason: format!(
                "All indexes on fields together take {} of the {} that they may take. \
                 Delete some of them to make room.",
                in_short(used),
                in_short(self.max)
            ),
        })
    }

    /// So many bytes of field indexes that no [`FieldIndexes`](super::FieldIndexes) has
    /// open were deleted. Any thread may call it. `used` never goes below 0.
    ///
    /// The caller calls it after it has deleted the files of a container that nobody
    /// has open here: with a session, with the unused indexes of one, or with
    /// [`IndexFolder::clear`](crate::saved::IndexFolder::clear) for a file whose
    /// `FieldIndexes` are dropped already. The bytes are what
    /// [`IndexFolder::sizes`](crate::saved::IndexFolder::sizes) gave before.
    ///
    /// It must not call it for what a `FieldIndexes` gives back by itself, or that
    /// would count twice: what [`remove`](super::FieldIndexes::remove) deletes, what
    /// [`open`](super::FieldIndexes::open) deletes, an index that was given up, and all
    /// files of a folder that is cleared while its `FieldIndexes` still exist. These
    /// notice it with the next call, or at the latest when they are dropped.
    ///
    /// A `FieldIndexes` exists as long as a build or a
    /// [`FieldReader`](super::FieldReader) of it does. A pass holds its test, and the
    /// passes keep the result of a filter, with its test, after the filter was closed.
    /// So the indexes of a file are dropped only after
    /// [`Passes::forget`](crate::pass::Passes::forget) for its containers.
    pub fn freed(&self, bytes: u64) {
        self.free(bytes);
    }

    /// These bytes are gone from the disk, or were not written.
    pub(super) fn free(&self, bytes: u64) {
        let less = |used: u64| Some(used.saturating_sub(bytes));
        let _ = self
            .used
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, less);
    }
}

/// A size as the page writes it: `50 GB`, `1.2 GB`, `41 MB`.
pub(super) fn in_short(bytes: u64) -> String {
    let units = [
        (1_000_000_000, "GB"),
        (1_000_000, "MB"),
        (1_000, "kB"),
        (1, "B"),
    ];
    let (unit, name) = units
        .into_iter()
        .find(|(unit, _)| bytes >= *unit)
        .unwrap_or((1, "B"));
    // Rounded down, so that it never says more than there is.
    let (whole, tenth) = (bytes / unit, bytes % unit * 10 / unit);
    if whole < 10 && tenth > 0 {
        format!("{whole}.{tenth} {name}")
    } else {
        format!("{whole} {name}")
    }
}
