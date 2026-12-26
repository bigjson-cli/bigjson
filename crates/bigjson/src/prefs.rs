//! Preferences, the histories of filters and queries, and recent files, stored in the
//! user's configuration folder in one JSON file.
//!
//! All functions here block.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use bigjson_core::limits::{
    FILTER_HISTORY_MAX, MIB, QUERY_HISTORY_MAX, QUERY_MAX_BYTES, RECENT_FILES_MAX,
};
use bigjson_core::query;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::failure::Failure;
use crate::folders::{create_private_file, create_private_folder, random_name};
use crate::protocol::{ErrorCode, HistoryEntry, Prefs, PrefsSet};

const FILE_NAME: &str = "bigjson.json";

/// The key of the recent files. The other keys are those of [`Prefs`].
const RECENT: &str = "recent";

/// The longest text of a filter.
pub(crate) const FILTER_MAX_BYTES: usize = MIB as usize;

/// The most that the texts of the filter history take together. With those of the
/// queries, the answer to `prefs.get` fits into a message, also when every character
/// needs an escape.
const HISTORY_MAX_BYTES: usize = 4 * MIB as usize;

/// The same for the history of queries.
const QUERY_HISTORY_MAX_BYTES: usize = 2 * MIB as usize;

/// The content of the file, also the keys that this version does not know.
type Content = Map<String, Value>;

/// The preferences of the user, as they are in the file.
#[derive(Debug)]
pub struct Store {
    folder: PathBuf,
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    /// The file when it was read last, with the changes of this run.
    content: Content,
    /// Changes that could not be stored. The next change stores them, too.
    unsaved: Content,
    /// The same for the two histories, as steps: another program may have changed the
    /// lists in the meantime.
    unsaved_steps: Vec<Step>,
    /// The log has the line about texts that are too long. It is read again and again.
    has_told_long: bool,
}

/// What reading the file gave.
enum Stored {
    Missing,
    /// It is there, but it is no JSON object.
    Damaged(String),
    Content(Content),
}

impl Store {
    /// Reads `<folder>/bigjson.json`. A file that is not there gives the
    /// defaults. One that cannot be read gives the defaults and a [`Failure`]
    /// with the code `internal`, which the server reports once.
    #[must_use]
    pub fn open(folder: &Path) -> (Self, Option<Failure>) {
        let (content, problem) = match read(&folder.join(FILE_NAME)) {
            Ok(Stored::Content(content)) => (content, None),
            Ok(Stored::Missing) => (Content::new(), None),
            Ok(Stored::Damaged(reason)) => (Content::new(), Some(reason)),
            Err(error) => (Content::new(), Some(error.to_string())),
        };
        let store = Self {
            folder: folder.to_path_buf(),
            state: Mutex::new(State {
                content,
                ..State::default()
            }),
        };
        let failure = problem.map(|reason| {
            Failure::new(
                ErrorCode::Internal,
                format!("Your settings cannot be read, so the defaults are used: {reason}"),
            )
        });
        (store, failure)
    }

    /// For `prefs.get`, and the theme of the page. Reads the file again, so that
    /// it has what another program stored.
    pub fn prefs(&self) -> Prefs {
        let mut state = self.state();
        // If that fails, what is known counts.
        let _ = self.read_again(&mut state);
        let content = &state.content;
        Prefs {
            theme: value(content, "theme").unwrap_or(None),
            wrap: value(content, "wrap").unwrap_or(false),
            colours: value(content, "colours").unwrap_or(true),
            depth: value(content, "depth").unwrap_or(Some(2)),
            strip_folded: value(content, "stripFolded").unwrap_or(false),
            history: List::Filters.of(content),
            queries: List::Queries.of(content),
        }
    }

