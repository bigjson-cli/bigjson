//! Finds values, names and neighbours in a text of any size, which is a file, or a record as
//! it looks now. Offsets count from the start of the text.

use crate::cancel::Cancel;
use crate::container::room_for;
use crate::error::Error;
use crate::limits::{
    CHANGE_TEXT_MAX_BYTES, CHANGED_PATHS_MAX, CURRENT_SPLICES_MAX, KIB, MIB,
    NESTED_INDEX_ABOVE_BYTES, TESTED_RECORD_MAX_BYTES,
};
use crate::overlay::changes::join::{Side, span_holds};
use crate::path::PathStep;
use crate::scan::decode_string;
use crate::scan::machine::{Machine, Step};
use crate::scan::text::{is_name, is_space};
use crate::source::ReadAt;
use crate::span::Span;

/// The first read. Each further one has twice the size, up to the largest.
const FIRST_READ_BYTES: u64 = 16 * KIB;
const LARGEST_READ_BYTES: u64 = MIB;

/// How far back the start of a line is looked for.
const LINE_LOOK_BYTES: u64 = 64 * KIB;

/// All bytes of a span that is small enough for memory. The signal is asked for each
/// megabyte.
pub(super) fn read(text: &dyn ReadAt, span: Span, cancel: &Cancel) -> Result<Vec<u8>, Error> {
    let size = span.range().len();
    let mut bytes = vec![0; room_for(size)];
    bytes.truncate(size);
    let mut filled = 0;
    while filled < bytes.len() {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let end = bytes.len().min(filled + LARGEST_READ_BYTES as usize);
        match text.read_at(span.start + filled as u64, &mut bytes[filled..end])? {
            0 => return Err(Error::Changed),
            count => filled += count,
        }
    }
    Ok(bytes)
}

/// The tokens of a value.
struct Tokens<'t> {
    text: &'t dyn ReadAt,
    machine: Machine,
    /// The end of the text.
    end: u64,
    buffer: Vec<u8>,
    /// Where the buffer starts.
    base: u64,
    next_read: u64,
    cancel: &'t Cancel,
}

impl<'t> Tokens<'t> {
    /// Of the value that starts at `start` or behind white space. Bytes that are not UTF-8
    /// are a fault.
    fn new(text: &'t dyn ReadAt, start: u64, cancel: &'t Cancel) -> Self {
        Self {
            text,
            machine: Machine::strict(start),
            end: text.size(),
            buffer: Vec::new(),
            base: start,
            next_read: FIRST_READ_BYTES,
            cancel,
        }
    }

    /// The same, but bytes in a text that are not UTF-8 are none.
    fn lenient(text: &'t dyn ReadAt, start: u64, cancel: &'t Cancel) -> Self {
        Self {
            machine: Machine::lenient(start),
            ..Self::new(text, start, cancel)
        }
    }

    /// The next token. Never [`Step::More`].
    fn next(&mut self) -> Result<Step, Error> {
        loop {
            let is_last = self.base + self.buffer.len() as u64 == self.end;
            match self.machine.next(&self.buffer, self.base, is_last) {
                Step::More => {
                    let at = self.machine.at();
                    let end = self.end.min(at + self.next_read);
                    self.buffer = read(self.text, Span::new(at, end), self.cancel)?;
                    self.base = at;
                    self.next_read = (2 * self.next_read).min(LARGEST_READ_BYTES);
                }
                step => return Ok(step),
            }
        }
    }

    /// Whether the name that was read last stands for `name`.
    fn is_name(&self, literal: Span, name: &str) -> Result<bool, Error> {
        if literal.start >= self.base {
            let inside = Span::new(literal.start - self.base, literal.end - self.base);
            return Ok(is_name(&self.buffer[inside.range()], name));
        }
        // No name is written with more than 6 bytes for one of its own.
        if literal.len() > 6 * name.len() as u64 + 2 {
            return Ok(false);
        }
        Ok(is_name(&read(self.text, literal, self.cancel)?, name))
    }
}

/// The value that a path leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Found {
    pub value: Span,
    /// Where the object starts whose member it is.
    pub owner: Option<u64>,
}

/// What became of a search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Search {
    Found(Found),
    /// The path leads to nothing.
    Nothing,
    /// The text is not one valid value.
    Broken,
}

