//! How a caller uses `saved`: seals for what is kept in a session, and the folder
//! that holds the indexes of a file.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};

use bigjson_core::cancel::Cancel;
use bigjson_core::container::Container;
use bigjson_core::error::{Error, ErrorCode};
use bigjson_core::jsonl::{Kept, Lines};
use bigjson_core::path::ContainerPath;
use bigjson_core::saved::{IndexFolder, Seal};
use bigjson_core::source::Identity;
use tempfile::TempDir;

/// How long a test waits for another thread before it fails.
const PATIENCE: Duration = Duration::from_secs(20);

fn hex(bytes: [u8; 32]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Asserts that no two seals of the same content are equal.
#[track_caller]
fn all_differ<const N: usize>(seals: [Seal; N]) {
    let different: HashSet<_> = seals.iter().map(|seal| seal.of(b"content")).collect();
    assert_eq!(different.len(), N);
}

#[test]
fn a_seal_belongs_to_one_secret() {
    let (one, other) = (Seal::new([1; 32]), Seal::new([2; 32]));
    assert_ne!(one.of(b"content"), other.of(b"content"));
    assert_ne!(one.of(b"content"), one.of(b"another"));
    assert_eq!(one.of(b"content"), Seal::new([1; 32]).of(b"content"));
}

#[test]
fn a_seal_belongs_to_one_purpose() {
    let seal = Seal::new([1; 32]);
    all_differ([
        seal.clone(),
        // The same letters, divided in another place.
        seal.within("a", "bc"),
        seal.within("ab", "c"),
        seal.within("", "abc"),
        seal.within("abc", ""),
        // One kind, two names.
        seal.within("file", "1"),
        seal.within("file", "2"),
        // One inside the other, in both orders.
        seal.within("file", "1").within("session", "2"),
        seal.within("session", "2").within("file", "1"),
    ]);
    assert_eq!(
        seal.within("a", "bc").of(b"content"),
        seal.within("a", "bc").of(b"content")
    );
}

/// Worked out apart from this program. When this changes, every session on a disk
/// is one of somebody else.
#[test]
fn a_seal_is_made_as_it_is_written_down() {
    let seal = Seal::new([7; 32]);
    assert_eq!(
        hex(seal.of(b"content")),
        "bf1aefd4abdaf50574cf8630e8788edd1c275f43f083d86f1e2992891ff49b3c"
    );
    assert_eq!(
        hex(seal.within("session", "é-12345678").of(b"content")),
        "b518c8e3d0ccf10544965ccf77db4e3b8b1da237f6cf6669d0520ed6f30a4c6f"
    );
}

fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    fs::write(path, vec![b'x'; bytes]).expect("the file is written");
}

/// The bytes of the record indexes and of the field indexes in a folder.
fn sizes(folder: &Path) -> (u64, u64) {
    IndexFolder::new(folder.to_owned(), Seal::new([1; 32])).sizes()
}

#[test]
fn sizes_count_both_kinds() {
    let place = tempfile::tempdir().expect("a folder");
    let folder = place.path().join("9c1e5b0a77d2f413");
    write(&folder.join("0123456789abcdef.index"), 1);
    write(&folder.join("fedcba9876543210.index"), 20);
    write(&folder.join("0123456789abcdef").join("records.data"), 300);
    write(&folder.join("0123456789abcdef").join("records.list"), 4_000);
    write(
        &folder.join("fedcba9876543210").join("1a2b3c4d.data"),
        50_000,
    );
    assert_eq!(sizes(&folder), (21, 54_300));

    // Neither of the two.
    write(&folder.join("identity"), 600_000);
    write(&folder.join("notes.txt"), 600_000);
    write(&folder.join("0123456789abcde.index"), 600_000);
    write(&folder.join("0123456789ABCDEF.index"), 600_000);
    write(&folder.join("notes").join("records.data"), 600_000);
    assert_eq!(sizes(&folder), (21, 54_300));

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let outside = place.path().join("outside");
        write(&outside.join("a.data"), 600_000);
        let links = [
            (
                outside.join("a.data"),
                folder.join("1111111111111111.index"),
            ),
            (outside.clone(), folder.join("1111111111111111")),
            (
                outside.join("a.data"),
                folder.join("0123456789abcdef").join("1a2b3c4d.data"),
            ),
        ];
        for (to, link) in links {
            symlink(to, link).expect("a link");
        }
        assert_eq!(sizes(&folder), (21, 54_300));
    }
}

