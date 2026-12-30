//! Reads bytes at an offset, and takes and compares the identity of a file
//! (design spec, section 6).
//!
//! Everything in this crate reads through [`ReadAt`]. A file on disk is a
//! [`SourceFile`]; a `Vec<u8>` works in the same way, so tests need no file.

use std::fs::{self, File, Metadata};
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bigjson_text::files;
use sha2::{Digest, Sha256};

use crate::error::Error;
use crate::kind::FileKind;
use crate::limits::{ENCODING_PROBE_BYTES, IDENTITY_PART_BYTES};
use crate::save;
use crate::span::Span;

/// Bytes that can be read at any offset, from several threads at once.
///
/// The size never changes. When a file on disk grows, [`compare`] opens it
/// again and gives a new source, and the old one still ends where it ended.
pub trait ReadAt: Send + Sync {
    /// Number of bytes, as it was when the source was opened.
    fn size(&self) -> u64;

    /// Fills `buffer` with the bytes from `offset` on and returns how many it
    /// read. That is less than the length of `buffer` only when the source ends
    /// before, and 0 when `offset` is at or past the end.
    ///
    /// # Errors
    ///
    /// [`Error::Changed`] when bytes below [`size`](Self::size) are no longer
    /// there, [`Error::Read`] when the system reports an error.
    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error>;

    /// All bytes of `span`. The caller keeps the span small enough for memory.
    ///
    /// # Errors
    ///
    /// Those of [`read_at`](Self::read_at), and [`Error::Changed`] when the
    /// span reaches past the end.
    fn read_span(&self, span: Span) -> Result<Vec<u8>, Error> {
        if span.end > self.size() {
            return Err(Error::Changed);
        }
        let mut bytes = vec![0; span.range().len()];
        let read = self.read_at(span.start, &mut bytes)?;
        if read == bytes.len() {
            Ok(bytes)
        } else {
            Err(Error::Changed)
        }
    }
}

/// Bytes in memory.
impl ReadAt for Vec<u8> {
    fn size(&self) -> u64 {
        self.len() as u64
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let start = usize::try_from(offset).map_or(self.len(), |offset| offset.min(self.len()));
        let count = buffer.len().min(self.len() - start);
        buffer[..count].copy_from_slice(&self[start..start + count]);
        Ok(count)
    }
}

/// The first bytes of a source that has more of them now: the file as it was
/// before it grew.
///
/// It shares the source, so the file is opened once: an index that was saved for the
/// old state is taken over with this, and [`Lines::grow`](crate::jsonl::Lines::grow)
/// then gets the source itself.
pub struct FirstBytes {
    source: Arc<dyn ReadAt>,
    size: u64,
}

impl FirstBytes {
    /// The first `size` bytes of `source`.
    #[must_use]
    pub fn new(source: Arc<dyn ReadAt>, size: u64) -> Self {
        Self { source, size }
    }
}

impl ReadAt for FirstBytes {
    fn size(&self) -> u64 {
        self.size
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let left = self.size.saturating_sub(offset);
        let count = usize::try_from(left).map_or(buffer.len(), |left| left.min(buffer.len()));
        // Nothing is asked of the source behind the end of the old file.
        if count > 0 && self.source.read_at(offset, &mut buffer[..count])? < count {
            return Err(Error::Changed);
        }
        Ok(count)
    }
}

/// What tells one state of a file from another (design spec, section 6, "Bytes
/// and identity"). Two equal identities mean the same content.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Identity {
    /// Size in bytes.
    pub size: u64,
    /// Modification time, as exact as the system gives it.
    pub modified: SystemTime,
    /// SHA-256 of the first
    /// [`IDENTITY_PART_BYTES`], or of the
    /// whole file when it is shorter.
    pub head: [u8; 32],
    /// SHA-256 of the last
    /// [`IDENTITY_PART_BYTES`], or of the
    /// whole file when it is shorter.
    pub tail: [u8; 32],
}

/// A file on disk, open for reading. Dropping it closes the file.
///
/// On Windows the handle is shared for reading, writing and deleting, so other
/// programs can still change, replace or delete the file.
pub struct SourceFile {
    file: File,
    identity: Identity,
}

