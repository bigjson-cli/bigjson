//! The index that is kept between runs.

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use sha2::{Digest, Sha256};
use tempfile::TempDir;

use super::cache::file_name;
use super::property_tests::check;
use super::test_sources::Watched;
use super::{CacheEntry, Kept, Lines, Sizes};
use crate::cancel::Cancel;
use crate::container::{Container, Direction, End, Found, Place, Query};
use crate::error::Error;
use crate::limits::{CACHED_INDEX_MIN_FILE_BYTES, KIB, MIB, SESSION_INDEX_SAVE_INTERVAL};
use crate::path::ContainerPath;
use crate::record::RecordNumber;
use crate::saved::{IndexFolder, Seal};
use crate::source::{FirstBytes, Identity, ReadAt};

const SIZES: Sizes = Sizes {
    chunk_bytes: 64,
    read_bytes: 64,
    cached_min_bytes: KIB,
    cache_max_bytes: 64 * KIB,
    session_min_bytes: KIB,
};

/// Lines of 1 to 18 bytes, 1,710 bytes in all.
fn file() -> Vec<u8> {
    let line = |length: usize| [&vec![b'x'; length][..], b"\n"].concat();
    (0..180).flat_map(|number| line(number % 18)).collect()
}

fn identity(bytes: &[u8]) -> Identity {
    Identity {
        size: bytes.len() as u64,
        modified: SystemTime::UNIX_EPOCH + Duration::from_nanos(1_234_567_890_123_456_700),
        head: [1; 32],
        tail: [2; 32],
    }
}

fn entry(folder: &Path, name: &str, bytes: &[u8]) -> CacheEntry {
    CacheEntry {
        folder: folder.join("index"),
        file: PathBuf::from("/data").join(name),
        identity: identity(bytes),
    }
}

fn open(bytes: &[u8], entry: &CacheEntry, sizes: Sizes) -> Lines {
    let kept = Kept::Cache(entry.clone());
    Lines::with_sizes(Arc::new(bytes.to_vec()), 0, Some(kept), sizes)
}

/// Builds the index, which saves it.
fn index(bytes: &[u8], entry: &CacheEntry, sizes: Sizes) {
    let lines = open(bytes, entry, sizes);
    assert!(!lines.progress().done, "{entry:?} is in the cache already");
    lines.index(&Cancel::new()).expect("it reads");
}

fn saved(entry: &CacheEntry) -> PathBuf {
    entry.folder.join(file_name(&entry.file))
}

/// Changes the content of a saved index and gives it the right checksum.
fn forge(entry: &CacheEntry, change: impl FnOnce(&mut Vec<u8>)) {
    let mut content = fs::read(saved(entry)).expect("it reads");
    content.truncate(content.len() - 32);
    change(&mut content);
    let checksum = Sha256::digest(&content);
    content.extend(checksum);
    fs::write(saved(entry), content).expect("it writes");
}

fn folder() -> TempDir {
    tempfile::tempdir().expect("a folder")
}

fn make_older(path: &Path, by: Duration) {
    let file = OpenOptions::new().write(true).open(path);
    file.expect("it opens")
        .set_modified(SystemTime::now() - by)
        .expect("the time is set");
}

const MINUTE: Duration = Duration::from_secs(60);

#[test]
fn a_saved_index_is_used() {
    let (folder, bytes) = (folder(), file());
    let entry = entry(folder.path(), "a", &bytes);
    index(&bytes, &entry, SIZES);

    let reads = Arc::new(Mutex::new(0));
    let counter = Arc::clone(&reads);
    let source = Watched::new(bytes.clone(), move |_, _| {
        *counter.lock().expect("no thread panicked") += 1;
        Ok(())
    });
    let lines = Lines::with_sizes(source, 0, Some(Kept::Cache(entry)), SIZES);
    let progress = lines.progress();
    assert!(progress.done);
    assert_eq!((progress.records, progress.bytes), (180, bytes.size()));
    assert_eq!(*reads.lock().expect("no thread panicked"), 0);
    check(&lines, &bytes, 0).expect("every lookup is right");
}

#[test]
fn another_identity_is_not_used() {
    let (folder, bytes) = (folder(), file());
    let mut entry = entry(folder.path(), "a", &bytes);
    index(&bytes, &entry, SIZES);
    entry.identity.modified += Duration::from_nanos(100);
    let lines = open(&bytes, &entry, SIZES);
    assert!(!lines.progress().done);
    // The next index takes its place.
    lines.index(&Cancel::new()).expect("it reads");
    assert!(open(&bytes, &entry, SIZES).progress().done);
    assert_eq!(fs::read_dir(&entry.folder).expect("it reads").count(), 1);
}

