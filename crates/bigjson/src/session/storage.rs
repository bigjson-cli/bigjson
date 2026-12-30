//! `storage.get` and `storage.clear`: what bigjson keeps on the disk (design spec,
//! section 14a, "Storage").
//!
//! It works beside another bigjson that uses the same folders. So nothing is deleted that
//! has not a name of bigjson, that an open file needs, or that somebody else has locked.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bigjson_core::limits::{FIELD_INDEXES_MAX_BYTES, SESSION_STATE_MAX_BYTES, SESSION_UNUSED_AGE};
use bigjson_core::saved::{IndexFolder, Seal};
use serde::Deserialize;

use super::requests::Context;
use super::saved::Current;
use super::tab::Kind;
use crate::browse::{remove_copy, shown_path};
use crate::failure::Failure;
use crate::folders::{is_real_folder, lock_file, name_file};
use crate::protocol::{
    SessionState, SessionStorage, StorageClear, StorageClearAnswer, StorageGet, StorageGetAnswer,
    StorageKind,
};
use crate::saved_sessions::{Entry, FileKey};
use crate::server::App;

/// A copy gets its name file at its end. One without it that has changed since then is
/// still being written: a page that sends nothing for longer is given up.
const UPLOAD_AGE: Duration = Duration::from_secs(60);

/// `storage.get`.
pub(super) async fn get(context: &Context, _: StorageGet) -> Result<(), Failure> {
    let answer = in_background(context, |app| {
        let entries = app.sessions.list(&app.files)?;
        let copies = Copies::look(app);
        let unused = entries.iter().map(|entry| {
            let unused = unused_of(app, entry, now());
            unused.iter().map(|folder| bytes_of(folder)).sum::<u64>()
        });
        Ok(StorageGetAnswer {
            folder: shown_path(app.sessions.folder()),
            cache: files_in(&app.files.folders().index)
                .iter()
                .map(|(_, bytes)| bytes)
                .sum(),
            copies: copies.all.iter().map(|copy| copy.bytes).sum(),
            unused: unused.sum(),
            field_indexes: entries.iter().map(|entry| entry.field_indexes).sum(),
            field_indexes_max: FIELD_INDEXES_MAX_BYTES,
            sessions: entries.into_iter().map(storage_of).collect(),
        })
    });
    context.answer(&answer.await?);
    Ok(())
}

/// `storage.clear`.
pub(super) async fn clear(context: &Context, request: StorageClear) -> Result<(), Failure> {
    let answer = in_background(context, move |app| {
        let freed = match request.what {
            StorageKind::Cache => clear_cache(app),
            StorageKind::Copies => Copies::look(app).clear(),
            StorageKind::Unused => clear_unused(app)?,
        };
        Ok(StorageClearAnswer { freed })
    });
    context.answer(&answer.await?);
    Ok(())
}

/// One such job at a time, apart from all others: a session can have many files.
async fn in_background<T: Send + 'static>(
    context: &Context,
    job: impl FnOnce(&App) -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    let _turn = context.tab.turn(Kind::Folder).await;
    let app = Arc::clone(&context.app);
    let work = &context.app.work;
    work.run(&work.storage, move || job(&app)).await?
}

fn storage_of(entry: Entry) -> SessionStorage {
    SessionStorage {
        id: entry.info.id,
        name: entry.info.name,
        state: entry.info.state,
        used_at: entry.info.used_at,
        record_indexes: entry.record_indexes,
        field_indexes: entry.field_indexes,
        copies: entry.copies,
    }
}

/// The files that lie in a folder, with their sizes. No link is followed. None when the
/// folder is one.
fn files_in(folder: &Path) -> Vec<(PathBuf, u64)> {
    if !is_real_folder(folder) {
        return Vec::new();
    }
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            let facts = entry.metadata().ok()?;
            facts.is_file().then(|| (entry.path(), facts.len()))
        })
        .collect()
}

