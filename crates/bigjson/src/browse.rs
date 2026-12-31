//! File browsing for the Open dialog, finding a dropped file, copies (`fs.*`
//! and `POST /upload`), and which paths may be used at all.
//!
//! All functions here block. The server calls them on a blocking thread.

mod access;
mod folder;
mod list;
mod locate;
mod paths;
mod upload;

use std::fs;
use std::path::Path;

pub use access::Access;
pub use paths::shown_path;
pub(crate) use paths::{path_failure, without_prefix};
pub use upload::Upload;
pub(crate) use upload::{CopyFor, NamedCopy, copy_into, remove_copy};

use crate::folders::{Folders, name_file};
use locate::Running;

/// The name to show for a file: the last part of `path`, or, for a file in
/// `folders.copies`, the text of its name file. When that is missing or empty,
/// the last part of the path. `path` is canonical.
#[must_use]
pub fn shown_name(folders: &Folders, path: &Path) -> String {
    let dropped_as = (path.parent() == Some(&folders.copies))
        .then(|| fs::read_to_string(name_file(path)).ok())
        .flatten()
        .filter(|name| !name.is_empty());
    dropped_as.unwrap_or_else(|| {
        path.file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned()
    })
}

/// Answers the requests about the user's disk.
#[derive(Clone, Debug)]
pub struct Browser {
    folders: Folders,
    access: Access,
    running: Running,
}

impl Browser {
    #[must_use]
    pub fn new(folders: Folders, access: Access) -> Self {
        Self {
            folders,
            access,
            running: Running::default(),
        }
    }

    #[must_use]
    pub fn access(&self) -> &Access {
        &self.access
    }
}