#[test]
fn a_damaged_file_is_deleted() {
    let (folder, bytes) = (folder(), file());
    let entry = entry(folder.path(), "a", &bytes);
    index(&bytes, &entry, SIZES);
    let path = saved(&entry);
    let sound = fs::read(&path).expect("it reads");

    let changed = (0..sound.len()).map(|place| {
        let mut damaged = sound.clone();
        damaged[place] ^= 1 << (place % 8);
        damaged
    });
    let cut = (0..20).map(|part| sound[..sound.len() * part / 20].to_vec());
    for (number, damaged) in changed.chain(cut).enumerate() {
        fs::write(&path, damaged).expect("it writes");
        let lines = open(&bytes, &entry, SIZES);
        assert!(!lines.progress().done, "damage {number} is not noticed");
        assert!(!path.exists(), "damage {number} is still there");
        lines.index(&Cancel::new()).expect("it reads");
        check(&lines, &bytes, 0).expect("every lookup is right");
        assert_eq!(fs::read(&path).expect("it reads"), sound);
    }
}

#[test]
fn a_file_of_another_version_is_deleted() {
    let (folder, bytes) = (folder(), file());
    let entry = entry(folder.path(), "a", &bytes);
    index(&bytes, &entry, SIZES);
    forge(&entry, |content| {
        // The version follows the 8 bytes of the format.
        content[8] += 1;
    });
    assert!(!open(&bytes, &entry, SIZES).progress().done);
    assert!(!saved(&entry).exists());
}

#[test]
fn a_file_that_is_too_large_for_the_source_is_not_read() {
    let (folder, bytes) = (folder(), file());
    let mut entry = entry(folder.path(), "a", &bytes);
    index(&bytes, &entry, SIZES);
    // The index of another state of the file stays when it was read, because its
    // checksum is right. This one is larger than any index of the file, so it
    // is deleted because of its length alone.
    entry.identity.modified += Duration::from_nanos(100);
    forge(&entry, |content| content.resize(content.len() + 1_000, 0));
    assert!(!open(&bytes, &entry, SIZES).progress().done);
    assert!(!saved(&entry).exists());
}

#[test]
fn the_largest_index_is_not_too_large() {
    // Each byte is a line, so no index of a file of this size is larger. The
    // last chunk is not full.
    let (folder, bytes) = (folder(), b"\n".repeat(1_100));
    let entry = entry(folder.path(), "a", &bytes);
    for chunk_bytes in [64, 100, 500, 2_000] {
        let sizes = Sizes {
            chunk_bytes,
            ..SIZES
        };
        index(&bytes, &entry, sizes);
        assert!(open(&bytes, &entry, sizes).progress().done);
    }
}

/// Where the numbers of the first chunk are in a cache file, and those of the
/// second one: the number of lines, then the start of the first one. No chunk of
/// 64 bytes has more than one start.
const CHUNKS_AT: usize = 153;
const SECOND_CHUNK_AT: usize = CHUNKS_AT + 8;

/// Forges the start of the first line in a chunk.
fn forge_start(entry: &CacheEntry, chunk_at: usize, start: u8) {
    forge(entry, |content| content[chunk_at + 4] = start);
}

/// Offsets in the second chunk of [`file`] at which no line starts.
fn no_starts(bytes: &[u8]) -> Vec<u8> {
    (0..64)
        .filter(|&start| bytes[63 + usize::from(start)] != b'\n')
        .collect()
}

/// The lines of [`file`] that start in the second chunk.
fn starts_in_second_chunk(bytes: &[u8]) -> Vec<u64> {
    let start = |offset: &u64| bytes[usize::try_from(*offset).expect("it is small") - 1] == b'\n';
    (64..128).filter(start).collect()
}

fn ask(lines: &Lines, from: Place) -> Found {
    let query = Query {
        from,
        direction: Direction::Forward,
        count: 1,
        inclusive: true,
    };
    lines.records(&query, &Cancel::new()).expect("it reads")
}

/// The number of the first line in the second chunk.
fn first_number_in_second_chunk(bytes: &[u8]) -> u64 {
    // Each newline before its last byte starts a line of the first chunk, and
    // so does the start of the file.
    2 + memchr::memchr_iter(b'\n', &bytes[..63]).count() as u64
}

