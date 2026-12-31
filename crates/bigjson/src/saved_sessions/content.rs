//! The state of a session as it is in the file: one line of JSON, and one with its
//! seal.
//!
//! What is read here can come from anybody. What is written here can always be read
//! again: [`tidy`] and [`Content::fitted`] leave out the rest.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use bigjson_core::limits::{
    FIELD_INDEXES_MAX, SCHEMA_MAX_BYTES, SESSION_FILES_MAX, SESSION_PLACES_MAX,
    VIOLATION_KIND_ASKED_MAX_BYTES,
};
use bigjson_core::saved::Seal;
use bigjson_text::{Text, sessions};
use serde::{Deserialize, Serialize};
use serde_json::json;
use serde_json::value::RawValue;
use subtle::ConstantTimeEq;

use super::entry::{Entry, values};
use super::names::{is_copy_name, is_key};
use super::project::{Place, is_full};
use super::{
    FileKey, FilePlace, IndexedFields, NamedContainer, Origin, SavedFile, State, checked_name,
};
use crate::browse::shown_path;
use crate::failure::Failure;
use crate::prefs::{check_length, check_query_length};
use crate::protocol::{
    ContainerPath, ErrorCode, FileKind, HistoryEntry, SearchIn, SessionAnchor, SessionCheck,
    SessionPlace, SessionStage, SessionView, SessionWanted, StageId,
};

const FORMAT: u64 = 1;

/// The line with the seal, with both line ends.
const SEAL_LINE_BYTES: usize = r#"{"seal":""}"#.len() + 64 + 2;

/// The most values that a state holds: texts, numbers, lists and objects. Each takes
/// room in memory, however short it is in the file. 500 files with 20 places and 20
/// entries of `named` each, 200 filters and 200 queries have about 204,000 when the
/// containers lie 2 steps deep, and about 444,000 with 10 steps. A schema check in each
/// place is 50,000 more.
pub(super) const VALUES_MAX: usize = 500_000;

/// The longest reason for a state that cannot be used.
const REASON_MAX_CHARS: usize = 300;

/// What a session remembers, with what is only in the file.
#[derive(Clone, Default)]
pub(super) struct Content {
    pub state: State,
    /// In milliseconds since 1970, UTC.
    pub used_at: i64,
    unknown: Unknown,
}

/// A state that has room in its file.
pub(super) struct Fitted {
    /// The first line of the file.
    pub line: Vec<u8>,
    pub content: Content,
    /// Why files were left out.
    pub refused: Vec<Failure>,
    pub lost_trees: LostTrees,
    /// How often the whole state was written out for it.
    // not a text: the reason of a lint
    #[cfg_attr(not(test), expect(dead_code, reason = "a test looks at it"))]
    pub rounds: usize,
}

/// How many lists of a file had a tree of stages for which there is no room, by the path of
/// the file.
pub(super) type LostTrees = BTreeMap<String, usize>;

/// What was taken out of a state.
#[derive(Default)]
pub(super) struct LeftOut {
    /// A sentence for each file.
    pub files: Vec<Failure>,
    pub trees: LostTrees,
}

/// What a state has too much.
struct Over {
    bytes: usize,
    values: usize,
}

impl Over {
    fn is_none(&self) -> bool {
        self.bytes == 0 && self.values == 0
    }

    /// An entry of a list goes. It need not be exact: what is left is looked at again.
    fn drop_entry(&mut self, entry: &impl Serialize) {
        let text = serde_json::to_string(entry).unwrap_or_default();
        // With its comma, which `values` counts already.
        self.bytes = self.bytes.saturating_sub(text.len() + 1);
        self.values = self.values.saturating_sub(values(&text));
    }
}

impl Fitted {
    /// Refuses a state in which a file has no room.
    ///
    /// # Errors
    ///
    /// `too_large`.
    pub fn with_all_files(self) -> Result<Self, Failure> {
        if self.refused.is_empty() {
            return Ok(self);
        }
        Err(Failure::said(
            ErrorCode::TooLarge,
            sessions::NO_ROOM_FOR_NAME.clone(),
        ))
    }
}

/// A state that cannot be used.
#[derive(Debug, Default)]
pub(super) struct Damaged {
    /// What can be read of it all the same.
    pub name: Option<String>,
    pub used_at: Option<i64>,
    pub reason: String,
}

impl Damaged {
    /// `reason` can quote what somebody else wrote.
    pub fn new(reason: &str) -> Self {
        let reason = reason.chars().take(REASON_MAX_CHARS);
        Self {
            reason: reason
                .map(|letter| if letter.is_control() { ' ' } else { letter })
                .collect(),
            ..Self::default()
        }
    }
}

/// How a state names files: seen from the folder of its session.
#[derive(Clone, Copy)]
pub(super) struct Context<'a> {
    pub place: &'a Place,
    /// The folder of copies of the session.
    pub copies: &'a Path,
}

/// Fields that this version does not know, as they are written.
type Others = BTreeMap<String, Box<RawValue>>;

/// The fields that this version does not know, by the entry in which they stand: its
/// kind, and what tells it from others. They are written again with that entry.
#[derive(Clone, Default)]
struct Unknown(HashMap<Vec<String>, Others>);

impl Unknown {
    fn keep(&mut self, entry: &[&str], fields: Others) {
        if !fields.is_empty() {
            self.0.insert(owned(entry), fields);
        }
    }

    fn of(&self, entry: &[&str]) -> Others {
        if self.0.is_empty() {
            return Others::new();
        }
        self.0.get(&owned(entry)).cloned().unwrap_or_default()
    }
}