/// A container on the path.
struct Open {
    start: u64,
    is_object: bool,
    /// Items that have started.
    items: u64,
    /// The path goes on in the child that is being read.
    is_wanted: bool,
    /// What the path leads to in the first and in the last child that it goes on in. The
    /// inner `None`: to nothing.
    first: Option<Option<Found>>,
    last: Option<Option<Found>>,
}

impl Open {
    /// Whether the first child counts in which the path goes on, whatever comes behind
    /// `at`. See [`PathStep::Key`].
    fn is_settled(&self, at: u64) -> bool {
        !self.is_object || at - self.start > NESTED_INDEX_ABOVE_BYTES
    }

    /// What the path leads to in this container, which ends at `end`.
    fn ended(&self, end: u64) -> Option<Found> {
        let child = if self.is_settled(end) {
            self.first
        } else {
            self.last
        };
        child.flatten()
    }

    fn take(&mut self, found: Option<Found>) {
        self.first.get_or_insert(found);
        self.last = Some(found);
        self.is_wanted = false;
    }
}

/// Follows a path of at least one step through a text, which is read once. A record up to
/// [`TESTED_RECORD_MAX_BYTES`] is read to its end, a larger one until the value is known: a
/// fault behind that is not seen.
pub(super) fn find(text: &dyn ReadAt, path: &[PathStep], cancel: &Cancel) -> Result<Search, Error> {
    let mut tokens = Tokens::new(text, 0, cancel);
    let is_read_whole = text.size() <= TESTED_RECORD_MAX_BYTES;
    // The containers around the current place, as far as the path goes with them.
    let mut open: Vec<Open> = Vec::new();
    let mut value_start = 0;
    let mut answer = None;
    loop {
        // What has just ended, as a child of the last container.
        let ended = match tokens.next()? {
            Step::Fault(_) => return Ok(Search::Broken),
            Step::Done | Step::More => {
                return Ok(answer.flatten().map_or(Search::Nothing, Search::Found));
            }
            Step::Key { span, depth } => {
                if open.len() as u64 == depth
                    && let Some(around) = open.last_mut()
                {
                    let step = path.get(depth as usize - 1);
                    around.is_wanted = match step {
                        Some(PathStep::Key(name)) => tokens.is_name(span, name)?,
                        _ => false,
                    };
                }
                continue;
            }
            Step::Start { at, kind, depth } => {
                if open.len() as u64 != depth {
                    continue;
                }
                let is_wanted = open.last_mut().is_none_or(|around| {
                    if !around.is_object {
                        let step = path.get(depth as usize - 1);
                        around.is_wanted =
                            matches!(step, Some(PathStep::Position(at)) if *at == around.items);
                        around.items += 1;
                    }
                    around.is_wanted
                });
                value_start = at;
                let is_object = match (path.get(open.len()), kind) {
                    (Some(PathStep::Key(_)), crate::kind::ValueKind::Object) => true,
                    (Some(PathStep::Position(_)), crate::kind::ValueKind::Array) => false,
                    _ => continue,
                };
                if is_wanted {
                    open.push(Open {
                        start: at,
                        is_object,
                        items: 0,
                        is_wanted: false,
                        first: None,
                        last: None,
                    });
                }
                continue;
            }
            Step::End { at, depth } => {
                if open.len() as u64 == depth + 1 {
                    // The last container itself.
                    let found = open.pop().and_then(|last| last.ended(at));
                    (at, found)
                } else if open.len() as u64 == depth {
                    let owner = open.last().filter(|around| around.is_object);
                    let found = (open.len() == path.len()).then(|| Found {
                        value: Span::new(value_start, at),
                        owner: owner.map(|owner| owner.start),
                    });
                    (at, found)
                } else {
                    continue;
                }
            }
        };
        let (at, found) = ended;
        match open.last_mut() {
            None => answer = Some(found),
            Some(around) if around.is_wanted => around.take(found),
            Some(_) => {}
        }
        if !is_read_whole {
            // From the inside to the outside: is it known already?
            let known = open.iter().rev().try_fold(None, |inside, around| {
                let first = around.first.or(inside);
                around.is_settled(at).then_some(first).flatten().map(Some)
            });
            if let Some(Some(found)) = known {
                return Ok(found.map_or(Search::Nothing, Search::Found));
            }
        }
    }
}

