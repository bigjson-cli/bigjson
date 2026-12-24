//! Saved indexes: one file for each indexed file (design spec, section 6,
//! "Index cache"), in the cache folder or in the folder of the file in a session.
//!
//! A saved index holds, with all numbers little-endian:
//!
//! | Part | Bytes |
//! |---|---|
//! | [`FORMAT`], [`VERSION`] | 8 + 4 |
//! | chunk size, index step, offset of the first line | 8 each |
//! | SHA-256 of the path of the indexed file; in a session, of its container path | 32 |
//! | its size; its modification time as 0 (before 1970) or 1, seconds, nanoseconds | 8; 1 + 8 + 4 |
//! | SHA-256 of its first and of its last part | 32 each |
//! | for each chunk: its number of lines, and the start of every 64th line | 4 each |
//! | SHA-256 of everything before; in a session, its seal | 32 |
//!
//! No function here fails: without a usable index it is built again.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};

use super::index::{Chunk, Index};
use super::{CacheEntry, Kept};
use crate::limits::INDEX_STEP;
use crate::path::ContainerPath;
use crate::saved::{self, CHECK_BYTES, Unusable, identity_bytes, read_checked};
use crate::source::Identity;

const FORMAT: &[u8] = b"bigjsonl";
const VERSION: u32 = 1;

/// A temporary file of this age belongs to a process that crashed.
const TEMPORARY_FILE_MAX_AGE: Duration = Duration::from_secs(60 * 60);

/// The saved index, if there is one that fits. `empty` is the index of the file
/// before anything is read; the result is that index, complete. In the cache, an
/// index above `max_bytes` is none.
pub(super) fn load(kept: &Kept, empty: &Index, max_bytes: u64) -> Option<Index> {
    let header = header(kept, empty);
    // No index of this file is larger, so nothing larger is read into memory.
    let largest = largest_size(&header, empty);
    let content = match kept {
        Kept::Cache(entry) => read_checked(&file_of(entry), max_bytes.min(largest), |content| {
            Sha256::digest(content).into()
        }),
        Kept::Session { folder, .. } => folder.read_index(&ContainerPath::File, largest),
    };
    match content.and_then(|content| read(&content, &header, empty)) {
        Ok(index) => {
            // Used just now: it is the last one to be removed. In a session nothing
            // is removed, and the time says when it was saved.
            if let Kept::Cache(entry) = kept
                && let Ok(file) = OpenOptions::new().write(true).open(file_of(entry))
            {
                let _ = file.set_modified(SystemTime::now());
            }
            Some(index)
        }
        Err(Unusable::Other) => None,
        Err(Unusable::Damaged) => {
            remove(kept);
            None
        }
    }
}

/// Deletes a saved index that does not fit the file.
pub(super) fn remove(kept: &Kept) {
    match kept {
        Kept::Cache(entry) => {
            let _ = fs::remove_file(file_of(entry));
        }
        Kept::Session { folder, .. } => folder.remove_index(&ContainerPath::File),
    }
}

fn read(content: &[u8], header: &[u8], empty: &Index) -> Result<Index, Unusable> {
    let Some(chunks) = content.strip_prefix(header) else {
        let same_format = FORMAT.len() + size_of_val(&VERSION);
        return Err(if content.starts_with(&header[..same_format]) {
            Unusable::Other
        } else {
            Unusable::Damaged
        });
    };
    let chunks = read_chunks(chunks, empty).ok_or(Unusable::Damaged)?;
    Ok(empty.completed(chunks))
}

/// The size of a saved index of a file in which every byte is a line.
fn largest_size(header: &[u8], index: &Index) -> u64 {
    let numbers = index
        .chunk_lengths()
        .map(|bytes| 1 + bytes.div_ceil(INDEX_STEP));
    (header.len() + CHECK_BYTES) as u64 + numbers.sum::<u64>() * size_of::<u32>() as u64
}

/// `None` when the bytes are not the chunks of such an index. The checksum was
/// right, so only a fault in the program that wrote them, or a forged file, can
/// cause this. The file itself is not read here, so a wrong offset can still get
/// through. It is noticed when it is used: see `Lines::distrust`.
///
/// A forged number of lines with a right checksum is still believed. It gives
/// wrong numbers and merged lines, but it needs someone who can write to the
/// user's cache folder. In a session it needs the user's secret.
fn read_chunks(bytes: &[u8], empty: &Index) -> Option<Vec<Chunk>> {
    let (numbers, []) = bytes.as_chunks::<4>() else {
        return None;
    };
    let mut numbers = numbers.iter().map(|&number| u32::from_le_bytes(number));
    let mut chunks = Vec::new();
    for bytes in empty.chunk_lengths() {
        let lines = u64::from(numbers.next()?);
        if lines > bytes {
            return None;
        }
        let steps = usize::try_from(lines.div_ceil(INDEX_STEP)).ok()?;
        let every: Vec<u32> = numbers.by_ref().take(steps).collect();
        let sound = every.len() == steps
            && every.is_sorted_by(|one, next| one < next)
            && every.last().is_none_or(|&last| u64::from(last) < bytes)
            // The first line starts where the first chunk does.
            && (!chunks.is_empty() || every.first() == Some(&0));
        if !sound {
            return None;
        }
        chunks.push(Chunk {
            bytes,
            lines,
            every: every.into(),
        });
    }
    numbers.next().is_none().then_some(chunks)
}

