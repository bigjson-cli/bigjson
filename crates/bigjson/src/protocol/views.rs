//! `view.*` and `record.get`: windows of records, and single records.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::common::{ContainerPath, FileId, RecordId, ValuePath, ViewId, is_false, nullable};
use super::stages::StageFilter;

/// `view.open`: shows a container with a spec. Opening a view is what "applying
/// the filter" means. Phase 1; filters from phase 2, schema checks from phase 4.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ViewOpen {
    pub file: FileId,
    pub container: ContainerPath,
    /// `null` shows every record.
    #[serde(deserialize_with = "nullable")]
    pub spec: Option<ViewSpec>,
}

/// What a view shows.
///
/// - `filter`: the records for which the condition in `text` is true. Phase 2.
/// - `schema`: the records that break, or fit, the JSON Schema whose text is in
///   `schema`. Phase 4. `kind` narrows them to one kind of violation, written as
///   in `kinds` of a record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "mode", rename_all = "lowercase")]
pub enum ViewSpec {
    Filter {
        text: String,
        /// The chain above `text`, from the top: the search and the stages. Only their
        /// records are tested. `text` may be empty then. Absent: all records are.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(as = "Option<Vec<StageFilter>>", optional)]
        within: Vec<StageFilter>,
    },
    Schema {
        schema: String,
        show: SchemaShow,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        kind: Option<String>,
        /// The chain, as for a filter: only its records are checked. Absent: all records
        /// are.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(as = "Option<Vec<StageFilter>>", optional)]
        within: Vec<StageFilter>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum SchemaShow {
    Violations,
    Matches,
}

/// The answer to `view.open`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ViewOpenAnswer {
    pub view: View,
}

/// An open view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct View {
    pub id: ViewId,
    pub kind: ViewKind,
    /// The number of records in the container, whatever the spec, without
    /// pending changes. `null` until the container is indexed.
    pub records: Option<u64>,
    /// The offset in the file of the container's first byte.
    pub start: u64,
    /// The offset after the container's last byte. `null` until the index has found
    /// it; until then the scrollbar uses the size of the file.
    pub end: Option<u64>,
    /// The texts to mark in the records, in the order of the condition. Absent
    /// when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<Highlight>>", optional)]
    pub highlights: Vec<Highlight>,
    /// Fields that the filter reads, that have no index and could have one: the
    /// first few, as in the field list. Absent when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub unindexed: Vec<String>,
}

/// A text to mark in the records of a view (Conditions reference, section 9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum Highlight {
    /// `ignoreCase` is true for `icontains`.
    Text { text: String, ignore_case: bool },
    /// What stands between the slashes, and the flags, as typed.
    Pattern { pattern: String, flags: String },
}

/// What a container holds: `list` for lines or the items of an array, `object`
/// for the members of an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum ViewKind {
    List,
    Object,
}

/// `view.window`: the next visible records from a place. Phase 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ViewWindow {
    pub view: ViewId,
    pub from: WindowFrom,
    pub dir: Direction,
    /// The most records to send; at most `windowRecords` of the limits.
    pub count: u64,
    /// The record named by `from` may be in the answer.
    pub inclusive: bool,
    /// Send whole texts instead of one-line texts, for records up to `openWhole`
    /// of the limits.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub whole: bool,
}

/// Where a window starts.
///
/// - `id`: at this record.
/// - `fraction`: at this share of the container's bytes, from 0 to 1.
/// - `number`: at the record with this number, from 1. Waits for the index.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum WindowFrom {
    Id(RecordId),
    Fraction(f64),
    Number(u64),
}

/// 1 is towards the end of the file, -1 towards its start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(try_from = "i8", into = "i8")]
#[ts(type = "1 | -1")]
pub enum Direction {
    Forward,
    Backward,
}

impl From<Direction> for i8 {
    fn from(direction: Direction) -> Self {
        match direction {
            Direction::Forward => 1,
            Direction::Backward => -1,
        }
    }
}

impl TryFrom<i8> for Direction {
    type Error = String;

    fn try_from(number: i8) -> Result<Self, Self::Error> {
        match number {
            1 => Ok(Self::Forward),
            -1 => Ok(Self::Backward),
            other => Err(format!("`dir` is 1 or -1, not {other}")),
        }
    }
}

/// The answer to `view.window`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ViewWindowAnswer {
    /// The change state of the file that the records show.
    pub rev: u64,
    /// In file order, also when `dir` is -1.
    pub records: Vec<ViewRecord>,
    /// `null`: there may be more records that way.
    pub end: Option<WindowEnd>,
    /// How many records were tested for this window.
    pub checked: u64,
    /// The syntax error that ended the container. There exactly when `end` is
    /// `end`, `dir` is 1 and such an error is the reason, also without records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub syntax_error: Option<DocumentError>,
}