/// How many items the array has that starts at `start`. 0 for every other value. Behind a fault
/// it has none.
pub(super) fn count_items(text: &dyn ReadAt, start: u64, cancel: &Cancel) -> Result<u64, Error> {
    let mut tokens = Tokens::new(text, start, cancel);
    let mut items = 0;
    loop {
        match tokens.next()? {
            Step::Start { kind, depth: 0, .. } if kind != crate::kind::ValueKind::Array => {
                return Ok(0);
            }
            Step::Start { depth: 1, .. } => items += 1,
            Step::End { depth: 0, .. } | Step::Fault(_) | Step::Done | Step::More => {
                return Ok(items);
            }
            _ => {}
        }
    }
}

/// The names of an object that a rename asks for.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Names {
    /// The members with the old name: their names with the quotes.
    pub old: Vec<Span>,
    /// Whether a member has the new one.
    pub is_taken: bool,
    /// Where the object ends, or where its fault is.
    pub end: u64,
    /// Whether it has neither a fault nor bytes that are not UTF-8.
    pub is_whole: bool,
}

/// Reads the names of the object that starts at `start`. Behind a fault it has none, but bytes
/// in a text that are not UTF-8 stand in the way of nothing.
///
/// # Errors
///
/// Beside those of reading, [`Error::TooLarge`] when more than [`CURRENT_SPLICES_MAX`]
/// members have the old name.
pub(super) fn names(
    text: &dyn ReadAt,
    start: u64,
    old: &str,
    new: &str,
    cancel: &Cancel,
) -> Result<Names, Error> {
    let mut tokens = Tokens::lenient(text, start, cancel);
    let mut names = Names::default();
    let mut count = 0;
    loop {
        match tokens.next()? {
            Step::Key { span, depth: 1 } => {
                if tokens.is_name(span, old)? {
                    count += 1;
                    if count <= CURRENT_SPLICES_MAX {
                        names.old.push(span);
                    }
                }
                names.is_taken |= tokens.is_name(span, new)?;
            }
            Step::End { at, depth: 0 } => {
                names.end = at;
                names.is_whole = tokens.machine.bad_text().is_none();
                break;
            }
            Step::Fault(error) => {
                names.end = error.offset;
                break;
            }
            Step::Done | Step::More => return Err(Error::Changed),
            _ => {}
        }
    }
    if count > CURRENT_SPLICES_MAX {
        return Err(Error::TooLarge {
            bytes: count as u64,
            limit: CURRENT_SPLICES_MAX as u64,
        });
    }
    Ok(names)
}

/// The name of the member of an object whose value starts at `value`. `None` when there is
/// none, or when a fault stands before it. Bytes that are not UTF-8 are no such fault: when
/// they come back into a line, the changes beside them stay.
pub(super) fn name_before(
    text: &dyn ReadAt,
    object: u64,
    value: u64,
    cancel: &Cancel,
) -> Result<Option<Span>, Error> {
    let mut tokens = Tokens::lenient(text, object, cancel);
    let mut name = None;
    loop {
        match tokens.next()? {
            Step::Key { span, depth: 1 } => name = Some(span),
            Step::Start { at, depth: 1, .. } if at == value => return Ok(name),
            Step::End { depth: 0, .. } | Step::Fault(_) | Step::Done | Step::More => {
                return Ok(None);
            }
            _ => {}
        }
    }
}

/// Where the value of one of the members with a name starts, by which of them it is, from 1.
/// `None`: there are not so many, or a fault stands before it.
pub(super) fn nth_member(
    text: &dyn ReadAt,
    object: u64,
    (name, nth): (&str, u64),
    cancel: &Cancel,
) -> Result<Option<u64>, Error> {
    let mut tokens = Tokens::lenient(text, object, cancel);
    let mut left = nth;
    let mut is_it = false;
    while left > 0 {
        match tokens.next()? {
            Step::Key { span, depth: 1 } => is_it = tokens.is_name(span, name)?,
            Step::Start { at, depth: 1, .. } if is_it => {
                left -= 1;
                is_it = false;
                if left == 0 {
                    return Ok(Some(at));
                }
            }
            Step::End { depth: 0, .. } | Step::Fault(_) | Step::Done | Step::More => break,
            _ => {}
        }
    }
    Ok(None)
}

/// The name of one member of an object that is to get another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OwnName {
    /// With its quotes.
    pub name: Span,
    /// Whether a member has the new one.
    pub is_taken: bool,
}

