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
use bigjson_text::{Text, filters};

use super::guess::{filter_bytes, search_bytes};
use super::lock;
use super::passes::threads;
use crate::failure::Failure;
use crate::protocol::{ContainerPath, ErrorCode, FileId, SearchIn};
use crate::session::chain::Chain;

/// The most memory that the conditions of all tabs may take, by the guess of
/// [`filter_bytes`]. One that replaces others may come on top until those are
/// closed: see [`Conditions::room`].
const ALL_MAX_BYTES: u64 = GIB;

/// A condition that takes less does not have to fit beside the large ones: nobody
/// has to clear the large filter of another tab to look for a number.
const SMALL_BYTES: u64 = 16 * MIB;

/// The most that all small ones may take together. Many of them are much, too.
const ALL_SMALL_MAX_BYTES: u64 = GIB;

/// So many small ones are allowed in each tab, whatever the others take.
const SMALL_ALWAYS: usize = 2;

/// A filter for which there is no room. The page says it at the filter.
fn refused(message: &Text) -> Failure {
    Failure::said(ErrorCode::Filter, message.clone())
}

/// The conditions that are in use, by the names of their filters. Clones share
/// them.
#[derive(Clone)]
pub(crate) struct Conditions {
    uses: Arc<Mutex<Uses>>,
    limits: Limits,
}

#[derive(Clone, Copy)]
struct Limits {
    all: u64,
    small: u64,
    all_small: u64,
}

#[derive(Default)]
struct Uses {
    by_name: HashMap<String, Use>,
    /// The number of the last [`Room`].
    last: u64,
}

/// What is known of a filter that is open, will be, or has a kept result.
struct Use {
    slot: Weak<Slot>,
    /// The views that have it or will have it.
    rooms: Vec<Holder>,
    /// The guess.
    bytes: u64,
    /// The names of the open filter and of the newer one that passed this one by while it
    /// was being compiled: there is no room for all three. See [`Uses::is_passed_by`].
    passed_by: Option<[String; 2]>,
}

struct Holder {
    /// Those that came later have higher ones.
    number: u64,
    list: List,
    /// The condition is there.
    is_open: bool,
}

/// What a view shows, and where. A tab has one filter for it: the page opens the
/// view of the next filter and then closes the one before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct List {
    pub tab: u64,
    pub file: FileId,
    pub container: ContainerPath,
}

impl List {
    /// What the tally of a tab has in the place of a list. No view has it, so a tally takes no
    /// room of a view, and the next tally of the tab replaces it.
    pub fn of_tally(tab: u64) -> Self {
        Self {
            tab: u64::MAX - tab,
            file: FileId(0),
            container: ContainerPath(Vec::new()),
        }
    }

    fn is_tally(&self) -> bool {
        *self == Self::of_tally(u64::MAX - self.tab)
    }

    /// Whether one of the two is the tally of the tab in which the other is a view. The page
    /// gives both the next filter, one after the other.
    fn goes_with(&self, other: &Self) -> bool {
        *self == Self::of_tally(other.tab) || *other == Self::of_tally(self.tab)
    }
}

impl Use {
    /// Whether only the tally of this tab still has it: the view has gone on, more than once
    /// perhaps, and the tally follows. That must not stand in the way of the user: see
    /// [`Conditions::room`].
    fn is_left_to_tally(&self, tab: u64) -> bool {
        let tally = List::of_tally(tab);
        !self.rooms.is_empty() && self.rooms.iter().all(|room| room.list == tally)
    }

    /// Whether it is compiled, and only the tally of this list has it: the next tally of the
    /// tab, which asks now, ends that one. It can have two such filters.
    fn is_before_tally(&self, next: &List) -> bool {
        let mut rooms = self.rooms.iter();
        next.is_tally()
            && !self.rooms.is_empty()
            && rooms.all(|room| room.is_open && room.list == *next)
    }

    /// A window or an export can still have it when the view is closed.
    fn is_live(&self) -> bool {
        !self.rooms.is_empty() || self.slot.upgrade().is_some_and(|slot| slot.is_taken())
    }
}

