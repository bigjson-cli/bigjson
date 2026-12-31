//! `tally.*`: counts the matches of many files, some at a time (design of the simple view, 7).
//!
//! A file is counted as for a view, by a filter of its own that ends with its count: one that is
//! an object by its keys. So a tally that is done holds no pass. It goes on to listen: when the
//! tab is told of a step, a longer file or another one, the files that have changed are counted
//! anew.

use std::collections::{HashMap, HashSet, VecDeque};
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Weak};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::Container;
use bigjson_core::error::Error;
use bigjson_core::kind::ContainerKind;
use bigjson_core::limits::{TALLY_FILES_AT_ONCE, TALLY_FILES_MAX, TALLY_INTERVAL};
use futures_util::FutureExt;
use tokio::sync::{mpsc, watch};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{Instant, sleep_until};

use super::chain::Chain;
use super::filter::follow::{Reached, Seen};
use super::filter::{CompiledFilter, Filter};
use super::message::bad_request;
use super::requests::{Context, not_yet};
use super::tab::{Event, Tab, TallyNow};
use crate::failure::Failure;
use crate::files::conditions::List;
use crate::files::pending::PendingNow;
use crate::files::{File, Files, Track};
use crate::protocol::{
    ContainerPath, Empty, ErrorCode, FileCount, FileId, ServerEvent, TallyClose, TallyCounts,
    TallyId, TallyOpen, TallyOpenAnswer, ViewId, ViewSpec,
};
use crate::server::work::Work;

/// The time between two looks at a pass: short at first, because a small file is done at once.
/// It doubles, because a pass has news for each chunk.
const FIRST_LOOK: Duration = Duration::from_millis(1);
const LOOK_INTERVAL_MAX: Duration = Duration::from_millis(50);

pub(super) async fn open(context: &Context, request: TallyOpen) -> Result<(), Failure> {
    // A schema check opens its condition here: each file has one of its own.
    let ViewSpec::Filter { text, within } = request.spec else {
        return Err(not_yet());
    };
    if request.files.len() > TALLY_FILES_MAX {
        // not a text: no page of ours asks for it
        return Err(bad_request("a tally names too many files"));
    }
    let Some(chain) = Chain::of(text, within)? else {
        // not a text: no page of ours asks for it
        return Err(bad_request("a tally needs a filter or a search"));
    };
    let (tab, files, work) = (&context.tab, &context.app.files, &context.app.work);
    // One room for all files, and a second one when the lists have a filter of their own, in a
    // list that no view has: a tally takes no room of a view, and the next one of the tab needs
    // none beside this one.
    let list = List::of_tally(tab.id);
    let of_lists = chain.for_lists();
    // What is wrong with the filter is said here and once.
    let filter = CompiledFilter::new(files, work, chain, &list).await?;
    let for_lists = match of_lists {
        Some(chain) => Some(CompiledFilter::new(files, work, chain, &list).await?),
        None => None,
    };
    let one = One {
        files: files.clone(),
        work: work.clone(),
        filter,
        for_lists,
        news: tab.news_of_files(),
    };
    let mut known = HashSet::new();
    let of = request.files.into_iter().map(|of| of.file);
    let of: Vec<FileId> = of.filter(|&file| known.insert(file)).collect();
    let number = context.number;
    let now = tab.begin_tally(number);
    let mut task = tab.tally_task.lock().await;
    has_ended(&mut task).await;
    let is_newest = now.borrow().is(number);
    let tally = TallyId(number);
    if context.answer(&TallyOpenAnswer { tally }) && is_newest {
        let one = Arc::new(one);
        *task = Some(tokio::spawn(run(one, Arc::downgrade(tab), number, of, now)));
    }
    Ok(())
}

pub(super) async fn close(context: &Context, request: TallyClose) -> Result<(), Failure> {
    let tab = &context.tab;
    if tab.end_tally(request.tally.0) {
        has_ended(&mut *tab.tally_task.lock().await).await;
    }
    context.answer(&Empty {});
    Ok(())
}

