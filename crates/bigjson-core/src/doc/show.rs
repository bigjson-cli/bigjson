//! The text of records: rows, opened records, outlines.

use crate::cancel::Cancel;
use crate::container::{Container, Record};
use crate::doc::locate::Search;
use crate::doc::stream::{Stream, read};
use crate::doc::{Content, Drawn, Opened, Outline, OutlinePart, Stub};
use crate::error::Error;
use crate::kind::ValueKind;
use crate::limits::{
    BEGINNING_BYTES, COPY_MAX_BYTES, DRAW_CHECK_MAX_BYTES, KIB, ONE_LINE_MAX_BYTES,
    OUTLINE_MAX_BYTES, STUB_ABOVE_BYTES, WHOLE_TEXT_MAX_BYTES,
};
use crate::path::PathStep;
use crate::record::RecordId;
use crate::scan::machine::{Machine, Step};
use crate::scan::{JsonError, JsonFault, OneLine, Spacing, Validity, decode_string, one_line};
use crate::source::ReadAt;
use crate::span::Span;

/// The text of a record, wherever it is: in the file, in the file with its changes, or only in
/// memory. All that is drawn and opened goes through this.
#[derive(Clone, Copy)]
pub(crate) struct Text<'a> {
    pub(crate) bytes: &'a dyn ReadAt,
    /// Where it starts in `bytes`.
    pub(crate) start: u64,
    /// `None` when it is not known yet.
    pub(crate) end: Option<u64>,
    /// How far it is known how the text looks. A row ends there.
    pub(crate) known: u64,
    /// For the error about a way that leads to nothing.
    pub(crate) id: RecordId,
}

impl<'a> Text<'a> {
    fn of_record(bytes: &'a dyn ReadAt, record: &Record) -> Self {
        Self {
            bytes,
            start: record.text_start,
            end: record.text_end,
            known: u64::MAX,
            id: record.id(),
        }
    }

    /// All of `bytes`.
    pub(crate) fn whole(bytes: &'a dyn ReadAt, id: RecordId) -> Self {
        Self {
            bytes,
            start: 0,
            end: Some(bytes.size()),
            known: u64::MAX,
            id,
        }
    }

    /// Its end, or that of the source.
    fn limit(&self) -> u64 {
        self.end.unwrap_or_else(|| self.bytes.size())
    }

    fn size(&self) -> Option<u64> {
        self.end.map(|end| end - self.start)
    }
}

pub(super) fn draw(
    container: &dyn Container,
    record: &Record,
    whole: bool,
) -> Result<Drawn, Error> {
    let bytes = container.bytes();
    let key = match record.key {
        Some(key) => Some(shown_name(&*bytes, key)?),
        None => None,
    };
    draw_text(&Text::of_record(&*bytes, record), key, whole)
}

/// Makes a row. `key` is given as it is shown.
pub(crate) fn draw_text(text: &Text<'_>, key: Option<String>, whole: bool) -> Result<Drawn, Error> {
    let start = text.start;
    let read_end = text
        .limit()
        .min(start + DRAW_CHECK_MAX_BYTES)
        .min(text.known);
    let part = read(text.bytes, Span::new(start, read_end))?;
    let all_read = text.end == Some(read_end);
    let seen = Seen::of(&part, text.end.is_some());

    let size = text.size();
    let validity = if all_read {
        seen.validity()
    } else {
        Validity::Unchecked
    };
    if whole && all_read && size.is_some_and(|size| size <= WHOLE_TEXT_MAX_BYTES) {
        let line = OneLine {
            text: into_text(part),
            cut: false,
        };
        return Ok(Drawn {
            key,
            bytes: size,
            validity,
            line,
        });
    }
    let spacing = match seen.fault {
        None => Spacing::Remove,
        Some(error) => match error.fault {
            JsonFault::Incomplete | JsonFault::NotUtf8 => Spacing::Remove,
            _ => Spacing::Keep,
        },
    };
    let (shown, complete) = match seen.end {
        // The bytes behind the value belong to other records.
        Some(end) if text.end.is_none() => (&part[..end], true),
        _ if all_read => (&part[..], true),
        _ => (whole_characters(&part), false),
    };
    let mut line = one_line(shown, spacing);
    line.cut |= !complete;
    Ok(Drawn {
        key,
        bytes: size,
        validity,
        line,
    })
}