impl Default for Conditions {
    fn default() -> Self {
        Self::with_limits(Limits {
            all: ALL_MAX_BYTES,
            small: SMALL_BYTES,
            all_small: ALL_SMALL_MAX_BYTES,
        })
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

/// The room for the condition of a view, from before it is compiled until the view
/// is closed. Dropped, it is given back.
pub(crate) struct Room {
    conditions: Conditions,
    name: String,
    number: u64,
}

impl Conditions {
    fn with_limits(limits: Limits) -> Self {
        Self {
            uses: Arc::default(),
            limits,
        }
    }

    /// Makes room for the condition of a view, before it is compiled. One that
    /// somebody uses already needs no more.
    ///
    /// What the new view will replace does not count: the newest open view of the
    /// same list, and the newest one that is still being compiled, because the user
    /// goes on typing. When that one is compiled then, it is [refused](Room::place) if it
    /// does not fit beside both others. Nor does the filter count that only the tally of the
    /// tab still has, because the tally follows the views, nor for the next tally of the tab what
    /// only the one before has. A tally can have two filters, and the first does not count for the
    /// second either.
    ///
    /// So the limit is one for new filters, and no bound for what is there: each tab can have
    /// its old filters on top as long as the page has not closed them and its tally has not
    /// followed. In a random run, with one filter for each tally, all together took up to 3.4
    /// times the limit while filters changed, 3.9 times with those that were being compiled,
    /// and 2.6 times at rest.
    ///
    /// # Errors
    ///
    /// `filter` when it, or all conditions together, would take too much. The
    /// protocol has no code of its own for this, and with this one the page keeps
    /// the old view and says it at the filter.
    pub fn room(&self, name: &str, chain: &Chain, list: &List) -> Result<Room, Failure> {
        if let Some(room) = self.share(name, list) {
            return Ok(room);
        }
        // Without the lock: the text can be long.
        let bytes = chain.links().map(|link| match link.search {
            true => {
                // Its path is read as a filter is.
                let place = link.search_in.as_ref().map(SearchIn::text);
                let place = place.map_or(0, |place| filter_bytes(place, threads()));
                search_bytes(&link.text, threads()).saturating_add(place)
            }
            false => filter_bytes(&link.text, threads()),
        });
        self.room_for(name, bytes.fold(0, u64::saturating_add), list)
    }

    /// Room for one more view of a filter that somebody uses.
    fn share(&self, name: &str, list: &List) -> Option<Room> {
        let mut uses = lock(&self.uses);
        uses.can_share(name)
            .then(|| self.add(&mut uses, name, 0, list))
    }

    fn room_for(&self, name: &str, bytes: u64, list: &List) -> Result<Room, Failure> {
        let mut uses = lock(&self.uses);
        // Those that neither a view nor a kept result needs any more.
        uses.by_name
            .retain(|_, one| !one.rooms.is_empty() || one.slot.strong_count() > 0);
        uses.forget_passed_by();
        // It can have come meanwhile.
        if !uses.can_share(name) {
            let checked = self.limits.check(&uses, name, bytes, list);
            let passed = checked.map_err(refused)?;
            if let Some(Passed { name: passed, open }) = passed
                && let Some(one) = uses.by_name.get_mut(&passed)
            {
                one.passed_by = Some([open, name.to_owned()]);
            }
            // It has room of its own now.
            if let Some(one) = uses.by_name.get_mut(name) {
                one.passed_by = None;
            }
        }
        Ok(self.add(&mut uses, name, bytes, list))
    }

    /// `bytes` matters only when nothing is known of the filter yet.
    fn add(&self, uses: &mut Uses, name: &str, bytes: u64, list: &List) -> Room {
        uses.last += 1;
        let number = uses.last;
        let one = uses.by_name.entry(name.to_owned());
        let one = one.or_insert_with(|| Use {
            slot: Weak::new(),
            rooms: Vec::new(),
            bytes,
            passed_by: None,
        });
        one.rooms.push(Holder {
            number,
            list: list.clone(),
            is_open: false,
        });
        Room {
            conditions: self.clone(),
            name: name.to_owned(),
            number,
        }
    }

    /// Whether anybody uses the filter of this name.
    #[cfg(test)]
    pub fn has(&self, name: &str) -> bool {
        let uses = lock(&self.uses);
        uses.by_name.get(name).is_some_and(Use::is_live)
    }
}

/// A filter that is being compiled, and that a newer one passes by.
struct Passed {
    name: String,
    /// The open one of the same list.
    open: String,
}

impl Limits {
    /// Whether there is room for a condition of this size, or what to tell. The answer
    /// names the one that is passed by for it, if there is one.
    fn check(
        self,
        uses: &Uses,
        name: &str,
        bytes: u64,
        list: &List,
    ) -> Result<Option<Passed>, &'static Text> {
        if bytes > self.all {
            return Err(&filters::NEEDS_TOO_MUCH_MEMORY);
        }
        let replaced = [true, false].map(|is_open| uses.replaced(list, is_open));
        let others = uses.by_name.iter().filter(|(other, one)| {
            *other != name
                && !replaced.contains(&Some(other.as_str()))
                && one.is_live()
                && !one.is_left_to_tally(list.tab)
                && !one.is_before_tally(list)
        });
        let is_small = bytes < self.small;
        // The large ones have to fit beside all others, the small ones beside the
        // small ones.
        let others = others
            .map(|(_, one)| one.bytes)
            .filter(|other| !is_small || *other < self.small)
            .sum::<u64>();
        let most = if is_small { self.all_small } else { self.all };
        let is_allowed = is_small && uses.rooms_of(list.tab) < SMALL_ALWAYS;
        if is_allowed {
            return Ok(None);
        }
        if others + bytes > most {
            return Err(&filters::NO_ROOM);
        }
        let [Some(open), Some(typed)] = replaced else {
            return Ok(None);
        };
        // The open one may stay until the new one is there. The one before does not then.
        let typed_bytes = uses.by_name.get(typed).map_or(0, |one| one.bytes);
        let counts = !is_small || typed_bytes < self.small;
        let fits = !counts || others + typed_bytes + bytes <= most;
        Ok((!fits).then(|| Passed {
            name: typed.to_owned(),
            open: open.to_owned(),
        }))
    }
}

impl Uses {
    fn is_live(&self, name: &str) -> bool {
        self.by_name.get(name).is_some_and(Use::is_live)
    }