/// The same as [`names`], for the member alone whose value starts at `value`. `None`: there is
/// none.
pub(super) fn own_name(
    text: &dyn ReadAt,
    object: u64,
    value: u64,
    new: &str,
    cancel: &Cancel,
) -> Result<Option<OwnName>, Error> {
    let mut tokens = Tokens::lenient(text, object, cancel);
    let (mut last, mut own, mut is_taken) = (None, None, false);
    loop {
        match tokens.next()? {
            Step::Key { span, depth: 1 } => {
                last = Some(span);
                is_taken |= tokens.is_name(span, new)?;
            }
            Step::Start { at, depth: 1, .. } if at == value => own = last,
            Step::End { depth: 0, .. } | Step::Fault(_) => break,
            Step::Done | Step::More => return Err(Error::Changed),
            _ => {}
        }
    }
    Ok(own.map(|name| OwnName { name, is_taken }))
}

/// A step on the way down to a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Level {
    /// Where the list or object starts.
    pub list: u64,
    /// Where the record of it starts in which the way goes on: at its name, if it has one.
    pub child: u64,
    /// The name with its quotes.
    pub key: Option<Span>,
    /// Which one it is, from 0.
    pub index: u64,
}

/// The way from the value at `start` down to the one that starts at `value`. `None`: none
/// starts there.
pub(super) fn way_to(
    text: &dyn ReadAt,
    start: u64,
    value: u64,
    cancel: &Cancel,
) -> Result<Option<Vec<Level>>, Error> {
    let mut tokens = Tokens::lenient(text, start, cancel);
    let mut around: Vec<Around> = Vec::new();
    let mut name = None;
    loop {
        match tokens.next()? {
            Step::Key { span, .. } => name = Some(span),
            Step::Start { at, .. } => {
                let step = match (name.take(), around.last_mut()) {
                    (Some(name), _) => Raw::Name(name),
                    (None, Some(list)) => {
                        list.children += 1;
                        Raw::Position(list.children - 1)
                    }
                    (None, None) => Raw::Position(0),
                };
                around.push(Around {
                    start: at,
                    step,
                    children: 0,
                });
                if at == value {
                    let level = |two: &[Around]| Level {
                        list: two[0].start,
                        child: match two[1].step {
                            Raw::Name(name) => name.start,
                            Raw::Position(_) => two[1].start,
                        },
                        key: match two[1].step {
                            Raw::Name(name) => Some(name),
                            Raw::Position(_) => None,
                        },
                        index: match two[1].step {
                            Raw::Name(_) => 0,
                            Raw::Position(position) => position,
                        },
                    };
                    return Ok(Some(around.windows(2).map(level).collect()));
                }
                if at > value {
                    return Ok(None);
                }
            }
            Step::End { .. } => {
                around.pop();
            }
            Step::Fault(_) | Step::Done | Step::More => return Ok(None),
        }
    }
}

/// The end of the value that starts at `start` or behind white space. A broken one ends at
/// its fault. Nothing behind `limit` is read: `None` when it goes on there.
pub(super) fn end_of(
    text: &dyn ReadAt,
    start: u64,
    limit: u64,
    cancel: &Cancel,
) -> Result<Option<u64>, Error> {
    let mut tokens = Tokens::lenient(text, start, cancel);
    tokens.end = tokens.end.min(limit);
    let end = loop {
        match tokens.next()? {
            Step::End { depth: 0, at } => break at,
            Step::Fault(error) => break error.offset,
            Step::Done | Step::More => break tokens.end,
            _ => {}
        }
    };
    // At the limit the text only goes on.
    Ok((end < limit || limit >= text.size()).then_some(end))
}

/// A step of a path whose name is not decoded yet.
enum Raw {
    Name(Span),
    Position(u64),
}

/// A value around the current place.
struct Around {
    /// With its name.
    start: u64,
    step: Raw,
    /// Items or members that have started in it.
    children: u64,
}

