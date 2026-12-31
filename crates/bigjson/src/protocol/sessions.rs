//! `session.*`: the named sessions of the user, and what a tab shows.
//!
//! A request names a session in its field `session`, and not in `id`: that is the
//! number of the request in the same JSON object. In answers it is `id`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::common::{ContainerPath, RecordId, is_false, nullable};
use super::events::ErrorCode;
use super::stages::{SearchIn, Stage, StageId};
use super::views::SchemaShow;

/// The name of a session's folder. It stays when the session is renamed. Taken from
/// the page only when it has the form of a folder name that bigjson makes; anything
/// else is `not_found` before the disk is touched.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct SessionId(pub String);

/// `session.list`: the sessions in the folder of sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionList {}

/// The answer to `session.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionListAnswer {
    /// The folder that holds them, as a full path.
    pub folder: String,
    /// The one that was used last comes first.
    pub sessions: Vec<SessionInfo>,
}

/// A session in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub id: SessionId,
    /// For a damaged one: the name of its folder.
    pub name: String,
    pub state: SessionState,
    /// The number of its files.
    pub files: u64,
    /// The names of the first three.
    pub first: Vec<String>,
    /// How many of its files came through a pipe: there is no other copy of these.
    pub piped: u64,
    /// Everything in its folder, in bytes.
    pub bytes: u64,
    /// In milliseconds since 1970, UTC.
    pub used_at: i64,
}

/// - `free`: it can be opened.
/// - `open`: it is the one that is open here.
/// - `elsewhere`: another bigjson has it open.
/// - `damaged`: its state cannot be read. It can only be deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum SessionState {
    Free,
    Open,
    Elsewhere,
    Damaged,
}

/// `session.open`: closes all files and opens those of a session, for all tabs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionOpen {
    /// `null` leaves the session: no session and no file is open then.
    #[serde(rename = "session", deserialize_with = "nullable")]
    pub id: Option<SessionId>,
    /// Stops the exports that run. Without it they are the reason for `busy`.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub force: bool,
}

/// The answer to `session.open` and `session.create`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SessionOpenAnswer {
    pub session: Option<OpenSession>,
}

/// `session.create`: makes a session and opens it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionCreate {
    pub name: String,
    pub files: SessionFiles,
    /// As in `session.open`. Only with `none`: with `current` nothing is closed.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub force: bool,
}

/// What a new session starts with: the files that are open now, or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum SessionFiles {
    Current,
    None,
}

/// `session.rename`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionRename {
    #[serde(rename = "session")]
    pub id: SessionId,
    pub name: String,
}

/// `session.duplicate`: a new session with the same files, filters and indexed
/// fields. The indexes themselves are built when it is opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionDuplicate {
    #[serde(rename = "session")]
    pub id: SessionId,
    pub name: String,
}

/// The answer to `session.duplicate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionDuplicateAnswer {
    pub id: SessionId,
}

/// `session.delete`: deletes a session with its indexes and copies, and no file of
/// the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionDelete {
    #[serde(rename = "session")]
    pub id: SessionId,
}

/// `session.save`: what this tab shows. The newest one of all tabs counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SessionSave {
    /// The session that the tab means. For another one than the open one, nothing is
    /// done: the tab has not heard yet of a switch. Absent: the open one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub session: Option<SessionId>,
    pub view: SessionView,
}

/// `session.mend`: files of the session that are not open. All of them are done before
/// one `files.updated` and one `session.updated` follow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionMend {
    /// The paths in `missing`.
    pub files: Vec<String>,
    pub how: MendHow,
    /// Where the file is now. Only with `move`, and then `files` has one entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path: Option<String>,
}

/// - `open`: try again, or open one that is held.
/// - `move`: the file is somewhere else now.
/// - `remove`: take them out of the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum MendHow {
    Open,
    Move,
    Remove,
}

/// The session that is open.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OpenSession {
    pub id: SessionId,
    pub name: String,
    /// The folder of sessions, only when it was given with `--session-dir`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub folder: Option<String>,
    /// What was on the screen when the session was used last.
    pub view: SessionView,
    /// Its files that are not open, and why.
    pub missing: Vec<MissingFile>,
    /// The paths of the open files that were another file than the saved state says when
    /// the session opened them, so that the places in them can differ. Left out when
    /// there are none, or when nobody can tell.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub changed: Vec<String>,
}

