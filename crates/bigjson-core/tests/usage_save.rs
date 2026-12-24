//! How a caller uses `save::export`: records of a container become a new file,
//! as lines or as an array.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Direction, End, Place, Query, Record};
use bigjson_core::doc::Containers;
use bigjson_core::error::Error;
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::FileKind;
use bigjson_core::limits::{GIB, MIB};
use bigjson_core::record::RecordNumber;
use bigjson_core::save::{Exported, Matching, export};
use bigjson_core::source::ReadAt;
use proptest::prelude::*;
use serde_json::Value;
use tempfile::TempDir;

mod generated;

/// What [`List`] does before each answer. It gets the number of the question,
/// from 1.
type Before<'a> = Box<dyn FnMut(usize) -> Result<(), Error> + 'a>;

/// Stands in for a pass: a list of records, some at a time.
struct List<'a> {
    batches: VecDeque<Vec<Record>>,
    asked: usize,
    before: Before<'a>,
}

impl<'a> List<'a> {
    fn new(records: &[Record], at_a_time: usize) -> Self {
        Self {
            batches: records.chunks(at_a_time).map(<[_]>::to_vec).collect(),
            asked: 0,
            before: Box::new(|_| Ok(())),
        }
    }

    fn before(mut self, before: impl FnMut(usize) -> Result<(), Error> + 'a) -> Self {
        self.before = Box::new(before);
        self
    }
}

impl Matching for List<'_> {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        self.asked += 1;
        (self.before)(self.asked)?;
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(self.batches.pop_front())
    }
}

/// A folder of its own for the target.
struct Folder {
    folder: TempDir,
}

impl Folder {
    fn new() -> Self {
        Self {
            folder: tempfile::tempdir().expect("a temporary folder"),
        }
    }

    fn at(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// What is in it, sorted.
    fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(self.folder.path()).expect("the folder");
        let mut names: Vec<String> = entries
            .map(|entry| entry.expect("an entry").file_name())
            .map(|name| name.into_string().expect("UTF-8"))
            .collect();
        names.sort();
        names
    }

    /// The same with the content of each file.
    fn files(&self) -> Vec<(String, String)> {
        let names = self.names().into_iter();
        names
            .map(|name| {
                let content = read_text(&self.at(&name));
                (name, content)
            })
            .collect()
    }
}

fn lines(bytes: impl ReadAt + 'static) -> Arc<dyn Container> {
    Arc::new(Lines::new(Arc::new(bytes), 0, None))
}

fn document(text: &[u8]) -> Arc<dyn Container> {
    let root = Containers::new()
        .document(Arc::new(text.to_vec()), 0)
        .expect("it opens");
    root.index(&Cancel::new()).expect("it reads");
    root
}

/// All records of a container.
fn all(container: &dyn Container) -> Vec<Record> {
    let cancel = Cancel::new();
    let mut records: Vec<Record> = Vec::new();
    loop {
        let last = records.last().map(|record| record.start);
        let found = container
            .records(
                &Query {
                    from: last.map_or(Place::Offset(0), Place::Record),
                    direction: Direction::Forward,
                    count: 1_000,
                    inclusive: last.is_none(),
                },
                &cancel,
            )
            .expect("it reads");
        records.extend(found.records);
        match found.end {
            End::More => {}
            End::End => return records,
            End::Pending => panic!("the index is complete"),
        }
    }
}

/// Exports all records and gives the bytes of the new file.
fn exported(container: &dyn Container, format: FileKind) -> (Exported, Vec<u8>) {
    let folder = Folder::new();
    let target = folder.at("out");
    let mut matches = List::new(&all(container), 3);
    let done = export(
        container,
        &mut matches,
        format,
        &target,
        false,
        &Cancel::new(),
    );
    let done = done.expect("it is written");
    (done, fs::read(&target).expect("the file is there"))
}

const FIVE: &[u8] = b"{\"a\": 1}\r\n[2]\r\n{\"broken\r\n\"4\"\r\n5";

