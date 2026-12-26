//! Save and Save as: a new copy of the file with its changes beside it, which then takes
//! its name (design spec, section 11, "Order of steps").
//!
//! The file of the user is only ever read. The one call that changes what its name leads to
//! is the rename, and before that the new file is complete, on the disk, and open for
//! reading.

use std::io;
use std::path::Path;

use crate::cancel::Cancel;
use crate::error::Error;
use crate::jsonl::Counted;
use crate::kind::FileKind;
use crate::overlay::Edits;
use crate::record::RecordId;
use crate::source::SourceFile;

/// The steps of a save, in their order. Each is told **before** it is done, so that whoever
/// ends the program there sees what every earlier step has left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SaveStep {
    /// The identity of the file is compared with the known one.
    Compare,
    /// Links, rights and the kind of the target are looked at.
    Allow,
    /// What a crash has left of an earlier save of this file is deleted.
    Clear,
    /// The free space is asked for.
    Room,
    /// The temporary file is made.
    Create,
    /// So many bytes of it are written, and more follow.
    Write(u64),
    /// It is flushed to the disk.
    Sync,
    /// It is opened for reading and its identity is taken.
    Reopen,
    /// The identity of the old file is compared again. When it has grown meanwhile, all that
    /// was copied is read once more and compared.
    CompareAgain,
    /// `last_moment` has returned, and the old file is looked at once more. What has come
    /// until this look is copied after it.
    LastLook,
    /// It gets the name.
    Rename,
    /// The entry in the folder is flushed. An error here is no failure of the save.
    SyncFolder,
    /// The old handle is asked whether somebody has written to it since the last look.
    /// An error here is no failure of the save.
    LookBack,
}

impl SaveStep {
    /// One of each, for tests that go through all.
    pub const ALL: [Self; 13] = [
        Self::Compare,
        Self::Allow,
        Self::Clear,
        Self::Room,
        Self::Create,
        Self::Write(0),
        Self::Sync,
        Self::Reopen,
        Self::CompareAgain,
        Self::LastLook,
        Self::Rename,
        Self::SyncFolder,
        Self::LookBack,
    ];
}

/// Sees each step before it is done, and can let it fail. The program has [`Unwatched`];
/// a test makes errors, changes the file, waits, or ends the process here.
pub trait SaveWatch: Send + Sync {
    /// An error counts as one of the system in this step.
    ///
    /// # Errors
    ///
    /// What the test wants to happen.
    fn before(&self, step: SaveStep) -> io::Result<()>;

    /// The free space, when a test decides it.
    fn free_space(&self) -> Option<u64> {
        None
    }
}

/// Nobody looks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unwatched;

impl SaveWatch for Unwatched {
    fn before(&self, _step: SaveStep) -> io::Result<()> {
        Ok(())
    }
}

/// What is written.
pub struct NewContent<'a> {
    /// The file as it was opened. All bytes come from this handle.
    pub source: &'a SourceFile,
    /// Decides whether lines are counted.
    pub kind: FileKind,
    /// Its changes.
    pub edits: Box<dyn Edits + 'a>,
    /// About how many bytes will be written.
    pub size: u64,
    /// Lines that another program has appended are written, too, also those that come while
    /// the file is written. Without it, and for a document, growth is [`Error::Changed`].
    pub may_grow: bool,
    /// Offsets in the old file, going up: the caller wants to know where these bytes are in
    /// the new one.
    pub wanted: &'a [u64],
}

/// How it is done.
pub struct SaveHow<'a> {
    /// Told how many bytes are written, and about how many there will be.
    pub progress: &'a mut dyn FnMut(u64, u64),
    /// Called once, after all that takes long: the last moment to refuse. From then on
    /// `cancel` is not looked at. It can wait for locks and hold them until the save returns;
    /// so the old file is looked at once more after it.
    pub last_moment: &'a mut dyn FnMut() -> Result<(), Error>,
    /// See [`SaveWatch`].
    pub watch: &'a dyn SaveWatch,
    /// Accepted until `last_moment` has returned.
    pub cancel: &'a Cancel,
}

/// The new file, which has its name now.
pub struct Written {
    /// Open, with its identity.
    pub source: SourceFile,
    /// For each of `wanted`: its new place. `None`: the byte is gone.
    pub places: Vec<Option<u64>>,
    /// Where each inserted record is now.
    pub records: Vec<(RecordId, u64)>,
    /// The index of its lines. `None` for a document.
    pub lines: Option<Counted>,
    /// How the old file was at the last look before the rename.
    pub last_look: LastLook,
    /// Somebody has written to the old file since then. Those bytes are not in the new one.
    pub is_late: bool,
}

/// The size and time of an open file at one moment. Not when its entry was changed: the
/// rename does that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LastLook {
    /// In bytes, as the system says it now and not as it was opened.
    pub size: u64,
    /// The modification time.
    pub modified: std::time::SystemTime,
}

impl LastLook {
    /// Looks now.
    ///
    /// # Errors
    ///
    /// [`Error::Read`].
    pub fn at(source: &SourceFile) -> Result<Self, Error> {
        let facts = source.facts()?;
        Ok(Self {
            size: facts.size,
            modified: facts.modified,
        })
    }
}

/// Writes the file with its changes into its own place. `path` is canonical: links in it
/// were followed. After an error the file is as before, and so is its folder.
///
/// # Errors
///
/// [`Error::Changed`], [`Error::CannotReplace`], [`Error::TooLittleSpace`],
/// [`Error::NoSpace`], [`Error::Locked`], [`Error::Write`], [`Error::Read`],
/// [`Error::Cancelled`], and those of `last_moment`.
pub fn save(_path: &Path, _new: NewContent<'_>, _how: SaveHow<'_>) -> Result<Written, Error> {
    Err(Error::Fault)
}

/// Writes it to another path, which must not be that of the file. Only the bytes that the
/// open handle has are asked for, so it also works when the file is gone from its path or
/// has grown.
///
/// # Errors
///
/// As [`save`]; [`Error::Exists`] when there is something and `overwrite` is false.
pub fn save_as(
    _target: &Path,
    _overwrite: bool,
    _new: NewContent<'_>,
    _how: SaveHow<'_>,
) -> Result<Written, Error> {
    Err(Error::Fault)
}