/// A syntax error in a single document. Nothing after it can be shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DocumentError {
    /// The offset of the fault in the file, in bytes.
    pub offset: u64,
    pub reason: String,
    /// The start of the file's text from `offset` on. Bytes that are not UTF-8
    /// are `�`. Empty at the end of the file.
    pub context: String,
}

/// Why a window ends: with `end` there is nothing further that way, with
/// `pending` the rest follows as `view.records`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum WindowEnd {
    End,
    Pending,
}

/// A record in a window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ViewRecord {
    pub id: RecordId,
    /// The offset of the record in the file as it was opened. For an inserted
    /// record: that of the record it follows, and 0 at the start. The scrollbar
    /// uses it: the thumb is at (`at` - `start`) / (`end` - `start`) of the view.
    /// So the UI never reads a number out of an id.
    pub at: u64,
    /// The exact record number, from 1. `null` when it is not known yet, and for
    /// an inserted record.
    pub number: Option<u64>,
    /// An estimated number. Absent when `number` is known, and for an inserted
    /// record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub estimate: Option<u64>,
    /// The member's name, unescaped. Only in an object container.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub key: Option<String>,
    /// The size of the record's text; of the value, for a member. `null` when its
    /// end is not known yet: in `{"orders":[ … ]}` the member `orders` is on
    /// screen, and can be zoomed into, while the index is still inside it.
    pub bytes: Option<u64>,
    /// `null` when it is not checked yet.
    pub valid: Option<bool>,
    /// Why the record is broken, or its first schema violation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason: Option<String>,
    /// The first violations, in a schema check. Absent when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<Violation>>", optional)]
    pub violations: Vec<Violation>,
    /// Absent when no pending change touches the record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub state: Option<RecordState>,
    /// The record no longer matches but is still listed. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub kept: bool,
    /// The values that were changed. Absent when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<ValuePath>>", optional)]
    pub changed: Vec<ValuePath>,
    /// The kinds of its violations, such as `user.email · format`, in a schema
    /// check. Absent when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub kinds: Vec<String>,
    /// The one-line text, or the whole text when it was asked for with `whole`.
    pub text: String,
    /// The text was cut. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub cut: bool,
}

/// One way in which a record breaks the schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Violation {
    /// The value at fault; for a missing member, the object around it.
    pub path: ValuePath,
    pub message: String,
}

/// What pending changes have done to a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum RecordState {
    Edited,
    Inserted,
    Deleted,
}

/// `view.hint`: says where the tab looks now. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ViewHint {
    pub view: ViewId,
    /// The record at the top of the screen. `null` when no record is listed.
    #[serde(deserialize_with = "nullable")]
    pub anchor: Option<RecordId>,
    /// The records folded by hand: their ids are translated at the next Save.
    /// A list replaces the earlier one. Absent: the earlier list stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub keep: Option<Vec<RecordId>>,
    /// The page got the focus, so the server checks the file. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub focus: bool,
}

/// `view.close`: closes a view and stops its work. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ViewClose {
    pub view: ViewId,
}

/// `record.get`: the text of a record, or of a value inside it. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RecordGet {
    pub file: FileId,
    pub container: ContainerPath,
    /// The id of the record. It is not called `id`, because that is the number of
    /// the request in the same JSON object.
    pub record: RecordId,
    /// Absent: the whole record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path: Option<ValuePath>,
    /// Always the whole text, up to `copy` of the limits. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub full: bool,
}

/// The answer to `record.get`: `rev` with either `text` or `outline`.
///
/// - `text`: the whole text, or only its start if `cut` is there.
/// - `outline`: the record or value is too large to send whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RecordGetAnswer {
    /// The change state of the file that the text shows.
    pub rev: u64,
    /// The size of the whole record, or of the whole value at `path`.
    pub bytes: u64,
    /// `text` holds only the start: of a text value too large to open, or of a
    /// broken record too large to send whole. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub cut: bool,
    /// Whether the record is valid, also when `path` names a value inside it.
    /// `null` when it is not checked yet.
    pub valid: Option<bool>,
    /// Why the record is broken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason: Option<String>,
    #[serde(flatten)]
    pub content: RecordContent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum RecordContent {
    Text(String),
    Outline(Outline),
}

/// A large record in parts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Outline {
    /// Texts and stubs in order. Joined, with each stub in the place of its
    /// value, they are the text of the record.
    pub parts: Vec<OutlinePart>,
    /// The outline ends early: there are too many members.
    pub cut: bool,
}

/// A piece of the record's text, or a stub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(untagged)]
pub enum OutlinePart {
    Text(String),
    Stub(Stub),
}

/// A closed stand-in for a large value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Stub {
    /// From the record, also in the outline of a value inside it.
    pub path: ValuePath,
    pub kind: StubKind,
    pub bytes: u64,
    /// The number of items or members. `null` for a text value.
    pub children: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum StubKind {
    Array,
    Object,
    String,
}
