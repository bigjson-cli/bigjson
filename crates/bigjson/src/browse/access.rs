//! The check of paths against `--root`.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use super::paths::{not_a_folder, path_failure, shown_path};
use crate::failure::Failure;
use crate::folders::Folders;
use crate::protocol::ErrorCode;

/// How many broken links are followed to find out where a missing file would
/// lie. Linux gives up after 40, too.
const LINKS_MAX: usize = 40;

/// The longest path that is looked at, in bytes. No system opens a longer one:
/// Linux and macOS stop at 4,096 or before, Windows at 32,767. A message can
/// hold a path of millions of parts, and each part costs a look at the disk.
const PATH_MAX_BYTES: usize = if cfg!(windows) { 32_767 } else { 4_096 };

/// Which paths may be used: `--root` (spec, section 12, "File access").
#[derive(Clone, Debug)]
pub struct Access {
    /// Canonical. Empty: every path is allowed.
    roots: Vec<PathBuf>,
    /// Canonical. Always allowed. `None` when it is a link: what lies behind it
    /// is not bigjson's. One that is made later leads elsewhere, and a canonical
    /// path then no longer starts with this.
    copies: Option<PathBuf>,
    /// The same for sessions. They come and go, so clones share this. A path
    /// that is checked is canonical each time: when a link has taken the place of the
    /// folder, it leads elsewhere, too.
    of_sessions: Arc<RwLock<OfSessions>>,
    /// Where relative paths start.
    start: PathBuf,
}

/// Folders of copies of sessions.
#[derive(Debug, Default)]
struct OfSessions {
    /// That of the open one. New copies go there.
    open: Option<PathBuf>,
    /// Those of earlier ones, as long as a file in them is open.
    earlier: Vec<PathBuf>,
}

impl OfSessions {
    fn all(&self) -> impl Iterator<Item = &PathBuf> {
        self.open.iter().chain(&self.earlier)
    }
}

