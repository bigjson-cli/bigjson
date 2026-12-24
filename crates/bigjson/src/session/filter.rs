//! The filter of a view: its condition as the test of a pass, and the count that
//! its tab is told.

use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::{self, Condition, Content, MetaField, Subject};
use bigjson_core::container::Direction;
use bigjson_core::error::Error;
use bigjson_core::limits::PROGRESS_EVENTS_PER_SECOND;
use bigjson_core::pass::{Candidate, Count, Filtered, InOrder, News, RecordTest, Search, Verdict};
use tokio::sync::watch;
use tokio::time::{Instant, sleep_until};

use super::tab::{Event, Tab};
use crate::failure::Failure;
use crate::files::{Files, InUse, Track, View, lock, not_open};
use crate::protocol::{ErrorCode, ErrorReport, Highlight, ServerEvent, ViewCount, ViewId};
use crate::server::work::Work;

/// The least time between two looks at a pass that has news: short at first,
/// because the first screen may wait for it and a small file is done at once,
/// and then longer. A pass has news for each chunk, hundreds of times a second.
const FIRST_LOOK: Duration = Duration::from_millis(2);
const LOOK_INTERVAL_MAX: Duration = Duration::from_millis(50);

/// The time between two events about a pass. A fifth longer than the limit asks,
/// because the network can bring two events closer together.
const EVENT_INTERVAL: Duration = Duration::from_millis(1_200 / PROGRESS_EVENTS_PER_SECOND as u64);

/// Whether a text is empty or only white space, as the language of conditions
/// counts it. Such a filter is none.
pub(super) fn is_blank(text: &str) -> bool {
    text.chars().all(|character| {
        // The byte-order mark is a blank there, and "next line" is not.
        (character.is_whitespace() && character != '\u{85}') || character == '\u{feff}'
    })
}

/// A filter that compiles.
pub(super) struct CompiledFilter {
    /// Two filters with one name give the same results.
    name: String,
    condition: Condition,
}

impl CompiledFilter {
    /// `text` is not [blank](is_blank).
    ///
    /// # Errors
    ///
    /// Those of [`Work::compile`].
    pub async fn new(work: &Work, text: String) -> Result<Self, Failure> {
        let name = format!("filter:{}", text.trim());
        let condition = work.compile(text).await?;
        Ok(Self { name, condition })
    }
}

/// A condition asks a pass about each record.
struct ByCondition(Condition);

impl RecordTest for ByCondition {
    fn test(&self, record: &Candidate<'_>, cancel: &Cancel) -> Result<Verdict, Error> {
        let subject = Subject {
            content: match record.text {
                Some(text) => Content::Text(text),
                None => Content::TooLarge {
                    bytes: record.bytes,
                },
            },
            number: record.number,
            key: record.key,
        };
        let tested = self.0.test_within(&subject, cancel)?;
        Ok(Verdict {
            truth: tested.truth,
            valid: tested.valid,
        })
    }

    fn cannot_match(&self, text: &[u8]) -> bool {
        self.0.cannot_match(text)
    }

    fn needs_number(&self) -> bool {
        self.0.reads().meta.contains(&MetaField::Line)
    }
}

fn highlight(highlight: &cond::Highlight) -> Highlight {
    match highlight {
        cond::Highlight::Text { text, ignore_case } => Highlight::Text {
            text: text.clone(),
            ignore_case: *ignore_case,
        },
        cond::Highlight::Pattern { pattern, flags } => Highlight::Pattern {
            pattern: pattern.clone(),
            flags: flags.clone(),
        },
    }
}

/// The filter of an open view.
pub(crate) struct Filter {
    highlights: Vec<Highlight>,
    /// The hold on its pass. `None` once the view has ended.
    held: Mutex<Option<Held<Filtered>>>,
    /// Changes when the pass may have a new answer. Closed when the view has
    /// ended.
    news: watch::Receiver<()>,
    /// Changed only under the hub.
    told: Mutex<Told>,
}

/// A part of a pass that keeps it going, and is counted.
pub(super) struct Held<T> {
    pub pass: T,
    in_use: InUse,
}

/// What the tab was told about the count.
#[derive(Clone, Debug, PartialEq)]
enum Told {
    Nothing,
    /// This one, which may be done.
    Count(ViewCount),
    /// It was stopped, or the pass has failed. Nothing more follows.
    End,
}

