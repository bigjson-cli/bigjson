//! One data file with its list: the records parts of a container, or the columns of a
//! field.
//!
//! Everything that changes a file here runs in
//! [`IndexFolder::while_current`]: the functions that say so are called inside of it,
//! and call nothing that changes the folder.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use bigjson_text::indexes;

use super::Room;
use super::format::{
    Draft, LIST_MAX_BYTES, List, Opened, PIECE_HEAD_BYTES, Piece, What, data_head, names,
    open_piece, read_data_head, seal_of,
};
use crate::container::Chunk;
use crate::error::Error;
use crate::limits::{FIELD_INDEX_MAX_SHARE, FIELD_INDEX_MIN_CHUNKS};
use crate::path::ContainerPath;
use crate::saved::{
    IndexFolder, Seal, hash_of, make_folder, name_of, not_written, patiently, random, write_new,
};

/// What the names of the files end with.
const DATA_END: &str = ".data";
const LIST_END: &str = ".list";
const TEMPORARY_END: &str = ".tmp";
/// The name of the files of the records parts, up to the point.
const RECORDS: &str = "records";
/// Two fields can have one hash. The later one gets the next.
const STEMS_MAX: u32 = 16;

/// A lock is held only for a few assignments, or by something that leaves nothing
/// half done behind it.
pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a test can stop, count, or let fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// A build knows what is missing of a chunk, and is about to take it.
    BeforeTaking,
    /// A piece is about to be written. The folder can still be cleared.
    BeforePiece,
    /// The same, and the folder cannot be cleared any more. A failure is one of the
    /// system.
    Piece,
    /// A list is about to be written. The folder can still be cleared.
    BeforeList,
    /// The head and the summary of a piece are read.
    Summary,
    /// The body of one.
    Body,
}

/// Called with the name of the file, up to the point.
#[cfg(test)]
pub(super) type Hook = Arc<dyn Fn(Step, &str) -> io::Result<()> + Send + Sync>;

/// Where the field indexes of a container lie.
pub(super) struct Place {
    pub(super) folder: IndexFolder,
    pub(super) room: Arc<Room>,
    path: PathBuf,
    /// The name of the folder, and the whole hash that it begins.
    name: String,
    hash: [u8; 32],
    #[cfg(test)]
    pub(super) hook: Mutex<Option<Hook>>,
}

impl Place {
    pub(super) fn new(folder: &IndexFolder, container: &ContainerPath, room: &Arc<Room>) -> Self {
        let name = name_of(container);
        Self {
            path: folder.path().join(&name),
            folder: folder.clone(),
            room: Arc::clone(room),
            name,
            hash: hash_of(container),
            #[cfg(test)]
            hook: Mutex::default(),
        }
    }

    #[cfg(test)]
    pub(super) fn step(&self, step: Step, stem: &str) -> io::Result<()> {
        let hook = lock(&self.hook).clone();
        hook.map_or(Ok(()), |hook| hook(step, stem))
    }

    #[cfg(not(test))]
    #[inline(always)]
    #[expect(clippy::unused_self, clippy::unnecessary_wraps)]
    pub(super) fn step(&self, _step: Step, _stem: &str) -> io::Result<()> {
        Ok(())
    }

    /// Whether the folder was given up. Whoever still has it writes nothing.
    pub(super) fn is_cleared(&self) -> bool {
        matches!(self.folder.while_current(|| Ok(())), Ok(None))
    }

    /// Whether the folder is there, and neither it nor one of the two around it is a
    /// link.
    fn is_in_place(&self) -> bool {
        let around = self.folder.path().parent();
        let around = around.filter(|around| !around.as_os_str().is_empty());
        around
            .into_iter()
            .chain([self.folder.path(), &self.path])
            .all(|place| fs::symlink_metadata(place).is_ok_and(|facts| facts.is_dir()))
    }