#[test]
fn write_lines() {
    let (done, bytes) = exported(&*lines(FIVE.to_vec()), FileKind::Jsonl);
    assert_eq!(
        String::from_utf8_lossy(&bytes),
        "{\"a\": 1}\n[2]\n{\"broken\n\"4\"\n5\n"
    );
    let expected = Exported {
        records: 5,
        skipped: 0,
    };
    assert_eq!(done, expected);
}

#[test]
fn write_an_array() {
    let (done, bytes) = exported(&*lines(FIVE.to_vec()), FileKind::Json);
    assert_eq!(
        String::from_utf8_lossy(&bytes),
        "[\n{\"a\": 1},\n[2],\n\"4\",\n5\n]\n"
    );
    let items: Value = serde_json::from_slice(&bytes).expect("it is valid");
    assert_eq!(items, serde_json::json!([{ "a": 1 }, [2], "4", 5]));
    let expected = Exported {
        records: 4,
        skipped: 1,
    };
    assert_eq!(done, expected);
}

#[test]
fn an_empty_export() {
    let nothing = lines(Vec::new());
    let none = Exported {
        records: 0,
        skipped: 0,
    };
    assert_eq!(exported(&*nothing, FileKind::Jsonl), (none, b"".to_vec()));
    assert_eq!(
        exported(&*nothing, FileKind::Json),
        (none, b"[]\n".to_vec())
    );
    // Nothing that is left is as good as nothing that was given.
    let broken = lines(b"{\n]\n".to_vec());
    let skipped = Exported {
        records: 0,
        skipped: 2,
    };
    assert_eq!(
        exported(&*broken, FileKind::Json),
        (skipped, b"[]\n".to_vec())
    );
}

#[test]
fn records_over_several_lines_get_one() {
    let value = serde_json::json!([
        { "a": [1, 2, { "b": "x\ny" }], "c": null },
        [],
        [[1], [2, 3]],
        "text",
    ]);
    for line_end in ["\n", "\r\n"] {
        let text = serde_json::to_string_pretty(&value).expect("a text");
        let list = document(text.replace('\n', line_end).as_bytes());
        let (done, bytes) = exported(&*list, FileKind::Jsonl);
        let text = String::from_utf8(bytes).expect("UTF-8");
        let read: Vec<Value> = text
            .strip_suffix('\n')
            .expect("a line end")
            .split('\n')
            .map(|line| serde_json::from_str(line).expect("one record"))
            .collect();
        assert_eq!(Value::from(read), value);
        assert_eq!(done.records, 4);
    }
    // The members of an object are their values, without the names.
    let object = document(b"{\"a\": [1,\n2], \"b\": 3}");
    assert_eq!(exported(&*object, FileKind::Jsonl).1, b"[1, 2]\n3\n");
    assert_eq!(exported(&*object, FileKind::Json).1, b"[\n[1,\n2],\n3\n]\n");
}

#[test]
fn a_broken_member_of_a_document_stays_one_line() {
    let object = document(b"{\"a\": [\n\"x\xffy\"\n], \"b\": 1}");
    let (done, bytes) = exported(&*object, FileKind::Jsonl);
    assert_eq!(bytes, b"[ \"x\xffy\" ]\n1\n");
    assert_eq!((done.records, done.skipped), (2, 0));
    let (done, bytes) = exported(&*object, FileKind::Json);
    assert_eq!(bytes, b"[\n1\n]\n");
    assert_eq!((done.records, done.skipped), (1, 1));
}

#[test]
fn a_large_broken_record_leaves_no_trace() {
    let large = |end: &str| {
        let items = "1234567,".repeat(700_000);
        format!("[{items}\"ä\",{end}")
    };
    // A character of two bytes and an escape can lie at the end of a piece.
    let texts = format!("[{}0]", "\"ää\\u00e4\",".repeat(400_000));
    assert!(texts.len() as u64 > 4 * MIB);
    let source = [
        "1",
        &large("}"),
        "2",
        &large("8]"),
        &large("\"cut"),
        &texts,
        "3",
    ]
    .join("\n");
    let container = lines(source.into_bytes());
    let (done, bytes) = exported(&*container, FileKind::Json);
    let expected = ["1", "2", &large("8]"), &texts, "3"].join(",\n");
    assert!(bytes == format!("[\n{expected}\n]\n").into_bytes());
    assert_eq!((done.records, done.skipped), (5, 2));

    // As lines everything stays.
    let (done, bytes) = exported(&*container, FileKind::Jsonl);
    assert_eq!(bytes.iter().filter(|&&byte| byte == b'\n').count(), 7);
    assert_eq!((done.records, done.skipped), (7, 0));
}

