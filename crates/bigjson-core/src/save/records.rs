//! Writes records one after the other, as lines or as a JSON array.

use std::io::{self, BufWriter, Write};
use std::path::Path;

use super::{Exported, Matching, Output, not_written};
use crate::cancel::Cancel;
use crate::container::Container;
use crate::error::Error;
use crate::kind::FileKind;
use crate::limits::{KIB, MIB};
use crate::scan::machine::{Machine, PIECE_MIN_BYTES, Step};
use crate::scan::validate;
use crate::source::ReadAt;
use crate::span::Span;

/// Most bytes that are read at once. A larger record is read in pieces.
const PIECE_BYTES: u64 = MIB;
const _: () = assert!(PIECE_BYTES >= PIECE_MIN_BYTES as u64);

/// Two records with at most this many bytes between them are read together.
const GAP_MAX_BYTES: u64 = 16 * KIB;

const BUFFER_BYTES: usize = 256 * 1024;

/// Writes all records of `matches` to `file`, which is empty, and flushes it to
/// the disk. `target` is only named in errors. Also gives the size of the file.
pub(super) fn write(
    container: &dyn Container,
    matches: &mut dyn Matching,
    format: FileKind,
    file: impl Output,
    target: &Path,
    cancel: &Cancel,
) -> Result<(Exported, u64), Error> {
    let mut writer = Writer {
        format,
        out: BufWriter::with_capacity(BUFFER_BYTES, file),
        length: 0,
        target,
        done: Exported {
            records: 0,
            skipped: 0,
        },
    };
    while let Some(records) = matches.next(cancel)? {
        // Asked for each time: the file can have grown, and new records then lie
        // behind the end of the old source.
        let bytes = container.bytes();
        let texts = records
            .iter()
            // Whoever finds a record that matches has seen its end.
            .map(|record| record.text().ok_or(Error::Fault))
            .collect::<Result<Vec<_>, _>>()?;
        let mut rest = &texts[..];
        while !rest.is_empty() {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let (together, others) = rest.split_at(read_together(rest));
            rest = others;
            let around = Span::new(together[0].start, together[together.len() - 1].end);
            if around.len() > PIECE_BYTES {
                writer.large(&*bytes, around, cancel)?;
                continue;
            }
            let mut read = bytes.read_span(around)?;
            for text in together {
                let place = Span::new(text.start - around.start, text.end - around.start);
                writer.small(&mut read[place.range()])?;
            }
        }
    }
    writer.finish(cancel)
}

/// How many of the first records are read at once. At least one.
fn read_together(texts: &[Span]) -> usize {
    let start = texts[0].start;
    let follows = |pair: &[Span]| {
        let [before, text] = pair else { return false };
        text.start >= before.end
            && text.start - before.end <= GAP_MAX_BYTES
            && text.end - start <= PIECE_BYTES
    };
    1 + texts.windows(2).take_while(|pair| follows(pair)).count()
}

struct Writer<'a, W: Output> {
    format: FileKind,
    out: BufWriter<W>,
    /// The bytes that were written, those in `out` included.
    length: u64,
    target: &'a Path,
    done: Exported,
}

impl<W: Output> Writer<'_, W> {
    /// Writes a record that is in memory.
    fn small(&mut self, text: &mut [u8]) -> Result<(), Error> {
        if self.format == FileKind::Json && validate(text).is_err() {
            self.done.skipped += 1;
            return Ok(());
        }
        self.begin()?;
        self.text(text)?;
        self.end()
    }

    /// Reads and writes a record piece by piece. For an array it is checked on
    /// the way, and taken back when it is broken. So it is read only once, and
    /// what was checked is what was written.
    fn large(&mut self, bytes: &dyn ReadAt, text: Span, cancel: &Cancel) -> Result<(), Error> {
        let before = self.length;
        self.begin()?;
        let mut check = (self.format == FileKind::Json).then(|| Check::new(text.start));
        let mut at = text.start;
        while at < text.end {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let piece = Span::new(at, text.end.min(at + PIECE_BYTES));
            let mut read = bytes.read_span(piece)?;
            at = piece.end;
            if let Some(check) = &mut check
                && !check.goes_on(&read, at == text.end)
            {
                self.done.skipped += 1;
                return self.back_to(before);
            }
            self.text(&mut read)?;
        }
        self.end()
    }

    /// What stands before a record.
    fn begin(&mut self) -> Result<(), Error> {
        match self.format {
            FileKind::Jsonl => Ok(()),
            FileKind::Json if self.done.records == 0 => self.bytes(b"[\n"),
            FileKind::Json => self.bytes(b",\n"),
        }
    }

    fn end(&mut self) -> Result<(), Error> {
        self.done.records += 1;
        match self.format {
            FileKind::Jsonl => self.bytes(b"\n"),
            FileKind::Json => Ok(()),
        }
    }

    /// Writes a record or a part of it. A line break in valid JSON stands only
    /// between two tokens, so in a line it can be a blank.
    fn text(&mut self, text: &mut [u8]) -> Result<(), Error> {
        if self.format == FileKind::Jsonl {
            let mut from = 0;
            while let Some(at) = memchr::memchr(b'\n', &text[from..]) {
                text[from + at] = b' ';
                from += at + 1;
            }
        }
        self.bytes(text)
    }

    fn bytes(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.length += bytes.len() as u64;
        self.out
            .write_all(bytes)
            .map_err(|error| self.failed(error))
    }

    fn back_to(&mut self, length: u64) -> Result<(), Error> {
        self.length = length;
        let cut = self.out.flush();
        cut.and_then(|()| self.out.get_mut().cut(length))
            .map_err(|error| self.failed(error))
    }

    fn finish(mut self, cancel: &Cancel) -> Result<(Exported, u64), Error> {
        if self.format == FileKind::Json {
            let is_empty = self.done.records == 0;
            self.bytes(if is_empty { b"[]\n" } else { b"\n]\n" })?;
        }
        let flushed = self.out.flush();
        flushed.map_err(|error| self.failed(error))?;
        // To bring all of it to the disk can take long.
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let synced = self.out.get_mut().sync();
        synced.map_err(|error| self.failed(error))?;
        Ok((self.done, self.length))
    }

    fn failed(&self, reason: io::Error) -> Error {
        not_written(self.target, reason)
    }
}

/// Checks a text that comes in pieces, as [`validate`] checks a whole one.
struct Check {
    machine: Machine,
    /// The end of what came, from [`Machine::at`] on.
    unread: Vec<u8>,
}

impl Check {
    fn new(start: u64) -> Self {
        Self {
            machine: Machine::strict(start),
            unread: Vec::new(),
        }
    }

    /// Whether the text is valid so far. After the last piece: whether it is.
    fn goes_on(&mut self, piece: &[u8], last: bool) -> bool {
        let base = self.machine.at();
        self.unread.extend_from_slice(piece);
        loop {
            match self.machine.next(&self.unread, base, last) {
                Step::Fault(_) => return false,
                Step::Done => return true,
                Step::More => break,
                _ => {}
            }
        }
        let read = Span::new(base, self.machine.at()).range().len();
        self.unread.drain(..read);
        true
    }
}