    fn make(&self) -> io::Result<()> {
        self.folder.make()?;
        match fs::symlink_metadata(&self.path) {
            Ok(facts) if facts.is_dir() => Ok(()),
            Ok(_) => {
                let reason = indexes::FOLDER_TAKEN.as_str();
                Err(io::Error::new(io::ErrorKind::NotADirectory, reason))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => make_folder(&self.path),
            Err(error) => Err(error),
        }
    }

    fn file(&self, stem: &str, end: &str) -> PathBuf {
        self.path.join(format!("{stem}{end}"))
    }

    /// Puts a file with these bytes in the place of the old one. Nobody ever reads
    /// half a file.
    fn replace(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut temporary = path.to_owned().into_os_string();
        temporary.push(format!(".{:016x}{TEMPORARY_END}", random()));
        let temporary = PathBuf::from(temporary);
        let written =
            write_new(&temporary, bytes).and_then(|()| patiently(|| fs::rename(&temporary, path)));
        if written.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        written
    }

    /// Whether a piece says something about the file as it is saved.
    fn believes(&self, piece: &Piece) -> bool {
        self.folder.believes(piece.stamp, piece.reach)
    }

    /// Reads all indexes, and deletes what is of no use. Runs in `while_current`. The
    /// files of the records parts come first, if they are there.
    pub(super) fn load(&self) -> Vec<Part> {
        if !self.is_in_place() {
            return Vec::new();
        }
        let mut stems: Vec<String> = Vec::new();
        let entries = fs::read_dir(&self.path).into_iter().flatten().flatten();
        for entry in entries {
            let name = entry.file_name();
            let Some((stem, end)) = name.to_str().and_then(|name| name.split_once('.')) else {
                continue;
            };
            if !is_stem(stem) {
                continue;
            }
            match end {
                "data" => stems.push(stem.to_owned()),
                // One without data goes further down.
                "list" => {}
                // What a crash has left behind.
                _ if end.ends_with(TEMPORARY_END) => {
                    self.room.free(delete(&entry.path()).unwrap_or(0));
                }
                _ => {}
            }
        }
        // The order of a folder is any. The records parts come first.
        stems.sort_unstable_by_key(|stem| (stem != RECORDS, stem.clone()));
        let mut parts: Vec<Part> = Vec::new();
        for stem in stems {
            match Part::load(self, &stem) {
                Ok(Some(part)) if parts.iter().all(|other| other.what != part.what) => {
                    parts.push(part);
                }
                // The next time it may be readable.
                Err(_) => {}
                Ok(_) => {
                    let list = self.delete(&stem, LIST_END);
                    let data = self.delete(&stem, DATA_END);
                    self.room.free(list.unwrap_or(0) + data.unwrap_or(0));
                }
            }
        }
        let entries = fs::read_dir(&self.path).into_iter().flatten().flatten();
        for entry in entries {
            let name = entry.file_name();
            let stem = name.to_str().and_then(|name| name.strip_suffix(LIST_END));
            if let Some(stem) = stem.filter(|stem| is_stem(stem))
                && !self.is_there(stem, DATA_END)
            {
                self.room.free(self.delete(stem, LIST_END).unwrap_or(0));
            }
        }
        parts
    }

    /// The bytes that a file takes. 0 for anything else.
    fn size(&self, stem: &str, end: &str) -> u64 {
        let facts = fs::symlink_metadata(self.file(stem, end)).ok();
        facts
            .filter(fs::Metadata::is_file)
            .map_or(0, |facts| facts.len())
    }

    fn is_there(&self, stem: &str, end: &str) -> bool {
        fs::symlink_metadata(self.file(stem, end)).is_ok()
    }

    /// The bytes that this file took. Of a link only the link itself goes.
    fn delete(&self, stem: &str, end: &str) -> Result<u64, Error> {
        delete(&self.file(stem, end))
    }

    /// Deletes the folder, if nothing is in it.
    pub(super) fn leave(&self) {
        let _ = fs::remove_dir(&self.path);
    }
}

/// Deletes a file, or a link. A folder there is not ours.
fn delete(path: &Path) -> Result<u64, Error> {
    let facts = match fs::symlink_metadata(path) {
        Ok(facts) if facts.is_dir() => return Ok(0),
        Ok(facts) => facts,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(not_written(path, error)),
    };
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(not_written(path, error)),
        _ if facts.is_file() => Ok(facts.len()),
        _ => Ok(0),
    }
}

