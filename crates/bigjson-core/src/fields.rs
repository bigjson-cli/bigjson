//! The indexes on fields of one container, kept in the folder of its file (design
//! spec, section 8a). So far there are none, and none can be built.

use std::sync::Arc;
use std::time::SystemTime;

use crate::cancel::Cancel;
use crate::cond::Condition;
use crate::container::{Chunk, Container};
use crate::error::Error;
use crate::pass::{Answered, RecordTest};
use crate::path::{ContainerPath, FieldPath};
use crate::saved::IndexFolder;

/// The field that is indexed when the user asks for this one: the names at its
/// start. `items[].price` gives `items`. `None` when it starts with no name, or has
/// more than 64 steps or 4 KiB of names.
#[must_use]
pub fn indexed_field(_field: &FieldPath) -> Option<FieldPath> {
    None
}

/// The room that all field indexes of the user may take together.
pub struct Room {
    used: u64,
}

impl Room {
    /// `used` is what lies on the disk already.
    #[must_use]
    pub fn new(_max: u64, used: u64) -> Arc<Self> {
        Arc::new(Self { used })
    }

    /// What they take now, in bytes.
    #[must_use]
    pub fn used(&self) -> u64 {
        self.used
    }
}

/// The indexes on fields of one container.
pub struct FieldIndexes {
    _fields: (),
}

/// One of them, as it is now.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldIndex {
    /// The path from a record to the field.
    pub field: FieldPath,
    /// On the disk.
    pub bytes: u64,
    /// The chunks that it holds, of those that can be held.
    pub chunks: u64,
    /// When it was complete the last time.
    pub built: Option<SystemTime>,
}

impl FieldIndexes {
    /// Opens what is in the folder: the pieces that `folder` believes. What is damaged,
    /// not sealed for this place or of another format is deleted, and is not in
    /// [`list`](Self::list).
    #[must_use]
    pub fn open(_folder: &IndexFolder, _container: &ContainerPath, _room: &Arc<Room>) -> Arc<Self> {
        Arc::new(Self { _fields: () })
    }

    /// All of them.
    #[must_use]
    pub fn list(&self) -> Vec<FieldIndex> {
        Vec::new()
    }

    /// The test that makes these indexes, for
    /// [`Passes::open`](crate::pass::Passes::open): it reads each chunk once for all of
    /// them and matches nothing. A chunk that they hold already is not read again. A
    /// field that is new gets its files here.
    ///
    /// # Errors
    ///
    /// [`Error::Write`], [`Error::NoSpace`]. So far always [`Error::Fault`].
    pub fn build(self: &Arc<Self>, _fields: &[FieldPath]) -> Result<Arc<dyn RecordTest>, Error> {
        Err(Error::Fault)
    }

    /// Writes the lists of chunks, so that the next [`open`](Self::open) need not
    /// search for them. After a build, after growth, and when the file is closed.
    ///
    /// # Errors
    ///
    /// [`Error::Write`], [`Error::NoSpace`].
    pub fn save(&self) -> Result<(), Error> {
        Ok(())
    }

    /// Deletes the index of a field. Readers that use it go on without it.
    ///
    /// # Errors
    ///
    /// [`Error::Write`].
    pub fn remove(&self, _field: &FieldPath) -> Result<(), Error> {
        Ok(())
    }

    /// `None` when no index here helps this condition.
    #[must_use]
    pub fn reader(self: &Arc<Self>, _condition: &Condition) -> Option<FieldReader> {
        None
    }
}

/// Answers one condition from the indexes.
pub struct FieldReader {
    _indexes: (),
}

impl FieldReader {
    /// For [`RecordTest::whole_chunk`]. `None` when the chunk is not in the indexes, or
    /// what is there is damaged. It never gives an error for the index files: they
    /// only save time.
    ///
    /// # Errors
    ///
    /// Those of [`RecordTest::whole_chunk`] that are not about the index files:
    /// [`Error::Cancelled`] soon after `cancel` is set, and those of `container`.
    pub fn answer(
        &self,
        _condition: &Condition,
        _container: &dyn Container,
        _chunk: &Chunk,
        _cancel: &Cancel,
    ) -> Result<Option<Answered>, Error> {
        Ok(None)
    }
}
