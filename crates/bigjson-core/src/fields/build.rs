//! The test that makes indexes: it reads the chunks that are missing.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use super::FieldIndexes;
use super::format::{Draft, What, names};
use super::part::{Part, Step, lock};
use crate::cancel::Cancel;
use crate::column::{ColumnBuilder, RecordState, Records};
use crate::container::{Chunk, Container, Walk};
use crate::error::Error;
use crate::kind::ContainerKind;
use crate::pass::{Answered, Candidate, RecordTest, Verdict};
use crate::path::PathStep;
use crate::scan::Picker;
use crate::span::Span;
use crate::truth::Truth;

/// A build that waits for another one looks this often whether it was cancelled.
const CANCEL_CHECK_INTERVAL: Duration = Duration::from_millis(20);

pub(super) struct Build {
    indexes: Arc<FieldIndexes>,
    /// The records parts and the fields. Empty when the folder was cleared.
    parts: Vec<Arc<Part>>,
    seen: Mutex<Seen>,
}

/// The chunks that this build is done with.
#[derive(Default)]
struct Seen {
    held: HashSet<u64>,
    /// Those that cannot be held yet, and how large the file was then.
    open: HashMap<u64, u64>,
}

/// The parts of a chunk that was read, and where each belongs.
type Drafts = Vec<(Arc<Part>, Draft)>;

/// Parts of a chunk that only this thread works on. They are given back also after a
/// panic.
struct Taken<'a> {
    indexes: &'a FieldIndexes,
    chunk: u64,
    parts: Vec<Arc<Part>>,
}

impl<'a> Taken<'a> {
    /// Takes those that nobody has.
    fn some_of(indexes: &'a FieldIndexes, chunk: u64, parts: &[Arc<Part>]) -> Self {
        let mut taken = lock(&indexes.taken);
        let is_free = |part: &&Arc<Part>| taken.insert((part.stem().to_owned(), chunk));
        let parts = parts.iter().filter(is_free).cloned().collect();
        Self {
            indexes,
            chunk,
            parts,
        }
    }
}

impl Drop for Taken<'_> {
    fn drop(&mut self) {
        let mut taken = lock(&self.indexes.taken);
        for part in &self.parts {
            taken.remove(&(part.stem().to_owned(), self.chunk));
        }
        drop(taken);
        self.indexes.given_back.notify_all();
    }
}

/// What is missing of a chunk.
enum Missing {
    /// Nothing. The chunk has so many records.
    Nothing(u32),
    These(Vec<Arc<Part>>),
    /// Two parts of the chunk had different numbers of records. All were given up.
    Disagreed,
}

impl Build {
    pub(super) fn new(
        indexes: &Arc<FieldIndexes>,
        records: Arc<Part>,
        fields: Vec<Arc<Part>>,
    ) -> Self {
        let mut parts = vec![records];
        parts.extend(fields);
        Self {
            indexes: Arc::clone(indexes),
            parts,
            seen: Mutex::default(),
        }
    }

    /// One that does nothing.
    pub(super) fn nothing(indexes: &Arc<FieldIndexes>) -> Self {
        Self {
            indexes: Arc::clone(indexes),
            parts: Vec::new(),
            seen: Mutex::default(),
        }
    }

    fn missing(&self, chunk: &Chunk) -> Result<Missing, Error> {
        let place = &self.indexes.place;
        let mut records = None;
        let mut missing = Vec::new();
        let mut has_field = false;
        for part in &self.parts {
            if part.is_deleted() {
                continue;
            }
            has_field |= part.what != What::Records;
            match part.held(place, chunk)? {
                None => missing.push(Arc::clone(part)),
                Some(piece) if *records.get_or_insert(piece.records) != piece.records => {
                    // One of the two is about something else. Nobody knows which.
                    for part in &self.parts {
                        part.drop_chunk(chunk.index);
                    }
                    return Ok(Missing::Disagreed);
                }
                Some(_) => {}
            }
        }
        // Without a field, or without files, there is nothing to do.
        Ok(if missing.is_empty() || !has_field {
            Missing::Nothing(records.unwrap_or(0))
        } else {
            Missing::These(missing)
        })
    }

