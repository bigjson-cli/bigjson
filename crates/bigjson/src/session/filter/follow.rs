//! How a filter follows the changes of its file.
//!
//! A step only wakes the views of its file: see
//! [`Hub::follow_change`](crate::files::Hub::follow_change). The first one who needs a filter
//! after that takes it to the newest state with [`Filter::catch_up`]: the task that tells the
//! count, a window, a bulk change, an export. The pass of the new state takes over what the old
//! one has found, and tests what differs.
//!
//! A new pass stops the old one, with the chunks that are in work. So when steps come quickly,
//! as when somebody holds the key for undo, not each of them gets a pass of its own: see
//! [`Pace`].
//!
//! Which states a filter has come to is seen on the screen: a record that matched at one of
//! them stays listed. The passes share what two views with the same filter have found at one
//! state, and so they share what is kept. Therefore all views with one filter on one container
//! go through the same states: see [`Route`].

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::error::Error;
use bigjson_core::pass::{Filtered, News};
use tokio::sync::watch;
use tokio::time::{Instant, sleep_until};

use super::{Filter, Held, Shown, view_count};
use crate::failure::Failure;
use crate::files::pending::PendingNow;
use crate::files::{Between, File, Files, Moment, NotOpen, Track, View, between, lock, not_open};
use crate::protocol::{ViewCount, ViewId};

/// The least time between two passes of a view that is still counting.
const GAP: Duration = Duration::from_millis(50);

/// The time grows as long as no pass gets anything done in it, up to this: a chunk of long
/// records can take seconds on a slow machine.
const GAP_MAX: Duration = Duration::from_secs(60);

/// A window waits at most so long for the newest state.
const WINDOW_WAIT_MAX: Duration = Duration::from_secs(2);

/// How long somebody without a runtime waits before he looks at a pass again.
const LOOK: Duration = Duration::from_millis(1);

/// What a filter shows at one moment.
pub(super) struct At {
    pub(super) held: Held<Arc<Filtered>>,
    pub(super) moment: Moment,
    /// Whether the pass has said anything. What it says first is that it has looked at what
    /// differs from the state before.
    has_news: Arc<AtomicBool>,
    /// The count was done at the state before, and nobody is to see it begin again.
    was_done: bool,
    /// Told when a question to the filter can have a new answer.
    sender: Arc<watch::Sender<()>>,
}

impl At {
    pub(super) fn new(
        held: Held<Arc<Filtered>>,
        moment: Moment,
        sender: Arc<watch::Sender<()>>,
        has_news: Arc<AtomicBool>,
    ) -> Self {
        Self {
            held,
            moment,
            has_news,
            was_done: false,
            sender,
        }
    }

    /// The count was done, and what differs is not looked at yet.
    fn is_quiet(&self) -> bool {
        self.was_done && !self.has_news.load(Ordering::Acquire)
    }
}

/// What a pass calls when it has news, and how somebody sees that it has.
///
/// It owns nothing but the sender and notes, so nothing that a pass calls or drops comes back
/// to it.
pub(super) fn news_to(sender: &Arc<watch::Sender<()>>) -> (News, Arc<AtomicBool>) {
    let has_news = Arc::new(AtomicBool::new(false));
    let (sender, note) = (Arc::clone(sender), Arc::clone(&has_news));
    let news = move || {
        note.store(true, Ordering::Release);
        sender.send_replace(());
    };
    (Arc::new(news), has_news)
}

/// When the views with a filter may go on to a new state.
///
/// A pass that is left has its chunks in work stopped, and the next one begins them anew. With
/// a step each millisecond nothing would ever get done. So as long as the count runs there is
/// a time between two passes, and it grows until something gets done in it.
struct Pace {
    last: Option<Instant>,
    gap: Duration,
    /// How much was counted then.
    share: f64,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            last: None,
            gap: GAP,
            share: 0.0,
        }
    }
}