impl Filter {
    /// Opens a pass. The caller then starts the index of the container.
    pub(super) fn open(
        files: &Files,
        track: &Arc<Track>,
        filter: CompiledFilter,
        rev: u64,
    ) -> Result<Self, Failure> {
        let CompiledFilter { name, condition } = filter;
        let highlights = condition.highlights().iter().map(highlight).collect();
        let (sender, news) = watch::channel(());
        // It owns nothing but the sender, so nothing that a pass calls or drops
        // comes back to it.
        let tell: News = Arc::new(move || {
            sender.send_replace(());
        });
        let passes = files.passes();
        let test = Arc::new(ByCondition(condition));
        let held = Held {
            pass: passes.open(track, &name, test, rev, tell)?,
            in_use: passes.hold(),
        };
        Ok(Self {
            highlights,
            held: Mutex::new(Some(held)),
            news,
            told: Mutex::new(Told::Nothing),
        })
    }

    pub(super) fn highlights(&self) -> Vec<Highlight> {
        self.highlights.clone()
    }

    /// The view has ended. Its pass stops, unless others need it.
    pub(crate) fn end(&self) {
        let held = lock(&self.held).take();
        drop(held);
    }

    fn with<T>(&self, question: impl FnOnce(&Filtered) -> T) -> Result<T, Failure> {
        let held = lock(&self.held);
        let held = held.as_ref().ok_or_else(|| not_open("list"))?;
        Ok(question(&held.pass))
    }

    /// The same for something that keeps the pass going on its own.
    fn part<T>(&self, part: impl FnOnce(&Filtered) -> T) -> Result<Held<T>, Failure> {
        let held = lock(&self.held);
        let held = held.as_ref().ok_or_else(|| not_open("list"))?;
        Ok(Held {
            pass: part(&held.pass),
            in_use: held.in_use.clone(),
        })
    }

    /// The user looks at this offset now.
    pub(super) fn focus(&self, offset: u64) {
        // It has ended otherwise, and nobody looks at it.
        let _ = self.with(|filtered| filtered.focus(offset));
    }

    /// Looks for matches. See [`Filtered::search`].
    pub(super) fn search(
        &self,
        from: u64,
        direction: Direction,
        inclusive: bool,
    ) -> Result<Held<Search>, Failure> {
        self.part(|filtered| filtered.search(from, direction, inclusive))
    }

    /// All matches. They can be asked for also after the view has ended.
    pub(super) fn in_order(&self) -> Result<Held<InOrder>, Failure> {
        self.part(Filtered::in_order)
    }

    /// Changes when a search may have a new answer.
    pub(super) fn news(&self) -> watch::Receiver<()> {
        self.news.clone()
    }

    /// The count at this moment, or why there is none any more.
    fn count(&self, view: ViewId) -> Result<Result<ViewCount, Error>, Failure> {
        self.with(|filtered| match filtered.failure() {
            Some(error) => Err(error),
            None => Ok(view_count(view, filtered.count())),
        })
    }
}

fn view_count(view: ViewId, count: Count) -> ViewCount {
    ViewCount {
        view,
        matched: count.matched,
        checked: count.checked,
        total: count.total,
        share: count.share,
        done: count.done,
        cancelled: false,
        skipped: count.too_large,
        broken: count.broken,
        elapsed: u64::try_from(count.elapsed.as_millis()).unwrap_or(u64::MAX),
        ticks: count.density,
        kinds: None,
    }
}

/// Whether a count says nothing that `old` did not. The time alone is no news.
fn is_same(new: &ViewCount, old: &ViewCount) -> bool {
    ViewCount {
        elapsed: old.elapsed,
        ..new.clone()
    } == *old
}

/// How often something is looked at that changes all the time.
pub(super) struct Looks {
    last: Instant,
    interval: Duration,
}

impl Looks {
    /// The first look is due at once.
    pub fn new() -> Self {
        Self {
            last: Instant::now(),
            interval: Duration::ZERO,
        }
    }

    /// Returns when the next look is due, and counts it.
    pub async fn next(&mut self) {
        sleep_until(self.last + self.interval).await;
        self.last = Instant::now();
        self.interval = (self.interval * 3 / 2).clamp(FIRST_LOOK, LOOK_INTERVAL_MAX);
    }

    /// Something new has begun.
    fn begin_again(&mut self) {
        self.interval = FIRST_LOOK;
    }
}

/// When a tab may be told how far something is.
pub(super) struct Pace {
    told_at: Option<Instant>,
}

impl Pace {
    /// The first event is due at once.
    pub fn new() -> Self {
        Self { told_at: None }
    }