    /// Reads the chunk and makes the parts. Also gives the number of its records.
    /// `None`: it can still change when the file grows. `size` is that of the file
    /// before.
    fn read(
        &self,
        container: &dyn Container,
        chunk: &Chunk,
        how: Walk<'_>,
        parts: &[Arc<Part>],
        size: u64,
    ) -> Result<(u32, Option<Drafts>), Error> {
        let fields: Vec<&Arc<Part>> = parts
            .iter()
            .filter(|part| part.what != What::Records)
            .collect();
        let steps = |part: &&Arc<Part>| match &part.what {
            What::Records => Vec::new(),
            What::Field(field) => {
                let names = names(field).unwrap_or_default().into_iter();
                names.map(|name| PathStep::Key(name.to_owned())).collect()
            }
        };
        let picker = Picker::new(&fields.iter().map(steps).collect::<Vec<_>>());
        let mut builders: Vec<_> = fields.iter().map(|_| ColumnBuilder::new()).collect();
        let mut found = vec![None; fields.len()];
        let mut records = Records::new(chunk.span.start);
        // Where the last record ends. `None`: nobody knows.
        let mut last_end = Some(chunk.span.start);
        let count = container.walk(chunk, how, &mut |walked| {
            let state = match walked.text {
                None => RecordState::Unread,
                Some(text) => {
                    found.fill(None);
                    match picker.pick_within(text, &mut found, how.cancel) {
                        None => return Err(Error::Cancelled),
                        Some(Err(_)) => RecordState::Broken,
                        Some(Ok(())) => {
                            for (builder, value) in builders.iter_mut().zip(&found) {
                                builder.add(
                                    value.map(|value| (value.kind, &text[value.span.range()])),
                                );
                            }
                            RecordState::Valid
                        }
                    }
                }
            };
            if state != RecordState::Valid {
                builders.iter_mut().for_each(ColumnBuilder::add_unknown);
            }
            let bytes = walked.record.text().map_or(0, Span::len);
            records.add(walked.record.start, bytes, state);
            last_end = walked.record.text_end;
            Ok(())
        })?;
        // A walk that was stopped can end like one that was not. What is written comes
        // only from one that was not: a piece is never made of a part of the records.
        if how.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let Some(reach) = last_end
            .map(|end| end_of_line(container, end, size))
            .transpose()?
            .flatten()
        else {
            return Ok((count, None));
        };
        let reach = reach.max(chunk.span.end);
        let draft = |summary, body| {
            let draft = Draft::new(chunk.index, chunk.span, reach, count, summary, body);
            draft.ok_or(Error::Fault)
        };
        let mut drafts = Vec::with_capacity(parts.len());
        if let Some(part) = parts.iter().find(|part| part.what == What::Records) {
            drafts.push((Arc::clone(part), draft(Vec::new(), records.to_bytes())?));
        }
        drop(records);
        for (part, builder) in fields.into_iter().zip(builders) {
            let (summary, column) = builder.finish();
            let draft = draft(summary.to_bytes(), column.to_bytes())?;
            drafts.push((Arc::clone(part), draft));
        }
        Ok((count, Some(drafts)))
    }

    /// `false` when the folder was cleared.
    fn write(&self, part: &Arc<Part>, draft: &Draft) -> Result<bool, Error> {
        let place = &self.indexes.place;
        // Not kept from the last piece: it can have stopped counting.
        let stamp = place.folder.stamp()?;
        // Only a test does something here.
        let _ = place.step(Step::BeforePiece, part.stem());
        let written = place
            .folder
            .while_current(|| part.append(place, draft, stamp))?;
        if written.is_none() {
            self.indexes.forget_cleared();
            return Ok(false);
        }
        if let What::Field(field) = &part.what
            && part.is_too_large()
        {
            self.indexes.remove(field)?;
            return Err(Error::IndexRefused {
                reason: format!(
                    "An index on `{field}` would take more than half as much space as the file"
                ),
            });
        }
        Ok(true)
    }

    /// Notes what became of a chunk. When all are done, the indexes are complete.
    fn note(&self, container: &dyn Container, chunk: u64, is_held: bool, size: u64) {
        let is_complete = {
            let mut seen = lock(&self.seen);
            if is_held {
                seen.open.remove(&chunk);
                seen.held.insert(chunk);
            } else {
                seen.held.remove(&chunk);
                seen.open.insert(chunk, size);
            }
            let chunks = container.chunks();
            let now = container.bytes().size();
            chunks.complete
                && (seen.held.len() + seen.open.len()) as u64 == chunks.known
                && seen.open.values().all(|&then| then == now)
        };
        if is_complete {
            let now = SystemTime::now();
            self.parts.iter().for_each(|part| part.is_complete_at(now));
        }
    }