    /// For `prefs.set`. Reads the file again, changes one key, writes a new
    /// file and renames it over the old one.
    ///
    /// # Errors
    ///
    /// `filter`, `query`: what was used is too long, or its history has no room for it;
    /// nothing is changed. `internal`: the setting could not be stored. The store
    /// then still has the new value for this run.
    pub fn set(&self, change: PrefsSet) -> Result<(), Failure> {
        match Step::of(change)? {
            Change::Nothing => Ok(()),
            Change::Step(step) => self.change_history(step),
            Change::Value(value) => self.set_value(&value),
        }
    }

    /// Stores a change that carries the new value of its key.
    fn set_value(&self, change: &PrefsSet) -> Result<(), Failure> {
        // The protocol writes a change as its key and its value.
        let Ok(Value::Object(mut change)) = serde_json::to_value(change) else {
            return Err(not_stored("it cannot be written as JSON"));
        };
        let (Some(Value::String(key)), Some(new)) = (change.remove("key"), change.remove("value"))
        else {
            return Err(not_stored("it has no key and value"));
        };
        self.change(&key, |_| new)
    }

    /// Does one step on a history that is in the file now.
    fn change_history(&self, step: Step) -> Result<(), Failure> {
        let mut state = self.state();
        let stored = self.read_again(&mut state);
        if let Edit::Star(star) = &step.edit
            && !(step.list.of(&state.content).iter()).any(|entry| entry.text == star.text)
        {
            return Ok(());
        }
        step.do_on(&mut state.content)?;
        state.keep(step);
        self.store(&mut state, stored)
    }

    /// Newest first, at most [`RECENT_FILES_MAX`].
    pub fn recent(&self) -> Vec<PathBuf> {
        recent(&self.state().content)
            .into_iter()
            .take(RECENT_FILES_MAX)
            .map(PathBuf::from)
            .collect()
    }

    /// Puts a file first. A path that is there already moves. A path that is
    /// not UTF-8 is not remembered: no message could name it.
    ///
    /// # Errors
    ///
    /// As [`Store::set`].
    pub fn add_recent(&self, file: &Path) -> Result<(), Failure> {
        self.add_all_recent([file])
    }