#[test]
fn a_folder_that_is_not_there_takes_nothing() {
    let place = tempfile::tempdir().expect("a folder");
    assert_eq!(sizes(&place.path().join("9c1e5b0a77d2f413")), (0, 0));
    #[cfg(unix)]
    {
        let real = place.path().join("real");
        write(&real.join("0123456789abcdef.index"), 5);
        assert_eq!(sizes(&real), (5, 0));
        let link = place.path().join("link");
        std::os::unix::fs::symlink(&real, &link).expect("a link");
        assert_eq!(sizes(&link), (0, 0));
    }
}

#[test]
fn a_folder_knows_its_path_and_its_seal() {
    let folder = IndexFolder::new("indexes/9c1e5b0a77d2f413".into(), Seal::new([1; 32]));
    assert_eq!(folder.path(), Path::new("indexes/9c1e5b0a77d2f413"));
    assert_eq!(
        folder.seal().of(b"content"),
        Seal::new([1; 32]).of(b"content")
    );
    assert!(!folder.path().exists());
}

/// The secret of the user in these tests.
fn secret() -> Seal {
    Seal::new([1; 32])
}

/// The seal of a file in a session, as the program makes it.
fn seal_of(secret: &Seal, session: &str, file: &str) -> Seal {
    secret.within("session", session).within("file", file)
}

const SESSION: &str = "api-errors-3f9a61c2";
const FILE: &str = "9c1e5b0a77d2f413";

/// A session on the disk with the folder of one file, which nobody has used yet.
struct Session {
    place: TempDir,
}

impl Session {
    fn new() -> Self {
        let place = tempfile::tempdir().expect("a folder");
        fs::create_dir(place.path().join(SESSION)).expect("a folder");
        Self { place }
    }

    fn path(&self) -> PathBuf {
        self.place.path().join(SESSION).join("indexes").join(FILE)
    }

    /// The folder as a new run of the program opens it.
    fn open(&self) -> IndexFolder {
        IndexFolder::new(self.path(), seal_of(&secret(), SESSION, FILE))
    }

    fn names(&self) -> Vec<String> {
        names_in(&self.path())
    }
}

/// What is in a folder.
fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten();
    let name = |entry: std::io::Result<fs::DirEntry>| {
        let name = entry.expect("it is there").file_name();
        name.into_string().expect("a name of these tests")
    };
    let mut names: Vec<_> = entries.map(name).collect();
    names.sort_unstable();
    names
}

fn state(size: u64) -> Identity {
    Identity {
        size,
        modified: SystemTime::UNIX_EPOCH + Duration::new(1_798_114_000, 123_456_700),
        head: [3; 32],
        tail: [4; 32],
    }
}

#[test]
fn an_identity_comes_back() {
    let session = Session::new();
    assert_eq!(session.open().identity(), None);
    // As exact as Windows keeps a time.
    let distances = [
        Duration::ZERO,
        Duration::from_nanos(100),
        Duration::new(1_798_114_000, 999_999_900),
    ];
    for distance in distances {
        let times = [
            SystemTime::UNIX_EPOCH + distance,
            SystemTime::UNIX_EPOCH - distance,
        ];
        for modified in times {
            for size in [0, 1, u64::MAX] {
                let identity = Identity {
                    size,
                    modified,
                    ..state(0)
                };
                let folder = session.open();
                folder.set_identity(&identity).expect("it writes");
                assert_eq!(folder.identity().as_ref(), Some(&identity));
                assert_eq!(folder.clone().identity().as_ref(), Some(&identity));
                assert_eq!(session.open().identity(), Some(identity));
            }
        }
    }
    assert_eq!(session.names(), ["identity"]);
}