    fn do_chunk(
        &self,
        container: &dyn Container,
        chunk: &Chunk,
        how: Walk<'_>,
    ) -> Result<Answered, Error> {
        // Asked first: when the file grows during the walk, the chunk is taken for one
        // that can change, and is asked for again.
        let size = container.bytes().size();
        if !can_be_final(container, chunk, size)? {
            self.note(container, chunk.index, false, size);
            return Ok(nothing_matches(0, true));
        }
        // What this thread has written counts as done, whatever becomes of it.
        let mut written: HashSet<String> = HashSet::new();
        let mut has_disagreed = false;
        loop {
            if how.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let mut missing = match self.missing(chunk)? {
                Missing::Nothing(records) => {
                    self.note(container, chunk.index, true, size);
                    return Ok(nothing_matches(records, false));
                }
                Missing::These(missing) => missing,
                // Once more from the start. When that does not help either, the file is
                // being changed.
                Missing::Disagreed if has_disagreed => return Err(Error::Changed),
                Missing::Disagreed => {
                    has_disagreed = true;
                    written.clear();
                    continue;
                }
            };
            missing.retain(|part| !written.contains(part.stem()));
            if missing.is_empty() {
                self.note(container, chunk.index, true, size);
                return Ok(nothing_matches(0, false));
            }
            // Only a test does something here.
            let _ = self.indexes.place.step(Step::BeforeTaking, "");
            let taken = Taken::some_of(&self.indexes, chunk.index, &missing);
            if taken.parts.is_empty() {
                // Another build writes them. This one holds nothing while it waits.
                drop(taken);
                self.wait_for(chunk.index, &missing);
                continue;
            }
            // One that was written between the question and the taking is not written
            // again.
            let mut parts = Vec::with_capacity(taken.parts.len());
            for part in &taken.parts {
                if part.held(&self.indexes.place, chunk)?.is_none() {
                    parts.push(Arc::clone(part));
                }
            }
            if parts.is_empty() {
                continue;
            }
            let (records, drafts) = self.read(container, chunk, how, &parts, size)?;
            let Some(drafts) = drafts else {
                self.note(container, chunk.index, false, size);
                return Ok(nothing_matches(records, true));
            };
            for (part, draft) in &drafts {
                if !self.write(part, draft)? {
                    return Ok(nothing_matches(records, false));
                }
                written.insert(part.stem().to_owned());
            }
            // The parts that others had can disagree now, or are still to come.
        }
    }

    /// Waits until one of these is free, or for a moment.
    fn wait_for(&self, chunk: u64, parts: &[Arc<Part>]) {
        let taken = lock(&self.indexes.taken);
        let is_taken = |part: &Arc<Part>| taken.contains(&(part.stem().to_owned(), chunk));
        if parts.iter().all(is_taken) {
            let waited = self
                .indexes
                .given_back
                .wait_timeout(taken, CANCEL_CHECK_INTERVAL);
            drop(waited.unwrap_or_else(PoisonError::into_inner));
        }
    }
}

/// Whether the records of this chunk may stay as they are, whatever is added to the
/// file, as far as that can be told without reading it. `size` is that of the file.
///
/// In a file of lines that is so when the file goes on behind the chunk. A document
/// does not grow, but its last chunk can end with the file. It is told from lines by
/// the bracket there: where lines end with one, the last record ends with the file.
fn can_be_final(container: &dyn Container, chunk: &Chunk, size: u64) -> Result<bool, Error> {
    if chunk.span.end < size {
        return Ok(true);
    }
    let bracket = match container.kind() {
        ContainerKind::List => b']',
        ContainerKind::Object => b'}',
    };
    let mut last = [0];
    let read = container
        .bytes()
        .read_at(size.saturating_sub(1), &mut last)?;
    Ok(read == 1 && last == [bracket])
}

/// Up to where the file must stay as it is, so that a record with this end stays as
/// it is: behind its line end, when it has one. `None` when the record ends with the
/// first `size` bytes: then it can go on.
fn end_of_line(container: &dyn Container, end: u64, size: u64) -> Result<Option<u64>, Error> {
    if end >= size {
        return Ok(None);
    }
    let mut after = [0; 2];
    let read = container.bytes().read_at(end, &mut after)?;
    Ok(Some(match &after[..read] {
        [b'\r', b'\n'] => end + 2,
        [b'\n', ..] => end + 1,
        _ => end,
    }))
}

/// The answer of a build about a chunk with so many records.
fn nothing_matches(records: u32, is_open_ended: bool) -> Answered {
    let nothing = vec![0; records.div_ceil(64) as usize];
    Answered {
        records,
        matches: nothing.clone(),
        open: nothing.clone(),
        valid: nothing,
        starts: Vec::new(),
        is_open_ended,
    }
}

impl RecordTest for Build {
    /// Never asked: each chunk is done as a whole.
    fn test(&self, _record: &Candidate<'_>, _cancel: &Cancel) -> Result<Verdict, Error> {
        Ok(Verdict {
            truth: Truth::False,
            valid: None,
        })
    }

    fn needs_number(&self) -> bool {
        false
    }

    fn whole_chunk(
        &self,
        container: &dyn Container,
        chunk: &Chunk,
        how: Walk<'_>,
    ) -> Result<Option<Answered>, Error> {
        if self.parts.is_empty() || self.indexes.place.is_cleared() {
            return Ok(Some(nothing_matches(0, false)));
        }
        self.do_chunk(container, chunk, how).map(Some)
    }

    /// The result is on the disk.
    fn is_kept(&self) -> bool {
        false
    }
}
