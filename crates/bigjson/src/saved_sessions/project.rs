//! The folder of sessions, the project around it, and how a state names files.

use bigjson_text::sessions;
use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use crate::browse::shown_path;
use crate::folders::{Folders, canonical};

/// How many links are followed on the way to one file. Linux gives up after 40, too.
const LINKS_MAX: usize = 40;

/// Where a link leads, as it is written in it. `None` for what is no link. The place
/// itself is looked at, and nothing behind it.
pub(super) type ReadLink = Arc<dyn Fn(&Path) -> io::Result<Option<PathBuf>> + Send + Sync>;

pub(super) fn read_link(path: &Path) -> io::Result<Option<PathBuf>> {
    if fs::symlink_metadata(path)?.is_symlink() {
        fs::read_link(path).map(Some)
    } else {
        Ok(None)
    }
}

/// Where sessions lie.
#[derive(Debug)]
pub(super) struct Place {
    /// Canonical, but for its last part in the user's own folder.
    folder: PathBuf,
    /// The folder around it, from which relative paths count.
    around: Option<PathBuf>,
    /// Whether it was given with `--session-dir`.
    is_given: bool,
    /// Whether files below `around` are opened whoever wrote the session.
    is_project: bool,
}

impl Place {
    /// `folder` is canonical. `home` is the home folder of the user, if it is known.
    pub fn new(folder: PathBuf, is_given: bool, folders: &Folders, home: Option<&Path>) -> Self {
        let around = folder.parent().map(Path::to_path_buf);
        let home = home.map(canonical);
        let data = canonical(&folders.data);
        let is_project = is_given
            && around.as_ref().is_some_and(|around| {
                // The root of a drive has nothing around it.
                around.parent().is_some()
                    // Everything of the user lies below these, and the secret.
                    && !home.is_some_and(|home| home.starts_with(around))
                    && !data.starts_with(around)
                    // What bigjson keeps is no project.
                    && !around.starts_with(&data)
            });
        Self {
            folder,
            around,
            is_given,
            is_project,
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn is_given(&self) -> bool {
        self.is_given
    }

    /// The folder whose files are opened without a question.
    pub fn project(&self) -> Option<&Path> {
        self.around.as_deref().filter(|_| self.is_project)
    }

    /// How the path of a file is written in a state: relative to the folder around the
    /// one that was given, or as it is. That folder itself is written as it is.
    pub fn text_of(&self, path: &str) -> String {
        let relative = self
            .around
            .as_deref()
            .filter(|_| self.is_given)
            .and_then(|around| below(around, Path::new(path)));
        let relative = relative.filter(|relative| !relative.as_os_str().is_empty());
        let Some(relative) = relative else {
            return path.to_owned();
        };
        let mut text = ".".to_owned();
        for part in relative.components() {
            let Component::Normal(part) = part else {
                return path.to_owned();
            };
            let Some(part) = part.to_str() else {
                return path.to_owned();
            };
            text.push('/');
            text.push_str(part);
        }
        text
    }

    /// The same for where files came from, which can also be the folder itself: `.`.
    pub fn origin_text_of(&self, path: &str) -> String {
        let around = self.around.as_deref().filter(|_| self.is_given);
        let relative = around.and_then(|around| below(around, Path::new(path)));
        if relative.is_some_and(|relative| relative.as_os_str().is_empty()) {
            ".".to_owned()
        } else {
            self.text_of(path)
        }
    }

    /// The path of a file that a state names. The other way round.
    ///
    /// # Errors
    ///
    /// It is neither a full path nor one that stays below the folder.
    pub fn path_of(&self, text: &str) -> Result<PathBuf, String> {
        if is_full(text) {
            return Ok(text.into());
        }
        let parts = text.strip_prefix("./");
        let path = parts.zip(self.around.as_ref()).and_then(|(parts, around)| {
            let mut path = around.clone();
            for part in parts.split('/') {
                // On Windows, `a\b` and `C:a` are more than one part.
                let mut components = Path::new(part).components();
                match (components.next(), components.next()) {
                    (Some(Component::Normal(only)), None) if only == OsStr::new(part) => {
                        path.push(part);
                    }
                    _ => return None,
                }
            }
            Some(path)
        });
        path.ok_or_else(|| sessions::LEADS_OUTSIDE.to_string())
    }

    /// The path in [`origin_text_of`](Self::origin_text_of).
    pub fn origin_of(&self, text: &str) -> Result<PathBuf, String> {
        match &self.around {
            Some(around) if text == "." => Ok(around.clone()),
            _ => self.path_of(text),
        }
    }

    /// Whether this path is written as one in the project. Where its links lead is not
    /// looked at.
    pub fn is_written_inside(&self, path: &Path) -> bool {
        let relative = self.project().and_then(|project| below(project, path));
        relative.is_some_and(|relative| {
            let mut parts = relative.components();
            parts.all(|part| matches!(part, Component::Normal(_)))
        })
    }

    /// Whether the file at this path lies in the project, also when links lead to it.
    /// Nothing outside of the project is looked at to find out.
    pub fn is_inside(&self, path: &Path, read_link: &ReadLink) -> bool {
        let Some(project) = self.project() else {
            return false;
        };
        let Some(relative) = below(project, path) else {
            return false;
        };
        let mut waiting = VecDeque::new();
        if !put_first(&mut waiting, relative) {
            return false;
        }
        let mut reached = project.to_path_buf();
        let mut links = 0;
        while let Some(part) = waiting.pop_front() {
            if part == ".." {
                // Everything on the way was looked at, so it leads to a real folder.
                if reached == project || !reached.pop() {
                    return false;
                }
                continue;
            }
            let next = reached.join(&part);
            match read_link(&next) {
                Ok(None) => reached = next,
                Ok(Some(end)) => {
                    links += 1;
                    if links > LINKS_MAX {
                        return false;
                    }
                    let is_right = if end.has_root() || starts_with_prefix(&end) {
                        reached = project.to_path_buf();
                        below(project, &end).is_some_and(|end| put_first(&mut waiting, end))
                    } else {
                        put_first(&mut waiting, end)
                    };
                    if !is_right {
                        return false;
                    }
                }
                // Nothing is there, so there is nothing to be opened.
                Err(error) => {
                    return matches!(
                        error.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                    );
                }
            }
        }
        true
    }
}

/// The part of a path below a folder. On Windows both can be written in two ways.
fn below(folder: &Path, path: &Path) -> Option<PathBuf> {
    if !cfg!(windows) {
        return path.strip_prefix(folder).ok().map(Path::to_path_buf);
    }
    let (folder, path) = (shown_path(folder), shown_path(path));
    let below = Path::new(&path).strip_prefix(&folder).ok();
    below.map(Path::to_path_buf)
}

/// Puts the parts of a relative path before those that wait. `false` when it is not
/// relative.
fn put_first(waiting: &mut VecDeque<OsString>, path: PathBuf) -> bool {
    for part in path.components().rev() {
        match part {
            Component::Normal(part) => waiting.push_front(part.to_owned()),
            Component::ParentDir => waiting.push_front("..".into()),
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    true
}

fn starts_with_prefix(path: &Path) -> bool {
    matches!(path.components().next(), Some(Component::Prefix(_)))
}

/// Whether a path is a full one, on this system or on another: a session can be shared
/// between two. One of another system leads nowhere here, and is kept.
pub(super) fn is_full(path: &str) -> bool {
    let is_drive = |path: &[u8]| matches!(path, [letter, b':', b'/' | b'\\', ..] if letter.is_ascii_alphabetic());
    path.starts_with('/') || path.starts_with(r"\\") || is_drive(path.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn not_every_folder_is_a_project() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let root = fs::canonicalize(folder.path()).expect("the folder");
        let (home, data) = (root.join("home/me"), root.join("home/me/.data/bigjson"));
        fs::create_dir_all(&data).expect("the folders");
        let project = |given: &Path, home: Option<&Path>, data: &Path| {
            let folders = Folders::under(data, &root);
            let place = Place::new(given.to_owned(), true, &folders, home);
            place.project().map(Path::to_path_buf)
        };
        let home = Some(&*home);
        for given in ["home/me/shop/sessions", "srv/shop/sessions"] {
            let given = root.join(given);
            assert_eq!(project(&given, home, &data).as_deref(), given.parent());
        }
        for given in [
            "home/me/sessions",
            "home/sessions",
            "sessions",
            "home/me/.data/sessions",
            "home/me/.data/bigjson/sessions",
            "home/me/.data/bigjson/x/sessions",
        ] {
            assert_eq!(project(&root.join(given), home, &data), None, "{given}");
        }
        // Also when what bigjson keeps lies elsewhere.
        let elsewhere = root.join("var");
        for given in ["home/me/sessions", "home/sessions"] {
            let found = project(&root.join(given), home, &elsewhere);
            assert_eq!(found, None, "{given}");
        }
        let drive = root.ancestors().last().expect("the root");
        assert_eq!(project(&drive.join("sessions"), None, &data), None);
        assert_eq!(project(drive, None, &data), None);
    }
}
