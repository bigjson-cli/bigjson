//! The bytes of the new file: those of the old one with the changes put in.

use std::fs::File;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::{self, Write};

use sha2::{Digest, Sha256};

use super::{SaveStep, Steps};
use crate::cancel::Cancel;
use crate::error::Error;
use crate::jsonl::{Counted, Counter};
use crate::overlay::{Edit, Edits};
use crate::record::RecordId;
use crate::save::not_written;
use crate::save::target::{Temporary, taken};
use crate::source::{ReadAt, SourceFile, first_record_offset};
use crate::span::Span;

/// How much is read at once.
const PART_BYTES: u64 = 1024 * 1024;

/// How much waits to be written at most: a part, and what changes put into it.
const BUFFER_BYTES: u64 = 2 * PART_BYTES;

/// A part of the old file that was copied.
struct Part {
    span: Span,
    hash: u64,
}

/// The old file on its way into the new one.
pub(super) struct Copying<'a> {
    source: &'a SourceFile,
    edits: Box<dyn Edits + 'a>,
    /// Those that no place was found for yet.
    wanted: &'a [u64],
    places: Vec<Option<u64>>,
    records: Vec<(RecordId, u64)>,
    /// The old bytes before this are copied, or gone.
    at: u64,
    /// The change that was put in last.
    last: Option<Edit>,
    /// All parts that were read, in their order. Those of bytes that are gone, too. `None`:
    /// nobody will read them again.
    parts: Option<Vec<Part>>,
    /// Its key is another one for each save, so nobody can look for two texts with the same
    /// hash.
    hash: RandomState,
    /// Bytes of the old file.
    buffer: Vec<u8>,
}

impl<'a> Copying<'a> {
    pub fn new(
        source: &'a SourceFile,
        edits: Box<dyn Edits + 'a>,
        wanted: &'a [u64],
        is_read_again: bool,
    ) -> Result<Self, Error> {
        if !wanted.is_sorted() {
            return Err(Error::Fault);
        }
        Ok(Self {
            source,
            edits,
            wanted,
            places: Vec::with_capacity(wanted.len()),
            records: Vec::new(),
            at: 0,
            last: None,
            parts: is_read_again.then(Vec::new),
            hash: RandomState::new(),
            buffer: Vec::new(),
        })
    }

    /// How many bytes of the old file are dealt with.
    pub fn at(&self) -> u64 {
        self.at
    }

    /// Copies all bytes that the file had when it was opened, with the changes in them.
    pub fn all(&mut self, new: &mut NewFile<'_>) -> Result<(), Error> {
        let size = self.source.size();
        let mut next = self.next_edit(new.steps.cancel)?;
        let mut from = 0;
        while from < size {
            let part = Span::new(from, size.min(from + PART_BYTES));
            self.read(part, new)?;
            while let Some(edit) = next.take_if(|edit| edit.splice.span.start < part.end) {
                self.copy(part, edit.splice.span.start, new)?;
                self.put_in(edit, new)?;
                next = self.next_edit(new.steps.cancel)?;
            }
            self.copy(part, part.end, new)?;
            from = part.end;
        }
        while let Some(edit) = next {
            self.put_in(edit, new)?;
            next = self.next_edit(new.steps.cancel)?;
        }
        Ok(())
    }

    /// Copies what has come behind the bytes of [`all`](Self::all), up to `size`.
    pub fn go_on(&mut self, size: u64, new: &mut NewFile<'_>) -> Result<(), Error> {
        if self.at == self.source.size() && size > self.at && self.is_last_record_changed()? {
            return Err(Error::Changed);
        }
        while self.at < size {
            let part = Span::new(self.at, size.min(self.at + PART_BYTES));
            self.read(part, new)?;
            self.copy(part, part.end, new)?;
        }
        Ok(())
    }

    /// Reads all that was copied once more. Other bytes than the first time are
    /// [`Error::Changed`], and [`Error::Fault`] when nobody has said that this will come.
    pub fn read_again(&mut self, new: &mut NewFile<'_>) -> Result<(), Error> {
        self.compare_all(|| {
            // The same number again: this takes time, and somebody waits.
            new.tell_progress();
            new.steps.go_on()
        })
    }

    /// The same when the new file has its name. `false`: they are the same, or it cannot be
    /// told.
    pub fn has_changed(&mut self) -> bool {
        matches!(self.compare_all(|| Ok(())), Err(Error::Changed))
    }

    /// `each` comes after each part.
    fn compare_all(&mut self, mut each: impl FnMut() -> Result<(), Error>) -> Result<(), Error> {
        for part in self.parts.as_ref().ok_or(Error::Fault)? {
            self.buffer.resize(part.span.range().len(), 0);
            self.source.read_now(part.span.start, &mut self.buffer)?;
            if hash_of(&self.hash, &self.buffer) != part.hash {
                return Err(Error::Changed);
            }
            each()?;
        }
        Ok(())
    }