#[test]
fn a_record_without_an_end_is_a_fault() {
    let container = lines(FIVE.to_vec());
    let mut records = all(&*container);
    records[1].text_end = None;
    let folder = Folder::new();
    let result = export(
        &*container,
        &mut List::new(&records, 10),
        FileKind::Jsonl,
        &folder.at("out"),
        false,
        &Cancel::new(),
    );
    assert!(matches!(result, Err(Error::Fault)), "{result:?}");
    assert!(folder.names().is_empty());
}

/// A text of one long string, made when it is read.
struct Long {
    size: u64,
    largest_read: Arc<AtomicUsize>,
}

impl ReadAt for Long {
    fn size(&self) -> u64 {
        self.size
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        self.largest_read.fetch_max(buffer.len(), Ordering::Relaxed);
        let left = usize::try_from(self.size - offset).unwrap_or(usize::MAX);
        let count = buffer.len().min(left);
        buffer[..count].fill(b'a');
        if offset == 0 && count > 0 {
            buffer[0] = b'"';
        }
        if count == left && count > 0 {
            buffer[count - 1] = b'"';
        }
        Ok(count)
    }
}

/// A number of `/proc/self/status` in bytes. Only Linux tells it.
fn memory(name: &str) -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|line| line.strip_prefix(name))?;
    let kib = line.trim_start_matches(':').trim().strip_suffix(" kB")?;
    Some(kib.parse::<u64>().expect("a number") * 1024)
}

/// Exports [`FIVE`] as lines, in two parts, with `before` in between.
fn export_five<'a>(
    target: &Path,
    overwrite: bool,
    cancel: &Cancel,
    before: impl FnMut(usize) -> Result<(), Error> + 'a,
) -> Result<Exported, Error> {
    let container = lines(FIVE.to_vec());
    let mut matches = List::new(&all(&*container), 3).before(before);
    export(
        &*container,
        &mut matches,
        FileKind::Jsonl,
        target,
        overwrite,
        cancel,
    )
}

fn never(_: usize) -> Result<(), Error> {
    panic!("nothing is asked before the target is looked at");
}

const FIVE_LINES: &str = "{\"a\": 1}\n[2]\n{\"broken\n\"4\"\n5\n";

/// Whether the message asks about this name.
fn assert_exists(result: &Result<Exported, Error>, name: &str) {
    match result {
        Err(Error::Exists { path }) => assert_eq!(path, Path::new(name)),
        other => panic!("{other:?}"),
    }
}

