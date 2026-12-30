//! The field profile of a container: made once, once more when the first one was
//! provisional, and again when the file has grown much, or when a bulk change came or went.
//!
//! A profile is of one [`Moment`]. It is taken again after a step with which a bulk change came
//! or went. The state of the file says which one was the last, in the same turn in which the
//! step is seen. So whoever waits for a profile behind such a step never gets an older one.
//!
//! Single changes do not count for that one. The columns of a table are of the moment of its
//! rows, with every change: see [`Files::profile_at`].

pub(super) mod common;

use std::sync::Arc;
use std::time::Duration;

use bigjson_core::container::Container;
use bigjson_core::error::Error;
use bigjson_core::limits::{MIB, SAMPLE_AFTER_INDEX_UNDER_BYTES, SAMPLE_MAX_RECORDS};
use bigjson_core::profile::{Profile, profile_of_table, profile_over_within};
use futures_util::FutureExt;
use tokio::sync::{oneshot, watch};
use tokio::time::{Instant, timeout_at};

use super::track::Job;
use super::{File, Files, Moment, NotOpen, Track, Waiter, convert, lock, not_open};
use crate::failure::Failure;
use crate::protocol::ProfileGetAnswer;
use crate::server::work::internal;
use crate::session::tab::{Call, Kind, Tab};

/// How long the first sample of a large document waits for its records. The
/// field list is then short, and a better one follows.
const FIRST_RECORDS_TIME_MAX: Duration = Duration::from_secs(1);

/// A profile that holds every record, and fewer than this, is taken again
/// whenever the file has grown: each new record can change it much.
const FEW_RECORDS: u64 = 1_000;

/// But only below this size, where a sample costs next to nothing. The few
/// records of a larger file are large, and reading all of them for each new line
/// of a log could keep a core busy.
const SMALL_BYTES: u64 = 4 * MIB;

/// Otherwise it is taken again when a file has grown by one part in so many. So
/// a log that grows all the time costs one sample for each tenth.
const GROWN_PART: u64 = 10;

#[derive(Default)]
pub(crate) struct ProfileState {
    latest: Option<Latest>,
    /// The last one of [`Files::profile_at`].
    of_table: Option<OfTable>,
    /// The one that is being taken, and its `rev`. It goes on when nobody waits for it: the
    /// next preview would begin it anew otherwise, and one that takes longer than a preview
    /// waits would never come.
    taking: Option<(u64, Taking)>,
    is_running: bool,
    /// The `rev` of the last attempt, also of one that has failed: so nobody tries for ever.
    tried: u64,
    /// How many there were.
    #[cfg(test)]
    attempts: u64,
    /// Those that were taken, in their order.
    #[cfg(test)]
    taken: Vec<Arc<Profile>>,
    /// The `profile.get` that wait for the first one. Taken out in the step that
    /// sets `latest`, because a page either gets an answer or an event.
    waiting: Vec<Waiting>,
    /// Those that wait for a profile that is not provisional, each with the `rev` that it has
    /// to know at least. Taken out when there is one, and when none will come.
    waiting_for_final: Vec<(u64, oneshot::Sender<Result<(), Failure>>)>,
    /// Held while an answer is written and put in line, and while the pages are
    /// told of a new profile. So no old profile arrives after the news of a
    /// better one, and the hub is not held for a long answer.
    telling: Arc<tokio::sync::Mutex<()>>,
}

/// A `profile.get` that waits. It is told whether there is a profile now, and
/// then answers for itself.
struct Waiting {
    /// `None` for a preview: its tab hears of the profile by the event.
    tab: Option<u64>,
    news: oneshot::Sender<Result<(), Failure>>,
}

/// A profile that is there.
struct Latest {
    /// Shared with the thread that reads a condition.
    profile: Arc<Profile>,
    /// What `profile.get` answers. Made once, because it can be long.
    answer: Arc<ProfileGetAnswer>,
    /// The size of the container before the sample was taken.
    bytes: u64,
    /// How many records the file had that a sample of all has seen. With changes that is not
    /// how many were sampled: some are marked deleted, and others are not in the file.
    records: u64,
    is_small: bool,
    /// The `rev` of the moment that it is about.
    rev: u64,
    /// Nothing in the container was changed at that moment.
    is_untouched: bool,
}

/// A profile for the columns of a table over the changes of one state. The preview that comes
/// with each key, and the export behind it, take the same one.
#[derive(Clone)]
struct OfTable {
    profile: Arc<Profile>,
    rev: u64,
    /// The size of the container before the sample was taken, and how many records it had.
    bytes: u64,
    records: u64,
}

impl OfTable {
    /// Whether it is enough for a table of this state. It follows a file that grows as the
    /// profile that everybody has does.
    fn fits(&self, rev: u64, bytes: u64, is_done: bool) -> bool {
        let is_old = is_outdated(self.bytes, bytes, is_small(&self.profile, self.bytes));
        self.rev == rev && !is_old && self.is_as_good_as_can_be(is_done)
    }

    fn is_as_good_as_can_be(&self, is_done: bool) -> bool {
        !(self.profile.provisional && is_done)
    }

    /// When the file has grown since, the sample no longer holds every record.
    fn now(&self, records: u64) -> Arc<Profile> {
        let mut profile = Arc::clone(&self.profile);
        if profile.whole && records > self.records {
            Arc::make_mut(&mut profile).whole = false;
        }
        profile
    }
}

/// What came of a sample for a table. `None` while it is being taken.
type Taking = watch::Receiver<Option<Result<OfTable, Failure>>>;

impl Latest {
    /// When the file has grown since, the sample no longer holds every record.
    fn compare(&mut self, container: &dyn Container) {
        if self.profile.whole && container.progress().records > self.records {
            Arc::make_mut(&mut self.profile).whole = false;
            Arc::make_mut(&mut self.answer).whole = false;
        }
    }
}

/// Whether a profile is taken again after any growth.
fn is_small(profile: &Profile, bytes: u64) -> bool {
    profile.whole && profile.sampled < FEW_RECORDS && bytes < SMALL_BYTES
}

