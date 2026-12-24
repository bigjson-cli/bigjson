//! The field profile of a container: made once, once more when the first one was
//! provisional, and again when the file has grown much.

use std::sync::Arc;
use std::time::Duration;

use bigjson_core::container::Container;
use bigjson_core::error::Error;
use bigjson_core::limits::{SAMPLE_AFTER_INDEX_UNDER_BYTES, SAMPLE_MAX_RECORDS};
use bigjson_core::profile::{Profile, profile};
use tokio::time::{Instant, timeout_at};

use super::track::Job;
use super::{Files, Track, Waiter, convert, lock, not_open};
use crate::failure::Failure;
use crate::protocol::ProfileGetAnswer;
use crate::session::tab::{Call, Tab};

/// How long the first sample of a large document waits for its records. The
/// field list is then short, and a better one follows.
const FIRST_RECORDS_TIME_MAX: Duration = Duration::from_secs(1);

/// A profile with fewer records than this is taken again whenever the file has
/// grown: each new record can change it much.
const FEW_RECORDS: u64 = 1_000;

/// Otherwise it is taken again when a file has grown by one part in so many. So
/// a log that grows all the time costs one sample for each tenth.
const GROWN_PART: u64 = 10;

/// Changed only under the hub, because a page either gets an answer or an event.
#[derive(Default)]
pub(crate) struct ProfileState {
    latest: Option<Latest>,
    is_running: bool,
    /// The `profile.get` that wait for the first one.
    waiting: Vec<(Arc<Tab>, Arc<Call>)>,
}

/// A profile that is there.
struct Latest {
    /// Shared with the thread that reads a condition.
    profile: Arc<Profile>,
    /// What `profile.get` answers. Made once, because it can be long.
    answer: ProfileGetAnswer,
    /// The size of the container before the sample was taken.
    bytes: u64,
}

impl Latest {
    /// When the file has grown since, the sample no longer holds every record.
    fn compare(&mut self, container: &dyn Container) {
        if self.profile.whole && container.progress().records > self.profile.sampled {
            Arc::make_mut(&mut self.profile).whole = false;
            self.answer.whole = false;
        }
    }
}

/// Whether a profile no longer says enough about a container that had `then`
/// bytes and has `now`.
fn is_outdated(then: u64, now: u64, sampled: u64) -> bool {
    let added = now.saturating_sub(then);
    added > 0 && (sampled < FEW_RECORDS || added >= then.div_ceil(GROWN_PART))
}

impl ProfileState {
    pub fn waiting(&self) -> usize {
        self.waiting.len()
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
            .is_some_and(|latest| is_outdated(latest.bytes, now, latest.profile.sampled));
        if is_outdated && !state.is_running && !job.signal().is_cancelled() {
            self.run_profile(job, &mut state);
        }
    }

    fn run_profile(&self, job: &Arc<Job>, state: &mut ProfileState) {
        state.is_running = true;
        let runtime = &self.shared.runtime;
        runtime.spawn(run(self.clone(), Arc::clone(job)));
    }

    /// `profile.get`: answers now, or when the first profile is there.
    pub(crate) fn answer_profile(&self, tab: &Arc<Tab>, call: &Arc<Call>, track: &Track) {
        let job = track.job();
        {
            let _hub = self.hub();
            let mut state = lock(&job.profile);
            if let Some(latest) = state.latest(job.container()) {
                tab.answer(call, &latest.answer);
                return;
            }
            state.waiting.push((Arc::clone(tab), Arc::clone(call)));
        }
        self.start_profile(job);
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
    let hub = files.hub();
    let mut state = lock(&job.profile);
    state.is_running = false;
    let waiting = std::mem::take(&mut state.waiting);
    drop(state);
    drop(hub);
    // Whoever still waits has waited for a profile that does not come. The next
    // `profile.get` tries again.
    let Err(failure) = result else {
        files.follow_growth(&job);
        return;
    };
    if !job.signal().is_cancelled() {
        tracing::warn!("The fields of a file cannot be described: {failure}");
    }
    for (tab, call) in waiting {
        tab.fail(&call, &failure);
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
    if store(files, job, take(files, job).await?) {
        waiter.wait_until_done(files).await?;
        store(files, job, take(files, job).await?);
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
                answer: convert::profile(&profile),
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
fn store(files: &Files, job: &Job, mut latest: Latest) -> bool {
    let hub = files.hub();
    let is_provisional = latest.profile.provisional;
    latest.compare(job.container());
    let mut state = lock(&job.profile);
    let mut answered = Vec::new();
    for (tab, call) in std::mem::take(&mut state.waiting) {
        // A request that was stopped has had its last message.
        if tab.answer(&call, &latest.answer) {
            answered.push(tab.id);
        }
    }
    state.latest = Some(latest);
    drop(state);
    hub.tell_all_but(&job.profile_ready(), &answered);
    is_provisional
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tenth_is_enough() {
        for (then, now, sampled, expected) in [
            (1_000, 1_099, 1_000, false),
            (1_000, 1_100, 1_000, true),
            (1_001, 1_101, 20_000, false),
            (1_001, 1_102, 20_000, true),
            (1_000, 1_001, 999, true),
            // It has not grown.
            (1_000, 1_000, 10, false),
            (1_000, 900, 10, false),
            (0, 0, 0, false),
            (0, 1, 0, true),
            (u64::MAX, u64::MAX, 1_000, false),
        ] {
            let result = is_outdated(then, now, sampled);
            assert_eq!(result, expected, "{then} to {now}, {sampled} records");
        }
    }
}
