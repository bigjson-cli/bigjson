//! `change.*`, `changes.export`, `bulk.preview`, `save`, `save.as` and `export`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::common::{ContainerPath, FileId, RecordId, ValuePath, ViewId, is_false, nullable};
use super::files::OpenFile;
use super::queries::{ExportFormat, MissingValue};
use super::stages::StageFilter;
use super::views::SchemaShow;

/// `change.add`: adds a pending change. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeAdd {
    pub file: FileId,
    pub change: Change,
    /// The `rev` of the answer in which the page saw the record. When the file was read again or
    /// saved since, the answer is `not_open`: the same id can be another record by now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub rev: Option<u64>,
}

/// The answer to `change.add`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeAddAnswer {
    /// The number of the change in its file.
    pub seq: u64,
    /// The id of the new record, after `insert` and `duplicate`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub id: Option<RecordId>,
}

/// A change to one record, or a bulk change. Every `text` is JSON text, and
/// `to` is a name, unescaped.
///
/// - `set`: replaces the value that `path` leads to.
/// - `rename`: renames the key that `path` leads to. An empty `path` renames
///   only the member that `id` names, in an object container; an `nth` beside it
///   must be its own number. With a `path`, `nth` says which of the members with
///   the last name is meant, from 1 in the order of the text; without it all of
///   them are renamed.
/// - `replace`: replaces the whole record.
/// - `insert`: inserts a new record after the record `after`; `null` is the start.
/// - `duplicate`: inserts a copy of a record after it.
/// - `delete`: marks a record deleted.
/// - `bulk`: applies an action to the records that the view's spec matches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Change {
    Set {
        container: ContainerPath,
        id: RecordId,
        path: ValuePath,
        text: String,
    },
    Rename {
        container: ContainerPath,
        id: RecordId,
        path: ValuePath,
        to: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        nth: Option<u64>,
    },
    Replace {
        container: ContainerPath,
        id: RecordId,
        text: String,
    },
    Insert {
        container: ContainerPath,
        #[serde(deserialize_with = "nullable")]
        after: Option<RecordId>,
        text: String,
    },
    Duplicate {
        container: ContainerPath,
        id: RecordId,
    },
    Delete {
        container: ContainerPath,
        id: RecordId,
    },
    Bulk {
        view: ViewId,
        action: BulkAction,
    },
}

/// What a bulk change does to each record. `path` is path text as in
/// Conditions, such as `items[].price`. In `set`, `text` is the new value as
/// JSON text. In `rename`, `to` is the new name, unescaped. `delete` marks the
/// records deleted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum BulkAction {
    Set { path: String, text: String },
    Remove { path: String },
    Rename { path: String, to: String },
    Delete {},
}

/// `change.undo`: takes back the last step. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeUndo {
    pub file: FileId,
    /// From the answer to `change.add`: refused unless the last step is this change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub seq: Option<u64>,
}

/// `change.redo`: does the last undone step again. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeRedo {
    pub file: FileId,
}

/// `change.discard`: drops all pending changes. Can be undone. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeDiscard {
    pub file: FileId,
}

/// `change.revert`: drops one pending change. Can be undone. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeRevert {
    pub file: FileId,
    /// From the answer to `change.add` or `change.list`.
    pub seq: u64,
    /// The `rev` of the answer in which the page saw the change: see [`ChangeAdd`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub rev: Option<u64>,
}

/// `change.list`: the pending changes, for the Changes drawer. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeList {
    pub file: FileId,
    /// Only changes with a lower `seq`: those that the answer before left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub before: Option<u64>,
}

/// The answer to `change.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeListAnswer {
    /// Oldest first. With too many, the newest ones.
    pub changes: Vec<ChangeEntry>,
    /// How many older ones were left out. Absent means none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub older: Option<u64>,
    /// The change state that this describes.
    pub rev: u64,
    /// There is a step to undo.
    pub undoable: bool,
    /// There is a step to redo.
    pub redoable: bool,
}

