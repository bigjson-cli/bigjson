//! The list of pending changes of a file (design spec, section 10, "The overlay" and "Undo
//! and redo"), and what it makes of the file.
//!
//! A step is made in two halves. [`Changes::prepare`] reads the file and can take long; it
//! changes nothing. [`Changes::apply`] takes the result in at once and cannot fail. Between
//! the two the caller lets no other step in.

use std::num::NonZeroUsize;
use std::sync::Arc;

use bigjson_text::{Text, editing};

use crate::cancel::Cancel;
use crate::container::{Chunk, Container};
use crate::error::Error;
use crate::kind::FileKind;
use crate::overlay::{Differs, Edit, Edits, Frozen, Laid, Untouched};
use crate::path::{ContainerPath, FieldPath, PathStep};
use crate::record::RecordId;
use crate::scan::JsonError;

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
    /// Gives a member another name. An empty `path`: the record itself, in an object.
    Rename {
        /// The way in the record as it looks now.
        path: Vec<PathStep>,
        /// The new name, unescaped.
        to: String,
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
pub struct Prepared {
    overlay: Arc<Overlay>,
    applied: Applied,
}

impl Prepared {
    /// The bytes that all changes of the file take after it, those for undo and redo
    /// included.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.applied.bytes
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
    overlay: Arc<Overlay>,
}

impl Changes {
    /// None yet. `file` is the container of the file itself.
    #[must_use]
    pub fn new(_file: Arc<dyn Container>, _kind: FileKind) -> Self {
        Self {
            overlay: Arc::new(Overlay {}),
        }
    }

    /// What they make of the file now.
    #[must_use]
    pub fn overlay(&self) -> Arc<Overlay> {
        Arc::clone(&self.overlay)
    }

    /// Finds out what a step does. Blocks.
    ///
    /// # Errors
    ///
    /// See [`Refused`]. Nothing has changed then.
    pub fn prepare(&self, _step: Step, _cancel: &Cancel) -> Result<Prepared, Refused> {
        Err(Error::Fault.into())
    }

    /// Takes in a step that was prepared since the last one.
    pub fn apply(&mut self, prepared: Prepared) -> Applied {
        self.overlay = prepared.overlay;
        prepared.applied
    }

    /// The changes, the oldest first.
    pub fn list(&self) -> impl DoubleEndedIterator<Item = Entry<'_>> {
        std::iter::empty()
    }

    /// How many there are.
    #[must_use]
    pub fn count(&self) -> usize {
        0
    }

    /// Whether there is a step to undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        false
    }

    /// Whether there is a step to do again.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        false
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

/// What the pending changes make of a file at one moment. It never changes.
pub struct Overlay {}

impl Overlay {
    /// As they lie over one container of the file.
    #[must_use]
    pub fn over(self: &Arc<Self>, _place: &Place) -> Arc<dyn Laid> {
        Arc::new(Untouched)
    }

    /// What differs between this moment and an earlier one of the same file. Costs what was
    /// changed between them.
    #[must_use]
    pub fn differs_from(self: &Arc<Self>, _before: &Arc<Self>, _place: &Place) -> Arc<dyn Differs> {
        Arc::new(NothingDiffers)
    }

    /// The records of an open container that differ between two moments of one file. `None`
    /// when there are more than `most`.
    ///
    /// # Errors
    ///
    /// Those of [`Laid::marks`].
    pub fn touched_since(
        &self,
        _before: &Self,
        _place: &Place,
        _most: usize,
        _cancel: &Cancel,
    ) -> Result<Option<Vec<RecordId>>, Error> {
        Ok(None)
    }

    /// The file for the writer. Bulk changes are made on so many threads ahead of it.
    #[must_use]
    pub fn edits(self: &Arc<Self>, _threads: NonZeroUsize) -> Box<dyn Edits> {
        Box::new(NoEdits)
    }

    /// About how many bytes the file will have. Exact without bulk changes.
    #[must_use]
    pub fn size_after(&self, size: u64) -> u64 {
        size
    }

    /// Whether they need the last record of the file as it is: it, or the place behind it,
    /// is touched. When such a file has no last line end and grows, they do not fit it any
    /// more.
    #[must_use]
    pub fn needs_last_record(&self) -> bool {
        false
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
        _first: Option<u64>,
        _cancel: &Cancel,
    ) -> Result<Option<ContainerPath>, Error> {
        Ok(Some(path.clone()))
    }

    /// The other way round, before Save: the way in the file on the disk to a value that is
    /// shown in a record. `None` when it is not in the file.
    ///
    /// # Errors
    ///
    /// Those of [`Laid::marks`], and [`Error::BadId`].
    pub fn path_in_file(
        &self,
        _at: &Place,
        _record: RecordId,
        _steps: &[PathStep],
        _cancel: &Cancel,
    ) -> Result<Option<ContainerPath>, Error> {
        Ok(None)
    }
}

struct NothingDiffers;

impl Differs for NothingDiffers {
    fn in_chunk(&self, _chunk: &Chunk, _cancel: &Cancel) -> Result<Option<Arc<Vec<u64>>>, Error> {
        Ok(None)
    }
}

struct NoEdits;

impl Edits for NoEdits {
    fn next(&mut self, _cancel: &Cancel) -> Result<Option<Edit>, Error> {
        Ok(None)
    }
}
