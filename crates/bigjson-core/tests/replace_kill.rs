//! What a save leaves when its program is killed at any step, and what the next one does with
//! it. The program that is killed is this test, started once more.

use std::fs;
#[cfg(unix)]
use std::fs::OpenOptions;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::Record;
use bigjson_core::error::Error;
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::FileKind;
use bigjson_core::limits::MIB;
use bigjson_core::overlay::{Edit, Edits, Splice};
use bigjson_core::record::RecordNumber;
use bigjson_core::save::{
    Matching, NewContent, SaveHow, SaveStep, SaveWatch, Unwatched, Written, export, save,
};
use bigjson_core::source::SourceFile;
use bigjson_core::span::Span;
use tempfile::TempDir;

/// Tells the test that it is the child, and what to do.
const TASK: &str = "BIGJSON_TEST_SAVE_AS_CHILD";
/// The file that the child saves.
const FILE: &str = "BIGJSON_TEST_SAVE_FILE";
/// How long a child may take for anything.
const PATIENCE: Duration = Duration::from_secs(60);

struct One(Option<Edit>);

impl Edits for One {
    fn next(&mut self, _cancel: &Cancel) -> Result<Option<Edit>, Error> {
        Ok(self.0.take())
    }
}

/// The first byte becomes another one.
fn change(path: &Path, watch: &dyn SaveWatch) -> Result<Written, Error> {
    let source = SourceFile::open(path)?;
    let edit = Edit {
        splice: Splice {
            span: Span::new(0, 1),
            text: b"2"[..].into(),
        },
        seen: None,
        records: Vec::new(),
    };
    let new = NewContent {
        source: &source,
        kind: FileKind::Jsonl,
        edits: Box::new(One(Some(edit))),
        size: source.identity().size,
        may_grow: false,
        wanted: &[],
    };
    let how = SaveHow {
        progress: &mut |_, _| (),
        last_moment: &mut || Ok(()),
        watch,
        cancel: &Cancel::new(),
    };
    save(path, new, how)
}

fn old_content() -> Vec<u8> {
    b"1234567\n".repeat(400_000)
}

fn new_content() -> Vec<u8> {
    let mut new = old_content();
    new[0] = b'2';
    new
}

fn some_folder() -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().expect("a folder");
    let root = fs::canonicalize(folder.path()).expect("it is there");
    let path = root.join("a.jsonl");
    fs::write(&path, old_content()).expect("it is written");
    (folder, path)
}

