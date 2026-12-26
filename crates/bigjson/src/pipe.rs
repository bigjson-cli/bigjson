//! `--from-pipe`: standard input is written to a copy as it arrives, and the
//! copy is opened and grows (design spec, section 14, "Standard input").

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bigjson_core::cancel::Cancel;
use bigjson_core::doc::detect_kind;
use bigjson_core::error::Error;
use bigjson_core::kind::FileKind as CoreKind;
use bigjson_core::limits::{ENCODING_PROBE_BYTES, PIPE_FIRST_LINE_MAX_BYTES, PIPE_PART_BYTES};
use bigjson_core::scan::{JsonFault, validate};
use bigjson_core::source::{SourceFile, first_record_offset};
use tokio::sync::{mpsc, oneshot};

use crate::browse::{Browser, NamedCopy, remove_copy};
use crate::failure::Failure;
use crate::files::{Files, lock};
use crate::protocol::{ErrorCode, FileKind};
use crate::saved_sessions::Origin;

/// The name on the page.
const NAME: &str = "stdin";

/// Sentences for the terminal that come after the start.
pub(crate) type Notices = mpsc::UnboundedSender<String>;

/// Whether the copy could be opened. Comes once.
pub(crate) type Opening = oneshot::Receiver<Result<(), Failure>>;

/// Where the copy of standard input lies. Clones share it.
#[derive(Clone, Default)]
pub(crate) struct Place(Arc<Mutex<State>>);

#[derive(Default)]
enum State {
    #[default]
    Empty,
    There {
        path: PathBuf,
        /// Keeps other programs of bigjson from deleting it. `None` in a session,
        /// whose own lock does that.
        lock: Option<File>,
        /// A session names it. It stays when the reading ends, and goes when the file
        /// is taken out of the session, after that is on the disk.
        is_kept: bool,
    },
    /// Nothing is made or read any more.
    Ended,
}

impl Place {
    /// `session` is the folder of copies of the open session.
    fn make(&self, browser: &Browser, session: Option<&Path>) -> io::Result<(PathBuf, File)> {
        // Under the lock, so that a copy that is made at the end is seen there.
        let mut state = lock(&self.0);
        if matches!(*state, State::Ended) {
            return Err(io::Error::other("bigjson has stopped"));
        }
        let NamedCopy { path, file, lock } = browser.begin_named_copy(NAME, session)?;
        *state = State::There {
            path: path.clone(),
            lock,
            is_kept: false,
        };
        Ok((path, file))
    }

    fn put(&self, new: State) {
        let mut state = lock(&self.0);
        if matches!(*state, State::Ended) {
            return;
        }
        let old = std::mem::replace(&mut *state, new);
        if let State::There {
            path,
            lock,
            is_kept,
        } = old
        {
            // Windows deletes no file that is locked.
            drop(lock);
            if !is_kept {
                remove_copy(&path);
            }
        }
    }

    /// Whether the end of the reading leaves the copy where it is.
    pub fn keep(&self, keep: bool) {
        if let State::There { is_kept, .. } = &mut *lock(&self.0) {
            *is_kept = keep;
        }
    }

    /// The copy at `path` is of no use, although it was to be kept.
    fn delete(&self, path: &Path) {
        let has_ended = {
            let mut state = lock(&self.0);
            if let State::There { is_kept, .. } = &mut *state {
                *is_kept = false;
            }
            matches!(*state, State::Ended)
        };
        if has_ended {
            remove_copy(path);
        } else {
            self.put(State::Empty);
        }
    }

    /// Nobody needs the copy any more: bigjson ends, or the file was closed. The
    /// reading ends with the next part that arrives. A copy that a session names
    /// stays.
    pub fn end(&self) {
        self.put(State::Ended);
    }

    /// Whether there is a copy that is still needed here: it is being written, or open.
    pub fn is_there(&self) -> bool {
        matches!(*lock(&self.0), State::There { .. })
    }