/// Whether a profile no longer says enough about a container that had `then`
/// bytes and has `now`.
fn is_outdated(then: u64, now: u64, is_small: bool) -> bool {
    let added = now.saturating_sub(then);
    added > 0 && (is_small || added >= then.div_ceil(GROWN_PART))
}

impl ProfileState {
    pub fn waiting(&self) -> usize {
        let all = self.waiting.iter();
        all.filter(|waiting| waiting.tab.is_some() && !waiting.news.is_closed())
            .count()
    }

    fn latest(&mut self, container: &dyn Container) -> Option<&Latest> {
        let latest = self.latest.as_mut()?;
        latest.compare(container);
        Some(latest)
    }
}

impl Files {
    /// Takes the profile of a container, unless there is one or it is being
    /// taken.
    pub(super) fn start_profile(&self, job: &Arc<Job>) {
        let mut state = lock(&job.profile);
        if state.is_running || state.latest.is_some() {
            return;
        }
        self.run_profile(job, &mut state);
    }

    /// Takes the profile again when the file has grown much since the last one.
    /// While one is being taken this does nothing: it asks again at its end.
    pub(super) fn follow_growth(&self, job: &Arc<Job>) {
        let mut state = lock(&job.profile);
        let now = job.container().extent().span.len();
        let is_outdated = state
            .latest
            .as_ref()
            .is_some_and(|latest| is_outdated(latest.bytes, now, latest.is_small));
        if is_outdated && !state.is_running && !job.signal().is_cancelled() {
            self.run_profile(job, &mut state);
        }
    }

    fn run_profile(&self, job: &Arc<Job>, state: &mut ProfileState) {
        state.is_running = true;
        let runtime = &self.shared.runtime;
        runtime.spawn(run(self.clone(), Arc::clone(job)));
    }

    /// `profile.get`: answers soon, or when the first profile is there.
    pub(crate) fn answer_profile(&self, tab: &Arc<Tab>, call: &Arc<Call>, track: &Track) {
        let (files, job) = (self.clone(), Arc::clone(track.job()));
        let (tab, call) = (Arc::clone(tab), Arc::clone(call));
        self.shared.runtime.spawn(async move {
            let work = async {
                files.first_profile(Some(tab.id), &job).await?;
                files.send_profile(&tab, &call, &job).await
            };
            tokio::select! {
                biased;
                () = call.ended() => {}
                result = work => if let Err(failure) = result {
                    tab.fail(&call, &failure);
                },
            }
        });
    }

    /// Returns when there is a profile.
    async fn first_profile(&self, tab: Option<u64>, job: &Arc<Job>) -> Result<(), Failure> {
        let news = {
            let mut state = lock(&job.profile);
            if state.latest.is_some() {
                return Ok(());
            }
            let (sender, news) = oneshot::channel();
            // Those that were stopped.
            state.waiting.retain(|waiting| !waiting.news.is_closed());
            state.waiting.push(Waiting { tab, news: sender });
            news
        };
        self.start_profile(job);
        news.await.map_err(|_| internal())?
    }

    /// Answers with the profile that is there. The answer can take as much as a
    /// message may, so each one waits until the tab has read enough of those
    /// before it.
    async fn send_profile(
        &self,
        tab: &Arc<Tab>,
        call: &Arc<Call>,
        job: &Arc<Job>,
    ) -> Result<(), Failure> {
        let telling = Arc::clone(&lock(&job.profile).telling);
        loop {
            let turn = tab.turn(Kind::Record).await;
            let told = Arc::clone(&telling).lock_owned().await;
            // Another answer can have taken the room while this one waited.
            if tab.has_room().now_or_never().is_none() {
                drop((told, turn));
                continue;
            }
            let answer = {
                let mut state = lock(&job.profile);
                let latest = state.latest(job.container());
                latest.map(|latest| Arc::clone(&latest.answer))
            };
            // Nobody takes a profile away.
            let answer = answer.ok_or_else(internal)?;
            let (tab, call) = (Arc::clone(tab), Arc::clone(call));
            let work = &self.shared.work;
            return work
                .run(&work.answers, move || {
                    tab.answer(&call, &*answer);
                    // Kept also when nobody waits for this any more.
                    drop(told);
                })
                .await;
        }
    }

    /// The profile that is there at this moment, for `analyze`. Nobody waits for
    /// one.
    pub(crate) fn latest_profile(&self, track: &Track) -> Option<Arc<Profile>> {
        let job = track.job();
        let mut state = lock(&job.profile);
        let latest = state.latest(job.container())?;
        Some(Arc::clone(&latest.profile))
    }
}

impl Files {
    /// The profile that is there at this moment, or the first one, which can be
    /// provisional. When a bulk change came or went meanwhile, the one that knows it: the old
    /// one can name fields that are gone.
    ///
    /// # Errors
    ///
    /// Why it cannot be taken, and `not_open` when the file is closed.
    pub(crate) async fn some_profile(&self, track: &Track) -> Result<Arc<Profile>, Failure> {
        let job = track.job();
        self.first_profile(None, job).await?;
        self.wait_for_profile(job, |latest, least| latest.rev >= least)
            .await?;
        // Nobody takes a profile away.
        self.latest_profile(track).ok_or_else(internal)
    }

    /// The profile of a container that holds all that a sample can: waits while it is
    /// taken, and for the better one when the first is provisional. That can take as
    /// long as the index of the container.
    ///
    /// # Errors
    ///
    /// Why it cannot be taken, also why the index has ended early, and `not_open` when
    /// the file is closed.
    pub(crate) async fn final_profile(&self, track: &Track) -> Result<Arc<Profile>, Failure> {
        self.wait_for_profile(track.job(), |latest, least| {
            !latest.profile.provisional && latest.rev >= least
        })
        .await?;
        self.latest_profile(track).ok_or_else(internal)
    }

