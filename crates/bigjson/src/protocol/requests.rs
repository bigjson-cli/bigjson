//! The table of requests, and the envelopes of requests and answers.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::changes::{
    BulkPreview, BulkPreviewAnswer, ChangeAdd, ChangeAddAnswer, ChangeDiscard, ChangeList,
    ChangeListAnswer, ChangeRedo, ChangeRevert, ChangeUndo, ChangesExport, ChangesExportAnswer,
    ContainerFind, ContainerFindAnswer, ContainerNamed, Export, ExportAnswer, Save, SaveAnswer,
    SaveAs,
};
use super::common::Empty;
use super::fields::{
    Analyze, AnalyzeAnswer, ProfileGet, ProfileGetAnswer, SchemaInfer, SchemaInferAnswer,
};
use super::files::{
    Cancel, FileAnswer, FileClose, FileOpen, FileReload, FileShow, FsComplete, FsCompleteAnswer,
    FsList, FsListAnswer, FsLocate, FsLocateAnswer, FsRecent, FsRecentAnswer, Hello, HelloAnswer,
    Prefs, PrefsGet, PrefsSet,
};
use super::indexes::{
    ContainerIndexes, IndexCreate, IndexDelete, IndexList, IndexRebuild, IndexStop, StorageClear,
    StorageClearAnswer, StorageGet, StorageGetAnswer,
};
use super::queries::{ExportPreview, ExportPreviewAnswer, QueryAnalyze, QueryAnalyzeAnswer};
use super::sessions::{
    SessionCreate, SessionDelete, SessionDuplicate, SessionDuplicateAnswer, SessionList,
    SessionListAnswer, SessionMend, SessionOpen, SessionOpenAnswer, SessionRename, SessionSave,
};
use super::stages::{StagesAnswer, StagesChange, StagesGet, StagesText, StagesTextAnswer};
use super::tallies::{TallyClose, TallyOpen, TallyOpenAnswer};
use super::views::{
    RecordGet, RecordGetAnswer, ViewClose, ViewHint, ViewOpen, ViewOpenAnswer, ViewWindow,
    ViewWindowAnswer,
};

/// A request as it travels: `{"id": 7, "op": "view.window", …}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct RequestMessage {
    /// Chosen by the page, different for each request of a connection.
    pub id: u64,
    #[serde(flatten)]
    pub request: ClientRequest,
}

/// An answer as it travels: `{"re": 7, …}`. `T` is the answer type of the
/// request with that id. A failed request gets the event `error` instead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct AnswerMessage<T> {
    /// The `id` of the request.
    pub re: u64,
    #[serde(flatten)]
    pub answer: T,
}

/// The fields of one kind of request, with its name and its type of answer.
pub trait RequestBody: Serialize + DeserializeOwned {
    /// The value of `op`.
    const OP: &'static str;
    type Answer: Serialize + DeserializeOwned;
}

/// Builds everything that depends on the list of requests from one table.
macro_rules! requests {
    ($($body:ident $op:literal => $answer:ident;)*) => {
        /// A request: its name in `op`, and its fields beside it.
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
        #[serde(tag = "op")]
        pub enum ClientRequest {
            $(#[serde(rename = $op)] $body($body),)*
        }

        impl ClientRequest {
            /// The name of every request, in the order of the table.
            pub const OPS: &'static [&'static str] = &[$($op),*];
        }

        /// From the name of a request to the type of its answer. Only for
        /// TypeScript: no value of this type is ever made.
        #[derive(TS)]
        #[expect(non_snake_case, reason = "the fields have the names of the types")]
        pub struct Answers {
            $(#[ts(rename = $op)] pub $body: $answer,)*
        }

        $(impl RequestBody for $body {
            const OP: &'static str = $op;
            type Answer = $answer;
        })*
    };
}

// The order is that of the table in section 12 of the design spec.
requests! {
    Hello "hello" => HelloAnswer;
    PrefsGet "prefs.get" => Prefs;
    PrefsSet "prefs.set" => Empty;
    FsList "fs.list" => FsListAnswer;
    FsComplete "fs.complete" => FsCompleteAnswer;
    FsRecent "fs.recent" => FsRecentAnswer;
    FsLocate "fs.locate" => FsLocateAnswer;
    FileOpen "file.open" => FileAnswer;
    FileClose "file.close" => Empty;
    FileReload "file.reload" => FileAnswer;
    FileShow "file.show" => Empty;
    ViewOpen "view.open" => ViewOpenAnswer;
    ViewWindow "view.window" => ViewWindowAnswer;
    ViewHint "view.hint" => Empty;
    ViewClose "view.close" => Empty;
    TallyOpen "tally.open" => TallyOpenAnswer;
    TallyClose "tally.close" => Empty;
    RecordGet "record.get" => RecordGetAnswer;
    ProfileGet "profile.get" => ProfileGetAnswer;
    Analyze "analyze" => AnalyzeAnswer;
    Export "export" => ExportAnswer;
    QueryAnalyze "query.analyze" => QueryAnalyzeAnswer;
    ExportPreview "export.preview" => ExportPreviewAnswer;
    Cancel "cancel" => Empty;
    SessionList "session.list" => SessionListAnswer;
    SessionOpen "session.open" => SessionOpenAnswer;
    SessionCreate "session.create" => SessionOpenAnswer;
    SessionRename "session.rename" => Empty;
    SessionDuplicate "session.duplicate" => SessionDuplicateAnswer;
    SessionDelete "session.delete" => Empty;
    SessionSave "session.save" => Empty;
    SessionMend "session.mend" => Empty;
    IndexList "index.list" => ContainerIndexes;
    IndexCreate "index.create" => Empty;
    IndexRebuild "index.rebuild" => Empty;
    IndexStop "index.stop" => Empty;
    IndexDelete "index.delete" => Empty;
    StagesGet "stages.get" => StagesAnswer;
    StagesChange "stages.change" => StagesAnswer;
    StagesText "stages.text" => StagesTextAnswer;
    StorageGet "storage.get" => StorageGetAnswer;
    StorageClear "storage.clear" => StorageClearAnswer;
    ChangeAdd "change.add" => ChangeAddAnswer;
    ChangeUndo "change.undo" => Empty;
    ChangeRedo "change.redo" => Empty;
    ChangeDiscard "change.discard" => Empty;
    ChangeRevert "change.revert" => Empty;
    ChangeList "change.list" => ChangeListAnswer;
    ChangesExport "changes.export" => ChangesExportAnswer;
    BulkPreview "bulk.preview" => BulkPreviewAnswer;
    ContainerFind "container.find" => ContainerFindAnswer;
    ContainerNamed "container.named" => ContainerFindAnswer;
    Save "save" => SaveAnswer;
    SaveAs "save.as" => FileAnswer;
    SchemaInfer "schema.infer" => SchemaInferAnswer;
}
