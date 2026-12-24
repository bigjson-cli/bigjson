//! The bytes of the files of a field index: the head of a data file, its pieces, and
//! the list of them.
//!
//! All of this lies on the disk. Whoever changes a byte of it, or what the bytes of a
//! column, a summary or the records part mean, raises [`VERSION`]: that is also so for
//! the hash of the Bloom filter, and for what `moment`, `Number::written`,
//! `decode_string` and `day_exists` say about a value. See
//! `the_bytes_on_the_disk_stay_the_same`.

use std::fs::File;
use std::io;
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};

use crate::limits::{CHUNK_BYTES, INDEX_STEP, KIB, MIB};
use crate::path::{FieldPath, FieldStep};
use crate::saved::Seal;
use crate::span::Span;

// The seal of a data file is for all three, so each begins differently.
const DATA_FORMAT: &[u8; 8] = b"bigjsonx";
const LIST_FORMAT: &[u8; 8] = b"bigjsonl";
const PIECE_FORMAT: &[u8; 8] = b"bjx-part";
const VERSION: u32 = 1;

const SEAL_BYTES: usize = 32;
/// Everything before the names of the field.
const FIXED_BYTES: usize = 8 + 4 + 8 + 8 + 16 + 32 + 2;
/// A field has at most so many names (design spec, section 8a, "Which fields").
pub(super) const NAMES_MAX: usize = 64;
/// All of them together have at most so many bytes.
pub(super) const NAMES_MAX_BYTES: usize = 4_096;
const DATA_HEAD_MAX_BYTES: usize = FIXED_BYTES + NAMES_MAX * 2 + NAMES_MAX_BYTES + SEAL_BYTES;

/// The part of a piece's head that is sealed together with the summary.
const SEALED_BYTES: usize = 8 + 4 * 8 + 4 + 8 + 4 + 4 + 32;
/// The head of a piece.
pub(super) const PIECE_HEAD_BYTES: usize = SEALED_BYTES + SEAL_BYTES;

const LIST_HEAD_BYTES: usize = 8 + 4 + 8 + 13 + 8;
/// A piece in the list.
const ENTRY_BYTES: usize = 5 * 8 + 4 + 8 + 4 + 4;

/// No summary is larger. A chunk of 4 MiB has at most 2 million records, because each
/// takes a byte and its separator, and a summary has 10 bits for each different value
/// and a few numbers: 2.6 MB. Its size is read before the seal can be checked, so
/// damaged bytes can ask for this much and no more.
const SUMMARY_MAX_BYTES: u64 = 4 * MIB;

/// No list is larger: this is enough for a million chunks, or 4 TB. It is read as a
/// whole before its seal can be checked. Without a list the pieces are searched.
pub(super) const LIST_MAX_BYTES: u64 = 64 * MIB;

/// So much is read at once of a head and a summary whose size is not known yet.
const GUESS_BYTES: u64 = 4 * KIB;

/// What a data file holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum What {
    /// The records parts, for all fields.
    Records,
    /// The columns of a field, which is made of names.
    Field(FieldPath),
}

/// A part of an index about one chunk, as it lies in a data file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Piece {
    pub(super) chunk: u64,
    pub(super) span: Span,
    /// It says nothing about the bytes of the indexed file from here on. This can lie
    /// behind the span: the last record goes on there.
    pub(super) reach: u64,
    /// The records of the chunk.
    pub(super) records: u32,
    /// The number of the run that wrote it.
    pub(super) stamp: u64,
    /// Where it starts in the data file.
    pub(super) at: u64,
    pub(super) summary: u32,
    pub(super) body: u32,
}

impl Piece {
    pub(super) fn bytes(&self) -> u64 {
        PIECE_HEAD_BYTES as u64 + u64::from(self.summary) + u64::from(self.body)
    }

    pub(super) fn end(&self) -> u64 {
        self.at.saturating_add(self.bytes())
    }

