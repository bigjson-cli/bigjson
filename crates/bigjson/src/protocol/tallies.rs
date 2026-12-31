//! `tally.*`: how many records of many files match, without a view of each.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::common::{FileId, is_false};
use super::views::ViewSpec;

/// `tally.open`: counts the records of whole files that a spec lists, of a file that is one object
/// its keys. A tab has one tally: a new one ends the one before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TallyOpen {
    /// In the order in which they are counted.
    pub files: Vec<TallyFile>,
    pub spec: ViewSpec,
}

/// A file of a tally.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TallyFile {
    pub file: FileId,
    /// In a schema check: the schema of this file, in place of the one in `spec`. Absent there:
    /// it is inferred from the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub schema: Option<String>,
}

/// The answer to `tally.open`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TallyOpenAnswer {
    pub tally: TallyId,
}

/// The number of a tally, given by the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct TallyId(pub u64);

/// `tally.close`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TallyClose {
    pub tally: TallyId,
}

/// `tally.counts`: files of a tally whose count is new. The others stay as they were told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TallyCounts {
    pub tally: TallyId,
    pub counts: Vec<FileCount>,
    /// Every file is counted, or cannot be. When a file changes, more follows.
    pub done: bool,
}

/// What was counted in a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FileCount {
    pub file: FileId,
    /// The change state that was counted.
    pub rev: u64,
    pub matched: u64,
    /// The bytes that the matches take in the file.
    pub bytes: u64,
    /// The records that were tested.
    pub checked: u64,
    pub done: bool,
    /// It cannot be counted: it cannot be read, or it is not open. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub failed: bool,
}