fn assert_not_written(result: &Result<Exported, Error>, target: &Path) {
    match result {
        Err(Error::Write { path, .. }) => assert_eq!(path, target),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_existing_file_is_not_touched() {
    let folder = Folder::new();
    let target = folder.at("a.jsonl");
    fs::write(&target, "old").expect("a file");
    let result = export_five(&target, false, &Cancel::new(), never);
    assert_exists(&result, "a.jsonl");
    assert_eq!(folder.files(), [("a.jsonl".to_owned(), "old".to_owned())]);
}

#[test]
fn a_file_that_appears_meanwhile_is_not_replaced() {
    let folder = Folder::new();
    let target = folder.at("a.jsonl");
    let result = export_five(&target, false, &Cancel::new(), |asked| {
        if asked == 2 {
            fs::write(&target, "new").expect("a file");
        }
        Ok(())
    });
    assert_exists(&result, "a.jsonl");
    assert_eq!(folder.files(), [("a.jsonl".to_owned(), "new".to_owned())]);
}

#[test]
fn an_existing_file_is_replaced() {
    let folder = Folder::new();
    let target = folder.at("a.jsonl");
    fs::write(&target, "old, and longer than what comes".repeat(10)).expect("a file");
    #[cfg(unix)]
    for mode in [0o600, 0o640, 0o666] {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&target, fs::Permissions::from_mode(mode)).expect("a mode");
        export_five(&target, true, &Cancel::new(), |_| Ok(())).expect("it is written");
        let now = fs::metadata(&target)
            .expect("the file")
            .permissions()
            .mode();
        assert_eq!(now & 0o7777, mode);
    }
    export_five(&target, true, &Cancel::new(), |_| Ok(())).expect("it is written");
    assert_eq!(
        folder.files(),
        [("a.jsonl".to_owned(), FIVE_LINES.to_owned())]
    );
    // The word to replace is no reason to fail when nothing is there.
    let other = folder.at("b.jsonl");
    export_five(&other, true, &Cancel::new(), |_| Ok(())).expect("it is written");
    assert_eq!(read_text(&other), FIVE_LINES);
}

/// Windows gives a new file the time of the one that had its name a moment ago.
#[test]
fn a_name_that_was_just_free_can_be_used_at_once() {
    let folder = Folder::new();
    let target = folder.at("a.jsonl");
    for overwrite in [false, true, false] {
        fs::write(&target, "old").expect("a file");
        fs::remove_file(&target).expect("it goes");
        export_five(&target, overwrite, &Cancel::new(), |_| Ok(())).expect("it is written");
        assert_eq!(folder.names(), ["a.jsonl"]);
        assert_eq!(read_text(&target), FIVE_LINES);
        fs::remove_file(&target).expect("it goes");
    }
}

#[cfg(unix)]
#[test]
fn a_new_file_has_the_permission_bits_of_every_new_file() {
    use std::os::unix::fs::PermissionsExt;

    let folder = Folder::new();
    let [usual, target] = ["usual", "a.jsonl"].map(|name| folder.at(name));
    fs::write(&usual, "").expect("a file");
    export_five(&target, false, &Cancel::new(), |_| Ok(())).expect("it is written");
    let [usual, target] =
        [usual, target].map(|path| fs::metadata(path).expect("the file").permissions().mode());
    assert_eq!(target, usual);
}

#[test]
fn the_name_is_given_at_the_end() {
    let folder = Folder::new();
    let target = folder.at("a.jsonl");
    let long = "n".repeat(240);
    for (name, overwrite) in [("a.jsonl", false), ("a.jsonl", true), (&long, false)] {
        let target = folder.at(name);
        let before = folder.files();
        let mut looked = 0;
        export_five(&target, overwrite, &Cancel::new(), |_| {
            looked += 1;
            let mut now = folder.files();
            now.retain(|(name, _)| !name.ends_with(".tmp"));
            assert_eq!(now, before);
            let temporary: Vec<_> = folder
                .names()
                .into_iter()
                .filter(|name| name.ends_with(".tmp"))
                .collect();
            assert_eq!(temporary.len(), 1);
            assert!(temporary[0].starts_with(&format!(".{}", &name[..7])));
            assert!(temporary[0].contains(".bigjson-"));
            #[cfg(unix)]
            if overwrite {
                use std::os::unix::fs::PermissionsExt;
                let facts = fs::metadata(folder.at(&temporary[0])).expect("the file");
                assert_eq!(facts.permissions().mode() & 0o7777, 0o600);
            }
            Ok(())
        })
        .expect("it is written");
        assert_eq!(looked, 3);
    }
    assert_eq!(read_text(&target), FIVE_LINES);
    assert_eq!(folder.names(), ["a.jsonl", long.as_str()]);
}

#[test]
fn a_stopped_export_leaves_nothing() {
    for overwrite in [false, true] {
        for stop_at in 1..=3 {
            let folder = Folder::new();
            let target = folder.at("a.jsonl");
            if overwrite {
                fs::write(&target, "old").expect("a file");
            }
            let before = folder.files();
            let cancel = Cancel::new();
            let result = export_five(&target, overwrite, &cancel, |asked| {
                if asked == stop_at {
                    cancel.cancel();
                }
                Ok(())
            });
            assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
            assert_eq!(folder.files(), before);
        }
    }
}

/// Gives its last records and stops the export with the same breath.
struct StopsAtTheEnd<'a>(List<'a>);