/// The open files have read their indexes, so nobody needs the cache now.
fn clear_cache(app: &App) -> u64 {
    let files = files_in(&app.files.folders().index).into_iter();
    let deleted = files.filter(|(path, _)| fs::remove_file(path).is_ok());
    deleted.map(|(_, bytes)| bytes).sum()
}

// ------------------------------------------------------------------ the copies

/// Copies of dropped files and of standard input that lie in no session.
struct Copies {
    all: Vec<Copy>,
}

struct Copy {
    path: PathBuf,
    /// With the files beside it.
    bytes: u64,
    is_needed: bool,
}

impl Copies {
    /// Those that another bigjson still writes or has open are none of ours.
    fn look(app: &App) -> Self {
        let Some(folder) = app.files.folders().own_copies() else {
            return Self { all: Vec::new() };
        };
        let files = files_in(folder);
        let there: HashSet<&PathBuf> = files.iter().map(|(path, _)| path).collect();
        let own = app.files.own_copy();
        let opened = app.files.paths();
        let mut all = Vec::new();
        for (path, bytes) in &files {
            // The files beside a copy go with it.
            let copy = path.with_extension("");
            let is_beside = [name_file(&copy), lock_file(&copy)].contains(path);
            if is_beside && there.contains(&copy) {
                continue;
            }
            let beside = [name_file(path), lock_file(path)];
            let is_own = own.as_ref() == Some(path) || opened.contains(path);
            if !is_own && (is_locked(&beside[1]) || (is_beside && is_locked(path))) {
                continue;
            }
            let is_complete = is_beside || there.contains(&beside[0]);
            let beside = files.iter().filter(|(path, _)| beside.contains(path));
            all.push(Copy {
                path: path.clone(),
                bytes: bytes + beside.map(|(_, bytes)| bytes).sum::<u64>(),
                is_needed: is_own || (!is_complete && has_just_changed(path)),
            });
        }
        // Asked last: one that was opened meanwhile is needed, too.
        let open: HashSet<PathBuf> = app.files.paths().into_iter().collect();
        for copy in &mut all {
            copy.is_needed |= open.contains(&copy.path);
        }
        Self { all }
    }

    fn clear(self) -> u64 {
        let unneeded = self.all.into_iter().filter(|copy| !copy.is_needed);
        let deleted = unneeded.filter(|copy| {
            remove_copy(&copy.path);
            !copy.path.exists()
        });
        deleted.map(|copy| copy.bytes).sum()
    }
}

fn is_locked(path: &Path) -> bool {
    let file = OpenOptions::new().write(true).open(path);
    file.is_ok_and(|file| matches!(file.try_lock(), Err(TryLockError::WouldBlock)))
}

fn has_just_changed(path: &Path) -> bool {
    let changed = fs::metadata(path).and_then(|facts| facts.modified());
    // A time that is still to come counts as now.
    changed.is_ok_and(|time| time.elapsed().map_or(true, |age| age < UPLOAD_AGE))
}

// ------------------------------------------------------------------ the indexes

/// What of a state says which indexes are needed.
#[derive(Deserialize)]
struct Needs {
    #[serde(rename = "usedAt")]
    used_at: i64,
    files: Vec<Keyed>,
}

#[derive(Deserialize)]
struct Keyed {
    key: String,
}

/// Reads them from the folder of a session. `None` when nobody can tell.
fn needs_of(session: &Path) -> Option<Needs> {
    let path = session.join("session.jsonl");
    let facts = fs::symlink_metadata(&path).ok()?;
    if !facts.is_file() || facts.len() > SESSION_STATE_MAX_BYTES {
        return None;
    }
    let text = fs::read(path).ok()?;
    let line = text.split(|&byte| byte == b'\n').next()?;
    serde_json::from_slice(line).ok()
}

fn now() -> i64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    i64::try_from(now.unwrap_or_default().as_millis()).unwrap_or(i64::MAX)
}

/// The folders of indexes in a session, by the keys of their files.
fn index_folders(session: &Path) -> Vec<(FileKey, PathBuf)> {
    let indexes = session.join("indexes");
    if !is_real_folder(&indexes) {
        return Vec::new();
    }
    let is_digit = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    let entries = fs::read_dir(indexes).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let is_key = name.len() == 16 && name.bytes().all(is_digit);
            (is_key && is_real_folder(&entry.path())).then(|| (FileKey(name), entry.path()))
        })
        .collect()
}