impl Pace {
    /// From when on the next pass may begin. `None`: now.
    fn due(&self, is_done: bool, now: Instant) -> Option<Instant> {
        let due = self.last.filter(|_| !is_done).map(|last| last + self.gap);
        due.filter(|due| *due > now)
    }

    /// What differs after a step is looked at quickly. That is not what the pass is there for:
    /// it gets on when more of the file is counted. When nothing was in all the time since the
    /// last pass, a chunk takes longer than that, and the next one gets more, also when the
    /// steps come slowly.
    fn went_on(&mut self, is_done: bool, share: f64, now: Instant) {
        self.gap = match self.last {
            Some(last) if !is_done && share <= self.share => {
                (2 * self.gap.max(now - last)).min(GAP_MAX)
            }
            _ if is_done => GAP,
            _ => (self.gap * 3 / 4).max(GAP),
        };
        self.last = Some(now);
        self.share = share;
    }
}

/// The states of a file through which all views with one filter on one container go. A state
/// that one of them has come to is a stop for the others, too, and between the stops all of
/// them may leave out what they like.
#[derive(Default)]
struct Route(Mutex<Stops>);

#[derive(Default)]
struct Stops {
    /// Those that some view has not come to yet, by their `rev`.
    ahead: BTreeMap<u64, Stop>,
    /// The state after the last "Discard all", until somebody goes there or further.
    discarded: Option<PendingNow>,
    /// The `rev` of each view, by its number here.
    views: HashMap<u64, u64>,
    /// Where the pass of each view is, as long as it has one.
    passes: HashMap<u64, Moment>,
    /// Those of them that need no count any more.
    stopped: HashSet<u64>,
    last_view: u64,
    pace: Pace,
}

#[derive(Clone)]
struct Stop {
    now: PendingNow,
    /// Nothing from before stays listed.
    is_settled: bool,
}

/// Where a view goes next.
enum Way {
    /// It is at the newest state.
    Newest,
    /// It may go on at this time.
    Later(Instant),
    Through(Vec<Stop>),
}

impl Stops {
    /// The way of a view from the state `at`, and the states that nobody needs any more. The
    /// caller holds the hub, so that `now` is the newest state for all.
    fn way(&mut self, view: u64, at: u64, now: &PendingNow, how: &How) -> (Way, Passed) {
        if at >= now.rev {
            return (Way::Newest, Passed::new());
        }
        let is_last = self
            .ahead
            .last_key_value()
            .is_none_or(|(rev, _)| *rev <= at);
        if is_last {
            // Where nobody counts, a step holds nothing up.
            let is_done = how.is_done || self.stopped.len() == self.views.len();
            if let Some(due) = self.pace.due(is_done, how.time)
                && !how.is_urgent
            {
                return (Way::Later(due), Passed::new());
            }
            self.pace.went_on(is_done, how.share, how.time);
            // The state at which it begins anew is not always the newest one.
            let discarded = self.discarded.take();
            for (now, is_settled) in discarded
                .iter()
                .map(|now| (now, true))
                .chain([(now, false)])
            {
                self.ahead.entry(now.rev).or_insert_with(|| Stop {
                    now: now.clone(),
                    is_settled,
                });
            }
        }
        let stops: Vec<Stop> = self
            .ahead
            .range(at + 1..)
            .map(|(_, stop)| stop.clone())
            .collect();
        let passed = match stops.last() {
            Some(last) => self.come_to(view, last.now.rev),
            None => Passed::new(),
        };
        (Way::Through(stops), passed)
    }

    fn come_to(&mut self, view: u64, rev: u64) -> Passed {
        self.views.insert(view, rev);
        self.tidy()
    }

    /// Takes out the states that all have passed. They can hold much, so they are dropped
    /// without a lock.
    fn tidy(&mut self) -> Passed {
        let Some(&least) = self.views.values().min() else {
            return std::mem::take(&mut self.ahead);
        };
        let ahead = self.ahead.split_off(&(least + 1));
        std::mem::replace(&mut self.ahead, ahead)
    }
}