#[test]
fn a_forged_start_of_the_first_line_is_noticed_at_once() {
    let folder = folder();
    for mark in [&b""[..], b"\xef\xbb\xbf"] {
        let bytes = [mark, &file()].concat();
        let first = mark.len() as u64;
        let entry = entry(folder.path(), "a", &bytes);
        let open = || {
            let kept = Kept::Cache(entry.clone());
            Lines::with_sizes(Arc::new(bytes.clone()), first, Some(kept), SIZES)
        };
        open().index(&Cancel::new()).expect("it reads");
        assert!(open().progress().done);
        // A line starts there, but it is the second one.
        forge_start(&entry, CHUNKS_AT, 1);
        let lines = open();
        assert!(!lines.progress().done);
        assert!(!saved(&entry).exists());
        lines.index(&Cancel::new()).expect("it reads");
        check(&lines, &bytes, first).expect("every lookup is right");
    }
}

#[test]
fn a_forged_start_is_noticed_when_it_is_used() {
    let (folder, bytes) = (folder(), file());
    let entry = entry(folder.path(), "a", &bytes);
    index(&bytes, &entry, SIZES);
    let sound = fs::read(saved(&entry)).expect("it reads");
    let number = first_number_in_second_chunk(&bytes);
    let last = *starts_in_second_chunk(&bytes).last().expect("there is one");

    for start in no_starts(&bytes) {
        for from in [Place::Number(number), Place::Record(last)] {
            forge_start(&entry, SECOND_CHUNK_AT, start);
            let lines = open(&bytes, &entry, SIZES);
            assert!(lines.progress().done, "nothing was read yet");
            let found = ask(&lines, from);
            if let Place::Number(_) = from {
                assert_eq!((found.records.len(), found.end), (0, End::Pending));
            } else {
                assert_eq!(found.records[0].start, last);
                assert_eq!(found.records[0].number, RecordNumber::Unknown);
            }
            let progress = lines.progress();
            assert_eq!((progress.done, progress.bytes), (false, 0));
            assert!(!saved(&entry).exists());

            lines.index(&Cancel::new()).expect("it reads");
            check(&lines, &bytes, 0).expect("every lookup is right");
            assert_eq!(fs::read(saved(&entry)).expect("it reads"), sound);
        }
    }
}

#[test]
fn a_forged_index_is_thrown_away_while_the_new_part_is_read() {
    let (folder, bytes) = (folder(), file());
    let entry = entry(folder.path(), "a", &bytes);
    index(&bytes, &entry, SIZES);
    forge_start(&entry, SECOND_CHUNK_AT, no_starts(&bytes)[0]);
    let lines = open(&bytes, &entry, SIZES);

    let (blocked, is_blocked) = mpsc::channel();
    let (go_on, may_go_on) = mpsc::channel::<()>();
    let gate = Mutex::new(Some(may_go_on));
    let longer = [&bytes[..], &bytes].concat();
    let source = Watched::new(longer.clone(), move |_, _| {
        // Only the first read of the index waits.
        if rayon::current_thread_index().is_some()
            && let Some(gate) = gate.lock().expect("no thread panicked").take()
        {
            blocked.send(()).expect("the test waits");
            // An error means that the test is over.
            let _ = gate.recv();
        }
        Ok(())
    });
    lines.grow(source, identity(&longer));
    thread::scope(|scope| {
        let index = scope.spawn(|| lines.index(&Cancel::new()));
        is_blocked.recv_timeout(MINUTE).expect("the index reads");
        let number = first_number_in_second_chunk(&bytes);
        let found = ask(&lines, Place::Number(number));
        drop(go_on);
        assert_eq!(found.end, End::Pending);
        index
            .join()
            .expect("the thread ends")
            .expect("the index is built");
    });
    check(&lines, &longer, 0).expect("every lookup is right");
}

#[test]
fn the_oldest_go_first() {
    let (folder, bytes) = (folder(), file());
    let [a, b, c, d] = ["a", "b", "c", "d"].map(|name| entry(folder.path(), name, &bytes));
    index(&bytes, &a, SIZES);
    let one = fs::metadata(saved(&a)).expect("it is there").len();
    let sizes = Sizes {
        cache_max_bytes: 3 * one,
        ..SIZES
    };
    index(&bytes, &b, sizes);
    index(&bytes, &c, sizes);
    make_older(&saved(&a), 30 * MINUTE);
    make_older(&saved(&b), 20 * MINUTE);
    make_older(&saved(&c), 10 * MINUTE);
    // `a` was saved first, but it is used now.
    assert!(open(&bytes, &a, sizes).progress().done);
    index(&bytes, &d, sizes);
    let there = [a, b, c, d].map(|entry| saved(&entry).exists());
    assert_eq!(there, [true, false, true, true]);
}

