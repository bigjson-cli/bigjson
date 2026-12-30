//! The list of pending changes of a file (design spec, section 10, "The overlay" and "Undo
//! and redo"), and what it makes of the file.
//!
//! A step is made in two halves. [`Changes::prepare`] reads the file and can take long; it
//! changes nothing. [`Changes::apply`] takes the result in at once and cannot fail. Between
//! the two the caller lets no other step in.
//!
//! | Module | Does |
//! |---|---|
//! | `sorted` | A sorted set of which a step makes a new one |
//! | `join` | What is pending in the bytes of the file, and how an edit joins it |
//! | `read` | Finds values, names and neighbours in a text of any size |
//! | `single` | What one change of one record does |
//! | `steps` | The list, undo, redo, revert and discard |
//! | `laid` | The changes over one container, and what differs between two moments |
//! | `bulk` | Bulk changes, and which records each has in its set |
//! | `settle` | What bulk changes make of a part of the file |
//! | `rests` | Which changes have lost what they change |
//! | `edits` | All changes in the order of the file, for the writer |
//! | `paths` | The ways to containers before and after a save |
//! | `trial` | What a bulk change would do, for whoever is about to make one |

use std::collections::HashSet;
use std::num::NonZeroUsize;
use std::sync::Arc;

use bigjson_text::{Text, editing};

use crate::cancel::Cancel;
use crate::container::Container;
use crate::error::Error;
use crate::kind::FileKind;
use crate::overlay::{Differs, Edits, Frozen, Laid};
use crate::path::{ContainerPath, FieldPath, PathStep};
use crate::record::RecordId;
use crate::scan::JsonError;

mod bulk;
mod edits;
mod join;
mod laid;
mod paths;
mod read;
mod rests;
mod settle;
mod single;
mod sorted;
mod steps;
mod trial;

pub use trial::{Trial, Tried};

use join::State;
use laid::{Between, Over};
use single::{Change, Does};
use steps::{Moment, Ready, Steps};

/// What the system takes for each piece of memory beside its bytes, about: the count of an
/// `Arc`, or the head of the piece, and what is lost at its end.
const ALLOCATED_BYTES: usize = 24;

/// A container and the way to it.
#[derive(Clone)]
pub struct Place {
    /// With the names and positions of the file on the disk.
    pub path: ContainerPath,
    /// It stays open as long as a change needs it.
    pub container: Arc<dyn Container>,
}

/// What a bulk change does to each record of its frozen set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// See [`Act::Set`](super::text::Act::Set). The text is JSON.
    Set {
        /// Which value.
        path: FieldPath,
        /// The new one.
        text: String,
    },
    /// See [`Act::Remove`](super::text::Act::Remove).
    Remove {
        /// Which member.
        path: FieldPath,
    },
    /// See [`Act::Rename`](super::text::Act::Rename).
    Rename {
        /// Which member.
        path: FieldPath,
        /// Its new name.
        to: String,
    },
    /// Marks the record deleted.
    Delete,
}

/// A change to make.
#[derive(Clone)]
pub enum NewChange {
    /// Puts JSON in the place of the value that `path` leads to.
    Set {
        /// The way in the record as it looks now. Never empty.
        path: Vec<PathStep>,
        /// JSON.
        text: String,
    },
    /// Gives a member another name. An empty `path`: the record itself, in an object, and never
    /// another one with the same name.
    Rename {
        /// The way in the record as it looks now.
        path: Vec<PathStep>,
        /// The new name, unescaped.
        to: String,
        /// Which of the members with this name, from 1 in the order of the text. `None`: all of
        /// them.
        nth: Option<u64>,
    },
    /// New text for the whole record.
    Replace {
        /// JSON.
        text: String,
    },
    /// A new record after the one that is named.
    Insert {
        /// JSON.
        text: String,
    },
    /// A copy of the record after it.
    Duplicate,
    /// Marks the record deleted.
    Delete,
}