/// Waits until a tally that was ended has given back its passes and its condition. The next
/// filter of the user can need the room.
async fn has_ended(task: &mut Option<JoinHandle<()>>) {
    if let Some(task) = task.take() {
        // One that has panicked has ended, too.
        let _ = task.await;
    }
}

/// What all files of a tally have in common.
struct One {
    files: Files,
    work: Work,
    /// It has the room of the condition, as long as the tally lives.
    filter: CompiledFilter,
    /// The one for the files that are lists, when it is another: see [`Chain::for_lists`].
    for_lists: Option<CompiledFilter>,
    /// See [`Tab::news_of_files`].
    news: watch::Receiver<()>,
}

/// The state of a file that was counted, or that could not be.
struct Known {
    /// Not only its id: it can have been read again.
    file: Weak<File>,
    pending: PendingNow,
    /// Where the file ended.
    end: u64,
}

impl Known {
    fn of(file: &Arc<File>, track: &Track, pending: PendingNow) -> Self {
        Self {
            file: Arc::downgrade(file),
            pending,
            end: track.extent().span.end,
        }
    }

    fn is_of(&self, file: &Arc<File>) -> bool {
        std::ptr::eq(self.file.as_ptr(), Arc::as_ptr(file))
    }

    /// The number goes up also when the file is saved or read again.
    fn is_newest(&self, file: &File) -> bool {
        self.pending.rev == file.rev()
            && root(file).is_ok_and(|track| track.extent().span.end == self.end)
    }
}

fn root(file: &File) -> Result<Arc<Track>, Failure> {
    file.track(&ContainerPath(Vec::new()), &Cancel::new())
}

/// A file of a tally.
struct Place {
    file: FileId,
    /// The tab was told something of it, or will be with the next event.
    is_counted: bool,
    at: At,
}

enum At {
    /// It is in line, or is being counted. That notices by itself when the file changes.
    Work,
    Rest(Known),
    /// It was closed.
    Gone,
}

/// What came of a count. `None`: the file is not open.
type Ended = (usize, Option<Known>);

async fn run(
    one: Arc<One>,
    tab: Weak<Tab>,
    number: u64,
    files: Vec<FileId>,
    mut now: watch::Receiver<TallyNow>,
) {
    let mut places: Vec<Place> = files
        .into_iter()
        .map(|file| Place {
            file,
            is_counted: false,
            at: At::Work,
        })
        .collect();
    // With what was known of the file before.
    let mut left: VecDeque<(usize, Option<Known>)> =
        (0..places.len()).map(|at| (at, None)).collect();
    let mut running: JoinSet<Ended> = JoinSet::new();
    let (tell, mut told) = mpsc::unbounded_channel();
    let mut news = one.news.clone();
    let mut counts: Vec<FileCount> = Vec::new();
    let mut is_done_told = false;
    let mut due = Instant::now();
    loop {
        while running.len() < TALLY_FILES_AT_ONCE
            && let Some((at, before)) = left.pop_front()
        {
            let (one, tell, file) = (Arc::clone(&one), tell.clone(), places[at].file);
            running.spawn(async move { (at, one.count(file, before, &tell).await) });
        }
        // Also what a file has said just before its end.
        while let Ok(count) = told.try_recv() {
            add(&mut counts, &mut places, count);
        }
        let has_news = !counts.is_empty() || (running.is_empty() && !is_done_told);
        tokio::select! {
            biased;
            _ = now.wait_for(|now| !now.is(number)) => break,
            Some(ended) = running.join_next(), if !running.is_empty() => {
                // A panic is caught in there, and nothing else ends one.
                let Ok((at, known)) = ended else { continue };
                while let Ok(count) = told.try_recv() {
                    add(&mut counts, &mut places, count);
                }
                match known {
                    Some(known) => places[at].at = At::Rest(known),
                    None => {
                        let Place { file, is_counted, .. } = places[at];
                        places[at].at = At::Gone;
                        if is_counted {
                            counts.retain(|count| count.file != file);
                        } else {
                            add(&mut counts, &mut places, failed(file, 0));
                        }
                    }
                }
                one.look_again(&mut places, at..at + 1, &mut left, &mut counts);
            }
            () = sleep_until(due), if has_news => {
                let Some(tab) = tab.upgrade() else { break };
                // One can have been closed or changed, and the news of it are on their way.
                let all = 0..places.len();
                one.look_again(&mut places, all, &mut left, &mut counts);
                // One that is put in line just now is told with a later event.
                let is_done = running.is_empty();
                if counts.is_empty() && (!is_done || is_done_told) {
                    continue;
                }
                let event = Event::new(ServerEvent::TallyCounts(TallyCounts {
                    tally: TallyId(number),
                    counts: std::mem::take(&mut counts),
                    done: is_done,
                }));
                if !tab.tell_of_tally(number, &event) {
                    break;
                }
                is_done_told = is_done;
                due = Instant::now() + TALLY_INTERVAL;
            }
            Some(count) = told.recv() => add(&mut counts, &mut places, count),
            Ok(()) = news.changed() => {
                let all = 0..places.len();
                one.look_again(&mut places, all, &mut left, &mut counts);
            }
        }
    }
    // With those that are at work go their passes.
    running.shutdown().await;
}