/// Saves a complete index. In the cache, the indexes that were used longest ago are
/// then removed until all of them take at most `max_bytes`. In a session, the state
/// of the file is told to the folder, and `before` is one from which it has grown.
/// `true`: the folder knows the new state.
pub(super) fn save(kept: &Kept, index: &Index, before: Option<&Identity>, max_bytes: u64) -> bool {
    let mut bytes = header(kept, index);
    for chunk in index.chunks() {
        let lines = u32::try_from(chunk.lines).expect("a chunk is smaller than 4 GiB");
        bytes.extend(lines.to_le_bytes());
        bytes.extend(chunk.every.iter().flat_map(|start| start.to_le_bytes()));
    }
    match kept {
        Kept::Cache(entry) => {
            save_in_cache(entry, bytes, max_bytes);
            false
        }
        Kept::Session { folder, identity } => {
            // Only what is on the disk vouches for a state.
            let is_saved = folder.save_index(&ContainerPath::File, bytes);
            let before = before.unwrap_or(identity);
            matches!(is_saved, Ok(Some(()))) && folder.set_grown_identity(identity, before).is_ok()
        }
    }
}

fn save_in_cache(entry: &CacheEntry, mut bytes: Vec<u8>, max_bytes: u64) {
    let checksum = Sha256::digest(&bytes);
    bytes.extend(checksum);
    if bytes.len() as u64 > max_bytes {
        return;
    }
    let path = file_of(entry);
    if write(&path, &bytes).is_ok() {
        // What cannot be removed now is removed after another index.
        let _ = remove_oldest(&entry.folder, &path, max_bytes);
    }
}

/// Writes under another name and renames, so that nobody ever reads half a
/// file, also when two processes save an index for the same file.
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let temporary = path.with_extension(format!("{}-{count}.tmp", process::id()));
    let written = write_new(&temporary, bytes).and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    // The time that the system sets is less exact than the one that `load` sets.
    file.set_modified(SystemTime::now())
}

/// Removes the oldest indexes, but never `newest`, and temporary files that were
/// left behind.
fn remove_oldest(folder: &Path, newest: &Path, max_bytes: u64) -> io::Result<()> {
    let mut indexes: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let Some(kind) = kind_of(&entry.file_name()) else {
            continue;
        };
        // Another process may have deleted it since.
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let modified = metadata.modified()?;
        match kind {
            Kind::Index => indexes.push((modified, metadata.len(), entry.path())),
            Kind::Temporary => {
                let age = modified.elapsed().unwrap_or_default();
                if age >= TEMPORARY_FILE_MAX_AGE {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }
    indexes.sort_unstable();
    let mut total: u64 = indexes.iter().map(|(_, bytes, _)| bytes).sum();
    for (_, bytes, path) in indexes {
        if total <= max_bytes {
            break;
        }
        if path != newest && fs::remove_file(&path).is_ok() {
            total -= bytes;
        }
    }
    Ok(())
}

enum Kind {
    Index,
    Temporary,
}

/// What a file in the cache folder is. `None` for a file that is not ours.
fn kind_of(name: &OsStr) -> Option<Kind> {
    let (hash, rest) = name.to_str()?.split_once('.')?;
    let is_digit = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    if hash.len() != 64 || !hash.bytes().all(is_digit) {
        None
    } else if rest == "index" {
        Some(Kind::Index)
    } else if rest.ends_with(".tmp") {
        Some(Kind::Temporary)
    } else {
        None
    }
}

/// The cache file for an indexed file.
fn file_of(entry: &CacheEntry) -> PathBuf {
    entry.folder.join(file_name(&entry.file))
}

/// Its name.
pub(super) fn file_name(file: &Path) -> String {
    let hash = hash_of(file);
    let digits = hash.iter().map(|byte| format!("{byte:02x}"));
    digits.collect::<String>() + ".index"
}

fn hash_of(file: &Path) -> [u8; 32] {
    Sha256::digest(file.as_os_str().as_encoded_bytes()).into()
}

/// Everything before the chunks. A saved index fits exactly when this is equal.
fn header(kept: &Kept, index: &Index) -> Vec<u8> {
    let place = match kept {
        Kept::Cache(entry) => hash_of(&entry.file),
        Kept::Session { .. } => saved::hash_of(&ContainerPath::File),
    };
    let mut bytes = FORMAT.to_vec();
    bytes.extend(VERSION.to_le_bytes());
    for number in [index.chunk_bytes(), INDEX_STEP, index.start()] {
        bytes.extend(number.to_le_bytes());
    }
    bytes.extend(place);
    bytes.extend(identity_bytes(kept.identity()));
    bytes
}