impl SourceFile {
    /// Opens a file and takes its identity. A symbolic link is followed.
    ///
    /// The encoding is not looked at: see [`first_record_offset`].
    ///
    /// # Errors
    ///
    /// [`Error::NotFound`], [`Error::NoPermission`], [`Error::IsFolder`] (on
    /// every system, also where opening a folder works), or [`Error::Read`] for
    /// anything else that the system reports.
    pub fn open(path: &Path) -> Result<Self, Error> {
        // Asked before opening: opening a pipe waits for its writer, and on
        // Windows opening a folder fails like a file without permission.
        let metadata = fs::metadata(path).map_err(|error| why_not_opened(path, error))?;
        if metadata.is_dir() {
            return Err(Error::IsFolder {
                path: path.to_owned(),
            });
        }
        if !metadata.is_file() {
            return Err(Error::Read(io::Error::new(
                io::ErrorKind::InvalidInput,
                files::NOT_REGULAR.as_str(),
            )));
        }
        // On Windows the standard library shares the handle for reading,
        // writing and deleting. That is its documented default.
        let file = File::open(path).map_err(|error| why_not_opened(path, error))?;
        save::keep(&file, path);
        let identity = identity_of(&file, &file.metadata()?)?;
        Ok(Self { file, identity })
    }

    /// The file has another name now than the one by which it was opened. One with a temporary
    /// name of ours is kept from being cleared away, as if it was opened by that.
    pub(crate) fn has_name(&self, path: &Path) {
        save::keep(&self.file, path);
    }

    /// The identity taken by [`open`](Self::open). It is not read again.
    #[must_use]
    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    /// Whether this handle still reads the bytes that it read when it was
    /// opened: its identity, taken again through the open handle and not
    /// through the path, is the same. True after the file was deleted or
    /// replaced by another file, false after it was changed in place. This
    /// decides whether Save as is offered (design spec, section 11).
    ///
    /// # Errors
    ///
    /// [`Error::Read`]. A file that became shorter gives `false`, not an error.
    pub fn is_intact(&self) -> Result<bool, Error> {
        let metadata = self.file.metadata()?;
        if metadata.len() != self.identity.size || metadata.modified()? != self.identity.modified {
            return Ok(false);
        }
        match identity_of(&self.file, &metadata) {
            Ok(identity) => Ok(identity == self.identity),
            Err(Error::Changed) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Whether this handle reads the same bytes as when it was opened, and more behind them:
    /// rule 3 of [`compare`], for the open file and not for what lies at its path now. A log
    /// can grow and then be renamed or deleted. Only a JSONL file is still the same then.
    ///
    /// # Errors
    ///
    /// [`Error::Read`]. A file that becomes shorter meanwhile gives `false`.
    pub fn has_grown(&self) -> Result<bool, Error> {
        let size = self.file.metadata()?.len();
        match has_grown(&self.file, size, &self.identity) {
            Err(Error::Changed) => Ok(false),
            other => other,
        }
    }
}

/// What the system says of a file, without its bytes. For the looks of a save: it is quick,
/// and tells more than an [`Identity`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Facts {
    pub size: u64,
    pub modified: SystemTime,
    /// Its device and its number there. `None` on Windows.
    pub place: Option<(u64, u64)>,
    /// When its entry was changed last, in seconds and nanoseconds. A rename and a `chmod` do
    /// that, too. `None` on Windows.
    pub entry_changed: Option<(i64, i64)>,
}

impl Facts {
    pub fn of(facts: &Metadata) -> io::Result<Self> {
        #[cfg(unix)]
        let (place, entry_changed) = {
            use std::os::unix::fs::MetadataExt;
            let place = (facts.dev(), facts.ino());
            (Some(place), Some((facts.ctime(), facts.ctime_nsec())))
        };
        #[cfg(not(unix))]
        let (place, entry_changed) = (None, None);
        Ok(Self {
            size: facts.len(),
            modified: facts.modified()?,
            place,
            entry_changed,
        })
    }