    /// Whether this one is refused when it is compiled: as long as the two are there for
    /// which it has no room.
    fn is_passed_by(&self, name: &str) -> bool {
        let one = self.by_name.get(name);
        let others = one.and_then(|one| one.passed_by.as_ref());
        others.is_some_and(|others| others.iter().all(|other| self.is_live(other)))
    }

    /// Whether another view may have this one, too, without a look at the room.
    fn can_share(&self, name: &str) -> bool {
        self.is_live(name) && !self.is_passed_by(name)
    }

    /// Those that have room again are not refused later, when filters with the same names
    /// come once more.
    fn forget_passed_by(&mut self) {
        let names = self.by_name.keys();
        let free: Vec<String> = names
            .filter(|name| !self.is_passed_by(name))
            .cloned()
            .collect();
        for name in free {
            if let Some(one) = self.by_name.get_mut(&name) {
                one.passed_by = None;
            }
        }
    }

    /// How many views with a filter a tab has or will have.
    fn rooms_of(&self, tab: u64) -> usize {
        let rooms = self.by_name.values().flat_map(|one| &one.rooms);
        rooms.filter(|room| room.list.tab == tab).count()
    }

    /// The name of the filter whose view will be closed when the next one of this
    /// list is open: that of the newest one. `None` when another view has it, too, but for the
    /// tally of the tab, and for a tally the views of its tab.
    fn replaced(&self, list: &List, is_open: bool) -> Option<&str> {
        let rooms = self.by_name.iter().flat_map(|(name, one)| {
            let rooms = one.rooms.iter();
            rooms.map(move |room| {
                let mut others = one.rooms.iter().filter(|other| other.number != room.number);
                let is_only = others.all(|other| other.list.goes_with(&room.list));
                (room, name.as_str(), is_only)
            })
        });
        let own = rooms.filter(|(room, ..)| room.is_open == is_open && room.list == *list);
        let (_, name, is_only) = own.max_by_key(|(room, ..)| room.number)?;
        is_only.then_some(name)
    }
}

impl Room {
    /// The condition, if somebody has compiled it already.
    pub fn find(&self) -> Option<Placed> {
        let mut uses = lock(&self.conditions.uses);
        let one = uses.by_name.get_mut(&self.name)?;
        let placed = one.slot.upgrade()?.placed()?;
        one.opened(self.number);
        Some(placed)
    }