fn owned(entry: &[&str]) -> Vec<String> {
    entry.iter().map(|&part| part.to_owned()).collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Line {
    format: u64,
    name: String,
    used_at: i64,
    files: Vec<FileEntry>,
    view: ViewEntry,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    named: Vec<NamedEntry>,
    history: Vec<HistoryLine>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    queries: Vec<HistoryLine>,
    #[serde(flatten)]
    unknown: Others,
}

#[derive(Serialize)]
struct FileEntry {
    key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    copy: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<FileKind>,
    origin: OriginEntry,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    held: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    link: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    indexed: Vec<IndexedEntry>,
    #[serde(flatten)]
    unknown: Others,
}

#[derive(Serialize)]
struct OriginEntry {
    from: From,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(flatten)]
    unknown: Others,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum From {
    Named,
    Manifest,
    Folder,
    Pipe,
    Dropped,
}

#[derive(Serialize)]
struct IndexedEntry {
    container: ContainerPath,
    fields: Vec<String>,
    #[serde(flatten)]
    unknown: Others,
}

#[derive(Default, Serialize)]
struct ViewEntry {
    active: Option<FileName>,
    places: Vec<PlaceEntry>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    chosen: Vec<FileName>,
    #[serde(skip_serializing_if = "Option::is_none")]
    wanted: Option<Box<SessionWanted>>,
    #[serde(flatten)]
    unknown: Others,
}

/// A file in the view.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum FileName {
    Path(String),
    Copy { copy: String },
}

/// The fields in `anchor` that are not known are not kept: it is another one after
/// each movement.
#[derive(Serialize)]
struct PlaceEntry {
    file: FileName,
    container: ContainerPath,
    #[serde(skip_serializing_if = "Option::is_none")]
    filter: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    search: Option<String>,
    #[serde(rename = "searchIn", skip_serializing_if = "Option::is_none")]
    search_in: Option<SearchIn>,
    #[serde(skip_serializing_if = "Option::is_none")]
    query: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    anchor: Option<SessionAnchor>,
    fraction: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    stages: Vec<SessionStage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stage: Option<StageId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    check: Option<SessionCheck>,
    #[serde(flatten)]
    unknown: Others,
}

#[derive(Serialize)]
struct NamedEntry {
    /// The key of the file.
    file: String,
    container: ContainerPath,
    names: Vec<String>,
    #[serde(flatten)]
    unknown: Others,
}

/// A filter or a query.
#[derive(Serialize)]
struct HistoryLine {
    text: String,
    starred: bool,
    #[serde(flatten)]
    unknown: Others,
}

/// The first line of a file, and what the second one says that its seal is.
pub(super) fn split(bytes: &[u8]) -> (&[u8], Option<String>) {
    let end = bytes.iter().position(|&byte| byte == b'\n');
    let (line, rest) = end.map_or((bytes, &[][..]), |end| (&bytes[..end], &bytes[end + 1..]));
    // Git can have changed the line ends of a shared session.
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    #[derive(Deserialize)]
    struct SealLine {
        seal: String,
    }
    // With both line ends of Windows. More is no seal of bigjson.
    let seal = (rest.len() <= SEAL_LINE_BYTES)
        .then(|| serde_json::from_slice::<SealLine>(rest).ok())
        .flatten();
    (line, seal.map(|line| line.seal))
}

/// Both lines, as they are in the file.
pub(super) fn sealed(line: &[u8], seal: &Seal) -> Vec<u8> {
    let mut text = line.to_vec();
    let seal = json!({ "seal": digits(seal, line) });
    text.extend_from_slice(format!("\n{seal}\n").as_bytes());
    text
}

pub(super) fn is_sealed(line: &[u8], given: Option<&str>, seal: &Seal) -> bool {
    given.is_some_and(|given| {
        let right = digits(seal, line);
        given.as_bytes().ct_eq(right.as_bytes()).into()
    })
}

fn digits(seal: &Seal, line: &[u8]) -> String {
    let seal = seal.of(line);
    seal.iter().map(|byte| format!("{byte:02x}")).collect()
}

impl Content {
    pub fn new(state: State, used_at: i64) -> Self {
        Self {
            state,
            used_at,
            unknown: Unknown::default(),
        }
    }

    /// Reads the first line of a file.
    pub fn read(line: &[u8], context: Context) -> Result<Self, Damaged> {
        let entry = str::from_utf8(line)
            .map_err(|error| sessions::not_utf8(error).into())
            .and_then(|line| {
                if values(line) > VALUES_MAX {
                    return Err(sessions::too_many_values(VALUES_MAX as u64).into());
                }
                Entry::read(line)
            });
        let mut entry = entry.map_err(|reason| Damaged::new(&reason))?;
        // For a state that is of no use: which session it is.
        let name = entry.peek::<String>("name");
        let name = name.and_then(|name| checked_name(&name).ok());
        let used_at = entry.peek("usedAt");
        let read = match entry.peek::<u64>("format") {
            Some(FORMAT) => Self::from_entry(&mut entry, context),
            Some(1..) => Err(sessions::NEWER_VERSION.to_string()),
            _ => Err(sessions::NO_FORMAT.to_string()),
        };
        read.map_err(|reason| Damaged {
            name,
            used_at,
            ..Damaged::new(&reason)
        })
    }