    /// When anything about it was changed last, since 1970. On Unix each change of the bytes
    /// or of the time is one of the entry, too, and nobody can set that time.
    pub fn last_change(&self) -> Duration {
        match self.entry_changed {
            Some((seconds, nanoseconds)) => {
                let whole = Duration::from_secs(u64::try_from(seconds).unwrap_or(0));
                whole + Duration::from_nanos(u64::try_from(nanoseconds).unwrap_or(0))
            }
            None => since_1970(self.modified),
        }
    }
}

/// The time since 1970. Earlier is 0.
pub(crate) fn since_1970(time: SystemTime) -> Duration {
    let since = time.duration_since(SystemTime::UNIX_EPOCH);
    since.unwrap_or_default()
}

impl SourceFile {
    /// Of the open file, and not of what lies at its path now.
    pub(crate) fn facts(&self) -> io::Result<Facts> {
        Facts::of(&self.metadata()?)
    }

    /// The same as the system says it.
    pub(crate) fn metadata(&self) -> io::Result<Metadata> {
        self.file.metadata()
    }

    /// Fills `buffer` from `offset` on, also with bytes that have come since the file was
    /// opened: [`read_at`](ReadAt::read_at) does not know those.
    ///
    /// # Errors
    ///
    /// [`Error::Read`]; [`Error::Changed`] when the file ends before.
    pub(crate) fn read_now(&self, offset: u64, buffer: &mut [u8]) -> Result<(), Error> {
        read_exactly(&self.file, offset, buffer)
    }
}

impl ReadAt for SourceFile {
    fn size(&self) -> u64 {
        self.identity.size
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let left = self.size().saturating_sub(offset);
        let count = usize::try_from(left).map_or(buffer.len(), |left| left.min(buffer.len()));
        read_exactly(&self.file, offset, &mut buffer[..count])?;
        Ok(count)
    }
}

/// The error for a path that the system does not open.
fn why_not_opened(path: &Path, error: io::Error) -> Error {
    let path = path.to_owned();
    match error.kind() {
        // `NotADirectory`: a part of the path before the last one is a file.
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => Error::NotFound { path },
        io::ErrorKind::PermissionDenied => Error::NoPermission { path },
        _ => Error::Read(error),
    }
}

/// Fills `buffer` from `offset` on. [`Error::Changed`] when the file ends
/// before.
fn read_exactly(file: &File, offset: u64, buffer: &mut [u8]) -> Result<(), Error> {
    let mut filled = 0;
    while filled < buffer.len() {
        match read_once(file, offset + filled as u64, &mut buffer[filled..]) {
            Ok(0) => return Err(Error::Changed),
            Ok(count) => filled += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(Error::Read(error)),
        }
    }
    Ok(())
}

#[cfg(unix)]
fn read_once(file: &File, offset: u64, buffer: &mut [u8]) -> io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(file, buffer, offset)
}

/// This moves the position of the handle. Nothing here uses that position, so
/// several threads can read at once.
#[cfg(windows)]
fn read_once(file: &File, offset: u64, buffer: &mut [u8]) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(file, buffer, offset)
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// The hash of `count` bytes from `offset` on, at most
/// [`IDENTITY_PART_BYTES`].
fn hash_part(file: &File, offset: u64, count: u64) -> Result<[u8; 32], Error> {
    let mut bytes = vec![0; Span::new(0, count).range().len()];
    read_exactly(file, offset, &mut bytes)?;
    Ok(sha256(&bytes))
}

fn identity_of(file: &File, metadata: &Metadata) -> Result<Identity, Error> {
    let size = metadata.len();
    let part = size.min(IDENTITY_PART_BYTES);
    let head = hash_part(file, 0, part)?;
    let tail = if part == size {
        head
    } else {
        hash_part(file, size - part, part)?
    };
    Ok(Identity {
        size,
        modified: metadata.modified()?,
        head,
        tail,
    })
}

/// What happened to a file on disk since its identity was taken.
pub enum DiskState {
    /// Nothing: the identity is the same.
    Same,
    /// Bytes were appended to a JSONL file. This is the file opened again, with
    /// its new size and identity. Hand it to
    /// [`Lines::grow`](crate::jsonl::Lines::grow).
    Grown(SourceFile),
    /// The content is different, or only the modification time is.
    Changed,
    /// There is no file at the path.
    Gone,
}

