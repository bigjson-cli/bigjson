//! `stages.*`: filters on filters, as a tree (design spec, section 8b).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::common::{ContainerPath, FileId, is_false};

/// The number of a stage in the tree of its container, from 1, given by the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
pub struct StageId(pub u32);

/// A link of a chain: the search of the page, or the filter of a stage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StageFilter {
    pub text: String,
    /// The records for which `text` is not true, broken ones included. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub rest: bool,
    /// `text` is no condition but the search of the page: it is looked for in the whole record,
    /// in an object also in its key, in any letter case. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub search: bool,
    /// Only with `search`: the one value in which it looks. Absent: the whole record, in an
    /// object also its key.
    #[serde(rename = "in", default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub search_in: Option<SearchIn>,
}

/// The one value of each record in which a search looks. The name around it does not count,
/// names inside of it do.
///
/// - `path`: a path of the filter language, such as `stock.berlin`. With `[*]`, any item. In an
///   object it starts at the value of each member.
/// - `key`: only in an object: the value of the member with this key. In `tally.open`, whose files
///   can be of both kinds, it is the field of this name in a file that is a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum SearchIn {
    Path(String),
    Key(String),
}

impl SearchIn {
    /// The path or the key.
    pub fn text(&self) -> &str {
        let (Self::Path(text) | Self::Key(text)) = self;
        text
    }
}

/// A stage. In a list of stages a parent stands before its children.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Stage {
    pub id: StageId,
    /// Absent: it lies directly in the container.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub parent: Option<StageId>,
    /// Absent when the user gave none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    pub text: String,
    /// As in `StageFilter`.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub rest: bool,
}

/// `stages.get`: the tree of a container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StagesGet {
    pub file: FileId,
    pub container: ContainerPath,
}

/// `stages.change`: one step on the tree of a container, so that two tabs do not
/// overwrite each other's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StagesChange {
    pub file: FileId,
    pub container: ContainerPath,
    pub change: StageChange,
}

/// - `add`: a new stage. When the parent has one with the same `text` and `rest`
///   already, nothing changes, and the answer names that one.
/// - `edit`: another filter for a stage, and for its rest, or for the stage whose rest
///   it is.
/// - `rename`: without `name` it is shown by its filter again.
/// - `delete`: the stage and all below it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum StageChange {
    Add {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        parent: Option<StageId>,
        text: String,
        #[serde(default, skip_serializing_if = "is_false")]
        #[ts(as = "Option<bool>", optional)]
        rest: bool,
    },
    Edit {
        stage: StageId,
        text: String,
    },
    Rename {
        stage: StageId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        name: Option<String>,
    },
    Delete {
        stage: StageId,
    },
}

/// The answer to `stages.get` and `stages.change`: the whole tree as it is now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StagesAnswer {
    /// The stage that was added, or was there already. Only after `add`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub stage: Option<StageId>,
    pub stages: Vec<Stage>,
}

/// `stages.text`: a chain as one condition with the same records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StagesText {
    /// From the top.
    pub within: Vec<StageFilter>,
}

/// The answer to `stages.text`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StagesTextAnswer {
    pub text: String,
}

/// `stages.updated`: another tab has changed the tree of a container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct StagesUpdated {
    pub file: FileId,
    pub container: ContainerPath,
    pub stages: Vec<Stage>,
}
