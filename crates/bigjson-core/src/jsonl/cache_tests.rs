//! The index that is kept between runs.

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};
use tempfile::TempDir;

use super::cache::file_name;
use super::property_tests::check;
use super::test_sources::Watched;
use super::{CacheEntry, Lines, Sizes};
use crate::cancel::Cancel;
use crate::container::{Container, Direction, End, Found, Place, Query};
use crate::limits::KIB;
use crate::record::RecordNumber;
use crate::source::{Identity, ReadAt};

const SIZES: Sizes = Sizes {
    chunk_bytes: 64,
    read_bytes: 64,
    cached_min_bytes: KIB,
    cache_max_bytes: 64 * KIB,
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
    Lines::with_sizes(Arc::new(bytes.to_vec()), 0, Some(entry.clone()), sizes)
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
    let lines = Lines::with_sizes(source, 0, Some(entry), SIZES);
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
        let open = || Lines::with_sizes(Arc::new(bytes.clone()), first, Some(entry.clone()), SIZES);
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