#[test]
fn a_run_vouches_only_for_itself() {
    let session = Session::new();
    let first = session.open();
    first.set_identity(&state(100)).expect("it writes");
    let one = first.stamp().expect("it writes");
    drop(first);
    let believed = |folder: &IndexFolder, stamp: u64, end: u64| {
        assert!(folder.believes(stamp, 0));
        assert!(folder.believes(stamp, end));
        assert!(!folder.believes(stamp, end + 1));
    };
    believed(&session.open(), one, 100);

    let second = session.open();
    let two = second.stamp().expect("it writes");
    assert_ne!(one, two);
    // It was entered with the size of the state that was saved then.
    believed(&second, two, 100);
    second.set_identity(&state(200)).expect("it writes");
    for folder in [second, session.open()] {
        believed(&folder, one, 100);
        believed(&folder, two, 200);
        let unknown = (0..).find(|number| ![one, two].contains(number));
        assert!(!folder.believes(unknown.expect("there is one"), 0));
    }
}

#[test]
fn a_stamp_is_on_the_disk_first() {
    let session = Session::new();
    let folder = session.open();
    let error = folder.stamp().expect_err("there is no state yet");
    assert_eq!(error.code(), ErrorCode::WriteFailed);
    assert!(session.names().is_empty());

    folder.set_identity(&state(7)).expect("it writes");
    let stamp = folder.stamp().expect("it writes");
    assert!(session.open().believes(stamp, 7));
    assert_eq!(folder.stamp().expect("it knows it"), stamp);
    assert_eq!(folder.clone().stamp().expect("it knows it"), stamp);
}

#[test]
fn a_full_list_of_runs_starts_anew() {
    let session = Session::new();
    session.open().set_identity(&state(7)).expect("it writes");
    let stamp = |_| session.open().stamp().expect("it writes");
    let stamps: Vec<u64> = (0..1_024).map(stamp).collect();
    let folder = session.open();
    assert!(stamps.iter().all(|&stamp| folder.believes(stamp, 7)));
    let last = folder.stamp().expect("it writes");
    for folder in [folder, session.open()] {
        assert!(!stamps.iter().any(|&stamp| folder.believes(stamp, 0)));
        assert!(folder.believes(last, 7));
        assert_eq!(folder.identity(), Some(state(7)));
    }
}

#[test]
fn a_cleared_folder_is_a_new_one() {
    let session = Session::new();
    let old = session.open();
    old.set_identity(&state(100)).expect("it writes");
    let stamp = old.stamp().expect("it writes");
    let clone = old.clone();
    let new = old.clear().expect("it deletes");
    assert!(session.names().is_empty());
    assert_eq!(new.identity(), None);
    assert_eq!(new.path(), old.path());

    for old in [&old, &clone] {
        old.set_identity(&state(200)).expect("it is told nothing");
        old.stamp().expect("it is told nothing");
        assert_eq!((old.identity(), old.believes(stamp, 0)), (None, false));
    }
    assert!(session.names().is_empty());

    new.set_identity(&state(300)).expect("it writes");
    let stamp = new.stamp().expect("it writes");
    old.set_identity(&state(200)).expect("it is told nothing");
    assert_eq!(session.open().identity(), Some(state(300)));
    assert!(session.open().believes(stamp, 300));

    // Whoever asks an old one means the indexes that are there now.
    let newest = clone.clear().expect("it deletes");
    assert!(session.names().is_empty());
    new.set_identity(&state(400)).expect("it is told nothing");
    assert!(session.names().is_empty());
    newest.set_identity(&state(500)).expect("it writes");
    assert_eq!(session.open().identity(), Some(state(500)));

    // The index of a file goes the same way.
    let bytes = lines_of_more_than_a_mebibyte();
    let index_in = |folder: &IndexFolder| {
        let lines = Lines::new(Arc::clone(&bytes) as _, 0, Some(kept_in(folder, &bytes)));
        lines.index(&Cancel::new()).expect("it reads");
        assert!(lines.progress().done);
    };
    index_in(&old);
    index_in(&new);
    assert_eq!(newest.record_index(&ContainerPath::File), None);
    assert_eq!(session.names(), ["identity"]);
    index_in(&newest);
    assert!(newest.record_index(&ContainerPath::File).is_some());
    assert_eq!(old.record_index(&ContainerPath::File), None);
}