impl Matching for StopsAtTheEnd<'_> {
    fn next(&mut self, cancel: &Cancel) -> Result<Option<Vec<Record>>, Error> {
        let records = self.0.next(cancel)?;
        if records.is_none() {
            cancel.cancel();
        }
        Ok(records)
    }
}

#[test]
fn an_export_can_be_stopped_after_its_last_record() {
    let folder = Folder::new();
    let container = lines(FIVE.to_vec());
    let result = export(
        &*container,
        &mut StopsAtTheEnd(List::new(&all(&*container), 3)),
        FileKind::Json,
        &folder.at("a.json"),
        false,
        &Cancel::new(),
    );
    assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
    assert!(folder.names().is_empty());
}

#[test]
fn a_failure_leaves_nothing() {
    let folder = Folder::new();
    let target = folder.at("a.jsonl");
    for (failing, overwrite) in [(1, false), (2, false), (2, true)] {
        if overwrite {
            fs::write(&target, "old").expect("a file");
        }
        let before = folder.files();
        let result = export_five(&target, overwrite, &Cancel::new(), |asked| {
            if asked == failing {
                Err(Error::Changed)
            } else {
                Ok(())
            }
        });
        assert!(matches!(result, Err(Error::Changed)), "{result:?}");
        assert_eq!(folder.files(), before);
    }

    let target = folder.at("no").join("a.jsonl");
    for overwrite in [false, true] {
        let result = export_five(&target, overwrite, &Cancel::new(), never);
        assert_not_written(&result, &target);
        assert_eq!(folder.names(), ["a.jsonl"]);
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let closed = folder.at("closed");
        fs::create_dir(&closed).expect("a folder");
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o500)).expect("a mode");
        // These bits do not hold up root.
        if fs::write(closed.join("probe"), "").is_err() {
            let target = closed.join("a.jsonl");
            let result = export_five(&target, false, &Cancel::new(), never);
            assert_not_written(&result, &target);
            assert_eq!(fs::read_dir(&closed).expect("the folder").count(), 0);
        }
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o700)).expect("a mode");
    }
}

#[test]
fn a_file_that_got_shorter_leaves_nothing() {
    let folder = Folder::new();
    let container = lines(FIVE.to_vec());
    let mut records = all(&*container);
    // As if the file had been longer when the record was found.
    records[4].text_end = records[4].text_end.map(|end| end + 1);
    let result = export(
        &*container,
        &mut List::new(&records, 2),
        FileKind::Jsonl,
        &folder.at("a.jsonl"),
        false,
        &Cancel::new(),
    );
    assert!(matches!(result, Err(Error::Changed)), "{result:?}");
    assert!(folder.names().is_empty());
}

#[test]
fn a_target_that_is_a_folder() {
    let folder = Folder::new();
    let target = folder.at("a.jsonl");
    fs::create_dir(&target).expect("a folder");
    let result = export_five(&target, false, &Cancel::new(), never);
    assert_exists(&result, "a.jsonl");
    let result = export_five(&target, true, &Cancel::new(), never);
    assert_not_written(&result, &target);
    assert_eq!(folder.names(), ["a.jsonl"]);
    assert!(target.is_dir());
}

#[cfg(unix)]
#[test]
fn a_target_that_is_no_regular_file() {
    use std::os::unix::fs::FileTypeExt;

    let folder = Folder::new();
    let target = folder.at("socket");
    let _listener = std::os::unix::net::UnixListener::bind(&target).expect("a socket");
    let result = export_five(&target, true, &Cancel::new(), never);
    assert_not_written(&result, &target);
    let facts = fs::symlink_metadata(&target).expect("it is there");
    assert!(facts.file_type().is_socket());
    assert_eq!(folder.names(), ["socket"]);
}