/// A step to make.
#[derive(Clone)]
pub enum Step {
    /// A change of one record.
    Add {
        /// The container on the screen.
        at: Place,
        /// Which record. `None` only for [`NewChange::Insert`]: at the start.
        record: Option<RecordId>,
        /// What to do.
        change: NewChange,
    },
    /// A change of all records in a set.
    Bulk {
        /// The container of the set.
        at: Place,
        /// Which records.
        set: Frozen,
        /// What to do.
        action: Action,
        /// Says which records these are, for the list. The caller knows what it means.
        label: Arc<str>,
    },
    /// Takes back the last step.
    Undo,
    /// The same, unless the last step is not the one that made the change with this number.
    UndoOf(u64),
    /// Does it again.
    Redo,
    /// Drops the change with this number, and what was made of a record that it inserted.
    Revert(u64),
    /// Drops all changes.
    Discard,
}

/// Why a change cannot be made. The text of each is a sentence for the user.
#[derive(Debug, thiserror::Error)]
#[error("{}", self.text())]
pub enum Refused {
    /// The file cannot be read, or the record, value or list is not there.
    File(#[from] Error),
    /// The new text is not JSON.
    NotJson(JsonError),
    /// The object has this key.
    NameTaken,
    /// The record is marked deleted.
    IsDeleted,
    /// The record is no valid JSON, so there is no value in it to change.
    IsBroken,
    /// Insert and duplicate in an object.
    IsObject,
    /// Insert and duplicate in a document that is one single value.
    IsOneValue,
    /// The change of this number is not pending.
    NoSuchChange,
    /// One more than [`BULK_CHANGES_MAX`](crate::limits::BULK_CHANGES_MAX): each read of a
    /// record goes through all of them.
    TooManyBulk,
    /// More than [`PENDING_CHANGES_MAX`](crate::limits::PENDING_CHANGES_MAX), or they take
    /// more than the caller allows.
    NoRoom,
}

impl Refused {
    /// The sentence for the user, from the catalogue.
    #[must_use]
    pub fn text(&self) -> Text {
        match self {
            Self::File(error) => error.text(),
            Self::NotJson(error) => editing::not_json(&error.fault.text()),
            Self::NameTaken => editing::NAME_TAKEN.clone(),
            Self::IsDeleted => editing::IS_DELETED.clone(),
            Self::IsBroken => editing::IS_BROKEN.clone(),
            Self::IsObject => editing::IS_OBJECT.clone(),
            Self::IsOneValue => editing::IS_ONE_VALUE.clone(),
            Self::NoSuchChange => editing::NO_SUCH_CHANGE.clone(),
            Self::TooManyBulk => editing::TOO_MANY_BULK.clone(),
            Self::NoRoom => editing::NO_ROOM.clone(),
        }
    }
}

/// A step that is ready.
pub struct Prepared(Ready);

impl Prepared {
    /// The bytes that all changes of the file take after it, those for undo and redo
    /// included.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.0.applied.bytes
    }
}

/// What a step has done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    /// The number of the new change.
    pub seq: Option<u64>,
    /// The new record.
    pub id: Option<RecordId>,
    /// `false`: nothing was there to undo, to redo or to discard, or only the spacing would
    /// have changed.
    pub is_changed: bool,
    /// A bulk change came or went.
    pub is_bulk: bool,
    /// See [`Prepared::bytes`].
    pub bytes: u64,
}

/// The pending changes of a file.
pub struct Changes {
    steps: Steps,
}

impl Changes {
    /// None yet. `file` is the container of the file itself.
    #[must_use]
    pub fn new(file: Arc<dyn Container>, kind: FileKind) -> Self {
        Self {
            steps: Steps::new(file, kind),
        }
    }

    /// The changes as they are now, for whoever looks at them while others make more. It has no
    /// steps to undo or redo. The changes themselves are shared, so it costs little.
    #[must_use]
    pub fn copy(&self) -> Self {
        Self {
            steps: self.steps.copy(),
        }
    }

    /// What they make of the file now.
    #[must_use]
    pub fn overlay(&self) -> Arc<Overlay> {
        Arc::clone(self.steps.overlay())
    }