#[test]
fn an_index_larger_than_the_cache_is_not_saved() {
    let (folder, bytes) = (folder(), file());
    let entry = entry(folder.path(), "a", &bytes);
    let sizes = Sizes {
        cache_max_bytes: 100,
        ..SIZES
    };
    index(&bytes, &entry, sizes);
    assert!(!saved(&entry).exists());
}

#[test]
fn foreign_files_stay() {
    let (folder, bytes) = (folder(), file());
    let entry = entry(folder.path(), "a", &bytes);
    index(&bytes, &entry, SIZES);
    let one = fs::metadata(saved(&entry)).expect("it is there").len();
    let note = entry.folder.join("note.txt");
    fs::write(&note, vec![b'n'; 5_000]).expect("it writes");
    make_older(&note, 600 * MINUTE);

    let other = self::entry(folder.path(), "b", &bytes);
    let sizes = Sizes {
        cache_max_bytes: one,
        ..SIZES
    };
    index(&bytes, &other, sizes);
    assert!(!saved(&entry).exists(), "there is room for one index only");
    assert!(saved(&other).exists());
    assert!(note.exists());
}

#[test]
fn temporary_files_of_a_crash_are_deleted() {
    let (folder, bytes) = (folder(), file());
    let entry = entry(folder.path(), "a", &bytes);
    fs::create_dir_all(&entry.folder).expect("a folder");
    let [old, new] = ["1-0.tmp", "2-0.tmp"].map(|end| saved(&entry).with_extension(end));
    fs::write(&old, b"half").expect("it writes");
    fs::write(&new, b"half").expect("it writes");
    make_older(&old, 61 * MINUTE);
    index(&bytes, &entry, SIZES);
    assert!(!old.exists());
    assert!(new.exists(), "another process may still write it");
}

#[test]
fn an_unusable_folder_is_no_error() {
    let (folder, bytes) = (folder(), file());
    let entry = entry(folder.path(), "a", &bytes);
    fs::write(&entry.folder, b"a file").expect("it writes");
    let lines = open(&bytes, &entry, SIZES);
    lines.index(&Cancel::new()).expect("it reads");
    assert!(lines.progress().done);
    assert_eq!(fs::read(&entry.folder).expect("it reads"), b"a file");
}

#[test]
fn a_small_file_is_not_saved() {
    let folder = folder();
    let limit = usize::try_from(KIB).expect("it is small");
    let bytes = &file()[..limit];
    let below = entry(folder.path(), "a", &bytes[1..]);
    index(&bytes[1..], &below, SIZES);
    assert!(!saved(&below).exists());
    let at = entry(folder.path(), "a", bytes);
    index(bytes, &at, SIZES);
    assert!(saved(&at).exists());
}

#[test]
fn a_grown_file_is_saved_with_its_new_identity() {
    let (folder, bytes) = (folder(), file());
    let old = &bytes[..1_100];
    let entry_before = entry(folder.path(), "a", old);
    let lines = open(old, &entry_before, SIZES);
    lines.index(&Cancel::new()).expect("it reads");
    lines.grow(Arc::new(bytes.clone()), identity(&bytes));
    lines.index(&Cancel::new()).expect("it reads");
    drop(lines);
    let lines = open(&bytes, &entry(folder.path(), "a", &bytes), SIZES);
    assert!(lines.progress().done);
    check(&lines, &bytes, 0).expect("every lookup is right");
}

/// Worked out with the program of phase 1. All other tests of the cache above are
/// those of phase 1 too.
#[test]
fn the_cache_is_as_before() {
    let (folder, bytes) = (folder(), file());
    let entry = CacheEntry {
        // The same on every system.
        file: PathBuf::from("a"),
        ..entry(folder.path(), "a", &bytes)
    };
    index(&bytes, &entry, SIZES);
    let content = fs::read(saved(&entry)).expect("it reads");
    let hash = Sha256::digest(&content);
    let hash: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(
        (content.len(), &*hash),
        (
            401,
            "75ee13f90808eb8707c3680f7d4b2a67e605623d86a59906dfd92d039cbd8b35"
        )
    );
}

/// The folder of a file in a session, sealed with a secret of these bytes.
fn session(folder: &Path, name: &str, secret: u8) -> IndexFolder {
    let folder = folder.join(name);
    fs::create_dir_all(&folder).expect("a folder");
    IndexFolder::new(folder.join("9c1e5b0a77d2f413"), Seal::new([secret; 32]))
}

fn kept_in(folder: &IndexFolder, bytes: &[u8]) -> Kept {
    Kept::Session {
        folder: folder.clone(),
        identity: identity(bytes),
    }
}