    /// [`add_recent`](Self::add_recent) for one file after the other, with the
    /// last one first at the end. The file is written once.
    ///
    /// # Errors
    ///
    /// As [`Store::set`].
    pub fn add_all_recent<'a>(
        &self,
        files: impl IntoIterator<Item = &'a Path>,
    ) -> Result<(), Failure> {
        let mut files: Vec<&str> = files.into_iter().filter_map(Path::to_str).collect();
        if files.is_empty() {
            return Ok(());
        }
        files.reverse();
        self.change(RECENT, |content| {
            let before = recent(content);
            let mut all: Vec<&str> = Vec::new();
            for file in files.into_iter().chain(before.iter().map(String::as_str)) {
                if all.len() < RECENT_FILES_MAX && !all.contains(&file) {
                    all.push(file);
                }
            }
            all.into()
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes one key, in memory in any case, and in the file if possible.
    fn change(&self, key: &str, new: impl FnOnce(&Content) -> Value) -> Result<(), Failure> {
        let mut state = self.state();
        let stored = self.read_again(&mut state);
        let new = new(&state.content);
        state.content.insert(key.to_owned(), new.clone());
        state.unsaved.insert(key.to_owned(), new);
        self.store(&mut state, stored)
    }

    /// Writes what is known. `stored` is what reading the file has given.
    fn store(&self, state: &mut State, stored: io::Result<()>) -> Result<(), Failure> {
        // A file that is there and cannot be read may be fine: it stays.
        stored
            .and_then(|()| self.write(&state.content))
            .map_err(|error| not_stored(&error.to_string()))?;
        state.unsaved.clear();
        state.unsaved_steps.clear();
        Ok(())
    }

    /// Another program may have changed the file. If it is gone or damaged, what
    /// is known stays, and the next change writes it again.
    ///
    /// # Errors
    ///
    /// The file is there and cannot be read.
    fn read_again(&self, state: &mut State) -> io::Result<()> {
        if let Stored::Content(content) = read(&self.folder.join(FILE_NAME))? {
            state.content = content;
            state.tell_long();
            let unsaved = state.unsaved.clone();
            state.content.extend(unsaved);
            for step in &state.unsaved_steps {
                // One that has no room any more is left out: its request was
                // answered long ago.
                let _ = step.do_on(&mut state.content);
            }
        }
        Ok(())
    }

    fn write(&self, content: &Content) -> io::Result<()> {
        let text = serde_json::to_vec_pretty(content)?;
        create_private_folder(&self.folder)?;
        let new = self
            .folder
            .join(format!("{FILE_NAME}.{}.tmp", random_name()?));
        let written = create_private_file(&new)
            .and_then(|mut file| {
                file.write_all(&text)?;
                file.sync_all()
            })
            .and_then(|()| fs::rename(&new, self.folder.join(FILE_NAME)));
        if written.is_err() {
            let _ = fs::remove_file(&new);
        }
        written
    }
}

/// Refuses the text of a filter above [`FILTER_MAX_BYTES`].
///
/// # Errors
///
/// `filter`.
pub(crate) fn check_length(filter: &str) -> Result<(), Failure> {
    if filter.len() > FILTER_MAX_BYTES {
        return Err(Failure::new(ErrorCode::Filter, "This filter is too long"));
    }
    Ok(())
}

/// Refuses the text of a query above [`QUERY_MAX_BYTES`].
///
/// # Errors
///
/// `query`.
pub(crate) fn check_query_length(text: &str) -> Result<(), Failure> {
    if text.len() as u64 > QUERY_MAX_BYTES {
        return Err(Failure::new(ErrorCode::Query, "This query is too long"));
    }
    Ok(())
}

/// Does a change of a history on lists that are not in the file: those of a session.
/// Gives any other change back.
///
/// # Errors
///
/// `filter` and `query`, as [`Store::set`]. The lists are as before then.
pub(crate) fn change_history(
    filters: &mut Vec<HistoryEntry>,
    queries: &mut Vec<HistoryEntry>,
    change: PrefsSet,
) -> Result<Option<PrefsSet>, Failure> {
    match Step::of(change)? {
        Change::Nothing => {}
        Change::Step(step) => step.do_on_list(match step.list {
            List::Filters => filters,
            List::Queries => queries,
        })?,
        Change::Value(value) => return Ok(Some(value)),
    }
    Ok(None)
}

/// The two histories. They follow the same rules, but for what this type tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum List {
    Filters,
    Queries,
}

impl List {
    /// Its key in the file.
    fn key(self) -> &'static str {
        match self {
            Self::Filters => "history",
            Self::Queries => "queries",
        }
    }

    /// Its entries in the file. A text above the limit is left out, whoever has written it
    /// there: with its star it would stay for ever, take the room of all others, and be too
    /// much for a message. The next change of the list writes the file without it.
    fn of(self, content: &Content) -> Vec<HistoryEntry> {
        let mut entries: Vec<HistoryEntry> = list(content, self.key());
        entries.retain(|entry| self.check_length(&entry.text).is_ok());
        entries
    }

    /// How many entries without a star it keeps.
    fn max(self) -> usize {
        match self {
            Self::Filters => FILTER_HISTORY_MAX,
            Self::Queries => QUERY_HISTORY_MAX,
        }
    }

    /// The most that its texts take together.
    fn max_bytes(self) -> usize {
        match self {
            Self::Filters => HISTORY_MAX_BYTES,
            Self::Queries => QUERY_HISTORY_MAX_BYTES,
        }
    }

    /// Whether a used text asks for no more than all records.
    fn is_nothing(self, text: &str) -> bool {
        match self {
            Self::Filters => text.trim().is_empty(),
            Self::Queries => query::is_all(text),
        }
    }

    /// # Errors
    ///
    /// `filter` or `query`: the text is too long.
    fn check_length(self, text: &str) -> Result<(), Failure> {
        match self {
            Self::Filters => check_length(text),
            Self::Queries => check_query_length(text),
        }
    }

    fn is_full(self) -> Failure {
        match self {
            Self::Filters => Failure::new(
                ErrorCode::Filter,
                "The filter history is full. Remove a starred filter first.",
            ),
            Self::Queries => Failure::new(
                ErrorCode::Query,
                "The query history is full. Remove a starred query first.",
            ),
        }
    }
}

