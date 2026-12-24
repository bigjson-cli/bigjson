//! What a session takes on the disk.

use std::fs::{self, Metadata};
use std::path::Path;
use std::time::SystemTime;

use bigjson_core::saved::{IndexFolder, Seal};

use super::{COPIES, INDEXES};
use crate::folders::is_real_folder;

/// In bytes. What vanishes in the meantime is not counted, and no link is followed.
#[derive(Default)]
pub(super) struct Sizes {
    pub all: u64,
    pub record_indexes: u64,
    pub field_indexes: u64,
    pub copies: u64,
}

impl Sizes {
    pub fn of(session: &Path) -> Self {
        let mut sizes = Self::default();
        let copies = session.join(COPIES);
        let mut seen = Seen::default();
        walk(session, &mut |path, facts| {
            if facts.is_file() && seen.is_new(facts) {
                sizes.all += facts.len();
                if path.starts_with(&copies) {
                    sizes.copies += facts.len();
                }
            }
        });
        let indexes = session.join(INDEXES);
        let files = is_real_folder(&indexes).then(|| fs::read_dir(&indexes).ok());
        for file in files.flatten().into_iter().flatten().flatten() {
            // Only sizes are asked for, which need no seal.
            let folder = IndexFolder::new(file.path(), Seal::new([0; 32]));
            let (records, fields) = folder.sizes();
            sizes.record_indexes += records;
            sizes.field_indexes += fields;
        }
        sizes
    }
}

/// The time of the last change of a folder and of everything in it. `None` when that
/// cannot be told.
pub(super) fn last_change(folder: &Path) -> Option<SystemTime> {
    let mut last = fs::symlink_metadata(folder).ok()?.modified().ok();
    walk(folder, &mut |_, facts| {
        last = last
            .zip(facts.modified().ok())
            .map(|(one, other)| one.max(other));
    });
    last
}

/// Calls `see` for everything below a folder. What cannot be read is left out.
fn walk(folder: &Path, see: &mut impl FnMut(&Path, &Metadata)) {
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(folder) = waiting.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            // Of the entry itself: a link is not followed.
            let Ok(facts) = entry.metadata() else {
                continue;
            };
            see(&path, &facts);
            if facts.is_dir() {
                waiting.push(path);
            }
        }
    }
}

/// The files that have several names, so that each counts once.
#[derive(Default)]
struct Seen {
    #[cfg(unix)]
    files: std::collections::HashSet<(u64, u64)>,
}

impl Seen {
    #[cfg(unix)]
    fn is_new(&mut self, facts: &Metadata) -> bool {
        use std::os::unix::fs::MetadataExt;
        facts.nlink() < 2 || self.files.insert((facts.dev(), facts.ino()))
    }

    /// The standard library cannot tell it here.
    #[cfg(not(unix))]
    fn is_new(&mut self, _facts: &Metadata) -> bool {
        true
    }
}