fn open_in(folder: &IndexFolder, bytes: &[u8]) -> Lines {
    let kept = kept_in(folder, bytes);
    Lines::with_sizes(Arc::new(bytes.to_vec()), 0, Some(kept), SIZES)
}

fn index_in(folder: &IndexFolder, bytes: &[u8]) {
    let lines = open_in(folder, bytes);
    assert!(!lines.progress().done, "it is there already");
    lines.index(&Cancel::new()).expect("it reads");
}

fn is_saved(folder: &IndexFolder) -> bool {
    folder.record_index(&ContainerPath::File).is_some()
}

#[test]
fn a_session_keeps_small_files() {
    let folder = folder();
    let limit = usize::try_from(MIB).expect("it is small");
    let bytes = b"{\"a\":1}\n".repeat(limit / 8 + 1);
    for (name, length, is_kept) in [("a", limit - 1, false), ("b", limit, true)] {
        let bytes = &bytes[..length];
        let folder = session(folder.path(), name, 1);
        let open = || Lines::new(Arc::new(bytes.to_vec()), 0, Some(kept_in(&folder, bytes)));
        let lines = open();
        assert!(!lines.progress().done);
        lines.index(&Cancel::new()).expect("it reads");
        assert_eq!(is_saved(&folder), is_kept);
        assert_eq!(folder.identity(), is_kept.then(|| identity(bytes)));
        assert_eq!(open().progress().done, is_kept);
    }
}

#[test]
fn a_session_index_needs_the_seal() {
    let (folder, bytes) = (folder(), file());
    let own = session(folder.path(), "a", 1);
    index_in(&own, &bytes);
    let path = own.path().join("4f53cda18c2baa0c.index");
    let sound = fs::read(&path).expect("it reads");
    let is_built_again = |what: &str| {
        // As a new run opens it.
        let own = session(folder.path(), "a", 1);
        let lines = open_in(&own, &bytes);
        assert!(!lines.progress().done, "{what} is believed");
        assert!(!path.exists(), "{what} is still there");
        lines.index(&Cancel::new()).expect("it reads");
        check(&lines, &bytes, 0).expect("every lookup is right");
        assert_eq!(fs::read(&path).expect("it reads"), sound);
        assert!(open_in(&own, &bytes).progress().done);
    };

    let other = session(folder.path(), "b", 2);
    index_in(&other, &bytes);
    let foreign = other.path().join("4f53cda18c2baa0c.index");
    fs::copy(foreign, &path).expect("it is copied");
    is_built_again("an index with another secret");

    let entry = entry(folder.path(), "a", &bytes);
    index(&bytes, &entry, SIZES);
    fs::copy(saved(&entry), &path).expect("it is copied");
    is_built_again("an index of the cache");

    // The checksum of the cache does not make it sound.
    let content = &sound[..sound.len() - 32];
    fs::write(&path, [content, &Sha256::digest(content)[..]].concat()).expect("it writes");
    is_built_again("an index with a checksum");

    fs::write(&path, &sound[..sound.len() - 1]).expect("it writes");
    is_built_again("half an index");
}

#[test]
fn another_state_of_the_file_is_not_used() {
    let (folder, bytes) = (folder(), file());
    let own = session(folder.path(), "a", 1);
    index_in(&own, &bytes);
    let mut other = identity(&bytes);
    other.modified += Duration::from_nanos(100);
    let kept = Kept::Session {
        folder: own.clone(),
        identity: other.clone(),
    };
    let lines = Lines::with_sizes(Arc::new(bytes.clone()), 0, Some(kept), SIZES);
    assert!(!lines.progress().done);
    // It is sound, so it stays until the next one takes its place.
    assert!(is_saved(&own));
    lines.index(&Cancel::new()).expect("it reads");
    assert_eq!(own.identity(), Some(other));
    assert!(!open_in(&own, &bytes).progress().done);
}

