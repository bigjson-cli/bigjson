//! `hello`, `prefs.*`, `fs.*`, `file.*` and `cancel`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::common::{Empty, FileId};
use super::sessions::OpenSession;
use super::views::ViewKind;

/// `hello`: the first request of a page. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Hello {}

/// The answer to `hello`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HelloAnswer {
    /// The version of bigjson. If it is not the page's own, the page reloads once.
    pub version: String,
    /// A random name for this run of the server.
    pub run: String,
    pub limits: Limits,
    /// The files that are open already, in the order they were opened.
    pub files: Vec<OpenFile>,
    /// A folder given on the command line: the file dialog opens there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub open_dialog: Option<String>,
    /// The named session that is open. Absent when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub session: Option<OpenSession>,
    /// How `file.show` shows a file. Absent when this page may not ask for it: it is on
    /// another computer, or nothing here can show a folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub shows_file: Option<ShowsFile>,
}

/// How a file is shown in its folder, by the system on which bigjson runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum ShowsFile {
    /// It is selected in the Finder of macOS.
    Finder,
    /// It is selected in the Explorer of Windows.
    Explorer,
    /// Its folder is opened.
    Folder,
}

/// The limits that the UI must know, so that it does not repeat their numbers.
/// Sizes are in bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    /// The highest `count` of `view.window`.
    pub window_records: u64,
    /// The largest record or value that is sent whole when it is opened.
    pub open_whole: u64,
    /// The largest record or value for `full` in `record.get`, for copying.
    pub copy: u64,
    /// The largest record that can be edited as JSON.
    pub raw_edit: u64,
    /// The largest record that can be duplicated.
    pub duplicate: u64,
    /// The most ids in `keep` of `view.hint`.
    pub keep_ids: u64,
    /// How much of a file's start, and of its end, the hashes `head` and `tail`
    /// cover. For a shorter file both cover all of it.
    pub hash: u64,
    /// The largest message, in either direction.
    pub message: u64,
}

/// `prefs.get`: reads all preferences. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PrefsGet {}

/// The answer to `prefs.get`: all preferences, and the histories of filters and
/// queries.
/// Recent files are not here: `fs.recent` answers with them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Prefs {
    /// `null` until the user has chosen one: the system decides.
    pub theme: Option<Theme>,
    pub wrap: bool,
    pub colours: bool,
    /// The depth that records open to. `null` means "All".
    pub depth: Option<u32>,
    /// How the popup shows the filter.
    pub filter_view: FilterView,
    /// The filters used, newest first.
    pub history: Vec<HistoryEntry>,
    /// The queries used, newest first.
    pub queries: Vec<HistoryEntry>,
}

/// `prefs.set`: stores one preference. `key` is the name of a field of the
/// answer to `prefs.get`, and `value` its new value. The histories change in
/// steps instead, so that two tabs do not overwrite each other's filters.
/// Phase 1; the history from phase 2, that of queries from phase 2y.
///
/// - `historyUse`: a filter was used. It comes first, and keeps its star if it
///   was there already. The oldest ones without a star are dropped when there are
///   too many.
/// - `historyStar`: sets or takes away the star of a filter, which stays in its
///   place. For a text that is not in the list it does nothing.
/// - `historyClear`: drops every filter without a star.
/// - `queryUse`, `queryStar`, `queryClear`: the same for the queries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "key", content = "value", rename_all = "camelCase")]
pub enum PrefsSet {
    Theme(Theme),
    Wrap(bool),
    Colours(bool),
    Depth(Option<u32>),
    FilterView(FilterView),
    HistoryUse(String),
    HistoryStar(HistoryEntry),
    HistoryClear(Empty),
    QueryUse(String),
    QueryStar(HistoryEntry),
    QueryClear(Empty),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    Light,
}

/// The filter in the popup: as its text, or as levels and rows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum FilterView {
    Code,
    #[default]
    Tree,
}

/// A filter or a query in its history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct HistoryEntry {
    pub text: String,
    pub starred: bool,
}

/// `fs.list`: lists a folder. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FsList {
    /// The folder. An empty text means the folder bigjson was started in.
    pub path: String,
    /// List every file, not only JSON-like ones.
    pub all: bool,
}

/// The answer to `fs.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FsListAnswer {
    /// The full path of the folder.
    pub path: String,
    /// The folder around it, or `null` if there is none that may be listed.
    pub parent: Option<String>,
    pub entries: Vec<FsEntry>,
    /// There are more entries than were sent.
    pub cut: bool,
}