/// `records`, or 8 hex digits. [`IndexFolder::clear`] deletes only these.
fn is_stem(stem: &str) -> bool {
    let is_hex = |byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    stem == RECORDS || (stem.len() == 8 && stem.bytes().all(is_hex))
}

/// The names that the files of a part can have, best first.
fn stems(what: &What) -> impl Iterator<Item = String> {
    let text = match what {
        What::Records => None,
        What::Field(field) => Some(names(field).unwrap_or_default().join("\0")),
    };
    (0..STEMS_MAX).map_while(move |number| match &text {
        None => (number == 0).then(|| RECORDS.to_owned()),
        Some(text) => {
            let hash = Seal::new([0; 32]).within(text, &number.to_string()).of(b"");
            Some(hash[..4].iter().map(|byte| format!("{byte:02x}")).collect())
        }
    })
}

/// A data file with its list.
pub(super) struct Part {
    pub(super) what: What,
    stem: String,
    /// Held while one of the files is changed. It is taken before `state`.
    writing: Mutex<()>,
    /// Never held while a file is read or written.
    state: Mutex<State>,
}

/// The data file as it was opened. Readers can still have it when another one has
/// taken its place.
pub(super) struct Data {
    file: File,
    seal: Seal,
    head_bytes: u64,
}

struct State {
    /// `None` when the index was deleted.
    data: Option<Arc<Data>>,
    /// Those that are of use, by their chunks.
    pieces: HashMap<u64, Piece>,
    /// The chunks whose pieces were lost since this was opened, and not written again.
    lost: HashSet<u64>,
    /// All of them together, and the chunks that they are about.
    piece_bytes: u64,
    covered: u64,
    /// Behind the last whole piece of the file.
    end: u64,
    /// The size of the file. More than `end` when a piece was half written.
    length: u64,
    /// That of the list.
    list_bytes: u64,
    /// The list on the disk is about another data file, or does not fit this one.
    has_bad_list: bool,
    /// The list says all that is known.
    is_listed: bool,
    built: Option<SystemTime>,
    /// Pieces were written since `built`.
    is_new: bool,
    /// The number of the run with the last piece that was written here.
    stamp: Option<u64>,
}

impl State {
    fn put(&mut self, piece: Piece) {
        self.take_out(piece.chunk);
        self.lost.remove(&piece.chunk);
        self.piece_bytes += piece.bytes();
        self.covered += piece.span.len();
        self.pieces.insert(piece.chunk, piece);
    }

    fn take_out(&mut self, chunk: u64) {
        if let Some(old) = self.pieces.remove(&chunk) {
            self.piece_bytes -= old.bytes();
            self.covered -= old.span.len();
        }
    }

    /// Takes out a piece that cannot be used, and notes the loss.
    fn lose(&mut self, chunk: u64) {
        if self.pieces.contains_key(&chunk) {
            self.lost.insert(chunk);
        }
        self.take_out(chunk);
        self.is_listed = false;
    }

    fn on_disk(&self) -> u64 {
        self.length + self.list_bytes
    }
}