    /// The first bytes of its head, up to the seal.
    fn sealed_bytes(&self, body_hash: &[u8; 32]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(PIECE_HEAD_BYTES);
        bytes.extend(PIECE_FORMAT);
        for number in [self.chunk, self.span.start, self.span.end, self.reach] {
            bytes.extend(number.to_le_bytes());
        }
        bytes.extend(self.records.to_le_bytes());
        bytes.extend(self.stamp.to_le_bytes());
        bytes.extend(self.summary.to_le_bytes());
        bytes.extend(self.body.to_le_bytes());
        bytes.extend(body_hash);
        bytes
    }
}

/// Takes numbers from the start of some bytes. Every answer is `None` when there are
/// too few.
struct Numbers<'a>(&'a [u8]);

impl<'a> Numbers<'a> {
    fn array<const N: usize>(&mut self) -> Option<&'a [u8; N]> {
        let (taken, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(taken)
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn u16(&mut self) -> Option<u16> {
        self.array().map(|bytes| u16::from_le_bytes(*bytes))
    }

    fn u32(&mut self) -> Option<u32> {
        self.array().map(|bytes| u32::from_le_bytes(*bytes))
    }

    fn u64(&mut self) -> Option<u64> {
        self.array().map(|bytes| u64::from_le_bytes(*bytes))
    }

    fn span(&mut self) -> Option<Span> {
        let (start, end) = (self.u64()?, self.u64()?);
        (start <= end).then(|| Span::new(start, end))
    }
}

/// The seal of a data file with this random name.
pub(super) fn seal_of(file: &Seal, container: &str, name: &[u8; 16]) -> Seal {
    let name: String = name.iter().map(|byte| format!("{byte:02x}")).collect();
    file.within("field", &format!("{container}/{name}"))
}

/// The names of a field that is made of nothing else.
pub(super) fn names(field: &FieldPath) -> Option<Vec<&str>> {
    let steps = field.0.iter().map(|step| match step {
        FieldStep::Key(name) => Some(&name[..]),
        FieldStep::Position(_) | FieldStep::Each => None,
    });
    steps.collect()
}

/// The head of a data file. `seal` is the one of [`seal_of`].
pub(super) fn data_head(
    what: &What,
    container: &[u8; 32],
    name: &[u8; 16],
    seal: &Seal,
) -> Vec<u8> {
    let mut bytes = DATA_FORMAT.to_vec();
    bytes.extend(VERSION.to_le_bytes());
    bytes.extend(CHUNK_BYTES.to_le_bytes());
    bytes.extend(INDEX_STEP.to_le_bytes());
    bytes.extend(name);
    bytes.extend(container);
    let names = match what {
        What::Records => Vec::new(),
        What::Field(field) => names(field).unwrap_or_default(),
    };
    // Both numbers are below the limits of a field.
    let short = |count: usize| u16::try_from(count).unwrap_or(u16::MAX).to_le_bytes();
    bytes.extend(short(names.len()));
    for name in names {
        bytes.extend(short(name.len()));
        bytes.extend(name.as_bytes());
    }
    let sealed = seal.of(&bytes);
    bytes.extend(sealed);
    bytes
}

/// What the head of a data file says.
pub(super) struct DataHead {
    pub(super) what: What,
    pub(super) seal: Seal,
    pub(super) bytes: u64,
}

/// Reads the head of a data file. `None`: it is not one of this container, of this
/// version and with the seal of this user. `file_seal` is that of the indexed file.
pub(super) fn read_data_head(
    file: &File,
    length: u64,
    file_seal: &Seal,
    container: (&str, &[u8; 32]),
) -> io::Result<Option<DataHead>> {
    let bytes = read_up_to(file, 0, length.min(DATA_HEAD_MAX_BYTES as u64))?;
    Ok(parse_data_head(&bytes, file_seal, container))
}

fn parse_data_head(
    bytes: &[u8],
    file_seal: &Seal,
    (container, container_hash): (&str, &[u8; 32]),
) -> Option<DataHead> {
    let mut rest = Numbers(bytes);
    let is_known = rest.array()? == DATA_FORMAT
        && rest.u32()? == VERSION
        && rest.u64()? == CHUNK_BYTES
        && rest.u64()? == INDEX_STEP;
    let name = rest.array::<16>()?;
    if !is_known || rest.array()? != container_hash {
        return None;
    }
    let count = usize::from(rest.u16()?);
    if count > NAMES_MAX {
        return None;
    }
    let mut steps = Vec::with_capacity(count);
    for _ in 0..count {
        let length = usize::from(rest.u16()?);
        let name = str::from_utf8(rest.take(length)?).ok()?;
        steps.push(FieldStep::Key(name.to_owned()));
    }
    let content = &bytes[..bytes.len() - rest.0.len()];
    let seal = seal_of(file_seal, container, name);
    if *rest.array()? != seal.of(content) {
        return None;
    }
    Some(DataHead {
        what: if steps.is_empty() {
            What::Records
        } else {
            What::Field(FieldPath(steps))
        },
        seal,
        bytes: (content.len() + SEAL_BYTES) as u64,
    })
}

/// What a chunk has to say, before it is known where it will lie and which run it
/// belongs to. The slow part of the work, the hash of the body, is done here.
pub(super) struct Draft {
    piece: Piece,
    summary: Vec<u8>,
    body: Vec<u8>,
    body_hash: [u8; 32],
}

impl Draft {
    /// `None` when the body has 4 GiB or more, or the summary more than
    /// [`SUMMARY_MAX_BYTES`], which no chunk has.
    pub(super) fn new(
        chunk: u64,
        span: Span,
        reach: u64,
        records: u32,
        summary: Vec<u8>,
        body: Vec<u8>,
    ) -> Option<Self> {
        if summary.len() as u64 > SUMMARY_MAX_BYTES {
            return None;
        }
        Some(Self {
            piece: Piece {
                chunk,
                span,
                reach,
                records,
                stamp: 0,
                at: 0,
                summary: u32::try_from(summary.len()).ok()?,
                body: u32::try_from(body.len()).ok()?,
            },
            body_hash: Sha256::digest(&body).into(),
            summary,
            body,
        })
    }

