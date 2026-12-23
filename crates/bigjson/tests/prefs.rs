//! Preferences, the filter history and recent files.

use std::fs;
use std::path::{Path, PathBuf};

use bigjson::prefs::Store;
use bigjson::protocol::{ErrorCode, HistoryEntry, Prefs, PrefsSet, Theme};
use serde_json::Value;
use tempfile::TempDir;

fn folder() -> TempDir {
    tempfile::tempdir().expect("a temporary folder")
}

/// A store whose file is fine, or not there.
fn open(folder: &Path) -> Store {
    let (store, failure) = Store::open(folder);
    assert_eq!(failure, None);
    store
}

fn defaults() -> Prefs {
    Prefs {
        theme: None,
        wrap: false,
        colours: true,
        depth: Some(2),
        strip_folded: false,
        history: Vec::new(),
    }
}

fn file(folder: &Path) -> PathBuf {
    folder.join("bigjson.json")
}

fn content(folder: &Path) -> Value {
    let text = fs::read_to_string(file(folder)).expect("the file is there");
    serde_json::from_str(&text).expect("the file is JSON")
}

fn filters(
    numbers: impl Iterator<Item = usize>,
    starred: impl Fn(usize) -> bool,
) -> Vec<HistoryEntry> {
    numbers
        .map(|number| HistoryEntry {
            text: format!("a = {number}"),
            starred: starred(number),
        })
        .collect()
}

#[test]
fn defaults_without_a_file() {
    let folder = folder();
    let store = open(folder.path());
    assert_eq!(store.prefs(), defaults());
    assert!(store.recent().is_empty());
    assert!(!file(folder.path()).exists());

    let missing = folder.path().join("a").join("b");
    assert_eq!(open(&missing).prefs(), defaults());
    assert!(!missing.exists());
}

#[test]
fn a_value_is_there_in_the_next_run() {
    let folder = folder();
    // The folder is made when it is needed.
    let config = folder.path().join("a").join("b");
    let store = open(&config);
    let history = filters(0..3, |number| number == 1);
    for change in [
        PrefsSet::Theme(Theme::Light),
        PrefsSet::Wrap(true),
        PrefsSet::Colours(false),
        PrefsSet::Depth(None),
        PrefsSet::StripFolded(true),
        PrefsSet::History(history.clone()),
    ] {
        assert_eq!(store.set(change), Ok(()));
    }
    let expected = Prefs {
        theme: Some(Theme::Light),
        wrap: true,
        colours: false,
        depth: None,
        strip_folded: true,
        history,
    };
    assert_eq!(store.prefs(), expected);
    assert_eq!(open(&config).prefs(), expected);
    // No temporary file is left.
    assert_eq!(fs::read_dir(&config).expect("the folder").count(), 1);
}

#[test]
fn two_programs_do_not_lose_changes() {
    let folder = folder();
    let first = open(folder.path());
    let second = open(folder.path());
    assert_eq!(first.set(PrefsSet::Wrap(true)), Ok(()));
    assert_eq!(second.set(PrefsSet::Theme(Theme::Dark)), Ok(()));
    let expected = Prefs {
        theme: Some(Theme::Dark),
        wrap: true,
        ..defaults()
    };
    assert_eq!(open(folder.path()).prefs(), expected);
    assert_eq!(second.prefs(), expected);
}

#[test]
fn a_damaged_file_gives_defaults_once() {
    for damaged in ["{", "", "[]", "\u{fffd}"] {
        let folder = folder();
        fs::write(file(folder.path()), damaged).expect("a file");
        let (store, failure) = Store::open(folder.path());
        assert_eq!(store.prefs(), defaults());
        assert_eq!(
            failure.map(|failure| failure.code),
            Some(ErrorCode::Internal)
        );

        assert_eq!(store.set(PrefsSet::Wrap(true)), Ok(()));
        assert!(open(folder.path()).prefs().wrap);
    }
}

#[test]
fn a_file_that_is_damaged_later_keeps_what_is_known() {
    let folder = folder();
    let store = open(folder.path());
    assert_eq!(store.set(PrefsSet::Wrap(true)), Ok(()));
    fs::write(file(folder.path()), "{").expect("the file can be changed");
    assert_eq!(store.set(PrefsSet::Theme(Theme::Dark)), Ok(()));
    assert!(open(folder.path()).prefs().wrap);
}

#[test]
fn a_file_that_cannot_be_read_is_not_replaced() {
    let folder = folder();
    // A folder in its place stands for any error of the system.
    fs::create_dir(file(folder.path())).expect("a folder");
    let (store, failure) = Store::open(folder.path());
    assert_eq!(
        failure.map(|failure| failure.code),
        Some(ErrorCode::Internal)
    );
    let refusal = store.set(PrefsSet::Wrap(true)).expect_err("it is a folder");
    assert_eq!(refusal.code, ErrorCode::Internal);
    assert!(store.prefs().wrap);
    assert!(file(folder.path()).is_dir());
}