fn lines_of_more_than_a_mebibyte() -> Arc<Vec<u8>> {
    Arc::new(b"{\"level\":\"info\"}\n".repeat(70_000))
}

fn kept_in(folder: &IndexFolder, bytes: &[u8]) -> Kept {
    Kept::Session {
        folder: folder.clone(),
        identity: state(bytes.len() as u64),
    }
}

#[test]
fn saving_grown_lines_tells_the_state() {
    let session = Session::new();
    let folder = session.open();
    let bytes = lines_of_more_than_a_mebibyte();
    let size = bytes.len() as u64;
    Lines::new(Arc::clone(&bytes) as _, 0, Some(kept_in(&folder, &bytes)))
        .index(&Cancel::new())
        .expect("it reads");
    assert_eq!(folder.identity(), Some(state(size)));

    // The next run finds it, and the file has grown since.
    let folder = session.open();
    let lines = Lines::new(Arc::clone(&bytes) as _, 0, Some(kept_in(&folder, &bytes)));
    assert!(lines.progress().done);
    let longer = Arc::new([&bytes[..], b"{}\n"].concat());
    lines.grow(longer, state(size + 3));
    assert_eq!(folder.identity(), Some(state(size)));
    lines.index(&Cancel::new()).expect("it reads");
    assert_eq!(folder.identity(), Some(state(size + 3)));
    assert_eq!(session.open().identity(), Some(state(size + 3)));
}

/// Lets nobody through until it is opened, which happens at the latest when the
/// test ends.
#[derive(Default)]
struct Gate {
    is_open: Mutex<bool>,
    changed: Condvar,
}

impl Gate {
    fn pass(&self) {
        let is_open = self.is_open.lock().expect("no thread panicked");
        let waited = self
            .changed
            .wait_timeout_while(is_open, PATIENCE, |is_open| !*is_open);
        assert!(*waited.expect("no thread panicked").0, "nobody opened it");
    }

    fn open(&self) {
        *self.is_open.lock().expect("no thread panicked") = true;
        self.changed.notify_all();
    }
}

struct Opens<'a>(&'a Gate);

impl Drop for Opens<'_> {
    fn drop(&mut self) {
        self.0.open();
    }
}