    /// The piece as it will lie at `at`, and its bytes.
    pub(super) fn sealed(&self, at: u64, stamp: u64, seal: &Seal) -> (Piece, Vec<u8>) {
        let piece = Piece {
            at,
            stamp,
            ..self.piece
        };
        let mut head = piece.sealed_bytes(&self.body_hash);
        head.extend(&self.summary);
        let sealed = seal.of(&head);
        head.truncate(SEALED_BYTES);
        head.extend(sealed);
        head.extend(&self.summary);
        head.extend(&self.body);
        (piece, head)
    }

    pub(super) fn bytes(&self) -> u64 {
        self.piece.bytes()
    }
}

/// The head of a piece and its summary, with a sound seal.
pub(super) struct Opened {
    pub(super) piece: Piece,
    pub(super) summary: Vec<u8>,
    body_hash: [u8; 32],
}

/// Reads the head and the summary of the piece at `at`, in a file of `length` bytes.
/// `None` when there is no whole piece, or the seal is wrong. The body is not looked
/// at. `known` says how large the summary is, when that is known.
pub(super) fn open_piece(
    file: &File,
    length: u64,
    at: u64,
    seal: &Seal,
    known: Option<&Piece>,
) -> io::Result<Option<Opened>> {
    let left = length.saturating_sub(at);
    let first = known.map_or(GUESS_BYTES, |piece| piece.bytes() - u64::from(piece.body));
    let first = first.min(PIECE_HEAD_BYTES as u64 + SUMMARY_MAX_BYTES);
    let mut bytes = read_up_to(file, at, left.min(first))?;
    let Some((mut piece, body_hash)) = parse_piece_head(&bytes, at) else {
        return Ok(None);
    };
    if piece.bytes() > left || u64::from(piece.summary) > SUMMARY_MAX_BYTES {
        return Ok(None);
    }
    // Checked before memory is taken for the summary: it lies in the file, and it is
    // no larger than one can be.
    let end = PIECE_HEAD_BYTES + piece.summary as usize;
    if let Some(missing) = end.checked_sub(bytes.len()) {
        bytes.extend(read_up_to(file, at + bytes.len() as u64, missing as u64)?);
    }
    let Some(summary) = bytes.get(PIECE_HEAD_BYTES..end) else {
        return Ok(None);
    };
    let content = [&bytes[..SEALED_BYTES], summary].concat();
    if seal.of(&content) != bytes[SEALED_BYTES..PIECE_HEAD_BYTES] {
        return Ok(None);
    }
    piece.at = at;
    Ok(Some(Opened {
        piece,
        summary: summary.to_vec(),
        body_hash,
    }))
}

fn parse_piece_head(bytes: &[u8], at: u64) -> Option<(Piece, [u8; 32])> {
    let mut rest = Numbers(bytes.get(..PIECE_HEAD_BYTES)?);
    if rest.array()? != PIECE_FORMAT {
        return None;
    }
    let piece = Piece {
        chunk: rest.u64()?,
        span: rest.span()?,
        reach: rest.u64()?,
        records: rest.u32()?,
        stamp: rest.u64()?,
        at,
        summary: rest.u32()?,
        body: rest.u32()?,
    };
    Some((piece, *rest.array()?))
}

impl Opened {
    /// The body. `None` when it is not what was written.
    pub(super) fn body(&self, file: &File) -> io::Result<Option<Vec<u8>>> {
        let size = u64::from(self.piece.body);
        // The file was long enough when the piece was found, but it can be cut since.
        let end = self.piece.end();
        if file.metadata()?.len() < end {
            return Ok(None);
        }
        let bytes = read_up_to(file, end - size, size)?;
        let is_whole = self.body_hash == <[u8; 32]>::from(Sha256::digest(&bytes));
        Ok(is_whole.then_some(bytes))
    }
}

/// The pieces of a data file, so that they need not be searched.
#[derive(Debug, PartialEq)]
pub(super) struct List {
    /// The size of the data file when the list was made. Pieces can follow behind it.
    pub(super) size: u64,
    /// When the index was complete the last time.
    pub(super) built: Option<SystemTime>,
    pub(super) pieces: Vec<Piece>,
}

impl List {
    /// The most bytes that the list of a data file with `length` bytes takes. The
    /// length can be anything, so it does not count above a limit.
    pub(super) fn max_bytes(length: u64) -> u64 {
        let pieces = length / PIECE_HEAD_BYTES as u64;
        let bytes = (LIST_HEAD_BYTES + SEAL_BYTES) as u64 + pieces * ENTRY_BYTES as u64;
        bytes.min(LIST_MAX_BYTES)
    }

