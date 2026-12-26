//! What the work on one record may cost (Queries reference, "Limits"): its steps, its
//! memory, and the signal.

use std::cell::{Cell, RefCell};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use super::got::steps_to_write;
use crate::cancel::Cancel;
use crate::cond::Watch;
use crate::limits::{CHUNK_BYTES, KIB, MIB, QUERY_MAX_STEPS};
use crate::query::Value;
use crate::table::{IDLE_MAX, json_text_within};

/// Why the work on a record ends early.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::query) enum Stop {
    /// It has reached a limit.
    Failed,
    /// The signal is set.
    Cancelled,
    /// Whoever gets the outputs wants no more, and knows why.
    Refused,
}

pub(in crate::query) type Res<T> = Result<T, Stop>;

/// So many bytes of a made text are one step.
const TEXT_STEP_BYTES: u64 = 32;

/// The signal is asked after so many steps, which is at least once for each MiB.
const STEPS_BETWEEN_CHECKS: u64 = 1_024;

/// A record that has made more than this goes on only when no other one has.
pub(super) const HEAVY_ABOVE_BYTES: u64 = 64 * MIB;

/// The signal wakes nobody, so whoever waits looks this often.
const CANCEL_CHECK_INTERVAL: Duration = Duration::from_millis(20);

/// Lets one record at a time make more than [`HEAVY_ABOVE_BYTES`].
pub(super) struct Heavy {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    is_taken: bool,
    /// How many wait for it.
    waiting: usize,
}

/// What records may cost. A test has its own.
pub(in crate::query) struct Limits {
    /// The steps for one record.
    steps: u64,
    /// What one record may go over without a byte written.
    idle: u64,
    pub(super) heavy: Heavy,
}

/// One for the whole program: its exports share the memory, too.
pub(in crate::query) static LIMITS: Limits = Limits::new(QUERY_MAX_STEPS, IDLE_MAX);

impl Limits {
    pub(in crate::query) const fn new(steps: u64, idle: u64) -> Self {
        Self {
            steps,
            idle,
            heavy: Heavy::new(),
        }
    }
}

impl Heavy {
    const fn new() -> Self {
        Self {
            state: Mutex::new(State {
                is_taken: false,
                waiting: 0,
            }),
            changed: Condvar::new(),
        }
    }

    /// Waits until no other record is heavy, or until the signal is set.
    fn take(&self, cancel: &Cancel) -> Res<Taken<'_>> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.waiting += 1;
        self.changed.notify_all();
        while state.is_taken && !cancel.is_cancelled() {
            let waited = self.changed.wait_timeout(state, CANCEL_CHECK_INTERVAL);
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        state.waiting -= 1;
        if state.is_taken {
            return Err(Stop::Cancelled);
        }
        state.is_taken = true;
        Ok(Taken(self))
    }

    /// Waits until so many wait at the same time. `false` when that takes too long.
    #[cfg(test)]
    pub(super) fn wait_for_waiting(&self, count: usize, most: Duration) -> bool {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let waited = self
            .changed
            .wait_timeout_while(state, most, |state| state.waiting < count);
        !waited.unwrap_or_else(PoisonError::into_inner).1.timed_out()
    }
}

/// Given back when it is dropped, also when a thread panics.
struct Taken<'h>(&'h Heavy);

impl Drop for Taken<'_> {
    fn drop(&mut self) {
        let mut state = self.0.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.is_taken = false;
        self.0.changed.notify_all();
    }
}

/// The work on one record. Everything is counted before it is done.
///
/// The steps are the units of one [`Watch`], which patterns and comparisons use too.
pub(in crate::query) struct Work<'c> {
    watch: Watch<'c>,
    /// The steps that were counted here. Those of patterns and of comparisons are missing,
    /// so what this leaves of the limit is a little too much.
    counted: Cell<u64>,
    /// The bytes of all texts, lists and objects that were made, also of those that are
    /// gone.
    made: Cell<u64>,
    /// What may still be gone over without a byte written: see [`json_text_within`].
    idle: Cell<u64>,
    limits: &'c Limits,
    taken: RefCell<Option<Taken<'c>>>,
}

impl<'c> Work<'c> {
    pub(super) fn new(cancel: &'c Cancel, limits: &'c Limits) -> Self {
        Self {
            watch: Watch::limited(cancel, limits.steps),
            counted: Cell::new(0),
            made: Cell::new(0),
            idle: Cell::new(limits.idle),
            limits,
            taken: RefCell::new(None),
        }
    }