    fn from_entry(line: &mut Entry, context: Context) -> Result<Self, String> {
        let mut unknown = Unknown::default();
        let _: Option<u64> = line.take("format")?;
        let name: String = line.need("name")?;
        let name = checked_name(&name).map_err(|_| sessions::NAME_NOT_ALLOWED.to_string())?;
        let used_at = line.need("usedAt")?;
        let entries: Vec<&RawValue> = line.need("files")?;
        if entries.len() > SESSION_FILES_MAX {
            return Err(sessions::more_files_than(SESSION_FILES_MAX as u64).into());
        }
        let mut keys = HashSet::new();
        let mut files = Vec::with_capacity(entries.len());
        for entry in entries {
            let file = file_of(Entry::read(entry.get())?, context, &mut unknown)?;
            if !keys.insert(file.key.clone()) {
                return Err(sessions::SAME_KEY.to_string());
            }
            files.push(file);
        }
        let view = match line.take::<&RawValue>("view")? {
            Some(view) => view_of(Entry::read(view.get())?, context, &mut unknown)?,
            None => SessionView::default(),
        };
        let history = history_of(line, "history", FILTER, &mut unknown)?;
        let queries = history_of(line, "queries", QUERY, &mut unknown)?;
        let mut named = Vec::new();
        for mut entry in line.list("named")? {
            let file = key_of(&mut entry, "file")?;
            let container = entry.need("container")?;
            let names = entry.need("names")?;
            let others = entry.others();
            unknown.keep(&["named", &file.0, &text_of(&container)], others);
            named.push(NamedContainer {
                file,
                container,
                names,
            });
        }
        unknown.keep(&["state"], line.others());
        let mut state = State {
            name,
            files,
            view,
            history,
            queries,
            named,
        };
        // What it has too much was never there for this bigjson, so nobody is told.
        cut(&mut state);
        // An older bigjson takes a file out of the session and leaves its name here.
        drop_strange_choice(&mut state, context);
        Ok(Self {
            state,
            used_at,
            unknown,
        })
    }

    /// The bytes of the fields that are not known, with their names.
    #[cfg(test)]
    pub fn unknown_bytes(&self) -> usize {
        let fields = self.unknown.0.values().flatten();
        fields
            .map(|(name, value)| name.len() + value.get().len())
            .sum()
    }

    /// The first line of the file.
    pub fn line(&self, context: Context) -> Result<Vec<u8>, serde_json::Error> {
        let Self {
            state,
            used_at,
            unknown,
        } = self;
        serde_json::to_vec(&Line {
            format: FORMAT,
            name: state.name.clone(),
            used_at: *used_at,
            files: state
                .files
                .iter()
                .map(|file| file_entry(file, context, unknown))
                .collect(),
            view: ViewEntry {
                active: state
                    .view
                    .active
                    .as_deref()
                    .map(|file| context.name_of(file)),
                places: state
                    .view
                    .places
                    .iter()
                    .map(|place| place_entry(place, context, unknown))
                    .collect(),
                chosen: (state.view.chosen.iter())
                    .map(|file| context.name_of(file))
                    .collect(),
                wanted: state.view.wanted.clone(),
                unknown: unknown.of(&["view"]),
            },
            named: state
                .named
                .iter()
                .map(|named| NamedEntry {
                    file: named.file.0.clone(),
                    container: named.container.clone(),
                    names: named.names.clone(),
                    unknown: unknown.of(&["named", &named.file.0, &text_of(&named.container)]),
                })
                .collect(),
            history: history_lines(&state.history, FILTER, unknown),
            queries: history_lines(&state.queries, QUERY, unknown),
            unknown: unknown.of(&["state"]),
        })
    }

    /// What there is room for. Until the whole file has at most `max` bytes, the oldest
    /// filters and queries without a star are dropped, then the oldest places without work of
    /// the user ([`has_work`]), then the other places, then the files that were added last.
    /// This one stays as it is.
    ///
    /// # Errors
    ///
    /// `write_failed`: it is too large without them, too.
    pub fn fitted(&self, context: Context, max: u64) -> Result<Fitted, NotSaved> {
        let max = usize::try_from(max).unwrap_or(usize::MAX);
        let mut refused = Vec::new();
        let mut content = self.clone();
        let entries =
            |state: &State| state.history.len() + state.queries.len() + state.view.places.len();
        let mut rounds = 0;
        loop {
            rounds += 1;
            let line = content
                .line(context)
                .map_err(|error| NotSaved::new(&error))?;
            let bytes = line.len() + SEAL_LINE_BYTES;
            let values = str::from_utf8(&line).map_or(0, values);
            let mut over = Over {
                bytes: bytes.saturating_sub(max),
                values: values.saturating_sub(VALUES_MAX),
            };
            if over.is_none() {
                let dropped = entries(&self.state) - entries(&content.state);
                if dropped > 0 {
                    tracing::warn!(
                        "The session {} is full. Left out {dropped} of its oldest filters, \
                         queries and places",
                        self.state.name
                    );
                }
                return Ok(Fitted {
                    line,
                    lost_trees: self.lost_in(&content),
                    content,
                    refused,
                    rounds,
                });
            }
            let room = if over.bytes > 0 {
                sessions::room_in_bytes(max as u64)
            } else {
                sessions::room_in_values(VALUES_MAX as u64)
            };
            let state = &mut content.state;
            let before = entries(state) + state.named.len();
            // The filters first: a query is longer to write again.
            drop_oldest(&mut state.history, &mut over, |entry| !entry.starred);
            drop_oldest(&mut state.queries, &mut over, |entry| !entry.starred);
            drop_oldest_places(&mut state.view, &mut over);
            drop_names(state, context);
            if entries(state) + state.named.len() < before {
                continue;
            }
            if state.files.is_empty() {
                return Err(NotSaved::new(&sessions::STARS_TOO_LARGE));
            }
            while !over.is_none()
                && let Some(file) = state.files.pop()
            {
                over.drop_entry(&file_entry(&file, context, &content.unknown));
                refused.push(not_remembered(ErrorCode::TooLarge, &file, &room));
            }
            drop_names(state, context);
            drop_strange_choice(state, context);
        }
    }