#[cfg(unix)]
#[test]
fn a_link_is_replaced_and_not_followed() {
    use std::os::unix::fs::symlink;

    let folder = Folder::new();
    let [file, link, nowhere] = ["file", "link", "nowhere"].map(|name| folder.at(name));
    fs::write(&file, "old").expect("a file");
    symlink(&file, &link).expect("a link");
    symlink(folder.at("no"), &nowhere).expect("a link");
    for link in [&link, &nowhere] {
        let name = link.file_name().and_then(|name| name.to_str());
        let result = export_five(link, false, &Cancel::new(), never);
        assert_exists(&result, name.expect("a name"));
        export_five(link, true, &Cancel::new(), |_| Ok(())).expect("it is written");
        let facts = fs::symlink_metadata(link).expect("it is there");
        assert!(facts.is_file());
        assert_eq!(read_text(link), FIVE_LINES);
    }
    assert_eq!(read_text(&file), "old");
    assert_eq!(folder.names(), ["file", "link", "nowhere"]);
}

/// Somebody else who may write to the folder puts something of theirs in the
/// place of the temporary file.
#[cfg(unix)]
#[test]
fn a_file_in_the_place_of_the_temporary_one_is_not_taken() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let mode = |path: &Path| {
        fs::metadata(path)
            .expect("it is there")
            .permissions()
            .mode()
    };
    for overwrite in [false, true] {
        for is_link in [false, true] {
            let [folder, elsewhere] = [(); 2].map(|()| Folder::new());
            let [target, secret] = [folder.at("a.jsonl"), elsewhere.at("secret")];
            fs::write(&secret, "secret").expect("a file");
            fs::set_permissions(&secret, fs::Permissions::from_mode(0o600)).expect("a mode");
            if overwrite {
                fs::write(&target, "old").expect("a file");
                fs::set_permissions(&target, fs::Permissions::from_mode(0o666)).expect("a mode");
            }
            let mut planted = None;
            let result = export_five(&target, overwrite, &Cancel::new(), |asked| {
                if asked == 2 {
                    let mut names = folder.names();
                    names.retain(|name| name.ends_with(".tmp"));
                    let temporary = folder.at(&names[0]);
                    fs::remove_file(&temporary).expect("it goes");
                    if is_link {
                        symlink(&secret, &temporary).expect("a link");
                    } else {
                        fs::write(&temporary, "planted").expect("a file");
                    }
                    planted = Some(temporary);
                }
                Ok(())
            });
            assert_not_written(&result, &target);
            assert_eq!(mode(&secret) & 0o7777, 0o600);
            assert_eq!(read_text(&secret), "secret");
            if overwrite {
                assert!(
                    fs::symlink_metadata(&target)
                        .expect("it is there")
                        .is_file()
                );
                assert_eq!(read_text(&target), "old");
                assert_eq!(mode(&target) & 0o7777, 0o666);
            } else {
                assert!(fs::symlink_metadata(&target).is_err());
            }
            // It is not ours, so it is not deleted.
            let planted = planted.expect("it was planted");
            assert_eq!(
                read_text(&planted),
                if is_link { "secret" } else { "planted" }
            );
        }
    }
}

#[test]
fn a_panic_leaves_nothing() {
    let folder = Folder::new();
    let target = folder.at("a.jsonl");
    let ended = std::panic::catch_unwind(|| {
        export_five(&target, false, &Cancel::new(), |asked| {
            assert!(asked < 2, "a fault in the pass");
            Ok(())
        })
    });
    assert!(ended.is_err());
    assert!(folder.names().is_empty());
}

/// Set in the process that writes the large record.
const ALONE: &str = "BIGJSON_TEST_ALONE";

#[test]
fn a_record_of_a_gigabyte_is_not_held() {
    if std::env::var_os(ALONE).is_some() {
        return write_a_record_of_a_gigabyte();
    }
    // In a process of its own, so that no other test counts.
    let output = Command::new(std::env::current_exe().expect("this program"))
        .args(["--exact", "a_record_of_a_gigabyte_is_not_held"])
        .env(ALONE, "1")
        .output()
        .expect("it starts");
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{said}");
    assert!(said.contains("1 passed"), "{said}");
}