/// What a look at the first part of a record shows. Offsets count from the
/// start of the part.
struct Seen {
    /// The first bytes in a string that are not UTF-8. They lie before `fault`.
    bad_text: Option<u64>,
    fault: Option<JsonError>,
    /// The end of the value.
    end: Option<usize>,
}

impl Seen {
    /// `ends` says that nothing but white space may follow the value.
    fn of(part: &[u8], ends: bool) -> Self {
        let mut machine = Machine::lenient(0);
        let mut end = None;
        let fault = loop {
            match machine.next(part, 0, true) {
                Step::End { at, depth: 0 } => {
                    end = usize::try_from(at).ok();
                    if !ends {
                        break None;
                    }
                }
                Step::Fault(error) => break Some(error),
                Step::Done | Step::More => break None,
                _ => {}
            }
        };
        Self {
            bad_text: machine.bad_text(),
            fault,
            end,
        }
    }

    fn validity(&self) -> Validity {
        validity(self.bad_text, self.fault)
    }
}

/// The verdict on a record, as [`validate`](crate::scan::validate) gives it.
fn validity(bad_text: Option<u64>, fault: Option<JsonError>) -> Validity {
    let bad_text = bad_text.map(|offset| JsonError {
        fault: JsonFault::NotUtf8,
        offset,
    });
    bad_text.or(fault).map_or(Validity::Valid, Validity::Broken)
}

/// The name of a member of the file for its row.
pub(crate) fn shown_name(bytes: &dyn ReadAt, literal: Span) -> Result<String, Error> {
    // A letter takes at most 6 bytes, as `\u0061`. So this holds more letters
    // than are shown, and what breaks off at its end is never shown.
    let enough = 6 * (ONE_LINE_MAX_BYTES + 4);
    let part = Span::new(literal.start, literal.end.min(literal.start + enough));
    Ok(cut_name(decode_string(&read(bytes, part)?).into_owned()))
}

/// A name as a row has it.
pub(crate) fn cut_name(mut name: String) -> String {
    if name.len() as u64 > ONE_LINE_MAX_BYTES {
        cut_to(&mut name, ONE_LINE_MAX_BYTES);
        name.push('…');
    }
    name
}

/// Cuts a text between two characters.
fn cut_to(text: &mut String, limit: u64) {
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    text.truncate(text.floor_char_boundary(limit));
}

/// The bytes without a character at the end whose rest is missing.
fn whole_characters(bytes: &[u8]) -> &[u8] {
    let near_end = bytes.len().saturating_sub(3)..bytes.len();
    let cut = near_end.rev().find(|&at| bytes[at] >= 0xc0).filter(|&at| {
        std::str::from_utf8(&bytes[at..]).is_err_and(|error| error.error_len().is_none())
    });
    &bytes[..cut.unwrap_or(bytes.len())]
}

fn into_text(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
}

pub(super) fn read_value(
    container: &dyn Container,
    record: &Record,
    path: &[PathStep],
    full: bool,
    cancel: &Cancel,
) -> Result<Opened, Error> {
    let bytes = container.bytes();
    read_text(&Text::of_record(&*bytes, record), path, full, cancel)
}