/// What a `prefs.set` asks for.
enum Change {
    /// The use of a text that is no filter or no query.
    Nothing,
    Step(Step),
    /// Not about a history.
    Value(PrefsSet),
}

/// One change of a history.
#[derive(Debug)]
struct Step {
    list: List,
    edit: Edit,
}

#[derive(Debug)]
enum Edit {
    /// Puts a text first, with the star that it has.
    Use(String),
    /// Sets or takes away the star of a text, if it is there.
    Star(HistoryEntry),
    /// Drops every text without a star.
    Clear,
}

impl Step {
    /// # Errors
    ///
    /// `filter`, `query`: the used text is too long.
    fn of(change: PrefsSet) -> Result<Change, Failure> {
        let (list, edit) = match change {
            PrefsSet::HistoryUse(text) => (List::Filters, Edit::Use(text)),
            PrefsSet::HistoryStar(entry) => (List::Filters, Edit::Star(entry)),
            PrefsSet::HistoryClear(_) => (List::Filters, Edit::Clear),
            PrefsSet::QueryUse(text) => (List::Queries, Edit::Use(text)),
            PrefsSet::QueryStar(entry) => (List::Queries, Edit::Star(entry)),
            PrefsSet::QueryClear(_) => (List::Queries, Edit::Clear),
            value => return Ok(Change::Value(value)),
        };
        if let Edit::Use(text) = &edit {
            // Nothing to keep, and no fault of the user.
            if list.is_nothing(text) {
                return Ok(Change::Nothing);
            }
            list.check_length(text)?;
        }
        Ok(Change::Step(Self { list, edit }))
    }

    /// Changes its history in `content`.
    ///
    /// # Errors
    ///
    /// As [`do_on_list`](Self::do_on_list).
    fn do_on(&self, content: &mut Content) -> Result<(), Failure> {
        let mut history = self.list.of(content);
        self.do_on_list(&mut history)?;
        // Texts and flags can always be written.
        let history = serde_json::to_value(history).unwrap_or_default();
        content.insert(self.list.key().to_owned(), history);
        Ok(())
    }

    /// `history` is the list that the step is for.
    ///
    /// # Errors
    ///
    /// `filter`, `query`: those with a star leave no room for the used one. Nothing is
    /// changed then.
    fn do_on_list(&self, history: &mut Vec<HistoryEntry>) -> Result<(), Failure> {
        match &self.edit {
            Edit::Use(text) => {
                let starred = history
                    .iter()
                    .any(|entry| entry.starred && entry.text == *text);
                if !starred && bytes_with_star(history) + text.len() > self.list.max_bytes() {
                    return Err(self.list.is_full());
                }
                history.retain(|entry| entry.text != *text);
                let text = text.clone();
                history.insert(0, HistoryEntry { text, starred });
            }
            Edit::Star(HistoryEntry { text, starred }) => {
                for entry in history.iter_mut().filter(|entry| entry.text == *text) {
                    entry.starred = *starred;
                }
            }
            Edit::Clear => history.retain(|entry| entry.starred),
        }
        drop_oldest(history, self.list);
        Ok(())
    }

    /// The length of the text that it carries.
    fn bytes(&self) -> usize {
        match &self.edit {
            Edit::Use(text) | Edit::Star(HistoryEntry { text, .. }) => text.len(),
            Edit::Clear => 0,
        }
    }
}