#[test]
fn unknown_keys_stay() {
    let folder = folder();
    fs::write(file(folder.path()), r#"{"later": 1, "wrap": "often"}"#).expect("a file");
    let store = open(folder.path());
    // A value that this version does not understand counts as its default.
    assert_eq!(store.prefs(), defaults());
    assert_eq!(store.set(PrefsSet::Colours(false)), Ok(()));
    let content = content(folder.path());
    assert_eq!(content["later"], 1);
    assert_eq!(content["colours"], false);
}

#[test]
fn an_entry_that_cannot_be_read_does_not_drop_the_others() {
    let folder = folder();
    fs::write(
        file(folder.path()),
        r#"{
            "history": [
                {"text": "a = 0", "starred": true},
                {"text": "a = 1"},
                7,
                {"text": "a = 2", "starred": false, "later": 1}
            ],
            "recent": ["/a.json", null, "/b.json"]
        }"#,
    )
    .expect("a file");
    let store = open(folder.path());
    let history = filters([0, 2].into_iter(), |number| number == 0);
    assert_eq!(store.prefs().history, history);
    assert_eq!(store.recent(), ["/a.json", "/b.json"].map(PathBuf::from));

    assert_eq!(store.add_recent(Path::new("/c.json")), Ok(()));
    let store = open(folder.path());
    assert_eq!(store.prefs().history, history);
    assert_eq!(
        store.recent(),
        ["/c.json", "/a.json", "/b.json"].map(PathBuf::from)
    );
}

#[test]
fn the_history_has_a_limit() {
    let folder = folder();
    let store = open(folder.path());

    let all = filters(0..210, |number| number % 10 == 5 && number < 200);
    assert_eq!(all.iter().filter(|filter| filter.starred).count(), 20);
    assert_eq!(store.set(PrefsSet::History(all.clone())), Ok(()));
    assert_eq!(store.prefs().history, all);

    // The first is the newest. The 20 oldest are starred.
    let all = filters(0..230, |number| number >= 210);
    assert_eq!(store.set(PrefsSet::History(all.clone())), Ok(()));
    let mut expected = all[..200].to_vec();
    expected.extend_from_slice(&all[210..]);
    assert_eq!(store.prefs().history, expected);
    assert_eq!(open(folder.path()).prefs().history, expected);
}

#[test]
fn twenty_recent_files() {
    let folder = folder();
    let store = open(folder.path());
    let path = |number: usize| folder.path().join(format!("{number}.json"));
    for number in 0..25 {
        assert_eq!(store.add_recent(&path(number)), Ok(()));
    }
    let newest: Vec<_> = (5..25).rev().map(path).collect();
    assert_eq!(store.recent(), newest);

    let third = newest[2].clone();
    assert_eq!(store.add_recent(&third), Ok(()));
    let recent = store.recent();
    assert_eq!(recent.len(), 20);
    assert_eq!(recent[..4], [third, path(24), path(23), path(21)]);
    assert_eq!(open(folder.path()).recent(), recent);
    // They are no preference.
    assert_eq!(store.prefs(), defaults());
}

#[cfg(unix)]
#[test]
fn only_the_user_can_read_the_file() {
    use std::os::unix::fs::PermissionsExt;

    let folder = folder();
    let store = open(folder.path());
    assert_eq!(store.set(PrefsSet::Wrap(true)), Ok(()));
    let facts = fs::metadata(file(folder.path())).expect("the file is there");
    assert_eq!(facts.permissions().mode() & 0o777, 0o600);
}

#[test]
fn a_folder_that_cannot_be_written() {
    let folder = folder();
    let config = folder.path().join("config");
    fs::write(&config, "a file in the way").expect("a file");
    let store = open(&config);
    let failure = store
        .set(PrefsSet::Wrap(true))
        .expect_err("nothing can be stored");
    assert_eq!(failure.code, ErrorCode::Internal);
    assert!(store.prefs().wrap);
}

#[test]
fn a_change_that_was_not_stored_is_stored_with_the_next() {
    let folder = folder();
    let config = folder.path().join("config");
    fs::write(&config, "a file in the way").expect("a file");
    let store = open(&config);
    assert!(store.set(PrefsSet::Wrap(true)).is_err());

    fs::remove_file(&config).expect("the file is there");
    // Another program stores something in between.
    assert_eq!(open(&config).set(PrefsSet::Colours(false)), Ok(()));
    assert_eq!(store.set(PrefsSet::Theme(Theme::Dark)), Ok(()));
    let expected = Prefs {
        theme: Some(Theme::Dark),
        wrap: true,
        colours: false,
        ..defaults()
    };
    assert_eq!(store.prefs(), expected);
    assert_eq!(open(&config).prefs(), expected);
}
