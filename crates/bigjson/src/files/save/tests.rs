//! What no page can bring about.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::overlay::changes::{NewChange, Step};

use super::super::pending::{STEP_PAUSE, hold_steps};
use super::super::{File, Files, lock};
use super::Late;
use crate::browse::Access;
use crate::failure::Failure;
use crate::folders::Folders;
use crate::server::testing::{Hooks, runtime};
use crate::server::work::Work;

fn files_in(folder: &Path, hooks: Hooks) -> Files {
    let folders = Folders::under(&folder.join("data"), folder);
    let access = Access::new(&[], &folders).expect("no roots");
    let hooks = Hooks {
        no_watcher: true,
        save_is_tried: Some(true),
        ..hooks
    };
    Files::new(folders, access, false, Work::new(), hooks)
}

fn change_first(files: &Files, file: &Arc<File>, text: &str) {
    let change = NewChange::Replace { text: text.into() };
    let step = |file: &Arc<File>| {
        Ok(Step::Add {
            at: File::place(&file.root),
            record: Some("0".parse().map_err(|_| Failure::not_yet())?),
            change,
        })
    };
    let made = files.change(file.id(), step, |_| (), &Cancel::new());
    made.expect("a change");
}

/// The answer is written when the new file is there already.
#[test]
fn a_panic_in_the_answer() {
    let folder = tempfile::tempdir().expect("a folder");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let files = files_in(folder.path(), Hooks::default());
    let path = folder.path().join("a.jsonl");
    std::fs::write(&path, "1\n").expect("it is written");
    let file = files.open(&path, None).expect("it opens");
    let tab = files.hub().add_tab().expect("it runs");
    tab.is_greeted.store(true, Ordering::Release);
    change_first(&files, &file, "2");
    let never = Cancel::new();
    let answer = |_: Result<&super::Saved, &Failure>| panic!("a panic that the test wants");
    files.save_file(file.id(), false, || (), answer, &never);
    assert_eq!(std::fs::read(&path).expect("a file"), b"2\n");
    let now = files.get(file.id()).expect("it is open");
    assert_eq!((now.pending_now().count, now.is_saving()), (0, false));
    let told = async {
        loop {
            let text = tab.next().await.expect("the tab is open");
            if text.contains("save.progress") && text.contains("\"done\":true") {
                return text;
            }
        }
    };
    let told =
        runtime.block_on(async { tokio::time::timeout(Duration::from_secs(20), told).await });
    let told = told.expect("the tabs wait for the end");
    assert!(!told.contains("failed"), "{told}");
    // The next one goes through.
    change_first(&files, &now, "3");
    let mut is_saved = false;
    files.save_file(
        file.id(),
        false,
        || (),
        |ended| is_saved = ended.is_ok(),
        &never,
    );
    assert!(is_saved);
    files.stop();
}

