//! What a bulk change would do to a record, for whoever is about to make one.
//!
//! The code of the change itself works it out, and where the value stands is asked of it, too.
//! So names that an object has twice, positions from the end and broken records mean the same
//! here.

use std::sync::Arc;

use crate::cancel::Cancel;
use crate::error::Error;
use crate::limits::{CHANGE_TEXT_MAX_CHARS, KIB, TESTED_RECORD_MAX_BYTES};
use crate::overlay::changes::bulk::{acted, text_of, text_with};
use crate::overlay::changes::laid::in_room;
use crate::overlay::changes::read::{Search, count_items, find, read};
use crate::overlay::changes::single::cut_bytes;
use crate::overlay::changes::{Action, Refused};
use crate::overlay::text::{Act, act};
use crate::path::{FieldPath, FieldStep, PathStep};
use crate::source::ReadAt;
use crate::span::Span;

/// So much is read of a record that is shown as a whole. White space can stand before it.
const BEGINNING_BYTES: u64 = 64 * KIB;
const _: () = assert!(BEGINNING_BYTES > 4 * (CHANGE_TEXT_MAX_CHARS as u64 + 1));

/// A bulk change that is only tried.
pub struct Trial {
    action: Action,
    /// The text of [`Action::Set`] as it would be put in.
    text: Arc<[u8]>,
    /// The way to the value that is shown: that of the action, or with `[]` the one to the
    /// outermost array. `None`: the whole record.
    shown: Option<FieldPath>,
}

/// What a bulk change would do to a record. The texts are cut after [`CHANGE_TEXT_MAX_CHARS`]
/// and then end with `…`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tried {
    /// The value at the path of the action, or the whole record that would be deleted. `None`:
    /// there is none.
    pub before: Option<String>,
    /// The value at the same path afterwards.
    pub after: Option<String>,
}

impl Trial {
    /// # Errors
    ///
    /// Those for which [`Changes::prepare`](super::Changes::prepare) refuses this action,
    /// whatever records are in the set.
    pub fn new(action: Action) -> Result<Self, Refused> {
        let text = text_of(&action)?;
        let shown = match &action {
            Action::Set { path, .. } | Action::Remove { path } | Action::Rename { path, .. } => {
                let steps = path.0.iter();
                let steps = steps.take_while(|step| **step != FieldStep::Each);
                Some(FieldPath(steps.cloned().collect()))
            }
            Action::Delete => None,
        };
        Ok(Self {
            action,
            text,
            shown,
        })
    }

    /// What it does to a record, whose text this is as it looks now. A record above
    /// [`TESTED_RECORD_MAX_BYTES`] would stay as it is, and of names that an object there has
    /// twice the value is the one that a [`PathStep::Key`] leads to. Waits for a place in
    /// memory when the record is long. Blocks.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`], [`Error::Changed`], [`Error::Read`].
    pub fn on(&self, record: &dyn ReadAt, cancel: &Cancel) -> Result<Tried, Error> {
        let Some(shown) = &self.shown else {
            let end = record.size().min(BEGINNING_BYTES);
            let beginning = read(record, Span::new(0, end), cancel)?;
            return Ok(Tried {
                before: Some(cut_bytes(beginning.trim_ascii()).into()),
                after: None,
            });
        };
        if record.size() > TESTED_RECORD_MAX_BYTES {
            let value = value_in_large(record, &shown.0, cancel)?;
            return Ok(Tried {
                before: value.clone(),
                after: value,
            });
        }
        // It is told that nobody else has so many long records in memory.
        let _held = in_room(cancel).hold_for(record.size())?;
        let text = read(record, Span::new(0, record.size()), cancel)?;
        let before = value_at(&text, shown, cancel)?;
        let after = match acted(&text, &self.action, &self.text, cancel)? {
            None => before.clone(),
            Some(splices) => value_at(&text_with(&text, &splices), shown, cancel)?,
        };
        Ok(Tried { before, after })
    }
}

/// The value at a path without `[]`, cut. Asked of [`act`]: where a change would put another
/// value, this one stands.
fn value_at(record: &[u8], path: &FieldPath, cancel: &Cancel) -> Result<Option<String>, Error> {
    // A value stays when the new one is the same. It is not both.
    for other in [b"0", b"1"] {
        let splices = act(record, path, Act::Set(other), cancel)?;
        if let Some(splice) = splices.first() {
            // An empty one adds a member that is not there.
            let is_there = !splice.span.is_empty();
            let text = || cut_bytes(&record[splice.span.range()]).into();
            return Ok(is_there.then(text));
        }
    }
    Ok(None)
}

/// The same in a record that is too large for memory.
fn value_in_large(
    record: &dyn ReadAt,
    path: &[FieldStep],
    cancel: &Cancel,
) -> Result<Option<String>, Error> {
    let whole = Span::new(0, record.size());
    let mut steps: Vec<PathStep> = Vec::with_capacity(path.len());
    let value_of = |steps: &[PathStep]| -> Result<Option<Span>, Error> {
        if steps.is_empty() {
            return Ok(Some(whole));
        }
        Ok(match find(record, steps, cancel)? {
            Search::Found(found) => Some(found.value),
            Search::Nothing | Search::Broken => None,
        })
    };
    for step in path {
        steps.push(match step {
            FieldStep::Key(name) => PathStep::Key(name.clone()),
            FieldStep::Position(position) => match u64::try_from(*position) {
                Ok(position) => PathStep::Position(position),
                Err(_) => {
                    let Some(array) = value_of(&steps)? else {
                        return Ok(None);
                    };
                    let items = count_items(record, array.start, cancel)?;
                    match items.checked_sub(position.unsigned_abs()) {
                        Some(position) => PathStep::Position(position),
                        None => return Ok(None),
                    }
                }
            },
            // The caller has cut the path before it.
            FieldStep::Each => return Err(Error::Fault),
        });
    }
    let Some(value) = value_of(&steps)? else {
        return Ok(None);
    };
    let end = value.end.min(value.start + BEGINNING_BYTES);
    let beginning = read(record, Span::new(value.start, end), cancel)?;
    Ok(Some(cut_bytes(beginning.trim_ascii()).into()))
}