    /// Finds out what a step does. Blocks.
    ///
    /// # Errors
    ///
    /// See [`Refused`]. Nothing has changed then.
    pub fn prepare(&self, step: Step, cancel: &Cancel) -> Result<Prepared, Refused> {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled.into());
        }
        let steps = &self.steps;
        let ready = match step {
            Step::Add { at, record, change } => steps.add(&at, record, &change, cancel),
            Step::Bulk {
                at,
                set,
                action,
                label,
            } => steps.add_bulk(&at, set, action, label, cancel),
            Step::Undo => steps.undo(cancel),
            Step::UndoOf(seq) => steps.undo_of(seq, cancel),
            Step::Redo => steps.redo(cancel),
            Step::Revert(seq) => steps.revert(seq, cancel),
            Step::Discard => Ok(steps.discard()),
        };
        ready.map(Prepared)
    }

    /// Takes in a step that was prepared since the last one. An older one does nothing.
    pub fn apply(&mut self, prepared: Prepared) -> Applied {
        self.steps.apply(prepared.0)
    }

    /// The changes, the oldest first.
    pub fn list(&self) -> impl DoubleEndedIterator<Item = Entry<'_>> {
        self.steps.list().iter().map(|change| Entry::of(change))
    }

    /// The numbers of those of some changes that rest: the value or the record that each belongs
    /// to is not there now, because an earlier change was taken back or a later one has taken it
    /// away. Of a bulk change: its container, or all records of its set. [`Overlay::edits`]
    /// leaves them out. One of which the file does not tell it, because it cannot be read, is not
    /// among them. Blocks.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`].
    pub fn resting(&self, seqs: &[u64], cancel: &Cancel) -> Result<HashSet<u64>, Error> {
        self.steps.resting(seqs, cancel)
    }

    /// How many there are.
    #[must_use]
    pub fn count(&self) -> usize {
        self.steps.list().len()
    }

    /// Whether there is a step to undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        self.steps.can_undo()
    }

    /// Whether there is a step to do again.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        self.steps.can_redo()
    }
}

/// A change in the list.
#[derive(Clone, Debug)]
pub struct Entry<'a> {
    /// Its number, which no other change of the file ever had.
    pub seq: u64,
    /// The container in which it was made.
    pub container: &'a ContainerPath,
    /// The record. For a new one its own id. `None` for a bulk change.
    pub record: Option<RecordId>,
    /// Its number when the change was made, or that of the record which it follows.
    pub number: Option<u64>,
    /// What it does.
    pub what: What<'a>,
    /// All of the text of which `what` has the beginning in `after`: JSON as it is put in, or
    /// the new name. Empty for a change without one. The text before the change is not kept.
    pub text: &'a [u8],
}

/// See [`Entry`]. The texts are cut after
/// [`CHANGE_TEXT_MAX_CHARS`](crate::limits::CHANGE_TEXT_MAX_CHARS) and then end with `…`.
#[derive(Clone, Debug)]
pub enum What<'a> {
    /// A value.
    Set {
        /// The way to it.
        path: &'a [PathStep],
        /// JSON.
        before: &'a str,
        /// JSON.
        after: &'a str,
    },
    /// A key. An empty path: the record itself.
    Rename {
        /// The way to it, with the old name.
        path: &'a [PathStep],
        /// Unescaped.
        before: &'a str,
        /// Unescaped.
        after: &'a str,
    },
    /// The whole record.
    Replace {
        /// Its text.
        before: &'a str,
        /// Its new one.
        after: &'a str,
    },
    /// A new record.
    Insert {
        /// Its text.
        after: &'a str,
        /// It was made as a copy.
        is_copy: bool,
    },
    /// Marked deleted.
    Delete,
    /// A bulk change.
    Bulk {
        /// What it does.
        action: &'a Action,
        /// As it was given.
        label: &'a str,
        /// The size of its set.
        count: u64,
    },
}

