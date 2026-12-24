//! The JSON parser over a file, piece by piece.

use crate::cancel::Cancel;
use crate::error::Error;
use crate::limits::{KIB, KIND_PROBE_BYTES, MIB};
use crate::scan::machine::{Machine, PIECE_MIN_BYTES, Step};
use crate::scan::text::{is_name, is_space};
use crate::source::ReadAt;
use crate::span::Span;

/// The first piece is small, so that the first records are there at once. Each
/// further one has twice the size, up to the largest.
const FIRST_PIECE_BYTES: u64 = 64 * KIB;
const LARGEST_PIECE_BYTES: u64 = MIB;
const _: () = assert!(FIRST_PIECE_BYTES >= PIECE_MIN_BYTES as u64);

/// Reads on until `buffer` is full or the source ends. A source may give less
/// than was asked for, although [`ReadAt`] does not ask for this care.
pub(super) fn fill(bytes: &dyn ReadAt, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
    let mut filled = 0;
    while filled < buffer.len() {
        match bytes.read_at(offset + filled as u64, &mut buffer[filled..])? {
            0 => break,
            read => filled += read,
        }
    }
    Ok(filled)
}

/// All bytes of a span that is small enough for memory.
pub(super) fn read(bytes: &dyn ReadAt, span: Span) -> Result<Vec<u8>, Error> {
    let mut buffer = vec![0; span.range().len()];
    if fill(bytes, span.start, &mut buffer)? < buffer.len() {
        return Err(Error::Changed);
    }
    Ok(buffer)
}

/// A parser with the bytes that it reads.
pub(super) struct Stream<'a> {
    bytes: &'a dyn ReadAt,
    machine: Machine,
    cancel: &'a Cancel,
    /// No byte from here on is read.
    limit: u64,
    /// Whether the text ends at `limit`. Otherwise it only goes on there.
    ends: bool,
    buffer: Vec<u8>,
    base: u64,
    next_piece: u64,
}

impl<'a> Stream<'a> {
    pub(super) fn new(
        bytes: &'a dyn ReadAt,
        machine: Machine,
        limit: u64,
        ends: bool,
        cancel: &'a Cancel,
    ) -> Self {
        Self {
            base: machine.at(),
            bytes,
            machine,
            cancel,
            limit,
            ends,
            buffer: Vec::new(),
            next_piece: FIRST_PIECE_BYTES,
        }
    }

    pub(super) fn machine(&self) -> &Machine {
        &self.machine
    }

    /// The next token from the bytes that are in memory. After [`Step::More`],
    /// call [`fill`](Self::fill).
    pub(super) fn step(&mut self) -> Step {
        let last = self.ends && self.end() >= self.limit;
        self.machine.next(&self.buffer, self.base, last)
    }

    /// Reads the next piece. `false` when there is none before the limit.
    pub(super) fn fill(&mut self) -> Result<bool, Error> {
        if self.end() >= self.limit {
            return Ok(false);
        }
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let at = self.machine.at();
        let size = self.next_piece.min(self.limit - at);
        let size = usize::try_from(size).expect("a piece is small");
        // Nothing may be asked of a piece that was read only in part.
        self.base = at;
        if self.buffer.len() < size {
            self.buffer = vec![0; size];
        }
        self.buffer.truncate(size);
        let filled = fill(self.bytes, at, &mut self.buffer);
        if !matches!(filled, Ok(filled) if filled == size) {
            self.buffer.clear();
            return Err(filled.err().unwrap_or(Error::Changed));
        }
        self.next_piece = (2 * self.next_piece).min(LARGEST_PIECE_BYTES);
        Ok(true)
    }

    /// The next token. [`Step::More`] means that the limit is reached and the
    /// text goes on behind it.
    pub(super) fn next(&mut self) -> Result<Step, Error> {
        loop {
            let step = self.step();
            if step != Step::More || !self.fill()? {
                return Ok(step);
            }
        }
    }

    /// See [`Machine::skip_value`]. The bytes on the way are not read.
    pub(super) fn skip_value(&mut self, end: u64) {
        self.machine.skip_value(end);
        if end > self.end() {
            self.buffer.clear();
            self.base = end;
        }
    }

    /// Lets the parser go on to the end of the text, which is at `limit`. After
    /// this there is no [`Step::More`] from [`next`](Self::next).
    pub(super) fn go_on_to(&mut self, limit: u64) {
        self.limit = limit;
        self.ends = true;
    }

    /// Whether the string at `literal`, which was just read, is `name`.
    pub(super) fn is_name(&self, literal: Span, name: &str) -> Result<bool, Error> {
        if literal.start >= self.base && literal.end <= self.end() {
            let text =
                &self.buffer[Span::new(literal.start - self.base, literal.end - self.base).range()];
            return Ok(is_name(text, name));
        }
        // No name is written with more than 6 bytes for one of its own.
        if literal.len() > 6 * name.len() as u64 + 2 {
            return Ok(false);
        }
        Ok(is_name(&read(self.bytes, literal)?, name))
    }

    fn end(&self) -> u64 {
        self.base + self.buffer.len() as u64
    }
}

/// Whether the text from `start` on begins with a line that is one JSON value,
/// and more than white space follows: rule 3 of
/// [`detect_kind`](super::detect_kind).
pub(super) fn starts_with_a_line(bytes: &dyn ReadAt, start: u64) -> Result<bool, Error> {
    let limit = bytes.size().min(start + KIND_PROBE_BYTES);
    let cancel = Cancel::new();
    let Some(line_end) = find(bytes, start, limit, &cancel, |byte| byte == b'\n')? else {
        return Ok(false);
    };
    if find(bytes, line_end, limit, &cancel, |byte| !is_space(byte))?.is_none() {
        return Ok(false);
    }
    let mut line = Stream::new(bytes, Machine::strict(start), line_end, true, &cancel);
    loop {
        match line.next()? {
            Step::Done => return Ok(true),
            Step::Fault(_) | Step::More => return Ok(false),
            _ => {}
        }
    }
}

/// The offset of the first byte that fits, from `start` on and before `limit`.
/// The signal is asked before each read.
pub(super) fn find(
    bytes: &dyn ReadAt,
    start: u64,
    limit: u64,
    cancel: &Cancel,
    fits: impl Fn(u8) -> bool,
) -> Result<Option<u64>, Error> {
    let mut at = start;
    let mut piece = FIRST_PIECE_BYTES;
    while at < limit {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let buffer = read(bytes, Span::new(at, limit.min(at + piece)))?;
        if let Some(found) = buffer.iter().position(|&byte| fits(byte)) {
            return Ok(Some(at + found as u64));
        }
        at += buffer.len() as u64;
        piece = (2 * piece).min(LARGEST_PIECE_BYTES);
    }
    Ok(None)
}
