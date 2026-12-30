//! JSON values inside a file, of any size: the kind of a file, containers
//! inside a document or a record, and the text of records.
//!
//! A value here can be larger than memory. It is read in pieces.
//!
//! Design spec: section 5 ("Container path"), section 6 ("Encoding and kind",
//! "Single JSON document", "How much of a record is sent", "Broken records").

use std::path::Path;
use std::sync::Arc;

use crate::cancel::Cancel;
use crate::container::{Container, Direction, Place, Query, Record};
use crate::error::Error;
use crate::kind::{FileKind, ValueKind};
use crate::path::{ContainerPath, PathStep};
use crate::saved::IndexFolder;
use crate::scan::{OneLine, Validity};
use crate::source::{Identity, ReadAt};

mod chunks;
mod locate;
mod marks;
mod names;
mod pass;
mod saved;
mod show;
mod stream;
pub(crate) mod value;

use locate::Search;
use saved::SavedIn;
use value::{List, Registry, Shape};

pub(crate) use show::{Text, cut_name, draw_text, read_text, shown_name};

/// Decides how a file is read (design spec, section 6, "Encoding and kind",
/// steps 3 to 5). `start` is what
/// [`first_record_offset`](crate::source::first_record_offset) gives, `path` is
/// used for its extension only, and `wanted` is `--as` or the user's choice.
///
/// The first rule that fits decides:
///
/// 1. `wanted`, if given.
/// 2. No byte from `start` on: JSONL.
/// 3. The first line, without its line end, is one valid JSON value, and
///    something other than white space follows after the line end: JSONL. Only
///    the first [`KIND_PROBE_BYTES`](crate::limits::KIND_PROBE_BYTES) from
///    `start` on are read. When they hold no line end, or only white space after
///    it, this rule does not fit.
/// 4. The extension `.jsonl` or `.ndjson`, in any case: JSONL.
/// 5. Anything else: a document.
///
/// # Errors
///
/// [`Error::Changed`] and [`Error::Read`].
pub fn detect_kind(
    bytes: &dyn ReadAt,
    start: u64,
    path: &Path,
    wanted: Option<FileKind>,
) -> Result<FileKind, Error> {
    if let Some(kind) = wanted {
        return Ok(kind);
    }
    let named_jsonl = path.extension().is_some_and(|extension| {
        ["jsonl", "ndjson"]
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    });
    if start >= bytes.size() || named_jsonl || stream::starts_with_a_line(bytes, start)? {
        Ok(FileKind::Jsonl)
    } else {
        Ok(FileKind::Json)
    }
}

/// The containers inside the JSON values of one open file, of either kind. The
/// server keeps one for each open file; all tabs share it.
///
/// It keeps the index of a nested container that was found on the way (larger
/// than [`NESTED_INDEX_ABOVE_BYTES`](crate::limits::NESTED_INDEX_ABOVE_BYTES)),
/// so opening that one reads nothing again. It does not keep other containers
/// alive: a container closes when its last [`Arc`] is dropped. As long as it is
/// open, opening it again gives the same one.
pub struct Containers {
    registry: Arc<Registry>,
}

impl Default for Containers {
    fn default() -> Self {
        Self::new()
    }
}

impl Containers {
    /// For a file that was just opened.
    #[must_use]
    pub fn new() -> Self {
        Self {
            registry: Arc::default(),
        }
    }

    /// As [`new`](Self::new), and complete indexes of containers of
    /// [`SESSION_INDEX_MIN_FILE_BYTES`](crate::limits::SESSION_INDEX_MIN_FILE_BYTES) or
    /// more are kept in the folder. `identity` is that of the open file: indexes for
    /// another one are not used.
    ///
    /// A container with a saved index is done as soon as it is opened. One is saved
    /// when its index is complete, before [`index`](Container::index) returns. After a
    /// syntax error nothing is saved.
    ///
    /// The folder is not told the identity: that is up to the caller. Nothing here
    /// causes an error. A damaged index is deleted and built again.
    #[must_use]
    pub fn saved_in(folder: IndexFolder, identity: Identity) -> Self {
        let containers = Self::new();
        containers.keep_in(folder, identity);
        containers
    }

    /// The same for containers that are open already, as
    /// [`Lines::keep_in`](crate::jsonl::Lines::keep_in): those that are complete are
    /// saved before this returns.
    pub fn keep_in(&self, folder: IndexFolder, identity: Identity) {
        self.registry.keep_in(SavedIn::new(folder, identity));
    }