    /// Whether a session names the copy, so that the end of the reading leaves it there.
    pub fn is_kept(&self) -> bool {
        matches!(*lock(&self.0), State::There { is_kept: true, .. })
    }

    fn has_ended(&self) -> bool {
        matches!(*lock(&self.0), State::Ended)
    }
}

/// Deletes the copy when it is dropped. One that would be made later is not made.
#[derive(Default)]
pub(crate) struct DeletedAtEnd(pub Place);

impl Drop for DeletedAtEnd {
    fn drop(&mut self) {
        self.0.end();
    }
}

/// Reads `input` to its end on a thread of its own. The copy opens as soon as
/// its kind is known. If nobody waits for the [`Opening`] any more, a failure is
/// told to the pages and the terminal, as every later one is.
///
/// # Errors
///
/// `write_failed`, `no_space`: there is no copy.
pub(crate) fn follow(
    input: impl Read + Send + 'static,
    kind: Option<FileKind>,
    files: &Files,
    browser: &Browser,
    place: Place,
    notices: Notices,
) -> Result<Opening, Failure> {
    let not_begun = |error: &io::Error| {
        let reason = format!("Standard input cannot be stored: {error}");
        Failure::new(code_of_write(error), reason)
    };
    let copies = files.saved().map(|session| session.copies()).transpose()?;
    let made = place.make(browser, copies.as_deref());
    let (path, file) = made.map_err(|error| not_begun(&error))?;
    files.set_own_copy(&path, place.clone());
    // On Windows the time of a file that is being written changes late, at the
    // latest when it is closed, and a file with another time and the same size
    // counts as changed. A time that was set by hand stays.
    #[cfg(windows)]
    let _ = file.set_modified(std::time::SystemTime::now());
    let (first, opening) = oneshot::channel();
    let copying = Copying {
        path,
        files: files.clone(),
        place,
        is_in_session: copies.is_some(),
        first: Some(first),
        notices,
    };
    std::thread::Builder::new()
        .name("pipe".to_owned())
        .spawn(move || copying.run(input, file, kind))
        .map_err(|error| not_begun(&error))?;
    Ok(opening)
}

/// Copies `input` to its end, for somebody who needs all of it before he begins. Blocks.
/// Gives the canonical path of the copy, and its kind. The copy goes with `place`, also
/// after an error.
///
/// # Errors
///
/// `read_failed`, `write_failed`, `no_space`; `cancelled` when `place` has ended.
pub(crate) fn copy_all(
    mut input: impl Read,
    kind: Option<FileKind>,
    browser: &Browser,
    place: &Place,
) -> Result<(PathBuf, FileKind), Failure> {
    let not_stored = |error: io::Error| match code_of_write(&error) {
        ErrorCode::NoSpace => Failure::new(
            ErrorCode::NoSpace,
            "There is not enough space to store standard input",
        ),
        code => Failure::new(code, format!("Standard input cannot be stored: {error}")),
    };
    let (path, mut file) = place.make(browser, None).map_err(not_stored)?;
    let mut beginning = Beginning::new(kind);
    let mut is_lines = false;
    let mut part = vec![0; PIPE_PART_BYTES as usize];
    loop {
        let count = match input.read(&mut part) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => {
                let message = format!("Standard input cannot be read: {error}");
                return Err(Failure::new(ErrorCode::ReadFailed, message));
            }
        };
        if place.has_ended() {
            return Err(Error::Cancelled.into());
        }
        file.write_all(&part[..count]).map_err(not_stored)?;
        is_lines = is_lines || beginning.is_lines_after(&part[..count]);
    }
    drop(file);
    let kind = if is_lines {
        FileKind::Jsonl
    } else {
        beginning.at_end(&path)
    };
    Ok((path, kind))
}