/// The ways to the values that hold `marks`, which are in order and do not overlap: for
/// each the innermost value, or the member when the mark is its name. When they are more
/// than [`CHANGED_PATHS_MAX`], or take more than [`CHANGE_TEXT_MAX_BYTES`], it is one empty
/// way: the text as a whole. The way to one of several members with the same name is that to
/// all of them.
pub(super) fn paths_to(
    text: &dyn ReadAt,
    marks: &[Span],
    cancel: &Cancel,
) -> Result<Vec<Vec<PathStep>>, Error> {
    let whole = || Ok(vec![Vec::new()]);
    // Deeper values would take too much room for one way to them.
    let most =
        usize::try_from(CHANGE_TEXT_MAX_BYTES).unwrap_or(usize::MAX) / size_of::<PathStep>() + 2;
    let mut tokens = Tokens::new(text, 0, cancel);
    let mut around: Vec<Around> = Vec::new();
    let mut name = None;
    let (mut next, mut waiting) = (0, Vec::<Span>::new());
    let mut paths: Vec<Vec<PathStep>> = Vec::new();
    let mut bytes = 0;
    while next < marks.len() || !waiting.is_empty() {
        match tokens.next()? {
            Step::Key { span, .. } => name = Some(span),
            Step::Start { at, depth, .. } if depth < most as u64 => {
                let step = match (name.take(), around.last_mut()) {
                    (Some(name), _) => Raw::Name(name),
                    (None, Some(list)) => {
                        list.children += 1;
                        Raw::Position(list.children - 1)
                    }
                    (None, None) => Raw::Position(0),
                };
                let start = match step {
                    Raw::Name(name) => name.start,
                    Raw::Position(_) => at,
                };
                around.push(Around {
                    start,
                    step,
                    children: 0,
                });
            }
            Step::Start { .. } => name = None,
            Step::End { at, depth } if depth < most as u64 => {
                while let Some(mark) = marks.get(next).filter(|mark| mark.start < at) {
                    waiting.push(*mark);
                    next += 1;
                }
                let Some(value) = around.last() else {
                    return whole();
                };
                let span = Span::new(value.start, at);
                let mut is_here = false;
                while waiting.pop_if(|mark| span_holds(span, *mark)).is_some() {
                    is_here = true;
                }
                // The text with all that stands beside its value.
                if depth == 0 {
                    is_here |= !waiting.is_empty() || next < marks.len();
                    next = marks.len();
                    waiting.clear();
                }
                if is_here {
                    let mut path = Vec::with_capacity(around.len() - 1);
                    for value in &around[1..] {
                        path.push(match value.step {
                            Raw::Position(position) => PathStep::Position(position),
                            Raw::Name(name) => {
                                bytes += name.len();
                                if bytes > CHANGE_TEXT_MAX_BYTES {
                                    return whole();
                                }
                                let name = read(text, name, cancel)?;
                                PathStep::Key(decode_string(&name).into_owned())
                            }
                        });
                    }
                    bytes += size_of_val(&*path) as u64;
                    if bytes > CHANGE_TEXT_MAX_BYTES {
                        return whole();
                    }
                    if paths.last() != Some(&path) {
                        paths.push(path);
                    }
                    if paths.len() > CHANGED_PATHS_MAX {
                        return whole();
                    }
                }
                around.pop();
            }
            Step::End { .. } => {}
            Step::Fault(_) | Step::Done | Step::More => return whole(),
        }
    }
    Ok(paths)
}

/// The first byte from `from` on that is not white space, and where it is. `None` at the
/// end.
pub(super) fn next_byte(
    text: &dyn ReadAt,
    from: u64,
    cancel: &Cancel,
) -> Result<Option<(u64, u8)>, Error> {
    let (mut at, mut size, end) = (from, 256, text.size());
    while at < end {
        let part = read(text, Span::new(at, end.min(at + size)), cancel)?;
        if let Some(found) = part.iter().position(|byte| !is_space(*byte)) {
            return Ok(Some((at + found as u64, part[found])));
        }
        at += part.len() as u64;
        size = (4 * size).min(LARGEST_READ_BYTES);
    }
    Ok(None)
}

/// The last one before `to`.
pub(super) fn byte_before(
    text: &dyn ReadAt,
    to: u64,
    cancel: &Cancel,
) -> Result<Option<(u64, u8)>, Error> {
    let (mut at, mut size) = (to, 256);
    while at > 0 {
        let start = at.saturating_sub(size);
        let part = read(text, Span::new(start, at), cancel)?;
        if let Some(found) = part.iter().rposition(|byte| !is_space(*byte)) {
            return Ok(Some((start + found as u64, part[found])));
        }
        at = start;
        size = (4 * size).min(LARGEST_READ_BYTES);
    }
    Ok(None)
}