fn write_a_record_of_a_gigabyte() {
    let largest_read = Arc::new(AtomicUsize::new(0));
    let container = lines(Long {
        size: GIB,
        largest_read: Arc::clone(&largest_read),
    });
    let record = Record {
        start: 0,
        number: RecordNumber::Exact(1),
        key: None,
        text_start: 0,
        text_end: Some(GIB),
    };
    let folder = Folder::new();
    let target = folder.at("out");
    let before = memory("VmRSS");
    let done = export(
        &*container,
        &mut List::new(&[record], 1),
        FileKind::Json,
        &target,
        false,
        &Cancel::new(),
    );
    assert_eq!(done.expect("it is written").records, 1);
    let size = fs::metadata(&target).expect("the file is there").len();
    assert_eq!(size, GIB + 5);
    let most = 64 * MIB;
    assert!((largest_read.load(Ordering::Relaxed) as u64) < most);
    // The most that this process ever held.
    if let (Some(before), Some(peak)) = (before, memory("VmHWM")) {
        assert!(peak - before < most, "{before} {peak}");
    }
}

/// Lines and what each stands for, `None` for a broken one.
fn some_lines() -> impl Strategy<Value = Vec<(String, Option<Value>)>> {
    let valid = generated::json().prop_map(|json| (json.compact(), Some(json.parsed())));
    let broken = "[a-z{\\[\"]{0,10}x".prop_map(|text| (text, None));
    prop::collection::vec(prop_oneof![4 => valid, 1 => broken], 0..12)
}

proptest! {
    #[test]
    fn an_export_equals_its_source(given in some_lines(), at_a_time in 1_usize..5) {
        let texts: Vec<&str> = given.iter().map(|(text, _)| text.as_str()).collect();
        let values: Vec<&Value> = given.iter().filter_map(|(_, value)| value.as_ref()).collect();
        let container = lines(texts.join("\n").into_bytes());
        let records = all(&*container);
        prop_assert_eq!(records.len(), given.len());
        let folder = Folder::new();
        for (format, name) in [(FileKind::Jsonl, "lines"), (FileKind::Json, "array")] {
            let target = folder.at(name);
            let mut matches = List::new(&records, at_a_time);
            let done = export(&*container, &mut matches, format, &target, false, &Cancel::new())
                .expect("it is written");
            prop_assert_eq!(done.records + done.skipped, given.len() as u64);
            let text = read_text(&target);
            if format == FileKind::Jsonl {
                let read: Vec<&str> = text.split_terminator('\n').collect();
                prop_assert_eq!(&read, &texts);
            } else {
                let read: Vec<Value> = serde_json::from_str(&text).expect("it is valid");
                prop_assert_eq!(done.records, read.len() as u64);
                prop_assert_eq!(read.iter().collect::<Vec<_>>(), values.clone());
            }
        }
    }

    /// The items of a document, with white space of every kind between tokens.
    #[test]
    fn an_exported_document_equals_its_source(
        items in prop::collection::vec(generated::json(), 0..8),
        spaces in generated::spaces(),
    ) {
        let list = generated::Json::List(items);
        let container = document(list.spaced(&spaces).as_bytes());
        let (done, bytes) = exported(&*container, FileKind::Jsonl);
        let text = String::from_utf8(bytes).expect("UTF-8");
        let read: Vec<Value> = text
            .split_terminator('\n')
            .map(|line| serde_json::from_str(line).expect("one record"))
            .collect();
        prop_assert_eq!(done.records, read.len() as u64);
        prop_assert_eq!(Value::from(read), list.parsed());
        let (_, bytes) = exported(&*container, FileKind::Json);
        prop_assert_eq!(serde_json::from_slice::<Value>(&bytes).expect("it is valid"), list.parsed());
    }
}

fn read_text(path: &Path) -> String {
    fs::read_to_string(path).expect("the file is there")
}
