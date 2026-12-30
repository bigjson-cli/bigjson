//! Save as of an open file, and what may not be saved in its place (design spec, sections 11
//! and 14).
//!
//! It is a save with another goal: see [`save`](super::save), "What is held when". What is
//! different stands here: what the new file may not be, and how it takes the place of the old
//! one here and in the session.
//!
//! # Nobody loses a file by it
//!
//! | The target | How it is told |
//! |---|---|
//! | is there | by the core, before a byte is written, and again by the call that gives the name |
//! | is this file, or another one that is open here | by [`Files::may_take`], before a byte is written and at the last moment |
//! | is opened after that | nobody can: [`Hub::take_path`](super::Hub::take_path) |
//! | lies where bigjson deletes files | by [`Files::may_take`] |

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use bigjson_core::cancel::Cancel;
use bigjson_core::doc::detect_kind;
use bigjson_core::error::Error;
use bigjson_core::limits::UPLOADED_COPY_MAX_AGE;
use bigjson_core::save::LastLook;
use bigjson_core::source::{ReadAt, SourceFile, first_record_offset};
use bigjson_text::{files as files_texts, saving as texts};
use same_file::is_same_file;

use super::restore::{Moved, Since};
use super::save::{Goal, Saved};
use super::{File, Files, Given, ReadAgain, Reading, lock, to_core};
use crate::failure::Failure;
use crate::folders::canonical;
use crate::protocol::{ErrorCode, FileId, FileKind, InputState};
use crate::saved_sessions::{FileKey, FilePlace, Origin, SavedFile, is_in_session_folder};
use crate::session::saved::Current;

/// Where a file is saved to.
pub(super) struct Target {
    /// Its folder is canonical, and it is no link to a file.
    pub path: PathBuf,
    pub overwrite: bool,
}

/// A path that nobody else opens or takes. Dropped, it is free again, if the save has not
/// [given it back](super::Hub::give_path_back) yet: not under the hub.
pub(super) struct Taken<'a> {
    files: &'a Files,
    ticket: u64,
    pub path: PathBuf,
}

impl Drop for Taken<'_> {
    fn drop(&mut self) {
        self.files.hub().let_go_of(self.ticket);
    }
}

impl Files {
    /// Writes the file with its changes to another path. The new file takes the place of the
    /// old one here, which is closed as it is. The rest as in [`save_file`](Self::save_file).
    ///
    /// The reasons: `outside_root`, `exists`, and those of a save but for `busy`.
    pub(crate) fn save_file_as(
        &self,
        id: FileId,
        (path, overwrite): (&Path, bool),
        noted: impl FnOnce(),
        answer: impl FnOnce(Result<&Saved, &Failure>),
        cancel: &Cancel,
    ) {
        match self.path_of_target(path) {
            Ok(path) => {
                let goal = Goal::As(Target { path, overwrite });
                self.save_to(id, &goal, noted, answer, cancel);
            }
            Err(failure) => answer(Err(&failure)),
        }
    }

    /// A folder that is not there is told as the system tells it to a writer.
    fn path_of_target(&self, path: &Path) -> Result<PathBuf, Failure> {
        let access = &self.shared.access;
        access.resolve_new(path).map_err(|failure| {
            let is_folder = |folder: &Path| access.resolve(folder).map(|real| real.is_dir());
            let is_missing = match path.parent().map(is_folder) {
                Some(Err(why)) => why.code == ErrorCode::NotFound,
                Some(Ok(is_folder)) => !is_folder,
                None => false,
            };
            // Not outside of the roots: what is there is not told.
            let look = || fs::metadata(self.folders().start.join(path)).err();
            match is_missing.then(look).flatten() {
                Some(reason) => not_written(path, reason),
                None => failure,
            }
        })
    }

    /// Why a file cannot be saved to this target now. Looks at the disk, and tells the tabs
    /// what it finds. Whether something is there tells the core. Blocks.
    pub(super) fn may_be_saved_as(&self, file: &Arc<File>, target: &Path) -> Result<(), Failure> {
        self.may_take(file, target)?;
        self.look_now(file);
        if file.has_lost_its_bytes() {
            return Err(Error::Changed.into());
        }
        Ok(())
    }

    /// Whether a new file may have this path, whatever the user says to replacing: the file
    /// there is not open here, and nobody will delete the new one. Blocks.
    pub(super) fn may_take(&self, file: &File, path: &Path) -> Result<(), Failure> {
        // A folder on the way, or the file itself, can have become a link meanwhile.
        let real = self.shared.access.resolve_new(path)?;
        for path in [path, &real] {
            self.is_for_the_user(path)?;
        }
        let facts = fs::metadata(path).ok();
        let is_file = facts.as_ref().is_some_and(fs::Metadata::is_file);
        // When the file is gone from its path, the new one may go there.
        if is_file && (path == file.path || is_same_file(path, &file.path).unwrap_or(false)) {
            return Err(own_name());
        }
        // Before the next question: another save of ours has its new file locked, until that is
        // open here.
        let is_locked = is_file && is_locked(path);
        if self.is_open_at(path) {
            return Err(is_open(path));
        }
        if facts.is_some_and(|facts| facts.is_dir()) {
            let reason = files_texts::A_FOLDER.as_str();
            let reason = io::Error::new(io::ErrorKind::IsADirectory, reason);
            return Err(not_written(path, reason));
        }
        if is_locked {
            return Err(Error::Locked.into());
        }
        Ok(())
    }