impl Part {
    /// Makes the files of a part that has none. Runs in `while_current`.
    pub(super) fn create(
        place: &Place,
        what: What,
        others: &[Arc<Self>],
    ) -> Result<Arc<Self>, Error> {
        let is_free = |stem: &String| others.iter().all(|other| other.stem != *stem);
        // At most 16 of 2^32 names are taken.
        let stem = stems(&what).find(is_free).ok_or(Error::Fault)?;
        let part = Self {
            what,
            writing: Mutex::default(),
            state: Mutex::new(State {
                data: None,
                pieces: HashMap::new(),
                lost: HashSet::new(),
                piece_bytes: 0,
                covered: 0,
                end: 0,
                // What could not be read lies there still.
                length: place.size(&stem, DATA_END),
                list_bytes: place.size(&stem, LIST_END),
                has_bad_list: true,
                is_listed: false,
                built: None,
                is_new: false,
                stamp: None,
            }),
            stem,
        };
        part.renew(place)?;
        Ok(Arc::new(part))
    }

    /// `None`: the file is not one of this place, or damaged at its start.
    fn load(place: &Place, stem: &str) -> io::Result<Option<Self>> {
        let path = place.file(stem, DATA_END);
        if !fs::symlink_metadata(&path)?.is_file() {
            return Ok(None);
        }
        let file = File::open(&path)?;
        let length = file.metadata()?.len();
        let own = place.folder.seal();
        let head = read_data_head(&file, length, own, (&place.name, &place.hash))?;
        let Some(head) = head else { return Ok(None) };
        if stems(&head.what).all(|other| other != stem) {
            return Ok(None);
        }
        let list_path = place.file(stem, LIST_END);
        let list_facts = fs::symlink_metadata(&list_path);
        let list_bytes = place.size(stem, LIST_END);
        let list = list_facts
            .as_ref()
            .is_ok_and(fs::Metadata::is_file)
            .then(|| {
                let list = File::open(&list_path);
                let list = list.and_then(|list| List::open(&list, length, &head.seal));
                // When the data file is shorter now, nobody knows what lies behind.
                list.ok()?
                    .filter(|list| list.size <= length && list.size >= head.bytes)
            });
        let list = list.flatten();
        let has_bad_list = list.is_none() && list_facts.is_ok();
        let is_listed = list.as_ref().is_some_and(|list| list.size == length);
        let list = list.unwrap_or(List {
            size: head.bytes,
            built: None,
            pieces: Vec::new(),
        });
        let mut state = State {
            data: None,
            pieces: HashMap::with_capacity(list.pieces.len()),
            lost: HashSet::new(),
            piece_bytes: 0,
            covered: 0,
            end: list.size,
            length,
            list_bytes,
            has_bad_list,
            is_listed,
            built: list.built,
            is_new: false,
            stamp: None,
        };
        // The later one of two counts, but one that is not believed does not take the
        // place of one that is.
        let put = |state: &mut State, piece: Piece| {
            let old = state.pieces.get(&piece.chunk);
            if old.is_none_or(|old| place.believes(&piece) || !place.believes(old)) {
                state.put(piece);
            }
        };
        for piece in list.pieces {
            put(&mut state, piece);
        }
        while let Some(opened) = open_piece(&file, length, state.end, &head.seal, None)? {
            state.end = opened.piece.end();
            put(&mut state, opened.piece);
        }
        state.data = Some(Arc::new(Data {
            file,
            seal: head.seal,
            head_bytes: head.bytes,
        }));
        Ok(Some(Self {
            what: head.what,
            stem: stem.to_owned(),
            writing: Mutex::default(),
            state: Mutex::new(state),
        }))
    }