/// The folders of indexes that nobody needs: all when the session was not opened for
/// long, else those of files that it does not have any more. Of one that is open
/// elsewhere, or that cannot be read, none.
fn unused_of(app: &App, entry: &Entry, now: i64) -> Vec<PathBuf> {
    let info = &entry.info;
    let session = app.sessions.folder().join(&info.id.0);
    match info.state {
        SessionState::Elsewhere | SessionState::Damaged => Vec::new(),
        SessionState::Free => unused_in(&session, now),
        SessionState::Open => match app.files.current() {
            Some(current) if *current.locked().id() == info.id => unused_here(&session, &current),
            // It is just being let go.
            _ => Vec::new(),
        },
    }
}

fn unused_in(session: &Path, now: i64) -> Vec<PathBuf> {
    let folders = index_folders(session);
    let Some(needs) = needs_of(session) else {
        return Vec::new();
    };
    let age = i64::try_from(SESSION_UNUSED_AGE.as_millis()).unwrap_or(i64::MAX);
    let is_old = now.saturating_sub(needs.used_at) > age;
    let keys: HashSet<String> = needs.files.into_iter().map(|file| file.key).collect();
    let folders = folders.into_iter();
    let unused = folders.filter(|(key, _)| is_old || !keys.contains(&key.0));
    unused.map(|(_, folder)| folder).collect()
}

/// The same for the session that is open here. A file that is being opened has its folder
/// before it is in the state, and [`Current`] knows it.
fn unused_here(session: &Path, current: &Current) -> Vec<PathBuf> {
    // Looked at first: what is made after this is not deleted.
    let folders = index_folders(session).into_iter();
    let unused = folders.filter(|(key, _)| !current.needs_folder(key));
    unused.map(|(_, folder)| folder).collect()
}

/// Only sizes are asked for, and files are deleted by their names. Neither needs a seal.
fn unsealed(folder: &Path) -> IndexFolder {
    IndexFolder::new(folder.to_owned(), Seal::new([0; 32]))
}

fn bytes_of(folder: &Path) -> u64 {
    let (records, fields) = unsealed(folder).sizes();
    records + fields
}

fn clear_unused(app: &App) -> Result<u64, Failure> {
    let mut freed = 0;
    for entry in app.sessions.list(&app.files)? {
        let session = app.sessions.folder().join(&entry.info.id.0);
        // As long as this is held, nobody opens the session.
        let lock = match entry.info.state {
            SessionState::Free => match locked(&session.join("lock")) {
                Some(lock) => Some(lock),
                None => continue,
            },
            _ => None,
        };
        // Looked at under the lock: somebody can have used it just before.
        for folder in unused_of(app, &entry, now()) {
            let before = bytes_of(&folder);
            let fields = || unsealed(&folder).sizes().1;
            let clear = || unsealed(&folder).clear();
            // Nobody has them open here.
            if let Err(error) = app.files.fields().deleting(fields, clear) {
                tracing::warn!("Unused indexes cannot be deleted: {error}");
            }
            // One in which somebody else has put something stays.
            let _ = fs::remove_dir(&folder);
            freed += before.saturating_sub(bytes_of(&folder));
        }
        drop(lock);
    }
    Ok(freed)
}

/// Takes the lock of a session for a moment, as one that opens it does. `None` when
/// somebody has it. Opening the session would count as using it.
fn locked(path: &Path) -> Option<File> {
    let facts = fs::symlink_metadata(path);
    if facts.is_ok_and(|facts| !facts.is_file()) {
        return None;
    }
    let mut options = OpenOptions::new();
    // Git leaves it out of a session that is shared.
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(path).ok()?;
    match file.try_lock() {
        Err(TryLockError::WouldBlock) => None,
        // Some network drives know no locks.
        Ok(()) | Err(TryLockError::Error(_)) => Some(file),
    }
}
