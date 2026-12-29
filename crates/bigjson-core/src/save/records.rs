//! Writes records one after the other, as lines or as a JSON array.

use super::ordered::now;
use super::sink::Sink;
use super::{Exported, Matching, Output, Told};
use crate::cancel::Cancel;
use crate::container::Container;
use crate::error::Error;
use crate::kind::FileKind;
use crate::limits::{KIB, MIB};
use crate::overlay::Laid;
use crate::rows::{RowOf, RowsInOrder};
use crate::scan::machine::{Machine, PIECE_MIN_BYTES, Step};
use crate::scan::validate;
use crate::source::ReadAt;
use crate::span::Span;

/// Most bytes that are read at once. A larger record is read in pieces.
const PIECE_BYTES: u64 = MIB;
const _: () = assert!(PIECE_BYTES >= PIECE_MIN_BYTES as u64);

/// Two records with at most this many bytes between them are read together.
const GAP_MAX_BYTES: u64 = 16 * KIB;

/// Writes all records of `matches` to `out`, which is empty, and flushes it to
/// the disk. Also gives the size of what was written.
pub(super) fn write(
    container: &dyn Container,
    matches: &mut dyn Matching,
    format: FileKind,
    out: Sink<'_, impl Output>,
    told: &mut Told<'_>,
    cancel: &Cancel,
) -> Result<(Exported, u64), Error> {
    let mut writer = Writer::new(format, out);
    loop {
        // It can take long to find the next ones.
        writer.out.hand_on()?;
        let Some(records) = matches.next(cancel)? else {
            break;
        };
        // Asked for each time: the file can have grown, and new records then lie
        // behind the end of the old source.
        let bytes = container.bytes();
        let texts = records
            .iter()
            // Whoever finds a record that matches has seen its end.
            .map(|record| record.text().ok_or(Error::Fault))
            .collect::<Result<Vec<_>, _>>()?;
        writer.of_file(&*bytes, &texts, told, cancel)?;
    }
    writer.finish(told, cancel)
}

/// [`write`] for records as they look now.
pub(super) fn write_rows(
    (container, laid): (&dyn Container, &dyn Laid),
    rows: &mut dyn RowsInOrder,
    format: FileKind,
    out: Sink<'_, impl Output>,
    told: &mut Told<'_>,
    cancel: &Cancel,
) -> Result<(Exported, u64), Error> {
    let mut writer = Writer::new(format, out);
    // Those of the file that wait for the next one with changes, to be read together.
    let mut texts = Vec::new();
    loop {
        writer.out.hand_on()?;
        let Some(rows) = rows.next(cancel)? else {
            break;
        };
        let bytes = container.bytes();
        for row in rows.iter().filter(|row| !now::is_left_out(row)) {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let text = now::text_of(row, laid, cancel)?;
            let in_file = match &row.of {
                RowOf::File(record) => Some(record.text().ok_or(Error::Fault)?),
                RowOf::New(_) => None,
            };
            match (text, in_file) {
                (None, Some(in_file)) => texts.push(in_file),
                (None, None) => return Err(Error::Fault),
                (Some(text), in_file) => {
                    writer.of_file(&*bytes, &texts, told, cancel)?;
                    texts.clear();
                    writer.one(&text, Span::new(0, text.size()), cancel)?;
                    if let Some(in_file) = in_file {
                        told.at(in_file.end);
                    }
                }
            }
        }
        writer.of_file(&*bytes, &texts, told, cancel)?;
        texts.clear();
    }
    writer.finish(told, cancel)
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
    out: Sink<'a, W>,
    done: Exported,
}

impl<'a, W: Output> Writer<'a, W> {
    fn new(format: FileKind, out: Sink<'a, W>) -> Self {
        Self {
            format,
            out,
            done: Exported {
                records: 0,
                skipped: 0,
            },
        }
    }