    /// The places of the wanted bytes and of the new records.
    pub fn finish(&mut self) -> (Vec<Option<u64>>, Vec<(RecordId, u64)>) {
        // There is no byte at the others.
        self.places
            .resize(self.places.len() + self.wanted.len(), None);
        self.wanted = &[];
        let records = std::mem::take(&mut self.records);
        (std::mem::take(&mut self.places), records)
    }

    /// The next change, which must stand behind the one before it.
    fn next_edit(&mut self, cancel: &Cancel) -> Result<Option<Edit>, Error> {
        let next = self.edits.next(cancel)?;
        let before = self.last.as_ref().map_or(0, |edit| edit.splice.span.end);
        match &next {
            Some(Edit { splice, .. })
                if splice.span.start < before || splice.span.end > self.source.size() =>
            {
                Err(Error::Fault)
            }
            _ => Ok(next),
        }
    }

    /// Reads a part of the old file into the buffer. What was made of the part before it is
    /// written first, so that the step "write" is told before any of this.
    fn read(&mut self, span: Span, new: &mut NewFile<'_>) -> Result<(), Error> {
        new.empty_buffer()?;
        // Told for each part, also when nothing was written since the last one: to read what
        // is deleted takes as long.
        new.told = None;
        new.begin_to_write()?;
        self.buffer.resize(span.range().len(), 0);
        self.source.read_now(span.start, &mut self.buffer)?;
        if let Some(parts) = &mut self.parts {
            let hash = hash_of(&self.hash, &self.buffer);
            parts.push(Part { span, hash });
        }
        Ok(())
    }

    /// Copies the bytes up to `end` that are not dealt with yet. The buffer holds `part`.
    fn copy(&mut self, part: Span, end: u64, new: &mut NewFile<'_>) -> Result<(), Error> {
        // A change can have taken out more than this part.
        if self.at >= end {
            return Ok(());
        }
        while let [place, rest @ ..] = self.wanted
            && *place < end
        {
            self.places.push(Some(new.length + (place - self.at)));
            self.wanted = rest;
        }
        let from = Span::new(part.start, self.at).range().len();
        let to = Span::new(part.start, end).range().len();
        new.push(&self.buffer[from..to])?;
        self.at = end;
        Ok(())
    }

    /// Puts the text of a change in the place of its bytes. All before it is copied.
    fn put_in(&mut self, edit: Edit, new: &mut NewFile<'_>) -> Result<(), Error> {
        if let Some(seen) = &edit.seen {
            let now: [u8; 32] = Sha256::digest(self.source.read_span(seen.span)?).into();
            if now != seen.hash {
                return Err(Error::Changed);
            }
        }
        let is_gone = |place: &u64| *place < edit.splice.span.end;
        let gone = self.wanted.iter().take_while(|place| is_gone(place));
        let gone = gone.count();
        self.places.resize(self.places.len() + gone, None);
        self.wanted = &self.wanted[gone..];
        let places = edit.records.iter();
        self.records
            .extend(places.map(|(id, offset)| (*id, new.length + offset)));
        new.push(&edit.splice.text)?;
        self.at = edit.splice.span.end;
        self.last = Some(edit);
        Ok(())
    }

    /// Whether bytes that come behind the old ones go on a record that has a change: the
    /// last one, when it had no line end. They belong to the record as it was then, so the
    /// change cannot be kept (design spec, section 6, "Changes on disk").
    fn is_last_record_changed(&self) -> Result<bool, Error> {
        let Some(Edit { splice, .. }) = &self.last else {
            return Ok(false);
        };
        let size = self.source.size();
        // Behind a byte-order mark, if there is one.
        let first = first_record_offset(self.source)?;
        let starts_line = |at: u64| -> Result<bool, Error> {
            Ok(at <= first || self.source.read_span(Span::new(at - 1, at))? == b"\n")
        };
        let mut from = splice.span.end;
        while from < size {
            let part = Span::new(from, size.min(from + PART_BYTES));
            if self.source.read_span(part)?.contains(&b'\n') {
                return Ok(false);
            }
            from = part.end;
        }
        // It has changed whole lines right before the last one, or something in that one.
        let leaves_a_line = if splice.text.is_empty() {
            starts_line(splice.span.start)?
        } else {
            splice.text.ends_with(b"\n")
        };
        Ok(!(leaves_a_line && starts_line(splice.span.end)?))
    }
}

fn hash_of(hash: &RandomState, bytes: &[u8]) -> u64 {
    let mut hasher = hash.build_hasher();
    hasher.write(bytes);
    hasher.finish()
}

/// Counts lines behind a byte-order mark, which is known only from the first bytes.
#[derive(Default)]
struct Counting {
    head: Vec<u8>,
    counter: Option<Counter>,
}

impl Counting {
    /// Enough to know a mark.
    const HEAD_BYTES: usize = crate::limits::ENCODING_PROBE_BYTES as usize;

    fn add(&mut self, bytes: &[u8]) {
        if let Some(counter) = &mut self.counter {
            counter.add(bytes);
            return;
        }
        self.head.extend(bytes);
        if self.head.len() >= Self::HEAD_BYTES {
            let _ = self.counter();
        }
    }

