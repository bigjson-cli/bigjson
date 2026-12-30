//! The indexes on fields of one container, kept in the folder of its file (design
//! spec, section 8a).
//!
//! ```text
//! <folder of a file>/<16 hex of the container>/
//!   records.data   records.list      what the records of each chunk are
//!   <8 hex>.data   <8 hex>.list      the values of one field
//! ```
//!
//! A data file has a head and then pieces, one for each chunk that was done, in the
//! order in which they were done. Each piece has its own seal and says about which
//! bytes of the file it speaks and which run wrote it. The list only saves the search
//! for the pieces. So whatever is half written, damaged, old or made by somebody else
//! is noticed for itself, and the pass reads that chunk.
//!
//! What a caller does:
//!
//! - It saves the state of the file with
//!   [`IndexFolder::set_identity`](crate::saved::IndexFolder::set_identity), or lets
//!   [`Lines`](crate::jsonl::Lines) do it, before it builds.
//! - It opens a pass with [`FieldIndexes::build`], under a name that no filter has, and
//!   calls [`FieldIndexes::save`] when that is done.
//! - For a filter it asks [`FieldIndexes::reader`] once, and [`FieldReader::answer`] in
//!   [`RecordTest::whole_chunk`]. Threads that do so have a stack of
//!   [`STACK_BYTES`](crate::cond::STACK_BYTES).
//! - What was built after the file has grown counts as soon as the grown state is
//!   saved, and not before.

mod build;
mod format;
mod part;
#[cfg(test)]
mod property_tests;
mod reader;
mod room;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Condvar, Mutex};
use std::time::SystemTime;

use bigjson_text::indexes;

use self::format::{NAMES_MAX, NAMES_MAX_BYTES, What, names};
use self::part::{Part, Place, Step, lock};
use crate::cond::{Condition, Plan, Reads};
use crate::error::Error;
use crate::pass::RecordTest;
use crate::path::{ContainerPath, FieldPath, FieldStep};
use crate::saved::IndexFolder;

/// The field that is indexed when the user asks for this one: the names at its
/// start. `items[].price` gives `items`. `None` when it starts with no name, or has
/// more than 64 steps or 4 KiB of names.
#[must_use]
pub fn indexed_field(field: &FieldPath) -> Option<FieldPath> {
    let is_name = |step: &&FieldStep| matches!(step, FieldStep::Key(_));
    let start: Vec<FieldStep> = field.0.iter().take_while(is_name).cloned().collect();
    let field = FieldPath(start);
    let bytes: usize = names(&field)?.iter().map(|name| name.len()).sum();
    let count = field.0.len();
    ((1..=NAMES_MAX).contains(&count) && bytes <= NAMES_MAX_BYTES).then_some(field)
}

/// The room that all field indexes of the user may take together.
pub struct Room {
    max: u64,
    used: AtomicU64,
}

/// The indexes on fields of one container.
///
/// There is one of them for a container, however many builds and filters use it: two
/// know nothing of each other and would write into the same files.
///
/// A pass that was dropped or has failed can still have a thread that writes one more
/// chunk. So a new one is opened for the same folder only when the old one is gone, or
/// after [`IndexFolder::clear`], which such a thread respects.
pub struct FieldIndexes {
    place: Place,
    parts: Mutex<Parts>,
    /// Held while a part is made or deleted. It is taken before `parts`.
    changing: Mutex<()>,
    /// What the builds work on: a file, and a chunk of it.
    taken: Mutex<HashSet<(String, u64)>>,
    /// Told when something is no longer taken.
    given_back: Condvar,
}

/// The files that are there.
#[derive(Default)]
struct Parts {
    records: Option<Arc<Part>>,
    fields: Vec<Arc<Part>>,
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
    /// The chunks that it had and lost since it was opened, to damage or because somebody
    /// deleted a file. The next build writes them again, and then they do not count here.
    pub lost: u64,
    /// When it was complete the last time.
    pub built: Option<SystemTime>,
}