struct Copying {
    path: PathBuf,
    files: Files,
    place: Place,
    /// The copy lies in the open session.
    is_in_session: bool,
    /// Taken by the first result.
    first: Option<oneshot::Sender<Result<(), Failure>>>,
    notices: Notices,
}

impl Copying {
    fn run(mut self, mut input: impl Read, mut file: impl Write, kind: Option<FileKind>) {
        let mut beginning = Beginning::new(kind);
        let mut part = vec![0; PIPE_PART_BYTES as usize];
        let mut is_open = false;
        let fault = loop {
            let count = match input.read(&mut part) {
                Ok(0) => break None,
                Ok(count) => count,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => break Some(not_read(&error)),
            };
            if self.place.has_ended() {
                return;
            }
            let part = &part[..count];
            let written = self
                .files
                .write_own_copy(&self.path, || file.write_all(part));
            if let Err(error) = written {
                break Some(not_written(&error));
            }
            if !is_open && beginning.is_lines_after(part) {
                if !self.open(FileKind::Jsonl) {
                    return;
                }
                is_open = true;
            }
        };
        // Its last look comes after it is closed.
        self.files.write_own_copy(&self.path, || drop(file));
        self.files.own_copy_is_complete();
        if self.place.has_ended() {
            return;
        }
        if !is_open && !self.open(beginning.at_end(&self.path)) {
            return;
        }
        if let Some(fault) = fault {
            self.tell(fault);
        } else {
            tracing::info!("Standard input has ended");
        }
    }

    /// Whether the copy is open now. If not, nobody can use it.
    fn open(&mut self, kind: FileKind) -> bool {
        // Before it is open: from then on the session names it, and the program can end
        // at any moment.
        self.place.keep(self.is_in_session);
        let opened = self
            .files
            .open_from(&self.path, Some(kind), Origin::Pipe, &Cancel::new());
        let failure = match opened {
            // Whether the session names it was seen when it was put there.
            Ok(_) => {
                if let Some(gate) = &self.files.hooks().piped_gate {
                    gate.wait(&Cancel::new());
                }
                self.answer(Ok(()));
                return true;
            }
            Err(failure) => failure,
        };
        self.place.delete(&self.path);
        if let Some(Err(failure)) = self.answer(Err(failure)) {
            self.tell(failure);
        }
        false
    }

    /// Gives the result back when nobody waits for it.
    fn answer(&mut self, result: Result<(), Failure>) -> Option<Result<(), Failure>> {
        match self.first.take() {
            Some(first) => first.send(result).err(),
            None => Some(result),
        }
    }

    fn tell(&self, failure: Failure) {
        if self.place.has_ended() {
            return;
        }
        // Nobody listens when the program ends.
        let _ = self.notices.send(failure.message.clone());
        self.files.report(failure);
    }
}

fn not_read(error: &io::Error) -> Failure {
    Failure::new(
        ErrorCode::ReadFailed,
        format!(
            "Standard input cannot be read any further: {error}. What came until then stays open."
        ),
    )
}

fn not_written(error: &io::Error) -> Failure {
    let code = code_of_write(error);
    let what = if code == ErrorCode::NoSpace {
        "There is not enough space for the rest of standard input.".to_owned()
    } else {
        format!("The rest of standard input cannot be stored: {error}.")
    };
    Failure::new(code, format!("{what} What came until then stays open."))
}

fn code_of_write(error: &io::Error) -> ErrorCode {
    match error.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => ErrorCode::NoSpace,
        _ => ErrorCode::WriteFailed,
    }
}

/// Finds the kind of what arrives, as soon as it can be known.
struct Beginning {
    /// `--as`.
    wanted: Option<FileKind>,
    /// The bytes that show the encoding, until all of them are there.
    head: Vec<u8>,
    /// How many bytes were looked at.
    at: u64,
    seen: Seen,
}

