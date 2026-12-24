//! The field profile of a container: made once, once more when the first one was
//! provisional, and again when the file has grown much.

use std::sync::Arc;
use std::time::Duration;

use bigjson_core::container::Container;
use bigjson_core::error::Error;
use bigjson_core::limits::{MIB, SAMPLE_AFTER_INDEX_UNDER_BYTES, SAMPLE_MAX_RECORDS};
use bigjson_core::profile::{Profile, profile};
use futures_util::FutureExt;
use tokio::sync::oneshot;
use tokio::time::{Instant, timeout_at};

use super::track::Job;
use super::{Files, Track, Waiter, convert, lock, not_open};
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
    is_running: bool,
    /// The `profile.get` that wait for the first one. Taken out in the step that
    /// sets `latest`, because a page either gets an answer or an event.
    waiting: Vec<Waiting>,
    /// Held while an answer is written and put in line, and while the pages are
    /// told of a new profile. So no old profile arrives after the news of a
    /// better one, and the hub is not held for a long answer.
    telling: Arc<tokio::sync::Mutex<()>>,
}

/// A `profile.get` that waits. It is told whether there is a profile now, and
/// then answers for itself.
struct Waiting {
    tab: u64,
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
    is_small: bool,
}

impl Latest {
    /// When the file has grown since, the sample no longer holds every record.
    fn compare(&mut self, container: &dyn Container) {
        if self.profile.whole && container.progress().records > self.profile.sampled {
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
        all.filter(|waiting| !waiting.news.is_closed()).count()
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
                files.first_profile(&tab, &job).await?;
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
    async fn first_profile(&self, tab: &Tab, job: &Arc<Job>) -> Result<(), Failure> {
        let news = {
            let mut state = lock(&job.profile);
            if state.latest.is_some() {
                return Ok(());
            }
            let (sender, news) = oneshot::channel();
            // Those that were stopped.
            state.waiting.retain(|waiting| !waiting.news.is_closed());
            state.waiting.push(Waiting {
                tab: tab.id,
                news: sender,
            });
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

async fn run(files: Files, job: Arc<Job>) {
    let result = take_all(&files, &job).await;
    let waiting = {
        let mut state = lock(&job.profile);
        state.is_running = false;
        std::mem::take(&mut state.waiting)
    };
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
        let until = Instant::now() + FIRST_RECORDS_TIME_MAX;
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
    let first = take(files, job).await?;
    if store(files, job, first).await {
        waiter.wait_until_done(files).await?;
        let better = take(files, job).await?;
        store(files, job, better).await;
    }
    Ok(())
}

async fn take(files: &Files, job: &Arc<Job>) -> Result<Latest, Failure> {
    let hook = files.shared.hooks.profile.clone();
    let shared = Arc::clone(job);
    let work = &files.shared.work;
    let taken = work
        .run(&work.profiles, move || {
            let (container, cancel) = (shared.container(), shared.signal());
            let bytes = container.extent().span.len();
            let profile = match hook {
                Some(make) => make(container, cancel),
                None => profile(container, cancel),
            }?;
            Ok::<_, Error>(Latest {
                answer: Arc::new(convert::profile(&profile)),
                is_small: is_small(&profile, bytes),
                profile: Arc::new(profile),
                bytes,
            })
        })
        .await;
    if job.signal().is_cancelled() {
        return Err(not_open("file"));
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
        state.latest = Some(latest);
        std::mem::take(&mut state.waiting)
    };
    let mut answered = Vec::new();
    for waiting in waiting {
        // One that was stopped has had its last message.
        if waiting.news.send(Ok(())).is_ok() {
            answered.push(waiting.tab);
        }
    }
    hub.tell_all_but(&job.profile_ready(), &answered);
    is_provisional
}

#[cfg(test)]
mod tests {
    use super::*;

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