    /// Puts the condition into its place, or drops it when there is one already.
    ///
    /// # Errors
    ///
    /// `filter` when a newer filter of the same list has passed it by, and there is no room
    /// for both beside one that is still open.
    pub fn place(&self, condition: Condition) -> Result<Placed, Failure> {
        let mut uses = lock(&self.conditions.uses);
        if uses.is_passed_by(&self.name) {
            return Err(refused(&filters::NO_ROOM));
        }
        let one = uses.by_name.get_mut(&self.name);
        let known = one.as_ref().and_then(|one| one.slot.upgrade());
        let there = known.as_ref().and_then(|slot| slot.placed());
        let placed = there.unwrap_or_else(|| {
            let slot = known.unwrap_or_default();
            let condition = Arc::new(condition);
            *lock(&slot.condition) = Arc::downgrade(&condition);
            Placed { slot, condition }
        });
        if let Some(one) = one {
            one.slot = Arc::downgrade(&placed.slot);
            one.opened(self.number);
        }
        Ok(placed)
    }
}

impl Use {
    fn opened(&mut self, number: u64) {
        let own = self.rooms.iter_mut().find(|room| room.number == number);
        if let Some(room) = own {
            room.is_open = true;
        }
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        if let Some(one) = lock(&self.conditions.uses).by_name.get_mut(&self.name) {
            one.rooms.retain(|room| room.number != self.number);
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
    use crate::protocol::{PathStep, StageFilter};

    fn conditions() -> Conditions {
        Conditions::with_limits(Limits {
            all: 100,
            small: 10,
            all_small: 50,
        })
    }

    /// The list on the screen of a tab.
    fn list(tab: u64) -> List {
        List {
            tab,
            file: FileId(1),
            container: ContainerPath(Vec::new()),
        }
    }

    fn room(all: &Conditions, name: &str, bytes: u64, list: List) -> Result<Room, String> {
        all.room_for(name, bytes, &list).map_err(|failure| {
            assert_eq!(failure.code(), ErrorCode::Filter);
            failure.message().to_owned()
        })
    }

    /// The place of a view that is open.
    fn open(
        all: &Conditions,
        name: &str,
        bytes: u64,
        list: List,
    ) -> Result<(Room, Placed), String> {
        let room = room(all, name, bytes, list)?;
        let placed = room.find();
        let placed = match placed {
            Some(placed) => placed,
            None => place(&room)?,
        };
        Ok((room, placed))
    }

    /// What follows when the condition of a view is compiled.
    fn place(room: &Room) -> Result<Placed, String> {
        let placed = room.place(compile("a = 1").expect("it compiles"));
        placed.map_err(|failure| {
            assert_eq!(failure.code(), ErrorCode::Filter);
            failure.message().to_owned()
        })
    }

    /// A path is read as a filter is, so a long one needs as much.
    #[test]
    fn the_path_of_a_search_needs_room() {
        let path = "a".repeat(10_000);
        let fits = |search_in| {
            let all = Conditions::with_limits(Limits {
                all: search_bytes("x", threads()) + filter_bytes(&path, threads()) - 1,
                small: 0,
                all_small: 0,
            });
            let link = StageFilter {
                text: "x".to_owned(),
                rest: false,
                search: true,
                search_in,
            };
            let chain = Chain::of(String::new(), vec![link]).expect("it is short");
            let chain = chain.expect("a search");
            all.room(&chain.name(), &chain, &list(1)).is_ok()
        };
        assert!(fits(None));
        assert!(fits(Some(SearchIn::Path("a".to_owned()))));
        assert!(!fits(Some(SearchIn::Path(path.clone()))));
    }

    fn is_full<T>(opened: Result<T, String>) -> bool {
        opened
            .err()
            .is_some_and(|message| message == filters::NO_ROOM.as_str())
    }

    #[test]
    fn open_filters_have_a_limit_together() {
        let limits = Conditions::default().limits;
        assert_eq!(
            (limits.all, limits.small, limits.all_small),
            (1 << 30, 16 << 20, 1 << 30)
        );
        let all = conditions();
        let (first_room, first) = open(&all, "1", 60, list(1)).expect("the first");
        assert!(is_full(open(&all, "2", 41, list(2))));
        let second = open(&all, "2", 40, list(2)).expect("it just fits");
        // One that is open takes no more memory for another view.
        drop(open(&all, "1", 60, list(3)).expect("it is there"));
        // A window still has it.
        drop(first_room);
        assert!(is_full(open(&all, "3", 41, list(3))));
        // Its result is kept, without the condition.
        let kept = first.slot();
        drop(first);
        let again = open(&all, "1", 60, list(1)).expect("there is room again");
        assert!(Arc::ptr_eq(&again.1.slot(), &kept));
        drop((second, again));
        assert!(open(&all, "3", 100, list(3)).is_ok());
    }

    /// The tally of a tab has its room beside the views: it takes none of theirs, and is not
    /// taken for one of them.
    #[test]
    fn a_tally_is_no_view() {
        let all = conditions();
        let full = open(&all, "large", 95, list(2)).expect("the first");
        let small: Vec<_> = (0..5)
            .map(|n| open(&all, &format!("small {n}"), 9, list(3)))
            .collect();
        assert!(small.iter().all(Result::is_ok));
        // Two small ones are always allowed in a tab, whatever its tally has.
        let tally = open(&all, "tally", 9, List::of_tally(1));
        let views = [1, 2].map(|n| open(&all, &format!("view {n}"), 9, list(1)));
        assert!(tally.is_ok() && views.iter().all(Result::is_ok));
        drop((full, small, tally, views));

        // The view goes on twice before its tally follows. That of another tab stays.
        let tally = open(&all, "a", 60, List::of_tally(1)).expect("the first");
        let view = open(&all, "a", 60, list(1)).expect("the same");
        let next = open(&all, "b", 60, list(1)).expect("the next filter");
        drop(view);
        assert!(is_full(open(&all, "c", 60, list(2))));
        let last = open(&all, "c", 60, list(1)).expect("the one after it");
        drop(next);
        let follows = open(&all, "c", 60, List::of_tally(1));
        assert!(follows.is_ok());
        drop((tally, last, follows));

        // One that a view of another file still has counts, whatever the tally has.
        let elsewhere = List {
            file: FileId(7),
            ..list(1)
        };
        let view = open(&all, "a", 60, elsewhere).expect("the first");
        let tally = open(&all, "a", 60, List::of_tally(1)).expect("the same");
        assert!(is_full(open(&all, "b", 60, list(1))));
        drop((view, tally));
    }

    /// It has two filters when a search looks in the value of a key: one for the objects, and one
    /// for the lists.
    #[test]
    fn a_tally_of_two_filters_makes_room_for_the_next() {
        let all = conditions();
        let pair = |name: &str| {
            ["object", "list"].map(|kind| {
                let name = format!("{name} {kind}");
                open(&all, &name, 40, List::of_tally(1)).expect(&name)
            })
        };
        // The one before is there until the next one has both.
        let mut before = pair("a");
        for name in ["b", "c", "d"] {
            before = pair(name);
        }
        // For everybody else they count.
        assert!(is_full(open(&all, "other", 40, List::of_tally(2))));
        assert!(is_full(open(&all, "other", 40, list(2))));
        drop(before);

        // So does one that a view of another tab has, too.
        let view = open(&all, "seen", 70, list(2)).expect("the first");
        let tally = open(&all, "seen", 70, List::of_tally(1)).expect("the same");
        assert!(is_full(open(&all, "next", 40, List::of_tally(1))));
        drop((view, tally));

        // Two that are still being compiled count: nobody has ended them.
        let all = conditions();
        let typed = ["x", "y"].map(|name| room(&all, name, 60, List::of_tally(1)).expect(name));
        assert!(is_full(room(&all, "z", 60, List::of_tally(1))));
        drop(typed);
    }

    #[test]
    fn a_small_filter_needs_no_room_beside_large_ones() {
        let all = conditions();
        let _large = open(&all, "1", 100, list(1)).expect("the first");
        let small: Vec<_> = (0..3)
            .map(|n| open(&all, &format!("small {n}"), 9, list(2)))
            .collect();
        assert!(small.iter().all(Result::is_ok));
        assert!(is_full(open(&all, "2", 10, list(3))));
    }

    #[test]
    fn small_filters_have_a_limit_together() {
        let all = conditions();
        let place = |tab: u64, step: u64| List {
            container: ContainerPath(vec![PathStep::Position(step)]),
            ..list(tab)
        };
        let mut small: Vec<_> = (0..5)
            .map(|n| open(&all, &format!("small {n}"), 9, place(1, n)).expect("there is room"))
            .collect();
        assert!(is_full(open(&all, "6", 9, place(1, 6))));
        small.push(open(&all, "6", 5, place(1, 6)).expect("it just fits"));
        // The first two of each tab are allowed all the same, those included that
        // are not compiled yet.
        let _first = open(&all, "7", 9, place(2, 0)).expect("the first of its tab");
        let _second = room(&all, "8", 9, place(2, 1)).expect("the second");
        assert!(is_full(room(&all, "9", 9, place(2, 2))));
        // The next filter of the same list takes the place of the one before.
        assert!(room(&all, "10", 1, place(2, 0)).is_err());
        small.truncate(2);
        assert!(room(&all, "10", 9, place(2, 2)).is_ok());
    }

    #[test]
    fn one_that_is_too_large_alone_is_refused() {
        let all = conditions();
        let _open = open(&all, "1", 60, list(1)).expect("the first");
        for tab in [1, 2] {
            let refused = open(&all, "2", 101, list(tab)).err();
            assert_eq!(
                refused.expect("no room"),
                filters::NEEDS_TOO_MUCH_MEMORY.as_str()
            );
        }
    }

    #[test]
    fn a_filter_may_replace_another() {
        let all = conditions();
        let first = open(&all, "1", 90, list(1)).expect("the first");
        assert!(is_full(open(&all, "2", 90, list(2))));
        let other_file = List {
            file: FileId(2),
            ..list(1)
        };
        assert!(is_full(open(&all, "2", 90, other_file)));
        let inside = List {
            container: ContainerPath(vec![PathStep::Position(0)]),
            ..list(1)
        };
        assert!(is_full(open(&all, "2", 90, inside)));
        let second = open(&all, "2", 90, list(1));
        let second = second.expect("the first one goes when this one is there");
        // But it did not go, and only the newest one will.
        assert!(is_full(open(&all, "3", 90, list(1))));
        drop(first);
        let third = open(&all, "3", 90, list(1)).expect("only the second is there");
        drop(second);
        // Another view needs the third one, too.
        let _shared = open(&all, "3", 90, list(2)).expect("it is there");
        assert!(is_full(open(&all, "4", 90, list(1))));
        drop(third);
    }

    #[test]
    fn the_newest_filter_is_the_one_that_is_replaced() {
        let all = conditions();
        let _oldest = open(&all, "1", 40, list(1)).expect("the first");
        let _newest = open(&all, "2", 60, list(1)).expect("there is room");
        assert!(is_full(open(&all, "3", 61, list(1))));
        assert!(open(&all, "3", 60, list(1)).is_ok());
    }

    /// The user types on while the filter before is still being compiled.
    #[test]
    fn a_filter_may_replace_one_that_is_not_compiled_yet() {
        let all = conditions();
        let _open = open(&all, "1", 90, list(1)).expect("the first");
        let typed = room(&all, "2", 90, list(1)).expect("it replaces the first");
        assert!(is_full(room(&all, "3", 90, list(2))));
        let next = room(&all, "3", 90, list(1)).expect("it replaces both");
        // Not one more: these three can all be there in the end.
        assert!(is_full(room(&all, "4", 90, list(1))));
        drop(typed);
        let _last = room(&all, "4", 90, list(1)).expect("the second was given up");
        drop(next);
    }

    /// A client that closes nothing: two are open at most, however they come.
    #[test]
    fn a_tab_cannot_hold_old_filters() {
        // One after the other.
        let all = conditions();
        let first = open(&all, "1", 100, list(1)).expect("the first");
        let second = open(&all, "2", 100, list(1)).expect("it replaces the first");
        assert!(is_full(open(&all, "3", 100, list(1))));
        drop(first);
        drop(open(&all, "3", 100, list(1)).expect("there is room again"));
        drop(second);

        // The third comes while the second is being compiled. The second is refused then.
        let first = open(&all, "1", 100, list(1)).expect("the first");
        let passed_by = room(&all, "2", 100, list(1)).expect("it replaces the first");
        let next = room(&all, "3", 100, list(1)).expect("it replaces both");
        assert!(is_full(place(&passed_by)));
        // Nobody else can have it that way.
        assert!(is_full(room(&all, "2", 100, list(2))));
        let placed = place(&next).expect("it is what the user waits for");
        assert!(is_full(place(&passed_by)), "also when the third is there");
        // Closing one makes room.
        drop(first);
        drop(place(&passed_by).expect("only the third is there"));
        drop((passed_by, next, placed));

        // One whose view is closed counts as long as an export writes it.
        let (first, written) = open(&all, "1", 100, list(1)).expect("the first");
        let passed_by = room(&all, "2", 100, list(1)).expect("it replaces the first");
        let _next = room(&all, "3", 100, list(1)).expect("it replaces both");
        drop(first);
        assert!(is_full(place(&passed_by)));
        drop(written);
        assert!(place(&passed_by).is_ok());
    }

    /// The one that was passed by stays when there is room for all, or when the next one
    /// is given up.
    #[test]
    fn a_filter_that_fits_is_not_passed_by() {
        let all = conditions();
        let _open = open(&all, "1", 90, list(1)).expect("the first");
        let second = room(&all, "2", 40, list(1)).expect("it replaces the first");
        let _third = room(&all, "3", 60, list(1)).expect("it fits beside the second");
        assert!(place(&second).is_ok());

        let all = conditions();
        let _open = open(&all, "1", 90, list(1)).expect("the first");
        let second = room(&all, "2", 40, list(1)).expect("it replaces the first");
        let third = room(&all, "3", 61, list(1)).expect("it replaces both");
        assert!(is_full(place(&second)));
        // It did not compile.
        drop(third);
        assert!(place(&second).is_ok());

        // A small one needs no room beside large ones.
        let all = conditions();
        let _open = open(&all, "1", 100, list(1)).expect("the first");
        let second = room(&all, "2", 90, list(1)).expect("it replaces the first");
        let _third = room(&all, "3", 9, list(1)).expect("it is small");
        assert!(place(&second).is_ok());

        // There is room again when another tab closes its filter, and a third tab asks for
        // the one that was passed by.
        let all = conditions();
        let other = open(&all, "other", 40, list(2)).expect("the first");
        let _open = open(&all, "1", 10, list(1)).expect("there is room");
        let second = room(&all, "2", 40, list(1)).expect("it replaces the first");
        let _third = room(&all, "3", 40, list(1)).expect("it replaces both");
        assert!(is_full(place(&second)));
        drop(other);
        let shared = room(&all, "2", 40, list(3)).expect("there is room for all");
        assert!(place(&shared).is_ok() && place(&second).is_ok());

        // Without one that is open, two can be there in the end.
        let all = conditions();
        let first = room(&all, "1", 90, list(1)).expect("the first");
        let second = room(&all, "2", 90, list(1)).expect("it replaces the first");
        assert!(place(&first).is_ok() && place(&second).is_ok());

        // Another tab may have the one that was passed by, when it fits for itself.
        let all = conditions();
        let first = open(&all, "1", 90, list(1)).expect("the first");
        let second = room(&all, "2", 40, list(1)).expect("it replaces the first");
        let third = open(&all, "3", 61, list(1)).expect("it replaces both");
        drop(third);
        drop(first);
        let shared = room(&all, "2", 40, list(2)).expect("there is room");
        let _open = open(&all, "1", 60, list(1)).expect("it just fits");
        let _third = open(&all, "3", 40, list(1)).expect("it replaces the first");
        assert!(place(&second).is_ok() && place(&shared).is_ok());
    }

    /// A result is kept without its condition: a [`Slot`] holds it only weakly. A window
    /// that still has it counts.
    #[test]
    fn a_kept_result_counts() {
        let all = conditions();
        let mut kept = Vec::new();
        for name in ["1", "2", "3"] {
            let (room, placed) = open(&all, name, 100, list(1)).expect("the others are gone");
            kept.push(placed.slot());
            // Its view is closed, and a window is still being read.
            drop(room);
            assert!(is_full(open(&all, "other", 100, list(2))), "{name}");
            let weak = Arc::downgrade(&placed.condition);
            drop(placed);
            assert_eq!(
                weak.strong_count(),
                0,
                "the result of {name} holds a condition"
            );
            assert!(!all.has(name));
        }
    }

    /// Many come at once: they are refused before they are compiled.
    #[test]
    fn a_filter_counts_before_it_is_compiled() {
        let all = conditions();
        let first = room(&all, "1", 60, list(1)).expect("there is room");
        assert!(first.find().is_none());
        assert!(is_full(room(&all, "2", 60, list(2))));
        // The same one counts once.
        let same = room(&all, "1", 60, list(2)).expect("there is room");
        drop(first);
        assert!(is_full(room(&all, "2", 60, list(3))));
        // It did not compile.
        drop(same);
        assert!(room(&all, "2", 60, list(3)).is_ok());
    }
}
