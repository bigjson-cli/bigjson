//! One bigjson at a time.

use std::fs::TryLockError;
use std::io::{self, BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;

use super::*;

/// For the test program when it is started again: the folder of a [`Place`].
const OTHER: &str = "BIGJSON_TEST_OTHER_PROGRAM";

/// The state of a session in the list.
fn listed(sessions: &SavedSessions, id: &SessionId) -> SessionState {
    let list = sessions.list().expect("a list");
    let entry = list.into_iter().find(|entry| entry.info.id == *id);
    entry.expect("it is listed").info.state
}

#[test]
fn listing_does_not_refuse_an_opener() {
    let place = Place::new();
    let made = make(&place.of_user(), "a", State::default());
    // The one that lists is slow, so that the opener meets it.
    let mut settings = place.settings.clone();
    settings.try_lock = Arc::new(|file, share| {
        let locked = lock::try_lock(file, share);
        thread::sleep(Duration::from_micros(500));
        locked
    });
    let listing = place.with(None, settings);
    let met = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&met);
    let mut settings = place.settings.clone();
    settings.try_lock = Arc::new(move |file, share| {
        lock::try_lock(file, share).inspect_err(|_| {
            count.fetch_add(1, Ordering::Relaxed);
        })
    });
    let sessions = place.with(None, settings);
    thread::scope(|scope| {
        let lists = scope.spawn(|| {
            for _ in 0..1_000 {
                // While it is open, the list says so; it is never a failure.
                assert_eq!(listing.list().map(|list| list.len()), Ok(1));
            }
        });
        let mut opened = 0;
        // Also when it has failed.
        while !lists.is_finished() || opened == 0 {
            let locked = sessions.open(&made);
            assert_eq!(code(locked), None, "after {opened} times");
            opened += 1;
        }
    });
    assert!(met.load(Ordering::Relaxed) > 0, "they never met");
}

/// Between the first look at a session and its lock, whoever had it wrote it.
#[test]
fn what_is_opened_is_read_under_the_lock() {
    let place = Place::new();
    let sessions = place.of_user();
    let made = make(&sessions, "a", State::default());
    let before = Mutex::new(Some(open(&sessions, &made)));
    let mut settings = place.settings.clone();
    settings.try_lock = Arc::new(move |file, share| {
        if let Some(before) = before.lock().expect("no panic").take() {
            before.change(|state| state.history.push(filter("last", false)));
        }
        lock::try_lock(file, share)
    });
    let locked = open(&place.with(None, settings), &made);
    assert_eq!(locked.state().history, [filter("last", false)]);
}

#[test]
fn a_session_is_open_once() {
    let place = Place::new();
    let (sessions, others) = (place.of_user(), place.of_user());
    let made = make(&sessions, "a b", State::default());
    assert_eq!(listed(&others, &made), SessionState::Free);
    let locked = open(&sessions, &made);
    assert!(locked.has_lock());
    for (sessions, state) in [
        (&others, SessionState::Elsewhere),
        (&sessions, SessionState::Open),
    ] {
        let failure = sessions.open(&made).err().expect("it is open");
        assert_eq!(failure.code, ErrorCode::SessionBusy);
        assert_eq!(
            failure.message,
            "The session a b is open in another bigjson."
        );
        assert_eq!(listed(sessions, &made), state);
    }
    // What the other one may not do with it.
    let busy = Some(ErrorCode::SessionBusy);
    assert_eq!(code(others.rename(&made, "b")), busy);
    assert_eq!(code(others.duplicate(&made, "b")), busy);
    assert_eq!(code(others.delete(&made)), busy);
    drop(locked);
    assert_eq!(listed(&others, &made), SessionState::Free);

    let program = Program::start(&place, &made);
    assert_eq!(code(sessions.open(&made)), busy);
    assert_eq!(listed(&sessions, &made), SessionState::Elsewhere);
    program.end();
    assert_eq!(code(sessions.open(&made)), None);
}

#[test]
fn a_dead_program_holds_no_lock() {
    let place = Place::new();
    let sessions = place.of_user();
    let made = make(&sessions, "a", State::default());
    let mut program = Program::start(&place, &made);
    assert_eq!(code(sessions.open(&made)), Some(ErrorCode::SessionBusy));
    program.child.kill().expect("it runs");
    program.child.wait().expect("it ends");
    assert_eq!(code(sessions.open(&made)), None);
}

/// This test program again, with a session open.
struct Program {
    child: Child,
}

impl Program {
    /// Returns when the session is open there.
    fn start(place: &Place, id: &SessionId) -> Self {
        let mut child = Command::new(std::env::current_exe().expect("this program"))
            .args([
                "saved_sessions::tests::locks::another_program",
                "--exact",
                "--nocapture",
            ])
            .env(OTHER, &place.root)
            .env("BIGJSON_TEST_SESSION", &id.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("it starts");
        let out = child.stdout.take().expect("its output");
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            let mut lines = BufReader::new(out).lines().map_while(Result::ok);
            let is_open = lines.any(|line| line.ends_with("the session is open"));
            let _ = sender.send(is_open);
            // Its last words must find a reader.
            lines.for_each(drop);
        });
        let program = Self { child };
        let is_open = lines.recv_timeout(PATIENCE);
        assert_eq!(is_open, Ok(true), "the other program opens the session");
        program
    }

    /// Ends it as a user does.
    fn end(mut self) {
        let mut input = self.child.stdin.take().expect("its input");
        writeln!(input, "end").expect("it reads");
        let status = self.child.wait().expect("it ends");
        assert!(status.success());
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// No test by itself: what [`Program`] runs.
#[test]
fn another_program() {
    let Some(root) = std::env::var_os(OTHER) else {
        return;
    };
    let folders = Folders::under(&Path::new(&root).join("data"), Path::new(&root));
    let sessions = SavedSessions::new(&folders, None).expect("the folder");
    let made = std::env::var("BIGJSON_TEST_SESSION").expect("a session");
    let locked = open(&sessions, &id(&made));
    println!("the session is open");
    // It ends with this program's input, so also when the test fails.
    let _ = io::stdin().read_line(&mut String::new());
    drop(locked);
}

#[test]
fn without_locks_it_works() {
    let mut place = Place::new();
    place.settings.try_lock = Arc::new(|_, _| {
        let error = io::Error::from(io::ErrorKind::Unsupported);
        Err(TryLockError::Error(error))
    });
    let sessions = place.of_user();
    let made = make(&sessions, "a", State::default());
    let log = Log::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .finish();
    let locked = tracing::subscriber::with_default(subscriber, || open(&sessions, &made));
    let text = log.text();
    assert!(text.contains("WARN"), "{text}");
    assert!(text.contains("no locks"), "{text}");
    assert!(!locked.has_lock());
    // In one program it is still open only once.
    assert_eq!(code(sessions.open(&made)), Some(ErrorCode::SessionBusy));
    locked.change(|state| state.history.push(filter("a", false)));
    assert_eq!(locked.write(), Ok(()));
    drop(locked);
    assert_eq!(listed(&sessions, &made), SessionState::Free);
    assert_eq!(sessions.rename(&made, "b"), Ok(()));
    assert_eq!(sessions.delete(&made), Ok(()));
}

/// What was logged.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Log {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().expect("no panic").clone()).expect("text")
    }
}

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("no panic").write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
