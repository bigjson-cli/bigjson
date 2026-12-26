//! `index.*` and `storage.*`: the indexes of a container, and what bigjson keeps on
//! the disk.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::common::{ContainerPath, FileId};
use super::sessions::{SessionId, SessionState};

/// `index.list`: the indexes of a container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct IndexList {
    pub file: FileId,
    pub container: ContainerPath,
}

/// The indexes of a container: the answer to `index.list`, and the event
/// `index.updated`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ContainerIndexes {
    pub file: FileId,
    pub container: ContainerPath,
    /// The index of where each record starts.
    pub records: IndexInfo,
    /// The indexes on fields, in the order in which they were asked for.
    pub fields: Vec<FieldIndexInfo>,
    /// Why no field can be indexed here. Absent when one can.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub refused: Option<IndexRefused>,
}

/// - `session`: no session is open, and an index is kept in one.
/// - `small`: filters on so small a container are fast without an index.
/// - `inside`: the container lies in a record of a JSONL file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum IndexRefused {
    Session,
    Small,
    Inside,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct IndexInfo {
    pub state: IndexState,
    /// The part that is done, from 0 to 1.
    pub share: f64,
    /// On the disk. 0 when it is only in memory.
    pub bytes: u64,
    /// In milliseconds since 1970, UTC. `null` until it is saved.
    pub built_at: Option<i64>,
    /// Why it has failed, as a sentence for the user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub message: Option<String>,
}

/// - `building`: also when it waits for its turn, or follows a file that grew.
/// - `ready`: it is used.
/// - `stopped`: the user stopped it. What is built is used.
/// - `failed`: see `message`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum IndexState {
    Building,
    Ready,
    Stopped,
    Failed,
}

/// The index of one field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct FieldIndexInfo {
    /// The path, as in the field list.
    pub path: String,
    #[serde(flatten)]
    pub index: IndexInfo,
}

/// `index.create`: indexes fields. One that was stopped or has failed goes on; one that
/// is ready stays as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct IndexCreate {
    pub file: FileId,
    pub container: ContainerPath,
    /// Paths as in the field list. For `items[].price` the field `items` is indexed.
    pub fields: Vec<String>,
}

/// `index.rebuild`: deletes all indexes of a file and reads it again, as `file.reload`
/// does. The fields that were indexed are indexed anew.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct IndexRebuild {
    pub file: FileId,
    /// As in `file.close`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub drop: Option<u64>,
}

/// `index.stop`: stops the building of indexes. What is built stays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct IndexStop {
    pub file: FileId,
    pub container: ContainerPath,
}

/// `index.delete`: deletes indexes on fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct IndexDelete {
    pub file: FileId,
    pub container: ContainerPath,
    pub fields: Vec<String>,
}

/// `storage.get`: what bigjson keeps on the disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StorageGet {}

/// The answer to `storage.get`. Sizes are in bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StorageGetAnswer {
    /// The folder of the sessions, as a full path.
    pub folder: String,
    /// The index cache of files that were opened without a session.
    pub cache: u64,
    /// Copies of dropped files and of data from a pipe, outside of sessions.
    pub copies: u64,
    pub sessions: Vec<SessionStorage>,
    /// All indexes on fields together, and the most that they may take.
    pub field_indexes: u64,
    pub field_indexes_max: u64,
    /// What `unused` of `storage.clear` would free.
    pub unused: u64,
}

/// What a session takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionStorage {
    pub id: SessionId,
    pub name: String,
    pub state: SessionState,
    pub used_at: i64,
    pub record_indexes: u64,
    pub field_indexes: u64,
    pub copies: u64,
}

/// `storage.clear`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StorageClear {
    pub what: StorageKind,
}

/// - `cache`: the index cache.
/// - `copies`: the copies that no open file uses, outside of sessions.
/// - `unused`: the indexes of sessions that were not opened for 30 days, and those of
///   files that are no longer in their session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum StorageKind {
    Cache,
    Copies,
    Unused,
}

/// The answer to `storage.clear`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StorageClearAnswer {
    /// Bytes.
    pub freed: u64,
}