    /// For the functions of `cond`. They only end early when there is no work left, so
    /// [`check`](Self::check) has to follow.
    pub(super) fn watch(&self) -> &Watch<'c> {
        &self.watch
    }

    pub(super) fn cancel(&self) -> &'c Cancel {
        self.watch.cancel()
    }

    /// All steps so far, also those of patterns and comparisons. Nothing can follow it.
    #[cfg(test)]
    pub(super) fn used(&self) -> u64 {
        let left = (0..).take_while(|_| self.watch.go_on(1)).count();
        self.limits.steps - left as u64
    }

    /// The bytes that were made so far.
    #[cfg(test)]
    pub(super) fn made(&self) -> u64 {
        self.made.get()
    }

    /// Whether the work can go on: after everything that ends early without a word.
    pub(in crate::query) fn check(&self) -> Res<()> {
        if self.watch.is_spent() {
            Err(Stop::Failed)
        } else if self.watch.cancel().is_cancelled() {
            Err(Stop::Cancelled)
        } else {
            Ok(())
        }
    }

    #[inline]
    pub(super) fn spend(&self, steps: u64) -> Res<()> {
        let before = self.counted.get();
        let counted = before.saturating_add(steps);
        self.counted.set(counted);
        // The watch asks after four times as much, which is long where a step is slow.
        if before / STEPS_BETWEEN_CHECKS != counted / STEPS_BETWEEN_CHECKS
            && self.cancel().is_cancelled()
        {
            return Err(Stop::Cancelled);
        }
        if self
            .watch
            .go_on(usize::try_from(steps).unwrap_or(usize::MAX))
        {
            Ok(())
        } else {
            self.check()
        }
    }

    /// For so many items or members that are gone over.
    pub(super) fn spend_each(&self, count: usize) -> Res<()> {
        self.spend(count as u64)
    }

    /// For a text or JSON that is read through.
    #[inline]
    pub(super) fn read(&self, bytes: usize) -> Res<()> {
        self.spend((bytes as u64).div_ceil(KIB))
    }

    /// For what a function of `cond` goes through beyond the part that it counts itself.
    pub(super) fn read_beyond(&self, bytes: usize) -> Res<()> {
        match (bytes as u64).checked_sub(CHUNK_BYTES) {
            Some(rest) if rest > 0 => self.spend(rest.div_ceil(KIB)),
            _ => Ok(()),
        }
    }

    /// For a text that is made.
    pub(super) fn text(&self, bytes: usize) -> Res<()> {
        self.spend((bytes as u64).div_ceil(TEXT_STEP_BYTES))?;
        self.memory(bytes as u64)
    }

    /// For the places of items in a list that is made. Their steps are counted elsewhere.
    pub(super) fn items(&self, count: usize) -> Res<()> {
        self.memory((count as u64).saturating_mul(size_of::<Value<'_>>() as u64))
    }

    /// Notes memory, and waits when the record gets heavy and another one is.
    #[inline]
    fn memory(&self, bytes: u64) -> Res<()> {
        let made = self.made.get().saturating_add(bytes);
        self.made.set(made);
        if made > HEAVY_ABOVE_BYTES && self.taken.borrow().is_none() {
            *self.taken.borrow_mut() = Some(self.limits.heavy.take(self.cancel())?);
        }
        Ok(())
    }

    /// Hands what may be gone over without a byte to whoever writes.
    pub(in crate::query) fn with_idle<T>(&self, write: impl FnOnce(&mut u64) -> T) -> T {
        let mut idle = self.idle.get();
        let written = write(&mut idle);
        self.idle.set(idle);
        written
    }

    /// The JSON text of a value, as `JSON.stringify` of the language gives it. `None` for
    /// one that is not there.
    pub(super) fn json(&self, value: &Value<'_>) -> Res<Option<String>> {
        // Writing has no signal and no steps of its own. Made values share their parts, so a
        // small one can have a text without end.
        self.spend(steps_to_write(value))?;
        self.check()?;
        let left = self.limits.steps.saturating_sub(self.counted.get());
        let most = usize::try_from(left.saturating_mul(TEXT_STEP_BYTES)).unwrap_or(usize::MAX);
        // Its size is only known when it is there. A text that makes the record heavy waits
        // with these bytes in its hands, once.
        let text = self
            .with_idle(|idle| json_text_within(value, most, idle))
            .map_err(|_| Stop::Failed)?;
        if let Some(text) = &text {
            self.text(text.len())?;
        }
        Ok(text)
    }

    /// A value once more. Lists and objects share their parts, a made text does not.
    pub(super) fn copy<'a>(&self, value: &Value<'a>) -> Res<Value<'a>> {
        if let Value::Text(std::borrow::Cow::Owned(text)) = value {
            self.text(text.len())?;
        }
        Ok(value.clone())
    }
}
