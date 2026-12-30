//! What the server sends by itself, and the error codes.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::changes::Anchor;
use super::common::{ContainerPath, FileId, RecordId, ViewId, is_false};
use super::files::OpenFile;
use super::indexes::ContainerIndexes;
use super::sessions::SessionUpdated;
use super::stages::StagesUpdated;
use super::tallies::TallyCounts;
use super::views::{DocumentError, ViewRecord, WindowEnd};

/// A message that the server sends by itself: `{"ev": "view.count", …}`.
///
/// `view.records` and `error` can have a `re` too, so a reader looks for `ev`
/// first. Only a message without `ev` is an answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "ev")]
pub enum ServerEvent {
    #[serde(rename = "index.progress")]
    IndexProgress(IndexProgress),
    #[serde(rename = "profile.ready")]
    ProfileReady(ProfileReady),
    #[serde(rename = "view.count")]
    ViewCount(ViewCount),
    #[serde(rename = "tally.counts")]
    TallyCounts(TallyCounts),
    #[serde(rename = "view.records")]
    ViewRecords(ViewRecords),
    #[serde(rename = "changes.updated")]
    ChangesUpdated(ChangesUpdated),
    #[serde(rename = "files.updated")]
    FilesUpdated(FilesUpdated),
    #[serde(rename = "file.changed")]
    FileChanged(FileChanged),
    #[serde(rename = "save.progress")]
    SaveProgress(SaveProgress),
    #[serde(rename = "save.late")]
    SaveLate(SaveLate),
    #[serde(rename = "session.updated")]
    SessionUpdated(SessionUpdated),
    #[serde(rename = "index.updated")]
    IndexUpdated(ContainerIndexes),
    #[serde(rename = "stages.updated")]
    StagesUpdated(StagesUpdated),
    #[serde(rename = "error")]
    Error(ErrorReport),
}

/// `index.progress`: how far a container is indexed. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct IndexProgress {
    pub file: FileId,
    pub container: ContainerPath,
    /// The bytes of the container indexed so far. With `done: true` it is the size
    /// of the container, so the `end` of the view is its `start` plus `bytes`.
    pub bytes: u64,
    /// The records found so far.
    pub records: u64,
    pub done: bool,
    /// The bytes of the container, as soon as its end is known, also before
    /// `done`. Absent until then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub size: Option<u64>,
}

/// `profile.ready`: `profile.get` has a first or a better answer. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ProfileReady {
    pub file: FileId,
    pub container: ContainerPath,
}

/// `view.count`: how many records match, as far as counted. Phase 2; `kinds`
/// from phase 4, `fromIndex` from phase 2x.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ViewCount {
    pub view: ViewId,
    pub matched: u64,
    /// The records tested so far.
    pub checked: u64,
    /// The records in the container. `null` until known.
    pub total: Option<u64>,
    /// The part of the container's bytes that is done, from 0 to 1.
    pub share: f64,
    pub done: bool,
    /// The count was stopped with `cancel`. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub cancelled: bool,
    /// The records that were too large to test.
    pub skipped: u64,
    /// The matches that are broken records.
    pub broken: u64,
    /// The time spent, in milliseconds.
    pub elapsed: u64,
    /// The matches in each of the equal parts of the container's bytes.
    pub ticks: Vec<u64>,
    /// The records with each kind of violation, most frequent first. Only in a
    /// schema check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kinds: Option<Vec<KindCount>>,
    /// The part of the container's bytes that indexes on fields answered, from 0 to
    /// 1. Absent when it is 0.
    #[serde(default, rename = "fromIndex", skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from_index: Option<f64>,
}

/// A kind of violation and the number of records that have it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct KindCount {
    /// Such as `user.email · format`. `null` for "other kinds": all that are not
    /// counted separately.
    pub kind: Option<String>,
    pub count: u64,
}

/// `view.records`: the next records of a window whose answer had the end
/// `pending`. They continue where the last answer stopped. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ViewRecords {
    pub view: ViewId,
    /// The `id` of the `view.window`.
    pub re: u64,
    /// In file order, also when `dir` was -1.
    pub records: Vec<ViewRecord>,
    /// `pending`: still more events follow.
    pub end: Option<WindowEnd>,
    /// How many records were tested for this window, in all.
    pub checked: u64,
    /// The change state of the file that the records show.
    pub rev: u64,
    /// The syntax error that ended the container. There exactly when `end` is
    /// `end`, `dir` is 1 and such an error is the reason, also without records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub syntax_error: Option<DocumentError>,
}

/// `changes.updated`: the pending changes of a file are different now. Sent to
/// all tabs. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ChangesUpdated {
    pub file: FileId,
    /// The number of pending changes.
    pub count: u64,
    /// The new change state of the file.
    pub rev: u64,
    /// The records that may look different, or `null` for "any record".
    pub touched: Option<Vec<RecordId>>,
    /// There is a step to undo.
    pub undoable: bool,
    /// There is a step to redo.
    pub redoable: bool,
}

/// `files.updated`: a file was opened, closed, reloaded, or saved under another
/// name, or the new part of a file that grew is indexed. Sent to all tabs, because
/// they share the open files. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FilesUpdated {
    /// All open files, as in the answer to `hello`.
    pub files: Vec<OpenFile>,
}