/// What lies before a record of a list in a document or in a line, in the file.
pub(super) fn side_before(file: &dyn ReadAt, start: u64, cancel: &Cancel) -> Result<Side, Error> {
    Ok(match byte_before(file, start, cancel)? {
        Some((at, b',')) => {
            byte_before(file, at, cancel)?.map_or(Side::Nothing, |(last, _)| Side::Record(last + 1))
        }
        Some((at, b'[' | b'{')) => Side::Bracket(at + 1),
        _ => Side::Nothing,
    })
}

/// What lies behind it. The caller looks whether a record that is found here is one.
pub(super) fn side_behind(file: &dyn ReadAt, end: u64, cancel: &Cancel) -> Result<Side, Error> {
    Ok(match next_byte(file, end, cancel)? {
        Some((at, b',')) => {
            next_byte(file, at + 1, cancel)?.map_or(Side::Nothing, |(next, _)| Side::Record(next))
        }
        Some((at, b']' | b'}')) => Side::Bracket(at),
        _ => Side::Nothing,
    })
}

/// The white space with which the line begins that holds the byte at `at`. `None` when no
/// line begins before it, or only too far away.
pub(super) fn line_lead(
    text: &dyn ReadAt,
    at: u64,
    cancel: &Cancel,
) -> Result<Option<Box<[u8]>>, Error> {
    let start = at.saturating_sub(LINE_LOOK_BYTES);
    let part = read(text, Span::new(start, at), cancel)?;
    let line_end = part.iter().rposition(|byte| *byte == b'\n');
    Ok(line_end.map(|line_end| indent_of(&part[line_end + 1..])))
}