    /// Puts a new data file without pieces in the place of the old one. The caller
    /// holds `writing`, or nobody else has this yet.
    fn renew(&self, place: &Place) -> Result<(), Error> {
        let path = place.file(&self.stem, DATA_END);
        let mut name = [0; 16];
        name[..8].copy_from_slice(&random().to_le_bytes());
        name[8..].copy_from_slice(&random().to_le_bytes());
        let seal = seal_of(place.folder.seal(), &place.name, &name);
        let head = data_head(&self.what, &place.hash, &name, &seal);
        let head_bytes = head.len() as u64;

        place.make().map_err(|reason| not_written(&path, reason))?;
        self.drop_list(place)?;
        place.room.take(head_bytes)?;
        let made = place.replace(&path, &head).and_then(|()| File::open(&path));
        let file = made.map_err(|reason| {
            place.room.free(head_bytes);
            not_written(&path, reason)
        })?;
        let mut state = lock(&self.state);
        place.room.free(state.length);
        *state = State {
            data: Some(Arc::new(Data {
                file,
                seal,
                head_bytes,
            })),
            pieces: HashMap::new(),
            lost: std::mem::take(&mut state.lost),
            piece_bytes: 0,
            covered: 0,
            end: head_bytes,
            length: head_bytes,
            list_bytes: 0,
            has_bad_list: false,
            is_listed: false,
            built: None,
            is_new: false,
            stamp: None,
        };
        Ok(())
    }

    fn drop_list(&self, place: &Place) -> Result<(), Error> {
        place.delete(&self.stem, LIST_END)?;
        let mut state = lock(&self.state);
        place.room.free(state.list_bytes);
        state.list_bytes = 0;
        state.has_bad_list = false;
        state.is_listed = false;
        Ok(())
    }

    pub(super) fn is_deleted(&self) -> bool {
        lock(&self.state).data.is_none()
    }

    /// The bytes on the disk, and when it was complete.
    pub(super) fn facts(&self) -> (u64, Option<SystemTime>) {
        let state = lock(&self.state);
        (state.on_disk(), state.built)
    }

    /// All pieces that count, without their data.
    pub(super) fn believed_pieces(&self, place: &Place) -> HashMap<u64, Piece> {
        let mut pieces = lock(&self.state).pieces.clone();
        // Whether a number is believed depends only on it and on how far the piece
        // reaches, and there are few numbers.
        let mut reaches: HashMap<u64, u64> = HashMap::new();
        for piece in pieces.values() {
            let reach = reaches.entry(piece.stamp).or_default();
            *reach = piece.reach.max(*reach);
        }
        reaches.retain(|&stamp, &mut reach| place.folder.believes(stamp, reach));
        pieces.retain(|_, piece| reaches.contains_key(&piece.stamp) || place.believes(piece));
        pieces
    }

    /// The piece about this chunk as it is now, if it counts.
    pub(super) fn believed(&self, place: &Place, chunk: &Chunk) -> Option<(Arc<Data>, Piece)> {
        let (data, piece) = {
            let state = lock(&self.state);
            let piece = *state.pieces.get(&chunk.index)?;
            (Arc::clone(state.data.as_ref()?), piece)
        };
        (piece.span == chunk.span && place.believes(&piece)).then_some((data, piece))
    }

    /// The same for a build: also one that this run has written and that counts as
    /// soon as the state of the file is saved.
    pub(super) fn held(&self, place: &Place, chunk: &Chunk) -> Result<Option<Piece>, Error> {
        let (piece, own) = {
            let state = lock(&self.state);
            (state.pieces.get(&chunk.index).copied(), state.stamp)
        };
        let Some(piece) = piece.filter(|piece| piece.span == chunk.span) else {
            return Ok(None);
        };
        // The number of this run can have stopped counting, so it is asked for again.
        let is_held = place.believes(&piece)
            || own == Some(piece.stamp) && place.folder.stamp()? == piece.stamp;
        Ok(is_held.then_some(piece))
    }

    /// The piece cannot be used. It is written again by the next build.
    pub(super) fn drop_piece(&self, data: &Arc<Data>, piece: &Piece) {
        let mut state = lock(&self.state);
        let is_same = state
            .data
            .as_ref()
            .is_some_and(|now| Arc::ptr_eq(now, data));
        if is_same && state.pieces.get(&piece.chunk) == Some(piece) {
            state.lose(piece.chunk);
        }
    }