/// `file.changed`: another program changed the file on disk. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FileChanged {
    pub file: FileId,
    pub what: FileChange,
    /// The number of records added, for `grown`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub added: Option<u64>,
    /// The original bytes can still be read, so Save as is possible.
    pub can_save_as: bool,
}

/// What happened to a file on disk.
///
/// - `grown`: records were added at the end.
/// - `changed`: it is not the same file any more.
/// - `gone`: there is no file at the path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum FileChange {
    Grown,
    Changed,
    Gone,
}

/// `save.progress`: how far a save is. Sent to all tabs. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SaveProgress {
    pub file: FileId,
    /// Bytes written.
    pub written: u64,
    /// Bytes to write in all; may be an estimate.
    pub total: u64,
    pub done: bool,
    /// With `done`: the file was not saved, and its changes are still pending. The tab that
    /// asked gets the reason as the error of its request.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub failed: bool,
    /// One for each view of the receiving tab on the file. Only with `done`, and not with
    /// `failed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub anchors: Option<Vec<Anchor>>,
}

/// `save.late`: another program has written to the old state of a file after a save had
/// taken its place. What it wrote is not in the saved file. Sent to all tabs, at most once
/// for each save. Phase 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SaveLate {
    pub file: FileId,
}

/// `error`: a request failed, or something went wrong by itself. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ErrorReport {
    /// The `id` of the request that failed. Absent when no request did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub re: Option<u64>,
    pub code: ErrorCode,
    /// A sentence for the user.
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub view: Option<ViewId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub file: Option<FileId>,
    /// What to underline in the text of a filter or a query. Only with the codes
    /// `filter`, `regex` and `query`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub span: Option<TextRange>,
    /// The place in `within` of the filter that is wrong, from 0; `span` counts in its
    /// text. Absent: it is `text`, or no stage is concerned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub link: Option<u64>,
}

/// A part of the text of a filter or a query, in UTF-16 units from 0, as JavaScript counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TextRange {
    pub start: u64,
    /// After the last unit. Equal to `start` when something is missing at the
    /// end.
    pub end: u64,
}

/// The codes of section 17 of the design spec, and `cancelled` of section 12.
///
/// - `not_found`: there is no file at the path.
/// - `no_permission`: the file may not be read.
/// - `is_folder`: `file.open` was given a folder.
/// - `encoding`: the file is not UTF-8.
/// - `bad_id`: the record is no longer there.
/// - `container_gone`: the container was replaced or deleted.
/// - `filter`: the filter does not parse.
/// - `regex`: the filter has a regular expression that is not supported.
/// - `query`: the query does not parse, or it does not tell the columns of a table.
/// - `schema`: the schema does not parse.
/// - `schema_ref`: the schema refers to something outside itself.
/// - `counting`: a bulk change came before the count was complete.
/// - `too_large`: the record is too large to edit, duplicate or copy.
/// - `changed`: the file changed on disk, so it is not saved.
/// - `no_space`: there is not enough free space to save.
/// - `cannot_replace`: the file has several hard links, or its folder accepts no
///   new file.
/// - `locked`: another program holds the file.
/// - `write_failed`: writing failed midway. The file is unchanged.
/// - `exists`: the target of an export or of Save as exists.
/// - `upload`: an upload failed.
/// - `internal`: something went wrong inside bigjson.
/// - `outside_root`: nothing sends it now. A file of a session that waits for a word of
///   the user has `held` or `link` in `missing`, and no code.
/// - `saving`: the file is being saved.
/// - `bad_request`: the message cannot be read, its `op` is not known, or a field
///   is missing or has the wrong type. A fault of the page, not of the user. If
///   the message had no readable `id`, the event has no `re`.
/// - `not_open`: the file or view that the request names is not open.
/// - `read_failed`: the system reported an error while a file was read. The
///   message has the system's reason.
/// - `cancelled`: the request was stopped with `cancel`.
/// - `session_busy`: another bigjson has the session open.
/// - `session_damaged`: the state of the session cannot be read.
/// - `no_session`: the request needs an open session.
/// - `busy`: something runs that the request would stop, or the session is open; for a
///   download, too many of them wait already.
/// - `bad_name`: a session cannot have this name.
/// - `index_refused`: an index cannot be made or kept.
/// - `change_refused`: a change cannot be made: the new text is not JSON, the record is
///   marked deleted or broken, there is no room.
/// - `unsaved`: the open session cannot be written, so what has changed in it would be lost.
///   The answer that asks for `force`, as `busy` does.
/// - `stage_refused`: a stage cannot be added or changed, or is no longer there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    NotFound,
    NoPermission,
    IsFolder,
    Encoding,
    BadId,
    ContainerGone,
    Filter,
    Regex,
    Query,
    Schema,
    SchemaRef,
    Counting,
    TooLarge,
    Changed,
    NoSpace,
    CannotReplace,
    Locked,
    WriteFailed,
    Exists,
    Upload,
    Internal,
    OutsideRoot,
    Saving,
    BadRequest,
    NotOpen,
    ReadFailed,
    Cancelled,
    SessionBusy,
    SessionDamaged,
    NoSession,
    Busy,
    BadName,
    IndexRefused,
    StageRefused,
    ChangeRefused,
    Unsaved,
}