    /// Nobody else opens this path or takes it until the result is dropped.
    pub(super) fn take(&self, path: &Path, by: &File) -> Result<Taken<'_>, Failure> {
        let ticket = self.hub().take_path(path, by.id);
        let ticket = ticket.ok_or_else(|| is_open(path))?;
        Ok(Taken {
            files: self,
            ticket,
            path: path.to_owned(),
        })
    }

    /// Why nothing is written there for the user: bigjson keeps files of its own there. The path
    /// is canonical.
    pub(crate) fn is_for_the_user(&self, path: &Path) -> Result<(), Failure> {
        if self.is_in_own_folder(path) {
            let text = texts::TARGET_IN_OWN_FOLDER.clone();
            return Err(Failure::said(ErrorCode::WriteFailed, text));
        }
        Ok(())
    }

    /// Whether bigjson keeps files of its own there. It deletes them by its own rules.
    pub(super) fn is_in_own_folder(&self, path: &Path) -> bool {
        let folders = self.folders();
        let own = [
            &folders.index,
            &folders.copies,
            &folders.downloads(),
            &folders.config,
            &folders.data,
            // Another one with `--session-dir`.
            &folders.sessions,
        ];
        own.iter().any(|own| path.starts_with(canonical(own))) || is_in_session_folder(path)
    }

    /// Why a file cannot be saved in its place whatever is on the disk: it is a copy that
    /// bigjson has made and will delete. The caller holds `in_one_step`.
    ///
    /// The path of an open file is canonical, so it does not matter whether the user has
    /// opened it through a link. A copy with a second name is refused for that name.
    pub(super) fn no_place_to_save(&self, file: &File) -> Option<Failure> {
        let path = &file.path;
        let own = &self.shared.own_copy;
        let session = lock(&file.session).clone();
        let is_beside = session.as_ref().is_some_and(|it| it.stand_in.is_some());
        let is_held = session.is_some()
            && self
                .current()
                .is_some_and(|current| matches!(current.place_of(path), FilePlace::Copy(_)));
        let is_piped = own.is_at(path) || session.is_some_and(|it| it.seat.is_piped);
        let text = if own.state(path) == Some(InputState::Arriving) {
            texts::COPY_ARRIVING.clone()
        } else if is_beside {
            texts::COPY_BESIDE_SESSION.clone()
        } else if is_held && is_piped {
            // It stays until the user closes it, and the page asks before that.
            return None;
        } else if is_held {
            texts::COPY_IN_SESSION.clone()
        } else if path.parent() == Some(&self.folders().copies) {
            if is_piped {
                texts::COPY_PIPED.clone()
            } else {
                const DAY: u64 = 24 * 60 * 60;
                texts::copy_dropped(UPLOADED_COPY_MAX_AGE.as_secs() / DAY)
            }
        } else if self.is_in_own_folder(path) {
            texts::OWN_FOLDER.clone()
        } else {
            return None;
        };
        Some(Failure::said(ErrorCode::CannotReplace, text))
    }

    // ------------------------------------------------- behind the rename

    /// What has to be known of a file that lies at a new path. The user has named that one,
    /// whatever the old file came from.
    pub(super) fn reading_of_new<'a>(
        old: &File,
        path: &'a Path,
        kind: Option<FileKind>,
        current: Option<&Arc<Current>>,
    ) -> Reading<'a> {
        let seat = current.and_then(|current| Self::seat_for_new(current, old, path));
        Reading {
            id: old.id,
            path,
            real: path,
            kind: Some(old.kind),
            given: Given {
                kind,
                origin: Origin::Named,
            },
            session: current.cloned().zip(seat),
            is_anew: true,
            // It goes on after the old one when it takes its place.
            rev: 0,
            handle: None,
        }
    }

    /// A saved file by its new path, for the session that is open now. Blocks.
    pub(super) fn read_new(&self, old: &File, path: &Path) -> Result<ReadAgain, Failure> {
        let session = self.current();
        // A link can lie there now, so where it leads is checked again.
        let real = self.shared.access.resolve(path)?;
        let kind = SourceFile::open(&real).map(|source| kind_to_name(&source, path, old));
        let reading = Reading {
            real: &real,
            ..Self::reading_of_new(old, path, kind.unwrap_or(Some(old.kind)), session.as_ref())
        };
        let (file, _) = self.read(reading, &Cancel::new())?;
        Ok(ReadAgain {
            file,
            moved: Moved::nothing(),
            session,
            is_other_kind: false,
        })
    }

    /// The new file has the place of the old one in the hub, and gets it in the session. The
    /// caller holds the turn for the trees of the session.
    pub(super) fn remember_new(&self, old: &File, read: &ReadAgain) {
        let ReadAgain {
            file,
            moved,
            session,
            ..
        } = read;
        let Some(current) = session else { return };
        // Without a seat the session refuses it, and says why.
        let seat = file.seat();
        let key = seat.as_ref().map(|seat| seat.key.clone());
        let Some(key) = key.or_else(|| FileKey::random().ok()) else {
            return;
        };
        let new = entry(current, &key, &file.path, file.given.kind);
        Self::moves_to(current, old, (&new, seat.as_deref()), moved);
        if seat.is_some_and(|seat| seat.has_left()) {
            self.forget_replaced(current, &new);
        }
    }

    /// The new file was closed before it came into the session. One that the session misses at
    /// this path was replaced all the same, and the next start would open the new one for it.
    pub(super) fn forget_replaced(&self, current: &Current, new: &SavedFile) {
        // Whoever opens the path comes into the hub first and then into the session. So one that
        // is not here now puts itself there after this.
        let hub = self.hub();
        if hub.file_at(&current.path_of(&new.place)).is_none() {
            // At the end of bigjson no file is here any more. One that was open is not missing.
            let missing = current.rows();
            let is_missing = |file: &SavedFile| missing.iter().any(|(key, _)| *key == file.key);
            let files = current.locked().state().files.into_iter();
            let replaced = files.filter(|file| file.place == new.place && is_missing(file));
            current.take_out(&replaced.map(|file| file.key).collect::<Vec<_>>());
        }
    }

    /// The same when nobody can read the new file: it is missing in the session. Gives its
    /// entry there.
    pub(super) fn miss_new(
        &self,
        current: &Arc<Current>,
        old: &File,
        path: &Path,
    ) -> Option<SavedFile> {
        let seat = Self::seat_for_new(current, old, path)?;
        let new = entry(current, &seat.key, path, Some(old.kind));
        let _turn = current.trees_turn();
        let moved = Moved::as_a_whole(Since::Changed);
        Self::moves_to(current, old, (&new, Some(&seat)), &moved);
        Some(new)
    }

    /// Whether the old file of a Save as gets something, now or later, that is in no file: piped
    /// data, whose reading ends with this, as with every close of its copy. Asks the disk.
    pub(super) fn is_cut_off(&self, old: &File, source: &SourceFile) -> bool {
        let own = &self.shared.own_copy;
        // In this order: when it is complete, the size says all.
        own.is_at(&old.path)
            && (!own.is_complete.load(Ordering::Acquire)
                || LastLook::at(source).is_ok_and(|now| now.size > source.size()))
    }

    /// The old file of a Save as is not open any more.
    pub(super) fn leave_old_path(&self, old: &File) {
        self.shared.watcher.unwatch(&old.path);
        let own = &self.shared.own_copy;
        if own.is_at(&old.path)
            && let Some(place) = own.place.get().cloned()
        {
            // Deleting a large file can take a while.
            self.shared.runtime.spawn_blocking(move || place.end());
        }
    }
}

