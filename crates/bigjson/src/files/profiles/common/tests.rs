use std::future::Future;
use std::io::{ErrorKind, Write as _};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bigjson_core::limits::TESTED_ALONE_ABOVE_BYTES;
use bigjson_core::path::FieldPath;
use bigjson_core::profile::SeenType;
use tempfile::TempDir;
use tokio::time::timeout;

use super::*;
use crate::browse::Access;
use crate::files::pending::pretend_bulk;
use crate::folders::Folders;
use crate::protocol::ErrorCode;
use crate::server::testing::{Gate, Hooks, runtime};
use crate::server::work::Work;
use crate::session::tab::Stops;

const PATIENCE: Duration = Duration::from_secs(20);

/// Open files, without a server.
struct Place {
    files: Files,
    folder: TempDir,
}

impl Place {
    fn new(hooks: Hooks) -> Self {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&[], &folders).expect("no roots");
        let hooks = Hooks {
            no_watcher: true,
            ..hooks
        };
        let files = Files::new(folders, access, false, Work::new(), hooks);
        Self { files, folder }
    }

    /// Files with one record, which has a field with the name of the file.
    fn with(hooks: Hooks, names: &[&str]) -> (Self, Vec<FileId>) {
        let place = Self::new(hooks);
        let open = |name: &&str| place.open(name, &format!("{{\"{name}\":1}}\n"));
        let ids = names.iter().map(open).collect();
        (place, ids)
    }

    fn open(&self, name: &str, content: &str) -> FileId {
        let path = self.path(name);
        std::fs::write(&path, content).expect("it is written");
        self.files.open(&path, None).expect("it opens").id()
    }

    fn path(&self, name: &str) -> std::path::PathBuf {
        self.folder.path().join(format!("{name}.jsonl"))
    }

    /// Waits for the profile that each file has of its own.
    async fn own(&self, ids: &[FileId]) {
        for &id in ids {
            let file = self.files.get(id).expect("it is open");
            let own = timeout(PATIENCE, self.files.final_profile(&file.root)).await;
            own.expect("in time").expect("a profile");
        }
    }

    async fn ask(&self, ids: &[FileId]) -> Result<Arc<Common>, Failure> {
        let asked = timeout(PATIENCE, self.files.common(ids)).await;
        asked.expect("in time")
    }

    async fn names(&self, ids: &[FileId]) -> Vec<String> {
        names(&self.ask(ids).await.expect("a profile"))
    }

    fn attempts(&self) -> u64 {
        lock(&self.files.shared.common.state).attempts
    }

    fn running(&self) -> usize {
        lock(&self.files.shared.common.state).running.len()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.files.stop();
    }
}

fn names(common: &Common) -> Vec<String> {
    let fields = common.profile.fields.iter();
    fields.map(|field| field.path.to_string()).collect()
}

fn run_test<T>(test: impl Future<Output = T>) -> T {
    runtime().expect("a runtime").block_on(test)
}