    /// The path of the container that is reached by these names from the root of a
    /// document: the member of the root with the first name, and so on. No names lead
    /// to the root itself. When a name occurs twice, [`PathStep::Key`] says which
    /// member counts.
    ///
    /// The index of `file` may still be incomplete. Then [`open`](Self::open) can
    /// refuse the path until the index has come so far.
    ///
    /// # Errors
    ///
    /// [`Error::ContainerGone`] when the names lead to nothing, or to no list or
    /// object, or when the root is not an object. [`Error::Cancelled`],
    /// [`Error::Changed`], [`Error::Read`]. It may read the file up to that member.
    pub fn find(
        &self,
        file: &dyn Container,
        names: &[String],
        cancel: &Cancel,
    ) -> Result<ContainerPath, Error> {
        names::find(&self.registry, file, names, cancel)
    }

    /// The other way round. `None` when a step of the path is a position, or when the
    /// file is no object. Also `None` when the record in the path is not there, or has
    /// a name that is not valid UTF-8 or longer than
    /// [`ONE_LINE_MAX_BYTES`](crate::limits::ONE_LINE_MAX_BYTES).
    ///
    /// Whether the other steps lead to something is not looked at.
    ///
    /// # Errors
    ///
    /// Those of [`find`](Self::find), except [`Error::ContainerGone`].
    pub fn names_of(
        &self,
        file: &dyn Container,
        path: &ContainerPath,
        cancel: &Cancel,
    ) -> Result<Option<Vec<String>>, Error> {
        names::names_of(file, path, cancel)
    }

    /// With small chunks and reads, so that few bytes cross many borders.
    #[cfg(test)]
    pub(crate) fn with_sizes(sizes: value::Sizes) -> Self {
        Self {
            registry: Arc::new(Registry::with_sizes(sizes)),
        }
    }

    /// The same, and all indexes of `min_bytes` or more are kept in the folder.
    #[cfg(test)]
    pub(crate) fn saved_with_sizes(
        sizes: value::Sizes,
        folder: IndexFolder,
        identity: Identity,
        min_bytes: u64,
    ) -> Self {
        let containers = Self::with_sizes(sizes);
        let mut place = SavedIn::new(folder, identity);
        place.min_bytes = min_bytes;
        containers.registry.keep_in(place);
        containers
    }

    /// The root value of a document, from offset `start` on, as a container.
    /// Nothing is indexed yet.
    ///
    /// Its records are the items of an array or the members of an object. Any
    /// other value is a list with that value as its only record. When there is
    /// no value, or none that starts like one, the container is a list without
    /// records, and its [`syntax_error`](Container::syntax_error) is known when
    /// [`index`](Container::index) has run. Text after the root value is a
    /// syntax error too, and all records stand before it.
    ///
    /// Bytes inside a string that are not UTF-8 are no syntax error: they break
    /// the record they are in, and the container goes on after it. Outside
    /// strings they are one.
    ///
    /// # Errors
    ///
    /// [`Error::Changed`] and [`Error::Read`].
    pub fn document(
        &self,
        bytes: Arc<dyn ReadAt>,
        start: u64,
    ) -> Result<Arc<dyn Container>, Error> {
        self.document_until(bytes, start, &Cancel::new())
    }

    /// As [`document`](Self::document), and the search for the first byte of the
    /// value can be stopped: a file can begin with any amount of white space.
    ///
    /// # Errors
    ///
    /// Those of [`document`](Self::document), and [`Error::Cancelled`] soon after
    /// `cancel` is set.
    pub fn document_until(
        &self,
        bytes: Arc<dyn ReadAt>,
        start: u64,
        cancel: &Cancel,
    ) -> Result<Arc<dyn Container>, Error> {
        let root = List::document(Arc::clone(&self.registry), bytes, start, cancel)?;
        Ok(Registry::root(&self.registry, root))
    }