/// The kind that a session has to know of a file with a new name, so that it is read as the
/// same one again: the name can speak for another kind.
pub(super) fn kind_to_name(source: &SourceFile, path: &Path, old: &File) -> Option<FileKind> {
    let kind = to_core(old.kind);
    let found = first_record_offset(source).and_then(|at| detect_kind(source, at, path, None));
    if found.is_ok_and(|found| found == kind) {
        old.given.kind
    } else {
        Some(old.kind)
    }
}

fn entry(current: &Current, key: &FileKey, path: &Path, kind: Option<FileKind>) -> SavedFile {
    SavedFile {
        key: key.clone(),
        place: current.place_of(path),
        kind,
        origin: Origin::Named,
        is_held: false,
        is_link: false,
        indexed: Vec::new(),
    }
}

/// Whether another program has locked the file: it is at work with it. A system that knows no
/// locks says nothing. On Windows the rename is refused.
fn is_locked(path: &Path) -> bool {
    let lock = |file: fs::File| file.try_lock_shared();
    let locked = fs::File::open(path).map(lock);
    matches!(locked, Ok(Err(fs::TryLockError::WouldBlock)))
}

fn own_name() -> Failure {
    Failure::said(ErrorCode::CannotReplace, texts::OWN_NAME.clone())
}

fn is_open(target: &Path) -> Failure {
    let name = target.file_name().unwrap_or(target.as_os_str());
    let text = texts::target_is_open(name.to_string_lossy());
    Failure::said(ErrorCode::WriteFailed, text)
}

fn not_written(path: &Path, reason: io::Error) -> Failure {
    let path = PathBuf::from(crate::browse::shown_path(path));
    Error::Write { path, reason }.into()
}