    /// Writes records as they are in the file. Those that lie near each other are read
    /// together.
    fn of_file(
        &mut self,
        bytes: &dyn ReadAt,
        texts: &[Span],
        told: &mut Told<'_>,
        cancel: &Cancel,
    ) -> Result<(), Error> {
        let mut rest = texts;
        while !rest.is_empty() {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let (together, others) = rest.split_at(read_together(rest));
            rest = others;
            let around = Span::new(together[0].start, together[together.len() - 1].end);
            if around.len() > PIECE_BYTES {
                self.large(bytes, around, cancel)?;
                told.at(around.end);
                continue;
            }
            let mut read = bytes.read_span(around)?;
            for text in together {
                let place = Span::new(text.start - around.start, text.end - around.start);
                self.small(&mut read[place.range()])?;
            }
            told.at(around.end);
        }
        Ok(())
    }

    /// Writes one record, of any size.
    fn one(&mut self, bytes: &dyn ReadAt, text: Span, cancel: &Cancel) -> Result<(), Error> {
        if text.len() > PIECE_BYTES {
            self.large(bytes, text, cancel)
        } else {
            self.small(&mut bytes.read_span(text)?)
        }
    }

    /// Writes a record that is in memory. Inlined, because a call for each record costs an
    /// export of small ones about 2 in 100.
    #[inline(always)]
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
    ///
    /// From a stream nothing can be taken back. There it is read once more before that.
    fn large(&mut self, bytes: &dyn ReadAt, text: Span, cancel: &Cancel) -> Result<(), Error> {
        let is_checked_before = self.format == FileKind::Json && !self.out.can_cut();
        if is_checked_before && !is_valid(bytes, text, cancel)? {
            self.done.skipped += 1;
            return Ok(());
        }
        let before = self.out.length();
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
                if is_checked_before {
                    return Err(Error::Changed);
                }
                self.done.skipped += 1;
                return self.out.back_to(before);
            }
            self.text(&mut read)?;
        }
        self.end()
    }

    /// What stands before a record.
    fn begin(&mut self) -> Result<(), Error> {
        match self.format {
            FileKind::Jsonl => Ok(()),
            FileKind::Json if self.done.records == 0 => self.out.write(b"[\n"),
            FileKind::Json => self.out.write(b",\n"),
        }
    }

    fn end(&mut self) -> Result<(), Error> {
        self.done.records += 1;
        match self.format {
            FileKind::Jsonl => self.out.write(b"\n"),
            FileKind::Json => Ok(()),
        }
    }

    /// Writes a record or a part of it.
    fn text(&mut self, text: &mut [u8]) -> Result<(), Error> {
        if self.format == FileKind::Jsonl {
            on_one_line(text);
        }
        self.out.write(text)
    }

    fn finish(mut self, told: &mut Told<'_>, cancel: &Cancel) -> Result<(Exported, u64), Error> {
        if self.format == FileKind::Json {
            let is_empty = self.done.records == 0;
            self.out.write(if is_empty { b"[]\n" } else { b"\n]\n" })?;
        }
        let size = self.out.finish(cancel)?;
        told.all();
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok((self.done, size))
    }
}

/// A line break in valid JSON stands only between two tokens, so in a line it can be a
/// blank.
pub(super) fn on_one_line(text: &mut [u8]) {
    let mut from = 0;
    while let Some(at) = memchr::memchr(b'\n', &text[from..]) {
        text[from + at] = b' ';
        from += at + 1;
    }
}

/// Reads a large record to its end and says whether it is valid.
pub(super) fn is_valid(bytes: &dyn ReadAt, text: Span, cancel: &Cancel) -> Result<bool, Error> {
    let mut check = Check::new(text.start);
    let mut at = text.start;
    while at < text.end {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let piece = Span::new(at, text.end.min(at + PIECE_BYTES));
        at = piece.end;
        if !check.goes_on(&bytes.read_span(piece)?, at == text.end) {
            return Ok(false);
        }
    }
    Ok(true)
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