    fn counter(&mut self) -> &mut Counter {
        let head = std::mem::take(&mut self.head);
        self.counter.get_or_insert_with(|| {
            // A start that is refused is found by whoever opens the file.
            let start = first_record_offset(&head).unwrap_or(0);
            let mut counter = Counter::new(start);
            counter.add(&head[Span::new(0, start).range().len()..]);
            counter
        })
    }

    fn finish(mut self) -> Counted {
        self.counter();
        self.counter.map(Counter::finish).unwrap_or_default()
    }
}

/// The new file while it has its temporary name. Dropped, it is deleted.
pub(super) struct NewFile<'a> {
    /// `None` when it was closed after it was brought to the disk. It stands before
    /// `temporary`, because Windows deletes no file that is open like this.
    file: Option<File>,
    temporary: Temporary,
    pub steps: Steps<'a>,
    progress: &'a mut dyn FnMut(u64, u64),
    /// About how many bytes there will be.
    about: u64,
    counting: Option<Counting>,
    /// What waits to be written.
    buffer: Vec<u8>,
    /// All bytes, those in the buffer included.
    length: u64,
    written: u64,
    /// The last [`SaveStep::Write`] that was told.
    told: Option<u64>,
}

impl<'a> NewFile<'a> {
    pub fn new(
        (file, temporary): (File, Temporary),
        steps: Steps<'a>,
        progress: &'a mut dyn FnMut(u64, u64),
        about: u64,
    ) -> Self {
        Self {
            file: Some(file),
            temporary,
            steps,
            progress,
            about,
            counting: None,
            buffer: Vec::new(),
            length: 0,
            written: 0,
            told: None,
        }
    }

    pub fn count_lines(&mut self) {
        self.counting = Some(Counting::default());
    }

    fn begin_to_write(&mut self) -> Result<(), Error> {
        if self.told != Some(self.written) {
            self.told = Some(self.written);
            self.steps.begin(SaveStep::Write(self.written))?;
        }
        Ok(())
    }

    fn push(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let most = Span::new(0, BUFFER_BYTES).range().len();
        if self.buffer.len() + bytes.len() > most {
            self.empty_buffer()?;
        }
        self.length += bytes.len() as u64;
        if bytes.len() > most {
            return self.write(bytes);
        }
        self.buffer.extend_from_slice(bytes);
        Ok(())
    }

    fn empty_buffer(&mut self) -> Result<(), Error> {
        if self.buffer.is_empty() {
            return Ok(());
        }
        let mut buffer = std::mem::take(&mut self.buffer);
        self.write(&buffer)?;
        buffer.clear();
        self.buffer = buffer;
        Ok(())
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.begin_to_write()?;
        let written = self.open_file().and_then(|file| file.write_all(bytes));
        written.map_err(|error| not_written(self.steps.target, error))?;
        if let Some(counting) = &mut self.counting {
            counting.add(bytes);
        }
        self.written += bytes.len() as u64;
        self.tell_progress();
        Ok(())
    }

    /// The file, opened again if it was closed.
    fn open_file(&mut self) -> io::Result<&mut File> {
        if self.file.is_none() {
            let mut options = std::fs::OpenOptions::new();
            options.append(true);
            #[cfg(windows)]
            {
                const FILE_SHARE_READ: u32 = 1;
                std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, FILE_SHARE_READ);
            }
            self.file = Some(options.open(self.temporary.path())?);
        }
        self.file.as_mut().ok_or_else(taken)
    }

    fn tell_progress(&mut self) {
        (self.progress)(self.written, self.about.max(self.written));
    }

    /// Returns when all of it is on the disk, with its rights. Gives it as it is open for
    /// reading.
    pub fn bring_to_disk(
        &mut self,
        take_rights: impl FnOnce(&Temporary) -> io::Result<()>,
        sync: impl FnOnce(&File) -> io::Result<()>,
    ) -> Result<SourceFile, Error> {
        self.empty_buffer()?;
        self.steps.begin(SaveStep::Sync)?;
        let failed = |error| not_written(self.steps.target, error);
        take_rights(&self.temporary).map_err(failed)?;
        if let Some(file) = &self.file {
            sync(file).map_err(failed)?;
        }
        // Windows writes the time of a file when it is closed, and that is a part of its
        // identity.
        if cfg!(windows) {
            self.file = None;
        }
        self.steps.begin(SaveStep::Reopen)?;
        let ready = SourceFile::open(self.temporary.path()).map_err(|error| match error {
            Error::Read(reason) => not_written(self.steps.target, reason),
            _ => not_written(self.steps.target, taken()),
        })?;
        // Somebody can have taken the name. A link to the new file is found with the rename.
        let is_same = ready.size() == self.length
            && ready
                .metadata()
                .is_ok_and(|facts| self.temporary.is_same(&facts));
        if is_same {
            Ok(ready)
        } else {
            Err(not_written(self.steps.target, taken()))
        }
    }

    /// Closes it. It is still deleted when the temporary file is dropped.
    pub fn finish(mut self) -> (Temporary, Option<Counted>, u64) {
        self.about = self.written;
        self.tell_progress();
        let lines = self.counting.map(Counting::finish);
        (self.temporary, lines, self.length)
    }
}
