//! The lines of a JSONL file: finding them, counting them, and keeping that
//! index between runs (design spec, section 6, "JSONL index" and "Index
//! cache").

use std::path::PathBuf;
use std::sync::Arc;

use crate::cancel::Cancel;
use crate::container::{Container, Extent, Found, Progress, Query, SyntaxError};
use crate::error::Error;
use crate::kind::ContainerKind;
use crate::source::{Identity, ReadAt};

/// The records of a JSONL file.
///
/// Every line is a record, also a blank or a broken one. A line ends with `\n`
/// or `\r\n`. A final line end does not start one more record, and a file
/// without one ends with its last line. A file with no byte after its
/// byte-order mark has no records.
///
/// Its [`Container`] answers as follows, beyond what the trait says:
///
/// - `kind` is [`ContainerKind::List`], and no record has a key.
/// - `extent` starts at `start` and ends at the end of the file, always known.
/// - `records` needs no index for [`Place::Record`](crate::container::Place::Record)
///   and [`Place::Offset`](crate::container::Place::Offset), and every record in
///   an answer has its `text_end`. Only
///   [`Place::Number`](crate::container::Place::Number) can be pending.
/// - A number is exact when all chunks up to the record are indexed. Otherwise
///   it is an estimate; it is unknown as long as no chunk is indexed.
pub struct Lines {
    _private: (),
}

/// Where the index of a file is kept between runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheEntry {
    /// The cache folder. It is created when it is not there.
    pub folder: PathBuf,
    /// The path of the indexed file, canonical, so that one file has one entry.
    pub file: PathBuf,
    /// The identity of the indexed file.
    pub identity: Identity,
}

impl Lines {
    /// The lines of `bytes` from offset `start` on, which
    /// [`first_record_offset`](crate::source::first_record_offset) gives.
    ///
    /// With a `cache`, and for a file of
    /// [`CACHED_INDEX_MIN_FILE_BYTES`](crate::limits::CACHED_INDEX_MIN_FILE_BYTES)
    /// or more, a saved index with the same path and identity is taken over, and
    /// [`progress`](Container::progress) is then done at once. A complete
    /// [`index`](Container::index) saves it, and removes the oldest files of the
    /// folder's indexes until they take at most
    /// [`INDEX_CACHE_MAX_BYTES`](crate::limits::INDEX_CACHE_MAX_BYTES). Other
    /// files in the folder are left alone.
    ///
    /// The cache never causes an error. A damaged file in it is deleted and the
    /// index is built again; a folder that cannot be used is as good as none.
    #[must_use]
    pub fn new(bytes: Arc<dyn ReadAt>, start: u64, cache: Option<CacheEntry>) -> Self {
        let _ = (bytes, start, cache);
        todo!("package 1a")
    }

    /// Goes on with a file that has grown
    /// ([`DiskState::Grown`](crate::source::DiskState::Grown)). `bytes` is the
    /// file opened again and `identity` its new identity, which replaces the one
    /// in the cache entry.
    ///
    /// The index of the old part stays. If the old file had no final line end,
    /// its last record is read again, because the new text can continue it: its
    /// id stays and its end moves. `progress` is no longer done. A running
    /// [`index`](Container::index) goes on into the new part; otherwise the
    /// caller calls it again. When the index was complete before, the difference
    /// in `progress().records` is the number of records that were added.
    pub fn grow(&self, bytes: Arc<dyn ReadAt>, identity: Identity) {
        let _ = (bytes, identity);
        todo!("package 1a")
    }
}

impl Container for Lines {
    fn kind(&self) -> ContainerKind {
        todo!("package 1a")
    }

    fn bytes(&self) -> Arc<dyn ReadAt> {
        todo!("package 1a")
    }

    fn extent(&self) -> Extent {
        todo!("package 1a")
    }

    fn progress(&self) -> Progress {
        todo!("package 1a")
    }

    fn syntax_error(&self) -> Option<SyntaxError> {
        todo!("package 1a")
    }

    fn focus(&self, offset: u64) {
        let _ = offset;
        todo!("package 1a")
    }

    fn index(&self, cancel: &Cancel) -> Result<(), Error> {
        let _ = cancel;
        todo!("package 1a")
    }

    fn records(&self, query: &Query, cancel: &Cancel) -> Result<Found, Error> {
        let _ = (query, cancel);
        todo!("package 1a")
    }
}