/// Opens a text or a value in it.
pub(crate) fn read_text(
    text: &Text<'_>,
    path: &[PathStep],
    full: bool,
    cancel: &Cancel,
) -> Result<Opened, Error> {
    let bytes = text.bytes;
    if full && path.is_empty() {
        check_copy(text.size().unwrap_or(0))?;
    }
    let survey = Survey::of(text, cancel)?;
    let target = if path.is_empty() {
        Target {
            span: Span::new(text.start, survey.end),
            value: survey.value,
        }
    } else {
        find(text, survey.end, path, cancel)?
    };
    let size = target.span.len();
    let content = if full {
        check_copy(size)?;
        Content::Text(into_text(read(bytes, target.span)?))
    } else if size <= WHOLE_TEXT_MAX_BYTES {
        Content::Text(into_text(read(bytes, target.span)?))
    } else if path.is_empty() && survey.validity != Validity::Valid {
        Content::Beginning(beginning(bytes, target.span)?)
    } else {
        match target.value {
            Some((_, ValueKind::Array | ValueKind::Object)) => {
                Content::Outline(outline(bytes, target.span, path, cancel)?)
            }
            Some((start, _)) => {
                let span = Span::new(start, target.span.end);
                Content::Beginning(beginning(bytes, span)?)
            }
            None => Content::Beginning(beginning(bytes, target.span)?),
        }
    };
    Ok(Opened {
        validity: survey.validity,
        bytes: size,
        content,
    })
}

fn check_copy(size: u64) -> Result<(), Error> {
    if size > COPY_MAX_BYTES {
        return Err(Error::TooLarge {
            bytes: size,
            limit: COPY_MAX_BYTES,
        });
    }
    Ok(())
}

/// What to show, and where the value in it starts.
struct Target {
    span: Span,
    value: Option<(u64, ValueKind)>,
}

/// A whole record, read once.
struct Survey {
    validity: Validity,
    /// The end of its text.
    end: u64,
    value: Option<(u64, ValueKind)>,
}

impl Survey {
    fn of(text: &Text<'_>, cancel: &Cancel) -> Result<Self, Error> {
        let start = text.start;
        let limit = text.limit();
        let mut stream = Stream::new(text.bytes, Machine::lenient(start), limit, true, cancel);
        let mut value = None;
        let (end, fault) = loop {
            match stream.next()? {
                Step::Start { at, kind, depth: 0 } => value = Some((at, kind)),
                Step::End { at, depth: 0 } if text.end.is_none() => break (at, None),
                Step::Fault(error) => {
                    break (text.end.unwrap_or(error.offset), Some(error));
                }
                Step::Done | Step::More => break (limit, None),
                _ => {}
            }
        };
        let in_record = |offset: u64| offset - start;
        let fault = fault.map(|error| JsonError {
            offset: in_record(error.offset),
            ..error
        });
        Ok(Self {
            validity: validity(stream.machine().bad_text().map(in_record), fault),
            end,
            value,
        })
    }
}

/// The value at a path in a record.
fn find(text: &Text<'_>, limit: u64, path: &[PathStep], cancel: &Cancel) -> Result<Target, Error> {
    let search = Search {
        bytes: text.bytes,
        limit,
        registry: None,
        cancel,
    };
    if let Some(spot) = search.follow(text.start, path)?
        && let Some(end) = search.end_of(spot)?
    {
        return Ok(Target {
            span: Span::new(spot.start, end),
            value: Some((spot.start, spot.kind)),
        });
    }
    let mut place = text.id.to_string();
    for step in path {
        match step {
            PathStep::Key(name) => place.push_str(&format!(" → {name:?}")),
            PathStep::Position(position) => place.push_str(&format!(" → {position}")),
        }
    }
    Err(Error::BadId { place })
}

fn beginning(bytes: &dyn ReadAt, span: Span) -> Result<String, Error> {
    let end = span.end.min(span.start + BEGINNING_BYTES);
    let part = read(bytes, Span::new(span.start, end))?;
    let mut text = String::from_utf8_lossy(whole_characters(&part)).into_owned();
    // Bytes that are not UTF-8 have become longer.
    cut_to(&mut text, BEGINNING_BYTES);
    Ok(text)
}

