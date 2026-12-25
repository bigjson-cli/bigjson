//! Preferences, filter history and recent files, stored in the user's
//! configuration folder in one JSON file.
//!
//! All functions here block.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use bigjson_core::limits::{FILTER_HISTORY_MAX, MIB, RECENT_FILES_MAX};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::failure::Failure;
use crate::folders::{create_private_file, create_private_folder, random_name};
use crate::protocol::{ErrorCode, HistoryEntry, Prefs, PrefsSet};

const FILE_NAME: &str = "bigjson.json";

/// The key of the recent files. The other keys are those of [`Prefs`].
const RECENT: &str = "recent";

/// The key of the filter history.
const HISTORY: &str = "history";

/// The longest text of a filter.
pub(crate) const FILTER_MAX_BYTES: usize = MIB as usize;

/// The most that the texts of the filter history take together, so that the
/// answer to `prefs.get` fits into a message, also when every character needs an
/// escape.
const HISTORY_MAX_BYTES: usize = 4 * MIB as usize;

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
    /// The same for the history, as steps: another program may have changed the
    /// list in the meantime.
    unsaved_steps: Vec<Step>,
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
            history: list(content, HISTORY),
            queries: Vec::new(),
        }
    }

    /// For `prefs.set`. Reads the file again, changes one key, writes a new
    /// file and renames it over the old one.
    ///
    /// # Errors
    ///
    /// `filter`: a used filter is too long, or the history has no room for it;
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

    /// Does one step on the history that is in the file now.
    fn change_history(&self, step: Step) -> Result<(), Failure> {
        let mut state = self.state();
        let stored = self.read_again(&mut state);
        if let Step::Star(star) = &step
            && !list::<HistoryEntry>(&state.content, HISTORY)
                .iter()
                .any(|entry| entry.text == star.text)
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

/// Does a change of the filter history on a list that is not in the file: that of a
/// session. Gives any other change back.
///
/// # Errors
///
/// `filter`, as [`Store::set`]. The list is as before then.
pub(crate) fn change_history(
    history: &mut Vec<HistoryEntry>,
    change: PrefsSet,
) -> Result<Option<PrefsSet>, Failure> {
    match Step::of(change)? {
        Change::Nothing => {}
        Change::Step(step) => step.do_on_list(history)?,
        Change::Value(value) => return Ok(Some(value)),
    }
    Ok(None)
}

/// What a `prefs.set` asks for.
enum Change {
    /// A filter without a text.
    Nothing,
    Step(Step),
    /// Not about the history.
    Value(PrefsSet),
}

/// One change of the filter history.
#[derive(Debug)]
enum Step {
    /// Puts a filter first, with the star that it has.
    Use(String),
    /// Sets or takes away the star of a filter, if it is there.
    Star(HistoryEntry),
    /// Drops every filter without a star.
    Clear,
}

impl Step {
    /// # Errors
    ///
    /// `filter`: the used one is too long. `internal`: it is about queries.
    fn of(change: PrefsSet) -> Result<Change, Failure> {
        Ok(Change::Step(match change {
            // No filter at all: nothing to keep, and no fault of the user.
            PrefsSet::HistoryUse(text) if text.trim().is_empty() => return Ok(Change::Nothing),
            PrefsSet::HistoryUse(text) => {
                check_length(&text)?;
                Self::Use(text)
            }
            PrefsSet::HistoryStar(entry) => Self::Star(entry),
            PrefsSet::HistoryClear(_) => Self::Clear,
            // As values they would be written into the settings of the user.
            PrefsSet::QueryUse(_) | PrefsSet::QueryStar(_) | PrefsSet::QueryClear(_) => {
                return Err(Failure::not_yet());
            }
            value => return Ok(Change::Value(value)),
        }))
    }

    /// Changes the history in `content`.
    ///
    /// # Errors
    ///
    /// As [`do_on_list`](Self::do_on_list).
    fn do_on(&self, content: &mut Content) -> Result<(), Failure> {
        let mut history: Vec<HistoryEntry> = list(content, HISTORY);
        self.do_on_list(&mut history)?;
        // Texts and flags can always be written.
        let history = serde_json::to_value(history).unwrap_or_default();
        content.insert(HISTORY.to_owned(), history);
        Ok(())
    }

    /// # Errors
    ///
    /// `filter`: those with a star leave no room for the used one. Nothing is
    /// changed then.
    fn do_on_list(&self, history: &mut Vec<HistoryEntry>) -> Result<(), Failure> {
        match self {
            Self::Use(text) => {
                let starred = history
                    .iter()
                    .any(|entry| entry.starred && entry.text == *text);
                if !starred && bytes_with_star(history) + text.len() > HISTORY_MAX_BYTES {
                    return Err(Failure::new(
                        ErrorCode::Filter,
                        "The filter history is full. Remove a starred filter first.",
                    ));
                }
                history.retain(|entry| entry.text != *text);
                let text = text.clone();
                history.insert(0, HistoryEntry { text, starred });
            }
            Self::Star(HistoryEntry { text, starred }) => {
                for entry in history.iter_mut().filter(|entry| entry.text == *text) {
                    entry.starred = *starred;
                }
            }
            Self::Clear => history.retain(|entry| entry.starred),
        }
        drop_oldest(history);
        Ok(())
    }

    /// The length of the text that it carries.
    fn bytes(&self) -> usize {
        match self {
            Self::Use(text) | Self::Star(HistoryEntry { text, .. }) => text.len(),
            Self::Clear => 0,
        }
    }
}

impl State {
    /// Keeps a step until it is stored. On a disk that stays full they would
    /// grow without end, so the oldest ones go when they are too long together.
    fn keep(&mut self, step: Step) {
        self.unsaved_steps.push(step);
        let mut bytes = 0;
        let kept = self.unsaved_steps.iter().rev().take_while(|step| {
            bytes += step.bytes();
            bytes <= HISTORY_MAX_BYTES
        });
        let dropped = self.unsaved_steps.len() - kept.count();
        self.unsaved_steps.drain(..dropped);
    }
}

/// Drops the oldest filters without a star, until neither they are too many nor
/// all texts together too long.
fn drop_oldest(history: &mut Vec<HistoryEntry>) {
    let mut bytes = bytes_with_star(history);
    let mut not_starred = 0;
    history.retain(|entry| {
        if entry.starred {
            return true;
        }
        // Behind one that is dropped, none is kept: the sums only grow.
        not_starred += 1;
        bytes += entry.text.len();
        not_starred <= FILTER_HISTORY_MAX && bytes <= HISTORY_MAX_BYTES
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
    use super::*;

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
        for number in 0..6 {
            assert!(store.set(PrefsSet::HistoryUse(text(number))).is_err());
        }
        // The star of a filter that is not there needs no room.
        let star = HistoryEntry {
            text: "x".repeat(2 * HISTORY_MAX_BYTES),
            starred: true,
        };
        assert_eq!(store.set(PrefsSet::HistoryStar(star)), Ok(()));
        let state = store.state();
        let waiting = state.unsaved_steps.iter().map(|step| match step {
            Step::Use(text) => &text[..1],
            _ => "another step",
        });
        assert_eq!(waiting.collect::<Vec<_>>(), ["2", "3", "4", "5"]);
    }
}
