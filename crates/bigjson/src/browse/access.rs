//! The check of paths against `--root`.

use std::fs;
use std::path::{Path, PathBuf};

use super::paths::{not_a_folder, path_failure, shown_path};
use crate::failure::Failure;
use crate::folders::Folders;
use crate::protocol::ErrorCode;

/// How many broken links are followed to find out where a missing file would
/// lie. Linux gives up after 40, too.
const LINKS_MAX: usize = 40;

/// Which paths may be used: `--root` (spec, section 12, "File access").
#[derive(Clone, Debug)]
pub struct Access {
    /// Canonical. Empty: every path is allowed.
    roots: Vec<PathBuf>,
    /// Canonical. Always allowed.
    copies: PathBuf,
    /// Where relative paths start.
    start: PathBuf,
}

impl Access {
    /// Without roots every path is allowed. `folders.copies` is always allowed.
    /// A relative root is taken from `folders.start`.
    ///
    /// # Errors
    ///
    /// `not_found` when a root does not exist or is a file, `no_permission`
    /// when it cannot be read.
    pub fn new(roots: &[PathBuf], folders: &Folders) -> Result<Self, Failure> {
        let roots = roots
            .iter()
            .map(|root| {
                let real = fs::canonicalize(folders.start.join(root))
                    .map_err(|error| path_failure(root, error))?;
                if !real.is_dir() {
                    return Err(not_a_folder(root));
                }
                fs::read_dir(&real).map_err(|error| path_failure(root, error))?;
                Ok(real)
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            roots,
            copies: folders.copies.clone(),
            start: folders.start.clone(),
        })
    }

    /// The roots, canonical, for `hello`. Empty when every path is allowed.
    #[must_use]
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    /// The canonical path of an existing file or folder: links are resolved
    /// first, then the result is checked. A relative path is taken from
    /// `folders.start`. Open exactly the path that this returns: the one that
    /// was given can lead elsewhere a moment later.
    ///
    /// # Errors
    ///
    /// `outside_root`, also for a path outside that does not exist;
    /// `not_found`; `no_permission`; `read_failed` when the system reports
    /// another error.
    pub fn resolve(&self, path: &Path) -> Result<PathBuf, Failure> {
        let full = self.start.join(path);
        let outside = || {
            Failure::new(
                ErrorCode::OutsideRoot,
                format!(
                    "{} is outside the folders given with --root",
                    shown_path(path)
                ),
            )
        };
        match fs::canonicalize(&full) {
            Ok(real) if self.allows(&real) => Ok(real),
            Ok(_) => Err(outside()),
            // The error would tell what exists outside, so it is given only for
            // a place inside.
            Err(_) if !self.would_allow(&full) => Err(outside()),
            Err(error) => Err(path_failure(path, error)),
        }
    }

    /// Whether a canonical path may be used. The comparison goes part by part:
    /// `in2` is not in `in`.
    pub(super) fn allows(&self, real: &Path) -> bool {
        self.roots.is_empty()
            || real.starts_with(&self.copies)
            || self.roots.iter().any(|root| real.starts_with(root))
    }

    /// Whether something in this canonical folder may be used, at any depth.
    pub(super) fn reaches_into(&self, real: &Path) -> bool {
        self.allows(real) || self.roots.iter().any(|root| root.starts_with(real))
    }

    /// Whether a path that cannot be resolved lies in an allowed folder.
    fn would_allow(&self, full: &Path) -> bool {
        self.roots.is_empty()
            || nearest_folder(full, LINKS_MAX).is_some_and(|real| self.allows(&real))
    }
}

/// The canonical path of the last part of `path` that can be resolved. A link
/// that leads to nothing counts as the place that it names. `None` when links
/// lead in a circle.
fn nearest_folder(path: &Path, links: usize) -> Option<PathBuf> {
    for part in path.ancestors() {
        if let Ok(real) = fs::canonicalize(part) {
            return Some(real);
        }
        if let Ok(target) = fs::read_link(part) {
            let named = part.parent()?.join(target);
            return nearest_folder(&named, links.checked_sub(1)?);
        }
    }
    None
}