impl State {
    /// Says once in the log that texts of the file are left out: see [`List::of`].
    fn tell_long(&mut self) {
        if self.has_told_long {
            return;
        }
        let of_list = |list: List| {
            let entries = self.content.get(list.key()).and_then(Value::as_array);
            let texts = entries.into_iter().flatten().map(|entry| &entry["text"]);
            let texts = texts.filter_map(Value::as_str);
            texts
                .filter(|text| list.check_length(text).is_err())
                .count()
        };
        let count = of_list(List::Filters) + of_list(List::Queries);
        if count > 0 {
            self.has_told_long = true;
            tracing::warn!(
                "Filters and queries in the settings that are too long are left out: {count}"
            );
        }
    }

    /// Keeps a step until it is stored. On a disk that stays full they would
    /// grow without end, so the oldest ones of a list go when they are too long
    /// together.
    fn keep(&mut self, step: Step) {
        let list = step.list;
        self.unsaved_steps.push(step);
        let of_list = self.unsaved_steps.iter().filter(|step| step.list == list);
        // Those of a step and of all behind it.
        let mut bytes: usize = of_list.map(Step::bytes).sum();
        self.unsaved_steps.retain(|step| {
            if step.list != list {
                return true;
            }
            let has_room = bytes <= list.max_bytes();
            bytes -= step.bytes();
            has_room
        });
    }
}

/// The entries with a star, with which a new session starts.
pub(crate) fn starred(mut history: Vec<HistoryEntry>) -> Vec<HistoryEntry> {
    history.retain(|entry| entry.starred);
    history
}

/// Drops the oldest entries without a star, until neither they are too many nor
/// all texts together too long.
fn drop_oldest(history: &mut Vec<HistoryEntry>, list: List) {
    let mut bytes = bytes_with_star(history);
    let mut not_starred = 0;
    history.retain(|entry| {
        if entry.starred {
            return true;
        }
        // Behind one that is dropped, none is kept: the sums only grow.
        not_starred += 1;
        bytes += entry.text.len();
        not_starred <= list.max() && bytes <= list.max_bytes()
    });
}

fn bytes_with_star(history: &[HistoryEntry]) -> usize {
    let starred = history.iter().filter(|entry| entry.starred);
    starred.map(|entry| entry.text.len()).sum()
}

fn not_stored(reason: &str) -> Failure {
    Failure::new(
        ErrorCode::Internal,
        format!("The setting could not be stored: {reason}"),
    )
}

fn read(file: &Path) -> io::Result<Stored> {
    let bytes = match fs::read(file) {
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(Stored::Missing);
        }
        bytes => bytes?,
    };
    Ok(match serde_json::from_slice(&bytes) {
        Ok(content) => Stored::Content(content),
        Err(error) => Stored::Damaged(error.to_string()),
    })
}

/// The value of a key. `None` when it is missing, or when it is of a type that
/// this version does not understand.
fn value<T: DeserializeOwned>(content: &Content, key: &str) -> Option<T> {
    T::deserialize(content.get(key)?).ok()
}

fn recent(content: &Content) -> Vec<String> {
    list(content, RECENT)
}