impl Access {
    /// Without roots every path is allowed. `folders.copies` is always allowed,
    /// unless it is a link.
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
            copies: folders.own_copies().map(Path::to_path_buf),
            of_sessions: Arc::default(),
            start: folders.start.clone(),
        })
    }

    /// The roots, canonical, for `hello`. Empty when every path is allowed.
    #[must_use]
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    /// Another session is open, or none. Its folder of copies is allowed, too. `copies`
    /// is canonical, and not a link. The one before stays allowed until
    /// [`keep_copies`](Self::keep_copies).
    pub(crate) fn open_copies(&self, copies: Option<PathBuf>) {
        let folders = &mut *self.write_of_sessions();
        let before = std::mem::replace(&mut folders.open, copies);
        folders.earlier.extend(before);
        folders
            .earlier
            .retain(|earlier| Some(earlier) != folders.open.as_ref());
    }

    /// Of the folders of earlier sessions, only those that `is_used` stay allowed.
    pub(crate) fn keep_copies(&self, is_used: impl Fn(&Path) -> bool) {
        let mut folders = self.write_of_sessions();
        folders.earlier.retain(|folder| is_used(folder));
    }

    /// Where a copy that is made now belongs, when a session is open.
    pub(crate) fn copies_of_session(&self) -> Option<PathBuf> {
        self.of_sessions().open.clone()
    }

    /// Whether a file lies in a folder of copies of a session.
    pub(crate) fn is_copy_of_session(&self, real: &Path) -> bool {
        let folders = self.of_sessions();
        folders
            .all()
            .any(|folder| real.parent() == Some(folder.as_path()))
    }

    fn of_sessions(&self) -> RwLockReadGuard<'_, OfSessions> {
        let folders = self.of_sessions.read();
        folders.unwrap_or_else(PoisonError::into_inner)
    }

    fn write_of_sessions(&self) -> RwLockWriteGuard<'_, OfSessions> {
        let folders = self.of_sessions.write();
        folders.unwrap_or_else(PoisonError::into_inner)
    }

    /// The canonical path of an existing file or folder: links are resolved
    /// first, then the result is checked. A relative path is taken from
    /// `folders.start`. Open exactly the path that this returns: the one that
    /// was given can lead elsewhere a moment later.
    ///
    /// # Errors
    ///
    /// `outside_root`, also for a path outside that does not exist, and for one
    /// that leaves the roots on its way and comes back;
    /// `not_found`, also for a path that is too long for any system;
    /// `no_permission`; `read_failed` when the system reports
    /// another error.
    pub fn resolve(&self, path: &Path) -> Result<PathBuf, Failure> {
        check_length(path)?;
        self.real(path).map_err(|refusal| match refusal {
            Refusal::System(error) => path_failure(path, error),
            Refusal::Outside => outside(path),
        })
    }

    /// The full path of a file that is to be written: its folder is resolved as
    /// by [`resolve`](Self::resolve), and the last step is a plain name. The
    /// file may be there or not, and nothing is made.
    ///
    /// A link leads to the file that it names, so that writing replaces the
    /// file and not the link. A link to nothing is given as it is: to a writer
    /// it is something that exists. Write exactly the path that this returns,
    /// and follow no link there: one can have been made a moment later.
    ///
    /// # Errors
    ///
    /// `outside_root`, also when a link there leads outside, whether or not
    /// something is there; `not_found` when the path has no name at its end, is
    /// too long, or its folder does not exist; `no_permission`; `read_failed`
    /// when the system reports another error about the folder.
    pub fn resolve_new(&self, path: &Path) -> Result<PathBuf, Failure> {
        check_length(path)?;
        let (Some(folder), Some(name)) = (path.parent(), plain_name(path)) else {
            return Err(Failure::new(
                ErrorCode::NotFound,
                "The path does not end with the name of a file",
            ));
        };
        let real = self.real(folder).map_err(|refusal| match refusal {
            Refusal::Outside => outside(path),
            Refusal::System(error) => match path_failure(folder, error) {
                failure if failure.code == ErrorCode::NotFound => not_a_folder(folder),
                failure => failure,
            },
        })?;
        if !real.is_dir() {
            return Err(not_a_folder(folder));
        }
        let new = real.join(name);
        match fs::canonicalize(&new) {
            Ok(file) if self.allows(&file) => Ok(file),
            // Nothing is there, or a link whose end cannot be found.
            Err(_) if self.roots.is_empty() || self.would_allow(&new) => Ok(new),
            _ => Err(outside(path)),
        }
    }

    /// The canonical path of something that exists and may be used.
    fn real(&self, path: &Path) -> Result<PathBuf, Refusal> {
        if self.roots.is_empty() {
            fs::canonicalize(self.start.join(path)).map_err(Refusal::System)
        } else {
            self.walk(path)
        }
    }

    /// Goes along a path step by step, for when there are roots. The system
    /// alone would only tell where the path ends: `out/x/../../in/a.json` ends
    /// in the root `in`, but only if there is a folder `out/x`, and that is not
    /// to be told. So a step out of a root ends the way, and outside there is
    /// no step up. A link from outside into a root is fine.
    fn walk(&self, path: &Path) -> Result<PathBuf, Refusal> {
        let full;
        let from_start = path.is_relative() && !path.has_root();
        // `place` is canonical after each step.
        let (mut place, steps) = if from_start {
            (self.start.clone(), path.components())
        } else {
            full = self.start.join(path);
            (PathBuf::new(), full.components())
        };
        // Steps up from the start folder tell nothing: the folders around it
        // are there.
        let mut around_start = from_start;
        for step in steps {
            match step {
                Component::CurDir => {}
                Component::Prefix(_) | Component::RootDir => place.push(step),
                Component::ParentDir if around_start => {
                    place.pop();
                }
                Component::ParentDir => {
                    if !place.is_dir() && self.allows(&place) {
                        return Err(Refusal::System(io::ErrorKind::NotADirectory.into()));
                    }
                    place.pop();
                    if !self.allows(&place) {
                        return Err(Refusal::Outside);
                    }
                }
                Component::Normal(name) => {
                    around_start = false;
                    let next = place.join(name);
                    let real = fs::canonicalize(&next).map_err(|error| {
                        // The error would tell what exists outside, so it is
                        // given only for a place inside.
                        if self.would_allow(&next) {
                            Refusal::System(error)
                        } else {
                            Refusal::Outside
                        }
                    })?;
                    if self.allows(&place) && !self.allows(&real) {
                        return Err(Refusal::Outside);
                    }
                    place = real;
                }
            }
        }
        // For a path that is only a root of the system, such as `C:\`.
        let place = fs::canonicalize(&place).map_err(|_| Refusal::Outside)?;
        if self.allows(&place) {
            Ok(place)
        } else {
            Err(Refusal::Outside)
        }
    }

    /// Whether a canonical path may be used. The comparison goes part by part:
    /// `in2` is not in `in`.
    pub(super) fn allows(&self, real: &Path) -> bool {
        self.roots.is_empty()
            || self
                .copies
                .as_ref()
                .is_some_and(|copies| real.starts_with(copies))
            || self.is_in_session(real)
            || self.roots.iter().any(|root| real.starts_with(root))
    }

    fn is_in_session(&self, real: &Path) -> bool {
        self.of_sessions()
            .all()
            .any(|folder| real.starts_with(folder))
    }

    /// Whether something in this canonical folder may be used, at any depth.
    pub(super) fn reaches_into(&self, real: &Path) -> bool {
        self.allows(real) || self.roots.iter().any(|root| root.starts_with(real))
    }

    /// Whether a path that cannot be resolved lies in an allowed folder.
    fn would_allow(&self, full: &Path) -> bool {
        nearest_folder(full, LINKS_MAX).is_some_and(|real| self.allows(&real))
    }
}