#[test]
fn an_index_goes_on_after_growth() {
    let folder = folder();
    for (name, old, more) in [
        ("a", file(), file()),
        // The last line goes on.
        (
            "b",
            [&file()[..], b"half a"].concat(),
            [b" line\n", &file()[..]].concat(),
        ),
        ("c", [&file()[..], b"half a"].concat(), b" line".to_vec()),
    ] {
        let own = session(folder.path(), name, 1);
        index_in(&own, &old);
        let bytes = [&old[..], &more].concat();
        let reads = Arc::new(Mutex::new(Vec::new()));
        let source = Watched::new(bytes.clone(), {
            let reads = Arc::clone(&reads);
            move |offset, _| {
                reads.lock().expect("no thread panicked").push(offset);
                Ok(())
            }
        });
        let before = FirstBytes::new(source.clone(), old.size());
        let kept = kept_in(&own, &old);
        let lines = Lines::with_sizes(Arc::new(before), 0, Some(kept), SIZES);
        assert!(lines.progress().done, "the old index is not used");
        lines.grow(source, identity(&bytes));
        assert!(!lines.progress().done);
        lines.index(&Cancel::new()).expect("it reads");
        let first = reads
            .lock()
            .expect("no thread panicked")
            .iter()
            .min()
            .copied();
        // Only whether the last old byte ends a line.
        assert_eq!(first, Some(old.size() - 1));
        check(&lines, &bytes, 0).expect("every lookup is right");
        assert_eq!(own.identity(), Some(identity(&bytes)));
        let lines = open_in(&own, &bytes);
        assert!(lines.progress().done);
        check(&lines, &bytes, 0).expect("every lookup is right");
    }
}

#[test]
fn an_open_file_is_kept_from_now_on() {
    let (folder, bytes) = (folder(), file());

    // A complete one, in one folder and then in another.
    let [one, two] = ["a", "b"].map(|name| session(folder.path(), name, 1));
    let lines = Lines::with_sizes(Arc::new(bytes.clone()), 0, None, SIZES);
    lines.index(&Cancel::new()).expect("it reads");
    lines.keep_in(kept_in(&one, &bytes));
    assert!(is_saved(&one));
    assert_eq!(one.identity(), Some(identity(&bytes)));
    lines.keep_in(kept_in(&two, &bytes));
    assert!(is_saved(&one) && is_saved(&two));
    let longer = [&bytes[..], &bytes].concat();
    lines.grow(Arc::new(longer.clone()), identity(&longer));
    // Not saved at once, because it is not complete.
    lines.keep_in(kept_in(&two, &longer));
    assert_eq!(two.identity(), Some(identity(&bytes)));
    lines.index(&Cancel::new()).expect("it reads");
    assert_eq!(one.identity(), Some(identity(&bytes)));
    assert_eq!(two.identity(), Some(identity(&longer)));
    assert!(open_in(&one, &bytes).progress().done);
    assert!(open_in(&two, &longer).progress().done);

    // One that is still built.
    let three = session(folder.path(), "c", 1);
    let (blocked, is_blocked) = mpsc::channel();
    let (go_on, may_go_on) = mpsc::channel::<()>();
    let gate = Mutex::new(Some(may_go_on));
    let source = Watched::new(bytes.clone(), move |_, _| {
        if let Some(gate) = gate.lock().expect("no thread panicked").take() {
            blocked.send(()).expect("the test waits");
            // An error means that the test is over.
            let _ = gate.recv();
        }
        Ok(())
    });
    let lines = Lines::with_sizes(source, 0, None, SIZES);
    thread::scope(|scope| {
        let index = scope.spawn(|| lines.index(&Cancel::new()));
        is_blocked.recv_timeout(MINUTE).expect("the index reads");
        lines.keep_in(kept_in(&three, &bytes));
        let was_saved = is_saved(&three);
        drop(go_on);
        assert!(!was_saved);
        index
            .join()
            .expect("the thread ends")
            .expect("the index is built");
    });
    assert!(is_saved(&three));
    assert!(open_in(&three, &bytes).progress().done);
}

#[test]
fn a_growing_file_is_saved_once_a_minute() {
    let (folder, whole) = (folder(), file().repeat(3));
    let own = session(folder.path(), "a", 1);
    let start = Instant::now();
    let passed = Arc::new(Mutex::new(Duration::ZERO));
    let set_clock = |to| *passed.lock().expect("no thread panicked") = to;
    let part = |end: usize| &whole[..end];
    let mut lines = open_in(&own, part(2_000));
    lines.clock = Box::new({
        let passed = Arc::clone(&passed);
        move || start + *passed.lock().expect("no thread panicked")
    });
    lines.index(&Cancel::new()).expect("it reads");
    let grow = |end: usize| {
        lines.grow(Arc::new(part(end).to_vec()), identity(part(end)));
        lines.index(&Cancel::new()).expect("it reads");
        assert!(lines.progress().done);
        own.identity().expect("it was saved").size
    };
    for step in 1..=10_u32 {
        set_clock(SESSION_INDEX_SAVE_INTERVAL / 11 * step);
        assert_eq!(grow(2_000 + 10 * step as usize), 2_000);
    }
    set_clock(SESSION_INDEX_SAVE_INTERVAL);
    assert_eq!(grow(2_200), 2_200);
    assert!(open_in(&own, part(2_200)).progress().done);
    // From then on it counts anew.
    set_clock(2 * SESSION_INDEX_SAVE_INTERVAL - Duration::from_nanos(1));
    assert_eq!(grow(2_300), 2_200);

    // Before the file is closed.
    lines.keep_in(kept_in(&own, part(2_300)));
    assert_eq!(own.identity(), Some(identity(part(2_300))));
    assert!(open_in(&own, part(2_300)).progress().done);
}