#[test]
fn clearing_waits_for_writers() {
    let session = Session::new();
    let folder = session.open();
    folder.set_identity(&state(1)).expect("it writes");
    let gate = Gate::default();
    let (tell, told): (Sender<&str>, Receiver<&str>) = mpsc::channel();
    let next = || told.recv_timeout(PATIENCE).expect("something happens");
    thread::scope(|scope| {
        let opens = Opens(&gate);
        for _ in 0..2 {
            let (folder, gate, tell) = (folder.clone(), &gate, tell.clone());
            scope.spawn(move || {
                let written = folder.while_current(|| {
                    tell.send("in").expect("the test listens");
                    gate.pass();
                    tell.send("out").expect("the test listens");
                    Ok(7)
                });
                assert_eq!(written.expect("it writes"), Some(7));
            });
        }
        // Both are in it at once.
        assert_eq!([next(), next()], ["in", "in"]);
        let clearing = {
            let (folder, tell) = (folder.clone(), tell.clone());
            scope.spawn(move || {
                tell.send("clear").expect("the test listens");
                let new = folder.clear();
                tell.send("cleared").expect("the test listens");
                new
            })
        };
        assert_eq!(next(), "clear");
        assert!(session.path().join("identity").exists());
        drop(opens);
        assert_eq!([next(), next(), next()], ["out", "out", "cleared"]);
        let new = clearing.join().expect("it ends").expect("it deletes");
        assert!(session.names().is_empty());

        let called = folder.while_current(|| -> Result<(), Error> { panic!("it was cleared") });
        assert_eq!(called.expect("it is told nothing"), None);
        assert_eq!(new.while_current(|| Ok(8)).expect("it writes"), Some(8));
    });
}

#[test]
fn an_error_of_a_writer_comes_back() {
    let folder = Session::new().open();
    let error = folder.while_current(|| -> Result<(), Error> { Err(Error::Changed) });
    assert_eq!(error.expect_err("it fails").code(), ErrorCode::Changed);
}

#[test]
fn an_identity_of_somebody_else_is_none() {
    let session = Session::new();
    let folder = session.open();
    folder.set_identity(&state(100)).expect("it writes");
    let stamp = folder.stamp().expect("it writes");
    let file = session.path().join("identity");
    let sound = fs::read(&file).expect("it reads");

    let others = [
        seal_of(&Seal::new([2; 32]), SESSION, FILE),
        seal_of(&secret(), SESSION, "0123456789abcdef"),
        seal_of(&secret(), "api-errors-3f9a61c3", FILE),
    ];
    for seal in others {
        let folder = IndexFolder::new(session.path(), seal);
        assert_eq!(folder.identity(), None);
        assert!(!folder.believes(stamp, 0));
        assert_eq!(fs::read(&file).expect("it is there"), sound);
    }

    let changed = (0..sound.len()).map(|at| {
        let mut bytes = sound.clone();
        bytes[at] ^= 1 << (at % 8);
        bytes
    });
    let cut = (0..sound.len()).map(|length| sound[..length].to_vec());
    let longer = [[&sound[..], b"x"].concat(), vec![0; 1 << 20]];
    for bytes in changed.chain(cut).chain(longer) {
        fs::write(&file, &bytes).expect("it writes");
        assert_eq!(session.open().identity(), None);
        assert!(!session.open().believes(stamp, 0));
        assert_eq!(fs::read(&file).expect("it is there"), bytes);
    }

    fs::remove_file(&file).expect("it is deleted");
    fs::create_dir(&file).expect("a folder");
    assert_eq!(session.open().identity(), None);
    assert!(file.is_dir());
    fs::remove_dir(&file).expect("it is empty");

    #[cfg(unix)]
    {
        let real = session.place.path().join("real");
        fs::write(&real, &sound).expect("it writes");
        std::os::unix::fs::symlink(&real, &file).expect("a link");
        assert_eq!(session.open().identity(), None);
        assert!(file.is_symlink());
        fs::remove_file(&file).expect("it is deleted");
    }

    fs::write(&file, &sound).expect("it writes");
    assert_eq!(session.open().identity(), Some(state(100)));
}

