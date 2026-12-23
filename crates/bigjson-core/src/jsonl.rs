//! The lines of a JSONL file: finding them, counting them, and keeping that
//! index between runs (design spec, section 6, "JSONL index" and "Index
//! cache").

mod reader;
mod search;
#[cfg(test)]
mod test_sources;

use std::path::PathBuf;
use std::sync::Arc;

use self::search::Search;
use crate::cancel::Cancel;
use crate::container::{Container, Extent, Found, Progress, Query, SyntaxError};
use crate::error::Error;
use crate::kind::ContainerKind;
use crate::limits::KIB;
use crate::source::{Identity, ReadAt};
use crate::span::Span;

/// How much is read at once: small enough for the cache of a processor core,
/// large enough that the calls to the system cost little.
const READ_BYTES: u64 = 256 * KIB;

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
    bytes: Arc<dyn ReadAt>,
    start: u64,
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
        let _ = cache;
        let start = start.min(bytes.size());
        Self { bytes, start }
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
        ContainerKind::List
    }

    fn bytes(&self) -> Arc<dyn ReadAt> {
        Arc::clone(&self.bytes)
    }

    fn extent(&self) -> Extent {
        Extent {
            span: Span::new(self.start, self.bytes.size()),
            end_known: true,
        }
    }

    fn progress(&self) -> Progress {
        Progress {
            bytes: 0,
            records: 0,
            done: false,
            reach: self.bytes.size(),
        }
    }

    fn syntax_error(&self) -> Option<SyntaxError> {
        None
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
        Search::new(&*self.bytes, self.start, READ_BYTES, cancel).records(query)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::test_sources::Endless;
    use super::*;
    use crate::container::{Direction, End, Place};
    use crate::error::ErrorCode;
    use crate::limits::MIB;

    /// Lines at 0, 3, 4 and 7.
    const FILE: &[u8] = b"a\r\n\nbb\nccc";

    fn ask_in(
        bytes: &[u8],
        from: Place,
        direction: Direction,
        inclusive: bool,
        count: usize,
    ) -> Result<Found, Error> {
        let query = Query {
            from,
            direction,
            count,
            inclusive,
        };
        Lines::new(Arc::new(bytes.to_vec()), 0, None).records(&query, &Cancel::new())
    }

    fn ask(from: Place, direction: Direction, inclusive: bool, count: usize) -> Found {
        ask_in(FILE, from, direction, inclusive, count).expect("it reads")
    }

    fn starts(found: &Found) -> Vec<u64> {
        found.records.iter().map(|record| record.start).collect()
    }

    #[test]
    fn text_ends_before_the_line_end() {
        let found = ask(Place::Record(0), Direction::Forward, true, 1);
        assert_eq!(starts(&found), [0]);
        assert_eq!(found.records[0].text_end, Some(1));
    }

    #[test]
    fn a_blank_line_is_a_record() {
        let found = ask(Place::Record(3), Direction::Forward, true, 1);
        assert_eq!(starts(&found), [3]);
        assert_eq!(found.records[0].text(), Some(Span::new(3, 3)));
    }

    #[test]
    fn a_last_line_without_a_line_end_counts() {
        let found = ask(Place::Offset(5), Direction::Forward, true, 9);
        assert_eq!(starts(&found), [7]);
        assert_eq!(found.records[0].text(), Some(Span::new(7, 10)));
        assert_eq!(found.end, End::End);
    }

    #[test]
    fn a_lone_carriage_return_at_the_end_is_text() {
        let found = ask_in(b"a\r", Place::Record(0), Direction::Forward, true, 1);
        let found = found.expect("it reads");
        assert_eq!(found.records[0].text(), Some(Span::new(0, 2)));
    }

    #[test]
    fn an_offset_past_the_last_start_gives_the_last_line() {
        let found = ask(Place::Offset(9), Direction::Forward, true, 1);
        assert_eq!(starts(&found), [7]);
        let found = ask(Place::Offset(u64::MAX), Direction::Forward, true, 1);
        assert_eq!(starts(&found), [7]);
    }

    #[test]
    fn an_offset_inside_a_line_is_no_record() {
        for offset in [5, 10, u64::MAX] {
            let error = ask_in(FILE, Place::Record(offset), Direction::Forward, true, 1)
                .expect_err("no line starts there");
            assert_eq!(error.code(), ErrorCode::BadId);
        }
    }

    #[test]
    fn backward_is_in_file_order() {
        let found = ask(Place::Record(7), Direction::Backward, false, 2);
        assert_eq!((starts(&found), found.end), (vec![3, 4], End::More));
    }

    #[test]
    fn a_question_for_no_records() {
        let found = ask(Place::Record(0), Direction::Forward, true, 0);
        assert_eq!((starts(&found), found.end), (vec![], End::More));
    }

    #[test]
    fn a_long_line_ends_the_answer() {
        let mut line = vec![b'a'; Span::new(0, 3 * MIB).range().len()];
        line.push(b'\n');
        let (file, length) = (line.repeat(3), line.len() as u64);
        let found = ask_in(&file, Place::Record(0), Direction::Forward, true, 10);
        let found = found.expect("it reads");
        assert_eq!((starts(&found), found.end), (vec![0, length], End::More));
        let last = Place::Record(2 * length);
        let found = ask_in(&file, last, Direction::Backward, true, 10).expect("it reads");
        assert_eq!(
            (starts(&found), found.end),
            (vec![length, 2 * length], End::More)
        );
    }

    #[test]
    fn cancel_stops_the_search_for_a_line_end() {
        let cancel = Cancel::new();
        let source = Arc::new(Endless {
            cancel: cancel.clone(),
            reads: Mutex::new(0),
            cancel_after: 8,
        });
        let lines = Lines::new(source.clone(), 0, None);
        let query = Query {
            from: Place::Record(0),
            direction: Direction::Forward,
            count: 1,
            inclusive: true,
        };
        let error = lines.records(&query, &cancel).expect_err("it stops");
        assert_eq!(error.code(), ErrorCode::Cancelled);
        assert!(*source.reads.lock().expect("no thread panicked") <= 16);
    }
}