/// A file or folder in the answer to `fs.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FsEntry {
    pub name: String,
    pub kind: FsKind,
    /// In bytes. `null` for a folder, and when it cannot be read.
    pub size: Option<u64>,
    /// In milliseconds since 1970, UTC, as `File.lastModified` in a browser.
    /// `null` when it cannot be read.
    pub mtime: Option<i64>,
}

/// What a path leads to, after following links.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum FsKind {
    File,
    Folder,
}

/// `fs.complete`: completes a path that is being typed. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FsComplete {
    pub prefix: String,
}

/// The answer to `fs.complete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FsCompleteAnswer {
    /// Full paths. That of a folder ends with the separator.
    pub paths: Vec<String>,
}

/// `fs.recent`: the files opened last. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FsRecent {}

/// The answer to `fs.recent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FsRecentAnswer {
    /// Newest first.
    pub files: Vec<RecentFile>,
}

/// A file in the answer to `fs.recent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RecentFile {
    pub path: String,
    pub name: String,
    /// In bytes. `null` when the file cannot be read now.
    pub size: Option<u64>,
    /// In milliseconds since 1970, UTC. `null` when the file cannot be read now.
    pub mtime: Option<i64>,
}

/// `fs.locate`: looks for a file that was dropped on the page. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FsLocate {
    pub name: String,
    pub size: u64,
    /// `File.lastModified` of the browser: milliseconds since 1970, UTC.
    pub mtime: i64,
    /// SHA-256 of the start of the file, as 64 lower-case hex digits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub head: Option<String>,
    /// SHA-256 of the end of the file, in the same form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tail: Option<String>,
}

/// The answer to `fs.locate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FsLocateAnswer {
    pub matches: Vec<LocatedFile>,
    /// The hashes were compared. If `false`, the user confirms the match.
    pub sure: bool,
}

/// A match in the answer to `fs.locate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LocatedFile {
    pub path: String,
}

/// How the content of a file is read: `jsonl` has one record on each line,
/// `json` is a single document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Jsonl,
    Json,
}

/// `file.open`: opens a file, or finds the one that is open already. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FileOpen {
    pub path: String,
    /// Absent: the content and the name decide.
    #[serde(default, rename = "as", skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<FileKind>,
}

/// The answer to `file.open`, `file.reload` and `save.as`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FileAnswer {
    pub file: OpenFile,
}

/// An open file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct OpenFile {
    pub id: FileId,
    /// The full path.
    pub path: String,
    /// For display: the last part of the path, or, for a copy, the name it was
    /// dropped with.
    pub name: String,
    pub kind: FileKind,
    /// Whether the file is a list of records. `object`: it is looked at on its own, and no other
    /// file can be in view beside it.
    pub holds: ViewKind,
    /// In bytes, as on disk.
    pub size: u64,
    /// The number of pending changes.
    pub pending: u64,
    /// The number of records in the file, without pending changes. `null` until
    /// the file is indexed; `index.progress` has the number so far.
    pub records: Option<u64>,
    /// Only for the copy of standard input. Closing that one deletes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub input: Option<InputState>,
    /// What its indexes on fields take on the disk, in bytes. Absent when there are
    /// none. Closing the file deletes them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub indexes: Option<u64>,
    /// How often it was read again and was another one: a record id, and so a container path,
    /// leads elsewhere since. What had a name is found by `container.named`. A save is not
    /// counted, it tells the new ids. Absent: never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub moved: Option<u64>,
}

/// Whether more of standard input can come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum InputState {
    Arriving,
    /// It has ended, or it cannot be read or stored any further.
    Ended,
}

/// `file.close`: closes a file for all tabs. Its pending changes are lost. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FileClose {
    pub file: FileId,
    /// The `rev` of the pending changes that may be lost. Absent, or an older one, while
    /// there are some: error `busy`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub drop: Option<u64>,
}

/// `file.reload`: reads the file again from disk, also as another kind. Its
/// pending changes are lost. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FileReload {
    pub file: FileId,
    /// As in `file.close`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub drop: Option<u64>,
    /// Absent: the kind stays.
    #[serde(default, rename = "as", skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<FileKind>,
}

/// `file.show`: shows the file in its folder, on the screen of the computer on which bigjson
/// runs. Refused for a page on another computer, and for a copy in a folder of bigjson.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FileShow {
    pub file: FileId,
}

/// `cancel`: stops another request. The stopped request ends with the error
/// `cancelled`; a stopped count ends with `cancelled` in `view.count`. For a
/// `record.get` it stops the reading of a very large record. Phase 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Cancel {
    /// The `id` of a `view.window`, `view.open`, `record.get`, `save`, `save.as`,
    /// `export` or `export.preview`.
    pub target: u64,
}