    /// The profile for the columns of a table whose rows are taken from `moment`: of that
    /// state, whatever was done since, and with the fields that single changes have brought.
    /// `is_final` as [`final_profile`](Self::final_profile), and otherwise as
    /// [`some_profile`](Self::some_profile). One sample is taken of a container at a time, and
    /// it goes on when nobody waits for it any more, until the container is closed.
    ///
    /// # Errors
    ///
    /// Why it cannot be taken, and `not_open` when the file is closed.
    pub(crate) async fn profile_at(
        &self,
        track: &Track,
        moment: &Moment,
        is_final: bool,
    ) -> Result<Arc<Profile>, Failure> {
        let job = track.job();
        if moment.laid.is_empty() {
            if is_final {
                self.final_profile(track).await?;
            } else {
                self.some_profile(track).await?;
            }
            let mut state = lock(&job.profile);
            if let Some(latest) = state.latest(job.container())
                && latest.is_untouched
            {
                return Ok(Arc::clone(&latest.profile));
            }
            // The first change came after the moment.
        }
        if is_final {
            Waiter::for_job(job).wait_until_done(self).await?;
        } else {
            // It has waited for the first records, and in a small file for all.
            self.first_profile(None, job).await?;
        }
        loop {
            let (rev, mut taking) = {
                let bytes = job.container().extent().span.len();
                let progress = job.container().progress();
                let mut state = lock(&job.profile);
                if let Some(known) = &state.of_table
                    && known.fits(moment.rev, bytes, progress.done)
                {
                    return Ok(known.now(progress.records));
                }
                match &state.taking {
                    Some(running) => running.clone(),
                    None => {
                        let begun = (moment.rev, self.take_for_table(job, moment));
                        state.taking = Some(begun.clone());
                        begun
                    }
                }
            };
            let taken = taking.wait_for(Option::is_some).await;
            let taken = taken.map_err(|_| internal())?.clone();
            // Of another state: this one has its turn now.
            if rev != moment.rev {
                continue;
            }
            let taken = taken.ok_or_else(internal)??;
            let progress = job.container().progress();
            // The index can have come to its end meanwhile. A file that goes on growing is not
            // followed here, or this could last for ever.
            if taken.is_as_good_as_can_be(progress.done) {
                return Ok(taken.now(progress.records));
            }
        }
    }

    /// Takes a profile for a table, keeps it and tells those who wait.
    fn take_for_table(&self, job: &Arc<Job>, moment: &Moment) -> Taking {
        let (sender, taking) = watch::channel(None);
        let (files, job) = (self.clone(), Arc::clone(job));
        let (laid, rev) = (Arc::clone(&moment.laid), moment.rev);
        self.shared.runtime.spawn(async move {
            let (all, shared) = (files.clone(), Arc::clone(&job));
            let hook = files.shared.hooks.profile.clone();
            let work = &files.shared.work;
            let taken = work.run(&work.profiles, move || {
                let (container, cancel) = (shared.container(), shared.signal());
                let bytes = container.extent().span.len();
                let records = container.progress().records;
                let profile = match hook {
                    Some(make) => make(container, cancel),
                    None => profile_of_table(container, &*laid, all.passes().walk(cancel)),
                }?;
                Ok::<_, Error>(OfTable {
                    profile: Arc::new(profile),
                    rev,
                    bytes,
                    records,
                })
            });
            let taken = match taken.await {
                _ if job.signal().is_cancelled() => Err(not_open(NotOpen::File)),
                Ok(taken) => taken.map_err(Failure::from),
                Err(failure) => Err(failure),
            };
            {
                let mut state = lock(&job.profile);
                state.taking = None;
                if let Ok(taken) = &taken {
                    state.of_table = Some(taken.clone());
                }
            }
            sender.send_replace(Some(taken));
        });
        taking
    }

    /// Returns when the last profile is good enough: `is_enough` gets it, and the least `rev`
    /// that it has to know. If it is not, the next one that is not provisional is waited for.
    async fn wait_for_profile(
        &self,
        job: &Arc<Job>,
        is_enough: impl FnOnce(&Latest, u64) -> bool,
    ) -> Result<(), Failure> {
        let news = {
            let least = last_bulk(job);
            let mut state = lock(&job.profile);
            if let Some(latest) = state.latest(job.container())
                && is_enough(latest, least)
            {
                return Ok(());
            }
            let (sender, news) = oneshot::channel();
            // Those that were stopped.
            state
                .waiting_for_final
                .retain(|(_, other)| !other.is_closed());
            state.waiting_for_final.push((least, sender));
            // Also when the better one has failed: this is a new attempt.
            if !state.is_running {
                self.run_profile(job, &mut state);
            }
            news
        };
        news.await.map_err(|_| internal())?
    }

    /// Why the index of a container has ended early, if it has: what waits for it on a
    /// thread waits in vain then. One that was thrown away runs again after this.
    pub(crate) fn index_failure(&self, track: &Track) -> Option<Failure> {
        let failure = track.job().failure();
        if failure.is_none() {
            track.job().keep_indexing(self);
        }
        failure
    }
}

/// The `rev` that a profile has to know at least: see [`PendingNow::bulk_rev`].
///
/// [`PendingNow::bulk_rev`]: super::pending::PendingNow::bulk_rev
fn last_bulk(job: &Job) -> u64 {
    let file = job.owner().upgrade();
    file.map_or(0, |file| file.pending_now().bulk_rev)
}

async fn run(files: Files, job: Arc<Job>) {
    {
        // Here, too: it can fail before a sample is taken.
        let least = last_bulk(&job);
        let mut state = lock(&job.profile);
        state.tried = state.tried.max(least);
        #[cfg(test)]
        {
            state.attempts += 1;
        }
    }
    let result = take_all(&files, &job).await;
    let (waiting, waiting_for_final) = {
        let least = last_bulk(&job);
        let mut state = lock(&job.profile);
        state.is_running = false;
        // Another bulk change came meanwhile: those who have asked behind it wait on.
        let is_over = job.signal().is_cancelled();
        let knows = match &state.latest {
            _ if is_over => u64::MAX,
            Some(latest) if result.is_ok() => latest.rev,
            _ => state.tried,
        };
        let done = state
            .waiting_for_final
            .extract_if(.., |(least, _)| *least <= knows);
        let done: Vec<_> = done.collect();
        if least > state.tried && !is_over {
            files.run_profile(&job, &mut state);
        }
        (std::mem::take(&mut state.waiting), done)
    };
    for (_, waiting) in waiting_for_final {
        let _ = waiting.send(result.clone());
    }
    // Whoever still waits has waited for a profile that does not come. The next
    // `profile.get` tries again.
    let Err(failure) = result else {
        files.follow_growth(&job);
        return;
    };
    if !job.signal().is_cancelled() {
        tracing::warn!("The fields of a file cannot be described: {failure}");
    }
    for waiting in waiting {
        let _ = waiting.news.send(Err(failure.clone()));
    }
}