/// Compares the file at `path` with an identity that was taken before (design
/// spec, section 6, "Changes on disk").
///
/// With `S` for the size in `known` and `P` for
/// [`IDENTITY_PART_BYTES`] or `S`,
/// whichever is smaller, the first rule that fits decides:
///
/// 1. No file at the path: `Gone`. A folder there: `Changed`.
/// 2. The identity is equal: `Same`.
/// 3. `kind` is JSONL, the file is larger than `S`, the SHA-256 of its first
///    `P` bytes is `known.head`, and the SHA-256 of the `P` bytes that end at
///    `S` is `known.tail`: `Grown`. A file that was empty has grown, whatever
///    was written to it.
/// 4. Anything else: `Changed`. So a document that grew has changed, and so has
///    a file of which only the modification time differs.
///
/// One exception to rule 3: when [`first_record_offset`] of the larger file
/// fails, or differs from that of its first `S` bytes, the file has changed.
/// This can only happen when `S` is below
/// [`ENCODING_PROBE_BYTES`].
///
/// Whether pending changes on the last record turn `Grown` into a change is the
/// caller's question.
///
/// # Errors
///
/// [`Error::NoPermission`] and [`Error::Read`].
pub fn compare(path: &Path, known: &Identity, kind: FileKind) -> Result<DiskState, Error> {
    match fs::metadata(path) {
        Ok(metadata) if !metadata.is_file() => return Ok(DiskState::Changed),
        Ok(_) => {}
        Err(error) => return gone_or_changed(why_not_opened(path, error)),
    }
    let state = SourceFile::open(path).and_then(|now| {
        if now.identity == *known {
            Ok(DiskState::Same)
        } else if kind == FileKind::Jsonl && has_grown(&now.file, now.size(), known)? {
            Ok(DiskState::Grown(now))
        } else {
            Ok(DiskState::Changed)
        }
    });
    state.or_else(gone_or_changed)
}

/// What an error while comparing says about the file. It can be deleted, cut or
/// replaced by a folder at any moment.
fn gone_or_changed(error: Error) -> Result<DiskState, Error> {
    match error {
        Error::NotFound { .. } => Ok(DiskState::Gone),
        Error::IsFolder { .. } | Error::Changed => Ok(DiskState::Changed),
        error => Err(error),
    }
}

/// Rule 3 of [`compare`], with its exception.
pub(crate) fn has_grown(file: &File, size: u64, known: &Identity) -> Result<bool, Error> {
    if size <= known.size {
        return Ok(false);
    }
    let part = known.size.min(IDENTITY_PART_BYTES);
    if hash_part(file, 0, part)? != known.head
        || hash_part(file, known.size - part, part)? != known.tail
    {
        return Ok(false);
    }
    let mut probe = vec![0; Span::new(0, size.min(ENCODING_PROBE_BYTES)).range().len()];
    read_exactly(file, 0, &mut probe)?;
    let old = Span::new(0, known.size.min(probe.len() as u64)).range();
    let first = start_after_mark(&probe);
    Ok(first.is_ok() && first.ok() == start_after_mark(&probe[old]).ok())
}

/// Refuses a file that is not UTF-8, and finds where its first record may start
/// (design spec, section 6, "Encoding and kind", steps 1 and 2).
///
/// Returns 3 when the file starts with the UTF-8 byte-order mark `EF BB BF`,
/// otherwise 0. The mark stays in the file; it belongs to no record.
///
/// Only the first [`ENCODING_PROBE_BYTES`]
/// are looked at, or fewer in a shorter file. An empty file is accepted.
///
/// # Errors
///
/// [`Error::Encoding`] for the first line that fits, and [`Error::Read`]:
///
/// | First bytes | `found` |
/// |---|---|
/// | `FF FE 00 00` or `00 00 FE FF` | `UTF-32` |
/// | `FF FE` or `FE FF` | `UTF-16` |
/// | exactly three of four bytes are zero | `UTF-32` |
/// | the bytes 0 and 2, or the bytes 1 and 3, are zero and the other two are not | `UTF-16` |
/// | any other zero byte | `not text` |
pub fn first_record_offset(bytes: &dyn ReadAt) -> Result<u64, Error> {
    let probe = bytes.read_span(Span::new(0, bytes.size().min(ENCODING_PROBE_BYTES)))?;
    start_after_mark(&probe).map_err(|found| Error::Encoding { found })
}

