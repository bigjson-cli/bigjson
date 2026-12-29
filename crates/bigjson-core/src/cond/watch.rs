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
///
/// A query has a limit for its work, too: see [`limited`](Self::limited).
pub(crate) struct Watch<'c> {
    cancel: &'c Cancel,
    left: Cell<usize>,
    /// With a limit: the units that may follow those in `left`.
    kept_back: Cell<Option<u64>>,
    is_spent: Cell<bool>,
    /// So many bytes of a text count at most. More make no difference to the signal, which
    /// is asked for each chunk anyway.
    counted_max: usize,
}

impl<'c> Watch<'c> {
    pub(crate) fn new(cancel: &'c Cancel) -> Self {
        Self {
            cancel,
            left: Cell::new(UNITS),
            kept_back: Cell::new(None),
            is_spent: Cell::new(false),
            counted_max: CHUNK_BYTES as usize,
        }
    }

    /// As [`new`](Self::new), and after so many units it says "stop" for good, as if
    /// the signal were set. Work that has more units than are left is not begun. A text
    /// counts with its whole length here.
    pub(crate) fn limited(cancel: &'c Cancel, units: u64) -> Self {
        let watch = Self {
            counted_max: usize::MAX,
            ..Self::new(cancel)
        };
        watch.share_out(units);
        watch
    }

    /// Whether the units are used up: whether it has said "stop" because of them. Tells
    /// a limit from a signal.
    pub(crate) fn is_spent(&self) -> bool {
        self.is_spent.get()
    }

    /// Divides what a limit leaves: so many units are used before the next question.
    fn share_out(&self, units: u64) {
        let left = usize::try_from(units).map_or(UNITS, |units| units.min(UNITS));
        self.left.set(left);
        self.kept_back.set(Some(units - left as u64));
    }

    /// For a scan, which asks it once for each chunk of its text.
    pub(crate) fn cancel(&self) -> &'c Cancel {
        self.cancel
    }

    /// Notes work, and says whether to go on.
    #[inline]
    pub(crate) fn go_on(&self, units: usize) -> bool {
        match self.left.get().checked_sub(units) {
            Some(left) => {
                self.left.set(left);
                true
            }
            None => self.ask(units),
        }
    }

    /// Notes that a text is about to be gone through once, by a scan or by any
    /// other operation, and says whether to do it.
    #[inline]
    pub(crate) fn scans(&self, text: &[u8]) -> bool {
        self.go_on(text.len().min(self.counted_max) / UNIT_BYTES + 1)
    }

    #[cold]
    fn ask(&self, units: usize) -> bool {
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
        if self.cancel.is_cancelled() || self.is_spent.get() {
            self.left.set(0);
            return false;
        }
        let Some(kept_back) = self.kept_back.get() else {
            self.left.set(UNITS);
            return true;
        };
        let rest = (self.left.get() as u64 + kept_back).checked_sub(units as u64);
        self.is_spent.set(rest.is_none());
        self.share_out(rest.unwrap_or(0));
        rest.is_some()
    }
}

impl Watch<'_> {
    /// How many units are left before a limit: 0 when they are spent, and `u64::MAX` when
    /// there is no limit.
    pub(crate) fn units_left(&self) -> u64 {
        match self.kept_back.get() {
            Some(kept_back) => self.left.get() as u64 + kept_back,
            None => u64::MAX,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cond::Val;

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

    #[test]
    fn a_limit_ends_a_test_like_a_signal() {
        let cancel = Cancel::new();
        let watch = Watch::limited(&cancel, 10);
        assert!((0..10).all(|_| watch.go_on(1)));
        assert!(!watch.is_spent(), "nothing was left out");
        assert!((0..10).all(|_| !watch.go_on(1)), "it stays stopped");
        assert!(watch.is_spent());
        assert!(!cancel.is_cancelled(), "the signal is that of others");

        // What does not fit any more is not begun, and nothing smaller after it.
        let watch = Watch::limited(&cancel, 10);
        assert!(!watch.go_on(11) && watch.is_spent());
        assert!(!watch.go_on(1) && !watch.scans(b"1"));
        assert!(!Watch::limited(&cancel, 0).go_on(1));

        // A limit counts to the unit, also behind the questions to the signal.
        let units = 3 * UNITS + 5;
        for piece in [1, 7, UNITS, UNITS + 1, 2 * UNITS] {
            let watch = Watch::limited(&cancel, units as u64);
            let done = (0..).take_while(|_| watch.go_on(piece)).count();
            assert_eq!(done, units / piece, "pieces of {piece}");
            assert!(watch.is_spent(), "pieces of {piece}");
        }

        // A signal is no limit, whether there is a limit or not.
        let watch = Watch::limited(&cancel, 2 * UNITS as u64);
        let plain = Watch::new(&cancel);
        assert!((0..=UNITS).all(|_| watch.go_on(1) && plain.go_on(1)));
        cancel.cancel();
        let until_asked = |watch: &Watch<'_>| (0..).take_while(|_| watch.go_on(1)).count();
        assert_eq!(until_asked(&plain), UNITS);
        assert!(until_asked(&watch) < UNITS);
        assert!((0..3 * UNITS).all(|_| !watch.go_on(1) && !plain.go_on(1)));
        assert!(!watch.is_spent() && !plain.is_spent());
    }

    #[test]
    fn a_long_text_counts_in_full_within_a_limit() {
        let cancel = Cancel::new();
        let chunks = 16;
        let long = vec![b' '; chunks * CHUNK_BYTES as usize];
        let units = chunks * UNITS + 1;
        assert!(!Watch::limited(&cancel, units as u64 - 1).scans(&long));
        let watch = Watch::limited(&cancel, units as u64);
        assert!(watch.scans(&long) && !watch.go_on(1));
    }

    /// The same through what a condition does.
    #[test]
    fn a_comparison_without_units_says_no() {
        let cancel = Cancel::new();
        let text = |text: &'static str| Val::Text(text.into());
        let watch = Watch::limited(&cancel, 1);
        assert!(super::super::equal(&text("a"), &text("a"), &watch));
        assert!(!super::super::equal(&text("a"), &text("a"), &watch));
        assert!(watch.is_spent());
    }

    #[test]
    fn it_tells_how_much_is_left() {
        let cancel = Cancel::new();
        let units = 3 * UNITS as u64 + 5;
        let watch = Watch::limited(&cancel, units);
        assert_eq!(watch.units_left(), units);
        for done in 1..=units {
            assert!(watch.go_on(1));
            assert_eq!(watch.units_left(), units - done);
        }
        assert!(!watch.go_on(1) && watch.is_spent());
        assert_eq!(watch.units_left(), 0);

        // Work that did not fit takes all that was left with it.
        let watch = Watch::limited(&cancel, units);
        assert!(!watch.go_on(units as usize + 1));
        assert_eq!(watch.units_left(), 0);

        let plain = Watch::new(&cancel);
        assert!(plain.go_on(7));
        assert_eq!(plain.units_left(), u64::MAX);
    }
}