async fn take_all(files: &Files, job: &Arc<Job>) -> Result<(), Failure> {
    wait_for_first(files, job, Instant::now() + FIRST_RECORDS_TIME_MAX).await?;
    let first = take(files, job).await?;
    if store(files, job, first).await {
        Waiter::for_job(job).wait_until_done(files).await?;
        let better = take(files, job).await?;
        store(files, job, better).await;
    }
    Ok(())
}

/// Waits for the records of a first sample: in a small file for all, and in a large document
/// not longer than `until`.
async fn wait_for_first(files: &Files, job: &Arc<Job>, until: Instant) -> Result<(), Failure> {
    let mut waiter = Waiter::for_job(job);
    let (is_small, is_lines) = {
        let container = job.container();
        let end = container.extent().span.end;
        (
            container.extent().span.len() < SAMPLE_AFTER_INDEX_UNDER_BYTES,
            container.progress().reach >= end,
        )
    };
    if is_small {
        // The profile would index it, but not in the right pool.
        waiter.wait_until_done(files).await?;
    } else if !is_lines {
        loop {
            waiter.mark();
            let progress = job.container().progress();
            if progress.done || progress.records >= SAMPLE_MAX_RECORDS {
                break;
            }
            match timeout_at(until, waiter.wait(files)).await {
                Ok(result) => result?,
                Err(_) => break,
            }
        }
    }
    Ok(())
}

async fn take(files: &Files, job: &Arc<Job>) -> Result<Latest, Failure> {
    let hook = files.shared.hooks.profile.clone();
    let shared = Arc::clone(job);
    let all = files.clone();
    let work = &files.shared.work;
    let taken = work
        .run(&work.profiles, move || {
            let (container, cancel) = (shared.container(), shared.signal());
            let Moment { laid, rev, .. } = all.moment_of(&shared);
            lock(&shared.profile).tried = rev;
            let bytes = container.extent().span.len();
            let records = container.progress().records;
            let profile = match hook {
                Some(make) => make(container, cancel),
                // It holds one of the few long records of the filters, and not one more.
                None => profile_over_within(container, &*laid, all.passes().walk(cancel)),
            }?;
            Ok::<_, Error>(Latest {
                answer: Arc::new(convert::profile(&profile)),
                is_small: is_small(&profile, bytes),
                records: if laid.is_empty() {
                    profile.sampled
                } else {
                    records
                },
                profile: Arc::new(profile),
                bytes,
                rev,
                is_untouched: laid.is_empty(),
            })
        })
        .await;
    if job.signal().is_cancelled() {
        return Err(not_open(NotOpen::File));
    }
    Ok(taken??)
}

/// Gives the profile to those who wait and tells the others. Returns whether a
/// better one has to follow.
async fn store(files: &Files, job: &Job, latest: Latest) -> bool {
    let telling = Arc::clone(&lock(&job.profile).telling);
    let _told = telling.lock().await;
    let hub = files.hub();
    let is_provisional = latest.profile.provisional;
    let waiting = {
        let mut state = lock(&job.profile);
        #[cfg(test)]
        state.taken.push(Arc::clone(&latest.profile));
        state.latest = Some(latest);
        std::mem::take(&mut state.waiting)
    };
    let mut answered = Vec::new();
    for waiting in waiting {
        // One that was stopped has had its last message.
        if waiting.news.send(Ok(())).is_ok() {
            answered.extend(waiting.tab);
        }
    }
    hub.tell_all_but(&job.profile_ready(), &answered);
    is_provisional
}

impl Files {
    /// The records of a container as they look now, for its profile. The [`Track`] is not held:
    /// when the last one who looks at the container lets it go, the profile ends.
    fn moment_of(&self, job: &Job) -> Moment {
        match (job.owner().upgrade(), job.held()) {
            (Some(file), Some(track)) => self.moment(&file, &track),
            // Nobody hears of this one any more.
            _ => Moment::of_file(0),
        }
    }

