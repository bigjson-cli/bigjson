//! Paths as the user sees them, and the messages about them.

use std::fs::Metadata;
use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

use bigjson_core::error::Error;
use bigjson_text::paths;

use crate::failure::Failure;
use crate::protocol::ErrorCode;

/// A path as text for the user. On Windows a canonical path starts with `\\?\`,
/// which users do not know: it is left out. [`Access::resolve`] accepts the
/// result.
///
/// [`Access::resolve`]: super::Access::resolve
#[must_use]
pub fn shown_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        without_prefix(&text)
    } else {
        text.into_owned()
    }
}

/// The path without `\\?\`, where it has a form without it.
pub(crate) fn without_prefix(text: &str) -> String {
    match text.strip_prefix(r"\\?\") {
        Some(rest) => match rest.strip_prefix(r"UNC\") {
            Some(share) => format!(r"\\{share}"),
            // Only a drive has a short form. Others, such as `Volume{…}`, need
            // the prefix.
            None if rest.as_bytes().get(1) == Some(&b':') => rest.to_owned(),
            None => text.to_owned(),
        },
        None => text.to_owned(),
    }
}

/// What the system said about a path, in the words of the core.
pub(crate) fn path_failure(path: &Path, error: io::Error) -> Failure {
    let shown = || shown_path(path).into();
    match error.kind() {
        io::ErrorKind::PermissionDenied => Error::NoPermission { path: shown() },
        io::ErrorKind::NotFound
        | io::ErrorKind::NotADirectory
        // A name that no file can have, such as one with a zero byte.
        | io::ErrorKind::InvalidInput
        | io::ErrorKind::InvalidFilename => Error::NotFound { path: shown() },
        _ => Error::Read(error),
    }
    .into()
}

pub(super) fn not_a_folder(path: &Path) -> Failure {
    Failure::said(ErrorCode::NotFound, paths::not_a_folder(shown_path(path)))
}

/// The time of the last change in whole milliseconds since 1970, cut and not
/// rounded, as `File.lastModified` in a browser.
pub(super) fn modified_ms(facts: &Metadata) -> Option<i64> {
    let time = facts.modified().ok()?;
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_millis()).ok(),
        Err(before) => {
            let nanos = i128::try_from(before.duration().as_nanos()).ok()?;
            i64::try_from((-nanos).div_euclid(1_000_000)).ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prefix_of_windows_is_not_shown() {
        for (path, shown) in [
            (r"\\?\C:\data\a.json", r"C:\data\a.json"),
            (r"\\?\UNC\server\share\a.json", r"\\server\share\a.json"),
            (r"\\?\Volume{1}\a.json", r"\\?\Volume{1}\a.json"),
            (r"C:\data", r"C:\data"),
            ("/data/ä.json", "/data/ä.json"),
        ] {
            assert_eq!(without_prefix(path), shown);
        }
    }
}