#[test]
fn clearing_leaves_what_is_not_ours() {
    let session = Session::new();
    let folder = session.open();
    folder.set_identity(&state(100)).expect("it writes");
    let path = session.path();
    let ours = [
        "0123456789abcdef.index",
        "0123456789abcdef.index.tmp",
        "identity.tmp",
        "0123456789abcdef/records.data",
        "0123456789abcdef/records.list",
        "0123456789abcdef/1a2b3c4d.data",
        "0123456789abcdef/1a2b3c4d.list",
        "0123456789abcdef/1a2b3c4d.list.tmp",
        "fedcba9876543210/records.data",
    ];
    let others = [
        "notes.txt",
        "0123456789abcdef.txt",
        "0123456789ABCDEF.index",
        "notes/records.data",
        "fedcba9876543210/notes.txt",
    ];
    for name in ours.iter().chain(&others) {
        write(&path.join(name), 10);
    }
    let new = folder.clear().expect("it deletes");
    for name in ours {
        assert!(!path.join(name).exists(), "{name} is still there");
    }
    for name in others {
        assert!(path.join(name).exists(), "{name} is gone");
    }
    assert!(!path.join("identity").exists());
    assert!(!path.join("0123456789abcdef").exists());
    new.set_identity(&state(1)).expect("it writes");

    // One that was never used.
    let unused = Session::new();
    unused.open().clear().expect("there is nothing to do");
    assert!(!unused.path().exists());
}

#[test]
#[cfg(unix)]
fn a_link_is_never_written_through() {
    use std::os::unix::fs::symlink;
    let session = Session::new();
    let outside = session.place.path().join("outside");
    write(&outside.join("identity"), 10);
    write(&outside.join(FILE).join("identity"), 10);
    let indexes = session.path().parent().expect("a folder").to_owned();
    let is_untouched = || {
        assert_eq!(names_in(&outside), [FILE, "identity"]);
        assert_eq!(names_in(&outside.join(FILE)), ["identity"]);
        let length = fs::metadata(outside.join("identity")).map(|facts| facts.len());
        assert_eq!(length.expect("it is there"), 10);
    };

    // The folder around it is a link.
    symlink(&outside, &indexes).expect("a link");
    let error = session.open().set_identity(&state(1));
    assert_eq!(error.expect_err("a link").code(), ErrorCode::WriteFailed);
    let _ = session.open().clear();
    is_untouched();
    fs::remove_file(&indexes).expect("it is deleted");

    // The folder is one.
    fs::create_dir(&indexes).expect("a folder");
    symlink(&outside, session.path()).expect("a link");
    let error = session.open().set_identity(&state(1));
    assert_eq!(error.expect_err("a link").code(), ErrorCode::WriteFailed);
    let _ = session.open().clear();
    is_untouched();
    fs::remove_file(session.path()).expect("it is deleted");

    // The files in it are.
    fs::create_dir(session.path()).expect("a folder");
    for name in ["identity", "identity.tmp"] {
        symlink(outside.join("identity"), session.path().join(name)).expect("a link");
    }
    symlink(outside.join(FILE), session.path().join("0123456789abcdef")).expect("a link");
    session.open().set_identity(&state(1)).expect("it writes");
    is_untouched();
    assert!(!session.path().join("identity").is_symlink());
    assert_eq!(session.open().identity(), Some(state(1)));
    session.open().clear().expect("it deletes");
    is_untouched();
}

#[test]
fn a_deleted_session_does_not_come_back() {
    let session = Session::new();
    let folder = session.open();
    folder.set_identity(&state(1)).expect("it writes");
    fs::remove_dir_all(session.place.path().join(SESSION)).expect("it is deleted");
    let error = folder.set_identity(&state(2)).expect_err("it is gone");
    assert_eq!(error.code(), ErrorCode::WriteFailed);
    assert!(names_in(session.place.path()).is_empty());
}

#[test]
#[cfg(unix)]
fn only_the_user_can_read_it() {
    use std::os::unix::fs::PermissionsExt;
    let session = Session::new();
    session.open().set_identity(&state(1)).expect("it writes");
    let bits = |path: &Path| {
        let facts = fs::metadata(path).expect("it is there");
        facts.permissions().mode() & 0o777
    };
    let path = session.path();
    assert_eq!(bits(path.parent().expect("a folder")), 0o700);
    assert_eq!(bits(&path), 0o700);
    assert_eq!(bits(&path.join("identity")), 0o600);
}