/// A pending change in the answer to `change.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangeEntry {
    pub seq: u64,
    /// The value or the record that it belongs to is gone, so Save leaves it out.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub rests: bool,
    #[serde(flatten)]
    pub what: ChangeSummary,
}

/// What the Changes drawer shows of a change.
///
/// `number` is the record number when the change was added, or `null` if it was
/// not known. For an inserted record (its id has a `+`) it is the number of the
/// record of the file that it follows, or `null` at the start.
///
/// `before` and `after` are JSON texts; for `rename`, the old and the new name,
/// unescaped. A long text is cut and then ends with `…`. For `insert` and
/// `duplicate`, `id` is that of the new record. For `rename`, `path` leads to
/// the key by its old name. For `bulk`, `count` is the size of the frozen set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ChangeSummary {
    Set {
        container: ContainerPath,
        id: RecordId,
        number: Option<u64>,
        path: ValuePath,
        before: String,
        after: String,
    },
    Rename {
        container: ContainerPath,
        id: RecordId,
        number: Option<u64>,
        path: ValuePath,
        before: String,
        after: String,
    },
    Replace {
        container: ContainerPath,
        id: RecordId,
        number: Option<u64>,
        before: String,
        after: String,
    },
    Insert {
        container: ContainerPath,
        id: RecordId,
        number: Option<u64>,
        after: String,
    },
    Duplicate {
        container: ContainerPath,
        id: RecordId,
        number: Option<u64>,
        after: String,
    },
    Delete {
        container: ContainerPath,
        id: RecordId,
        number: Option<u64>,
    },
    Bulk {
        container: ContainerPath,
        action: BulkAction,
        #[serde(rename = "where")]
        scope: BulkWhere,
        count: u64,
    },
}

/// Which records a bulk change was made for: the view's spec, without the text
/// of a schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "mode", rename_all = "lowercase")]
pub enum BulkWhere {
    Filter {
        text: String,
        /// The stages above `text`, as in the view.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(as = "Option<Vec<StageFilter>>", optional)]
        within: Vec<StageFilter>,
    },
    Schema {
        show: SchemaShow,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        kind: Option<String>,
        /// As for a filter.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(as = "Option<Vec<StageFilter>>", optional)]
        within: Vec<StageFilter>,
    },
}

/// `changes.export`: the pending changes as a JSON list. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangesExport {
    pub file: FileId,
}

/// The answer to `changes.export`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangesExportAnswer {
    /// The id for `GET /download/<id>`. It works once and for a short time.
    pub download: String,
}

/// `bulk.preview`: what a bulk change would do. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BulkPreview {
    pub view: ViewId,
    pub action: BulkAction,
}

/// The answer to `bulk.preview`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BulkPreviewAnswer {
    /// The number of records that the change would apply to, as far as counted.
    pub count: u64,
    /// The count is complete, so the change can be added.
    pub complete: bool,
    /// How many of them stay as they are because each is above 64 MiB as it looks now. One
    /// that only the change itself would make so large stays as it is, too, and is not among
    /// these. Not there while the count is not complete, and for `delete`, which has no such
    /// limit.
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "tooLarge")]
    #[ts(optional)]
    pub too_large: Option<u64>,
    /// The first records that the change would apply to.
    pub samples: Vec<BulkSample>,
}

/// A record in the answer to `bulk.preview`.
///
/// `before` and `after` are the JSON text of the value at the action's path (for
/// a path with `[]`: of the outermost array), or of the whole record for
/// `delete`. A long text is cut and then ends with `…`. `null` means that there
/// is no such value: the field is missing, or it is gone after the change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BulkSample {
    pub id: RecordId,
    /// `null` when it is not known yet, and for an inserted record.
    pub number: Option<u64>,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// `save`: writes the pending changes into the file. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Save {
    pub file: FileId,
    /// Save although the file has grown since it was opened. Absent: error `busy` then.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub force: bool,
}

