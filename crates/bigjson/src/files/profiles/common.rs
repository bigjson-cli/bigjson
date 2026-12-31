//! One profile of the records of several files, for the fields of all files in view. The records
//! of a file that is one object are the values of its keys, however many it has.
//!
//! It is taken when a page asks for it, and stops when nobody waits any more: a choice of files
//! that is changed with each click would keep all threads busy otherwise. The last ones are
//! kept, and `analyze` uses them.
//!
//! One gets old as the profiles of its files do. The pages hear of those, with `profile.ready`,
//! and then ask for the common one again.

use std::sync::{Arc, Mutex, Weak};

use bigjson_core::cancel::Cancel;
use bigjson_core::error::Error;
use bigjson_core::kind::ContainerKind;
use bigjson_core::limits::MIB;
use bigjson_core::path::FieldStep;
use bigjson_core::profile::{Field, Listed, Profile, Scalar, SeenValue, Shape, profile_of_lists};
use futures_util::FutureExt;
use futures_util::future::select_all;
use tokio::sync::watch;
use tokio::time::Instant;

use super::{FIRST_RECORDS_TIME_MAX, is_outdated, is_small, last_bulk, wait_for_first};
use crate::failure::Failure;
use crate::files::convert::message_bytes;
use crate::files::track::Job;
use crate::files::{Files, NotOpen, Track, convert, lock, not_open};
use crate::protocol::{FileId, ProfileGetAnswer};
use crate::server::work::internal;
use crate::session::tab::{Call, Kind, Tab};

/// How many are kept, for all tabs.
const KEPT_MAX: usize = 8;

/// And how much memory they take together. One can have ten thousand fields with long names. The
/// newest stays, whatever it takes: a page has just asked for it.
const KEPT_MAX_BYTES: usize = 64 * MIB as usize;

#[derive(Default)]
pub(crate) struct Commons {
    state: Mutex<State>,
    /// Held while an answer is written and put in line: so there is one at a time.
    telling: Arc<tokio::sync::Mutex<()>>,
}

#[derive(Default)]
struct State {
    /// The one that was used last comes first.
    kept: Vec<Arc<Common>>,
    running: Vec<Running>,
    /// How many samples there were.
    #[cfg(test)]
    attempts: u64,
}

/// One that is being taken. It goes on as long as somebody waits for it.
struct Running {
    ids: Vec<FileId>,
    news: Arc<watch::Sender<News>>,
}

/// `None` while it is being taken.
type News = Option<Result<Arc<Common>, Failure>>;

/// A common profile that is there.
struct Common {
    /// The files that were asked for, in this order.
    ids: Vec<FileId>,
    members: Vec<Member>,
    /// Those of the open ones that could not be read.
    left_out: Vec<FileId>,
    /// Without what only `profile.get` tells, and what only a schema is made from.
    profile: Arc<Profile>,
    answer: Arc<ProfileGetAnswer>,
    is_small: bool,
    /// About how much memory it takes.
    bytes: usize,
}

/// A file as it was before the sample was taken.
struct Member {
    job: Weak<Job>,
    rev: u64,
    bytes: u64,
    records: u64,
}

impl State {
    /// Puts one in front, and lets the last ones go that there is no room for.
    fn keep(&mut self, common: Arc<Common>) {
        self.kept.retain(|other| other.ids != common.ids);
        self.kept.insert(0, common);
        self.kept.truncate(KEPT_MAX);
        let mut left = KEPT_MAX_BYTES;
        let fit = self.kept.iter().take_while(|common| {
            let rest = left.checked_sub(common.bytes);
            left = rest.unwrap_or(0);
            rest.is_some()
        });
        let fit = fit.count().max(1);
        self.kept.truncate(fit);
    }
}

/// About how much memory the fields of a profile take.
fn bytes_of(fields: &[Field]) -> usize {
    let of_value = |value: &SeenValue| {
        let text = match &value.value {
            Scalar::Number(text) | Scalar::String(text) => text.len(),
            Scalar::Null | Scalar::Boolean(_) => 0,
        };
        size_of::<SeenValue>() + text
    };
    let of_step = |step: &FieldStep| {
        let name = match step {
            FieldStep::Key(name) => name.len(),
            FieldStep::Position(_) | FieldStep::Each => 0,
        };
        size_of::<FieldStep>() + name
    };
    let of_field = |field: &Field| {
        let steps: usize = field.path.0.iter().map(of_step).sum();
        let values: usize = field.values.iter().map(of_value).sum();
        size_of::<Field>() + steps + values
    };
    fields.iter().map(of_field).sum()
}

/// Stops a sample when its result is of no use any more.
struct StopAtEnd(Cancel);

