//! What no page can bring about.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::overlay::changes::{NewChange, Step};

use super::super::pending::STEP_PAUSE;
use super::super::{File, Files};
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