/// The answer to `save`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SaveAnswer {
    pub file: OpenFile,
    pub identity: Identity,
    /// One for each view of this tab on the file.
    pub anchors: Vec<Anchor>,
}

/// What a file is recognised by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Identity {
    /// In bytes.
    pub size: u64,
    /// In milliseconds since 1970, UTC.
    pub mtime: i64,
    /// SHA-256 of the start of the file, as 64 lower-case hex digits.
    pub head: String,
    /// SHA-256 of the end of the file, in the same form.
    pub tail: String,
}

/// Where a view is after a save: record ids change with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Anchor {
    pub view: ViewId,
    /// The view's container with its new id, or `null` if it no longer exists.
    pub container: Option<ContainerPath>,
    /// The new id of the record in the view's last `view.hint`, or of a
    /// neighbour if it was deleted. `null` if there is no record.
    pub anchor: Option<RecordId>,
    /// From the old ids in `keep` to the new ones. Deleted records are left out.
    #[ts(type = "Partial<Record<RecordId, RecordId>>")]
    pub ids: BTreeMap<RecordId, RecordId>,
}

/// `container.find`: the path in the file on the disk of an array or object that is shown in
/// a record with pending changes. For any other record the page knows it. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ContainerFind {
    pub file: FileId,
    pub container: ContainerPath,
    pub record: RecordId,
    /// As the record looks now. Empty: the record itself.
    pub path: ValuePath,
    /// The `rev` of the answer in which the page saw the record: see [`ChangeAdd`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub rev: Option<u64>,
}

/// `container.named`: where the array or object with this name is, in the object that a document
/// is. For a page that has a list open while the file is read again: see [`OpenFile::moved`]. When
/// the name stands twice, the member counts that also a path with the name leads to.
///
/// [`OpenFile::moved`]: super::OpenFile::moved
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ContainerNamed {
    pub file: FileId,
    pub name: String,
}

/// The answer to `container.find` and `container.named`. A value that is not in the file: error `container_gone`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ContainerFindAnswer {
    pub container: ContainerPath,
}

/// `save.as`: writes the file with its changes to another path. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SaveAs {
    pub file: FileId,
    pub path: String,
    /// Replace the target if it exists. Absent means no: error `exists`.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub overwrite: bool,
}

/// `export`: writes the records that match the view's spec, or what a query makes of
/// them. Phase 2; queries and tables from phase 2y.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Export {
    pub view: ViewId,
    /// Views of other files, whose records come behind those of `view`, in this order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<ViewId>>", optional)]
    pub more: Vec<ViewId>,
    pub format: ExportFormat,
    /// Absent: the answer has a download.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path: Option<String>,
    /// Replace the target if it exists. Absent means no: error `exists`.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub overwrite: bool,
    /// Absent, blank or `$`: the records as they are, or for a table a query that is
    /// made from the field profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub query: Option<String>,
    /// Absent means `"omit"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub missing: Option<MissingValue>,
    /// Put a `'` before a text cell that a spreadsheet would run. Absent means yes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub guard: Option<bool>,
    /// Begin a table with the mark that Excel needs to read UTF-8. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub excel: bool,
}

/// The answer to `export`: the numbers with either `path` or `download`.
///
/// - `path`: the full path of the file written.
/// - `download`: the id for `GET /download/<id>`. It works once and for a short
///   time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ExportAnswer {
    /// The number of records written; with a query, of its outputs.
    pub records: u64,
    /// The number of broken records left out: of a JSON array, of a table, and with a
    /// query.
    pub skipped: u64,
    /// The number of records that are missing for their size or their work: those that
    /// the filter could not test, also without a query, and those that the query could
    /// not finish.
    pub failed: u64,
    /// The number of the first of these.
    #[serde(
        default,
        rename = "firstFailed",
        skip_serializing_if = "Option::is_none"
    )]
    #[ts(optional)]
    pub first_failed: Option<u64>,
    #[serde(flatten)]
    pub target: ExportTarget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum ExportTarget {
    Path(String),
    Download(String),
}
