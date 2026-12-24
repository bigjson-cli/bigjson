//! Asks from time to time whether a test shall stop.

use std::cell::Cell;

use crate::cancel::Cancel;
use crate::limits::CHUNK_BYTES;

/// How much work is done between two questions, in units.
pub(super) const UNITS: usize = 4_096;

/// So many bytes of a scan are one unit. A comparison of two values is one, too.
const UNIT_BYTES: usize = CHUNK_BYTES as usize / UNITS;

#[cfg(test)]
thread_local! {
    /// How often this thread has asked a signal.
    pub(super) static ASKED: Cell<usize> = const { Cell::new(0) };
    /// After so many questions the signal that is asked is set.
    pub(super) static SET_AFTER: Cell<Option<usize>> = const { Cell::new(None) };
}

/// The signal, and how much was done since it was last asked.
///
/// Every loop of a test whose length depends on the record or on the condition
/// notes its work here, or scans a text with [`cancel`](Self::cancel). So does
/// every operation on a text of the record, before it begins. When the
/// answer is "stop", it ends as if there were nothing more. The result is then
/// wrong, and [`test`](super::eval::test) throws it away: a signal stays set, so
/// asking once more at the end tells whether anything was left out.
pub(super) struct Watch<'c> {
    cancel: &'c Cancel,
    left: Cell<usize>,
}

impl<'c> Watch<'c> {
    pub(super) fn new(cancel: &'c Cancel) -> Self {
        Self {
            cancel,
            left: Cell::new(UNITS),
        }
    }

    /// For a scan, which asks it once for each chunk of its text.
    pub(super) fn cancel(&self) -> &'c Cancel {
        self.cancel
    }

    /// Notes work, and says whether to go on.
    #[inline]
    pub(super) fn go_on(&self, units: usize) -> bool {
        match self.left.get().checked_sub(units) {
            Some(left) => {
                self.left.set(left);
                true
            }
            None => self.ask(),
        }
    }

    /// Notes that a text is about to be gone through once, by a scan or by any
    /// other operation, and says whether to do it.
    #[inline]
    pub(super) fn scans(&self, text: &[u8]) -> bool {
        self.go_on(text.len().min(CHUNK_BYTES as usize) / UNIT_BYTES + 1)
    }

    #[cold]
    fn ask(&self) -> bool {
        #[cfg(test)]
        {
            ASKED.set(ASKED.get() + 1);
            if let Some(left) = SET_AFTER.get() {
                SET_AFTER.set(left.checked_sub(1));
                if left <= 1 {
                    self.cancel.cancel();
                }
            }
        }
        let stop = self.cancel.is_cancelled();
        self.left.set(if stop { 0 } else { UNITS });
        !stop
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_asks_after_so_much_work() {
        let cancel = Cancel::new();
        let asks_after = |work: &dyn Fn(&Watch<'_>) -> bool| {
            let watch = Watch::new(&cancel);
            (0..).take_while(|_| work(&watch)).count()
        };
        cancel.cancel();
        assert_eq!(asks_after(&|watch| watch.go_on(1)), UNITS);
        assert_eq!(asks_after(&|watch| watch.go_on(UNITS + 1)), 0);
        assert_eq!(asks_after(&|watch| watch.scans(b"1")), UNITS);
        let chunk = vec![b' '; 3 * CHUNK_BYTES as usize];
        assert_eq!(asks_after(&|watch| watch.scans(&chunk)), 0);

        let watch = Watch::new(&cancel);
        assert!((0..UNITS).all(|_| watch.go_on(1)));
        assert!((0..10).all(|_| !watch.go_on(1)), "it stays stopped");
    }
}