    /// A bulk change of this file came or went, or it was saved: its profiles are taken again
    /// from the records as they look now. Called without a lock. Does not block.
    ///
    /// Of a list inside the file only one that somebody has asked for: the others are taken
    /// when they are needed, as they look then. One that is being taken is followed by another
    /// one, however many steps have come meanwhile.
    pub(crate) fn profile_again(&self, file: &Arc<File>) {
        for track in file.tracks() {
            let job = track.job();
            let mut state = lock(&job.profile);
            let is_wanted = state.latest.is_some() || Arc::ptr_eq(&track, &file.root);
            // One that is being taken looks at its end whether it is behind.
            if is_wanted && !state.is_running && !job.signal().is_cancelled() {
                self.run_profile(job, &mut state);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bigjson_core::cancel::Cancel;
    use bigjson_core::container::{Chunk, Record};
    use bigjson_core::limits::TESTED_ALONE_ABOVE_BYTES;
    use bigjson_core::overlay::changes::{Action, Applied, Step};
    use bigjson_core::overlay::{Frozen, Inserted, Laid, Look, Marks, Now};
    use bigjson_core::path::{FieldPath, FieldStep};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tokio::time::timeout;

    use super::*;
    use crate::browse::Access;
    use crate::files::pending::pretend_bulk;
    use crate::folders::Folders;
    use crate::server::testing::{Gate, Hooks, runtime};
    use crate::server::work::Work;

    const PATIENCE: Duration = Duration::from_secs(20);

    /// The first profile is provisional, the second one fails, and the third one waits.
    #[test]
    fn the_better_profile_is_waited_for() {
        let runtime = runtime().expect("a runtime");
        let gate = Gate::new();
        runtime.block_on(async {
            let folder = tempfile::tempdir().expect("a temporary folder");
            let path = folder.path().join("a.jsonl");
            std::fs::write(&path, "1\n").expect("it is written");
            let folders = Folders::under(&folder.path().join("data"), folder.path());
            let access = Access::new(&[], &folders).expect("no roots");
            let taken = AtomicUsize::new(0);
            let third = gate.clone();
            let hooks = Hooks {
                no_watcher: true,
                profile: Some(Arc::new(move |_, cancel| {
                    let at = taken.fetch_add(1, Ordering::SeqCst);
                    if at == 1 {
                        return Err(Error::Fault);
                    }
                    if at >= 3 {
                        third.wait(cancel);
                    }
                    Ok(Profile {
                        provisional: at != 3,
                        sampled: at as u64,
                        ..Profile::default()
                    })
                })),
                ..Hooks::default()
            };
            let files = Files::new(folders, access, false, Work::new(), hooks);
            let file = files.open(&path, None).expect("it opens");
            let track = file.track(&crate::protocol::ContainerPath(Vec::new()), &Cancel::new());
            let track = track.expect("a container");

            let failed = timeout(PATIENCE, files.final_profile(&track)).await;
            let failed = failed.expect("in time");
            assert_eq!(failed.err(), Some(Failure::from(Error::Fault)));
            // The provisional one stays, and is no answer. Another attempt is.
            assert!(files.latest_profile(&track).expect("the first").provisional);
            let mut waits = Box::pin(files.final_profile(&track));
            let until = std::time::Instant::now() + PATIENCE;
            while gate.waiting() == 0 {
                assert!((&mut waits).now_or_never().is_none());
                assert!(std::time::Instant::now() < until, "no other attempt");
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            gate.open();
            let last = timeout(PATIENCE, waits).await.expect("in time");
            let last = last.expect("a profile");
            assert_eq!((last.provisional, last.sampled), (false, 3));
            files.stop();
        });
        gate.open();
    }

    #[test]
    fn whoever_waits_hears_that_the_file_is_closed() {
        let runtime = runtime().expect("a runtime");
        let gate = Gate::new();
        runtime.block_on(async {
            let folder = tempfile::tempdir().expect("a temporary folder");
            let path = folder.path().join("a.jsonl");
            std::fs::write(&path, "1\n").expect("it is written");
            let folders = Folders::under(&folder.path().join("data"), folder.path());
            let access = Access::new(&[], &folders).expect("no roots");
            let hooks = Hooks {
                no_watcher: true,
                index_gate: Some(gate.clone()),
                ..Hooks::default()
            };
            let files = Files::new(folders, access, false, Work::new(), hooks);
            let file = files.open(&path, None).expect("it opens");
            let mut waits = Box::pin(files.final_profile(&file.root));
            assert!((&mut waits).now_or_never().is_none());
            files.close(file.id()).expect("it is open");
            let failed = tokio::time::timeout(PATIENCE, waits)
                .await
                .expect("in time");
            let code = failed.err().map(|failure| failure.code());
            assert_eq!(code, Some(crate::protocol::ErrorCode::NotOpen));
            files.stop();
        });
    }

    /// While somebody else has the lock of the large records of the passes, the profile has
    /// its place in their room and waits.
    #[test]
    fn the_profile_shares_the_room_of_the_filters() {
        let runtime = runtime().expect("a runtime");
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.jsonl");
        let bytes = usize::try_from(TESTED_ALONE_ABOVE_BYTES).expect("small");
        std::fs::write(&path, format!("\"{}\"\n", "x".repeat(bytes))).expect("it is written");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&[], &folders).expect("no roots");
        let hooks = Hooks {
            no_watcher: true,
            ..Hooks::default()
        };
        let files =
            runtime.block_on(async { Files::new(folders, access, false, Work::new(), hooks) });
        let cancel = Cancel::new();
        let room = files.passes().walk(&cancel);
        let alone = room.alone.lock().expect("no panic");
        let file = runtime.block_on(async { files.open(&path, None).expect("it opens") });
        let all = files.clone();
        let waits = runtime.spawn(async move { all.final_profile(&file.root).await });
        let until = std::time::Instant::now() + PATIENCE;
        // Only its text tells from here how many places are held.
        while !format!("{:?}", room.long).contains("held: 1,") {
            assert!(!waits.is_finished(), "it did not wait");
            assert!(std::time::Instant::now() < until, "{:?}", room.long);
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(alone);
        let profile = runtime.block_on(async { timeout(PATIENCE, waits).await });
        let profile = profile.expect("in time").expect("no panic");
        assert!(profile.expect("a profile").whole);
        runtime.block_on(async { files.stop() });
    }

    /// A bulk change that gives a member of the second of two records another name.
    fn rename_second(
        files: &Files,
        file: &Arc<File>,
        from: &str,
        to: &str,
        when_answered: impl FnOnce(),
    ) {
        let step = |file: &Arc<File>| {
            let root = &file.root;
            let end = root.extent().span.end;
            let second = root.chunk_at(end - 8).and_then(|index| root.chunk(index));
            let second = second.expect("it is indexed");
            let first_there = if second.index == 0 { 1 } else { 0 };
            let chunks = vec![(second, first_there + 1, vec![first_there])];
            Ok(Step::Bulk {
                at: File::place(root),
                set: Frozen::from_positions(chunks, Vec::new()),
                action: Action::Rename {
                    path: FieldPath(vec![FieldStep::Key(from.to_owned())]),
                    to: to.to_owned(),
                },
                label: "".into(),
            })
        };
        let answer = |applied: &Applied| {
            assert!(applied.is_bulk);
            when_answered();
        };
        let made = files.change(file.id(), step, answer, &Cancel::new());
        made.expect("it is made");
    }

    /// The page asks for a table as soon as it has the answer. The thread that made the step
    /// has not come to the profile then.
    #[test]
    fn a_profile_is_old_from_the_answer_on() {
        let runtime = runtime().expect("a runtime");
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.jsonl");
        std::fs::write(&path, "{\"a\":1}\n{\"b\":1}\n").expect("it is written");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&[], &folders).expect("no roots");
        let hooks = Hooks {
            no_watcher: true,
            ..Hooks::default()
        };
        let files =
            runtime.block_on(async { Files::new(folders, access, false, Work::new(), hooks) });
        let file = runtime.block_on(async { files.open(&path, None).expect("it opens") });
        let names = |profile: Result<Arc<Profile>, Failure>| {
            let profile = profile.expect("a profile");
            let names = profile.fields.iter().map(|field| field.path.to_string());
            names.collect::<Vec<_>>()
        };
        let first =
            runtime.block_on(async { timeout(PATIENCE, files.final_profile(&file.root)).await });
        assert_eq!(names(first.expect("in time")), ["a", "b"]);
        for (is_final, from, to) in [(true, "b", "c"), (false, "c", "d")] {
            let mut asked = None;
            let job = file.root.job();
            rename_second(&files, &file, from, to, || {
                let (all, file) = (files.clone(), Arc::clone(&file));
                let waits = runtime.spawn(async move {
                    if is_final {
                        all.final_profile(&file.root).await
                    } else {
                        all.some_profile(&file.root).await
                    }
                });
                let until = std::time::Instant::now() + PATIENCE;
                while !waits.is_finished() && lock(&job.profile).waiting_for_final.is_empty() {
                    assert!(std::time::Instant::now() < until, "it does nothing");
                    std::thread::sleep(Duration::from_millis(1));
                }
                asked = Some(waits);
            });
            let asked = asked.expect("it was answered");
            let profile = runtime.block_on(async { timeout(PATIENCE, asked).await });
            let profile = profile.expect("in time").expect("no panic");
            assert_eq!(names(profile), ["a", to]);
        }
        runtime.block_on(async { files.stop() });
    }

    /// Rows are taken at one moment, and steps follow before the fields are known: the columns
    /// are still those of the rows. The same moment has one profile, whoever asks.
    #[test]
    fn the_columns_of_a_table_are_of_its_moment() {
        let runtime = runtime().expect("a runtime");
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.jsonl");
        std::fs::write(&path, "{\"a\":1}\n{\"b\":1}\n").expect("it is written");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&[], &folders).expect("no roots");
        let hooks = Hooks {
            no_watcher: true,
            ..Hooks::default()
        };
        let files =
            runtime.block_on(async { Files::new(folders, access, false, Work::new(), hooks) });
        let file = runtime.block_on(async { files.open(&path, None).expect("it opens") });
        let root = &file.root;
        let at = |moment: &Moment, is_final| {
            let taken = async { timeout(PATIENCE, files.profile_at(root, moment, is_final)).await };
            let profile = runtime.block_on(taken).expect("in time");
            profile.expect("a profile")
        };
        let names = |profile: &Profile| {
            let names = profile.fields.iter().map(|field| field.path.to_string());
            names.collect::<Vec<_>>()
        };
        let untouched = files.moment(&file, root);
        let first = at(&untouched, true);
        assert_eq!(names(&first), ["a", "b"]);
        // It is the one that everybody has.
        let latest = files.latest_profile(root).expect("it is there");
        assert!(Arc::ptr_eq(&first, &latest));
        rename_second(&files, &file, "b", "c", || ());
        let once = files.moment(&file, root);
        rename_second(&files, &file, "c", "d", || ());
        let twice = files.moment(&file, root);
        for is_final in [true, false] {
            for (moment, second) in [(&untouched, "b"), (&once, "c"), (&twice, "d")] {
                assert_eq!(names(&at(moment, is_final)), ["a", second]);
            }
        }
        assert!(Arc::ptr_eq(&at(&twice, false), &at(&twice, true)));
        runtime.block_on(async { files.stop() });
    }

    /// Changes that nobody asks for more: the profiles are made by a hook.
    struct Changed;

    impl Laid for Changed {
        fn is_empty(&self) -> bool {
            false
        }

        fn marks(&self, _: &Chunk, _: &Cancel) -> Result<Option<Arc<Marks>>, Error> {
            Err(Error::Fault)
        }

        fn now(&self, _: &Record, _: Look, _: &Cancel) -> Result<Option<Now>, Error> {
            Err(Error::Fault)
        }

        fn inserted(&self, _: &Cancel) -> Result<&[Inserted], Error> {
            Err(Error::Fault)
        }

        fn deleted(&self) -> u64 {
            0
        }
    }

    /// The index comes to its end while a preview takes its sample: what it has is not all that
    /// there is any more, and it takes another one.
    #[test]
    fn a_sample_during_which_the_index_ends() {
        let runtime = runtime().expect("a runtime");
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.jsonl");
        // Below this size the first profile waits for the index.
        let bytes = usize::try_from(SAMPLE_AFTER_INDEX_UNDER_BYTES).expect("small");
        let line = format!("\"{}\"\n", "x".repeat((1 << 20) - 3));
        std::fs::write(&path, line.repeat(bytes / line.len())).expect("it is written");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&[], &folders).expect("no roots");
        let (index, sample) = (Gate::new(), Gate::new());
        let _opened = (OpenAtEnd(index.clone()), OpenAtEnd(sample.clone()));
        let (taken, held) = (AtomicUsize::new(0), sample.clone());
        let hooks = Hooks {
            no_watcher: true,
            index_gate: Some(index.clone()),
            profile: Some(Arc::new(move |container, cancel| {
                let provisional = !container.progress().done;
                // The first one is that for everybody.
                if taken.fetch_add(1, Ordering::SeqCst) > 0 {
                    held.wait(cancel);
                }
                Ok(Profile {
                    provisional,
                    ..Profile::default()
                })
            })),
            ..Hooks::default()
        };
        let files =
            runtime.block_on(async { Files::new(folders, access, false, Work::new(), hooks) });
        let file = runtime.block_on(async { files.open(&path, None).expect("it opens") });
        let moment = Moment {
            laid: Arc::new(Changed),
            ..Moment::of_file(1)
        };
        let until = std::time::Instant::now() + PATIENCE;
        let profile = runtime.block_on(async {
            let mut asked = Box::pin(files.profile_at(&file.root, &moment, false));
            while lock(&file.root.job().profile).taking.is_none() || sample.waiting() == 0 {
                assert!((&mut asked).now_or_never().is_none(), "it has an answer");
                assert!(std::time::Instant::now() < until, "no sample");
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            index.open();
            while !file.root.progress().done {
                assert!(std::time::Instant::now() < until, "no index");
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            sample.open();
            timeout(PATIENCE, asked).await.expect("in time")
        });
        assert!(!profile.expect("a profile").provisional);
        runtime.block_on(async { files.stop() });
    }

    /// A preview takes what the sample of a large file can say while its index runs, and the
    /// export of the same state does not.
    #[test]
    fn a_provisional_profile_is_for_previews() {
        let runtime = runtime().expect("a runtime");
        let gate = Gate::new();
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.jsonl");
        // Below this size the first profile waits for the index.
        let bytes = usize::try_from(SAMPLE_AFTER_INDEX_UNDER_BYTES).expect("small");
        let line = format!("\"{}\"\n", "x".repeat((1 << 20) - 3));
        std::fs::write(&path, line.repeat(bytes / line.len())).expect("it is written");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&[], &folders).expect("no roots");
        let hooks = Hooks {
            no_watcher: true,
            index_gate: Some(gate.clone()),
            profile: Some(Arc::new(move |container, _| {
                Ok(Profile {
                    provisional: !container.progress().done,
                    ..Profile::default()
                })
            })),
            ..Hooks::default()
        };
        let files =
            runtime.block_on(async { Files::new(folders, access, false, Work::new(), hooks) });
        let file = runtime.block_on(async { files.open(&path, None).expect("it opens") });
        let moment = Moment {
            laid: Arc::new(Changed),
            ..Moment::of_file(1)
        };
        let at = |is_final| {
            let asked = files.profile_at(&file.root, &moment, is_final);
            let asked = async { timeout(PATIENCE, asked).await };
            let profile = runtime.block_on(asked).expect("in time");
            profile.expect("a profile")
        };
        let first = at(false);
        assert!(first.provisional);
        // The next key takes the same one.
        assert!(Arc::ptr_eq(&first, &at(false)));
        gate.open();
        let last = at(true);
        assert!(!last.provisional);
        assert!(Arc::ptr_eq(&last, &at(false)) && Arc::ptr_eq(&last, &at(true)));
        runtime.block_on(async { files.stop() });
    }

    /// A test that fails must not wait for the threads that it holds.
    struct OpenAtEnd(Gate);

    impl Drop for OpenAtEnd {
        fn drop(&mut self) {
            self.0.open();
        }
    }

    /// A sample that takes longer than a preview waits: the next preview finds it, and does not
    /// begin another one. It is stopped when the file is closed.
    #[test]
    fn a_sample_for_a_table_goes_on_without_its_preview() {
        let runtime = runtime().expect("a runtime");
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.jsonl");
        std::fs::write(&path, "1\n").expect("it is written");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&[], &folders).expect("no roots");
        let (gate, taken) = (Gate::new(), Arc::new(AtomicUsize::new(0)));
        let (held, count) = (gate.clone(), Arc::clone(&taken));
        let _opened = OpenAtEnd(gate.clone());
        let hooks = Hooks {
            no_watcher: true,
            profile: Some(Arc::new(move |_, cancel| {
                // The first one is that for everybody.
                if count.fetch_add(1, Ordering::SeqCst) > 0 {
                    held.wait(cancel);
                }
                if cancel.is_cancelled() {
                    return Err(Error::Cancelled);
                }
                Ok(Profile::default())
            })),
            ..Hooks::default()
        };
        let files =
            runtime.block_on(async { Files::new(folders, access, false, Work::new(), hooks) });
        let file = runtime.block_on(async { files.open(&path, None).expect("it opens") });
        let moment = |rev| Moment {
            laid: Arc::new(Changed),
            ..Moment::of_file(rev)
        };
        let until = std::time::Instant::now() + PATIENCE;
        // Until it is at work, and then the preview gives up.
        let give_up = |moment: &Moment, count: usize| {
            runtime.block_on(async {
                let mut asked = Box::pin(files.profile_at(&file.root, moment, false));
                loop {
                    assert!((&mut asked).now_or_never().is_none(), "it has an answer");
                    if gate.waiting() > 0 && taken.load(Ordering::SeqCst) >= count {
                        break;
                    }
                    assert!(std::time::Instant::now() < until, "no sample");
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
            });
        };
        let whole = |moment: &Moment, is_final| {
            let asked = files.profile_at(&file.root, moment, is_final);
            let asked = async { timeout(PATIENCE, asked).await };
            runtime.block_on(asked).expect("in time")
        };
        for _ in 0..3 {
            give_up(&moment(1), 2);
        }
        // One of another state waits for its turn.
        let (one, next) = (moment(1), moment(2));
        let both = async {
            let mut second = Box::pin(files.profile_at(&file.root, &next, true));
            assert!((&mut second).now_or_never().is_none(), "it has an answer");
            gate.open();
            let first = files.profile_at(&file.root, &one, false).await;
            (first.expect("a profile"), second.await.expect("a profile"))
        };
        let both = runtime.block_on(async { timeout(PATIENCE, both).await });
        let (first, second) = both.expect("in time");
        assert!(!Arc::ptr_eq(&first, &second));
        assert_eq!(taken.load(Ordering::SeqCst), 3);

        gate.close();
        give_up(&moment(3), 4);
        let job = file.root.job();
        files.close(file.id()).expect("it is open");
        while lock(&job.profile).taking.is_some() {
            assert!(std::time::Instant::now() < until, "it goes on for ever");
            std::thread::sleep(Duration::from_millis(1));
        }
        let failure = whole(&moment(3), false).expect_err("it is closed");
        assert_eq!(failure.code(), crate::protocol::ErrorCode::NotOpen);
        runtime.block_on(async { files.stop() });
    }

    /// The columns follow a file that grows as the fields that everybody sees.
    #[test]
    fn a_profile_for_a_table_gets_old() {
        let of = |provisional, whole, sampled, bytes| OfTable {
            profile: Arc::new(Profile {
                provisional,
                whole,
                sampled,
                ..Profile::default()
            }),
            rev: 5,
            bytes,
            records: sampled,
        };
        let large = of(false, false, 20_000, 1_000);
        assert!(large.fits(5, 1_000, true) && large.fits(5, 1_099, true));
        assert!(!large.fits(5, 1_100, true));
        assert!(!large.fits(4, 1_000, true) && !large.fits(6, 1_000, true));
        // Of a small file each new record counts.
        let small = of(false, true, 10, 1_000);
        assert!(small.fits(5, 1_000, true) && !small.fits(5, 1_001, true));
        let early = of(true, false, 20_000, 1_000);
        assert!(early.fits(5, 1_000, false) && !early.fits(5, 1_000, true));
        let whole = of(false, true, 2_000, 1_000);
        assert!(whole.now(2_000).whole && !whole.now(2_001).whole);
    }

    /// The first sample waits in its middle while bulk changes come. It stays that of its
    /// moment, whoever asked behind the changes waits for another one, and that is the last.
    #[test]
    fn a_profile_is_of_one_state() {
        let runtime = runtime().expect("a runtime");
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("a.jsonl");
        let long = "x".repeat(usize::try_from(TESTED_ALONE_ABOVE_BYTES).expect("small"));
        let content = format!("{{\"a\":\"{long}\"}}\n{{\"b\":1}}\n");
        std::fs::write(&path, &content).expect("it is written");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&[], &folders).expect("no roots");
        let hooks = Hooks {
            no_watcher: true,
            ..Hooks::default()
        };
        let files =
            runtime.block_on(async { Files::new(folders, access, false, Work::new(), hooks) });
        let cancel = Cancel::new();
        let room = files.passes().walk(&cancel);
        let alone = room.alone.lock().expect("no panic");
        let file = runtime.block_on(async { files.open(&path, None).expect("it opens") });
        let ask = || {
            let (all, file) = (files.clone(), Arc::clone(&file));
            runtime.spawn(async move { all.final_profile(&file.root).await })
        };
        let early = ask();
        let until = std::time::Instant::now() + PATIENCE;
        while !format!("{:?}", room.long).contains("held: 1,") {
            assert!(std::time::Instant::now() < until, "{:?}", room.long);
            std::thread::sleep(Duration::from_millis(1));
        }
        for (from, to) in [("b", "c"), ("c", "d")] {
            rename_second(&files, &file, from, to, || ());
        }
        let late = ask();
        while lock(&file.root.job().profile).waiting_for_final.len() < 2 {
            assert!(std::time::Instant::now() < until, "nobody waits");
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(alone);
        let answer = |waits: tokio::task::JoinHandle<Result<Arc<Profile>, Failure>>| {
            let profile = runtime.block_on(async { timeout(PATIENCE, waits).await });
            let profile = profile.expect("in time").expect("no panic");
            profile.expect("a profile")
        };
        let (early, late) = (answer(early), answer(late));
        // Two changes that came while one was taken cost one more, and it is the last.
        let state = lock(&file.root.job().profile);
        assert!(!state.is_running);
        let rev = state.latest.as_ref().map(|latest| latest.rev);
        assert_eq!((rev, state.attempts), (Some(2), 2));
        let names = |profile: &Arc<Profile>| {
            let names = profile.fields.iter().map(|field| field.path.to_string());
            names.collect::<Vec<_>>()
        };
        let taken: Vec<_> = state.taken.iter().map(names).collect();
        assert_eq!(taken, [["a", "b"], ["a", "d"]]);
        // Whoever has asked first gets the newest one, and that can be the second already.
        assert!(state.taken.iter().any(|one| Arc::ptr_eq(one, &early)));
        assert!(Arc::ptr_eq(&state.taken[1], &late));
        drop(state);
        runtime.block_on(async { files.stop() });
    }

    /// An attempt that fails is one: nobody tries for ever, and whoever waits hears why.
    #[test]
    fn a_profile_that_fails_is_not_taken_for_ever() {
        let runtime = runtime().expect("a runtime");
        runtime.block_on(async {
            let folder = tempfile::tempdir().expect("a temporary folder");
            let path = folder.path().join("a.jsonl");
            std::fs::write(&path, "1\n").expect("it is written");
            let folders = Folders::under(&folder.path().join("data"), folder.path());
            let access = Access::new(&[], &folders).expect("no roots");
            let hooks = Hooks {
                no_watcher: true,
                index_failure: Some(std::io::ErrorKind::TimedOut),
                ..Hooks::default()
            };
            let files = Files::new(folders, access, false, Work::new(), hooks);
            let file = files.open(&path, None).expect("it opens");
            for rev in 1..=3 {
                // Its index fails, so no attempt comes as far as to know this.
                pretend_bulk(&file, rev);
                files.profile_again(&file);
                let failed = timeout(PATIENCE, files.final_profile(&file.root)).await;
                assert!(failed.expect("in time").is_err());
            }
            let until = Instant::now() + PATIENCE;
            while lock(&file.root.job().profile).is_running {
                assert!(Instant::now() < until, "it is still taken");
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            // At most one for each call, and one for each that waited.
            assert!(lock(&file.root.job().profile).attempts <= 6);
            files.stop();
        });
    }

    /// Every record of a file can be read although it has hundreds of megabytes.
    #[test]
    fn few_large_records_are_no_small_file() {
        for (sampled, whole, bytes, expected) in [
            (999, true, 4 * MIB - 1, true),
            (1_000, true, 4 * MIB - 1, false),
            (300, true, 4 * MIB, false),
            (300, false, 1_000, false),
        ] {
            let profile = Profile {
                sampled,
                whole,
                ..Profile::default()
            };
            assert_eq!(is_small(&profile, bytes), expected, "{sampled}, {bytes}");
        }
    }

    #[test]
    fn a_tenth_is_enough() {
        for (then, now, is_small, expected) in [
            (1_000, 1_099, false, false),
            (1_000, 1_100, false, true),
            (1_001, 1_101, false, false),
            (1_001, 1_102, false, true),
            (1_000, 1_001, true, true),
            // It has not grown.
            (1_000, 1_000, true, false),
            (1_000, 900, true, false),
            (0, 0, true, false),
            (0, 1, true, true),
            (u64::MAX, u64::MAX, false, false),
        ] {
            let result = is_outdated(then, now, is_small);
            assert_eq!(result, expected, "{then} to {now}, small: {is_small}");
        }
    }
}