    /// From when on the next event is due. `None`: now.
    pub fn due(&self, now: Instant) -> Option<Instant> {
        let due = self.told_at? + EVENT_INTERVAL;
        (due > now).then_some(due)
    }

    pub fn told(&mut self, now: Instant) {
        self.told_at = Some(now);
    }
}

/// The count that follows the answer to `view.open` at once. The caller holds the
/// hub since that answer.
pub(super) fn tell_first_count(tab: &Tab, view: &View) {
    let Some(filter) = &view.filter else { return };
    // The first look of the task tells a failure.
    if let Ok(Ok(count)) = filter.count(view.id) {
        tab.tell(&Event::new(ServerEvent::ViewCount(count.clone())));
        *lock(&filter.told) = Told::Count(count);
    }
}

/// `cancel` for an answered `view.open`: stops the count of its view. When it is
/// done, or was stopped before, this does nothing.
pub(super) fn stop_counts(files: &Files, tab: &Tab, request: u64) {
    let hub = files.hub();
    let views = hub.views_opened_by(tab, request);
    for view in &views {
        let Some(filter) = &view.filter else { continue };
        let mut told = lock(&filter.told);
        if *told == Told::End {
            continue;
        }
        // The task tells a failure.
        let Ok(Ok(mut count)) = filter.count(view.id) else {
            continue;
        };
        if count.done {
            // It tells this, too, if it has not yet.
            continue;
        }
        let _ = filter.with(Filtered::stop_counting);
        count.cancelled = true;
        tab.tell(&Event::new(ServerEvent::ViewCount(count)));
        *told = Told::End;
    }
    // Each can be the last one to hold its view, and that must not end here.
    drop(hub);
    drop(views);
}

/// Tells the tab how far the count of a view is, until the view ends.
pub(super) fn follow_count(files: &Files, tab: &Arc<Tab>, view: &Arc<View>) {
    if let Some(filter) = &view.filter {
        let (files, tab) = (files.clone(), Arc::clone(tab));
        let task = tell_counts(files, tab, Arc::downgrade(view), filter.news());
        tokio::spawn(task);
    }
}

/// What a look at a count was good for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    /// The tab knows everything now. `is_done` until the file grows.
    UpToDate { is_done: bool },
    /// There is something to tell, but not before this moment.
    Later(Instant),
    /// Nothing will follow.
    End,
}

async fn tell_counts(files: Files, tab: Arc<Tab>, view: Weak<View>, mut news: watch::Receiver<()>) {
    let mut looks = Looks::new();
    let mut pace = Pace::new();
    pace.told(Instant::now());
    loop {
        looks.next().await;
        news.mark_unchanged();
        let look = match view.upgrade() {
            Some(view) => look_at_count(&files, &tab, &view, &mut pace),
            None => Look::End,
        };
        let changed = match look {
            Look::UpToDate { is_done } => {
                if is_done {
                    looks.begin_again();
                }
                news.changed().await
            }
            Look::Later(due) => tokio::select! {
                changed = news.changed() => changed,
                () = sleep_until(due) => Ok(()),
            },
            Look::End => return,
        };
        // The view has ended.
        if changed.is_err() {
            return;
        }
    }
}

/// The caller holds the view only for this.
fn look_at_count(files: &Files, tab: &Tab, view: &View, pace: &mut Pace) -> Look {
    let Some(filter) = &view.filter else {
        return Look::End;
    };
    // An index from the cache is thrown away when it turns out not to fit, and
    // the pass can be the one that finds out.
    view.track.job().keep_indexing(files);
    let count = match filter.count(view.id) {
        Ok(Ok(count)) => count,
        Ok(Err(error)) => {
            tell_failure(files, tab, view, filter, error);
            return Look::End;
        }
        Err(_) => return Look::End,
    };
    let is_done = count.done;
    let hub = files.hub();
    let mut told = lock(&filter.told);
    if !hub.has_view(view.id) || *told == Told::End {
        return Look::End;
    }
    if matches!(&*told, Told::Count(old) if is_same(&count, old)) {
        return Look::UpToDate { is_done };
    }
    let now = Instant::now();
    // The last one does not wait for its turn.
    if !is_done && let Some(due) = pace.due(now) {
        return Look::Later(due);
    }
    tab.tell(&Event::new(ServerEvent::ViewCount(count.clone())));
    pace.told(now);
    *told = Told::Count(count);
    Look::UpToDate { is_done }
}

