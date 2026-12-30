//! `--from-dir`: the files of a folder that the Open dialog shows as JSON-like.

use std::io;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use bigjson_text::paths;

use super::list::Found;
use super::paths::{not_a_folder, path_failure, shown_path};
use super::{Access, Browser};
use crate::failure::Failure;
use crate::protocol::ErrorCode;

/// Subfolders with this name hold what other people wrote, and much of it.
const MODULES: &str = "node_modules";

impl Browser {
    /// Hands over the JSON-like files in a folder, in the order of the dialog.
    /// With `recursive`, those of its subfolders follow, folder by folder. A
    /// subfolder that cannot be read has its failure in its place. Looks no
    /// further when `each` breaks.
    ///
    /// Links to folders are not followed, so there are no loops. Subfolders with
    /// a dot in front and `node_modules` are left out.
    ///
    /// # Errors
    ///
    /// `not_found` when there is no folder, or no JSON-like file in it;
    /// `outside_root`, `no_permission`, `read_failed`.
    pub(crate) fn json_files(
        &self,
        asked: &Path,
        recursive: bool,
        each: &mut dyn FnMut(Result<PathBuf, Failure>) -> ControlFlow<()>,
    ) -> Result<(), Failure> {
        let first = real_folder(self.access(), asked)?;
        let mut is_any = false;
        // The next folder is the last one.
        let mut folders = vec![first.clone()];
        while let Some(folder) = folders.pop() {
            let entries = self
                .entries(&folder)
                .and_then(Iterator::collect::<io::Result<Vec<_>>>);
            let mut entries = match entries {
                Ok(entries) => entries,
                Err(error) if folder == first => return Err(path_failure(asked, error)),
                Err(error) => {
                    is_any = true;
                    if each(Err(path_failure(&folder, error))).is_break() {
                        return Ok(());
                    }
                    continue;
                }
            };
            entries.sort_by_cached_key(Found::order);
            let (inner, found): (Vec<_>, Vec<_>) =
                entries.into_iter().partition(|entry| entry.is_folder);
            for entry in found.into_iter().filter(Found::is_json) {
                is_any = true;
                if each(Ok(entry.path)).is_break() {
                    return Ok(());
                }
            }
            if recursive {
                let inner = inner.into_iter().rev().filter(is_followed);
                folders.extend(inner.map(|entry| entry.path));
            }
        }
        if !is_any {
            return Err(Failure::said(
                ErrorCode::NotFound,
                paths::no_json_files(shown_path(asked)),
            ));
        }
        Ok(())
    }
}

fn real_folder(access: &Access, asked: &Path) -> Result<PathBuf, Failure> {
    match access.resolve(asked) {
        Ok(folder) if folder.is_dir() => Ok(folder),
        Err(failure) if failure.code() != ErrorCode::NotFound => Err(failure),
        _ => Err(not_a_folder(asked)),
    }
}

fn is_followed(folder: &Found) -> bool {
    !folder.is_link && !folder.name.starts_with('.') && folder.name != MODULES
}
