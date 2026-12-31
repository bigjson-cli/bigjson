//! Sessions on the disk, with the hooks of the module.

mod folder;
mod locks;
mod names;
mod state;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use tempfile::TempDir;

use super::names as naming;
use super::*;
use crate::protocol::{
    PathStep, RecordId, SchemaShow, SearchIn, SessionAnchor, SessionCheck, SessionPlace,
    SessionStage, SessionWanted, StageId,
};

/// How long a test waits before it fails.
const PATIENCE: Duration = Duration::from_secs(20);

/// The folders of a user, and beside them a project with a folder of sessions.
struct Place {
    _temporary: TempDir,
    /// Canonical.
    root: PathBuf,
    settings: Settings,
}

impl Place {
    fn new() -> Self {
        let temporary = tempfile::tempdir().expect("a temporary folder");
        let root = fs::canonicalize(temporary.path()).expect("it is there");
        let home = root.join("home");
        for folder in ["home", "project", "outside"] {
            fs::create_dir(root.join(folder)).expect("a folder");
        }
        let settings = Settings {
            home: Some(home),
            ..Settings::default()
        };
        Self {
            _temporary: temporary,
            root,
            settings,
        }
    }

    fn folders(&self) -> Folders {
        Folders::under(&self.root.join("data"), &self.root)
    }

    fn project(&self) -> PathBuf {
        self.root.join("project")
    }

    /// Those of `--session-dir <project>/sessions`.
    fn in_project(&self) -> SavedSessions {
        self.at(&self.project().join("sessions"))
    }

    fn at(&self, folder: &Path) -> SavedSessions {
        self.with(Some(folder), self.settings.clone())
    }

    /// Those in the data folder of the user.
    fn of_user(&self) -> SavedSessions {
        self.with(None, self.settings.clone())
    }

    fn with(&self, given: Option<&Path>, settings: Settings) -> SavedSessions {
        SavedSessions::with(&self.folders(), given, settings).expect("the folder can be used")
    }

    /// Makes a file, and the folders around it.
    fn file(&self, path: &str) -> PathBuf {
        let path = self.root.join(path);
        write(&path, "[1]\n");
        path
    }
}

/// Writes a file, and makes the folders around it.
fn write(path: &Path, content: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    fs::write(path, content).expect("the file is written");
}

/// Everything below a folder: the relative path, and the content of a file, the end
/// of a link, or nothing for a folder.
fn everything(folder: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut found = Vec::new();
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(next) = waiting.pop() {
        let Ok(entries) = fs::read_dir(&next) else {
            continue;
        };
        for entry in entries {
            let path = entry.expect("an entry").path();
            let kind = fs::symlink_metadata(&path).expect("it is there");
            let content = if kind.is_dir() {
                waiting.push(path.clone());
                None
            } else if kind.is_symlink() {
                let end = fs::read_link(&path).expect("a link");
                Some(end.to_string_lossy().into_owned().into_bytes())
            } else {
                Some(fs::read(&path).expect("it can be read"))
            };
            let path = path.strip_prefix(folder).expect("below it").to_path_buf();
            found.push((path, content));
        }
    }
    found.sort();
    found
}

fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(folder)
        .expect("the folder is there")
        .map(|entry| {
            let name = entry.expect("an entry").file_name();
            name.into_string().expect("text")
        })
        .collect();
    names.sort();
    names
}

fn id(text: &str) -> SessionId {
    SessionId(text.to_owned())
}

fn key(number: usize) -> FileKey {
    FileKey(format!("{number:016x}"))
}

fn named(number: usize, path: impl Into<PathBuf>) -> SavedFile {
    SavedFile {
        key: key(number),
        place: FilePlace::Path(path.into()),
        kind: None,
        origin: Origin::Named,
        is_held: false,
        is_link: false,
        indexed: Vec::new(),
    }
}

fn with_files(files: impl IntoIterator<Item = SavedFile>) -> State {
    State {
        files: files.into_iter().collect(),
        ..State::default()
    }
}

fn place_in(file: &Path) -> SessionPlace {
    SessionPlace {
        file: shown_path(file),
        container: ContainerPath(Vec::new()),
        filter: None,
        query: None,
        anchor: None,
        fraction: 0.5,
        stages: Vec::new(),
        stage: None,
        check: None,
        search: None,
        search_in: None,
    }
}

fn filter(text: impl Into<String>, starred: bool) -> HistoryEntry {
    HistoryEntry {
        text: text.into(),
        starred,
    }
}

/// The file with the state of a session.
fn state_file(sessions: &SavedSessions, id: &SessionId) -> PathBuf {
    sessions.folder().join(&id.0).join(STATE_FILE)
}

/// The state of a session as it is on the disk.
fn stored(sessions: &SavedSessions, id: &SessionId) -> Value {
    let text = fs::read_to_string(state_file(sessions, id)).expect("the state");
    let line = text.lines().next().expect("a line");
    serde_json::from_str(line).expect("JSON")
}

/// Writes a state as somebody else would: without a seal.
fn write_state(folder: &Path, state: &Value) {
    write(&folder.join(STATE_FILE), format!("{state}\n"));
}

/// The least that a state has.
fn small(name: &str) -> Value {
    json!({"format": 1, "name": name, "usedAt": 5, "files": [], "view": {"active": null, "places": []}, "history": []})
}

/// Makes a session and lets it go.
fn make(sessions: &SavedSessions, name: &str, state: State) -> SessionId {
    let locked = sessions.create(name, state).expect("a session");
    assert_eq!(locked.refused(), []);
    locked.id().clone()
}

fn open(sessions: &SavedSessions, id: &SessionId) -> Locked {
    sessions.open(id).expect("it opens")
}

fn code<T>(result: Result<T, Failure>) -> Option<ErrorCode> {
    result.err().map(|failure| failure.code())
}

/// The ids in the list.
fn ids(sessions: &SavedSessions) -> Vec<String> {
    let list = sessions.list().expect("a list");
    list.into_iter().map(|entry| entry.info.id.0).collect()
}

/// What was logged.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Log {
    fn during<T>(&self, run: impl FnOnce() -> T) -> T {
        let writer = self.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::with_default(subscriber, run)
    }

    fn text(&self) -> String {
        String::from_utf8(self.0.lock().expect("no panic").clone()).expect("text")
    }
}

impl io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("no panic").write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