    /// Opens the container at `path`: zoom. `file` is the container of the
    /// file itself, a [`Lines`](crate::jsonl::Lines) or the result of
    /// [`document`](Self::document).
    ///
    /// The caller then runs [`index`](Container::index) on it, as for a file.
    /// Its records have exact numbers, because it is indexed from its start. An
    /// empty array or object is a container without records.
    ///
    /// [`PathStep::Key`] says which member counts when a name occurs twice.
    ///
    /// # Errors
    ///
    /// [`Error::BadId`] when no record of `file` starts at the offset in `path`.
    /// In a document that is still being indexed this includes an offset that
    /// the index has not reached; the user cannot have seen that record.
    /// [`Error::ContainerGone`] when the steps lead to nothing or to a value
    /// that is neither an array nor an object, when the value cannot be read
    /// because the record is broken before it, and when `path` is
    /// [`ContainerPath::File`]. [`Error::Cancelled`], [`Error::Changed`] and
    /// [`Error::Read`] as in [`Container::records`].
    pub fn open(
        &self,
        file: &dyn Container,
        path: &ContainerPath,
        cancel: &Cancel,
    ) -> Result<Arc<dyn Container>, Error> {
        let ContainerPath::Inside { record, steps } = path else {
            return Err(Error::ContainerGone);
        };
        let query = Query {
            from: Place::Record(*record),
            direction: Direction::Forward,
            count: 1,
            inclusive: true,
        };
        let found = file.records(&query, cancel)?;
        let Some(record) = found.records.first() else {
            return Err(Error::BadId {
                place: record.to_string(),
            });
        };
        let bytes = file.bytes();
        let limit = record.text_end.unwrap_or_else(|| bytes.size());
        let spot = Search {
            bytes: &*bytes,
            limit,
            registry: Some(&self.registry),
            cancel,
        }
        .follow(record.text_start, steps)?
        .ok_or(Error::ContainerGone)?;
        self.open_spot(bytes, path, spot, limit)
    }

    /// Finds the container that these names lead to, as [`find`](Self::find) does, and opens
    /// it. The index of `file` is not needed for that. So this also opens one that breaks off
    /// with its document: such a document has no record there, and [`open`](Self::open)
    /// refuses the path when the index has come to that place.
    ///
    /// # Errors
    ///
    /// Those of [`find`](Self::find). [`Error::ContainerGone`] also without names.
    pub fn open_by_names(
        &self,
        file: &dyn Container,
        names: &[String],
        cancel: &Cancel,
    ) -> Result<(ContainerPath, Arc<dyn Container>), Error> {
        let (path, spot) = names::find_spot(&self.registry, file, names, cancel)?;
        let bytes = file.bytes();
        let limit = bytes.size();
        let container = self.open_spot(bytes, &path, spot, limit)?;
        Ok((path, container))
    }

    fn open_spot(
        &self,
        bytes: Arc<dyn ReadAt>,
        path: &ContainerPath,
        spot: locate::Spot,
        limit: u64,
    ) -> Result<Arc<dyn Container>, Error> {
        let shape = match spot.kind {
            ValueKind::Array => Shape::Array,
            ValueKind::Object => Shape::Object,
            _ => return Err(Error::ContainerGone),
        };
        let place = (shape, spot.start, spot.end);
        Ok(Registry::open(&self.registry, bytes, path, place, limit))
    }
}

/// A record as a row of a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    /// The name of the member as text, in an object container. A name above
    /// [`ONE_LINE_MAX_BYTES`](crate::limits::ONE_LINE_MAX_BYTES) is cut there
    /// and ends with `…`. Bytes that are not UTF-8 are `�`.
    pub key: Option<String>,
    /// Size of the record's text, or `None` when its end is not known yet.
    pub bytes: Option<u64>,
    /// `Unchecked` for a record above
    /// [`DRAW_CHECK_MAX_BYTES`](crate::limits::DRAW_CHECK_MAX_BYTES) and for one
    /// whose end is not known.
    pub validity: Validity,
    /// The text, and whether it was cut.
    pub line: OneLine,
}

/// Reads a record that `container` gave and makes its row. At most
/// [`DRAW_CHECK_MAX_BYTES`](crate::limits::DRAW_CHECK_MAX_BYTES) of its text are
/// read, whatever its size.
///
/// With `whole` the text of a record up to
/// [`WHOLE_TEXT_MAX_BYTES`](crate::limits::WHOLE_TEXT_MAX_BYTES) is given as it
/// is written, line breaks and all, and `cut` is false; bytes that are not UTF-8
/// are `�`. A larger record gets its one-line text also with `whole`.
///
/// The one-line text is made with
/// [`Spacing::Keep`](crate::scan::Spacing::Keep) when the part that was read has
/// a fault other than [`Incomplete`](crate::scan::JsonFault::Incomplete) or
/// [`NotUtf8`](crate::scan::JsonFault::NotUtf8), otherwise with
/// [`Spacing::Remove`](crate::scan::Spacing::Remove). For a record that was read
/// only in part, `cut` is true.
///
/// The caller adds up the lengths of the texts, and ends its window at
/// [`WINDOW_MAX_TEXT_BYTES`](crate::limits::WINDOW_MAX_TEXT_BYTES).
///
/// # Errors
///
/// [`Error::Changed`] and [`Error::Read`]. A broken record is not an error.
pub fn draw(container: &dyn Container, record: &Record, whole: bool) -> Result<Drawn, Error> {
    show::draw(container, record, whole)
}

