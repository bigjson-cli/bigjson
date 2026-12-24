//! The compiled conditions of all open filters: each one is there once, only as
//! long as somebody uses it, and all together they have a limit.
//!
//! A compiled condition can take hundreds of megabytes. The passes keep the tests
//! of closed filters with their results, so what a test holds is only a [`Slot`],
//! which has the condition as long as a view, a window or an export holds it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use bigjson_core::cond::Condition;
use bigjson_core::limits::{GIB, MIB};

use super::guess::filter_bytes;
use super::lock;
use super::passes::threads;
use crate::failure::Failure;
use crate::protocol::ErrorCode;

/// The most memory that the conditions of all tabs may take, by the guess of
/// [`filter_bytes`]. One that replaces another may come on top until that one is
/// closed, so for a moment it can be twice as much.
const ALL_MAX_BYTES: u64 = GIB;

/// A condition that takes less is always allowed: nobody has to clear the large
/// filter of another tab to look for a number.
const SMALL_BYTES: u64 = 16 * MIB;

/// The conditions that are in use, by the names of their filters. Clones share
/// them.
#[derive(Clone)]
pub(crate) struct Conditions {
    uses: Arc<Mutex<HashMap<String, Use>>>,
    max_bytes: u64,
    small_bytes: u64,
}

/// What is known of a filter that is open, will be, or has a kept result.
struct Use {
    slot: Weak<Slot>,
    /// How many are about to compile it.
    pending: usize,
    /// The guess.
    bytes: u64,
}

impl Use {
    fn is_live(&self) -> bool {
        self.pending > 0 || self.slot.upgrade().is_some_and(|slot| slot.is_taken())
    }
}

impl Default for Conditions {
    fn default() -> Self {
        Self::with_limits(ALL_MAX_BYTES, SMALL_BYTES)
    }
}

/// The place of a condition. Two filters with one name share it.
#[derive(Default)]
pub(crate) struct Slot {
    condition: Mutex<Weak<Condition>>,
}

/// Keeps a condition in its place.
#[derive(Clone)]
pub(crate) struct Placed {
    slot: Arc<Slot>,
    condition: Arc<Condition>,
}

/// The room for a condition that is not compiled yet. Dropped, it is given back.
pub(crate) struct Room {
    conditions: Conditions,
    name: String,
}

impl Conditions {
    fn with_limits(max_bytes: u64, small_bytes: u64) -> Self {
        Self {
            uses: Arc::default(),
            max_bytes,
            small_bytes,
        }
    }

    /// The condition of this name, if somebody uses it.
    pub fn find(&self, name: &str) -> Option<Placed> {
        let slot = lock(&self.uses).get(name)?.slot.upgrade()?;
        slot.placed()
    }

    /// Makes room for the condition of a filter with this text, before it is
    /// compiled. `replaced` is the name of the filter whose view the page is
    /// likely to close when this one is open: it does not count.
    ///
    /// # Errors
    ///
    /// `filter` when it, or all conditions together, would take too much. The
    /// protocol has no code of its own for this, and with this one the page keeps
    /// the old view and says it at the filter.
    pub fn room(&self, name: &str, text: &str, replaced: Option<&str>) -> Result<Room, Failure> {
        self.room_for(name, filter_bytes(text, threads()), replaced)
    }

    fn room_for(&self, name: &str, bytes: u64, replaced: Option<&str>) -> Result<Room, Failure> {
        let refused = |message: &str| Err(Failure::new(ErrorCode::Filter, message));
        if bytes > self.max_bytes {
            return refused(
                "This filter needs too much memory. Use fewer or simpler regular expressions.",
            );
        }
        let mut uses = lock(&self.uses);
        // Those that neither a view nor a kept result needs any more.
        uses.retain(|_, one| one.pending > 0 || one.slot.strong_count() > 0);
        let others = uses.iter().filter(|(other, one)| {
            *other != name && Some(other.as_str()) != replaced && one.is_live()
        });
        let others: u64 = others.map(|(_, one)| one.bytes).sum();
        if bytes >= self.small_bytes && others + bytes > self.max_bytes {
            return refused("The open filters need too much memory. Clear one of them first.");
        }
        let one = uses.entry(name.to_owned()).or_insert_with(|| Use {
            slot: Weak::new(),
            pending: 0,
            bytes,
        });
        one.pending += 1;
        Ok(Room {
            conditions: self.clone(),
            name: name.to_owned(),
        })
    }
}

impl Room {
    /// Puts the condition into its place, or drops it when there is one already.
    pub fn place(self, condition: Condition) -> Placed {
        let mut uses = lock(&self.conditions.uses);
        let known = uses.get(&self.name).and_then(|one| one.slot.upgrade());
        if let Some(placed) = known.as_ref().and_then(|slot| slot.placed()) {
            return placed;
        }
        let slot = known.unwrap_or_default();
        let condition = Arc::new(condition);
        *lock(&slot.condition) = Arc::downgrade(&condition);
        if let Some(one) = uses.get_mut(&self.name) {
            one.slot = Arc::downgrade(&slot);
        }
        Placed { slot, condition }
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        if let Some(one) = lock(&self.conditions.uses).get_mut(&self.name) {
            one.pending -= 1;
        }
    }
}