/// What there is of the first line that is not blank.
#[derive(Debug)]
enum Seen {
    Nothing,
    /// Its start, which can be the start of a document.
    Part {
        start: u64,
        line: Vec<u8>,
    },
    /// It is one whole value. Only what follows tells the kind.
    Value,
    /// Its value goes on in the next line.
    Document,
    /// It is too long to be kept.
    Long {
        start: u64,
    },
    Lines,
}

impl Beginning {
    fn new(wanted: Option<FileKind>) -> Self {
        Self {
            wanted,
            head: Vec::new(),
            at: 0,
            seen: Seen::Nothing,
        }
    }

    /// Takes the next bytes. `true` as soon as they are known to be lines, or not
    /// to be text at all: then opening them says so.
    fn is_lines_after(&mut self, bytes: &[u8]) -> bool {
        if self.at == 0 {
            self.head.extend(bytes);
            if (self.head.len() as u64) < ENCODING_PROBE_BYTES {
                return false;
            }
            return self.look_at_head();
        }
        self.look_at(bytes)
    }

    fn look_at_head(&mut self) -> bool {
        let head = std::mem::take(&mut self.head);
        let Ok(start) = first_record_offset(&head) else {
            return true;
        };
        self.at = start;
        // The mark has 3 bytes at most.
        self.look_at(&head[start as usize..])
    }

    fn look_at(&mut self, bytes: &[u8]) -> bool {
        if let Some(kind) = self.wanted {
            self.at += bytes.len() as u64;
            return kind == FileKind::Jsonl;
        }
        let mut rest = bytes;
        while !rest.is_empty() {
            let used = self.step(rest);
            self.at += used as u64;
            rest = &rest[used..];
        }
        matches!(self.seen, Seen::Lines)
    }

    /// Looks at some of the bytes and says at how many.
    fn step(&mut self, bytes: &[u8]) -> usize {
        match &mut self.seen {
            Seen::Nothing => {
                let blank = blank_bytes(bytes);
                if let Some(first) = bytes.get(blank) {
                    self.seen = if matches!(first, b'{' | b'[') {
                        Seen::Part {
                            start: self.at + blank as u64,
                            line: Vec::new(),
                        }
                    } else {
                        Seen::Lines
                    };
                }
                blank
            }
            Seen::Part { start, line } => {
                let end = bytes.iter().position(|&byte| byte == b'\n');
                let part = &bytes[..end.unwrap_or(bytes.len())];
                if (line.len() + part.len()) as u64 > PIPE_FIRST_LINE_MAX_BYTES {
                    self.seen = Seen::Long { start: *start };
                } else {
                    line.extend(part);
                    if end.is_some() {
                        self.seen = seen_in(line);
                    }
                }
                part.len()
            }
            Seen::Value => {
                if blank_bytes(bytes) < bytes.len() {
                    self.seen = Seen::Lines;
                }
                bytes.len()
            }
            Seen::Document | Seen::Long { .. } | Seen::Lines => bytes.len(),
        }
    }

    /// The kind when nothing more comes. A file that cannot be read any more is
    /// a document: opening it gives the reason.
    fn at_end(mut self, copy: &Path) -> FileKind {
        if let Some(kind) = self.wanted {
            return kind;
        }
        if self.at == 0 && self.look_at_head() {
            return FileKind::Jsonl;
        }
        if let Seen::Part { line, .. } = &self.seen {
            self.seen = seen_in(line);
        }
        match self.seen {
            Seen::Nothing | Seen::Lines => FileKind::Jsonl,
            Seen::Value | Seen::Document | Seen::Part { .. } => FileKind::Json,
            Seen::Long { start } => {
                let kind = SourceFile::open(copy)
                    .and_then(|source| detect_kind(&source, start, copy, None));
                match kind {
                    Ok(CoreKind::Jsonl) => FileKind::Jsonl,
                    Ok(CoreKind::Json) | Err(_) => FileKind::Json,
                }
            }
        }
    }
}