/// A record or a value that was opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    /// Whether the whole record, not only the value, is valid JSON. Never
    /// `Unchecked`.
    pub validity: Validity,
    /// Size of the record's text in the file, or of the value at `path`. It can
    /// differ from the length of the text in `content`, where bytes that are not
    /// UTF-8 are `�`.
    pub bytes: u64,
    /// What to show.
    pub content: Content,
}

/// What an opened record or value shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    /// The whole text as it is written. Bytes that are not UTF-8 are `�`.
    Text(String),
    /// Its parts, for an array or object above
    /// [`WHOLE_TEXT_MAX_BYTES`](crate::limits::WHOLE_TEXT_MAX_BYTES).
    Outline(Outline),
    /// Only its beginning, for a text value or a broken record above that size:
    /// they have no parts that could be opened one by one. These are the first
    /// [`BEGINNING_BYTES`](crate::limits::BEGINNING_BYTES) as they are written,
    /// cut between two characters. A string starts with its quote.
    Beginning(String),
}

/// A large value in parts: every value inside it that is larger than
/// [`STUB_ABOVE_BYTES`](crate::limits::STUB_ABOVE_BYTES) is a stub.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outline {
    /// Texts and stubs in the order of the file. Joined, with each stub replaced
    /// by the text of its value, they are the text of the value as it is
    /// written. Two texts never stand side by side.
    pub parts: Vec<OutlinePart>,
    /// Whether the end is missing, because the texts reached
    /// [`OUTLINE_MAX_BYTES`](crate::limits::OUTLINE_MAX_BYTES). The last text
    /// then ends after a whole item or member, before its comma. Only the texts
    /// count towards the size, not the stubs.
    pub cut: bool,
}

/// A part of an [`Outline`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutlinePart {
    /// Text as it is written.
    Text(String),
    /// A closed stand-in for a large value.
    Stub(Stub),
}

/// A closed stand-in for a large value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stub {
    /// The steps from the record to the value, also when the outline is one of a
    /// value inside the record. When a name occurs twice in an object, the path
    /// leads to the member that [`PathStep::Key`] says, which can be another one
    /// than this stub stands for.
    pub path: Vec<PathStep>,
    /// Array, object or string.
    pub kind: ValueKind,
    /// Size of its text.
    pub bytes: u64,
    /// Number of items or members, 0 for a string. Members with the same name
    /// all count.
    pub children: u64,
}

/// Reads a record that `container` gave, or the value at `path` inside it. No
/// steps mean the record itself; in an object container that is the value of the
/// member. [`PathStep::Key`] says which member counts when a name occurs twice.
///
/// Without `full` the answer is meant for the screen: [`Content::Text`] up to
/// [`WHOLE_TEXT_MAX_BYTES`](crate::limits::WHOLE_TEXT_MAX_BYTES), otherwise
/// [`Content::Outline`] or [`Content::Beginning`]. With `full` it is meant for
/// copying: always [`Content::Text`], up to
/// [`COPY_MAX_BYTES`](crate::limits::COPY_MAX_BYTES).
///
/// The text of a record is its whole text, white space around the value
/// included. The text of a value inside it has none around it.
///
/// The whole record is read, also when its end is not known yet. That takes time
/// for a very large one.
///
/// # Errors
///
/// [`Error::BadId`] when `path` leads to nothing, also because the record is
/// broken. [`Error::TooLarge`] with `full` for a larger record or value.
/// [`Error::Cancelled`] soon after `cancel` is set. [`Error::Changed`] and
/// [`Error::Read`].
pub fn read_value(
    container: &dyn Container,
    record: &Record,
    path: &[PathStep],
    full: bool,
    cancel: &Cancel,
) -> Result<Opened, Error> {
    show::read_value(container, record, path, full, cancel)
}
