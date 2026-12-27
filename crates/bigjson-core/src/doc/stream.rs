//! The JSON parser over a file, piece by piece.

use crate::cancel::Cancel;
use crate::error::Error;
use crate::limits::{KIB, KIND_PROBE_BYTES, MIB, NESTED_INDEX_ABOVE_BYTES};
use crate::scan::machine::{Machine, PIECE_MIN_BYTES, Step};
use crate::scan::text::{is_name, is_space};
use crate::source::ReadAt;
use crate::span::Span;

/// The first piece is small, so that the first records are there at once. Each
/// further one has twice the size, up to the largest.
const FIRST_PIECE_BYTES: u64 = 64 * KIB;
const LARGEST_PIECE_BYTES: u64 = MIB;
const _: () = assert!(FIRST_PIECE_BYTES >= PIECE_MIN_BYTES as u64);

/// How far [`Stream::step`] looks, from directly behind the bracket of a container on,
/// for its end.
const LOOK_BYTES: usize = 64 * KIB as usize;
// So what is left out is, with its bracket, too small for an index of its own.
const _: () = assert!((LOOK_BYTES as u64) < NESTED_INDEX_ABOVE_BYTES);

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
    /// Before this no container is left out: see [`step`](Self::step).
    look_from: u64,
    /// Directly behind the last start of a value that [`step`](Self::step) has told.
    inside: u64,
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
            look_from: 0,
            inside: 0,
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

    /// The next token for an index, from the bytes that are in memory. After
    /// [`Step::More`], call [`fill`](Self::fill).
    ///
    /// Of a container inside of the outermost one the end can follow the start at
    /// once. Then it is correct, and too small for an index of its own: it is looked
    /// for only from directly behind the bracket on. Behind blanks that go on over the
    /// border of a piece, the rest is short in a container of any size.
    pub(super) fn step(&mut self) -> Step {
        let at = self.machine.at();
        if self.machine.starts_container(1) && at == self.inside && at >= self.look_from {
            let from = usize::try_from(at - self.base).expect("the piece is in memory");
            let look = self.buffer.len().min(from + LOOK_BYTES);
            if let Some(end) = self.machine.skip_container(&self.buffer[..look], self.base) {
                return end;
            }
            // So at most as much is read in vain as is read.
            self.look_from = self.base + look as u64;
        }
        let step = self.token();
        if let Step::Start { at, .. } = step {
            self.inside = at + 1;
        }
        step
    }

    /// The next token from the bytes that are in memory.
    fn token(&mut self) -> Step {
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
            let step = self.token();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::ValueKind;

    /// All tokens of a document: those for an index, or every one.
    fn tokens(text: &[u8], for_index: bool) -> Vec<Step> {
        let (bytes, cancel) = (text.to_vec(), Cancel::new());
        let mut stream = Stream::new(&bytes, Machine::lenient(0), bytes.size(), true, &cancel);
        let mut found = Vec::new();
        loop {
            let step = if for_index {
                stream.step()
            } else {
                stream.next().expect("it reads")
            };
            match step {
                Step::More => assert!(stream.fill().expect("it reads"), "there is a piece"),
                Step::Done | Step::Fault(_) => {
                    found.push(step);
                    return found;
                }
                _ => found.push(step),
            }
        }
    }

    fn starts_container(step: &Step) -> bool {
        let Step::Start { kind, .. } = step else {
            return false;
        };
        matches!(kind, ValueKind::Array | ValueKind::Object)
    }

    /// Compares the tokens for an index with all of them. Gives where the containers
    /// start whose insides were left out.
    fn left_out(text: &[u8]) -> Vec<u64> {
        let (all, found) = (tokens(text, false), tokens(text, true));
        let mut all = all.iter();
        let mut starts = Vec::new();
        for (at, step) in found.iter().enumerate() {
            assert_eq!(all.next(), Some(step));
            if !starts_container(step) {
                continue;
            }
            // What follows at once in one of the two and not in the other was left out.
            let next = found.get(at + 1);
            if all.as_slice().first() != next {
                let left = all.as_slice().iter().position(|step| Some(step) == next);
                let left = left.expect("the end is among all tokens");
                all.nth(left - 1);
                let (Step::Start { at, depth, .. }, Some(Step::End { depth: end, .. })) =
                    (step, next)
                else {
                    panic!("{step:?} is followed by {next:?}");
                };
                assert_eq!(depth, end);
                assert!(*depth > 0, "the records of the document are told");
                starts.push(*at);
            }
        }
        assert_eq!(all.next(), None);
        starts
    }

    /// Every kind of token, with one of more than one byte in each.
    const RECORD: &str = r#"{"a\u00e9":[-12.5e+10,{"é":"漢\n"},[ ],{}], "b" : [true,null] }"#;

    /// A list with a text that brings the next record to `at`, and records behind it.
    fn list(at: usize, records: &str) -> Vec<u8> {
        format!("[\"{}\",{records}]", "x".repeat(at - 4)).into_bytes()
    }

    #[test]
    fn a_record_may_cross_the_border_of_a_piece_at_every_byte() {
        let border = usize::try_from(FIRST_PIECE_BYTES).expect("it fits");
        let records = [RECORD; 3].join(",");
        for before in 0..=RECORD.len() + 1 {
            let at = border - before;
            let starts = left_out(&list(at, &records));
            let second = (at + RECORD.len() + 1) as u64;
            // With its bracket alone in the first piece it is whole in the second.
            let is_whole = before <= 1 || before >= RECORD.len();
            assert_eq!(starts.contains(&(at as u64)), is_whole, "{before}");
            assert!(starts.contains(&(second + RECORD.len() as u64 + 1)));
        }
    }

    #[test]
    fn a_fault_behind_the_border_of_a_piece_is_found_where_it_is() {
        let border = usize::try_from(FIRST_PIECE_BYTES).expect("it fits");
        for before in (0..=RECORD.len()).step_by(5) {
            for broken in 0..RECORD.len() {
                for byte in [b'x', b'\xff', b'"', b']', b'\n'] {
                    let mut text = list(border - before, &[RECORD; 2].join(","));
                    text[border - before + broken] = byte;
                    left_out(&text);
                }
            }
        }
    }

    #[test]
    fn a_long_container_is_told_and_what_is_in_it_left_out() {
        let border = usize::try_from(FIRST_PIECE_BYTES).expect("it fits");
        let items = vec![RECORD; LOOK_BYTES * 3 / 2 / RECORD.len()].join(",");
        // In the second piece, which has room for all of it.
        assert!(border + items.len() < 3 * border);
        let start = border + 10;
        let starts = left_out(&list(start, &format!("[{items}]")));
        assert!(!starts.contains(&(start as u64)));
        let behind = (start + LOOK_BYTES + 2 * RECORD.len()) as u64;
        assert!(starts.iter().any(|at| *at < behind));
    }

    /// A container of any size can end in the piece in which its first item starts.
    #[test]
    fn nothing_is_left_out_behind_blanks_that_cross_the_border_of_a_piece() {
        let border = usize::try_from(FIRST_PIECE_BYTES).expect("it fits");
        let (start, space) = (border - 10, " ".repeat(20));
        for inner in ["[_1,2]", "{_\"a\":1}"] {
            let inner = inner.replace('_', &space);
            let starts = left_out(&list(start, &format!("{inner},[3]")));
            assert_eq!(starts, [(start + inner.len() + 1) as u64]);
        }
    }

    #[test]
    fn at_most_as_much_is_read_in_vain_as_is_read() {
        let deep = b"[".repeat(3 * LOOK_BYTES);
        // Bytes that are not UTF-8 in every record.
        let wide = [b"[", &b"[\"\xff\"],".repeat(3 * LOOK_BYTES / 6)[..]].concat();
        for bytes in [deep, wide] {
            let cancel = Cancel::new();
            let mut stream = Stream::new(&bytes, Machine::lenient(0), bytes.size(), true, &cancel);
            let mut in_vain = 0;
            loop {
                let (at, known) = (stream.machine.at(), stream.look_from);
                match stream.step() {
                    Step::More => assert!(stream.fill().expect("it reads"), "there is a piece"),
                    Step::Done | Step::Fault(_) => break,
                    _ => {}
                }
                if stream.look_from != known {
                    in_vain += stream.look_from - at;
                }
            }
            assert!(in_vain > 0, "it looks");
            assert!(in_vain <= bytes.size(), "{in_vain} of {}", bytes.size());
        }
    }
}