    /// The lists with a tree of stages that `fitted` does not have any more.
    fn lost_in(&self, fitted: &Self) -> LostTrees {
        let mut trees = trees_in(&self.state);
        for (file, left) in trees_in(&fitted.state) {
            if let Some(count) = trees.get_mut(&file) {
                *count -= left.min(*count);
            }
        }
        trees.retain(|_, count| *count > 0);
        trees
    }

    /// Gives the files other keys: they are in another session now.
    pub fn with_keys(
        &mut self,
        mut new: impl FnMut() -> std::io::Result<String>,
    ) -> std::io::Result<()> {
        let mut keys = HashMap::new();
        for file in &mut self.state.files {
            let key = new()?;
            keys.insert(std::mem::replace(&mut file.key.0, key.clone()), key);
        }
        for named in &mut self.state.named {
            if let Some(key) = keys.get(&named.file.0) {
                named.file.0.clone_from(key);
            }
        }
        let unknown = std::mem::take(&mut self.unknown.0);
        for (mut entry, fields) in unknown {
            let has_key = ["file", "origin", "indexed", "named"].contains(&entry[0].as_str());
            if has_key && let Some(key) = keys.get(&entry[1]) {
                entry[1].clone_from(key);
            }
            self.unknown.0.insert(entry, fields);
        }
        Ok(())
    }
}

impl Context<'_> {
    /// How the view names a file. `file` is a full path, as it is shown.
    fn name_of(&self, file: &str) -> FileName {
        let path = Path::new(file);
        let copy = path.file_name().and_then(OsStr::to_str);
        let is_copy = |name: &str| is_copy_name(name) && self.shown_copy(name) == file;
        match copy.filter(|name| is_copy(name)) {
            Some(name) => FileName::Copy {
                copy: name.to_owned(),
            },
            None => FileName::Path(self.place.text_of(file)),
        }
    }

    fn file_of(&self, name: FileName) -> Result<String, String> {
        match name {
            FileName::Path(text) => Ok(shown_path(&self.place.path_of(&text)?)),
            FileName::Copy { copy } => Ok(self.shown_copy(&copy_name(copy)?)),
        }
    }

    /// The path of a file of the state, as it is shown.
    fn shown(&self, file: &SavedFile) -> String {
        match &file.place {
            FilePlace::Path(path) => shown_path(path),
            FilePlace::Copy(name) => self.shown_copy(name),
        }
    }

    fn shown_copy(&self, name: &str) -> String {
        shown_path(&self.copies.join(name))
    }
}

fn copy_name(name: String) -> Result<String, String> {
    if is_copy_name(&name) {
        Ok(name)
    } else {
        Err(sessions::FOREIGN_COPY_NAME.to_string())
    }
}

/// The kinds of entries in a history, to tell their unknown fields apart: a filter and a
/// query can have the same text.
const FILTER: &str = "filter";
const QUERY: &str = "query";

fn history_of(
    line: &mut Entry,
    list: &str,
    kind: &str,
    unknown: &mut Unknown,
) -> Result<Vec<HistoryEntry>, String> {
    let mut history = Vec::new();
    for mut entry in line.list(list)? {
        let text: String = entry.need("text")?;
        let starred = entry.need("starred")?;
        unknown.keep(&[kind, &text], entry.others());
        history.push(HistoryEntry { text, starred });
    }
    Ok(history)
}

fn history_lines(history: &[HistoryEntry], kind: &str, unknown: &Unknown) -> Vec<HistoryLine> {
    let lines = history.iter().map(|entry| HistoryLine {
        text: entry.text.clone(),
        starred: entry.starred,
        unknown: unknown.of(&[kind, &entry.text]),
    });
    lines.collect()
}

/// To tell containers apart.
fn text_of(container: &ContainerPath) -> String {
    serde_json::to_string(container).unwrap_or_default()
}

fn key_of(entry: &mut Entry, name: &str) -> Result<FileKey, String> {
    let key: String = entry.need(name)?;
    if is_key(&key) {
        Ok(FileKey(key))
    } else {
        Err(sessions::FOREIGN_KEY.to_string())
    }
}

fn file_of(mut entry: Entry, context: Context, unknown: &mut Unknown) -> Result<SavedFile, String> {
    let key = key_of(&mut entry, "key")?;
    let path: Option<String> = entry.take("path")?;
    let place = match (path, entry.take("copy")?) {
        (Some(path), None) => FilePlace::Path(context.place.path_of(&path)?),
        (None, Some(copy)) => FilePlace::Copy(copy_name(copy)?),
        _ => return Err(sessions::NO_PATH_OR_TWO.to_string()),
    };
    let is_copy = matches!(place, FilePlace::Copy(_));
    let mut from = Entry::read(entry.need::<&RawValue>("origin")?.get())?;
    let path: Option<String> = from.take("path")?;
    let path = path.map(|path| context.place.origin_of(&path));
    let origin = match (from.need("from")?, path.transpose()?) {
        (From::Named, None) => Origin::Named,
        (From::Manifest, Some(path)) => Origin::Manifest(path),
        (From::Folder, Some(path)) => Origin::Folder(path),
        (From::Pipe, None) if is_copy => Origin::Pipe,
        (From::Dropped, None) if is_copy => Origin::Dropped,
        _ => return Err(sessions::NO_ORIGIN.to_string()),
    };
    unknown.keep(&["origin", &key.0], from.others());
    let mut indexed = Vec::new();
    for mut entry in entry.list("indexed")? {
        let container = entry.need("container")?;
        let fields = entry.need("fields")?;
        unknown.keep(&["indexed", &key.0, &text_of(&container)], entry.others());
        indexed.push(IndexedFields { container, fields });
    }
    let kind = entry.take("kind")?;
    let is_held = entry.take("held")?.unwrap_or(false);
    let is_link = entry.take("link")?.unwrap_or(false);
    unknown.keep(&["file", &key.0], entry.others());
    Ok(SavedFile {
        key,
        place,
        kind,
        origin,
        is_held,
        is_link,
        indexed,
    })
}

