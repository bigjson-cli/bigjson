//! `profile.get`, `analyze` and `schema.infer`: what is known about the fields
//! of a container, and what is built on it.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::common::{ContainerPath, FileId, RecordId, is_false};

/// `profile.get`: the fields of a container, taken from a sample. The answer
/// comes when there is a profile. Phase 1; suggestions from phase 2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ProfileGet {
    pub file: FileId,
    pub container: ContainerPath,
    /// Other files, whose records are sampled together with those of `file`. `container` is
    /// empty then. The records of a file that is one object are the values of its keys, and the
    /// answer has no `members`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<FileId>>", optional)]
    pub more: Vec<FileId>,
}

/// The answer to `profile.get`. Every share is a number from 0 to 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ProfileGetAnswer {
    /// The fields of the records, depth first, in the order they were first seen.
    pub fields: Vec<Field>,
    /// The members of an object container. Absent for a list, and for an object
    /// with too many members.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub members: Option<Vec<Member>>,
    /// Conditions worth trying, in the order of the groups. Empty in phase 1.
    pub suggestions: Vec<Suggestion>,
    /// The number of records in the sample.
    pub sampled: u64,
    /// The sample holds every record of the container, so its shares are exact:
    /// the UI does not mark them with `≈`.
    pub whole: bool,
    /// Fields were left out because there are too many. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub partly: bool,
}

/// A field that occurs in the sample.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    /// Path text as in Conditions, such as `user.email` or `items[].price`.
    pub path: String,
    /// The field is inside an array.
    pub in_array: bool,
    /// The share of records that have the field. Inside an array: the share of
    /// the objects around it that have it.
    pub presence: f64,
    /// The types seen, most frequent first.
    pub types: Vec<TypeShare>,
    /// The most frequent values, most frequent first. Empty when there are too
    /// many different ones.
    pub top: Vec<ValueShare>,
    /// Absent when no number was seen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub numbers: Option<NumberStats>,
    /// The format that most of the field's texts fit. Absent when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub format: Option<FormatShare>,
}

/// A type of a value, named as after `is` in Conditions. `integer` is used when
/// all numbers seen were whole, otherwise all of them count as `number`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum ValueType {
    String,
    Number,
    Integer,
    Boolean,
    Null,
    Array,
    Object,
}

/// A type with its share of the field's values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct TypeShare {
    #[serde(rename = "type")]
    pub kind: ValueType,
    pub share: f64,
}

/// A value with the share of records that have it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ValueShare {
    /// The value as JSON text, ready for a condition.
    pub value: String,
    pub share: f64,
}

/// The numbers seen in a field. Each is the text of a number that occurs in the
/// sample, exactly as it is written in the file, so that no digit is lost. The UI
/// formats it for display, without turning it into a JavaScript number when that
/// would change it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct NumberStats {
    pub min: String,
    pub median: String,
    /// 95% of the numbers are not above it.
    pub p95: String,
    pub max: String,
    /// `median` and `p95` are estimates. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub estimated: bool,
}

/// A format with the share of the field's texts that fit it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct FormatShare {
    /// As after `is` in Conditions, such as `email`.
    pub name: String,
    pub share: f64,
}

/// A member of an object container, for the sidebar and the "Zoom in" chips.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Member {
    pub id: RecordId,
    /// The name, unescaped.
    pub key: String,
    #[serde(rename = "type")]
    pub kind: ValueType,
    /// The number of items or members. `null` for a value that is neither an array
    /// nor an object, and while the index has not reached the end of the value.
    pub children: Option<u64>,
}

/// A suggested condition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Suggestion {
    pub group: SuggestionGroup,
    /// The condition.
    pub text: String,
    /// The estimated share of records that match.
    pub share: f64,
    /// The `path` of the field it is about. `null` when it is about whole records.
    pub field: Option<String>,
}

/// The heading of a suggestion, in the order of display: "Values", "Missing
/// fields", "Type outliers", "Format outliers", "Numbers", "Nulls and empties",
/// "Broken lines", "Large records".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum SuggestionGroup {
    Values,
    Missing,
    Types,
    Formats,
    Numbers,
    Empties,
    Broken,
    Large,
}