/// The entries of a list. One that this version does not understand is left
/// out, and the others stay.
fn list<T: DeserializeOwned>(content: &Content, key: &str) -> Vec<T> {
    let entries = content.get(key).and_then(Value::as_array);
    entries
        .into_iter()
        .flatten()
        .filter_map(|entry| T::deserialize(entry).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    /// What the program logs.
    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<u8>>>);

    impl Write for Log {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().expect("no panic").write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Two of these are more than a message to the page can have.
    #[test]
    fn a_giant_entry_does_not_stop_the_settings() {
        use bigjson_core::limits::MESSAGE_MAX_BYTES;
        let folder = tempfile::tempdir().expect("a temporary folder");
        let file = folder.path().join(FILE_NAME);
        let entry = |text: &str, starred| HistoryEntry {
            text: text.to_owned(),
            starred,
        };
        let longest = |most: usize| entry(&"x".repeat(most), true);
        let giant = entry(&"x".repeat(45 * MIB as usize), true);
        let history = [
            entry("a", true),
            longest(FILTER_MAX_BYTES),
            entry("b", false),
        ];
        let queries = [longest(QUERY_MAX_BYTES as usize), entry("c", true)];
        let with_giant = |entries: &[HistoryEntry]| {
            let (first, others) = entries.split_first().expect("it has some");
            let first = [first.clone(), giant.clone()];
            serde_json::json!([&first[..], others].concat())
        };
        let stored = serde_json::json!({
            "wrap": true, "history": with_giant(&history), "queries": with_giant(&queries),
        });
        fs::write(&file, stored.to_string()).expect("a file");

        let log = Log::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .finish();
        // None of these is compared with `assert_eq`: its message would have the texts.
        tracing::subscriber::with_default(subscriber, || {
            let (store, failure) = Store::open(folder.path());
            assert!(failure.is_none());
            let prefs = store.prefs();
            assert!(prefs.history == history && prefs.queries == queries);
            assert!(prefs.wrap);
            let answer = serde_json::to_vec(&prefs).expect("JSON").len() as u64;
            assert!(answer < MESSAGE_MAX_BYTES);

            // It takes no room from the others, and is gone with the next change.
            for change in [
                PrefsSet::HistoryUse("d".to_owned()),
                PrefsSet::QueryUse("d".to_owned()),
            ] {
                assert_eq!(store.set(change), Ok(()));
            }
            let expected = [&[entry("d", false)], &history[..]].concat();
            assert!(store.prefs().history == expected);
            assert!(Store::open(folder.path()).0.prefs() == store.prefs());
        });
        let size = fs::metadata(&file).expect("the file is there").len();
        assert!(size < 2 * MIB, "{size}");
        let log = String::from_utf8(log.0.lock().expect("no panic").clone()).expect("text");
        assert_eq!(log.lines().count(), 1, "{log}");
        assert!(log.contains("too long"), "{log}");
    }

    /// The filters of a tree of stages have room in one filter, so a chain always has.
    #[test]
    fn a_tree_fits_into_one_filter() {
        use bigjson_core::limits::STAGE_TEXTS_MAX_BYTES;
        const { assert!(STAGE_TEXTS_MAX_BYTES <= FILTER_MAX_BYTES as u64) }
    }

    #[test]
    fn steps_that_wait_for_a_write_have_a_limit() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let config = folder.path().join("config");
        fs::write(&config, "a file in the way").expect("a file");
        let (store, _) = Store::open(&config);
        let text = |number: usize| number.to_string().repeat(FILTER_MAX_BYTES);
        // In turn: neither list takes the room of the other.
        let query = |number: usize| number.to_string().repeat(QUERY_MAX_BYTES as usize);
        for number in 0..6 {
            assert!(store.set(PrefsSet::HistoryUse(text(number))).is_err());
            assert!(store.set(PrefsSet::QueryUse(query(number))).is_err());
        }
        for number in 6..10 {
            assert!(store.set(PrefsSet::QueryUse(query(number))).is_err());
        }
        // The star of one that is not there needs no room.
        let star = || HistoryEntry {
            text: "x".repeat(2 * HISTORY_MAX_BYTES),
            starred: true,
        };
        assert_eq!(store.set(PrefsSet::HistoryStar(star())), Ok(()));
        assert_eq!(store.set(PrefsSet::QueryStar(star())), Ok(()));
        let state = store.state();
        let waiting = |list: List| -> Vec<&str> {
            let steps = state.unsaved_steps.iter().filter(|step| step.list == list);
            let text = steps.map(|step| match &step.edit {
                Edit::Use(text) => &text[..1],
                _ => "another step",
            });
            text.collect()
        };
        assert_eq!(waiting(List::Filters), ["2", "3", "4", "5"]);
        assert_eq!(
            waiting(List::Queries),
            ["2", "3", "4", "5", "6", "7", "8", "9"]
        );
    }
}