/// Tells why a pass has ended early. When the file has changed, `file.changed`
/// says it to all tabs, and nothing more follows.
fn tell_failure(files: &Files, tab: &Tab, view: &View, filter: &Filter, error: Error) {
    if matches!(error, Error::Changed) {
        files.check(&view.file);
    }
    let failure = view.track.failure_of_pass(error);
    if failure.code == ErrorCode::Changed {
        return;
    }
    let event = Event::new(ServerEvent::Error(ErrorReport {
        re: None,
        code: failure.code,
        message: failure.message,
        view: Some(view.id),
        file: None,
        span: None,
    }));
    let hub = files.hub();
    let before = std::mem::replace(&mut *lock(&filter.told), Told::End);
    if hub.has_view(view.id) && before != Told::End {
        tab.tell(&event);
    }
}

#[cfg(test)]
mod tests {
    use bigjson_core::cond::{analyze, compile};
    use bigjson_core::kind::ContainerKind;
    use bigjson_core::truth::Truth;

    use super::*;

    fn test_of(text: &str) -> ByCondition {
        ByCondition(compile(text).expect("it compiles"))
    }

    #[test]
    fn a_condition_is_a_record_test() {
        let with_text = Candidate {
            text: Some(b"{\"a\":1}"),
            bytes: 7,
            number: Some(2),
            key: Some("k"),
        };
        let without = Candidate {
            text: None,
            bytes: 70_000_000,
            ..with_text
        };
        for (text, needs_number, truths) in [
            ("$line > 1", true, [Truth::True, Truth::True]),
            ("a = 1", false, [Truth::True, Truth::Unknown]),
            ("$bytes > 5", false, [Truth::True, Truth::True]),
            ("$bytes > 7", false, [Truth::False, Truth::True]),
            ("$key == \"k\"", false, [Truth::True, Truth::True]),
        ] {
            let test = test_of(text);
            assert_eq!(test.needs_number(), needs_number, "{text}");
            for (candidate, truth) in [with_text, without].iter().zip(truths) {
                let verdict = test.test(candidate, &Cancel::new()).expect("a verdict");
                assert_eq!(verdict.truth, truth, "{text}, {candidate:?}");
            }
        }
        let verdict = test_of("a = 1").test(&with_text, &Cancel::new());
        assert_eq!(verdict.expect("a verdict").valid, Some(true));
        let other = Candidate {
            number: Some(1),
            key: Some("j"),
            ..with_text
        };
        for text in ["$line > 1", "$key == \"k\""] {
            let verdict = test_of(text).test(&other, &Cancel::new());
            assert_eq!(verdict.expect("a verdict").truth, Truth::False, "{text}");
        }
        assert!(test_of("a == \"needle\"").cannot_match(b"{\"a\":\"hay\"}"));
        assert!(!test_of("a == \"needle\"").cannot_match(b"{\"a\":\"needle\"}"));
    }

    #[test]
    fn blank_is_what_the_language_calls_blank() {
        let blanks = (0..=0xffff).filter_map(char::from_u32);
        let mut count = 0;
        for character in blanks.filter(|one| one.is_whitespace() || *one == '\u{feff}') {
            let text = character.to_string();
            let analysis = analyze(&text, 0, ContainerKind::List, None);
            let is_none = analysis.tokens.is_empty() && analysis.error.is_none();
            assert_eq!(is_blank(&text), is_none, "{character:?}");
            count += usize::from(is_none);
        }
        assert!(count > 20, "{count}");
        assert!(is_blank("") && is_blank(" \t\n"));
        assert!(!is_blank(" a ") && !is_blank("\u{200b}"));
    }

    #[test]
    fn a_count_waits_for_its_turn() {
        let begun = Instant::now();
        let mut pace = Pace::new();
        assert_eq!(pace.due(begun), None);
        let mut told = Vec::new();
        // News every other millisecond, for ten seconds.
        for step in 0..5_000 {
            let now = begun + Duration::from_millis(2 * step);
            match pace.due(now) {
                None => {
                    pace.told(now);
                    told.push(now);
                }
                Some(due) => assert!(due > now && due <= now + EVENT_INTERVAL),
            }
        }
        for (at, first) in told.iter().enumerate() {
            let in_a_second = told[at..].iter();
            let count = in_a_second
                .take_while(|time| time.duration_since(*first) < Duration::from_secs(1))
                .count();
            assert!(count <= PROGRESS_EVENTS_PER_SECOND as usize, "{count}");
        }
        // And they do not stop.
        assert!(told.len() >= 50, "{}", told.len());
    }
}