    /// The same for the piece about a chunk, whichever it is.
    pub(super) fn drop_chunk(&self, chunk: u64) {
        lock(&self.state).lose(chunk);
    }

    /// The chunks that were lost and are not written again yet.
    pub(super) fn lost(&self) -> HashSet<u64> {
        lock(&self.state).lost.clone()
    }

    /// Somebody else has deleted the data file. Whoever has it open can still read it, but
    /// what is written has to go into a new one, and that has no pieces.
    fn is_gone_from_disk(&self, place: &Place) -> bool {
        !self.is_deleted() && !place.is_there(&self.stem, DATA_END)
    }

    /// Adds a piece behind the others. Nothing happens when the index was deleted.
    /// Runs in `while_current`. `stamp` was asked for just before.
    pub(super) fn append(&self, place: &Place, draft: &Draft, stamp: u64) -> Result<(), Error> {
        let _alone = lock(&self.writing);
        let path = place.file(&self.stem, DATA_END);
        let failed = |reason| not_written(&path, reason);
        if self.is_worthless(place, stamp) {
            self.renew(place)?;
        } else if self.is_gone_from_disk(place) {
            let gone: Vec<u64> = lock(&self.state).pieces.keys().copied().collect();
            self.renew(place)?;
            lock(&self.state).lost.extend(gone);
        }
        if lock(&self.state).has_bad_list {
            self.drop_list(place)?;
        }
        let (data, end, length) = {
            let state = lock(&self.state);
            let Some(data) = state.data.clone() else {
                // It was deleted meanwhile.
                return Ok(());
            };
            (data, state.end, state.length)
        };
        let mut file = OpenOptions::new().write(true).open(&path).map_err(failed)?;
        if length != end {
            // The rest of a piece that was not written to its end.
            file.set_len(end).map_err(failed)?;
            place.room.free(length.saturating_sub(end));
            lock(&self.state).length = end;
        }
        place.room.take(draft.bytes())?;
        let (piece, bytes) = draft.sealed(end, stamp, &data.seal);
        let written = place
            .step(Step::Piece, &self.stem)
            .and_then(|()| file.seek(SeekFrom::Start(end)))
            .and_then(|_| file.write_all(&bytes));
        if let Err(reason) = written {
            let left = file.set_len(end).and_then(|()| file.metadata());
            let left = left.map_or(end + draft.bytes(), |facts| facts.len());
            place.room.free((end + draft.bytes()).saturating_sub(left));
            lock(&self.state).length = left;
            return Err(failed(reason));
        }
        let mut state = lock(&self.state);
        state.put(piece);
        state.end = piece.end();
        state.length = state.end;
        state.is_listed = false;
        state.is_new = true;
        state.stamp = Some(stamp);
        Ok(())
    }

    /// Whether there are pieces and none counts, so that the file would only grow.
    /// That can change only with the first piece of a run.
    fn is_worthless(&self, place: &Place, stamp: u64) -> bool {
        let pieces: Vec<Piece> = {
            let state = lock(&self.state);
            let head = state.data.as_ref().map_or(0, |data| data.head_bytes);
            // Without a file there is nothing to replace.
            if state.data.is_none() || state.stamp == Some(stamp) || state.length == head {
                return false;
            }
            state.pieces.values().copied().collect()
        };
        !pieces
            .iter()
            .any(|piece| piece.stamp == stamp || place.believes(piece))
    }

    /// Whether it takes too much for what it saves (design spec, section 8a,
    /// "Building").
    pub(super) fn is_too_large(&self) -> bool {
        let state = lock(&self.state);
        // Sizes are below 2^53, so this is exact.
        state.pieces.len() as u64 >= FIELD_INDEX_MIN_CHUNKS
            && state.piece_bytes as f64 > FIELD_INDEX_MAX_SHARE * state.covered as f64
    }