fn file_entry(file: &SavedFile, context: Context, unknown: &Unknown) -> FileEntry {
    let key = &file.key.0;
    // `tidy` has left out every path that is no text.
    let text = |path: &PathBuf| Some(context.place.text_of(&path.to_string_lossy()));
    let (path, copy) = match &file.place {
        FilePlace::Path(path) => (text(path), None),
        FilePlace::Copy(name) => (None, Some(name.clone())),
    };
    let origin = |path: &PathBuf| Some(context.place.origin_text_of(&path.to_string_lossy()));
    let (from, origin) = match &file.origin {
        Origin::Named => (From::Named, None),
        Origin::Manifest(path) => (From::Manifest, origin(path)),
        Origin::Folder(path) => (From::Folder, origin(path)),
        Origin::Pipe => (From::Pipe, None),
        Origin::Dropped => (From::Dropped, None),
    };
    FileEntry {
        key: key.clone(),
        path,
        copy,
        kind: file.kind,
        origin: OriginEntry {
            from,
            path: origin,
            unknown: unknown.of(&["origin", key]),
        },
        held: file.is_held,
        link: file.is_held && file.is_link,
        indexed: file
            .indexed
            .iter()
            .map(|indexed| IndexedEntry {
                container: indexed.container.clone(),
                fields: indexed.fields.clone(),
                unknown: unknown.of(&["indexed", key, &text_of(&indexed.container)]),
            })
            .collect(),
        unknown: unknown.of(&["file", key]),
    }
}

fn view_of(
    mut entry: Entry,
    context: Context,
    unknown: &mut Unknown,
) -> Result<SessionView, String> {
    let mut places = Vec::new();
    for mut place in entry.list("places")? {
        let file: FileName = place.need("file")?;
        let container = place.need("container")?;
        let name = place_name(&file);
        // No export takes one that is too long, and a page would send it back for ever.
        let query: Option<String> = place.take("query")?;
        let search = search_with_room(place.take("search")?);
        places.push(SessionPlace {
            file: context.file_of(file)?,
            filter: place.take("filter")?,
            search_in: search_in_of(&mut place, search.as_deref())?,
            search,
            query: query.filter(|query| check_query_length(query).is_ok()),
            anchor: place.take("anchor")?,
            fraction: place.need("fraction")?,
            stages: place.take("stages")?.unwrap_or_default(),
            stage: place.take("stage")?,
            container,
            check: check_with_room(place.take("check")?),
        });
        let container = places.last().map(|place| text_of(&place.container));
        let entry = ["place", &name, &container.unwrap_or_default()];
        unknown.keep(&entry, place.others());
    }
    let active: Option<FileName> = entry.take("active")?;
    let active = active.map(|active| context.file_of(active));
    let chosen: Vec<FileName> = entry.take("chosen")?.unwrap_or_default();
    let chosen = chosen.into_iter().map(|file| context.file_of(file));
    let chosen = chosen.collect::<Result<_, _>>()?;
    let wanted = match entry.take::<Entry>("wanted")? {
        Some(mut wanted) => {
            let search: String = wanted.take("search")?.unwrap_or_default();
            Some(Box::new(SessionWanted {
                search_in: search_in_of(&mut wanted, Some(&search))?,
                search,
                filter: wanted.take("filter")?.unwrap_or_default(),
            }))
        }
        None => None,
    };
    let wanted = wanted_with_room(wanted);
    unknown.keep(&["view"], entry.others());
    let mut view = SessionView {
        active: active.transpose()?,
        places,
        chosen,
        wanted,
    };
    if !is_of_one_time(&view) {
        view.chosen.clear();
        view.wanted = None;
    }
    Ok(view)
}

/// Whether the files in view and what narrows them belong to the rest of the state. An older
/// bigjson keeps both as they were, and changes the file on the screen and its filter.
fn is_of_one_time(view: &SessionView) -> bool {
    let (Some(active), Some(wanted)) = (&view.active, &view.wanted) else {
        return false;
    };
    let mut places = view.places.iter();
    let whole = places.find(|place| is_whole(place, active));
    let filter = whole.and_then(|place| place.filter.as_deref());
    view.chosen.contains(active) && filter.unwrap_or_default() == wanted.filter
}

fn place_entry(place: &SessionPlace, context: Context, unknown: &Unknown) -> PlaceEntry {
    let file = context.name_of(&place.file);
    let entry = ["place", &place_name(&file), &text_of(&place.container)];
    PlaceEntry {
        unknown: unknown.of(&entry),
        file,
        container: place.container.clone(),
        filter: place.filter.clone(),
        search: place.search.clone(),
        search_in: place.search_in.clone(),
        query: place.query.clone(),
        anchor: place.anchor.clone(),
        fraction: place.fraction,
        stages: place.stages.clone(),
        stage: place.stage,
        check: place.check.clone(),
    }
}

