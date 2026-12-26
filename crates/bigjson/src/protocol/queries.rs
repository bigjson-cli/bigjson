//! `export.preview` and `query.analyze`, and how an export is written (design spec,
//! section 11a). `export` itself is in `changes`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::common::{ContainerPath, FileId, ViewId};
use super::fields::{Completion, FilterError, Token};

/// The formats of an export. `jsonl` has one output on each line, `json` is one
/// array. `csv` and `tsv` are tables: a line of names, and a line for each output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Jsonl,
    Json,
    Csv,
    Tsv,
}

/// What stands for a value that is not there: `"omit"`, or `{"value": …}` with JSON
/// text, such as `{"value": "null"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum MissingValue {
    Omit,
    Value(String),
}

/// `export.preview`: the beginning of what an `export` with the same fields would
/// write. Phase 2y.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ExportPreview {
    pub view: ViewId,
    pub format: ExportFormat,
    /// As in `export`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub query: Option<String>,
    /// As in `export`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub missing: Option<MissingValue>,
    /// As in `export`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub guard: Option<bool>,
}

/// The answer to `export.preview`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ExportPreviewAnswer {
    /// Ends with `…` when an output was cut.
    pub text: String,
    /// The number of outputs in `text`.
    pub outputs: u64,
    /// The number of records that were looked at.
    pub looked: u64,
    /// The number of broken records among them that were left out.
    pub skipped: u64,
    /// The number of records that are missing for their size or their work, as in the
    /// answer to `export`: those among the ones looked at that the query could not
    /// finish, and those up to there that the filter could not test. The latter are not in
    /// `looked`.
    pub failed: u64,
    pub end: PreviewEnd,
}

/// Why a preview ends: `all` records of the view were looked at, a `limit` was
/// reached, or the `time` was up while the next match was still looked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum PreviewEnd {
    All,
    Limit,
    Time,
}

/// `query.analyze`: reads the text of a query for the editor. Positions as in
/// `analyze`. Phase 2y.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct QueryAnalyze {
    pub file: FileId,
    pub container: ContainerPath,
    pub text: String,
    pub cursor: u64,
    /// For a table, a query whose columns the text does not tell is an error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub format: Option<ExportFormat>,
}

/// The answer to `query.analyze`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct QueryAnalyzeAnswer {
    /// In order, without the white space between them.
    pub tokens: Vec<Token>,
    /// `null` when the text can be read, and when it holds no query. An error that is
    /// about no place goes from 0 to 0.
    pub error: Option<FilterError>,
    /// What may be inserted at the cursor, best first.
    pub completions: Vec<Completion>,
    /// The names of the columns, when the text tells them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub columns: Option<Vec<String>>,
    /// Each record is built in memory as a whole, which is slower.
    pub whole: bool,
}