    /// Every chunk that can be there is there now.
    pub(super) fn is_complete_at(&self, now: SystemTime) {
        let mut state = lock(&self.state);
        if state.data.is_some() && (state.is_new || state.built.is_none()) {
            state.built = Some(now);
            state.is_new = false;
            state.is_listed = false;
        }
    }

    /// Writes the list, unless it says all already. Runs in `while_current`.
    pub(super) fn save(&self, place: &Place) -> Result<(), Error> {
        let _alone = lock(&self.writing);
        let (data, list, old_bytes) = {
            let state = lock(&self.state);
            let Some(data) = state.data.clone().filter(|_| !state.is_listed) else {
                return Ok(());
            };
            let mut pieces: Vec<Piece> = state.pieces.values().copied().collect();
            pieces.sort_unstable_by_key(|piece| piece.at);
            let list = List {
                size: state.end,
                built: state.built,
                pieces,
            };
            (data, list, state.list_bytes)
        };
        let bytes = list.to_bytes(&data.seal);
        let new_bytes = bytes.len() as u64;
        // It would not be read. The old one still fits, or the pieces are searched.
        if new_bytes > LIST_MAX_BYTES {
            return Ok(());
        }
        // The old list still fits, or there is none. Then the pieces are searched.
        if place
            .room
            .take(new_bytes.saturating_sub(old_bytes))
            .is_err()
        {
            return Ok(());
        }
        let path = place.file(&self.stem, LIST_END);
        let write = || {
            // What the list names is on the disk before it.
            let file = place.file(&self.stem, DATA_END);
            OpenOptions::new().write(true).open(file)?.sync_data()?;
            place.replace(&path, &bytes)
        };
        if let Err(reason) = write() {
            place.room.free(new_bytes.saturating_sub(old_bytes));
            return Err(not_written(&path, reason));
        }
        place.room.free(old_bytes.saturating_sub(new_bytes));
        let mut state = lock(&self.state);
        state.list_bytes = new_bytes;
        state.has_bad_list = false;
        state.is_listed = true;
        Ok(())
    }

    /// Runs in `while_current`.
    pub(super) fn delete(&self, place: &Place) -> Result<(), Error> {
        let _alone = lock(&self.writing);
        self.drop_list(place)?;
        place.delete(&self.stem, DATA_END)?;
        self.forget(place);
        Ok(())
    }

    /// The files are gone.
    pub(super) fn forget(&self, place: &Place) {
        let mut state = lock(&self.state);
        place.room.free(state.on_disk());
        state.data = None;
        (state.pieces, state.lost) = (HashMap::new(), HashSet::new());
        (state.piece_bytes, state.covered) = (0, 0);
        (state.end, state.length, state.list_bytes) = (0, 0, 0);
    }

    /// The head and the summary of a piece. `None` when it is damaged or cannot be
    /// read; it does not count then any more.
    pub(super) fn open(&self, place: &Place, data: &Arc<Data>, piece: &Piece) -> Option<Opened> {
        let opened = place.step(Step::Summary, &self.stem).and_then(|()| {
            let known = Some(piece);
            open_piece(&data.file, piece.end(), piece.at, &data.seal, known)
        });
        let opened = opened.ok().flatten();
        let opened = opened.filter(|opened| opened.piece == *piece);
        if opened.is_none() {
            self.drop_piece(data, piece);
        }
        opened
    }

    /// The same for its body.
    pub(super) fn body(&self, place: &Place, data: &Arc<Data>, opened: &Opened) -> Option<Vec<u8>> {
        let body = place
            .step(Step::Body, &self.stem)
            .and_then(|()| opened.body(&data.file));
        let body = body.ok().flatten();
        if body.is_none() {
            self.drop_piece(data, &opened.piece);
        }
        body
    }

    pub(super) fn stem(&self) -> &str {
        &self.stem
    }
}

const _: () = assert!(PIECE_HEAD_BYTES == 124);