/// A check of which every part has a length that a request can have. One that is too long
/// goes as a whole: a page that got it without its schema would show another one.
pub(crate) fn check_with_room(check: Option<SessionCheck>) -> Option<SessionCheck> {
    check.filter(|check| {
        let has_room = |text: &Option<String>, most| {
            let length = text.as_ref().map_or(0, String::len);
            length as u64 <= most
        };
        has_room(&check.schema, SCHEMA_MAX_BYTES)
            && has_room(&check.kind, VIOLATION_KIND_ASKED_MAX_BYTES as u64)
    })
}

/// The search of a list, unless it is longer than a filter can be: no view takes it then, and
/// a page would send it back for ever.
pub(crate) fn search_with_room(search: Option<String>) -> Option<String> {
    search.filter(|search| check_length(search).is_ok())
}

/// Where a search looks, unless it is longer than a filter can be. Without a search it says
/// nothing.
pub(crate) fn search_in_with_room(
    place: Option<SearchIn>,
    search: Option<&str>,
) -> Option<SearchIn> {
    place.filter(|place| {
        search.is_some_and(|search| !search.is_empty()) && check_length(place.text()).is_ok()
    })
}

/// The same from a file. One of a form that nobody knows is left out, and the search stays.
fn search_in_of(entry: &mut Entry, search: Option<&str>) -> Result<Option<SearchIn>, String> {
    const NAME: &str = "searchIn";
    let place = entry.peek(NAME);
    // It is not one of the fields that are kept as they are.
    entry.take::<&RawValue>(NAME)?;
    Ok(search_in_with_room(place, search))
}

/// The same for what narrows the files in view. Half of a text would show other records.
pub(crate) fn wanted_with_room(wanted: Option<Box<SessionWanted>>) -> Option<Box<SessionWanted>> {
    let mut wanted = wanted.filter(|wanted| {
        check_length(&wanted.search).is_ok() && check_length(&wanted.filter).is_ok()
    })?;
    wanted.search_in = search_in_with_room(wanted.search_in.take(), Some(&wanted.search));
    Some(wanted)
}

/// Whether a place has something that the user made, and that comes back from nowhere else:
/// a tree of stages, or a schema of their own.
fn has_work(place: &SessionPlace) -> bool {
    let has_schema = |check: &SessionCheck| check.schema.is_some();
    !place.stages.is_empty() || place.check.as_ref().is_some_and(has_schema)
}

/// To tell the files of places apart. As they are written, so that it holds in another
/// folder, too.
fn place_name(file: &FileName) -> String {
    match file {
        FileName::Path(text) => text.clone(),
        FileName::Copy { copy } => format!("copy:{copy}"),
    }
}

/// How many lists of each file have a tree of stages.
fn trees_in(state: &State) -> LostTrees {
    let mut trees = LostTrees::new();
    let places = state.view.places.iter();
    for place in places.filter(|place| !place.stages.is_empty()) {
        *trees.entry(place.file.clone()).or_default() += 1;
    }
    trees
}

/// The first place of each file that has work of the user in another one.
fn shown_beside_work(places: &[SessionPlace]) -> HashSet<(String, ContainerPath)> {
    let mut first: HashMap<&str, &ContainerPath> = HashMap::new();
    let mut shown = HashSet::new();
    for place in places {
        let first = *first.entry(&place.file).or_insert(&place.container);
        if has_work(place) && *first != place.container {
            shown.insert((place.file.clone(), first.clone()));
        }
    }
    shown
}

/// Takes out of a state what could not be read again, and says what is left out. `name` is
/// the one that the session had before.
pub(super) fn tidy(state: &mut State, name: &str) -> LeftOut {
    let mut refused = Vec::new();
    let mut keys = HashSet::new();
    state.files.retain_mut(|file| {
        let too_many = sessions::too_many_files(SESSION_FILES_MAX as u64);
        let (code, reason) = match &file.place {
            FilePlace::Path(path) if path.to_str().is_none() => {
                (ErrorCode::WriteFailed, &sessions::PATH_NOT_UTF8)
            }
            FilePlace::Path(path) if !path.to_str().is_some_and(is_full) => {
                (ErrorCode::Internal, &sessions::PATH_NOT_FULL)
            }
            FilePlace::Copy(name) if !is_copy_name(name) => {
                (ErrorCode::Internal, &sessions::NOT_OWN_COPY)
            }
            _ if !is_key(&file.key.0) || keys.contains(&file.key) => {
                (ErrorCode::Internal, &sessions::NO_OWN_KEY)
            }
            _ if keys.len() == SESSION_FILES_MAX => (ErrorCode::TooLarge, &too_many),
            _ => {
                keys.insert(file.key.clone());
                fit_origin(file);
                return true;
            }
        };
        refused.push(not_remembered(code, file, reason));
        false
    });
    match checked_name(&state.name) {
        Ok(name) => state.name = name,
        Err(_) => name.clone_into(&mut state.name),
    }
    let view = &mut state.view;
    view.active = view.active.take().filter(|file| is_full(file));
    view.places.retain(|place| is_full(&place.file));
    view.chosen.retain(|file| is_full(file));
    bring_together(view);
    let trees = cut(state);
    LeftOut {
        files: refused,
        trees,
    }
}

/// Files move, open and close without a page, and then the file on the screen can be another
/// one. It gets the filter of the files in view, as a page would write it: else the next run
/// takes the state for one that an older bigjson has changed ([`is_of_one_time`]).
fn bring_together(view: &mut SessionView) {
    let Some(wanted) = &view.wanted else { return };
    if view.active.is_none() {
        view.active = view.chosen.first().cloned();
    }
    let Some(active) = view.active.as_ref().filter(|it| view.chosen.contains(it)) else {
        return;
    };
    let filter = Some(&wanted.filter).filter(|filter| !filter.is_empty());
    let mut places = view.places.iter_mut();
    match places.find(|place| is_whole(place, active)) {
        Some(place) if place.filter.as_deref().unwrap_or_default() != wanted.filter => {
            place.filter = filter.cloned();
            // It was about the filter of before.
            place.stage = None;
        }
        None if filter.is_some() => view.places.push(SessionPlace {
            file: active.clone(),
            container: ContainerPath(Vec::new()),
            filter: filter.cloned(),
            search: None,
            search_in: None,
            query: None,
            anchor: None,
            fraction: 0.0,
            stages: Vec::new(),
            stage: None,
            check: None,
        }),
        _ => {}
    }
}