impl<'a> Entry<'a> {
    fn of(change: &'a Change) -> Self {
        let (before, after) = (&*change.before, &*change.after);
        Self {
            seq: change.seq,
            container: &change.at.path,
            record: change.record,
            number: change.number,
            what: match &change.does {
                Does::Set { path, .. } => What::Set {
                    path,
                    before,
                    after,
                },
                Does::Rename { path, .. } => What::Rename {
                    path,
                    before,
                    after,
                },
                Does::Replace { .. } => What::Replace { before, after },
                Does::Insert { is_copy, .. } => What::Insert {
                    after,
                    is_copy: *is_copy,
                },
                Does::Delete { .. } => What::Delete,
                Does::Bulk(bulk) => What::Bulk {
                    action: &bulk.action,
                    label: &bulk.label,
                    count: bulk.set.count,
                },
            },
            text: match &change.does {
                Does::Set { text, .. } | Does::Replace { text } | Does::Insert { text, .. } => text,
                Does::Rename { to, .. } => to.as_bytes(),
                Does::Delete { .. } | Does::Bulk(_) => &[],
            },
        }
    }
}

/// What the pending changes make of a file at one moment. It never changes.
pub struct Overlay {
    state: State,
    moment: Arc<Moment>,
    /// The container of the file itself.
    file: Arc<dyn Container>,
    kind: FileKind,
}

impl Overlay {
    /// As they lie over one container of the file. When the container is in a record that is
    /// marked deleted, or in a value that was replaced, nothing is there any more: all of its
    /// records are deleted.
    #[must_use]
    pub fn over(self: &Arc<Self>, place: &Place) -> Arc<dyn Laid> {
        Arc::new(Over::new(self.state.clone(), place))
    }

    /// What differs between this moment and an earlier one of the same file. Costs what was
    /// changed between them.
    #[must_use]
    pub fn differs_from(self: &Arc<Self>, before: &Arc<Self>, place: &Place) -> Arc<dyn Differs> {
        Arc::new(Between::of(place, before, self))
    }

    /// The records of an open container that differ between two moments of one file. `None`
    /// when there are more than `most`, and when the container came or went.
    ///
    /// # Errors
    ///
    /// Those of [`Laid::marks`].
    pub fn touched_since(
        &self,
        before: &Self,
        place: &Place,
        most: usize,
        cancel: &Cancel,
    ) -> Result<Option<Vec<RecordId>>, Error> {
        Between::of(place, before, self).records(most, cancel)
    }

    /// The file for the writer. Bulk changes are made on so many threads ahead of it.
    #[must_use]
    pub fn edits(self: &Arc<Self>, threads: NonZeroUsize) -> Box<dyn Edits> {
        edits::edits(self, threads)
    }

    /// About how many bytes the file will have. Exact without bulk changes.
    #[must_use]
    pub fn size_after(&self, size: u64) -> u64 {
        edits::size_after(self, size)
    }

    /// Whether they need the last record of the file as it is: it, or the place behind it,
    /// is touched, and no line end follows it. When such a file grows, they do not fit it any
    /// more. Behind a line end new records come without changing one that is there.
    #[must_use]
    pub fn needs_last_record(&self) -> bool {
        self.state.has_tail()
    }

    /// The way to a container after the changes are in the file. `first` is the new place
    /// of the record in which `path` begins. `None` when it is gone.
    ///
    /// # Errors
    ///
    /// Those of [`Laid::marks`].
    pub fn path_after(
        &self,
        path: &ContainerPath,
        first: Option<u64>,
        cancel: &Cancel,
    ) -> Result<Option<ContainerPath>, Error> {
        paths::path_after(self, path, first, cancel)
    }

    /// The other way round, before Save: the way in the file on the disk to a value that is
    /// shown in a record. `None` when it is not in the file.
    ///
    /// # Errors
    ///
    /// Those of [`Laid::marks`], and [`Error::BadId`].
    pub fn path_in_file(
        &self,
        at: &Place,
        record: RecordId,
        steps: &[PathStep],
        cancel: &Cancel,
    ) -> Result<Option<ContainerPath>, Error> {
        paths::path_in_file(self, at, record, steps, cancel)
    }
}