fn blank_bytes(bytes: &[u8]) -> usize {
    let is_blank = |byte: &&u8| matches!(byte, b' ' | b'\t' | b'\r' | b'\n');
    bytes.iter().take_while(is_blank).count()
}

/// What a whole first line says.
fn seen_in(line: &[u8]) -> Seen {
    match validate(line) {
        Ok(_) => Seen::Value,
        Err(error) if error.fault == JsonFault::Incomplete => Seen::Document,
        Err(_) => Seen::Lines,
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use bigjson_core::limits::MIB;

    use super::*;
    use crate::browse::Access;
    use crate::files::Histories;
    use crate::folders::{Folders, lock_file, name_file};
    use crate::saved_sessions::{self, SavedSessions};
    use crate::server::testing::{Gate, Hooks, runtime};
    use crate::server::work::Work;
    use crate::session::saved::Current;

    /// After how many bytes the input is known to be lines, and the kind at the
    /// end. It arrives in parts of `size` bytes.
    fn decide(input: &[u8], wanted: Option<FileKind>, size: usize) -> (Option<usize>, FileKind) {
        let copy = tempfile::NamedTempFile::new().expect("a file");
        std::fs::write(copy.path(), input).expect("it is written");
        let mut beginning = Beginning::new(wanted);
        let mut taken = 0;
        for part in input.chunks(size) {
            taken += part.len();
            if beginning.is_lines_after(part) {
                return (Some(taken), FileKind::Jsonl);
            }
        }
        (None, beginning.at_end(copy.path()))
    }

    #[test]
    fn the_kind_is_decided_as_soon_as_it_can() {
        use FileKind::{Json, Jsonl};
        // The input, and where it is known to be lines: after the byte before `|`.
        for (input, kind) in [
            // Another character than `{` or `[`.
            ("2026|-12-24 10:00 INFO ready\n", Jsonl),
            ("\n\n  \"|a\"\n", Jsonl),
            ("\u{feff}\n l|evel=info", Jsonl),
            // It cannot be the start of a value.
            ("[INFO] ready\n|{\"a\":1}\n", Jsonl),
            ("[2026-12-24 10:00] a\r\n|", Jsonl),
            ("{\"a\":1} and more\n|", Jsonl),
            // The same without a line end is known only at the end.
            ("[INFO] ready", Jsonl),
            // One whole value, and something after it.
            ("{\"a\":1}\n{|\"a\":2}\n", Jsonl),
            ("\n{\"a\":1}\r\n\r\n \t[|", Jsonl),
            // Nothing after it.
            ("{\"a\":1}", Json),
            ("[1,2]\n\n  \r\n", Json),
            // It goes on.
            ("{\n  \"a\": 1\n}\n", Json),
            ("\u{feff}[{\"a\":1},\n{\"a\":2}]", Json),
            ("[", Json),
            // Nothing but white space, or nothing.
            ("", Jsonl),
            (" \n\n", Jsonl),
            ("\u{feff}", Jsonl),
        ] {
            let known = input.find('|');
            let input = input.replace('|', "");
            // The encoding is looked at first.
            let known = known.map(|at| at.max(ENCODING_PROBE_BYTES as usize));
            for size in 1..=input.len().max(1) {
                let (at, found) = decide(input.as_bytes(), None, size);
                assert_eq!(found, kind, "{input:?} in parts of {size}");
                let wanted = known.map(|at| (at.div_ceil(size) * size).min(input.len()));
                assert_eq!(at, wanted, "{input:?} in parts of {size}");
            }
        }
    }

    #[test]
    fn a_given_kind_counts() {
        for input in ["{\n\"a\":1}", "a\nb\n", "{}\n{}\n"] {
            let as_json = decide(input.as_bytes(), Some(FileKind::Json), 1);
            assert_eq!(as_json, (None, FileKind::Json), "{input:?}");
            let as_lines = decide(input.as_bytes(), Some(FileKind::Jsonl), 1);
            assert_eq!(as_lines, (Some(4), FileKind::Jsonl), "{input:?}");
        }
        let short = decide(b"1", Some(FileKind::Json), 1);
        assert_eq!(short, (None, FileKind::Json));
    }

    #[test]
    fn what_is_not_utf_8_is_known_at_once() {
        for input in [&b"\xff\xfe{\0}\0"[..], b"{\0\n\0}\0", b"\0\0\0\0\0"] {
            for wanted in [None, Some(FileKind::Json)] {
                assert_eq!(decide(input, wanted, 1).0, Some(4), "{input:?}");
            }
        }
    }

    /// Such a line is not kept in memory. The file on the disk tells.
    #[test]
    fn a_long_first_line_is_decided_at_the_end() {
        let long = format!("[{}1]", " ".repeat(5 * MIB as usize));
        let part = PIPE_PART_BYTES as usize;
        assert_eq!(
            decide(long.as_bytes(), None, part),
            (None, FileKind::Json),
            "alone"
        );
        let lines = format!("\n{long}\n[2]\n");
        assert_eq!(
            decide(lines.as_bytes(), None, part),
            (None, FileKind::Jsonl)
        );
    }

    /// Gives its parts, and then an error.
    struct Broken(Vec<&'static [u8]>);

    impl Read for Broken {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.0.is_empty() {
                return Err(io::Error::other("the cable is gone"));
            }
            let part = self.0.remove(0);
            buffer[..part.len()].copy_from_slice(part);
            Ok(part.len())
        }
    }

    /// A disk with room for so many bytes.
    struct Small(File, usize);

    impl Write for Small {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let count = bytes.len().min(self.1);
            if count == 0 {
                return Err(io::ErrorKind::StorageFull.into());
            }
            self.1 -= count;
            self.0.write(&bytes[..count])
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// What there is after the reading has ended.
    struct Outcome {
        files: Vec<(String, FileKind, u64)>,
        opened: Result<(), Failure>,
        /// In the terminal, and for the next page.
        notices: Vec<String>,
        failures: Vec<Failure>,
        /// The copy, its name file and its lock file.
        left: Vec<bool>,
    }

    fn read(input: impl Read, room: usize) -> Outcome {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&[], &folders).expect("no roots");
        let browser = Browser::new(folders.clone(), access.clone());
        let hooks = Hooks {
            no_watcher: true,
            ..Hooks::default()
        };
        let files = Files::new(folders, access, true, Work::new(), hooks);
        let place = DeletedAtEnd::default();
        let (path, file) = place.0.make(&browser, None).expect("a copy");
        files.set_own_copy(&path, place.0.clone());
        let (first, mut opening) = oneshot::channel();
        let (notices, mut told) = mpsc::unbounded_channel();
        let copying = Copying {
            path: path.clone(),
            files: files.clone(),
            place: place.0.clone(),
            is_in_session: false,
            first: Some(first),
            notices,
        };
        copying.run(input, Small(file, room), None);
        let there = |path: &Path| std::fs::metadata(path).is_ok();
        let beside = [name_file(&path), lock_file(&path)];
        let left = vec![there(&path), there(&beside[0]), there(&beside[1])];
        let list = files.list().into_iter();
        let found = Outcome {
            files: list.map(|file| (file.name, file.kind, file.size)).collect(),
            opened: opening.try_recv().expect("it has opened or failed"),
            notices: std::iter::from_fn(|| told.try_recv().ok()).collect(),
            failures: std::mem::take(&mut files.hub().startup),
            left,
        };
        files.stop();
        drop(place);
        assert!(!there(&path) && !beside.iter().any(|path| there(path)));
        found
    }

    fn one(kind: FileKind, size: u64) -> Vec<(String, FileKind, u64)> {
        vec![("stdin".to_owned(), kind, size)]
    }

    #[test]
    fn a_reader_that_fails_keeps_what_came() {
        // Known to be lines before the fault, and only after it.
        for (parts, kind, size) in [
            (vec![&b"{}\n{}\n"[..]], FileKind::Jsonl, 6),
            (vec![b"[1,"], FileKind::Json, 3),
        ] {
            let found = read(Broken(parts), usize::MAX);
            assert_eq!(found.files, one(kind, size));
            assert_eq!((found.opened, found.left), (Ok(()), vec![true; 3]));
            let message = "Standard input cannot be read any further: the cable is gone. \
                           What came until then stays open.";
            assert_eq!(found.notices, [message]);
            let failure = Failure::new(ErrorCode::ReadFailed, message);
            assert_eq!(found.failures, [failure]);
        }
    }

    #[test]
    fn a_full_disk_ends_the_reading() {
        let endless = b"{\"a\":1}\n".repeat(1 << 16);
        let found = read(endless.as_slice(), 200_000);
        assert_eq!(found.failures.len(), 1);
        assert_eq!(found.failures[0].code, ErrorCode::NoSpace);
        assert!(
            found.failures[0]
                .message
                .starts_with("There is not enough space")
        );
        assert_eq!(found.notices, [found.failures[0].message.clone()]);
        let (name, kind, size) = &found.files[0];
        assert_eq!((name.as_str(), *kind), ("stdin", FileKind::Jsonl));
        assert!((1..=200_000).contains(size));
        assert_eq!(found.left, [true; 3]);
    }

    /// The start waits for this one, so it is not told a second time.
    #[test]
    fn a_copy_that_does_not_open_is_deleted() {
        let found = read(&b"\xff\xfe{\0}\0"[..], usize::MAX);
        let failure = found.opened.expect_err("it is no text");
        assert_eq!(failure.code, ErrorCode::Encoding);
        assert_eq!((found.files, found.notices), (Vec::new(), Vec::new()));
        assert_eq!((found.failures, found.left), (Vec::new(), vec![false; 3]));
    }

    /// The end can come at any moment: before the copy is open, while it is being opened,
    /// and after that.
    #[test]
    fn a_copy_stays_only_when_a_session_names_it() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&[], &folders).expect("no roots");
        let browser = Browser::new(folders, access);
        let copies = folder.path().join("copies");
        let make = || {
            let place = Place::default();
            let (path, _) = place.make(&browser, Some(&copies)).expect("a copy");
            assert!(!lock_file(&path).exists());
            (place, path)
        };
        let there = |path: &Path| (path.exists(), name_file(path).exists());

        let (place, path) = make();
        place.end();
        assert_eq!(there(&path), (false, false));

        let (place, path) = make();
        place.keep(true);
        place.end();
        assert_eq!(there(&path), (true, true));
        // It could not be opened after all.
        place.delete(&path);
        assert_eq!(there(&path), (false, false));

        let (place, path) = make();
        place.keep(true);
        place.delete(&path);
        assert_eq!(there(&path), (false, false));
        place.end();
    }

    /// Another session was made from the open files just after the copy was opened. The one
    /// before still names it.
    #[test]
    fn a_copy_stays_in_the_session_that_was_open_then() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let runtime = runtime().expect("a runtime");
        let _entered = runtime.enter();
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&[], &folders).expect("no roots");
        let browser = Browser::new(folders.clone(), access.clone());
        let gate = Gate::new();
        let hooks = Hooks {
            no_watcher: true,
            piped_gate: Some(gate.clone()),
            ..Hooks::default()
        };
        let sessions = SavedSessions::new(&folders, None).expect("a folder");
        let session = |name: &str| {
            let locked = sessions.create(name, saved_sessions::State::default());
            let (notices, _) = mpsc::unbounded_channel();
            let locked = locked.expect("a session");
            Arc::new(Current::new(locked, None, None, &hooks, notices))
        };
        let (one, two) = (session("one"), session("two"));
        let files = Files::new(folders, access, true, Work::new(), hooks.clone());
        files.restore(&one);
        let place = Place::default();
        let (path, file) = place.make(&browser, one.copies()).expect("a copy");
        files.set_own_copy(&path, place.clone());
        let (first, _opening) = oneshot::channel();
        let (notices, _told) = mpsc::unbounded_channel();
        let copying = Copying {
            path: path.clone(),
            files: files.clone(),
            place: place.clone(),
            is_in_session: true,
            first: Some(first),
            notices,
        };
        std::thread::scope(|scope| {
            let _open = OpenAtEnd(gate.clone());
            scope.spawn(|| copying.run(&b"1\n2\n"[..], file, None));
            let until = Instant::now() + Duration::from_secs(20);
            while gate.waiting() == 0 {
                assert!(Instant::now() < until, "the input does not open");
                std::thread::sleep(Duration::from_millis(1));
            }
            let made =
                files.make_from_open(&two, Histories::default(), true, &Cancel::new(), |_| ());
            made.expect("it is made");
        });
        files.stop();
        place.end();
        assert_eq!(one.locked().state().files.len(), 1);
        assert_eq!(two.locked().state().files.len(), 0);
        assert!(path.exists(), "the session has lost its copy");
    }

    /// Opens a gate at the end, also after a failure: a thread would wait for ever.
    struct OpenAtEnd(Gate);

    impl Drop for OpenAtEnd {
        fn drop(&mut self) {
            self.0.open();
        }
    }

    #[test]
    fn nothing_is_made_after_the_end() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let folders = Folders::under(&folder.path().join("data"), folder.path());
        let access = Access::new(&[], &folders).expect("no roots");
        let browser = Browser::new(folders.clone(), access);
        let place = Place::default();
        drop(DeletedAtEnd(place.clone()));
        assert!(place.make(&browser, None).is_err());
        assert!(!folders.copies.exists());
    }

    /// Gives one part at each reading, and then does something.
    struct Parts<'a> {
        parts: &'a [&'a [u8]],
        after: &'a dyn Fn(usize),
        given: usize,
    }

    impl Read for Parts<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let Some(part) = self.parts.get(self.given) else {
                return Ok(0);
            };
            buffer[..part.len()].copy_from_slice(part);
            self.given += 1;
            (self.after)(self.given);
            Ok(part.len())
        }
    }

    fn browser(folder: &Path) -> Browser {
        let folders = Folders::under(&folder.join("data"), folder);
        let access = Access::new(&[], &folders).expect("no roots");
        Browser::new(folders, access)
    }

    /// What is no text is known at once, and what comes later says nothing else.
    #[test]
    fn a_kind_that_is_known_stays() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let place = DeletedAtEnd::default();
        let parts: &[&[u8]] = &[b"\xff\xfe1\0", b"{\"a\"", b":1}"];
        let input = Parts {
            parts,
            after: &|_| (),
            given: 0,
        };
        let copied = copy_all(input, None, &browser(folder.path()), &place.0);
        let (path, kind) = copied.expect("it is copied");
        assert_eq!(kind, FileKind::Jsonl);
        assert_eq!(std::fs::read(&path).expect("the copy"), parts.concat());
        drop(place);
        assert!(!path.exists());
    }

    #[test]
    fn a_copy_that_nobody_needs_ends() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let place = Place::default();
        // Without an end.
        let parts = [&b"1\n"[..]; 1_000];
        let read = std::cell::Cell::new(0);
        let after = |given| {
            read.set(given);
            if given == 3 {
                place.end();
            }
        };
        let input = Parts {
            parts: &parts,
            after: &after,
            given: 0,
        };
        let copied = copy_all(input, None, &browser(folder.path()), &place);
        let code = copied.map(drop).map_err(|failure| failure.code);
        assert_eq!((code, read.get()), (Err(ErrorCode::Cancelled), 3));
    }
}