/// [`first_record_offset`] for the first bytes of a file, at most
/// [`ENCODING_PROBE_BYTES`]. The error is the name of the encoding.
fn start_after_mark(probe: &[u8]) -> Result<u64, &'static str> {
    const MARK: &[u8] = b"\xef\xbb\xbf";
    match probe {
        [0xff, 0xfe, 0, 0] | [0, 0, 0xfe, 0xff] => return Err("UTF-32"),
        [0xff, 0xfe, ..] | [0xfe, 0xff, ..] => return Err("UTF-16"),
        _ => {}
    }
    let zeros: Vec<bool> = probe.iter().map(|&byte| byte == 0).collect();
    match zeros[..] {
        [a, b, c, d] if [a, b, c, d].iter().filter(|&&zero| zero).count() == 3 => Err("UTF-32"),
        [true, false, true, false] | [false, true, false, true] => Err("UTF-16"),
        _ if zeros.contains(&true) => Err(files::NOT_TEXT.as_str()),
        _ if probe.starts_with(MARK) => Ok(MARK.len() as u64),
        _ => Ok(0),
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, OpenOptions};
    use std::io::Write;
    use std::path::PathBuf;

    use tempfile::TempDir;

    use super::*;
    use crate::error::ErrorCode;

    /// A file with these bytes. The folder is deleted when it is dropped.
    fn file(bytes: &[u8]) -> (TempDir, PathBuf) {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("file");
        fs::write(&path, bytes).expect("the file is written");
        (folder, path)
    }

    /// Opens a file with the bytes `old`, appends `more`, and compares.
    fn after_appending(old: &[u8], more: &[u8], kind: FileKind) -> DiskState {
        let (_folder, path) = file(old);
        let source = SourceFile::open(&path).expect("it opens");
        let mut appender = OpenOptions::new()
            .append(true)
            .open(&path)
            .expect("it opens");
        appender.write_all(more).expect("it writes");
        drop(appender);
        compare(&path, source.identity(), kind).expect("it compares")
    }

    #[test]
    fn the_facts_are_those_of_the_open_file() {
        let (_folder, path) = file(b"12345");
        let source = SourceFile::open(&path).expect("it opens");
        let before = source.facts().expect("its facts");
        assert_eq!(before.size, 5);
        assert_eq!(before.modified, source.identity().modified);
        let other = path.with_extension("other");
        fs::write(&other, b"1").expect("it is written");
        fs::rename(&other, &path).expect("it takes the name");
        let (open, named) = (
            source.facts().expect("its facts"),
            Facts::of(&fs::metadata(&path).expect("a file")).expect("its facts"),
        );
        assert_eq!((open.size, open.place), (5, before.place));
        assert_eq!(named.size, 1);
        #[cfg(unix)]
        assert!(named.place.is_some() && named.place != open.place);
        // It lost its name: that is a change of the entry, and not of its bytes.
        assert_eq!(open.modified, before.modified);
    }

    #[test]
    fn both_hashes_cover_a_short_file() {
        let (_folder, path) = file(b"0123456789");
        let source = SourceFile::open(&path).expect("it opens");
        assert_eq!(source.identity().head, source.identity().tail);
        assert_eq!(source.identity().head, sha256(b"0123456789"));
    }

    #[test]
    fn the_tail_is_the_last_64_kib() {
        let part = Span::new(0, IDENTITY_PART_BYTES).range().len();
        let (a, b) = (vec![b'a'; part], vec![b'b'; part]);
        let (_folder, path) = file(&[&a[..], &b[..]].concat());
        let source = SourceFile::open(&path).expect("it opens");
        assert_eq!(source.identity().head, sha256(&a));
        assert_eq!(source.identity().tail, sha256(&b));
    }

    #[test]
    fn a_read_past_the_end_is_short() {
        let (_folder, path) = file(b"0123456789");
        let source = SourceFile::open(&path).expect("it opens");
        let mut buffer = [b'x'; 10];
        assert_eq!(source.read_at(7, &mut buffer).expect("it reads"), 3);
        assert_eq!(&buffer, b"789xxxxxxx");
        assert_eq!(source.read_at(10, &mut buffer).expect("it reads"), 0);
        assert_eq!(source.read_at(u64::MAX, &mut buffer).expect("it reads"), 0);
    }

    #[test]
    fn bytes_that_are_gone_are_changed() {
        let (_folder, path) = file(b"0123456789");
        let source = SourceFile::open(&path).expect("it opens");
        fs::write(&path, b"01234").expect("it writes");
        let error = source
            .read_at(3, &mut [0; 4])
            .expect_err("two of the four bytes are gone");
        assert_eq!(error.code(), ErrorCode::Changed);
    }

    #[test]
    fn the_first_bytes_are_the_file_before_it_grew() {
        let source = Arc::new(b"0123456789".to_vec());
        let first = FirstBytes::new(source, 6);
        assert_eq!(first.size(), 6);
        for (offset, length, expected) in [
            (0, 4, &b"0123"[..]),
            (0, 10, b"012345"),
            (4, 2, b"45"),
            (4, 9, b"45"),
            (6, 3, b""),
            (u64::MAX, 3, b""),
        ] {
            let mut buffer = vec![b'x'; length];
            let read = first.read_at(offset, &mut buffer).expect("it reads");
            assert_eq!(&buffer[..read], expected);
            assert!(buffer[read..].iter().all(|&byte| byte == b'x'));
        }
        assert_eq!(first.read_span(Span::new(2, 6)).expect("it reads"), b"2345");
        assert!(first.read_span(Span::new(2, 7)).is_err());

        // The source has fewer bytes than the file is said to have had.
        let more = FirstBytes::new(Arc::new(b"01".to_vec()), 6);
        let error = more.read_at(0, &mut [0; 4]).expect_err("they are gone");
        assert_eq!(error.code(), ErrorCode::Changed);
    }

    #[test]
    fn appended_bytes_are_grown() {
        let state = after_appending(b"{}\n", b"{}\n", FileKind::Jsonl);
        let DiskState::Grown(grown) = state else {
            panic!("it has grown")
        };
        assert_eq!(grown.identity().size, 6);
    }

    #[test]
    fn an_appended_document_has_changed() {
        let state = after_appending(b"{}\n", b"{}\n", FileKind::Json);
        assert!(matches!(state, DiskState::Changed));
    }

    #[test]
    fn an_empty_file_with_new_content_has_grown() {
        let state = after_appending(b"", b"1\n", FileKind::Jsonl);
        assert!(matches!(state, DiskState::Grown(_)));
    }

    #[test]
    fn a_new_start_that_is_refused_has_changed() {
        let state = after_appending(b"1", b"\0\0\0", FileKind::Jsonl);
        assert!(matches!(state, DiskState::Changed));
    }

    #[test]
    fn a_new_byte_order_mark_has_changed() {
        let state = after_appending(b"", b"\xef\xbb\xbf1\n", FileKind::Jsonl);
        assert!(matches!(state, DiskState::Changed));
    }

    #[test]
    fn only_the_time_changed() {
        let (_folder, path) = file(b"{}\n");
        let source = SourceFile::open(&path).expect("it opens");
        let writer = OpenOptions::new()
            .write(true)
            .open(&path)
            .expect("it opens");
        let earlier = source.identity().modified - Duration::from_secs(60 * 60);
        writer.set_modified(earlier).expect("the time is set");
        drop(writer);
        let state = compare(&path, source.identity(), FileKind::Jsonl).expect("it compares");
        assert!(matches!(state, DiskState::Changed));
    }

    #[test]
    fn a_shorter_file_has_changed() {
        let (_folder, path) = file(b"{}\n{}\n");
        let source = SourceFile::open(&path).expect("it opens");
        let writer = OpenOptions::new()
            .write(true)
            .open(&path)
            .expect("it opens");
        writer.set_len(3).expect("it is cut");
        drop(writer);
        let state = compare(&path, source.identity(), FileKind::Jsonl).expect("it compares");
        assert!(matches!(state, DiskState::Changed));
        assert!(!source.is_intact().expect("it reads"));
    }

    /// The handle is asked, and not the path.
    #[test]
    fn a_file_that_grew_and_was_moved_has_grown() {
        let (folder, path) = file(b"{\"a\":1}\n");
        let source = SourceFile::open(&path).expect("it opens");
        let write = |bytes: &[u8], at: u64| {
            use std::io::{Seek, SeekFrom, Write};
            let mut writer = OpenOptions::new()
                .write(true)
                .open(&path)
                .expect("it opens");
            writer.seek(SeekFrom::Start(at)).expect("a place");
            writer.write_all(bytes).expect("it is written");
        };
        assert!(!source.has_grown().expect("it reads"), "nothing is new");
        write(b"{\"a\":2}\n", 8);
        assert!(source.has_grown().expect("it reads"));
        write(b"[", 0);
        assert!(
            !source.has_grown().expect("it reads"),
            "it begins otherwise"
        );
        write(b"{", 0);
        fs::rename(&path, folder.path().join("a.1")).expect("it is moved");
        fs::write(&path, b"7\n").expect("another one");
        assert!(source.has_grown().expect("it reads"));
        assert!(!source.is_intact().expect("it reads"));
    }

    #[test]
    fn a_replaced_file_leaves_the_handle_intact() {
        let (folder, path) = file(b"{\"a\":1}\n");
        let source = SourceFile::open(&path).expect("it opens");
        let other = folder.path().join("other");
        fs::write(&other, b"{\"b\":2}\n").expect("it writes");
        fs::rename(&other, &path).expect("it is renamed");
        let state = compare(&path, source.identity(), FileKind::Jsonl).expect("it compares");
        assert!(matches!(state, DiskState::Changed));
        assert!(source.is_intact().expect("it reads"));
        let bytes = source.read_span(Span::new(0, 8)).expect("it reads");
        assert_eq!(bytes, b"{\"a\":1}\n");
    }

    #[test]
    fn a_folder_at_the_path_has_changed() {
        let (_folder, path) = file(b"{}\n");
        let source = SourceFile::open(&path).expect("it opens");
        let identity = source.identity().clone();
        drop(source);
        fs::remove_file(&path).expect("it is deleted");
        fs::create_dir(&path).expect("a folder");
        let state = compare(&path, &identity, FileKind::Jsonl).expect("it compares");
        assert!(matches!(state, DiskState::Changed));
    }

    #[test]
    fn each_bad_start_has_its_name() {
        let rows: [(&[u8], &str); 14] = [
            (b"\xff\xfe\0\0", "UTF-32"),
            (b"\0\0\xfe\xff", "UTF-32"),
            (b"\xff\xfe1\0", "UTF-16"),
            (b"\xfe\xff\0a", "UTF-16"),
            (b"\xff\xfe", "UTF-16"),
            (b"1\0\0\0", "UTF-32"),
            (b"\0\0\0a", "UTF-32"),
            (b"\0a\0b", "UTF-16"),
            (b"a\0b\0", "UTF-16"),
            (b"ab\0c", "not text"),
            (b"\0\0ab", "not text"),
            (b"\0\0\0\0", "not text"),
            (b"1\0", "not text"),
            (b"\xef\xbb\xbf\0", "not text"),
        ];
        for (bytes, name) in rows {
            match first_record_offset(&bytes.to_vec()) {
                Err(Error::Encoding { found }) => assert_eq!(found, name, "{bytes:?}"),
                other => panic!("{bytes:?} gives {other:?}"),
            }
        }
        let marked = b"\xef\xbb\xbf\x31".to_vec();
        assert_eq!(first_record_offset(&marked).expect("it is UTF-8"), 3);
    }
}
