//! The looks of a save at the old file: is it still what was opened?

use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime};

use super::Steps;
use crate::error::Error;
use crate::kind::FileKind;
use crate::save::target::System;
use crate::source::{DiskState, Facts, SourceFile, compare, since_1970};

/// How often a look is taken again when only a time has moved, and how long after the one
/// before. The system moves the time of a file that grows a moment before its size.
const FURTHER_LOOKS: usize = 5;
const PAUSE: Duration = Duration::from_millis(1);

/// How long is waited before somebody who wants to stop is heard.
const WAIT: Duration = Duration::from_millis(20);

/// What has happened to the old file since a certain state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum What {
    /// Nothing that can be seen.
    Same,
    /// It has more bytes. The times tell nothing about the others then.
    Grown,
    /// Its times are other ones, as after it got another name or lost it. For a save under
    /// another name that is no change, if the bytes are the same.
    Renamed,
}

/// The result of a look.
pub(super) struct Look {
    /// What the system said of the open file, before anything else was asked.
    pub facts: Facts,
    pub what: What,
    /// It was taken again, because a time had moved and the size had not.
    pub is_further: bool,
}

/// Knows how to look at one file.
pub(super) struct Looks<'a> {
    source: &'a SourceFile,
    /// Where the open file must still be. `None`: its path does not matter.
    path: Option<&'a Path>,
    kind: FileKind,
    may_grow: bool,
    system: System,
}

impl<'a> Looks<'a> {
    pub fn in_place(
        path: &'a Path,
        source: &'a SourceFile,
        kind: FileKind,
        may_grow: bool,
        system: System,
    ) -> Self {
        Self {
            source,
            path: Some(path),
            kind,
            may_grow,
            system,
        }
    }

    /// Only the open handle counts.
    pub fn at_handle(source: &'a SourceFile, kind: FileKind, system: System) -> Self {
        Self {
            source,
            path: None,
            kind,
            may_grow: kind == FileKind::Jsonl,
            system,
        }
    }

    /// Whether a look can find that the times have moved and call it no change. Then only the
    /// bytes themselves tell whether they are the same.
    pub fn can_excuse_a_time(&self) -> bool {
        self.may_grow || self.path.is_none()
    }

    /// Looks whether the file is still the one that was opened, and still in `state`, which
    /// an earlier look gave. Growth is no other state, if the file may grow.
    ///
    /// # Errors
    ///
    /// [`Error::Changed`], [`Error::NoPermission`], [`Error::Read`].
    pub fn look(&self, state: Option<&Facts>) -> Result<Look, Error> {
        for further in 0..=FURTHER_LOOKS {
            if further > 0 {
                (self.system.pause)(PAUSE);
            }
            // First of all, so that whatever comes after it can be seen as late.
            let facts = self.facts()?;
            if let Some(what) = self.what(&facts, state)? {
                return Ok(Look {
                    facts,
                    what,
                    is_further: further > 0,
                });
            }
        }
        Err(Error::Changed)
    }

    fn facts(&self) -> Result<Facts, Error> {
        Ok((self.system.facts)(self.source.facts()?))
    }

    /// Waits until each later change of the file gets another time than those in `state`.
    /// Before that, somebody could change what was just read, and no look would tell. So
    /// this comes between a state and the first byte that is read after it.
    ///
    /// A file that was not touched lately needs no wait, and one that never rests needs one.
    pub fn wait_for_the_clock(&self, state: &Facts, steps: &Steps<'_>) -> Result<(), Error> {
        let tick = (self.system.tick)(state);
        let end = state.last_change() + tick;
        // The clock of a network drive can be ahead of this one. It is not waited for.
        let mut left = end.saturating_sub(since_1970(SystemTime::now())).min(tick);
        while !left.is_zero() {
            steps.go_on()?;
            let part = left.min(WAIT);
            steps.watch.wait(part);
            left -= part;
        }
        Ok(())
    }

    /// `None`: a time says that something has changed, but not what. Look again.
    fn what(&self, facts: &Facts, state: Option<&Facts>) -> Result<Option<What>, Error> {
        let is_the_opened_one = match self.path {
            Some(path) => self.is_at(path, facts)?,
            None => {
                self.source.is_intact()?
                    || (self.kind == FileKind::Jsonl && self.source.has_grown()?)
            }
        };
        if !is_the_opened_one {
            return Ok(None);
        }
        let Some(state) = state else {
            return Ok(Some(What::Same));
        };
        Ok(if facts.size > state.size {
            // That it may, and that it is growth, was asked above.
            Some(What::Grown)
        } else if facts == state {
            Some(What::Same)
        } else if self.path.is_none() {
            Some(What::Renamed)
        } else {
            None
        })
    }

    /// Whether the open file is at the path, and has the bytes that it had when it was
    /// opened, as far as size, time and both ends tell it. `false`: not at this moment.
    fn is_at(&self, path: &Path, facts: &Facts) -> Result<bool, Error> {
        // Not through a link: it would be the link that is replaced.
        let there = match fs::symlink_metadata(path) {
            Ok(there) => (self.system.facts)(Facts::of(&there)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(Error::Changed),
            Err(error) => return Err(Error::Read(error)),
        };
        // Path and handle can say something else of the same file: on a file system with
        // layers the handle can still read the lower one.
        let now = self.facts()?;
        if !is_same_file(facts, &there, &now) {
            return Err(Error::Changed);
        }
        match compare(path, self.source.identity(), self.kind)? {
            DiskState::Same => Ok(true),
            DiskState::Grown(_) if self.may_grow => Ok(true),
            DiskState::Grown(_) | DiskState::Gone => Err(Error::Changed),
            DiskState::Changed => Ok(false),
        }
    }
}

/// Whether what the system says of a path can be about the open file, of which it said
/// something before and after. The file can grow between the questions.
fn is_same_file(before: &Facts, there: &Facts, after: &Facts) -> bool {
    there.place == before.place && (before.size..=after.size).contains(&there.size)
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::*;

    #[test]
    fn a_path_and_a_handle_that_say_something_else() {
        let facts = |place, size| Facts {
            size,
            modified: SystemTime::UNIX_EPOCH,
            place: Some((1, place)),
            entry_changed: None,
        };
        let is_same = |place, size| is_same_file(&facts(1, 5), &facts(place, size), &facts(1, 7));
        assert!(is_same(1, 5) && is_same(1, 6) && is_same(1, 7));
        // Another file; and the same one, of which the handle reads another layer.
        assert!(!is_same(2, 5) && !is_same(1, 4) && !is_same(1, 8));
    }
}