/// See [`Stops::tidy`].
type Passed = BTreeMap<u64, Stop>;

/// What a view says of itself when it wants to go on.
struct How {
    is_done: bool,
    /// The part of the container that is counted, also where a step has to be looked at yet.
    share: f64,
    is_urgent: bool,
    time: Instant,
}

/// The routes of all filters that are open, by the address of the container and the name of
/// the filter. A view holds its container, so no other one can have that address.
#[derive(Default)]
pub(crate) struct Routes(Mutex<HashMap<(usize, String), Weak<Route>>>);

impl Routes {
    /// Asks for each view with this filter, until `ask` has an answer. As long as it is asked
    /// about a moment, the view keeps its pass of that. `ask` opens no filter.
    pub(crate) fn first_of<T>(
        &self,
        container: usize,
        name: &str,
        ask: impl Fn(&Moment) -> Option<T>,
    ) -> Option<T> {
        let route = lock(&self.0)
            .get(&(container, name.to_owned()))?
            .upgrade()?;
        let stops = lock(&route.0);
        // The newest first: less differs from there on. One on the file as it is on the disk
        // follows no step.
        let mut moments: Vec<&Moment> = stops.passes.values().collect();
        moments.retain(|moment| moment.overlay.is_some());
        moments.sort_unstable_by_key(|moment| std::cmp::Reverse(moment.rev));
        moments.into_iter().find_map(ask)
    }

    /// A view with a filter that has a pass of this moment.
    pub(crate) fn begin(&self, container: usize, name: &str, moment: &Moment) -> OnRoute {
        let mut all = lock(&self.0);
        all.retain(|_, route| route.strong_count() > 0);
        let known = all.entry((container, name.to_owned())).or_default();
        let route = known.upgrade().unwrap_or_default();
        *known = Arc::downgrade(&route);
        let view = {
            let mut stops = lock(&route.0);
            stops.last_view += 1;
            let view = stops.last_view;
            stops.views.insert(view, moment.rev);
            stops.passes.insert(view, moment.clone());
            view
        };
        OnRoute { route, view }
    }
}

/// A view on its [`Route`]. Dropped, nobody waits for it any more.
pub(crate) struct OnRoute {
    route: Arc<Route>,
    view: u64,
}

impl OnRoute {
    fn stops(&self) -> std::sync::MutexGuard<'_, Stops> {
        lock(&self.route.0)
    }

    /// The view has a pass of this moment, or none any more. Called before it gives back the
    /// one that it had. What comes back can hold much.
    #[must_use]
    fn has_pass(&self, moment: Option<&Moment>) -> Option<Moment> {
        let mut stops = self.stops();
        match moment {
            Some(moment) => stops.passes.insert(self.view, moment.clone()),
            None => stops.passes.remove(&self.view),
        }
    }
}

impl Drop for OnRoute {
    fn drop(&mut self) {
        let gone = {
            let mut stops = self.stops();
            stops.views.remove(&self.view);
            stops.stopped.remove(&self.view);
            (stops.passes.remove(&self.view), stops.tidy())
        };
        drop(gone);
    }
}

/// How far a filter has got with the changes of its file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::session) enum Reached {
    Newest,
    /// It is still at an older state, and may go on at this time.
    Later(Instant),
}

/// The count of a filter as it was asked for.
#[derive(Debug)]
pub(in crate::session) struct Seen {
    pub(in crate::session) count: ViewCount,
    /// The bytes that the matches take in the file.
    pub(in crate::session) bytes: u64,
    /// Why the pass has ended early.
    pub(in crate::session) failure: Option<Error>,
    pub(in crate::session) rev: u64,
    /// What differs from the state before is not looked at yet, and the count was done there.
    pub(in crate::session) is_quiet: bool,
    /// The count has numbers from before the last step. News come when they are put right.
    pub(in crate::session) is_late: bool,
}

