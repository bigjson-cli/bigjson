//! The change in `vendor/notify`: macOS refuses to watch a folder when no file handle is free, and
//! that must not end the program.
#![cfg(target_os = "macos")]

use std::fs::{self, File};
use std::path::Path;
use std::process::{Command, abort};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use notify::event::EventKindMask;
use notify::{Config, ErrorKind, Event, RecommendedWatcher, RecursiveMode, Watcher};

const INNER: &str = "BIGJSON_TEST_WITHOUT_HANDLES";
const PATIENCE: Duration = Duration::from_secs(20);

type Notices = Receiver<notify::Result<Event>>;

/// As `files/watch.rs` makes it.
fn watcher() -> (RecommendedWatcher, Notices) {
    let (tell, told) = channel();
    let config = Config::default().with_event_kinds(EventKindMask::CORE);
    let watcher = RecommendedWatcher::new(tell, config).expect("a watcher");
    (watcher, told)
}

fn watch(watcher: &mut RecommendedWatcher, folder: &Path) -> notify::Result<()> {
    watcher.watch(folder, RecursiveMode::NonRecursive)
}

/// Takes all handles that are left, but for so many.
fn take_handles(held: &mut Vec<File>, left: usize) {
    while let Ok(file) = File::open("/dev/null") {
        held.push(file);
    }
    held.truncate(held.len().saturating_sub(left));
}

/// Runs in a process of its own: a crash ends it, and the limit is for all of its threads.
#[test]
fn a_watcher_without_handles_does_not_crash() {
    if std::env::var_os(INNER).is_some() {
        without_handles();
        return;
    }
    let mut inner = Command::new("sh");
    inner.args(["-c", "ulimit -n 128 && exec \"$0\" \"$@\""]);
    inner.arg(std::env::current_exe().expect("this program"));
    inner.args(["--exact", "a_watcher_without_handles_does_not_crash"]);
    inner.args(["--nocapture", "--test-threads", "1"]);
    // Freed memory is written over, so whoever uses it once more fails at once.
    inner.env(INNER, "1").env("MallocScribble", "1");
    let ended = inner.output().expect("it starts");
    let out = String::from_utf8_lossy(&ended.stdout);
    let errors = String::from_utf8_lossy(&ended.stderr);
    println!("{out}{errors}");
    assert!(ended.status.success(), "{}\n{out}{errors}", ended.status);
    assert!(out.contains("calls were refused"), "it did not run: {out}");
}

fn without_handles() {
    std::thread::spawn(|| {
        std::thread::sleep(3 * PATIENCE);
        eprintln!("a call does not come back");
        abort();
    });
    let place = tempfile::tempdir().expect("a temporary folder");
    let (one, other) = (place.path().join("one"), place.path().join("other"));
    fs::create_dir(&one).expect("a folder");
    fs::create_dir(&other).expect("a folder");
    let (mut lasting, told) = watcher();
    watch(&mut lasting, &one).expect("there are handles");
    // Each is new: one that watches already gives its handles back before it takes new ones.
    let mut fresh: Vec<_> = (0..20).map(|_| watcher()).collect();

    let mut held = Vec::new();
    let mut refused = 0;
    let mut refused_by_system = 0;
    for (number, (watcher, _told)) in fresh.iter_mut().enumerate() {
        // It can also fail after it has got the first ones.
        let left = number % 4;
        take_handles(&mut held, left);
        let begun = watch(watcher, &other);
        refused += usize::from(begun.is_err());
        // `notify` has a limit of its own, too, and says `MaxFilesWatch` then.
        let is_by_system =
            matches!(&begun, Err(error) if matches!(error.kind, ErrorKind::WatchStartFailed));
        refused_by_system += usize::from(left == 0 && is_by_system);
        println!("{left} handles left: {begun:?}");
    }
    take_handles(&mut held, 0);
    println!(
        "One that watches already: {:?}",
        watch(&mut lasting, &other)
    );
    println!("{refused} of 20 calls were refused");
    assert!(
        refused_by_system > 0,
        "the system refused no call without a handle, so this shows nothing"
    );

    // Both folders are watched when there are handles again, whatever was refused before.
    drop((held, fresh));
    watch(&mut lasting, &other).expect("there are handles again");
    for folder in [&one, &other] {
        fs::write(folder.join("new.json"), "[1]").expect("it is written");
        // The system names the temporary folder in another way.
        let name = Path::new(folder.file_name().expect("a name")).join("new.json");
        let is_about = |notice: &Event| notice.paths.iter().any(|path| path.ends_with(&name));
        let until = Instant::now() + PATIENCE;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let notice = told.recv_timeout(left).expect("a notice in time");
            if notice.is_ok_and(|notice| is_about(&notice)) {
                break;
            }
        }
    }
}