/// Of a file only the newest count matters.
fn add(counts: &mut Vec<FileCount>, places: &mut [Place], count: FileCount) {
    if let Some(place) = places.iter_mut().find(|place| place.file == count.file) {
        place.is_counted = true;
    }
    counts.retain(|old| old.file != count.file);
    counts.push(count);
}

fn failed(file: FileId, rev: u64) -> FileCount {
    FileCount {
        file,
        rev,
        matched: 0,
        bytes: 0,
        checked: 0,
        done: true,
        failed: true,
    }
}

/// What the tab hears of a count, when the newest state of the file is `newest`.
///
/// The whole count of an older state is old news. So are the numbers from before a step, whether
/// the count was done then or not, as long as nobody has looked at what differs: those of the
/// newest state follow.
pub(super) fn told_of(file: FileId, seen: &Seen, newest: u64) -> Option<FileCount> {
    let done = seen.count.done && seen.rev == newest;
    let is_part = seen.count.checked > 0 && !seen.count.done && !seen.is_late;
    (done || is_part).then_some(FileCount {
        file,
        rev: seen.rev,
        matched: seen.count.matched,
        bytes: seen.bytes,
        checked: seen.count.checked,
        done,
        failed: false,
    })
}

impl One {
    /// Puts those of the files that rest and have changed in front of the line. Reads nothing.
    fn look_again(
        &self,
        places: &mut [Place],
        which: std::ops::Range<usize>,
        left: &mut VecDeque<(usize, Option<Known>)>,
        counts: &mut Vec<FileCount>,
    ) {
        // A file that is dropped here may be the last use of it, so it is not under the lock.
        let open = self.files.hub().files().to_vec();
        let open: HashMap<FileId, &Arc<File>> = open.iter().map(|it| (it.id(), it)).collect();
        for at in which.rev() {
            let place = &mut places[at];
            let At::Rest(known) = &place.at else { continue };
            let Some(file) = open.get(&place.file) else {
                place.at = At::Gone;
                counts.retain(|count| count.file != place.file);
                continue;
            };
            if !known.is_newest(file)
                && let At::Rest(known) = std::mem::replace(&mut place.at, At::Work)
            {
                left.push_front((at, Some(known)));
            }
        }
    }