/// A file that stops growing has to be saved, too: somebody comes back for it.
#[test]
fn an_unsaved_growth_is_due() {
    let (folder, whole) = (folder(), file().repeat(3));
    let own = session(folder.path(), "a", 1);
    let start = Instant::now();
    let passed = Arc::new(Mutex::new(Duration::ZERO));
    let set_clock = |to| *passed.lock().expect("no thread panicked") = to;
    let part = |end: usize| &whole[..end];
    let lines = open_in(&own, part(2_000)).timed_by({
        let passed = Arc::clone(&passed);
        move || start + *passed.lock().expect("no thread panicked")
    });
    let index = || lines.index(&Cancel::new()).expect("it reads");
    assert_eq!(lines.save_due(), None, "nothing is complete");
    index();
    assert_eq!(lines.save_due(), None, "it is saved");
    set_clock(SESSION_INDEX_SAVE_INTERVAL / 4);
    lines.grow(Arc::new(part(2_100).to_vec()), identity(part(2_100)));
    assert_eq!(lines.save_due(), None, "nothing is complete");
    index();
    let left = SESSION_INDEX_SAVE_INTERVAL - SESSION_INDEX_SAVE_INTERVAL / 4;
    assert_eq!(lines.save_due(), Some(left));
    set_clock(2 * SESSION_INDEX_SAVE_INTERVAL);
    assert_eq!(lines.save_due(), Some(Duration::ZERO));
    index();
    assert_eq!(own.identity(), Some(identity(part(2_100))));
    assert_eq!(lines.save_due(), None);

    // Nothing is kept of it.
    let lines = Lines::with_sizes(Arc::new(part(2_000).to_vec()), 0, None, SIZES);
    lines.index(&Cancel::new()).expect("it reads");
    assert_eq!(lines.save_due(), None);
}

#[test]
fn nothing_else_in_a_session_is_removed() {
    let (folder, bytes) = (folder(), file());
    let own = session(folder.path(), "a", 1);
    fs::create_dir(own.path()).expect("a folder");
    let others = [
        "0123456789abcdef.index",
        "note.txt",
        "fedcba9876543210.index.tmp",
    ];
    for name in others {
        let path = own.path().join(name);
        fs::write(&path, vec![b'n'; 5_000]).expect("it writes");
        make_older(&path, 600 * MINUTE);
    }
    let kept = Some(kept_in(&own, &bytes));
    let sizes = Sizes {
        // The limit of the cache is not that of a session.
        cache_max_bytes: 1,
        ..SIZES
    };
    let lines = Lines::with_sizes(Arc::new(bytes.clone()), 0, kept, sizes);
    lines.index(&Cancel::new()).expect("it reads");
    assert!(is_saved(&own));
    for name in others {
        assert!(own.path().join(name).exists(), "{name} is gone");
    }
}

#[test]
fn a_forged_start_in_a_session_is_noticed() {
    let (folder, bytes) = (folder(), file());
    let own = session(folder.path(), "a", 1);
    index_in(&own, &bytes);
    // The seal is right, as after a fault of the program.
    let path = own.path().join("4f53cda18c2baa0c.index");
    let mut content = fs::read(&path).expect("it reads");
    content.truncate(content.len() - 32);
    content[SECOND_CHUNK_AT + 4] = no_starts(&bytes)[0];
    let seal = own
        .seal()
        .within("records", "4f53cda18c2baa0c")
        .of(&content);
    fs::write(&path, [&content[..], &seal].concat()).expect("it writes");
    let lines = open_in(&own, &bytes);
    assert!(lines.progress().done, "nothing was read yet");
    let number = first_number_in_second_chunk(&bytes);
    assert_eq!(ask(&lines, Place::Number(number)).end, End::Pending);
    assert!(!is_saved(&own));
    lines.index(&Cancel::new()).expect("it reads");
    check(&lines, &bytes, 0).expect("every lookup is right");
    assert!(open_in(&own, &bytes).progress().done);
}

/// Lines of 64 KiB, made up while they are read.
struct LongLines(u64);

