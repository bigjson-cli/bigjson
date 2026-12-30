//! An export deletes what ended writers of the same target have left beside it, and nothing
//! else. The program that is killed is this test, started once more.

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Record};
use bigjson_core::error::Error;
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::FileKind;
use bigjson_core::overlay::{Edit, Edits};
use bigjson_core::pass::Candidate;
use bigjson_core::record::RecordNumber;
use bigjson_core::save::{
    Choice, Exported, Made, Maker, Matching, NewContent, Ordered, SaveHow, To, Unwatched, export,
    export_made, export_to, save, save_as,
};
use bigjson_core::source::SourceFile;
use bigjson_core::table::Frame;
use tempfile::TempDir;

/// Tells the test that it is the child, and what to do: to export, or to have a file open.
const TASK: &str = "BIGJSON_TEST_EXPORT_AS_CHILD";
/// The file that the child writes, or has open.
const FILE: &str = "BIGJSON_TEST_EXPORT_FILE";
/// How long another process or thread may take for anything.
const PATIENCE: Duration = Duration::from_secs(20);

const LINE: &[u8] = b"1234567\n";
/// Enough that a part of them is on the disk before the last ones are asked for.
const LINES: usize = 500_000;

/// A name that an earlier writer of `a.jsonl` can have given.
const OURS: &str = ".a.jsonl.bigjson-0123456789abcdef.tmp";

/// The records of [`LINES`] lines in two parts, and what happens between them.
struct TwoParts<F> {
    given: usize,
    between: F,
}

impl<F: FnMut()> Matching for TwoParts<F> {
    fn next(&mut self, _cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        let part = match self.given {
            0 => 0..LINES / 2,
            1 => {
                (self.between)();
                LINES / 2..LINES
            }
            _ => return Ok(None),
        };
        self.given += 1;
        let records = part.map(|line| {
            let start = (line * LINE.len()) as u64;
            Record {
                start,
                number: RecordNumber::Exact(line as u64 + 1),
                key: None,
                text_start: start,
                text_end: Some(start + LINE.len() as u64 - 1),
            }
        });
        Ok(Some(records.collect()))
    }
}

fn content() -> Vec<u8> {
    LINE.repeat(LINES)
}

fn lines() -> Lines {
    Lines::new(Arc::new(content()), 0, None)
}

fn export_with(
    path: &Path,
    overwrite: bool,
    cancel: &Cancel,
    between: impl FnMut(),
) -> Result<Exported, Error> {
    export_from(&lines(), path, overwrite, cancel, between)
}

fn export_from(
    lines: &Lines,
    path: &Path,
    overwrite: bool,
    cancel: &Cancel,
    between: impl FnMut(),
) -> Result<Exported, Error> {
    let mut matches = TwoParts { given: 0, between };
    export(
        lines,
        &mut matches,
        FileKind::Jsonl,
        path,
        overwrite,
        cancel,
    )
}

fn export_over(path: &Path) {
    let done = export_with(path, true, &Cancel::new(), || ()).expect("it is written");
    assert_eq!(done.records, LINES as u64);
    assert!(fs::read(path).expect("a file") == content());
}

