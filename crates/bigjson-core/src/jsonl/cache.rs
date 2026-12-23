//! Saved indexes: one file for each indexed file (design spec, section 6,
//! "Index cache").
//!
//! A cache file holds, with all numbers little-endian:
//!
//! | Part | Bytes |
//! |---|---|
//! | [`FORMAT`], [`VERSION`] | 8 + 4 |
//! | chunk size, index step, offset of the first line | 8 each |
//! | SHA-256 of the path of the indexed file | 32 |
//! | its size; its modification time as 0 (before 1970) or 1, seconds, nanoseconds | 8; 1 + 8 + 4 |
//! | SHA-256 of its first and of its last part | 32 each |
//! | for each chunk: its number of lines, and the start of every 64th line | 4 each |
//! | SHA-256 of everything before | 32 |
//!
//! No function here fails: without a usable cache the index is built again.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};

use super::CacheEntry;
use super::index::{Chunk, Index};
use crate::limits::INDEX_STEP;

const FORMAT: &[u8] = b"bigjsonl";
const VERSION: u32 = 1;
const CHECKSUM_BYTES: usize = 32;

/// A temporary file of this age belongs to a process that crashed.
const TEMPORARY_FILE_MAX_AGE: Duration = Duration::from_secs(60 * 60);

/// Why a cache file is not used.
enum Unusable {
    /// It is not there, or it is the sound index of another state of the file.
    Other,
    /// Its bytes are not what was written, another version wrote them, or it is
    /// larger than any index of the file can be.
    Damaged,
}

/// The saved index, if there is one that fits `entry`. `empty` is the index of
/// the file before anything is read; the result is that index, complete.
pub(super) fn load(entry: &CacheEntry, empty: &Index, max_bytes: u64) -> Option<Index> {
    let path = entry.folder.join(file_name(&entry.file));
    match read(&path, entry, empty, max_bytes) {
        Ok(index) => {
            // Used just now: it is the last one to be removed.
            if let Ok(file) = OpenOptions::new().write(true).open(&path) {
                let _ = file.set_modified(SystemTime::now());
            }
            Some(index)
        }
        Err(Unusable::Other) => None,
        Err(Unusable::Damaged) => {
            let _ = fs::remove_file(&path);
            None
        }
    }
}

/// Deletes a saved index that does not fit the file.
pub(super) fn remove(entry: &CacheEntry) {
    let _ = fs::remove_file(entry.folder.join(file_name(&entry.file)));
}

fn read(path: &Path, entry: &CacheEntry, empty: &Index, max: u64) -> Result<Index, Unusable> {
    let file = File::open(path).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => Unusable::Other,
        _ => Unusable::Damaged,
    })?;
    // No index of this file is larger, so nothing larger is read into memory.
    let header = header(entry, empty);
    let max = max.min(largest_size(&header, empty));
    if file
        .metadata()
        .map_or(true, |metadata| metadata.len() > max)
    {
        return Err(Unusable::Damaged);
    }
    // The file can grow after its length was asked.
    let mut bytes = Vec::new();
    let read = file.take(max.saturating_add(1)).read_to_end(&mut bytes);
    if read.is_err() || bytes.len() as u64 > max {
        return Err(Unusable::Damaged);
    }
    let (content, checksum) = bytes
        .split_last_chunk::<CHECKSUM_BYTES>()
        .ok_or(Unusable::Damaged)?;
    if Sha256::digest(content)[..] != checksum[..] {
        return Err(Unusable::Damaged);
    }
    let Some(chunks) = content.strip_prefix(&header[..]) else {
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

/// The size of a cache file in which every byte of the indexed file is a line.
fn largest_size(header: &[u8], index: &Index) -> u64 {
    let numbers = index
        .chunk_lengths()
        .map(|bytes| 1 + bytes.div_ceil(INDEX_STEP));
    (header.len() + CHECKSUM_BYTES) as u64 + numbers.sum::<u64>() * size_of::<u32>() as u64
}

/// `None` when the bytes are not the chunks of such an index. The checksum was
/// right, so only a fault in the program that wrote them, or a forged file, can
/// cause this. The file itself is not read here, so a wrong offset can still get
/// through. It is noticed when it is used: see `Lines::distrust`.
///
/// A forged number of lines with a right checksum is still believed. It gives
/// wrong numbers and merged lines, but it needs someone who can write to the
/// user's cache folder.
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

/// Saves a complete index, then removes the indexes that were used longest ago
/// until all of them take at most `max_bytes`.
pub(super) fn save(entry: &CacheEntry, index: &Index, max_bytes: u64) {
    let mut bytes = header(entry, index);
    for chunk in index.chunks() {
        let lines = u32::try_from(chunk.lines).expect("a chunk is smaller than 4 GiB");
        bytes.extend(lines.to_le_bytes());
        bytes.extend(chunk.every.iter().flat_map(|start| start.to_le_bytes()));
    }
    let checksum = Sha256::digest(&bytes);
    bytes.extend(checksum);
    if bytes.len() as u64 > max_bytes {
        return;
    }
    let path = entry.folder.join(file_name(&entry.file));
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

/// The name of the cache file for an indexed file.
pub(super) fn file_name(file: &Path) -> String {
    let hash = hash_of(file);
    let digits = hash.iter().map(|byte| format!("{byte:02x}"));
    digits.collect::<String>() + ".index"
}

fn hash_of(file: &Path) -> [u8; 32] {
    Sha256::digest(file.as_os_str().as_encoded_bytes()).into()
}

/// Everything before the chunks. A saved index fits exactly when this is equal.
fn header(entry: &CacheEntry, index: &Index) -> Vec<u8> {
    let identity = &entry.identity;
    let (after_1970, distance) = match identity.modified.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(after) => (1, after),
        Err(before) => (0, before.duration()),
    };
    let mut bytes = FORMAT.to_vec();
    bytes.extend(VERSION.to_le_bytes());
    for number in [index.chunk_bytes(), INDEX_STEP, index.start()] {
        bytes.extend(number.to_le_bytes());
    }
    bytes.extend(hash_of(&entry.file));
    bytes.extend(identity.size.to_le_bytes());
    bytes.push(after_1970);
    bytes.extend(distance.as_secs().to_le_bytes());
    bytes.extend(distance.subsec_nanos().to_le_bytes());
    bytes.extend(identity.head);
    bytes.extend(identity.tail);
    bytes
}