impl ReadAt for LongLines {
    fn size(&self) -> u64 {
        self.0
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let left = usize::try_from(self.0.saturating_sub(offset)).expect("it is small");
        let count = left.min(buffer.len());
        buffer[..count].fill(b'a');
        let line = 64 * KIB;
        let first = (line - 1 - offset % line) as usize;
        for newline in (first..count).step_by(line as usize) {
            buffer[newline] = b'\n';
        }
        Ok(count)
    }
}

/// The sizes are those of the program, not of a test.
#[test]
fn the_cache_keeps_large_files() {
    let folder = folder();
    for (name, size, is_kept) in [
        ("a", CACHED_INDEX_MIN_FILE_BYTES - 1, false),
        ("b", CACHED_INDEX_MIN_FILE_BYTES, true),
    ] {
        let mut entry = entry(folder.path(), name, b"");
        entry.identity.size = size;
        let open = || {
            Lines::new(
                Arc::new(LongLines(size)),
                0,
                Some(Kept::Cache(entry.clone())),
            )
        };
        let lines = open();
        assert!(!lines.progress().done);
        lines.index(&Cancel::new()).expect("it reads");
        assert_eq!(saved(&entry).exists(), is_kept);
        let again = open().progress();
        assert_eq!((again.done, again.records == 4_096), (is_kept, is_kept));
    }
}

#[test]
fn an_identity_of_another_size_saves_nothing() {
    let (folder, bytes) = (folder(), file());
    let larger = [&bytes[..], b"x"].concat();
    let own = session(folder.path(), "a", 1);
    let lines = Lines::with_sizes(Arc::new(bytes.clone()), 0, None, SIZES);
    lines.index(&Cancel::new()).expect("it reads");
    // As when the file grows while the caller asks for its identity.
    lines.keep_in(kept_in(&own, &larger));
    lines.index(&Cancel::new()).expect("it reads");
    assert!(!own.path().exists());
    // The next growth puts it right.
    lines.grow(Arc::new(larger.clone()), identity(&larger));
    lines.index(&Cancel::new()).expect("it reads");
    assert_eq!(own.identity(), Some(identity(&larger)));
}

#[test]
fn runs_count_only_for_a_file_that_has_grown() {
    let (folder, old) = (folder(), file());
    let size = old.size();
    let longer = [&old[..], &old].concat();
    let longest = [&longer[..], &old].concat();
    // What an earlier run has left.
    let earlier = |name| {
        let own = session(folder.path(), name, 1);
        index_in(&own, &old);
        let stamp = own.stamp().expect("it writes");
        assert!(own.believes(stamp, size));
        (session(folder.path(), name, 1), stamp)
    };

    // The file has grown, once before this run and once in it.
    let (own, stamp) = earlier("grown");
    let lines = open_in(&own, &old);
    let this = own.stamp().expect("it writes");
    lines.grow(Arc::new(longer.clone()), identity(&longer));
    lines.index(&Cancel::new()).expect("it reads");
    assert!(own.believes(stamp, size) && !own.believes(stamp, size + 1));
    assert!(own.believes(this, longer.size()));
    // This growth is saved only when the file is closed.
    lines.grow(Arc::new(longest.clone()), identity(&longest));
    lines.index(&Cancel::new()).expect("it reads");
    assert_eq!(own.identity(), Some(identity(&longer)));
    lines.keep_in(kept_in(&own, &longest));
    assert_eq!(own.identity(), Some(identity(&longest)));
    assert!(own.believes(stamp, size));
    assert!(own.believes(this, longest.size()));

    // Another file of the same size, and a larger one, in a folder that nobody has
    // cleared.
    let mut other = old.clone();
    other[0] = b'y';
    for (name, bytes) in [("other", &other), ("larger", &longer)] {
        let (own, stamp) = earlier(name);
        let this = own.stamp().expect("it writes");
        let mut identity = identity(bytes);
        identity.tail = [9; 32];
        let kept = Kept::Session {
            folder: own.clone(),
            identity: identity.clone(),
        };
        let lines = Lines::with_sizes(Arc::new(bytes.clone()), 0, None, SIZES);
        lines.index(&Cancel::new()).expect("it reads");
        lines.keep_in(kept);
        for own in [own, session(folder.path(), name, 1)] {
            assert_eq!(own.identity(), Some(identity.clone()));
            assert!(!own.believes(stamp, 0), "{name}: an old run counts");
            assert!(!own.believes(this, 0), "{name}: this run counts");
            let new = own.stamp().expect("it writes");
            assert!(new != this && own.believes(new, bytes.size()));
        }
    }
}