impl FieldIndexes {
    /// Opens what is in the folder: the pieces that `folder` believes. What is damaged,
    /// not sealed for this place or of another format is deleted, and is not in
    /// [`list`](Self::list).
    ///
    /// What lies there already is in `room`, as [`Room::new`] says.
    ///
    /// The indexes do not know whether the file was read as lines or as a document: both
    /// have the path [`ContainerPath::File`], and a
    /// [`Container`](crate::container::Container) does not tell. So when the same file is
    /// read as the other kind now, the caller calls [`IndexFolder::clear`] first and opens
    /// what that gives. Else a filter can give wrong results.
    #[must_use]
    pub fn open(folder: &IndexFolder, container: &ContainerPath, room: &Arc<Room>) -> Arc<Self> {
        let place = Place::new(folder, container, room);
        let loaded = folder.while_current(|| Ok(place.load()));
        let mut parts = Parts::default();
        for part in loaded.ok().flatten().unwrap_or_default() {
            match part.what {
                What::Records => parts.records = Some(Arc::new(part)),
                What::Field(_) => parts.fields.push(Arc::new(part)),
            }
        }
        Arc::new(Self {
            place,
            parts: Mutex::new(parts),
            changing: Mutex::default(),
            taken: Mutex::default(),
            given_back: Condvar::new(),
        })
    }

    /// All of them, in the order of their names. Empty when the folder was cleared.
    ///
    /// `bytes` leaves out the part that serves all fields. `chunks` counts only what a
    /// filter can use now.
    #[must_use]
    pub fn list(&self) -> Vec<FieldIndex> {
        if self.forget_cleared() {
            return Vec::new();
        }
        let (records, fields) = {
            let parts = lock(&self.parts);
            (parts.records.clone(), parts.fields.clone())
        };
        let lost_records = records.as_ref().map(|records| records.lost());
        let lost_records = lost_records.unwrap_or_default();
        let records = records.map(|records| records.believed_pieces(&self.place));
        let records = records.unwrap_or_default();
        let index = |part: Arc<Part>| {
            let What::Field(field) = &part.what else {
                return None;
            };
            let pieces = part.believed_pieces(&self.place);
            let is_whole = |piece: &&format::Piece| {
                let other = records.get(&piece.chunk);
                other
                    .is_some_and(|other| (other.span, other.records) == (piece.span, piece.records))
            };
            let (bytes, built) = part.facts();
            Some(FieldIndex {
                field: field.clone(),
                bytes,
                chunks: pieces.values().filter(is_whole).count() as u64,
                lost: part.lost().union(&lost_records).count() as u64,
                built,
            })
        };
        let mut list: Vec<FieldIndex> = fields.into_iter().filter_map(index).collect();
        list.sort_by_cached_key(|index| index.field.to_string());
        list
    }

    /// The test that makes these indexes, for
    /// [`Passes::open`](crate::pass::Passes::open): it reads each chunk once for all of
    /// them and matches nothing. A chunk that they hold already is not read again. A
    /// field that is new gets its files here.
    ///
    /// Each field is one that [`indexed_field`] gives. The state of the file was saved
    /// in the folder before. After the folder was cleared, the test does nothing.
    ///
    /// The pass ends with [`Error::IndexRefused`] when there is no more room, and when
    /// an index turns out to be too large for what it saves: that one is then deleted,
    /// so it is no longer in [`list`](Self::list).
    ///
    /// # Errors
    ///
    /// [`Error::Write`], also when no state of the file is saved, and
    /// [`Error::NoSpace`]. [`Error::IndexRefused`] when there is no room, or for a path
    /// that is no field of this kind.
    pub fn build(self: &Arc<Self>, fields: &[FieldPath]) -> Result<Arc<dyn RecordTest>, Error> {
        if let Some(field) = fields
            .iter()
            .find(|field| indexed_field(field).as_ref() != Some(*field))
        {
            return Err(Error::IndexRefused {
                reason: indexes::not_a_field(field),
            });
        }
        if self.place.folder.identity().is_none() {
            // Says what is wrong, unless the folder was cleared.
            self.place.folder.stamp()?;
        }
        let _alone = lock(&self.changing);
        let made = self.place.folder.while_current(|| {
            let mut parts: Vec<Arc<Part>> = Vec::new();
            for field in fields {
                let part = self.part(What::Field(field.clone()))?;
                if parts.iter().all(|other| !Arc::ptr_eq(other, &part)) {
                    parts.push(part);
                }
            }
            let records = self.part(What::Records)?;
            Ok((records, parts))
        })?;
        let test = match made {
            Some((records, fields)) => build::Build::new(self, records, fields),
            None => build::Build::nothing(self),
        };
        Ok(Arc::new(test))
    }