/// What a tab shows. Files are named by their full paths, as in `OpenFile`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct SessionView {
    /// The file on the screen.
    pub active: Option<String>,
    /// The containers that were looked at, at most 20 for each file, the newest
    /// first. The first one of a file is the one that it shows. The file on the screen can
    /// have 21: its list of the whole file stays when 20 lists with stages take all the room.
    pub places: Vec<SessionPlace>,
    /// The files in view, in the order of the list. Absent: `active` alone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub chosen: Vec<String>,
    /// What narrows all open files, lists and objects. Absent: a state of an older bigjson, in
    /// which each file has a filter of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub wanted: Option<Box<SessionWanted>>,
}

/// Search and filter of all open files.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionWanted {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub search: String,
    /// Where it looks, as `in` of a `StageFilter`. Only with a search.
    #[serde(rename = "searchIn", default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub search_in: Option<SearchIn>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(as = "Option<String>", optional)]
    pub filter: String,
}

/// A container and the place in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SessionPlace {
    pub file: String,
    pub container: ContainerPath,
    /// The filter that is applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub filter: Option<String>,
    /// The search that is applied to a list inside of a file. That of whole files is in `wanted`;
    /// a state of an older bigjson can have one here for a file that is one object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub search: Option<String>,
    /// As in `SessionWanted`.
    #[serde(rename = "searchIn", default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub search_in: Option<SearchIn>,
    /// The query of the last export of this container.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub query: Option<String>,
    /// The record at the top, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub anchor: Option<SessionAnchor>,
    /// The same place as a share of the bytes, for when the record is gone.
    pub fraction: f64,
    /// Its tree. Absent when there is none. From the server, an empty `text` means that a message
    /// had no room for the tree: the page asks for it with `stages.get`. From the page, that it
    /// does not have it, and tells only where each stage was left.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<SessionStage>>", optional)]
    pub stages: Vec<SessionStage>,
    /// The stage on the screen: `filter`, `anchor` and `fraction` are about it. Absent:
    /// all records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub stage: Option<StageId>,
    /// Its schema check. Absent: it was never used, or it is as it is at first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub check: Option<SessionCheck>,
}

/// The schema check of a container. `filter` is then the filter to which the user goes back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionCheck {
    /// The check is on the screen, and not the filter.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub on: bool,
    /// The text that the user has written. Absent: the inferred schema.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub schema: Option<String>,
    pub show: SchemaShow,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<String>,
}

/// A stage with the place at which it was left. The other fields are those of `Stage`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SessionStage {
    pub id: StageId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub parent: Option<StageId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    pub text: String,
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub rest: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub anchor: Option<SessionAnchor>,
    /// 0 for a stage that was never shown.
    pub fraction: f64,
}

/// The top line: a record, a line in it from 0, and the pixels above the edge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SessionAnchor {
    pub id: RecordId,
    pub line: u64,
    pub px: f64,
}

/// A file of the session that is not open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MissingFile {
    pub path: String,
    pub name: String,
    /// `not_found`, `no_permission`, `encoding`, `read_failed` and so on. `held`: somebody
    /// else named this file. `link`: the session is the user's own, and a link leads to a file
    /// out of its project now. For both, the user has not said yet that it may be opened.
    pub why: MissingWhy,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(untagged)]
pub enum MissingWhy {
    Failed(ErrorCode),
    Held(Held),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Held {
    Held,
    Link,
}

/// `session.updated`: another session is open, or none, or it has another name or
/// other missing files. Sent to all tabs, after `files.updated`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SessionUpdated {
    pub session: Option<OpenSession>,
}

impl From<SessionStage> for Stage {
    fn from(stage: SessionStage) -> Self {
        let SessionStage {
            id,
            parent,
            name,
            text,
            rest,
            ..
        } = stage;
        Self {
            id,
            parent,
            name,
            text,
            rest,
        }
    }
}