/// Whoever wants to change the session waits for a save that hangs, and nobody waits for him.
#[test]
fn a_change_of_the_session_stands_in_no_line() {
    let folder = tempfile::tempdir().expect("a folder");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let files = files_in(folder.path(), Hooks::default());
    std::thread::scope(|scope| {
        let held = files.in_one_step();
        let waits = scope.spawn(|| drop(files.alone()));
        let until = std::time::Instant::now() + 50 * STEP_PAUSE;
        while std::time::Instant::now() < until {
            let other = scope.spawn(|| drop(files.in_one_step()));
            let begun = std::time::Instant::now();
            while !other.is_finished() {
                assert!(
                    begun.elapsed() < Duration::from_secs(20),
                    "it stands in line"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(!waits.is_finished());
        }
        drop(held);
    });
    files.stop();
}

/// The save has found the file, and waits for its steps, when another state takes its place.
#[test]
fn a_save_of_a_state_that_is_gone() {
    let folder = tempfile::tempdir().expect("a folder");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let files = files_in(folder.path(), Hooks::default());
    let path = folder.path().join("a.jsonl");
    std::fs::write(&path, "1\n").expect("it is written");
    let old = files.open(&path, None).expect("it opens");
    change_first(&files, &old, "2");
    let new = files.read_again(old.id(), None, &Cancel::new());
    let new = new.expect("it is read").file;
    std::thread::scope(|scope| {
        let steps = hold_steps(&old);
        let save = scope.spawn(|| {
            let mut ended = None;
            let answer = |end: Result<&super::Saved, &Failure>| {
                ended = Some(end.map(|_| ()).map_err(|failure| failure.code()));
            };
            files.save_file(old.id(), false, || (), answer, &Cancel::new());
            ended
        });
        // Either it waits by now, or it finds the new state at once.
        std::thread::sleep(20 * STEP_PAUSE);
        new.goes_on_after(&old);
        drop(
            files
                .hub()
                .replace_file(Arc::clone(&new))
                .expect("it is open"),
        );
        drop(steps);
        let ended = save.join().expect("no panic");
        // Nothing is pending in the state that everybody sees.
        assert_eq!(ended, Some(Ok(())));
    });
    assert_eq!(std::fs::read(&path).expect("a file"), b"1\n");
    files.stop();
}

/// The look after a while and the one before the end of a file can find the same line.
#[test]
fn a_late_write_is_told_once() {
    let folder = tempfile::tempdir().expect("a folder");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let files = files_in(folder.path(), Hooks::default());
    let path = folder.path().join("a.jsonl");
    std::fs::write(&path, "1\n").expect("it is written");
    let file = files.open(&path, None).expect("it opens");
    let tab = files.hub().add_tab().expect("it runs");
    tab.is_greeted.store(true, Ordering::Release);
    let source = Arc::clone(&lock(&file.disk).source);
    let late = Late::of(&file, &source, None, None).expect("it can be looked at");
    let late = files.note_late(late);
    assert!(files.was_just_saved(file.id()));
    let looks = [Arc::clone(&late), late];
    {
        let hub = files.hub();
        looks
            .chunks(1)
            .for_each(|look| Files::tell_late(&hub, look));
        hub.tell_files();
    }
    assert!(!files.was_just_saved(file.id()));
    let told = async {
        let mut told = 0;
        loop {
            let text = tab.next().await.expect("the tab is open");
            told += usize::from(text.contains("save.late"));
            if text.contains("files.updated") && told > 0 {
                return told;
            }
        }
    };
    let told =
        runtime.block_on(async { tokio::time::timeout(Duration::from_secs(20), told).await });
    assert_eq!(told.expect("the tab hears of it"), 1);
    files.stop();
}

/// Files are closed on a thread that all requests share. It does not wait for the disk.
#[test]
fn the_shared_thread_does_not_close_a_file_that_was_just_saved() {
    let folder = tempfile::tempdir().expect("a folder");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let files = files_in(folder.path(), Hooks::default());
    let path = folder.path().join("a.jsonl");
    std::fs::write(&path, "1\n").expect("it is written");
    let file = files.open(&path, None).expect("it opens");
    let source = Arc::clone(&lock(&file.disk).source);
    let late = Late::of(&file, &source, None, None).expect("it can be looked at");
    let late = files.note_late(late);
    let close = || {
        let gone = files.try_to_take_out(file.id(), None, || ());
        gone.expect("it is open").map(|gone| files.closed(gone))
    };
    assert!(close().is_none(), "it has waited for the disk");
    assert!(files.get(file.id()).is_ok());
    // Somebody has looked.
    drop(late);
    assert!(close().is_some());
    assert!(files.get(file.id()).is_err());
    files.stop();
}

/// A path that a save gives a new file belongs to nobody else.
#[test]
fn a_path_is_taken_once() {
    let folder = tempfile::tempdir().expect("a folder");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let files = files_in(folder.path(), Hooks::default());
    let [a, b] = ["a.jsonl", "b.jsonl"].map(|name| {
        let path = folder.path().join(name);
        std::fs::write(&path, "1\n").expect("it is written");
        files.open(&path, None).expect("it opens")
    });
    let new = folder.path().join("c.jsonl");
    let mut hub = files.hub();
    // One that is open, but for the file itself.
    assert!(hub.take_path(b.path(), a.id()).is_none());
    assert!(hub.take_path(a.path(), a.id()).is_some());
    hub.give_path_back(a.id());
    let first = hub.take_path(&new, a.id()).expect("it is free");
    assert!(hub.take_path(&new, b.id()).is_none());
    // Only who has it gives it back.
    hub.give_path_back(b.id());
    assert!(hub.is_taken(&new));
    hub.give_path_back(a.id());
    // The same path for the same file, before the first save has let go.
    let second = hub.take_path(&new, a.id()).expect("it is free");
    hub.let_go_of(first);
    assert!(hub.is_taken(&new));
    hub.let_go_of(second);
    assert!(hub.take_path(&new, b.id()).is_some());
    drop(hub);
    files.stop();
}

/// Each folder of bigjson, wherever the system wants it.
#[test]
fn no_folder_of_ours_is_for_the_user() {
    let folder = tempfile::tempdir().expect("a folder");
    let root = std::fs::canonicalize(folder.path()).expect("it is there");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let folders = Folders {
        index: root.join("cache/index"),
        copies: root.join("other cache/copies"),
        config: root.join("config"),
        data: root.join("data"),
        sessions: root.join("my sessions"),
        ..Folders::under(&root, &root)
    };
    let own = [
        folders.index.clone(),
        folders.copies.clone(),
        folders.downloads(),
        folders.config.clone(),
        folders.data.clone(),
        folders.sessions.clone(),
    ];
    let access = Access::new(&[], &folders).expect("no roots");
    let files = Files::new(folders, access, false, Work::new(), Hooks::default());
    for own in own {
        assert!(files.is_in_own_folder(&own.join("a.jsonl")), "{own:?}");
        let beside = own.with_extension("b").join("a.jsonl");
        assert!(!files.is_in_own_folder(&beside), "{beside:?}");
    }
    files.stop();
}