    /// The part that is there, or a new one. Runs in `while_current`, with `changing`.
    fn part(&self, what: What) -> Result<Arc<Part>, Error> {
        let known: Vec<Arc<Part>> = {
            let parts = lock(&self.parts);
            parts.records.iter().chain(&parts.fields).cloned().collect()
        };
        if let Some(part) = known.iter().find(|part| part.what == what) {
            return Ok(Arc::clone(part));
        }
        let part = Part::create(&self.place, what, &known)?;
        let mut parts = lock(&self.parts);
        match &part.what {
            What::Records => parts.records = Some(Arc::clone(&part)),
            What::Field(_) => parts.fields.push(Arc::clone(&part)),
        }
        Ok(part)
    }

    /// Writes the lists of chunks, so that the next [`open`](Self::open) need not
    /// search for them. After a build, after growth, and when the file is closed.
    ///
    /// Nothing is lost without it, except [`FieldIndex::built`]. A list for which there
    /// is no room is left out.
    ///
    /// # Errors
    ///
    /// [`Error::Write`], [`Error::NoSpace`].
    pub fn save(&self) -> Result<(), Error> {
        let parts: Vec<Arc<Part>> = {
            let parts = lock(&self.parts);
            parts.records.iter().chain(&parts.fields).cloned().collect()
        };
        let mut result = Ok(());
        for part in parts {
            // Only a test does something here.
            let _ = self.place.step(Step::BeforeList, part.stem());
            let saved = self
                .place
                .folder
                .while_current(|| part.save(&self.place))
                .map(|_| ());
            // One that cannot be written does not keep the others back.
            result = result.and(saved);
        }
        result
    }

    /// Deletes the index of a field. Readers that use it go on without it, and builds
    /// leave it out.
    ///
    /// # Errors
    ///
    /// [`Error::Write`]. When the files of this field could not be deleted, its index is
    /// still in [`list`](Self::list), and the next call tries again. With the last field
    /// goes the part that serves all fields. When only that could not be deleted, the
    /// index of the field is gone all the same, and the next build uses the rest.
    pub fn remove(&self, field: &FieldPath) -> Result<(), Error> {
        let is_field = |part: &Arc<Part>| matches!(&part.what, What::Field(own) if own == field);
        self.remove_part(|parts| parts.fields.iter().find(|part| is_field(part)).cloned())
    }

    fn remove_part(&self, find: impl Fn(&Parts) -> Option<Arc<Part>>) -> Result<(), Error> {
        let _alone = lock(&self.changing);
        let Some(part) = find(&lock(&self.parts)) else {
            return Ok(());
        };
        let done = self.place.folder.while_current(|| {
            part.delete(&self.place)?;
            let records = {
                let mut parts = lock(&self.parts);
                parts.fields.retain(|other| !Arc::ptr_eq(other, &part));
                // They serve nobody any more.
                let is_last = parts.fields.is_empty();
                parts.records.take_if(|_| is_last)
            };
            if let Some(records) = records {
                if let Err(error) = records.delete(&self.place) {
                    lock(&self.parts).records = Some(records);
                    return Err(error);
                }
                self.place.leave();
            }
            Ok(())
        })?;
        if done.is_none() {
            self.forget_cleared();
        }
        Ok(())
    }

    /// `None` when no index here helps this condition. One that is still being built
    /// helps with the chunks that it has, and with those that come.
    #[must_use]
    pub fn reader(self: &Arc<Self>, condition: &Condition) -> Option<FieldReader> {
        let parts = lock(&self.parts).fields.clone();
        let field = |part: &Arc<Part>| match &part.what {
            What::Field(field) => field.clone(),
            What::Records => FieldPath::default(),
        };
        let fields: Vec<FieldPath> = parts.iter().map(field).collect();
        Some(FieldReader {
            plan: condition.plan(&fields)?,
            reads: condition.reads().clone(),
            indexes: Arc::clone(self),
            parts,
        })
    }

    /// Whether the folder was cleared. Then the files are gone, and their room is free.
    fn forget_cleared(&self) -> bool {
        let is_cleared = self.place.is_cleared();
        if is_cleared {
            let parts = std::mem::take(&mut *lock(&self.parts));
            for part in parts.records.iter().chain(&parts.fields) {
                part.forget(&self.place);
            }
        }
        is_cleared
    }
}

impl Drop for FieldIndexes {
    fn drop(&mut self) {
        self.forget_cleared();
    }
}

/// Answers one condition from the indexes.
///
/// It keeps nothing between two chunks but which fields help. It sees what is built
/// after it was made, but no field that is new.
pub struct FieldReader {
    indexes: Arc<FieldIndexes>,
    /// Those that the plan was made for, in this order.
    parts: Vec<Arc<Part>>,
    plan: Plan,
    /// What the condition of the plan looks at.
    reads: Reads,
}