/// The outline of the array or object in `span`, which `path` leads to.
///
/// Only its children can be stubs: a value deeper inside that is large enough
/// lies in a child that is larger still.
fn outline(
    bytes: &dyn ReadAt,
    span: Span,
    path: &[PathStep],
    cancel: &Cancel,
) -> Result<Outline, Error> {
    let mut stream = Stream::new(bytes, Machine::lenient(span.start), span.end, true, cancel);
    let mut parts = Parts::new(bytes, span.end);
    // Everything before this offset is in the parts.
    let mut written = span.start;
    let mut name = None;
    let mut position = 0;
    let mut child = (0, ValueKind::Null);
    let mut children = 0;
    loop {
        match stream.next()? {
            Step::Start { at, depth: 0, .. } => {
                if !parts.add(Span::new(written, at + 1))? {
                    // White space alone is too much. Leave it out.
                    parts.add(Span::new(at, at + 1))?;
                    return Ok(parts.finish(true));
                }
                written = at + 1;
            }
            Step::Key { span, depth: 1 } => name = Some(span),
            Step::Start { at, kind, depth: 1 } => {
                child = (at, kind);
                children = 0;
            }
            Step::Start { depth: 2, .. } => children += 1,
            Step::End { at, depth: 1 } => {
                let (start, kind) = child;
                let is_stub = at - start > STUB_ABOVE_BYTES;
                let text_end = if is_stub { start } else { at };
                if !parts.add(Span::new(written, text_end))? {
                    return Ok(parts.finish(true));
                }
                if is_stub {
                    let step = match name {
                        Some(name) => {
                            PathStep::Key(decode_string(&read(bytes, name)?).into_owned())
                        }
                        None => PathStep::Position(position),
                    };
                    parts.stub(Stub {
                        path: [path, &[step]].concat(),
                        kind,
                        bytes: at - start,
                        children,
                    });
                }
                written = at;
                position += 1;
            }
            Step::Done => {
                let fits = parts.add(Span::new(written, span.end))?;
                return Ok(parts.finish(!fits));
            }
            // The value was whole when it was looked for.
            Step::More | Step::Fault(_) => return Err(Error::Changed),
            _ => {}
        }
    }
}

/// How much is read at once for the texts of an outline.
const WINDOW_BYTES: u64 = 64 * KIB;

/// The parts of an outline as they are put together.
struct Parts<'a> {
    bytes: &'a dyn ReadAt,
    /// The end of the value. Nothing behind it is read.
    limit: u64,
    window: Vec<u8>,
    window_start: u64,
    done: Vec<OutlinePart>,
    /// The text after the last stub.
    text: String,
    /// Size of all texts.
    size: u64,
}

impl<'a> Parts<'a> {
    fn new(bytes: &'a dyn ReadAt, limit: u64) -> Self {
        Self {
            bytes,
            limit,
            window: Vec::new(),
            window_start: 0,
            done: Vec::new(),
            text: String::new(),
            size: 0,
        }
    }

    /// Adds a text. `false`, and nothing is added, when it does not fit.
    fn add(&mut self, span: Span) -> Result<bool, Error> {
        let left = OUTLINE_MAX_BYTES - self.size;
        // A text never gets shorter than its bytes.
        if span.len() > left {
            return Ok(false);
        }
        let window = Span::new(
            self.window_start,
            self.window_start + self.window.len() as u64,
        );
        if span.start < window.start || span.end > window.end {
            let size = span.len().max(WINDOW_BYTES);
            let end = self.limit.min(span.start + size);
            self.window = read(self.bytes, Span::new(span.start, end.max(span.end)))?;
            self.window_start = span.start;
        }
        let place = Span::new(span.start - self.window_start, span.end - self.window_start);
        let text = String::from_utf8_lossy(&self.window[place.range()]);
        if text.len() as u64 > left {
            return Ok(false);
        }
        self.text.push_str(&text);
        self.size += text.len() as u64;
        Ok(true)
    }

    fn stub(&mut self, stub: Stub) {
        self.end_text();
        self.done.push(OutlinePart::Stub(stub));
    }

    fn end_text(&mut self) {
        if !self.text.is_empty() {
            let text = std::mem::take(&mut self.text);
            self.done.push(OutlinePart::Text(text));
        }
    }

    fn finish(mut self, cut: bool) -> Outline {
        self.end_text();
        Outline {
            parts: self.done,
            cut,
        }
    }
}
