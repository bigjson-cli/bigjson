//! The state of a session as it is in the file: one line of JSON, and one with its
//! seal.
//!
//! What is read here can come from anybody. What is written here can always be read
//! again: [`tidy`] and [`Content::fitted`] leave out the rest.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use bigjson_core::limits::{FIELD_INDEXES_MAX, MIB, SESSION_FILES_MAX, SESSION_PLACES_MAX};
use bigjson_core::saved::Seal;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use subtle::ConstantTimeEq;

use super::names::{is_copy_name, is_key};
use super::project::{Place, is_full};
use super::{
    FileKey, FilePlace, IndexedFields, NamedContainer, Origin, SavedFile, State, checked_name,
};
use crate::browse::shown_path;
use crate::failure::Failure;
use crate::protocol::{
    ContainerPath, ErrorCode, FileKind, HistoryEntry, SessionAnchor, SessionPlace, SessionView,
};

const FORMAT: u64 = 1;

/// The line with the seal, with both line ends.
const SEAL_LINE_BYTES: usize = r#"{"seal":""}"#.len() + 64 + 2;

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

/// A state that cannot be used.
#[derive(Debug, Default)]
pub(super) struct Damaged {
    /// What can be read of it all the same.
    pub name: Option<String>,
    pub used_at: Option<i64>,
    pub reason: String,
}

/// How a state names files: seen from the folder of its session.
#[derive(Clone, Copy)]
pub(super) struct Context<'a> {
    pub place: &'a Place,
    /// The folder of copies of the session.
    pub copies: &'a Path,
}

/// The fields that this version does not know, by the entry in which they stand: its
/// kind, and what tells it from others. They are written again with that entry.
#[derive(Clone, Default)]
struct Unknown(HashMap<Vec<String>, Map<String, Value>>);

impl Unknown {
    fn keep(&mut self, entry: &[&str], fields: Map<String, Value>) {
        if !fields.is_empty() {
            self.0.insert(owned(entry), fields);
        }
    }

    fn of(&self, entry: &[&str]) -> Map<String, Value> {
        if self.0.is_empty() {
            return Map::new();
        }
        self.0.get(&owned(entry)).cloned().unwrap_or_default()
    }
}

