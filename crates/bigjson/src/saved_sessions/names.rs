//! The names of sessions, of their folders, and of what lies in them.

use std::io;

use bigjson_core::limits::SESSION_NAME_MAX_CHARS;
use bigjson_text::sessions;

use crate::failure::Failure;
use crate::folders::{LOCK_FILE_EXTENSION, NAME_FILE_EXTENSION, random_name};
use crate::protocol::ErrorCode;

/// The digits at the end of a folder's name.
const DIGITS: usize = 8;
/// The longest part of a session's name in the name of its folder.
const STEM_MAX: usize = 32;
/// The digits of a [`FileKey`](super::FileKey).
const KEY_DIGITS: usize = 16;
/// The digits in the name of a copy: those of [`random_name`].
const COPY_DIGITS: usize = 32;
/// The longest extension of a copy, as for dropped files.
const COPY_EXTENSION_MAX: usize = 16;

/// Why a name cannot be used, or the name without white space around it.
///
/// # Errors
///
/// `bad_name`.
pub(crate) fn checked_name(name: &str) -> Result<String, Failure> {
    let name = name.trim();
    // Counted only as far as needed: the text can come from a page.
    let count = name.chars().take(SESSION_NAME_MAX_CHARS + 1).count();
    let is_right = (1..=SESSION_NAME_MAX_CHARS).contains(&count)
        && !name.contains(|letter: char| letter.is_control() || matches!(letter, '/' | '\\'));
    if is_right {
        Ok(name.to_owned())
    } else {
        Err(Failure::said(
            ErrorCode::BadName,
            sessions::name_length(SESSION_NAME_MAX_CHARS as u64),
        ))
    }
}

/// Whether a text has the form of a session's folder name: up to 32 of `a` to `z`, `0`
/// to `9` and `-`, then `-` and 8 hex digits, or the 8 digits alone.
pub(crate) fn is_folder_name(name: &str) -> bool {
    if is_hex(name, DIGITS) {
        return true;
    }
    name.len() <= STEM_MAX + 1 + DIGITS
        && name.rsplit_once('-').is_some_and(|(stem, digits)| {
            is_hex(digits, DIGITS)
                && !stem.is_empty()
                && stem
                    .bytes()
                    .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-'))
        })
}

/// Whether two names are the same to the user: in any case of the letters.
pub(crate) fn same_name(one: &str, other: &str) -> bool {
    // Over the capital letters, because two small ones can have the same.
    let folded = |name: &str| -> String {
        name.chars()
            .flat_map(char::to_uppercase)
            .flat_map(char::to_lowercase)
            .collect()
    };
    folded(one) == folded(other)
}

/// A new name for the folder of a session with this name.
pub(super) fn new_folder_name(name: &str) -> io::Result<String> {
    let mut stem = String::new();
    for letter in name.chars() {
        if letter.is_ascii_alphanumeric() {
            stem.push(letter.to_ascii_lowercase());
        } else if !stem.is_empty() && !stem.ends_with('-') {
            stem.push('-');
        }
    }
    stem.truncate(STEM_MAX);
    let stem = stem.trim_end_matches('-');
    let digits = random_digits(DIGITS)?;
    Ok(if stem.is_empty() {
        digits
    } else {
        format!("{stem}-{digits}")
    })
}

/// A new name with this prefix, for a folder that is made or deleted.
pub(super) fn new_passing_name(prefix: &str) -> io::Result<String> {
    Ok(format!("{prefix}{}", random_digits(DIGITS)?))
}

/// Whether bigjson has made this name with [`new_passing_name`].
pub(super) fn is_passing_name(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .is_some_and(|digits| is_hex(digits, DIGITS))
}

pub(super) fn new_key() -> io::Result<String> {
    random_digits(KEY_DIGITS)
}

pub(super) fn is_key(key: &str) -> bool {
    is_hex(key, KEY_DIGITS)
}

/// Whether a text has the form of the name that bigjson gives a copy: 32 hex digits,
/// and an extension or none. The files beside a copy are none.
pub(crate) fn is_copy_name(name: &str) -> bool {
    let (digits, extension) = match name.split_once('.') {
        Some((digits, extension)) => (digits, Some(extension)),
        None => (name, None),
    };
    is_hex(digits, COPY_DIGITS)
        && extension.is_none_or(|extension| {
            (1..=COPY_EXTENSION_MAX).contains(&extension.len())
                && extension
                    .bytes()
                    .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9'))
                && ![NAME_FILE_EXTENSION, LOCK_FILE_EXTENSION].contains(&extension)
        })
}

fn random_digits(count: usize) -> io::Result<String> {
    let mut digits = random_name()?;
    digits.truncate(count);
    Ok(digits)
}

fn is_hex(text: &str, digits: usize) -> bool {
    text.len() == digits
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}