/// The spaces and tabs at the start of a line.
pub(super) fn indent_of(line: &[u8]) -> Box<[u8]> {
    let is_indent = |byte: &&u8| matches!(byte, b' ' | b'\t');
    line.iter().take_while(is_indent).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str) -> PathStep {
        PathStep::Key(name.to_owned())
    }

    fn found(text: &str, path: &[PathStep]) -> Option<String> {
        match find(&text.as_bytes().to_vec(), path, &Cancel::new()).expect("a text") {
            Search::Found(found) => Some(text[found.value.range()].to_owned()),
            Search::Nothing => None,
            Search::Broken => panic!("{text} is broken"),
        }
    }

    #[test]
    fn a_path_leads_to_the_last_of_doubled_names() {
        let text = r#" {"a":{"b":1},"a":{"c":[2,{"d":3}]},"x":0} "#;
        assert_eq!(found(text, &[key("a"), key("b")]), None);
        let path = [key("a"), key("c"), PathStep::Position(1), key("d")];
        assert_eq!(found(text, &path), Some("3".to_owned()));
        assert_eq!(found(text, &path[..2]), Some(r#"[2,{"d":3}]"#.to_owned()));
        assert_eq!(found("[1]", &[PathStep::Position(1)]), None);
        assert_eq!(found("7", &[key("a")]), None);
        for broken in ["", "{\"a\":1,}", "{\"a\":1} 2", "{\"a\":\"\u{1}\"}"] {
            let search = find(&broken.as_bytes().to_vec(), &[key("a")], &Cancel::new());
            assert_eq!(search.expect("a text"), Search::Broken, "{broken}");
        }
    }

    /// A text that is never in memory: a beginning, and then the same byte.
    struct Long {
        beginning: Vec<u8>,
        size: u64,
        read: std::sync::atomic::AtomicU64,
    }

    impl ReadAt for Long {
        fn size(&self) -> u64 {
            self.size
        }

        fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
            buffer.fill(b'x');
            if let Some(rest) = self.beginning.get(offset as usize..) {
                let count = rest.len().min(buffer.len());
                buffer[..count].copy_from_slice(&rest[..count]);
            }
            let count = buffer.len() as u64;
            self.read
                .fetch_add(count, std::sync::atomic::Ordering::Relaxed);
            Ok(buffer.len())
        }
    }

    /// The rule of `PathStep::Key` at its border: 64 MiB, and one byte more.
    #[test]
    fn doubled_names_change_their_meaning_above_64_mib() {
        for (more, value) in [(0, "2"), (1, "1")] {
            let around = r#"{"a":1,"p":"","a":2}"#;
            let size = NESTED_INDEX_ABOVE_BYTES as usize + more;
            let long = "p".repeat(size - around.len());
            let text = around.replacen(r#""""#, &format!(r#""{long}""#), 1);
            assert_eq!(text.len(), size);
            assert_eq!(found(&text, &[key("a")]).as_deref(), Some(value), "{more}");
        }
    }

    /// Each letter of a name can be written with 6 bytes. It is found also when it is longer
    /// than what is read at once.
    #[test]
    fn a_name_in_its_longest_form_is_found() {
        const LETTERS: usize = 400_000;
        let text = format!(r#"{{"{}":7,"b":8}}"#, "\\u0061".repeat(LETTERS));
        assert_eq!(
            found(&text, &[key(&"a".repeat(LETTERS))]).as_deref(),
            Some("7")
        );
        assert_eq!(found(&text, &[key(&"a".repeat(LETTERS - 1))]), None);
    }

    /// A file that ends before the size that it had when it was opened.
    #[test]
    fn a_file_that_was_cut_is_another_one() {
        struct Cut(Vec<u8>);
        impl ReadAt for Cut {
            fn size(&self) -> u64 {
                self.0.len() as u64 + 1
            }

            fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
                self.0.read_at(offset, buffer)
            }
        }
        let file = Cut(b"[1,2]".to_vec());
        let all = |end| read(&file, Span::new(0, end), &Cancel::new());
        assert_eq!(all(5).expect("this much is there"), b"[1,2]");
        assert!(matches!(all(6), Err(Error::Changed)));
    }

    /// A name that is too long for a way is not read once more to find that out.
    #[test]
    fn a_long_name_is_read_once() {
        const NAME: usize = 8 << 20;
        let beginning = format!(r#"{{"{}":1}}"#, "n".repeat(NAME)).into_bytes();
        let size = beginning.len() as u64;
        let text = Long {
            beginning,
            size,
            read: Default::default(),
        };
        let mark = Span::new(size - 2, size - 1);
        let paths = paths_to(&text, &[mark], &Cancel::new()).expect("a text");
        assert_eq!(paths, [Vec::new()]);
        let bytes = text.read.into_inner();
        assert!(bytes < size + size / 4, "{bytes} of {size}");
    }

    /// Of a record above the limit only so much is read as decides what the path means.
    #[test]
    fn a_large_record_is_not_read_to_its_end() {
        let reads = |beginning: &str, path: &[PathStep]| {
            let text = Long {
                beginning: beginning.as_bytes().to_vec(),
                size: 100 << 30,
                read: Default::default(),
            };
            let found = find(&text, path, &Cancel::new()).expect("a text");
            let Search::Found(found) = found else {
                panic!("{found:?}");
            };
            let value = beginning[found.value.range()].to_owned();
            (value, text.read.into_inner())
        };
        // An item is what it is, whatever comes.
        let (value, bytes) = reads(r#"[[1,2],{"a":7},"xx"#, &[PathStep::Position(0)]);
        assert_eq!(value, "[1,2]");
        assert!(bytes <= FIRST_READ_BYTES, "{bytes}");
        let path = [PathStep::Position(1), key("a")];
        assert_eq!(reads(r#"[[1,2],{"a":7},"xx"#, &path).0, "7");
        // A name counts when no other one can come in the first 64 MiB.
        let object = format!(r#"{{"a":{{"b":8}},"y":"{}","z":"xx"#, "y".repeat(64 << 20));
        let (value, bytes) = reads(&object, &[key("a"), key("b")]);
        assert_eq!(value, "8");
        assert!(bytes < 70 << 20, "{bytes}");
    }

    /// A rename can meet very many members with one name.
    #[test]
    fn a_name_can_be_there_a_million_times() {
        let object = |count: usize| {
            let members = vec![r#""a":1"#; count].join(",");
            format!(r#"{{{members},"b":2}}"#).into_bytes()
        };
        let names = |count| names(&object(count), 0, "a", "b", &Cancel::new());
        let all = names(CURRENT_SPLICES_MAX).expect("as many as are allowed");
        assert_eq!(all.old.len(), CURRENT_SPLICES_MAX);
        assert!(all.is_taken && all.is_whole);
        let Err(Error::TooLarge { bytes, limit }) = names(CURRENT_SPLICES_MAX + 1) else {
            panic!("one more is taken");
        };
        assert_eq!((bytes, limit), (limit + 1, CURRENT_SPLICES_MAX as u64));
    }

    /// The innermost value, or the member for its name; and what lies between two values
    /// belongs to the list.
    #[test]
    fn a_change_has_a_way_to_it() {
        let text = r#"{"a":[1, 22],"b":{"c":3}}"#;
        let paths = |marks: &[(u64, u64)]| {
            let marks: Vec<Span> = marks.iter().map(|(a, b)| Span::new(*a, *b)).collect();
            paths_to(&text.as_bytes().to_vec(), &marks, &Cancel::new()).expect("a text")
        };
        let a = |at| vec![key("a"), PathStep::Position(at)];
        assert_eq!(paths(&[(9, 11)]), [a(1)]);
        assert_eq!(paths(&[(10, 10)]), [a(1)]);
        assert_eq!(
            paths(&[(6, 7), (7, 7), (18, 21)]),
            [a(0), vec![key("a")], vec![key("b"), key("c")]]
        );
        assert_eq!(paths(&[(7, 11), (13, 16)]), [[key("a")], [key("b")]]);
        assert_eq!(paths(&[(11, 14)]), [Vec::new()]);
        assert_eq!(paths(&[(0, 25)]), [Vec::new()]);
        assert_eq!(paths(&[]), Vec::<Vec<PathStep>>::new());
    }

    /// At the limit each is named, one above it the record as a whole.
    #[test]
    fn many_ways_are_one() {
        let text = format!("[{}]", vec!["1"; CHANGED_PATHS_MAX + 1].join(","));
        let marks: Vec<Span> = (0..=CHANGED_PATHS_MAX as u64)
            .map(|at| Span::new(1 + 2 * at, 2 + 2 * at))
            .collect();
        let bytes = text.into_bytes();
        let paths = |count| paths_to(&bytes, &marks[..count], &Cancel::new()).expect("a text");
        assert_eq!(paths(CHANGED_PATHS_MAX).len(), CHANGED_PATHS_MAX);
        assert_eq!(paths(CHANGED_PATHS_MAX + 1), [Vec::new()]);
        // Few ways that take much room: long names, and many steps.
        let name = "n".repeat(CHANGE_TEXT_MAX_BYTES as usize / 2 - 100);
        let bytes = format!(r#"{{"{name}":[1,2,3]}}"#).into_bytes();
        let start = name.len() as u64 + 5;
        let one = |at: u64| Span::new(start + 2 * at, start + 1 + 2 * at);
        let two = paths_to(&bytes, &[one(0), one(1)], &Cancel::new()).expect("a text");
        assert_eq!(two.len(), 2);
        let three = paths_to(&bytes, &[one(0), one(1), one(2)], &Cancel::new());
        assert_eq!(three.expect("a text"), [Vec::new()]);
        let levels = 50_000;
        let bytes = format!("{}1{}", "[".repeat(levels), "]".repeat(levels)).into_bytes();
        let deep = [Span::new(levels as u64, levels as u64 + 1)];
        let deep = paths_to(&bytes, &deep, &Cancel::new()).expect("a text");
        assert_eq!(deep.iter().map(Vec::len).collect::<Vec<_>>(), [0]);
    }

    #[test]
    fn neighbours_are_found_in_the_file() {
        let file = b"[ 1 ,\n 22 ] ".to_vec();
        let cancel = Cancel::new();
        let before = |at| side_before(&file, at, &cancel).expect("a file");
        let behind = |at| side_behind(&file, at, &cancel).expect("a file");
        assert_eq!((before(2), behind(3)), (Side::Bracket(1), Side::Record(7)));
        assert_eq!((before(7), behind(9)), (Side::Record(3), Side::Bracket(10)));
        assert_eq!((before(0), behind(11)), (Side::Nothing, Side::Nothing));
        // White space of any length lies between them.
        let wide = format!("[1,{}2]", " ".repeat(3 << 20)).into_bytes();
        let two = wide.len() as u64 - 2;
        assert_eq!(
            side_behind(&wide, 2, &cancel).expect("a file"),
            Side::Record(two)
        );
        assert_eq!(
            side_before(&wide, two, &cancel).expect("a file"),
            Side::Record(2)
        );
    }
}