fn is_whole(place: &SessionPlace, file: &str) -> bool {
    place.file == file && place.container.0.is_empty()
}

/// The file whose place as a whole tells that the files in view are of the same time as the
/// rest: see [`is_of_one_time`].
fn witness(view: &SessionView) -> Option<String> {
    let active = view.active.as_ref()?;
    let is_needed = view.wanted.is_some() && view.chosen.contains(active);
    is_needed.then(|| active.clone())
}

/// An origin that cannot be written says nothing about the file, so the file stays.
fn fit_origin(file: &mut SavedFile) {
    let is_right = match &file.origin {
        Origin::Named => true,
        Origin::Manifest(path) | Origin::Folder(path) => path.to_str().is_some_and(is_full),
        Origin::Pipe | Origin::Dropped => matches!(file.place, FilePlace::Copy(_)),
    };
    if !is_right {
        file.origin = Origin::Named;
    }
}

/// Holds the limits of lists, takes out what belongs to no file, and makes numbers right
/// that say nothing.
///
/// The first place of a file is the one that it shows, and always stays. Of the others,
/// those with work of the user come first: see [`has_work`]. The place that the files in view
/// need stays too, and takes no room from them: see [`witness`].
/// Gives the lists whose trees had no room.
fn cut(state: &mut State) -> LostTrees {
    const BESIDE_THE_FIRST: usize = SESSION_PLACES_MAX - 1;
    let witness = witness(&state.view);
    let is_witness = |place: &SessionPlace| witness.as_ref().is_some_and(|it| is_whole(place, it));
    let mut has_witness = false;
    let mut works: HashMap<String, usize> = HashMap::new();
    let mut seen: HashSet<String> = HashSet::new();
    for place in &mut state.view.places {
        crate::stages::make_sound(place);
        let is_first = seen.insert(place.file.clone());
        if !is_first && has_work(place) {
            *works.entry(place.file.clone()).or_default() += 1;
        }
    }
    let mut lost = LostTrees::new();
    // How many with work, and how many without, may still follow.
    let mut left: HashMap<String, [usize; 2]> = HashMap::new();
    state.view.places.retain(|place| {
        let Some([with_work, without]) = left.get_mut(&place.file) else {
            let works = works.get(&place.file).copied().unwrap_or_default();
            let works = works.min(BESIDE_THE_FIRST);
            left.insert(place.file.clone(), [works, BESIDE_THE_FIRST - works]);
            has_witness |= is_witness(place);
            return true;
        };
        let left = if has_work(place) { with_work } else { without };
        // Once: a state can come from anybody.
        let is_extra = *left == 0 && is_witness(place) && !has_witness;
        has_witness |= is_witness(place);
        let stays = *left > 0 || is_extra;
        *left = left.saturating_sub(1);
        if !stays && !place.stages.is_empty() {
            *lost.entry(place.file.clone()).or_default() += 1;
        }
        stays
    });
    for place in &mut state.view.places {
        make_right(&mut place.fraction, &mut place.anchor);
        for stage in &mut place.stages {
            make_right(&mut stage.fraction, &mut stage.anchor);
        }
    }
    for file in &mut state.files {
        // Several entries can be for one container.
        let mut counts: HashMap<String, usize> = HashMap::new();
        file.indexed.retain_mut(|indexed| {
            let count = counts.entry(text_of(&indexed.container)).or_default();
            let was_empty = indexed.fields.is_empty();
            indexed.fields.truncate(FIELD_INDEXES_MAX - *count);
            *count += indexed.fields.len();
            was_empty || !indexed.fields.is_empty()
        });
    }
    let keys: HashSet<_> = state.files.iter().map(|file| &file.key).collect();
    state.named.retain(|named| keys.contains(&named.file));
    lost
}

