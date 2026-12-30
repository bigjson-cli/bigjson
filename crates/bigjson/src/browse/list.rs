//! `fs.list`, `fs.complete` and `fs.recent`.

use std::cmp::Reverse;
use std::fs::{self, DirEntry, Metadata};
use std::io;
use std::path::{MAIN_SEPARATOR, Path, PathBuf, is_separator};

use bigjson_core::limits::{FOLDER_ENTRIES_MAX, PATH_COMPLETIONS_MAX};

use super::paths::{modified_ms, not_a_folder, path_failure, shown_path};
use super::{Browser, shown_name};
use crate::failure::Failure;
use crate::protocol::{
    ErrorCode, FsComplete, FsCompleteAnswer, FsEntry, FsKind, FsList, FsListAnswer, FsRecentAnswer,
    RecentFile,
};

/// What the Open dialog shows without "All files".
const JSON_EXTENSIONS: [&str; 3] = ["json", "jsonl", "ndjson"];

/// Something in a folder.
pub(super) struct Found {
    /// As text. When it is not UTF-8, no path in a message can name it.
    pub name: String,
    is_utf8: bool,
    pub path: PathBuf,
    /// After following links.
    pub is_folder: bool,
    pub is_link: bool,
}

impl Found {
    /// Folders first, then by name without regard to case.
    pub fn order(&self) -> impl Ord + use<> {
        (
            Reverse(self.is_folder),
            self.name.to_lowercase(),
            self.name.clone(),
        )
    }

    pub fn is_json(&self) -> bool {
        self.path.extension().is_some_and(|extension| {
            JSON_EXTENSIONS
                .iter()
                .any(|json| extension.eq_ignore_ascii_case(json))
        })
    }
}

impl Browser {
    /// `fs.list`.
    ///
    /// # Errors
    ///
    /// Those of [`Access::resolve`], and `not_found` for a file.
    ///
    /// [`Access::resolve`]: super::Access::resolve
    pub fn list(&self, request: &FsList) -> Result<FsListAnswer, Failure> {
        let asked = if request.path.is_empty() {
            self.first_folder()
        } else {
            Path::new(&request.path)
        };
        let folder = self.access.resolve(asked)?;
        if !folder.is_dir() {
            return Err(not_a_folder(asked));
        }
        let mut found = self
            .entries(&folder)
            .and_then(Iterator::collect::<io::Result<Vec<_>>>)
            .map_err(|error| path_failure(asked, error))?;
        found.retain(|entry| request.all || entry.is_folder || entry.is_json());
        found.sort_by_cached_key(Found::order);
        let cut = found.len() > FOLDER_ENTRIES_MAX;
        found.truncate(FOLDER_ENTRIES_MAX);

        Ok(FsListAnswer {
            parent: folder
                .parent()
                .filter(|parent| self.access.allows(parent))
                .map(shown_path),
            path: shown_path(&folder),
            entries: found.iter().map(entry_of).collect(),
            cut,
        })
    }

    /// `fs.complete`. Never fails: what cannot be read or is not allowed gives
    /// no paths. Names with a dot in front are offered when a dot was typed.
    #[must_use]
    pub fn complete(&self, request: &FsComplete) -> FsCompleteAnswer {
        let prefix = &request.prefix;
        let name_at = prefix.rfind(is_separator).map_or(0, |at| at + 1);
        let (typed, name) = prefix.split_at(name_at);
        let typed = if prefix.is_empty() {
            self.first_folder()
        } else {
            Path::new(typed)
        };
        // What was typed stays as it is, so that the paths continue it.
        let folder = self.folders.start.join(typed);
        let name = name.to_lowercase();

        let mut found: Vec<_> = self
            .access
            .resolve(typed)
            .ok()
            .and_then(|real| self.entries(&real).ok())
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| {
                entry.is_utf8
                    && entry.name.to_lowercase().starts_with(&name)
                    && (name.starts_with('.') || !entry.name.starts_with('.'))
            })
            .collect();
        found.sort_by_cached_key(Found::order);
        let paths = found
            .iter()
            .take(PATH_COMPLETIONS_MAX)
            .map(|entry| {
                let mut path = shown_path(&folder.join(&entry.name));
                if entry.is_folder {
                    path.push(MAIN_SEPARATOR);
                }
                path
            })
            .collect();
        FsCompleteAnswer { paths }
    }

    /// `fs.recent` for these paths, newest first. Paths that are not allowed
    /// are left out. A file that is gone stays, with `size` and `mtime` `null`.
    /// `name` is [`shown_name`].
    #[must_use]
    pub fn recent(&self, paths: &[PathBuf]) -> FsRecentAnswer {
        let files = paths
            .iter()
            .filter_map(|path| {
                let facts = match self.access.resolve(path) {
                    Ok(real) => file_facts(&real),
                    Err(failure) if failure.code() == ErrorCode::OutsideRoot => return None,
                    Err(_) => None,
                };
                Some(RecentFile {
                    path: shown_path(path),
                    name: shown_name(&self.folders, path),
                    size: facts.as_ref().map(Metadata::len),
                    mtime: facts.as_ref().and_then(modified_ms),
                })
            })
            .collect();
        FsRecentAnswer { files }
    }

    /// Where browsing starts: the start folder, or the first root when that is
    /// not allowed.
    fn first_folder(&self) -> &Path {
        let start = &self.folders.start;
        match self.access.roots().first() {
            Some(root) if !self.access.allows(start) => root,
            _ => start,
        }
    }

    /// What is in a folder, without the links that lead to a place that is not
    /// allowed.
    pub(super) fn entries(
        &self,
        folder: &Path,
    ) -> io::Result<impl Iterator<Item = io::Result<Found>> + use<'_>> {
        Ok(fs::read_dir(folder)?
            .filter_map(|entry| entry.map(|entry| self.found(&entry)).transpose()))
    }

    fn found(&self, entry: &DirEntry) -> Option<Found> {
        let path = entry.path();
        let kind = entry.file_type().ok();
        let is_link = kind.is_some_and(|kind| kind.is_symlink());
        let is_folder = if is_link {
            match self.access.resolve(&path) {
                Ok(real) => real.is_dir(),
                Err(failure) if failure.code() == ErrorCode::OutsideRoot => return None,
                Err(_) => false,
            }
        } else {
            kind.is_some_and(|kind| kind.is_dir())
        };
        let name = entry.file_name();
        Some(Found {
            name: name.to_string_lossy().into_owned(),
            is_utf8: name.to_str().is_some(),
            path,
            is_folder,
            is_link,
        })
    }
}

fn entry_of(found: &Found) -> FsEntry {
    let facts = fs::metadata(&found.path).ok();
    FsEntry {
        name: found.name.clone(),
        kind: if found.is_folder {
            FsKind::Folder
        } else {
            FsKind::File
        },
        size: facts
            .as_ref()
            .filter(|_| !found.is_folder)
            .map(Metadata::len),
        mtime: facts.as_ref().and_then(modified_ms),
    }
}

fn file_facts(path: &Path) -> Option<Metadata> {
    fs::metadata(path).ok().filter(Metadata::is_file)
}