impl Filter {
    /// A step was made. The caller holds the hub, so nothing but a note is left here.
    /// `is_settled`: all changes were discarded, and `now` is the state after that.
    pub(crate) fn note_step(&self, now: &PendingNow, is_settled: bool) {
        if is_settled {
            let before = self.route.stops().discarded.replace(now.clone());
            drop(before);
        }
        if let Some(sender) = self.wake.upgrade() {
            sender.send_replace(());
        }
    }

    /// The view is answered in this moment. A step can have come since its pass was opened:
    /// then the filter counts as applied from now on. The caller holds the hub. Gives whether
    /// there was one.
    pub(super) fn is_answered_late(&self, now: &PendingNow) -> bool {
        let is_late = self.rev().is_some_and(|rev| rev < now.rev);
        if is_late {
            *lock(&self.begins) = Some(now.clone());
        }
        is_late
    }

    pub(in crate::session) fn rev(&self) -> Option<u64> {
        lock(&self.at).as_ref().map(|at| at.moment.rev)
    }

    /// Goes on to the newest state of the file, if it is time for that. Reads nothing.
    ///
    /// A filter on the file as it is on the disk stays there.
    ///
    /// # Errors
    ///
    /// `not_open` when the view has ended.
    pub(in crate::session) fn catch_up(
        &self,
        files: &Files,
        (file, track): (&File, &Arc<Track>),
        is_urgent: bool,
    ) -> Result<Reached, Failure> {
        // One after the other. The hub is asked behind it, never the other way round.
        let _turn = lock(&self.turn);
        let begins = lock(&self.begins).take();
        if let Some(begins) = begins {
            let passed = self.route.stops().come_to(self.route.view, begins.rev);
            drop(passed);
            let stop = Stop {
                now: begins,
                is_settled: true,
            };
            self.go_to(files, track, &stop)?;
        }
        loop {
            let (pass, rev) = {
                let at = lock(&self.at);
                let at = at.as_ref().ok_or_else(|| not_open(NotOpen::List))?;
                if at.moment.overlay.is_none() {
                    return Ok(Reached::Newest);
                }
                (Arc::clone(&at.held.pass), at.moment.rev)
            };
            let count = pass.count();
            let how = How {
                is_done: count.done,
                share: count.total.map_or(count.share, |total| {
                    // A share leaves out what is not looked at yet, and this does not.
                    count.checked as f64 / total.max(1) as f64
                }),
                is_urgent,
                time: Instant::now(),
            };
            drop(pass);
            let (way, passed) = {
                let _hub = files.hub();
                let now = file.pending_now();
                self.route.stops().way(self.route.view, rev, &now, &how)
            };
            drop(passed);
            match way {
                Way::Newest => return Ok(Reached::Newest),
                Way::Later(due) => return Ok(Reached::Later(due)),
                Way::Through(stops) => {
                    for stop in &stops {
                        self.go_to(files, track, stop)?;
                    }
                }
            }
        }
    }

    /// The pass of the next state takes the place of the one of now. The caller has the turn.
    fn go_to(&self, files: &Files, track: &Arc<Track>, stop: &Stop) -> Result<(), Failure> {
        // Without the lock: what a pass drops can be much.
        let (pass, before, is_quiet, sender) = {
            let at = lock(&self.at);
            let at = at.as_ref().ok_or_else(|| not_open(NotOpen::List))?;
            (
                Arc::clone(&at.held.pass),
                at.moment.overlay.clone().ok_or(Error::Fault)?,
                at.is_quiet(),
                Arc::clone(&at.sender),
            )
        };
        let was_done = is_quiet || pass.count().done;
        let moment = files.moment_at(track, &stop.now);
        let (news, has_news) = news_to(&sender);
        let differs = between(track, &before, &stop.now.overlay);
        let laid = Arc::clone(&moment.laid);
        let step = Arc::<Between>::clone(&differs);
        let next = pass.after_change(laid, step, moment.rev, stop.is_settled, news);
        if Arc::strong_count(&differs) > 1 {
            differs.let_go_of_moments();
        }
        let next = Arc::new(next);
        let left = self.route.has_pass(Some(&moment));
        let old = {
            let mut at = lock(&self.at);
            let at = at.as_mut().ok_or_else(|| not_open(NotOpen::List))?;
            at.has_news = has_news;
            at.was_done = was_done;
            (
                std::mem::replace(&mut at.held.pass, Arc::clone(&next)),
                std::mem::replace(&mut at.moment, moment),
            )
        };
        // It may have been stopped between the question to the old pass and now.
        if self.is_stopped.load(Ordering::Acquire) {
            next.stop_counting();
        }
        // A window can still search in it, and nobody needs its count.
        old.0.stop_counting();
        drop((old, left));
        Ok(())
    }

