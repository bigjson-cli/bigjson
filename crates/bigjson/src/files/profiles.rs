//! The field profile of a container: made once, and once more when the first one
//! was provisional.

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
        state.is_running = true;
        drop(state);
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
    let Err(failure) = result else { return };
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
            let profile = match hook {
                Some(make) => make(container, cancel),
                None => profile(container, cancel),
            }?;
            Ok::<_, Error>(Latest {
                answer: convert::profile(&profile),
                profile: Arc::new(profile),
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