/// Said without a look at the disk, so it tells nothing about it. The path is
/// not repeated in the message: it can fill megabytes.
fn check_length(path: &Path) -> Result<(), Failure> {
    if path.as_os_str().len() > PATH_MAX_BYTES {
        return Err(Failure::new(ErrorCode::NotFound, "The path is too long"));
    }
    Ok(())
}

fn outside(path: &Path) -> Failure {
    Failure::new(
        ErrorCode::OutsideRoot,
        format!(
            "{} is outside the folders given with --root",
            shown_path(path)
        ),
    )
}

/// The last step of a path, when it is the name of a file. [`Path::file_name`]
/// alone would give `in` for `in/` and `in/.`.
fn plain_name(path: &Path) -> Option<&OsStr> {
    let name = path.file_name()?;
    let whole = path.as_os_str().as_encoded_bytes();
    let bytes = name.as_encoded_bytes();
    let is_wrong = |byte: &u8| {
        // On Windows `a:b` is a second content of the file `a`.
        *byte == 0 || (cfg!(windows) && *byte == b':')
    };
    let is_plain = whole.ends_with(bytes)
        && !bytes.iter().any(is_wrong)
        && !bytes.ends_with(b".")
        && !bytes.ends_with(b" ")
        && !is_device(&name.to_string_lossy());
    is_plain.then_some(name)
}

/// Whether Windows takes a name for a device, whatever stands behind the first
/// dot. Such a name, and one that ends in a dot or a blank, is refused on every
/// system: a file made on one may be opened on another.
fn is_device(name: &str) -> bool {
    let name = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    let name = name.to_ascii_uppercase();
    let has_number = |kind| {
        // Windows also reads the small numbers above the line.
        let mut rest = name.strip_prefix(kind).unwrap_or_default().chars();
        matches!(rest.next(), Some('1'..='9' | '¹' | '²' | '³')) && rest.next().is_none()
    };
    matches!(
        name.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || has_number("COM")
        || has_number("LPT")
}

/// Why a path cannot be used.
enum Refusal {
    Outside,
    System(io::Error),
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
