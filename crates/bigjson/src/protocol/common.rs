//! What the messages of every subject share: ids, paths and the empty answer.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The number of an open file, given by the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct FileId(pub u64);

/// The number of a view, given by the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct ViewId(pub u64);

/// The id of a record: `8421376` for a record of the file, `8421376+2` for one
/// inserted after it, `start+1` for one inserted at the start. A `+` marks an
/// inserted record. The UI never computes with ids.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
pub struct RecordId(pub String);

/// One step of a path: the position of an array item, from 0, or a key.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(untagged)]
pub enum PathStep {
    Position(u64),
    Key(String),
}

/// The way from the file down to a container. Empty for the file itself.
/// Otherwise the first step is a record id, as text, and the others are keys
/// and positions: `["8421376", "items", 3]`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct ContainerPath(pub Vec<PathStep>);

/// The way from a record down to a value inside it. Empty for the whole record.
/// In an object container the record is the member's value.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct ValuePath(pub Vec<PathStep>);

/// An answer without fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Empty {}