    /// The list in a file, with its seal, for a data file of `length` bytes. `None`
    /// when it is too large, damaged, or no list.
    pub(super) fn open(file: &File, length: u64, seal: &Seal) -> io::Result<Option<Self>> {
        let bytes = file.metadata()?.len();
        if bytes > Self::max_bytes(length) {
            return Ok(None);
        }
        let bytes = read_up_to(file, 0, bytes)?;
        let Some((content, end)) = bytes.split_last_chunk::<SEAL_BYTES>() else {
            return Ok(None);
        };
        Ok(if seal.of(content) == *end {
            Self::read(content)
        } else {
            None
        })
    }

    /// With its seal, which is that of the data file.
    pub(super) fn to_bytes(&self, seal: &Seal) -> Vec<u8> {
        let mut bytes =
            Vec::with_capacity(LIST_HEAD_BYTES + self.pieces.len() * ENTRY_BYTES + SEAL_BYTES);
        bytes.extend(LIST_FORMAT);
        bytes.extend(VERSION.to_le_bytes());
        bytes.extend(self.size.to_le_bytes());
        let since_1970 = self
            .built
            .and_then(|built| built.duration_since(SystemTime::UNIX_EPOCH).ok());
        bytes.push(u8::from(since_1970.is_some()));
        let since_1970 = since_1970.unwrap_or_default();
        bytes.extend(since_1970.as_secs().to_le_bytes());
        bytes.extend(since_1970.subsec_nanos().to_le_bytes());
        bytes.extend((self.pieces.len() as u64).to_le_bytes());
        for piece in &self.pieces {
            let (start, end) = (piece.span.start, piece.span.end);
            for number in [piece.at, piece.chunk, start, end, piece.reach] {
                bytes.extend(number.to_le_bytes());
            }
            bytes.extend(piece.records.to_le_bytes());
            bytes.extend(piece.stamp.to_le_bytes());
            bytes.extend(piece.summary.to_le_bytes());
            bytes.extend(piece.body.to_le_bytes());
        }
        let sealed = seal.of(&bytes);
        bytes.extend(sealed);
        bytes
    }