fn owned(entry: &[&str]) -> Vec<String> {
    entry.iter().map(|&part| part.to_owned()).collect()
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Line {
    format: u64,
    name: String,
    used_at: i64,
    files: Vec<FileEntry>,
    #[serde(default)]
    view: ViewEntry,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    named: Vec<NamedEntry>,
    #[serde(default)]
    history: Vec<FilterEntry>,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

#[derive(Serialize, Deserialize)]
struct FileEntry {
    key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    copy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kind: Option<FileKind>,
    origin: OriginEntry,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    held: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    indexed: Vec<IndexedEntry>,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

#[derive(Serialize, Deserialize)]
struct OriginEntry {
    from: From,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(flatten)]
    unknown: Map<String, Value>,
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

#[derive(Serialize, Deserialize)]
struct IndexedEntry {
    container: ContainerPath,
    fields: Vec<String>,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

#[derive(Default, Serialize, Deserialize)]
struct ViewEntry {
    active: Option<FileName>,
    #[serde(default)]
    places: Vec<PlaceEntry>,
    #[serde(flatten)]
    unknown: Map<String, Value>,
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
#[derive(Serialize, Deserialize)]
struct PlaceEntry {
    file: FileName,
    container: ContainerPath,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    filter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    anchor: Option<SessionAnchor>,
    fraction: f64,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

#[derive(Serialize, Deserialize)]
struct NamedEntry {
    /// The key of the file.
    file: String,
    container: ContainerPath,
    names: Vec<String>,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

#[derive(Serialize, Deserialize)]
struct FilterEntry {
    text: String,
    starred: bool,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

/// The first line of a file, and what the second one says that its seal is.
pub(super) fn split(bytes: &[u8]) -> (&[u8], Option<String>) {
    let end = bytes.iter().position(|&byte| byte == b'\n');
    let (line, rest) = end.map_or((bytes, &[][..]), |end| (&bytes[..end], &bytes[end + 1..]));
    // Git can have changed the line ends of a shared session.
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    let seal = serde_json::from_slice::<Value>(rest).ok();
    let seal = seal.and_then(|mut seal| match seal["seal"].take() {
        Value::String(seal) => Some(seal),
        _ => None,
    });
    (line, seal)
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
        let value = serde_json::from_slice::<Value>(line).map_err(|error| Damaged {
            reason: format!("it is not JSON: {error}"),
            ..Damaged::default()
        })?;
        // For a state that is of no use: which session it is.
        let name = value["name"].as_str();
        let name = name.and_then(|name| checked_name(name).ok());
        let used_at = value["usedAt"].as_i64();
        let read = match value["format"].as_u64() {
            Some(FORMAT) => serde_json::from_value(value)
                .map_err(|error| error.to_string())
                .and_then(|line| Self::from_line(line, context)),
            Some(1..) => Err("it was made by a newer version of bigjson".to_owned()),
            _ => Err("it does not say its format".to_owned()),
        };
        read.map_err(|reason| Damaged {
            name,
            used_at,
            // It can quote what somebody else wrote.
            reason: reason
                .chars()
                .take(REASON_MAX_CHARS)
                .map(|letter| if letter.is_control() { ' ' } else { letter })
                .collect(),
        })
    }

    fn from_line(line: Line, context: Context) -> Result<Self, String> {
        let mut unknown = Unknown::default();
        unknown.keep(&["state"], line.unknown);
        if line.files.len() > SESSION_FILES_MAX {
            return Err(format!("it has more than {SESSION_FILES_MAX} files"));
        }
        let name = checked_name(&line.name).map_err(|_| "its name is not allowed".to_owned())?;
        let mut keys = HashSet::new();
        let mut files = Vec::with_capacity(line.files.len());
        for entry in line.files {
            if !is_key(&entry.key) {
                return Err("the key of a file is not one of bigjson".to_owned());
            }
            if !keys.insert(entry.key.clone()) {
                return Err("two files have the same key".to_owned());
            }
            files.push(file_of(entry, context, &mut unknown)?);
        }
        let view = view_of(line.view, context, &mut unknown)?;
        let mut history = Vec::with_capacity(line.history.len());
        for FilterEntry {
            text,
            starred,
            unknown: fields,
        } in line.history
        {
            unknown.keep(&["filter", &text], fields);
            history.push(HistoryEntry { text, starred });
        }
        let mut named = Vec::with_capacity(line.named.len());
        for entry in line.named {
            let container = text_of(&entry.container);
            unknown.keep(&["named", &entry.file, &container], entry.unknown);
            named.push(NamedContainer {
                file: FileKey(entry.file),
                container: entry.container,
                names: entry.names,
            });
        }
        let mut state = State {
            name,
            files,
            view,
            history,
            named,
        };
        cut(&mut state);
        Ok(Self {
            state,
            used_at: line.used_at,
            unknown,
        })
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
            history: state
                .history
                .iter()
                .map(|entry| FilterEntry {
                    text: entry.text.clone(),
                    starred: entry.starred,
                    unknown: unknown.of(&["filter", &entry.text]),
                })
                .collect(),
            unknown: unknown.of(&["state"]),
        })
    }

    /// The first line of the file, and why files are left out. Until the whole file has
    /// at most `max` bytes, the oldest filters without a star are dropped, then the
    /// oldest places, then the files that were added last.
    ///
    /// # Errors
    ///
    /// `write_failed`: it is too large without them, too.
    pub fn fitted(
        &mut self,
        context: Context,
        max: u64,
    ) -> Result<(Vec<u8>, Vec<Failure>), Failure> {
        let mut refused = Vec::new();
        loop {
            let line = self.line(context).map_err(|error| not_saved(&error))?;
            let bytes = line.len() + SEAL_LINE_BYTES;
            let max = usize::try_from(max).unwrap_or(usize::MAX);
            let mut over = bytes.saturating_sub(max);
            if over == 0 {
                return Ok((line, refused));
            }
            let state = &mut self.state;
            let before = state.history.len() + state.view.places.len();
            drop_oldest(&mut state.history, &mut over, |entry| !entry.starred);
            drop_oldest(&mut state.view.places, &mut over, |_| true);
            if state.history.len() + state.view.places.len() < before {
                continue;
            }
            let Some(file) = state.files.pop() else {
                return Err(not_saved(&"its filters with a star take too much room"));
            };
            refused.push(not_remembered(
                ErrorCode::TooLarge,
                &file,
                &format!("a session has room for {} MiB", max as u64 / MIB),
            ));
        }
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

    fn shown_copy(&self, name: &str) -> String {
        shown_path(&self.copies.join(name))
    }
}

fn copy_name(name: String) -> Result<String, String> {
    if is_copy_name(&name) {
        Ok(name)
    } else {
        Err("the name of a copy is not one of bigjson".to_owned())
    }
}

/// To tell containers apart.
fn text_of(container: &ContainerPath) -> String {
    serde_json::to_string(container).unwrap_or_default()
}

fn file_of(entry: FileEntry, context: Context, unknown: &mut Unknown) -> Result<SavedFile, String> {
    let key = entry.key;
    let place = match (entry.path, entry.copy) {
        (Some(path), None) => FilePlace::Path(context.place.path_of(&path)?),
        (None, Some(copy)) => FilePlace::Copy(copy_name(copy)?),
        _ => return Err("a file has no path, or two".to_owned()),
    };
    let is_copy = matches!(place, FilePlace::Copy(_));
    let path = entry.origin.path.map(|path| context.place.origin_of(&path));
    let origin = match (entry.origin.from, path.transpose()?) {
        (From::Named, None) => Origin::Named,
        (From::Manifest, Some(path)) => Origin::Manifest(path),
        (From::Folder, Some(path)) => Origin::Folder(path),
        (From::Pipe, None) if is_copy => Origin::Pipe,
        (From::Dropped, None) if is_copy => Origin::Dropped,
        _ => return Err("it does not say where a file came from".to_owned()),
    };
    unknown.keep(&["file", &key], entry.unknown);
    unknown.keep(&["origin", &key], entry.origin.unknown);
    let mut indexed = Vec::with_capacity(entry.indexed.len());
    for IndexedEntry {
        container,
        fields,
        unknown: others,
    } in entry.indexed
    {
        unknown.keep(&["indexed", &key, &text_of(&container)], others);
        indexed.push(IndexedFields { container, fields });
    }
    Ok(SavedFile {
        key: FileKey(key),
        place,
        kind: entry.kind,
        origin,
        is_held: entry.held,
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
    let (from, origin) = match &file.origin {
        Origin::Named => (From::Named, None),
        Origin::Manifest(path) => (From::Manifest, text(path)),
        Origin::Folder(path) => (From::Folder, text(path)),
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
    entry: ViewEntry,
    context: Context,
    unknown: &mut Unknown,
) -> Result<SessionView, String> {
    unknown.keep(&["view"], entry.unknown);
    let mut places = Vec::with_capacity(entry.places.len());
    for place in entry.places {
        let name = place_name(&place.file);
        let container = text_of(&place.container);
        unknown.keep(&["place", &name, &container], place.unknown);
        places.push(SessionPlace {
            file: context.file_of(place.file)?,
            container: place.container,
            filter: place.filter,
            anchor: place.anchor,
            fraction: place.fraction,
        });
    }
    let active = entry.active.map(|active| context.file_of(active));
    Ok(SessionView {
        active: active.transpose()?,
        places,
    })
}

fn place_entry(place: &SessionPlace, context: Context, unknown: &Unknown) -> PlaceEntry {
    let file = context.name_of(&place.file);
    let entry = ["place", &place_name(&file), &text_of(&place.container)];
    PlaceEntry {
        unknown: unknown.of(&entry),
        file,
        container: place.container.clone(),
        filter: place.filter.clone(),
        anchor: place.anchor.clone(),
        fraction: place.fraction,
    }
}

/// To tell the files of places apart. As they are written, so that it holds in another
/// folder, too.
fn place_name(file: &FileName) -> String {
    match file {
        FileName::Path(text) => text.clone(),
        FileName::Copy { copy } => format!("copy:{copy}"),
    }
}

/// Takes out of a state what could not be read again, and gives a sentence for each
/// file that is left out. `name` is the one that the session had before.
pub(super) fn tidy(state: &mut State, name: &str) -> Vec<Failure> {
    let mut refused = Vec::new();
    let mut keys = HashSet::new();
    state.files.retain_mut(|file| {
        let too_many = format!("a session has at most {SESSION_FILES_MAX} files");
        let (code, reason) = match &file.place {
            FilePlace::Path(path) if path.to_str().is_none() => {
                (ErrorCode::WriteFailed, "its path is not valid UTF-8")
            }
            FilePlace::Path(path) if !path.to_str().is_some_and(is_full) => {
                (ErrorCode::Internal, "its path is not a full one")
            }
            FilePlace::Copy(name) if !is_copy_name(name) => {
                (ErrorCode::Internal, "it is not a copy of bigjson")
            }
            _ if !is_key(&file.key.0) || keys.contains(&file.key) => {
                (ErrorCode::Internal, "it has no key of its own")
            }
            _ if keys.len() == SESSION_FILES_MAX => (ErrorCode::TooLarge, &*too_many),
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
    cut(state);
    refused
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

/// Holds the limits of lists, and makes numbers right that say nothing.
fn cut(state: &mut State) {
    let mut places: HashMap<String, usize> = HashMap::new();
    state.view.places.retain(|place| {
        let count = places.entry(place.file.clone()).or_default();
        *count += 1;
        *count <= SESSION_PLACES_MAX
    });
    for place in &mut state.view.places {
        // JSON has no such numbers, and `clamp` keeps them.
        place.fraction = if place.fraction.is_nan() {
            0.0
        } else {
            place.fraction.clamp(0.0, 1.0)
        };
        place.anchor = place.anchor.take().filter(|anchor| anchor.px.is_finite());
    }
    for indexed in state.files.iter_mut().flat_map(|file| &mut file.indexed) {
        indexed.fields.truncate(FIELD_INDEXES_MAX);
    }
}

/// Drops entries from the end, until they make up for `over` bytes.
fn drop_oldest<T: Serialize>(entries: &mut Vec<T>, over: &mut usize, may: impl Fn(&T) -> bool) {
    let mut stays: Vec<_> = entries
        .iter()
        .rev()
        .map(|entry| {
            if *over == 0 || !may(entry) {
                return true;
            }
            // With the comma. It need not be exact: what is left is looked at again.
            let bytes = serde_json::to_vec(entry).map_or(0, |text| text.len()) + 1;
            *over = over.saturating_sub(bytes);
            false
        })
        .collect();
    entries.retain(|_| stays.pop().unwrap_or(true));
}

fn not_remembered(code: ErrorCode, file: &SavedFile, reason: &str) -> Failure {
    let name = match &file.place {
        FilePlace::Path(path) => shown_path(path),
        FilePlace::Copy(name) => name.clone(),
    };
    Failure::new(
        code,
        format!("The session does not remember {name}: {reason}"),
    )
}

/// The state cannot be written.
pub(super) fn not_saved(reason: &impl std::fmt::Display) -> Failure {
    Failure::new(
        ErrorCode::WriteFailed,
        format!("The session cannot be saved: {reason}"),
    )
}