/// An export clears the leftover away, now that nobody reads it. A child that another test
/// starts right now has a copy of each open file of this process, and so the lock, until its
/// own program begins: then a later export does it.
fn clears_it(path: &Path) {
    let folder = path.parent().expect("a folder");
    let begun = Instant::now();
    loop {
        export_over(path);
        let names = names(folder);
        if names == ["a.jsonl"] {
            return;
        }
        assert!(begun.elapsed() < PATIENCE, "{names:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A folder, and the target in it, which is not there yet.
fn some_folder() -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("a.jsonl");
    (folder, path)
}

fn write(path: &Path, name: &str) -> PathBuf {
    let path = path.with_file_name(name);
    fs::write(&path, name).expect("it is written");
    path
}

fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).expect("the folder");
    let names = entries.map(|entry| entry.expect("an entry").file_name());
    let mut names: Vec<String> = names
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// What the child does. In the test itself, nothing.
#[test]
fn as_child() {
    let (Ok(task), Some(path)) = (std::env::var(TASK), std::env::var_os(FILE)) else {
        return;
    };
    let path = Path::new(&path);
    let wait = || {
        println!("\nwaiting");
        let _ = io::stdin().read(&mut [0]);
    };
    if task == "open" {
        let _source = SourceFile::open(path).expect("it opens");
        wait();
        return;
    }
    export_with(path, true, &Cancel::new(), wait).expect("it is written");
}

/// Another process that exports and waits in the middle, or has a file open. It is killed when the test ends.
struct Started(Child);

impl Started {
    fn new(path: &Path) -> Self {
        Self::with("export", path)
    }

    fn with(task: &str, path: &Path) -> Self {
        let child = Command::new(std::env::current_exe().expect("this program"))
            .args(["--exact", "as_child", "--nocapture"])
            .env(TASK, task)
            .env(FILE, path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut child = Self(child.expect("it starts"));
        let output = child.0.stdout.take().expect("a pipe");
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
        child
    }

    /// `SIGKILL` on Linux and macOS.
    fn kill(mut self) {
        self.0.kill().expect("it runs");
        let status = self.0.wait().expect("it is ours");
        assert!(!status.success());
    }

    fn go_on(mut self) {
        let input = self.0.stdin.as_mut().expect("a pipe");
        input.write_all(b"\n").expect("the child is there");
        for _ in 0..PATIENCE.as_millis() / 5 {
            if let Some(status) = self.0.try_wait().expect("it is ours") {
                assert!(status.success(), "the child has failed");
                return;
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

#[test]
fn what_a_killed_export_leaves_goes_with_the_next_one() {
    for has_old in [false, true] {
        let (folder, path) = some_folder();
        if has_old {
            fs::write(&path, "old").expect("it is written");
        }
        Started::new(&path).kill();
        let left = names(folder.path());
        assert_eq!(left.len(), 1 + usize::from(has_old));
        assert!(left[0].starts_with(".a.jsonl.bigjson-"), "{left:?}");
        let half = fs::metadata(path.with_file_name(&left[0])).expect("a file");
        assert!((1..content().len() as u64).contains(&half.len()));
        assert_eq!(fs::read(&path).ok(), has_old.then(|| b"old".to_vec()));

        let done = export_with(&path, has_old, &Cancel::new(), || ());
        done.expect("it is written");
        assert_eq!(names(folder.path()), ["a.jsonl"]);
        assert!(fs::read(&path).expect("a file") == content());
    }
}

/// An export that replaces nothing gives its file the name first and takes the temporary one
/// away then. A kill between the two leaves both.
#[test]
fn a_second_name_of_a_killed_export_goes() {
    let (folder, path) = some_folder();
    fs::write(&path, "old").expect("it is written");
    fs::hard_link(&path, path.with_file_name(OURS)).expect("a second name");
    export_over(&path);
    assert_eq!(names(folder.path()), ["a.jsonl"]);
}

struct Copies;

impl Maker for Copies {
    fn needs_number(&self) -> bool {
        false
    }

    fn make(
        &self,
        record: &Candidate<'_>,
        out: &mut Vec<u8>,
        _cancel: &Cancel,
    ) -> Result<Made, Error> {
        out.extend(record.text.expect("it is small"));
        out.push(b'\n');
        Ok(Made::Outputs(1))
    }
}

/// An export with a query and one without.
#[test]
fn each_kind_of_export_clears() {
    let (folder, path) = some_folder();
    let to = || To::File {
        path: &path,
        overwrite: true,
    };
    write(&path, OURS);
    let mut matches = TwoParts {
        given: 0,
        between: || (),
    };
    let (kind, cancel) = (FileKind::Jsonl, Cancel::new());
    let done = export_to(&lines(), &mut matches, kind, to(), &mut |_| (), &cancel);
    done.expect("it is written");
    assert_eq!(names(folder.path()), ["a.jsonl"]);

    write(&path, OURS);
    let container: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(b"1\n2\n".to_vec()), 0, None));
    let frame = Frame {
        head: Vec::new(),
        lead: b"",
        tail: b"",
        empty: Vec::new(),
    };
    let work = Ordered {
        container: &container,
        laid: &bigjson_core::overlay::untouched(),
        choice: Choice::Every,
        maker: &Copies,
        frame: &frame,
        threads: NonZeroUsize::MIN,
        progress: &mut |_| (),
        before_finish: &mut || Ok(()),
    };
    export_made(work, to(), &cancel).expect("it is written");
    assert_eq!(names(folder.path()), ["a.jsonl"]);
}

#[test]
fn an_export_of_another_process_keeps_its_file() {
    let (folder, path) = some_folder();
    let child = Started::new(&path);
    let theirs = names(folder.path());
    assert_eq!(theirs.len(), 1);
    export_over(&path);
    assert_eq!(names(folder.path()), [&theirs[0], "a.jsonl"]);
    child.go_on();
    assert_eq!(names(folder.path()), ["a.jsonl"]);
    assert!(fs::read(&path).expect("a file") == content());
}

/// The second one begins and ends while the first one writes.
#[test]
fn two_exports_onto_one_target_at_once() {
    let (folder, path) = some_folder();
    let mut seen = Vec::new();
    let first = export_with(&path, true, &Cancel::new(), || {
        let before = names(folder.path());
        export_over(&path);
        seen = vec![before, names(folder.path())];
    });
    first.expect("it still has its file");
    let [before, after] = &seen[..] else {
        panic!("it did not come to the middle");
    };
    assert_eq!(before.len(), 1);
    assert_eq!(after[..], [&before[0], "a.jsonl"]);
    assert_eq!(names(folder.path()), ["a.jsonl"]);
}

/// Many begin at any moment of the others. Their targets differ behind the part of the name
/// that a temporary name has, so each clears for all, and none replaces the file of another.
/// On Windows a file is not held between its last byte and its name, so one can fail there.
#[cfg(unix)]
#[test]
fn exports_at_once_never_take_a_file_of_each_other() {
    struct One(Option<Record>);
    impl Matching for One {
        fn next(&mut self, _cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
            Ok(self.0.take().map(|record| vec![record]))
        }
    }

    let folder = tempfile::tempdir().expect("a folder");
    let paths = ["1", "2", "3", "4"].map(|end| folder.path().join("n".repeat(100) + end));
    std::thread::scope(|scope| {
        for path in &paths {
            scope.spawn(|| {
                let lines = Lines::new(Arc::new(b"1\n".to_vec()), 0, None);
                let record = Record {
                    start: 0,
                    number: RecordNumber::Exact(1),
                    key: None,
                    text_start: 0,
                    text_end: Some(1),
                };
                for number in 0..500 {
                    let mut one = One(Some(record));
                    let cancel = Cancel::new();
                    let done = export(&lines, &mut one, FileKind::Jsonl, path, true, &cancel);
                    done.unwrap_or_else(|error| panic!("export {number}: {error}"));
                }
            });
        }
    });
    assert_eq!(names(folder.path()).len(), paths.len());
    for path in paths {
        assert_eq!(fs::read(path).expect("a file"), b"1\n");
    }
}

#[test]
fn only_leftovers_of_this_target_go() {
    let (folder, path) = some_folder();
    for name in [
        // 15 and 17 digits, capital letters, a letter that is no digit.
        ".a.jsonl.bigjson-0123456789abcde.tmp",
        ".a.jsonl.bigjson-0123456789abcdef0.tmp",
        ".a.jsonl.bigjson-ABCDEFABCDEFABCD.tmp",
        ".a.jsonl.bigjson-0123456789abcdeg.tmp",
        // More before or behind it, or something else.
        "a.jsonl.bigjson-0123456789abcdef.tmp",
        "..a.jsonl.bigjson-0123456789abcdef.tmp",
        ".a.jsonl.bigjson-0123456789abcdef.tmp.bak",
        ".a.jsonl.bigjson-0123456789abcdef",
        ".a.jsonl.other-0123456789abcdef.tmp",
        // Other targets, whose names begin with ours, or ours with theirs.
        ".a.jsonl2.bigjson-0123456789abcdef.tmp",
        ".a.jsonl.gz.bigjson-0123456789abcdef.tmp",
        ".a.bigjson-0123456789abcdef.tmp",
        ".b.jsonl.bigjson-0123456789abcdef.tmp",
    ] {
        write(&path, name);
    }
    let inner = path.with_file_name(".a.jsonl.bigjson-00000000000000aa.tmp");
    fs::create_dir(&inner).expect("a folder");
    // One of ours, but in another folder.
    write(&inner.join("a.jsonl"), OURS);
    #[cfg(unix)]
    {
        let elsewhere = write(&path, "elsewhere");
        let link = path.with_file_name(".a.jsonl.bigjson-00000000000000bb.tmp");
        std::os::unix::fs::symlink(elsewhere, link).expect("a link");
    }
    let mut stay = names(folder.path());
    for ours in [OURS, ".a.jsonl.bigjson-fedcba9876543210.tmp"] {
        write(&path, ours);
    }
    export_over(&path);
    stay.push("a.jsonl".to_owned());
    stay.sort();
    assert_eq!(names(folder.path()), stay);
    assert_eq!(names(&inner), [OURS]);
    #[cfg(unix)]
    assert_eq!(
        fs::read(path.with_file_name("elsewhere")).expect("a file"),
        b"elsewhere"
    );
}

#[test]
fn a_refused_export_clears_nothing() {
    let never = || panic!("nothing is written");
    let (folder, path) = some_folder();
    write(&path, OURS);
    fs::write(&path, "old").expect("it is written");
    let refused = export_with(&path, false, &Cancel::new(), never);
    assert!(matches!(refused, Err(Error::Exists { .. })), "{refused:?}");
    assert_eq!(names(folder.path()), [OURS, "a.jsonl"]);
    assert_eq!(fs::read(&path).expect("a file"), b"old");

    let (folder, path) = some_folder();
    write(&path, OURS);
    fs::create_dir(&path).expect("a folder");
    let refused = export_with(&path, true, &Cancel::new(), never);
    assert!(matches!(refused, Err(Error::Write { .. })), "{refused:?}");
    assert_eq!(names(folder.path()), [OURS, "a.jsonl"]);
}

/// It cleared when it began, and leaves the rest as it was.
#[test]
fn an_export_that_is_cancelled_has_cleared() {
    let (folder, path) = some_folder();
    write(&path, OURS);
    fs::write(&path, "old").expect("it is written");
    let cancel = Cancel::new();
    let ended = export_with(&path, true, &cancel, || cancel.cancel());
    assert!(matches!(ended, Err(Error::Cancelled)), "{ended:?}");
    assert_eq!(names(folder.path()), ["a.jsonl"]);
    assert_eq!(fs::read(&path).expect("a file"), b"old");
}

/// Somebody rescues what a crash has left: it is read, and written onto its own target.
#[test]
fn a_leftover_that_is_read_stays() {
    let (folder, path) = some_folder();
    let left = path.with_file_name(OURS);
    fs::write(&left, content()).expect("it is written");
    fs::write(&path, "old").expect("it is written");
    let source = SourceFile::open(&left).expect("it opens");
    let source = Lines::new(Arc::new(source), 0, None);
    let cancel = Cancel::new();
    let ended = export_from(&source, &path, true, &cancel, || cancel.cancel());
    assert!(matches!(ended, Err(Error::Cancelled)), "{ended:?}");
    assert_eq!(names(folder.path()), [OURS, "a.jsonl"]);
    assert!(fs::read(&left).expect("a file") == content());
    assert_eq!(fs::read(&path).expect("a file"), b"old");

    // The new file can have less than the old one, so it stays also when all goes well, and
    // when it is another file that is written.
    let done = export_from(&source, &path, true, &Cancel::new(), || ());
    done.expect("it is written");
    export_over(&path);
    assert_eq!(names(folder.path()), [OURS, "a.jsonl"]);

    // Nobody reads it any more.
    drop(source);
    clears_it(&path);
}

#[test]
fn a_leftover_that_another_process_has_open_stays() {
    let (folder, path) = some_folder();
    let left = write(&path, OURS);
    let child = Started::with("open", &left);
    export_over(&path);
    assert_eq!(names(folder.path()), [OURS, "a.jsonl"]);
    // Two can read it at once, and it stays until the last one closes it.
    let source = SourceFile::open(&left).expect("it opens");
    child.go_on();
    export_over(&path);
    assert_eq!(names(folder.path()), [OURS, "a.jsonl"]);
    drop(source);
    clears_it(&path);
}

/// Somebody has opened what a crash has left, and saves it in its place. The new file is still
/// what somebody reads.
#[test]
fn a_leftover_that_was_saved_in_place_stays() {
    struct Nothing;
    impl Edits for Nothing {
        fn next(&mut self, _cancel: &Cancel) -> Result<Option<Edit>, Error> {
            Ok(None)
        }
    }
    let (folder, path) = some_folder();
    let root = fs::canonicalize(folder.path()).expect("it is there");
    let path = root.join(path.file_name().expect("a name"));
    let left = write(&path, OURS);
    let source = SourceFile::open(&left).expect("it opens");
    let new = NewContent {
        source: &source,
        kind: FileKind::Jsonl,
        edits: Box::new(Nothing),
        size: 0,
        may_grow: false,
        wanted: &[],
    };
    let how = SaveHow {
        progress: &mut |_, _| (),
        last_moment: &mut || Ok(()),
        watch: &Unwatched,
        cancel: &Cancel::new(),
    };
    let written = save(&left, new, how).expect("it is saved");
    drop(source);
    export_over(&path);
    assert_eq!(names(&root), [OURS, "a.jsonl"]);
    // Nobody reads it any more.
    drop(written);
    clears_it(&path);
}

/// Another program can lock its own files as it likes.
#[cfg(unix)]
#[test]
fn a_file_with_another_name_gets_no_lock() {
    let (_folder, path) = some_folder();
    for (name, is_locked) in [
        ("a.jsonl", false),
        ("a.jsonl.bigjson-0123456789abcdef.tmp", false),
        (".bigjson-0123456789abcdef.tmp", false),
        (OURS, true),
    ] {
        let path = write(&path, name);
        let source = SourceFile::open(&path).expect("it opens");
        let other = fs::File::open(&path).expect("it opens");
        assert_eq!(other.try_lock().is_err(), is_locked, "{name}");
        drop(source);
    }
}

#[test]
fn save_as_keeps_the_leftover_that_it_reads() {
    struct None;
    impl Edits for None {
        fn next(&mut self, _cancel: &Cancel) -> Result<Option<Edit>, Error> {
            Ok(Option::None)
        }
    }

    let (folder, path) = some_folder();
    let left = path.with_file_name(OURS);
    fs::write(&left, "1\n2\n").expect("it is written");
    let source = SourceFile::open(&left).expect("it opens");
    let save = |last_moment: &mut dyn FnMut() -> Result<(), Error>| {
        let new = NewContent {
            source: &source,
            kind: FileKind::Jsonl,
            edits: Box::new(None),
            size: source.identity().size,
            may_grow: false,
            wanted: &[],
        };
        let how = SaveHow {
            progress: &mut |_, _| (),
            last_moment,
            watch: &Unwatched,
            cancel: &Cancel::new(),
        };
        save_as(&path, false, new, how).map(drop)
    };
    let ended = save(&mut || Err(Error::Cancelled));
    assert!(matches!(ended, Err(Error::Cancelled)), "{ended:?}");
    assert_eq!(names(folder.path()), [OURS]);
    save(&mut || Ok(())).expect("it is saved");
    assert_eq!(names(folder.path()), [OURS, "a.jsonl"]);
    assert_eq!(fs::read(&path).expect("a file"), b"1\n2\n");
}

#[cfg(target_os = "linux")]
fn run(program: &str, words: &[&str], path: &Path) -> bool {
    let done = Command::new(program).args(words).arg(path).output();
    done.is_ok_and(|done| done.status.success())
}

/// Undoes with a program what a test has done to a path, also when the test fails.
#[cfg(target_os = "linux")]
struct Undone<'a>(&'a str, &'a [&'a str], &'a Path);

#[cfg(target_os = "linux")]
impl Drop for Undone<'_> {
    fn drop(&mut self) {
        run(self.0, self.1, self.2);
    }
}

/// Its lock is free, and the system refuses to delete it all the same, also to root.
#[cfg(target_os = "linux")]
#[test]
fn a_leftover_that_cannot_be_deleted_stops_nothing() {
    let (folder, path) = some_folder();
    let left = write(&path, OURS);
    if !run("chattr", &["+i"], &left) {
        eprintln!("left out: no file can be made to stay here");
        return;
    }
    let undone = Undone("chattr", &["-i"], &left);
    export_over(&path);
    assert_eq!(names(folder.path()), [OURS, "a.jsonl"]);
    drop(undone);
    export_over(&path);
    assert_eq!(names(folder.path()), ["a.jsonl"]);
}

/// A leftover has taken the last room for a file. It goes before the new one is made.
#[cfg(target_os = "linux")]
#[test]
fn a_leftover_on_a_full_disk_does_not_block_an_export() {
    let folder = tempfile::tempdir().expect("a folder");
    // Room for the folder itself and one file.
    let words = ["-t", "tmpfs", "-o", "nr_inodes=2", "tmpfs"];
    if !run("mount", &words, folder.path()) {
        eprintln!("left out: nothing can be mounted");
        return;
    }
    let _undone = Undone("umount", &[], folder.path());
    let path = folder.path().join("a.jsonl");
    write(&path, OURS);
    let second = fs::write(path.with_file_name("b"), "");
    second.expect_err("there is room for one file only");
    export_over(&path);
    assert_eq!(names(folder.path()), ["a.jsonl"]);
}