impl Drop for StopAtEnd {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

impl Common {
    /// What `profile.get` answers. When a file has grown since, the sample no longer holds
    /// every record.
    fn answer_now(&self) -> Arc<ProfileGetAnswer> {
        let has_grown = self.members.iter().any(|member| {
            let job = member.job.upgrade();
            job.is_some_and(|job| job.container().progress().records > member.records)
        });
        let mut answer = Arc::clone(&self.answer);
        if answer.whole && has_grown {
            Arc::make_mut(&mut answer).whole = false;
        }
        answer
    }
}

impl Files {
    /// `profile.get` for several files. The caller drops this when the request is stopped, and
    /// waits for nothing behind it.
    ///
    /// # Errors
    ///
    /// Why it cannot be taken, when that is so for each of the files, and `not_open` when none
    /// of them is open.
    pub(crate) async fn answer_common(
        &self,
        tab: &Arc<Tab>,
        call: &Arc<Call>,
        ids: &[FileId],
    ) -> Result<(), Failure> {
        let mut common = self.common(ids).await?;
        loop {
            let turn = tab.turn(Kind::Record).await;
            let told = Arc::clone(&self.shared.common.telling).lock_owned().await;
            // Another answer can have taken the room while this one waited.
            if tab.has_room().now_or_never().is_none() {
                drop((told, turn));
                continue;
            }
            // While this one waited, another tab can have got a better one.
            if let Some(kept) = self.kept(ids) {
                common = kept;
            }
            let answer = common.answer_now();
            let (tab, call, files) = (Arc::clone(tab), Arc::clone(call), self.clone());
            let work = &self.shared.work;
            return work
                .run(&work.answers, move || {
                    tab.answer(&call, &*answer);
                    // The news of the file can have come before this answer.
                    let open = files.open_of(&common.ids);
                    if is_behind(&common, &open)
                        && let Some((_, job)) = open.first()
                    {
                        tab.tell(&job.profile_ready());
                    }
                    drop(told);
                })
                .await;
        }
    }

    /// The profile whose fields `analyze` offers for several files: the last one that was taken
    /// of them, and without one that of `track`. Nobody waits for one.
    pub(crate) fn latest_common(&self, track: &Track, ids: &[FileId]) -> Option<Arc<Profile>> {
        match self.kept(ids) {
            Some(common) => Some(Arc::clone(&common.profile)),
            None => self.latest_profile(track),
        }
    }

    /// What a filter over these files can ask about: with an object among those that are open,
    /// the records can have names.
    pub(crate) fn common_kind(&self, ids: &[FileId]) -> ContainerKind {
        let is_object = |job: &Job| job.container().kind() == ContainerKind::Object;
        if self.open_of(ids).iter().any(|(_, job)| is_object(job)) {
            ContainerKind::Object
        } else {
            ContainerKind::List
        }
    }

    /// Those of the files that are open, in the same order.
    fn open_of(&self, ids: &[FileId]) -> Vec<(FileId, Arc<Job>)> {
        let open = ids.iter().filter_map(|&id| {
            let file = self.get(id).ok()?;
            Some((id, Arc::clone(file.root.job())))
        });
        open.collect()
    }

    fn kept(&self, ids: &[FileId]) -> Option<Arc<Common>> {
        let mut state = lock(&self.shared.common.state);
        let at = state.kept.iter().position(|common| common.ids == ids)?;
        let common = state.kept.remove(at);
        state.kept.insert(0, Arc::clone(&common));
        Some(common)
    }

    /// The common profile of these files as they are now: the one that is there, or a new one.
    async fn common(&self, ids: &[FileId]) -> Result<Arc<Common>, Failure> {
        loop {
            // One that could not be read is tried again.
            if let Some(common) = self.kept(ids)
                && common.left_out.is_empty()
                && !is_behind(&common, &self.open_of(ids))
            {
                return Ok(common);
            }
            let (mut news, is_begun_here) = {
                let mut state = lock(&self.shared.common.state);
                let running = state.running.iter().find(|running| running.ids == ids);
                match running {
                    Some(running) => (running.news.subscribe(), false),
                    None => (self.run_common(ids, &mut state), true),
                }
            };
            let taken = news.wait_for(Option::is_some).await;
            let taken = taken.map_err(|_| internal())?.clone();
            let common = taken.ok_or_else(internal)??;
            // One that another request has begun can know less than this one has seen. The own
            // one is taken as it is: a file that grows would let this wait for ever.
            if is_begun_here || !is_behind(&common, &self.open_of(ids)) {
                return Ok(common);
            }
        }
    }

    fn run_common(&self, ids: &[FileId], state: &mut State) -> watch::Receiver<News> {
        let (sender, receiver) = watch::channel(None);
        let news = Arc::new(sender);
        state.running.push(Running {
            ids: ids.to_vec(),
            news: Arc::clone(&news),
        });
        let (files, ids) = (self.clone(), ids.to_vec());
        self.shared.runtime.spawn(run(files, ids, news));
        receiver
    }