fn names(folder: &TempDir) -> Vec<String> {
    let entries = fs::read_dir(folder.path()).expect("the folder");
    let names = entries.map(|entry| entry.expect("an entry").file_name());
    let mut names: Vec<String> = names
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn is_temporary(name: &str) -> bool {
    name.starts_with(".a.jsonl.bigjson-") && name.ends_with(".tmp")
}

/// Ends this process, or waits, before the step with a number.
struct ActsBefore {
    at: usize,
    told: AtomicUsize,
    waits: bool,
}

impl SaveWatch for ActsBefore {
    fn before(&self, _step: SaveStep) -> io::Result<()> {
        if self.told.fetch_add(1, Ordering::Relaxed) == self.at {
            if !self.waits {
                std::process::abort();
            }
            wait_for_the_parent();
        }
        Ok(())
    }
}

/// Says that this child is there, and goes on when the test says so or has ended.
fn wait_for_the_parent() {
    println!("\nwaiting");
    let _ = io::stdin().read(&mut [0]);
}

/// Waits before it gives its records.
struct Slow(Option<Vec<Record>>);

impl Matching for Slow {
    fn next(&mut self, _cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        if self.0.is_some() {
            wait_for_the_parent();
        }
        Ok(self.0.take())
    }
}

/// What the child does. In the test itself, nothing.
#[test]
fn as_child() {
    let (Ok(task), Some(path)) = (std::env::var(TASK), std::env::var_os(FILE)) else {
        return;
    };
    let path = PathBuf::from(path);
    if task == "export" {
        let lines = Lines::new(std::sync::Arc::new(b"1\n".to_vec()), 0, None);
        let record = Record {
            start: 0,
            number: RecordNumber::Exact(1),
            key: None,
            text_start: 0,
            text_end: Some(1),
        };
        let mut matches = Slow(Some(vec![record]));
        let cancel = Cancel::new();
        let done = export(&lines, &mut matches, FileKind::Jsonl, &path, true, &cancel);
        assert_eq!(done.expect("it is written").records, 1);
        return;
    }
    let (word, at) = task.split_once(' ').expect("two words");
    let watch = ActsBefore {
        at: at.parse().expect("a number"),
        told: AtomicUsize::new(0),
        waits: word == "wait",
    };
    change(&path, &watch).expect("it is saved");
}

/// A child, which is killed when the test ends.
struct Started(Child);

impl Started {
    fn new(task: &str, path: &Path) -> Self {
        let child = Command::new(std::env::current_exe().expect("this program"))
            .args(["--exact", "as_child", "--nocapture"])
            .env(TASK, task)
            .env(FILE, path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        Self(child.expect("it starts"))
    }

    /// Returns when the child waits.
    fn wait_until_it_waits(&mut self) {
        let output = self.0.stdout.take().expect("a pipe");
        let (told, is_told) = mpsc::channel();
        std::thread::spawn(move || {
            let mut lines = BufReader::new(output).lines();
            let waits = lines.any(|line| line.is_ok_and(|line| line == "waiting"));
            let _ = told.send(waits);
            // Goes on to read, so that the child can go on to write.
            lines.for_each(drop);
        });
        let waits = is_told.recv_timeout(PATIENCE);
        assert_eq!(waits, Ok(true), "the child does not wait");
    }

    fn go_on(&mut self) {
        let input = self.0.stdin.as_mut().expect("a pipe");
        input.write_all(b"\n").expect("the child is there");
    }

    /// Whether it ended well.
    fn end(&mut self) -> bool {
        for _ in 0..PATIENCE.as_millis() / 5 {
            if let Some(status) = self.0.try_wait().expect("it is ours") {
                return status.success();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the child does not end");
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The steps of a save of the file, as they come.
fn all_steps() -> Vec<SaveStep> {
    struct Listed(Mutex<Vec<SaveStep>>);
    impl SaveWatch for Listed {
        fn before(&self, step: SaveStep) -> io::Result<()> {
            self.0.lock().expect("no panic").push(step);
            Ok(())
        }
    }
    let (_folder, path) = some_folder();
    let listed = Listed(Mutex::new(Vec::new()));
    change(&path, &listed).expect("it is saved");
    listed.0.into_inner().expect("no panic")
}

fn killed_at(at: usize, path: &Path) {
    let mut child = Started::new(&format!("abort {at}"), path);
    assert!(!child.end(), "it was not killed at step {at}");
}

#[test]
fn a_kill_at_any_step_leaves_the_old_or_the_new_file() {
    let steps = all_steps();
    let writes = steps
        .iter()
        .filter(|step| matches!(step, SaveStep::Write(_)));
    assert!(writes.count() > 2);
    let (old, new) = (old_content(), new_content());
    for (at, step) in steps.into_iter().enumerate() {
        let (folder, path) = some_folder();
        killed_at(at, &path);
        let is_new = matches!(step, SaveStep::SyncFolder | SaveStep::LookBack);
        let content = fs::read(&path).expect("there is a file");
        assert!(content == if is_new { &new[..] } else { &old }, "{step:?}");
        let left = names(&folder);
        let has_temporary = !is_new
            && !matches!(
                step,
                SaveStep::Compare
                    | SaveStep::Allow
                    | SaveStep::Clear
                    | SaveStep::Room
                    | SaveStep::Create
            );
        assert_eq!(left.len(), 1 + usize::from(has_temporary), "{step:?}");
        assert!(
            left.iter()
                .filter(|name| **name != "a.jsonl")
                .all(|name| is_temporary(name))
        );
        if let (true, SaveStep::Write(bytes)) = (has_temporary, step) {
            let half = fs::metadata(path.with_file_name(&left[0])).expect("a file");
            assert_eq!(half.len(), bytes);
        }

        // `the_next_save_clears_up`
        change(&path, &Unwatched).expect("the next one goes through");
        assert_eq!(names(&folder), ["a.jsonl"], "{step:?}");
        assert!(fs::read(&path).expect("a file") == new, "{step:?}");
    }
}

/// Room for one more copy of the file, less what lies in the folder beside it.
struct RoomForOne {
    folder: PathBuf,
    size: u64,
}

impl SaveWatch for RoomForOne {
    fn before(&self, _step: SaveStep) -> io::Result<()> {
        Ok(())
    }

    fn free_space(&self) -> Option<u64> {
        let entries = fs::read_dir(&self.folder).expect("the folder");
        let sizes = entries.map(|entry| {
            let facts = entry.expect("an entry").metadata();
            facts.expect("a file").len()
        });
        Some(2 * self.size - sizes.sum::<u64>())
    }
}

#[test]
fn a_leftover_does_not_block_a_save() {
    let (folder, path) = some_folder();
    let steps = all_steps();
    let rename = steps.iter().position(|step| *step == SaveStep::Rename);
    killed_at(rename.expect("it is renamed"), &path);
    let left = names(&folder);
    assert_eq!(left.len(), 2);
    let size = fs::metadata(&path).expect("a file").len();
    let leftover = fs::metadata(path.with_file_name(&left[0])).expect("a file");
    assert_eq!(leftover.len(), size);
    let room = RoomForOne {
        folder: folder.path().to_owned(),
        size,
    };
    assert_eq!(room.free_space(), Some(0));
    change(&path, &room).expect("there is room again");
    assert_eq!(names(&folder), ["a.jsonl"]);
}

#[test]
fn a_running_export_keeps_its_file() {
    let (folder, path) = some_folder();
    let mut child = Started::new("export", &path);
    child.wait_until_it_waits();
    assert_eq!(names(&folder).len(), 2);
    change(&path, &Unwatched).expect("it is saved");
    assert_eq!(names(&folder).len(), 2, "the export has lost its file");
    child.go_on();
    assert!(child.end(), "the export has failed");
    assert_eq!(fs::read(&path).expect("a file"), b"1\n");
    assert_eq!(names(&folder), ["a.jsonl"]);
}

#[test]
fn a_temporary_file_in_use_stays() {
    let (folder, path) = some_folder();
    // Another file, whose name is the same as far as temporary names go.
    let same = "n".repeat(100);
    let [one, other] = ["1", "2"].map(|end| {
        let path = path.with_file_name(format!("{same}{end}"));
        fs::write(&path, old_content()).expect("it is written");
        path
    });
    let steps = all_steps();
    let at = steps
        .iter()
        .position(|step| matches!(step, SaveStep::Write(bytes) if *bytes >= MIB));
    let mut child = Started::new(&format!("wait {}", at.expect("it writes")), &one);
    child.wait_until_it_waits();
    let before = names(&folder);
    assert_eq!(before.len(), 4);
    change(&other, &Unwatched).expect("it is saved");
    assert_eq!(names(&folder), before);
    child.go_on();
    assert!(child.end(), "the first save has failed");
    for path in [one, other] {
        assert!(fs::read(path).expect("a file") == new_content());
    }
    assert_eq!(names(&folder).len(), 3);
}

#[test]
fn only_our_leftovers_go() {
    let (folder, path) = some_folder();
    let stay = [
        ".a.jsonl.bigjson-1.tmp",
        ".a.jsonl.bigjson-0123456789abcdef.tmp.bak",
        ".a.jsonl.bigjson-ABCDEFABCDEFABCD.tmp",
        ".a.jsonl.bigjson-0123456789abcdeg.tmp",
        ".b.jsonl.bigjson-0123456789abcdef.tmp",
        "a.jsonl.bigjson-0123456789abcdef.tmp",
    ];
    for name in stay {
        fs::write(path.with_file_name(name), name).expect("it is written");
    }
    let inner = path.with_file_name(".a.jsonl.bigjson-00000000000000aa.tmp");
    fs::create_dir(&inner).expect("a folder");
    #[cfg(unix)]
    {
        let elsewhere = path.with_file_name("elsewhere");
        fs::write(&elsewhere, "theirs").expect("it is written");
        let link = path.with_file_name(".a.jsonl.bigjson-00000000000000bb.tmp");
        std::os::unix::fs::symlink(&elsewhere, link).expect("a link");
    }
    let before = names(&folder);
    let ours = path.with_file_name(".a.jsonl.bigjson-0123456789abcdef.tmp");
    fs::write(&ours, "ours").expect("it is written");
    change(&path, &Unwatched).expect("it is saved");
    assert_eq!(names(&folder), before);
    #[cfg(unix)]
    assert_eq!(
        fs::read(path.with_file_name("elsewhere")).expect("a file"),
        b"theirs"
    );
}

/// An export that replaces nothing gives its file the name first and takes the temporary one
/// away then. A kill between the two leaves both.
#[cfg(unix)]
#[test]
fn a_second_name_of_a_crash_goes() {
    let two_names = || {
        let (folder, path) = some_folder();
        let ours = path.with_file_name(".a.jsonl.bigjson-0123456789abcdef.tmp");
        fs::hard_link(&path, &ours).expect("a second name");
        (folder, path, ours)
    };
    let (folder, path, _) = two_names();
    change(&path, &Unwatched).expect("it is saved");
    assert_eq!(names(&folder), ["a.jsonl"]);

    // As long as its writer is there it stays, and goes later. It is no reason to refuse.
    let (folder, path, ours) = two_names();
    let holder = OpenOptions::new().write(true).open(&ours).expect("a file");
    holder.lock().expect("a lock");
    change(&path, &Unwatched).expect("it is saved");
    assert_eq!(names(&folder).len(), 2);
    assert!(fs::read(&ours).expect("a file") == old_content());
    // Not only closed: a child that another test starts has a copy of the file for an instant,
    // and with it the lock.
    holder.unlock().expect("no lock");
    drop(holder);
    change(&path, &Unwatched).expect("it is saved");
    assert_eq!(names(&folder), ["a.jsonl"]);

    // A third name is somebody else's.
    let (folder, path, _) = two_names();
    fs::hard_link(&path, path.with_file_name("theirs")).expect("a third name");
    let refused = change(&path, &Unwatched).map(drop);
    let error = refused.expect_err("two names would be left");
    assert!(
        error.to_string().starts_with("This file has 2 names"),
        "{error}"
    );
    assert_eq!(names(&folder).len(), 3);
}