/// What something takes as JSON.
pub(crate) fn length_of(value: &impl Serialize) -> usize {
    struct Length(usize);
    impl io::Write for Length {
        fn write(&mut self, part: &[u8]) -> io::Result<usize> {
            self.0 += part.len();
            Ok(part.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut length = Length(0);
    // Nothing here fails: see `text_of` in `session/tab.rs`.
    let _ = serde_json::to_writer(&mut length, value);
    length.0
}

/// JSON has no number that is not finite.
fn make_right(fraction: &mut f64, anchor: &mut Option<SessionAnchor>) {
    // `clamp` keeps it.
    *fraction = if fraction.is_nan() {
        0.0
    } else {
        fraction.clamp(0.0, 1.0)
    };
    *anchor = anchor.take().filter(|anchor| anchor.px.is_finite());
}

/// Drops from the files in view what is no file of the session, and what is there twice.
fn drop_strange_choice(state: &mut State, context: Context) {
    if state.view.chosen.is_empty() {
        return;
    }
    let files = state.files.iter();
    let mut left: HashSet<String> = files.map(|file| context.shown(file)).collect();
    state.view.chosen.retain(|file| left.remove(file));
}

/// Drops the names of containers that are neither in the view nor indexed any more.
fn drop_names(state: &mut State, context: Context) {
    let mut used = HashSet::new();
    let mut keys = HashMap::new();
    for file in &state.files {
        keys.insert(context.shown(file), &file.key);
        let indexed = file.indexed.iter();
        used.extend(indexed.map(|indexed| (&file.key, &indexed.container)));
    }
    for place in &state.view.places {
        if let Some(&key) = keys.get(&place.file) {
            used.insert((key, &place.container));
        }
    }
    state
        .named
        .retain(|named| used.contains(&(&named.file, &named.container)));
}

/// Makes a view take at most so many bytes as JSON: for a message, not for the state.
///
/// First the filters and names of stages are left out, of the file on the screen last. A page
/// can ask for them, and not for where the stages were left, so that stays: a stage of the
/// view without a text is one of which the page has to ask for the tree. Only when that is
/// not enough, places go, from the end, and the file on the screen last again. Each goes as a
/// whole: a page cannot ask for a schema either, and would save the place without it. Gives
/// the files and lists of those.
pub(crate) fn hold_view(view: &mut SessionView, most: usize) -> HashSet<(String, ContainerPath)> {
    let mut over = Over {
        bytes: length_of(view).saturating_sub(most),
        values: 0,
    };
    if over.is_none() {
        return HashSet::new();
    }
    let is_active = |place: &SessionPlace| view.active.as_ref() == Some(&place.file);
    let first = view.places.iter().position(is_active);
    let places = view.places.iter().enumerate().rev();
    let mut order: Vec<_> = places.map(|(at, place)| (at, is_active(place))).collect();
    // From the end, and the order among equal ones stays.
    order.sort_by_key(|(at, is_active)| (*is_active, Some(*at) == first));
    for (at, _) in order {
        if over.is_none() {
            return HashSet::new();
        }
        leave_out_texts(&mut view.places[at], &mut over);
    }
    let list = |place: &SessionPlace| (place.file.clone(), place.container.clone());
    let mut gone: HashSet<_> = view.places.iter().map(list).collect();
    let is_active = |place: &SessionPlace| view.active.as_ref() == Some(&place.file);
    drop_oldest(&mut view.places, &mut over, |place| !is_active(place));
    drop_oldest(&mut view.places, &mut over, |_| true);
    for place in &view.places {
        gone.remove(&list(place));
    }
    gone
}

/// Leaves of each stage of a place only its id and where it was left.
fn leave_out_texts(place: &mut SessionPlace, over: &mut Over) {
    if place.stages.is_empty() {
        return;
    }
    let before = length_of(&place.stages);
    for stage in &mut place.stages {
        *stage = SessionStage {
            id: stage.id,
            parent: None,
            name: None,
            text: String::new(),
            rest: false,
            anchor: stage.anchor.take(),
            fraction: stage.fraction,
        };
    }
    let less = before - length_of(&place.stages);
    over.bytes = over.bytes.saturating_sub(less);
}

/// Drops the oldest places without work of the user, then the other ones, until there is not
/// too much any more. The list that a file shows goes with the places of that file that have
/// work, or the file would show another one. The file on the screen comes last, and of it the
/// list that it shows.
fn drop_oldest_places(view: &mut SessionView, over: &mut Over) {
    let shown = shown_beside_work(&view.places);
    let is_active = |place: &SessionPlace| view.active.as_ref() == Some(&place.file);
    let first = view.places.iter().find(|place| is_active(place));
    let on_screen = first.map(|place| place.container.clone());
    let witness = witness(view);
    let places = &mut view.places;
    drop_oldest(places, over, |place| {
        let is_on_screen = is_active(place) && on_screen.as_ref() == Some(&place.container);
        !has_work(place)
            && !is_on_screen
            && !(witness.as_ref()).is_some_and(|it| is_whole(place, it))
            && !shown.contains(&(place.file.clone(), place.container.clone()))
    });
    drop_oldest(places, over, |place| !is_active(place));
    drop_oldest(places, over, |_| true);
}

/// Drops entries from the end, until there is not too much any more.
fn drop_oldest<T: Serialize>(entries: &mut Vec<T>, over: &mut Over, may: impl Fn(&T) -> bool) {
    let mut stays: Vec<_> = entries
        .iter()
        .rev()
        .map(|entry| {
            if over.is_none() || !may(entry) {
                return true;
            }
            over.drop_entry(entry);
            false
        })
        .collect();
    entries.retain(|_| stays.pop().unwrap_or(true));
}

fn not_remembered(code: ErrorCode, file: &SavedFile, reason: &Text) -> Failure {
    let name = match &file.place {
        FilePlace::Path(path) => shown_path(path),
        FilePlace::Copy(name) => name.clone(),
    };
    Failure::said(code, sessions::not_remembered(name, reason))
}

/// For lists of this file, given by its path. They stay in the hub.
pub(super) fn no_room_for_trees(file: &str, lists: usize) -> Failure {
    Failure::said(
        ErrorCode::TooLarge,
        sessions::no_room_for_stages(file, lists as u64),
    )
}

/// The state cannot be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NotSaved {
    /// What stands behind the colon.
    pub reason: String,
}

impl NotSaved {
    pub(super) fn new(reason: &impl std::fmt::Display) -> Self {
        let reason = reason.to_string();
        Self { reason }
    }
}

impl std::convert::From<NotSaved> for Failure {
    fn from(NotSaved { reason }: NotSaved) -> Self {
        Self::said(ErrorCode::WriteFailed, sessions::not_saved(reason))
    }
}

/// The same as the failure that is told.
pub(super) fn not_saved(reason: &impl std::fmt::Display) -> Failure {
    NotSaved::new(reason).into()
}