    async fn take_common(&self, ids: &[FileId]) -> Result<Common, Failure> {
        let until = Instant::now() + FIRST_RECORDS_TIME_MAX;
        let mut left_out = Vec::new();
        let mut failure = None;
        // Each round has one file less, or one that was read again.
        loop {
            let mut open = self.open_of(ids);
            open.retain(|(id, _)| !left_out.contains(id));
            if open.is_empty() {
                return Err(failure.unwrap_or_else(|| not_open(NotOpen::File)));
            }
            let is_closed = |(_, job): &(FileId, Arc<Job>)| job.signal().is_cancelled();
            let before = left_out.len();
            for one in &open {
                if let Err(reason) = wait_for_first(self, &one.1, until).await
                    && !is_closed(one)
                {
                    left_out.push(one.0);
                    failure = Some(reason);
                }
            }
            if left_out.len() > before || open.iter().any(is_closed) {
                continue;
            }
            let stop = StopAtEnd(Cancel::new());
            let jobs = open.iter().map(|(_, job)| Arc::clone(job)).collect();
            let sampled = self.sample_common(ids, jobs, &stop.0);
            let closed = select_all(open.iter().map(|(_, job)| Box::pin(job.closed())));
            let sampled = tokio::select! {
                biased;
                _ = closed => continue,
                sampled = sampled => sampled?,
            };
            match sampled {
                Ok(mut common) => {
                    common.left_out = left_out;
                    return Ok(common);
                }
                Err((_, error @ Error::Cancelled)) => return Err(error.into()),
                Err((at, error)) => {
                    // Nothing says what was in it, so the others are sampled anew.
                    let (id, _) = open.get(at).ok_or_else(internal)?;
                    left_out.push(*id);
                    failure = Some(error.into());
                }
            }
        }
    }

    async fn sample_common(
        &self,
        ids: &[FileId],
        jobs: Vec<Arc<Job>>,
        cancel: &Cancel,
    ) -> Result<Result<Common, (usize, Error)>, Failure> {
        #[cfg(test)]
        {
            lock(&self.shared.common.state).attempts += 1;
        }
        let hook = self.shared.hooks.profile.clone();
        let (files, ids, cancel) = (self.clone(), ids.to_vec(), cancel.clone());
        let work = &self.shared.work;
        let sampled = work.run(&work.profiles, move || {
            let moments: Vec<_> = jobs.iter().map(|job| files.moment_of(job)).collect();
            let members: Vec<_> = jobs
                .iter()
                .zip(&moments)
                .map(|(job, moment)| Member {
                    job: Arc::downgrade(job),
                    rev: moment.rev,
                    bytes: job.container().extent().span.len(),
                    records: job.container().progress().records,
                })
                .collect();
            let lists: Vec<_> = jobs
                .iter()
                .zip(&moments)
                .map(|(job, moment)| Listed {
                    container: job.container(),
                    laid: &*moment.laid,
                })
                .collect();
            let profile = match hook {
                Some(make) => make(jobs[0].container(), &cancel).map_err(|error| (0, error)),
                // It holds one of the few long records of the filters, and not one more.
                None => profile_of_lists(&lists, files.passes().walk(&cancel)),
            }?;
            let bytes = members.iter().map(|member| member.bytes).sum();
            let is_small = is_small(&profile, bytes);
            let answer = convert::profile(&profile);
            let profile = Profile {
                suggestions: Vec::new(),
                shape: Shape::default(),
                ..profile
            };
            Ok(Common {
                ids,
                is_small,
                bytes: message_bytes(&answer) + bytes_of(&profile.fields),
                answer: Arc::new(answer),
                profile: Arc::new(profile),
                members,
                left_out: Vec::new(),
            })
        });
        sampled.await
    }
}

/// Whether a common profile no longer says enough about its files. `open` are those of them
/// that are open now.
fn is_behind(common: &Common, open: &[(FileId, Arc<Job>)]) -> bool {
    let mut now = open.iter().filter(|(id, _)| !common.left_out.contains(id));
    let are_the_same = common.members.iter().all(|member| {
        let job = now.next();
        job.is_some_and(|(_, job)| std::ptr::eq(member.job.as_ptr(), Arc::as_ptr(job)))
    });
    if !are_the_same || now.next().is_some() {
        return true;
    }
    let jobs = open.iter().filter(|(id, _)| !common.left_out.contains(id));
    let mut are_done = true;
    for (member, (_, job)) in common.members.iter().zip(jobs) {
        let bytes = job.container().extent().span.len();
        if last_bulk(job) > member.rev || is_outdated(member.bytes, bytes, common.is_small) {
            return true;
        }
        are_done &= job.container().progress().done;
    }
    common.profile.provisional && are_done
}

/// Takes a common profile, keeps it and tells those who wait. Ends when nobody does.
async fn run(files: Files, ids: Vec<FileId>, news: Arc<watch::Sender<News>>) {
    let commons = &files.shared.common;
    let is_this = |running: &Running| Arc::ptr_eq(&running.news, &news);
    let taken = {
        let mut work = Box::pin(files.take_common(&ids));
        loop {
            tokio::select! {
                biased;
                () = news.closed() => {
                    let mut state = lock(&commons.state);
                    // Somebody can have come since. They come under this lock.
                    if news.receiver_count() == 0 {
                        state.running.retain(|running| !is_this(running));
                        return;
                    }
                }
                taken = &mut work => break taken.map(Arc::new),
            }
        }
    };
    {
        let mut state = lock(&commons.state);
        state.running.retain(|running| !is_this(running));
        if let Ok(common) = &taken {
            state.keep(Arc::clone(common));
        }
    }
    news.send_replace(Some(taken));
}

#[cfg(test)]
mod tests;