    /// Counts a file to its end. `None` when it is not open.
    async fn count(
        &self,
        id: FileId,
        before: Option<Known>,
        tell: &mpsc::UnboundedSender<FileCount>,
    ) -> Option<Known> {
        let file = self.files.get(id).ok()?;
        let track = root(&file).ok()?;
        let count = self.counted(&file, &track, before, tell);
        let ended = AssertUnwindSafe(count).catch_unwind().await;
        let failure = match ended {
            Ok(Ok(known)) => return Some(known),
            Ok(Err(failure)) => Some(failure),
            Err(_) => None,
        };
        let known = Known::of(&file, &track, self.files.state_of(&file));
        // Otherwise it was closed, saved or read again, and nothing is wrong with it.
        if !file.is_closed() {
            if failure.is_some_and(|failure| failure.code() == ErrorCode::Changed) {
                self.files.check(&file);
            }
            let _ = tell.send(failed(id, known.pending.rev));
        }
        Some(known)
    }

    async fn counted(
        &self,
        file: &Arc<File>,
        track: &Arc<Track>,
        before: Option<Known>,
        tell: &mpsc::UnboundedSender<FileCount>,
    ) -> Result<Known, Failure> {
        let filter = self.open(file, track, before).await?;
        // After the pass was opened: an index that fails ends it.
        self.files.start_track(track);
        let (mut news, mut of_files) = (filter.news(), self.news.clone());
        let mut pause = FIRST_LOOK;
        loop {
            let looked = Instant::now();
            news.mark_unchanged();
            of_files.mark_unchanged();
            track.job().keep_indexing(&self.files);
            // Before the count, so that a later step or line is seen as one.
            let known = Known::of(file, track, self.files.state_of(file));
            let seen = filter.count(ViewId(0))?;
            if let Some(error) = seen.failure {
                return Err(filter.failure_of(track, error));
            }
            let told = told_of(file.id(), &seen, known.pending.rev);
            let done = told.as_ref().is_some_and(|count| count.done);
            if let Some(count) = told {
                let _ = tell.send(count);
            }
            if done {
                file.look_for_damage(track.job().path());
                return Ok(known);
            }
            let reached = filter.catch_up(&self.files, (file, track), false)?;
            let due = async {
                match reached {
                    Reached::Later(due) => sleep_until(due).await,
                    Reached::Newest => std::future::pending().await,
                }
            };
            // Somebody else can have finished the pass to which it went on just now, as a view
            // with the same filter. Then no news come of it, so it is looked at without them.
            if filter.rev() == Some(seen.rev) {
                tokio::select! {
                    changed = news.changed() => changed.map_err(|_| Error::Fault)?,
                    Ok(()) = of_files.changed() => {}
                    () = due => {}
                }
            }
            // Behind the news: with a wait before them, small files would take twice as long.
            sleep_until(looked + pause).await;
            pause = (pause * 2).min(LOOK_INTERVAL_MAX);
        }
    }

    /// The filter of a file. It goes on from what a view with the same filter has counted, at
    /// whatever state that is, or from what this tally has counted before, when that is still
    /// known. So only what differs is tested.
    async fn open(
        &self,
        file: &Arc<File>,
        track: &Arc<Track>,
        before: Option<Known>,
    ) -> Result<Filter, Failure> {
        let files = &self.files;
        let filter = match (&self.for_lists, track.kind()) {
            (Some(filter), ContainerKind::List) => filter,
            _ => &self.filter,
        };
        let before = before.filter(|before| before.is_of(file));
        let before = before.map(|before| files.moment_at(track, &before.pending));
        if let Some(filter) = Filter::go_on(files, track, filter.again(), before)? {
            return Ok(filter);
        }
        // So that the pass has them from its first chunk on.
        let (of, path) = (Arc::clone(file), track.job().path().clone());
        let opens = files.clone();
        let open = move || opens.open_indexes(&of, &path);
        self.work.run(&self.work.records, open).await?;
        Filter::open_at(files, track, filter.again(), files.moment(file, track))
    }
}