impl Placed {
    pub fn condition(&self) -> &Condition {
        &self.condition
    }

    pub fn slot(&self) -> Arc<Slot> {
        Arc::clone(&self.slot)
    }
}

thread_local! {
    /// The condition that this thread uses for the chunk that it is testing. All
    /// threads would otherwise count the same number up and down for each record.
    static AT_WORK: RefCell<Option<Placed>> = const { RefCell::new(None) };
}

/// Lets go of the condition of a chunk at the end of the chunk, also by a panic.
pub(crate) struct ChunkEnd;

impl Drop for ChunkEnd {
    fn drop(&mut self) {
        let used = AT_WORK.take();
        drop(used);
    }
}

impl Slot {
    fn placed(self: &Arc<Self>) -> Option<Placed> {
        let condition = lock(&self.condition).upgrade()?;
        Some(Placed {
            slot: Arc::clone(self),
            condition,
        })
    }

    fn is_taken(&self) -> bool {
        lock(&self.condition).strong_count() > 0
    }

    /// Asks the condition about a record. `None` when nobody uses it any more:
    /// then the pass was stopped, too. Until the end of the chunk the thread keeps
    /// the condition: see [`ChunkEnd`].
    pub fn with<T>(self: &Arc<Self>, question: impl FnOnce(&Condition) -> T) -> Option<T> {
        AT_WORK.with_borrow_mut(|used| {
            if !used
                .as_ref()
                .is_some_and(|used| Arc::ptr_eq(&used.slot, self))
            {
                *used = self.placed();
            }
            Some(question(used.as_ref()?.condition()))
        })
    }
}

#[cfg(test)]
mod tests {
    use bigjson_core::cond::compile;

    use super::*;

    /// The one after another, or why not.
    fn open(all: &Conditions, name: &str, bytes: u64, replaced: Option<&str>) -> Option<Placed> {
        let room = all.room_for(name, bytes, replaced).ok()?;
        Some(room.place(compile("a = 1").expect("it compiles")))
    }

    fn refusal(all: &Conditions, bytes: u64) -> String {
        let failure = all.room_for("other", bytes, None).err().expect("no room");
        assert_eq!(failure.code, ErrorCode::Filter);
        failure.message
    }

    #[test]
    fn open_filters_have_a_limit_together() {
        assert_eq!(Conditions::default().max_bytes, 1 << 30);
        assert_eq!(Conditions::default().small_bytes, 16 << 20);
        let all = Conditions::with_limits(100, 10);
        let first = open(&all, "1", 60, None).expect("the first");
        assert!(refusal(&all, 41).contains("Clear one of them"));
        let second = open(&all, "2", 40, None).expect("it just fits");
        // One that is open takes no more memory for another view.
        assert!(open(&all, "1", 60, None).is_some());
        // Its result is kept, without the condition.
        let kept = first.slot();
        drop(first);
        assert!(all.find("1").is_none());
        let again = open(&all, "1", 60, None).expect("there is room again");
        assert!(Arc::ptr_eq(&again.slot(), &kept));
        drop((second, again));
        assert!(open(&all, "3", 100, None).is_some());
    }

    #[test]
    fn a_small_filter_is_always_allowed() {
        let all = Conditions::with_limits(100, 10);
        let _large = open(&all, "1", 100, None).expect("the first");
        assert!(open(&all, "2", 9, None).is_some());
        assert!(refusal(&all, 10).contains("Clear one of them"));
    }

    #[test]
    fn one_that_is_too_large_alone_is_refused() {
        let all = Conditions::with_limits(100, 10);
        let alone = refusal(&all, 101);
        assert!(
            alone.starts_with("This filter needs too much memory"),
            "{alone}"
        );
        let failure = all.room_for("2", 101, Some("1")).err();
        assert_eq!(failure.expect("no room").message, alone);
    }

    #[test]
    fn a_filter_may_replace_another() {
        let all = Conditions::with_limits(100, 10);
        let _first = open(&all, "1", 90, None).expect("the first");
        let second = open(&all, "2", 90, Some("1"));
        let _second = second.expect("the first one goes when this one is there");
        // But it did not go.
        assert!(open(&all, "3", 90, Some("2")).is_none());
    }

    /// Many come at once: they are refused before they are compiled.
    #[test]
    fn a_filter_counts_before_it_is_compiled() {
        let all = Conditions::with_limits(100, 10);
        let room = all.room_for("1", 60, None).expect("there is room");
        assert!(all.room_for("2", 60, None).is_err());
        // The same one counts once.
        let same = all.room_for("1", 60, None).expect("there is room");
        drop(room);
        assert!(all.room_for("2", 60, None).is_err());
        // It did not compile.
        drop(same);
        assert!(all.room_for("2", 60, None).is_ok());
    }
}