    /// From the bytes without the seal, which was checked. `None` when they are not
    /// those of a list, or a piece does not lie in the file.
    pub(super) fn read(bytes: &[u8]) -> Option<Self> {
        let mut rest = Numbers(bytes);
        if rest.array()? != LIST_FORMAT || rest.u32()? != VERSION {
            return None;
        }
        let size = rest.u64()?;
        let ([is_built], seconds, nanoseconds) = (*rest.array()?, rest.u64()?, rest.u32()?);
        if is_built > 1 || nanoseconds >= 1_000_000_000 {
            return None;
        }
        let built = SystemTime::UNIX_EPOCH.checked_add(Duration::new(seconds, nanoseconds))?;
        let count = usize::try_from(rest.u64()?).ok()?;
        if count.checked_mul(ENTRY_BYTES)? != rest.0.len() {
            return None;
        }
        let mut pieces = Vec::with_capacity(count);
        while !rest.0.is_empty() {
            let (at, chunk) = (rest.u64()?, rest.u64()?);
            let piece = Piece {
                at,
                chunk,
                span: rest.span()?,
                reach: rest.u64()?,
                records: rest.u32()?,
                stamp: rest.u64()?,
                summary: rest.u32()?,
                body: rest.u32()?,
            };
            if piece.end() > size {
                return None;
            }
            pieces.push(piece);
        }
        Some(Self {
            size,
            built: (is_built == 1).then_some(built),
            pieces,
        })
    }
}

#[cfg(test)]
thread_local! {
    /// How many bytes this thread has asked for, and taken memory for.
    pub(super) static ASKED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Reads `count` bytes from `at` on, or fewer when the file ends before.
fn read_up_to(file: &File, at: u64, count: u64) -> io::Result<Vec<u8>> {
    #[cfg(test)]
    ASKED.with(|asked| asked.set(asked.get() + count));
    let count = usize::try_from(count).map_err(|_| io::ErrorKind::OutOfMemory)?;
    let mut bytes = vec![0; count];
    let mut filled = 0;
    while filled < count {
        match read_once(file, at + filled as u64, &mut bytes[filled..]) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    bytes.truncate(filled);
    Ok(bytes)
}

#[cfg(unix)]
fn read_once(file: &File, at: u64, buffer: &mut [u8]) -> io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(file, buffer, at)
}

/// This moves the position of the handle, which nothing here uses.
#[cfg(windows)]
fn read_once(file: &File, at: u64, buffer: &mut [u8]) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(file, buffer, at)
}