    /// Its pass at the newest state, which is held on its own. It can wait for a moment when
    /// steps come quickly.
    ///
    /// # Errors
    ///
    /// `not_open` when the view has ended.
    pub(crate) async fn newest(&self, files: &Files, view: &View) -> Result<Shown, Failure> {
        let until = Instant::now() + WINDOW_WAIT_MAX;
        loop {
            let is_urgent = Instant::now() >= until;
            let reached = self.catch_up(files, (&view.file, &view.track), is_urgent)?;
            match reached {
                Reached::Newest => return self.now(),
                Reached::Later(due) => sleep_until(due.min(until)).await,
            }
        }
    }

    /// Its pass at the state to which it has got.
    ///
    /// # Errors
    ///
    /// `not_open` when the view has ended.
    pub(crate) fn now(&self) -> Result<Shown, Failure> {
        let at = lock(&self.at);
        let at = at.as_ref().ok_or_else(|| not_open(NotOpen::List))?;
        Ok((at.held.clone(), at.moment.clone()))
    }

    /// Its pass at the newest state, with the whole count. For whoever has seen to it that no
    /// step can come. Blocks. `None`: the count is not done. One that was done before the last
    /// step is waited for.
    ///
    /// # Errors
    ///
    /// `not_open`, `cancelled`, and why the pass has ended early.
    pub(super) fn counted(
        &self,
        files: &Files,
        (file, track): (&File, &Arc<Track>),
        cancel: &Cancel,
    ) -> Result<Option<Shown>, Failure> {
        self.catch_up(files, (file, track), true)?;
        loop {
            // Before the count: the news come behind it.
            let is_quiet = lock(&self.at).as_ref().is_some_and(At::is_quiet);
            let (held, moment) = self.now()?;
            if let Some(error) = held.pass.failure() {
                return Err(self.failure_of(track, error));
            }
            if held.pass.count().done {
                return Ok(Some((held, moment)));
            }
            if !is_quiet {
                return Ok(None);
            }
            if cancel.is_cancelled() {
                return Err(Error::Cancelled.into());
            }
            drop(held);
            std::thread::sleep(LOOK);
        }
    }

    /// The count at this moment.
    pub(in crate::session) fn count(&self, view: ViewId) -> Result<Seen, Failure> {
        let (pass, rev, is_quiet) = {
            let at = lock(&self.at);
            let at = at.as_ref().ok_or_else(|| not_open(NotOpen::List))?;
            // Before the count: the news come behind it.
            (Arc::clone(&at.held.pass), at.moment.rev, at.is_quiet())
        };
        let failure = pass.failure();
        // Before the count, too: what is put right in between is no harm.
        let is_late = pass.is_late();
        let count = pass.count();
        Ok(Seen {
            is_quiet: is_quiet && !count.done && failure.is_none(),
            bytes: count.matched_bytes,
            count: view_count(view, count),
            failure,
            rev,
            is_late,
        })
    }

    /// The user needs no count any more. The caller holds the hub.
    pub(super) fn stop_counting(&self) {
        // First: whoever goes on to a new pass now looks at this behind it.
        self.is_stopped.store(true, Ordering::Release);
        self.route.stops().stopped.insert(self.route.view);
        if let Some(at) = &*lock(&self.at) {
            at.held.pass.stop_counting();
        }
    }