/// `analyze`: reads filter text for the editor. All positions count UTF-16
/// units from 0, as JavaScript does. Phase 2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Analyze {
    pub file: FileId,
    pub container: ContainerPath,
    /// Other files, whose fields are offered together with those of `file`. As in `profile.get`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<FileId>>", optional)]
    pub more: Vec<FileId>,
    pub text: String,
    pub cursor: u64,
    /// The answer has the tree of the filter. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub tree: bool,
}

/// The answer to `analyze`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AnalyzeAnswer {
    /// In order, without the white space between them.
    pub tokens: Vec<Token>,
    /// `null` when the text is a condition, or empty.
    pub error: Option<FilterError>,
    /// What may be inserted at the cursor, best first.
    pub completions: Vec<Completion>,
    /// The filter as levels and rows. Only when it was asked for. Absent when the text is empty,
    /// has an error, or has more than 500 nodes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tree: Option<FilterNode>,
}

/// A node of a filter, as the popup shows it. `start` and `end` are its place in the text; a
/// row and a level have their `not` in it, code has not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FilterNode {
    pub start: u64,
    pub end: u64,
    /// The result is turned around. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub not: bool,
    #[serde(flatten)]
    pub part: FilterPart,
}

/// - `level`: its nodes are joined with `join`. Only the top can have fewer than two.
/// - `row`: `field` as it is written, the word of the comparison, and what stands at its right:
///   nothing for `exists` and `missing`, every value of the list for `in` and `not in`.
/// - `code`: everything else, as it is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum FilterPart {
    Level {
        join: FilterJoin,
        nodes: Vec<FilterNode>,
    },
    Row {
        field: String,
        op: String,
        right: Vec<FilterValue>,
    },
    Code {
        text: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum FilterJoin {
    And,
    Or,
}

/// A value, or the other field, of a row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FilterValue {
    pub is: FilterValueKind,
    /// As it is written.
    pub text: String,
    /// Of a text: without its quotes and escapes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub plain: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum FilterValueKind {
    Text,
    Number,
    Bool,
    Null,
    Date,
    Pattern,
    Kind,
    Field,
}

/// A piece of the text of a filter or a query, for colouring.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Token {
    pub start: u64,
    /// After the last character.
    pub end: u64,
    #[serde(rename = "type")]
    pub kind: TokenKind,
}

/// The names are those of the preview's lexer and of its `t-…` style classes.
///
/// - `field`: a name in a path; `dot`: the `.` of a path; `meta`: a `$` name.
/// - `func`: the name of a function; `kind`: a type or format after `is`.
/// - `keyword`: a word such as `and`, `in` or `contains`; also `&&`, `||`, `!`.
/// - `op`: a comparison or a sign of arithmetic; `punct`: brackets, commas, and
///   the `*` of `[*]`.
/// - `name`: the name of a value in a query, such as `r`; `comment`: a comment there.
/// - `error`: text that is no token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum TokenKind {
    Field,
    Dot,
    Meta,
    Func,
    Keyword,
    Kind,
    String,
    Number,
    Date,
    Regex,
    Bool,
    Null,
    Op,
    Punct,
    Name,
    Comment,
    Error,
}

/// Why filter text is not a condition, or a text is no query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FilterError {
    pub start: u64,
    /// After the last character. Equal to `start` when something is missing at
    /// the end.
    pub end: u64,
    /// Without the column: the UI adds it.
    pub message: String,
}

/// An offer of the completion list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Completion {
    pub label: String,
    pub kind: CompletionKind,
    /// The text at the right of the row; may be empty.
    pub detail: String,
    /// Replaces the text between `from` and `to`.
    pub insert: String,
    pub from: u64,
    pub to: u64,
}

/// What a completion is. `record` is a `$` name, `type` a type or format after
/// `is`. Only for a query: `method`, and `query` for a whole one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum CompletionKind {
    Field,
    Function,
    Record,
    Operator,
    Value,
    Type,
    Method,
    Query,
}

/// `schema.infer`: a schema made from the field profile. Phase 4.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SchemaInfer {
    pub file: FileId,
    pub container: ContainerPath,
}

/// The answer to `schema.infer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SchemaInferAnswer {
    /// The text of the schema, indented.
    pub schema: String,
    /// Fields were left out, because the text would be too long. Absent means no.
    #[serde(default, skip_serializing_if = "is_false")]
    #[ts(as = "Option<bool>", optional)]
    pub partly: bool,
}