async fn until(what: &str, is_so: impl Fn() -> bool) {
    let until = Instant::now() + PATIENCE;
    while !is_so() {
        assert!(Instant::now() < until, "waited too long for: {what}");
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

/// A test that fails must not wait for the threads that it holds.
struct OpenAtEnd(Gate);

impl Drop for OpenAtEnd {
    fn drop(&mut self) {
        self.0.open();
    }
}

/// Every sample waits at the gate, and notes whether it was stopped there.
fn gated(gate: &Gate) -> (Hooks, Arc<AtomicUsize>) {
    let (held, stopped) = (gate.clone(), Arc::new(AtomicUsize::new(0)));
    let seen = Arc::clone(&stopped);
    let hooks = Hooks {
        profile: Some(Arc::new(move |_, cancel| {
            held.wait(cancel);
            seen.fetch_add(usize::from(cancel.is_cancelled()), Ordering::SeqCst);
            Ok(Profile::default())
        })),
        ..Hooks::default()
    };
    (hooks, stopped)
}

#[test]
fn one_is_taken_once() {
    run_test(async {
        let (place, ids) = Place::with(Hooks::default(), &["a", "b"]);
        let (one, other) = tokio::join!(place.ask(&ids), place.ask(&ids));
        let one = one.expect("a profile");
        assert_eq!(names(&one), ["a", "b"]);
        assert!(Arc::ptr_eq(&one, &other.expect("a profile")));
        let kept = place.ask(&ids).await.expect("it is kept");
        assert!(Arc::ptr_eq(&one, &kept));
        assert_eq!((place.attempts(), place.running()), (1, 0));
        // The first one says which fields come first.
        assert_eq!(place.names(&[ids[1], ids[0]]).await, ["b", "a"]);
        assert_eq!(place.attempts(), 2);
    });
}

/// No key makes one, and an old one is better than none.
#[test]
fn analyze_takes_what_is_there() {
    run_test(async {
        let (place, ids) = Place::with(Hooks::default(), &["a", "b"]);
        place.own(&ids).await;
        let file = place.files.get(ids[0]).expect("it is open");
        let offered = || {
            let profile = place.files.latest_common(&file.root, &ids);
            profile.expect("a profile").fields.len()
        };
        assert_eq!((offered(), place.attempts()), (1, 0));
        place.ask(&ids).await.expect("a profile");
        assert_eq!(offered(), 2);
        pretend_bulk(&file, 7);
        assert_eq!((offered(), place.attempts(), place.running()), (2, 1, 0));
    });
}

#[test]
fn only_the_last_ones_are_kept() {
    run_test(async {
        let numbers: Vec<_> = (0..=KEPT_MAX + 1).map(|at| at.to_string()).collect();
        let numbers: Vec<_> = numbers.iter().map(|number| &**number).collect();
        let (place, ids) = Place::with(Hooks::default(), &numbers);
        for &id in &ids[1..=KEPT_MAX] {
            place.ask(&[ids[0], id]).await.expect("a profile");
        }
        // The first one is used again, so the second one goes.
        assert!(place.files.kept(&[ids[0], ids[1]]).is_some());
        let last = [ids[0], ids[KEPT_MAX + 1]];
        place.ask(&last).await.expect("a profile");
        assert!(place.files.kept(&[ids[0], ids[1]]).is_some());
        assert!(place.files.kept(&[ids[0], ids[2]]).is_none());
        assert_eq!(lock(&place.files.shared.common.state).kept.len(), KEPT_MAX);
    });
}

/// Each click on a file changes the choice, and the sample before it is of no use.
#[test]
fn it_stops_when_nobody_waits() {
    run_test(async {
        let gate = Gate::new();
        let _opened = OpenAtEnd(gate.clone());
        let (hooks, stopped) = gated(&gate);
        gate.open();
        let (place, ids) = Place::with(hooks, &["a", "b"]);
        place.own(&ids).await;
        gate.close();
        let mut one = Box::pin(place.files.common(&ids));
        let mut other = Box::pin(place.files.common(&ids));
        assert!((&mut one).now_or_never().is_none());
        assert!((&mut other).now_or_never().is_none());
        until("a sample", || gate.waiting() == 1).await;
        // Somebody still waits.
        drop(one);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!((place.running(), gate.waiting()), (1, 1));
        drop(other);
        until("the end", || place.running() == 0 && gate.waiting() == 0).await;
        assert_eq!(stopped.load(Ordering::SeqCst), 1);
        assert!(place.files.kept(&ids).is_none());
        gate.open();
        place.ask(&ids).await.expect("a new one");
    });
}

/// It is closed while the sample waits for the place of a long record in it.
#[test]
fn a_file_that_goes() {
    let runtime = runtime().expect("a runtime");
    let (place, mut ids) = runtime.block_on(async { Place::with(Hooks::default(), &["a", "c"]) });
    runtime.block_on(place.own(&ids));
    let files = place.files.clone();
    let cancel = Cancel::new();
    let room = files.passes().walk(&cancel);
    let long = "x".repeat(usize::try_from(TESTED_ALONE_ABOVE_BYTES).expect("small"));
    let alone = room.alone.lock().expect("no panic");
    let content = format!("{{\"b\":\"{long}\"}}\n");
    ids.insert(1, runtime.block_on(async { place.open("b", &content) }));
    let asked = runtime.spawn({
        let (files, ids) = (files.clone(), ids.clone());
        async move { files.common(&ids).await }
    });
    // The sample of the file itself, and the common one.
    let end = std::time::Instant::now() + PATIENCE;
    while !format!("{:?}", room.long).contains("held: 2,") {
        assert!(std::time::Instant::now() < end, "{:?}", room.long);
        std::thread::sleep(Duration::from_millis(1));
    }
    place.files.close(ids[1]).expect("it closes");
    let common = runtime.block_on(async { timeout(PATIENCE, asked).await });
    let common = common.expect("in time").expect("no panic");
    assert_eq!(names(&common.expect("a profile")), ["a", "c"]);
    assert_eq!(place.attempts(), 2);
    // Whoever still names it gets the same one.
    assert_eq!(runtime.block_on(place.names(&ids)), ["a", "c"]);
    assert_eq!(place.attempts(), 2);
    drop(alone);

    for id in [ids[0], ids[2]] {
        place.files.close(id).expect("it closes");
    }
    let failure = runtime.block_on(place.ask(&ids)).err();
    assert_eq!(failure.expect("none is open").code(), ErrorCode::NotOpen);
    runtime.block_on(async { drop(place) });
}

/// One file of many must not take the fields of all others away.
#[test]
fn a_file_that_cannot_be_read_is_left_out() {
    run_test(async {
        let (place, ids) = Place::with(Hooks::default(), &["a", "b", "c"]);
        place.own(&ids).await;
        let cut = |name: &str| {
            let file = std::fs::OpenOptions::new()
                .write(true)
                .open(place.path(name));
            let cut = file.and_then(|file| file.set_len(0));
            cut.expect("it is cut");
        };
        cut("b");
        let common = place.ask(&ids).await.expect("a profile");
        assert_eq!(names(&common), ["a", "c"]);
        assert_eq!(common.left_out, [ids[1]]);
        assert!(!is_behind(&common, &place.files.open_of(&ids)));
        assert_eq!(place.attempts(), 2);
        // Perhaps it can be read now.
        place.ask(&ids).await.expect("a profile");
        assert_eq!(place.attempts(), 4);
        cut("a");
        cut("c");
        let failure = place.ask(&ids).await.err().expect("none can be read");
        assert_eq!(failure, Failure::from(Error::Changed));
    });
}

#[test]
fn files_without_an_index_are_left_out() {
    run_test(async {
        let hooks = Hooks {
            index_failure: Some(ErrorKind::TimedOut),
            ..Hooks::default()
        };
        let (place, ids) = Place::with(hooks, &["a", "b"]);
        let failure = place.ask(&ids).await.err().expect("none has an index");
        assert_eq!(failure.code(), ErrorCode::ReadFailed);
        assert_eq!((place.attempts(), place.running()), (0, 0));
    });
}

/// After a bulk change, after growth, and when a file was read again.
#[test]
fn it_gets_old_with_its_files() {
    run_test(async {
        let (place, ids) = Place::with(Hooks::default(), &["a", "b"]);
        let first = place.ask(&ids).await.expect("a profile");
        assert!(first.answer_now().whole);
        let is_old = || is_behind(&first, &place.files.open_of(&ids));
        assert!(!is_old());

        let file = place.files.get(ids[1]).expect("it is open");
        pretend_bulk(&file, 1);
        assert!(is_old());
        pretend_bulk(&file, 0);
        assert!(!is_old());

        let grown = std::fs::OpenOptions::new()
            .append(true)
            .open(place.path("b"));
        let mut grown = grown.expect("it opens");
        grown.write_all(b"{\"c\":1}\n").expect("it is written");
        place.files.check(&file);
        let job = file.root.job();
        until("growth", || job.container().progress().records == 2).await;
        assert!(is_old() && !first.answer_now().whole);
        assert_eq!(place.names(&ids).await, ["a", "b", "c"]);
        // The old one is gone.
        assert_eq!(lock(&place.files.shared.common.state).kept.len(), 1);

        let second = place.ask(&ids).await.expect("a profile");
        let (files, id) = (place.files.clone(), ids[1]);
        let again = tokio::task::spawn_blocking(move || files.reload(id, None).map(|_| ()));
        again.await.expect("no panic").expect("it is read again");
        assert!(is_behind(&second, &place.files.open_of(&ids)));
        place.files.close(ids[0]).expect("it closes");
        assert_eq!(place.names(&ids).await, ["b", "c"]);
    });
}

/// Whoever asks behind a bulk change does not get what was begun before it.
#[test]
fn one_that_was_begun_before_is_not_enough() {
    run_test(async {
        let gate = Gate::new();
        let _opened = OpenAtEnd(gate.clone());
        let (hooks, _) = gated(&gate);
        gate.open();
        let (place, ids) = Place::with(hooks, &["a", "b"]);
        place.own(&ids).await;
        gate.close();
        let mut early = Box::pin(place.files.common(&ids));
        assert!((&mut early).now_or_never().is_none());
        until("a sample", || gate.waiting() == 1).await;
        pretend_bulk(&place.files.get(ids[1]).expect("it is open"), 1);
        let mut late = Box::pin(place.files.common(&ids));
        assert!((&mut late).now_or_never().is_none());
        assert_eq!(place.running(), 1);
        gate.open();
        for asked in [early, late] {
            let asked = timeout(PATIENCE, asked).await.expect("in time");
            asked.expect("a profile");
        }
        assert_eq!(place.attempts(), 2);
    });
}

/// Files with thousands of long names: eight choices of them would take more than a gigabyte.
#[test]
fn the_kept_ones_take_little_memory() {
    run_test(async {
        let field = |number: usize| Field {
            path: FieldPath(vec![FieldStep::Key(format!(
                "{number}{}",
                "x".repeat(3_900)
            ))]),
            presence: 1.0,
            types: vec![(SeenType::Null, 1.0)],
            values: Vec::new(),
            numbers: None,
            format: None,
        };
        // 5 MB in the profile, and as much in the answer.
        let long = Profile {
            fields: (0..1_300).map(field).collect(),
            ..Profile::default()
        };
        let hooks = Hooks {
            profile: Some(Arc::new(move |_, _| Ok(long.clone()))),
            ..Hooks::default()
        };
        let numbers: Vec<_> = (0..=KEPT_MAX).map(|at| at.to_string()).collect();
        let numbers: Vec<_> = numbers.iter().map(|number| &**number).collect();
        let (place, ids) = Place::with(hooks, &numbers);
        for &id in &ids[1..] {
            place.ask(&[ids[0], id]).await.expect("a profile");
        }
        let one = place
            .ask(&[ids[0], ids[KEPT_MAX]])
            .await
            .expect("it is kept");
        assert!(
            (10_100_000..11_500_000).contains(&one.bytes),
            "{}",
            one.bytes
        );
        let kept = lock(&place.files.shared.common.state).kept.len();
        assert_eq!(kept, KEPT_MAX_BYTES / one.bytes);
        assert!(kept < KEPT_MAX);

        // One that is larger than all may be stays alone.
        let huge = Common {
            ids: Vec::new(),
            members: Vec::new(),
            left_out: Vec::new(),
            profile: Arc::clone(&one.profile),
            answer: Arc::clone(&one.answer),
            is_small: false,
            bytes: KEPT_MAX_BYTES + 1,
        };
        let mut state = lock(&place.files.shared.common.state);
        state.keep(Arc::new(huge));
        assert_eq!(state.kept.len(), 1);
        assert!(state.kept[0].ids.is_empty());
    });
}

/// It is closed before its index is there. That is no failure, or each new request would try to
/// read it again.
#[test]
fn a_file_that_goes_before_its_index_has_not_failed() {
    run_test(async {
        let gate = Gate::new();
        let _opened = OpenAtEnd(gate.clone());
        let hooks = Hooks {
            index_gate: Some(gate.clone()),
            ..Hooks::default()
        };
        let (place, ids) = Place::with(hooks, &["a", "b"]);
        // The first one is waited for before the second one.
        let order = [ids[1], ids[0]];
        let mut asked = Box::pin(place.files.common(&order));
        assert!((&mut asked).now_or_never().is_none());
        until("the way to the index", || gate.waiting() > 0).await;
        // Long enough for the request to wait: nothing tells of that.
        tokio::time::sleep(Duration::from_millis(50)).await;
        place.files.close(ids[1]).expect("it closes");
        gate.open();
        let common = timeout(PATIENCE, asked).await.expect("in time");
        let common = common.expect("a profile");
        assert_eq!(
            (names(&common), &common.left_out[..]),
            (vec!["a".to_owned()], &[][..])
        );
    });
}

/// Another tab has got a better one while this one waited for its turn to answer.
#[test]
fn the_newest_one_is_the_answer() {
    run_test(async {
        let (place, ids) = Place::with(Hooks::default(), &["a", "b"]);
        let old = place.ask(&ids).await.expect("a profile");
        let telling = Arc::clone(&place.files.shared.common.telling);
        let told = telling.lock_owned().await;
        let tab = place.files.hub().add_tab().expect("it runs");
        let call = tab.begin(1, Stops::AtOnce).expect("there is room");
        let mut answered = Box::pin(place.files.answer_common(&tab, &call, &ids));
        // It has the old one, and waits.
        assert!((&mut answered).now_or_never().is_none());
        let mut answer = ProfileGetAnswer::clone(&old.answer);
        answer.sampled = 77;
        let newer = Common {
            ids: ids.clone(),
            members: Vec::new(),
            left_out: Vec::new(),
            profile: Arc::clone(&old.profile),
            answer: Arc::new(answer),
            is_small: false,
            bytes: 0,
        };
        lock(&place.files.shared.common.state).keep(Arc::new(newer));
        drop(told);
        timeout(PATIENCE, answered)
            .await
            .expect("in time")
            .expect("an answer");
        let text = timeout(PATIENCE, tab.next()).await.expect("in time");
        let message: serde_json::Value =
            serde_json::from_str(&text.expect("the tab is open")).expect("JSON");
        assert_eq!(
            (&message["re"], &message["sampled"]),
            (&1.into(), &77.into())
        );
    });
}

/// Somebody asks just when the last one has gone. The sample goes on for them.
#[test]
fn who_comes_at_the_last_moment_gets_an_answer() {
    run_test(async {
        let (place, ids) = Place::with(Hooks::default(), &["a", "b"]);
        let (sender, first) = watch::channel(None);
        let news = Arc::new(sender);
        let late = {
            let mut state = lock(&place.files.shared.common.state);
            state.running.push(Running {
                ids: ids.clone(),
                news: Arc::clone(&news),
            });
            drop(first);
            place.files.shared.runtime.spawn(run(
                place.files.clone(),
                ids.clone(),
                Arc::clone(&news),
            ));
            // By then it has seen that nobody waits, and stands before this lock. If it has not,
            // this test proves nothing, and passes.
            std::thread::sleep(Duration::from_millis(100));
            news.subscribe()
        };
        let mut late = late;
        let taken = timeout(PATIENCE, late.wait_for(Option::is_some)).await;
        let taken = taken.expect("in time").expect("it goes on").clone();
        let common = taken.expect("a result").expect("a profile");
        assert_eq!(names(&common), ["a", "b"]);
    });
}