    /// How many states of the file the views with this filter hold.
    #[cfg(test)]
    pub(super) fn route_moments(&self) -> usize {
        self.route.stops().passes.len()
    }

    /// The view has ended. Its pass stops, unless others need it.
    pub(crate) fn end(&self) {
        let left = self.route.has_pass(None);
        drop(left);
        let at = lock(&self.at).take();
        if let Some(at) = &at {
            // A window at its end can hold it for a moment longer.
            at.held.pass.stop_counting();
        }
        drop(at);
        let room = lock(&self.room).take();
        drop(room);
        let begins = lock(&self.begins).take();
        drop(begins);
    }
}

#[cfg(test)]
mod tests {
    use bigjson_core::container::Container;
    use bigjson_core::jsonl::Lines;
    use bigjson_core::kind::FileKind;
    use bigjson_core::overlay::changes::Changes;

    use super::*;

    /// A state with this number. What is pending there does not matter here.
    fn state(rev: u64) -> PendingNow {
        let lines: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(b"1\n".to_vec()), 0, None));
        PendingNow {
            overlay: Changes::new(lines, FileKind::Jsonl).overlay(),
            rev,
            first_rev: 0,
            count: 0,
            is_undoable: false,
            is_redoable: false,
            bulk_rev: 0,
            saving: None,
        }
    }

    fn how(is_done: bool) -> How {
        How {
            is_done,
            share: 0.0,
            is_urgent: false,
            time: Instant::now(),
        }
    }

    /// The stops on the way, each with whether nothing from before stays listed there.
    fn stops(way: (Way, Passed)) -> Vec<(u64, bool)> {
        match way.0 {
            Way::Through(stops) => {
                let stops = stops.iter().map(|stop| (stop.now.rev, stop.is_settled));
                stops.collect()
            }
            Way::Newest => Vec::new(),
            Way::Later(_) => panic!("it has to wait"),
        }
    }

    #[test]
    fn views_with_one_filter_go_through_the_same_states() {
        let routes = Routes::default();
        let [one, other] = [(); 2].map(|()| routes.begin(7, "a", &Moment::of_file(0)));
        assert!(Arc::ptr_eq(&one.route, &other.route));
        let elsewhere = [
            routes.begin(7, "b", &Moment::of_file(0)),
            routes.begin(8, "a", &Moment::of_file(0)),
        ];
        assert!(
            elsewhere
                .iter()
                .all(|it| !Arc::ptr_eq(&it.route, &one.route))
        );
        let way =
            |on: &OnRoute, at, rev| stops(on.stops().way(on.view, at, &state(rev), &how(true)));
        assert_eq!(way(&one, 0, 2), [(2, false)]);
        assert_eq!(way(&one, 2, 5), [(5, false)]);
        assert_eq!(way(&one, 5, 5), []);
        // It first comes to where the others are, and then further.
        assert_eq!(way(&other, 0, 6), [(2, false), (5, false)]);
        assert!(one.stops().ahead.is_empty(), "all have passed them");
        assert_eq!(way(&other, 5, 6), [(6, false)]);
        // Of a discard the next one who goes on knows, and with it all.
        one.stops().discarded = Some(state(8));
        assert_eq!(way(&one, 5, 9), [(6, false)]);
        assert_eq!(way(&one, 6, 9), [(8, true), (9, false)]);
        assert_eq!(way(&other, 6, 9), [(8, true), (9, false)]);
        one.stops().discarded = Some(state(10));
        assert_eq!(way(&one, 9, 10), [(10, true)]);
        // Nothing waits for a view that is closed.
        assert_eq!(one.stops().ahead.len(), 1);
        drop(other);
        assert!(one.stops().ahead.is_empty());
        let route = Arc::downgrade(&one.route);
        drop(one);
        assert!(route.upgrade().is_none());
    }

    #[test]
    fn whoever_comes_is_told_where_the_others_are() {
        let routes = Routes::default();
        let at = |rev| Moment {
            overlay: Some(state(rev).overlay),
            ..Moment::of_file(rev)
        };
        let asked = || {
            let asked = Mutex::new(Vec::new());
            let nothing = routes.first_of(7, "a", |moment| {
                lock(&asked).push(moment.rev);
                None::<()>
            });
            assert!(nothing.is_none());
            asked.into_inner().expect("no panic")
        };
        assert_eq!(asked(), [0_u64; 0]);
        let [one, other] = [3, 5].map(|rev| routes.begin(7, "a", &at(rev)));
        // This one is on the file as it is on the disk, and follows no step.
        let _on_disk = routes.begin(7, "a", &Moment::of_file(9));
        let _elsewhere = routes.begin(7, "b", &at(8));
        assert_eq!(asked(), [5, 3], "the newest first");
        assert_eq!(routes.first_of(7, "a", |it| Some(it.rev)), Some(5));
        drop(one.has_pass(Some(&at(6))));
        assert_eq!(asked(), [6, 5]);
        drop(one.has_pass(None));
        assert_eq!(asked(), [5]);
        drop(other);
        assert_eq!(asked(), [0_u64; 0]);
    }

    #[test]
    fn a_count_gets_more_time_until_it_gets_on() {
        let begun = Instant::now();
        let mut pace = Pace::default();
        assert_eq!(pace.due(false, begun), None);
        let mut now = begun;
        pace.went_on(false, 0.0, now);
        let mut last = Duration::ZERO;
        for _ in 0..20 {
            assert_eq!(pace.due(true, now), None, "it is done, so nothing is lost");
            let due = pace.due(false, now).expect("it has to wait");
            assert!(due - now >= last && due - now <= GAP_MAX);
            last = due - now;
            now = due;
            assert_eq!(pace.due(false, now), None);
            pace.went_on(false, 0.0, now);
        }
        assert_eq!(last, GAP_MAX);
        // More was counted in it, so it need not be longer.
        now += GAP_MAX;
        pace.went_on(false, 0.1, now);
        assert_eq!(pace.due(false, now), Some(now + GAP_MAX * 3 / 4));
        now += GAP_MAX;
        pace.went_on(false, 0.1, now);
        assert_eq!(pace.due(false, now), Some(now + GAP_MAX));
        // The next one begins with a count that was done.
        now += GAP_MAX;
        pace.went_on(true, 0.1, now);
        assert_eq!(pace.due(false, now), Some(now + GAP));
        // The steps come slowly, and still a chunk takes longer than the time between them.
        now += Duration::from_secs(1);
        pace.went_on(false, 0.1, now);
        assert_eq!(pace.due(false, now), Some(now + Duration::from_secs(2)));
    }

    /// Nobody waits for a count that was stopped, unless another view still counts.
    #[test]
    fn a_stopped_count_holds_no_step_up() {
        let routes = Routes::default();
        let [one, other] = [(); 2].map(|()| routes.begin(7, "a", &Moment::of_file(0)));
        let is_late = |on: &OnRoute, at, rev| {
            let way = on.stops().way(on.view, at, &state(rev), &how(false)).0;
            matches!(way, Way::Later(_))
        };
        assert!(!is_late(&one, 0, 1));
        assert!(!is_late(&other, 0, 1));
        assert!(is_late(&one, 1, 2));
        one.stops().stopped.insert(one.view);
        assert!(is_late(&one, 1, 2), "the other one counts");
        drop(other);
        for rev in 2..20 {
            assert!(!is_late(&one, rev - 1, rev));
        }
        // One that is closed does not stand for one that still counts.
        let counts = routes.begin(7, "a", &Moment::of_file(19));
        drop(one);
        counts.stops().pace.gap = GAP_MAX;
        assert!(is_late(&counts, 19, 20), "the closed one counts as stopped");
    }
}
