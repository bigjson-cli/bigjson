//! Reads bytes at an offset, and takes and compares the identity of a file
//! (design spec, section 6).
//!
//! Everything in this crate reads through [`ReadAt`]. A file on disk is a
//! [`SourceFile`]; a `Vec<u8>` works in the same way, so tests need no file.

use std::path::Path;
use std::time::SystemTime;

use crate::error::Error;
use crate::kind::FileKind;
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

/// What tells one state of a file from another (design spec, section 6, "Bytes
/// and identity"). Two equal identities mean the same content.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Identity {
    /// Size in bytes.
    pub size: u64,
    /// Modification time, as exact as the system gives it.
    pub modified: SystemTime,
    /// SHA-256 of the first
    /// [`IDENTITY_PART_BYTES`](crate::limits::IDENTITY_PART_BYTES), or of the
    /// whole file when it is shorter.
    pub head: [u8; 32],
    /// SHA-256 of the last
    /// [`IDENTITY_PART_BYTES`](crate::limits::IDENTITY_PART_BYTES), or of the
    /// whole file when it is shorter.
    pub tail: [u8; 32],
}

/// A file on disk, open for reading. Dropping it closes the file.
///
/// On Windows the handle is shared for reading, writing and deleting, so other
/// programs can still change, replace or delete the file.
pub struct SourceFile {
    _private: (),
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
        let _ = path;
        todo!("package 1a")
    }

    /// The identity taken by [`open`](Self::open). It is not read again.
    #[must_use]
    pub fn identity(&self) -> &Identity {
        todo!("package 1a")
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
        todo!("package 1a")
    }
}

impl ReadAt for SourceFile {
    fn size(&self) -> u64 {
        todo!("package 1a")
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let _ = (offset, buffer);
        todo!("package 1a")
    }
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
/// [`IDENTITY_PART_BYTES`](crate::limits::IDENTITY_PART_BYTES) or `S`,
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
/// [`ENCODING_PROBE_BYTES`](crate::limits::ENCODING_PROBE_BYTES).
///
/// Whether pending changes on the last record turn `Grown` into a change is the
/// caller's question.
///
/// # Errors
///
/// [`Error::NoPermission`] and [`Error::Read`].
pub fn compare(path: &Path, known: &Identity, kind: FileKind) -> Result<DiskState, Error> {
    let _ = (path, known, kind);
    todo!("package 1a")
}

/// Refuses a file that is not UTF-8, and finds where its first record may start
/// (design spec, section 6, "Encoding and kind", steps 1 and 2).
///
/// Returns 3 when the file starts with the UTF-8 byte-order mark `EF BB BF`,
/// otherwise 0. The mark stays in the file; it belongs to no record.
///
/// Only the first [`ENCODING_PROBE_BYTES`](crate::limits::ENCODING_PROBE_BYTES)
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
    let _ = bytes;
    todo!("package 1a")
}
