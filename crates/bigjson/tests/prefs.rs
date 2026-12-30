//! Preferences, the histories of filters and queries, and recent files.

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use bigjson::prefs::Store;
use bigjson::protocol::{Empty, ErrorCode, FilterView, HistoryEntry, Prefs, PrefsSet, Theme};
use bigjson::server::testing::{Clock, Gate, Hooks};
use bigjson_core::limits::MESSAGE_MAX_BYTES;
use bigjson_text::{filters, queries};
use serde_json::{Value, json};
use support::PATIENCE;
use support::server::{OpenAtEnd, Place, wait_until};
use support::session::state;
use support::tab::Tab;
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
        filter_view: FilterView::Tree,
        history: Vec::new(),
        queries: Vec::new(),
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

fn use_filter(store: &Store, text: &str) {
    assert_eq!(store.set(PrefsSet::HistoryUse(text.to_owned())), Ok(()));
}

fn star_filter(store: &Store, text: &str) {
    let entry = HistoryEntry {
        text: text.to_owned(),
        starred: true,
    };
    assert_eq!(store.set(PrefsSet::HistoryStar(entry)), Ok(()));
}

/// The texts and stars of the history in the file, which are also those that the
/// store has.
fn history(folder: &Path, store: &Store) -> Vec<(String, bool)> {
    let history = store.prefs().history;
    assert_eq!(open(folder).prefs().history, history);
    history
        .into_iter()
        .map(|entry| (entry.text, entry.starred))
        .collect()
}

/// The history that is expected: a `*` at the end of a text is its star.
fn listed(texts: &[&str]) -> Vec<(String, bool)> {
    let entry = |text: &&str| match text.strip_suffix('*') {
        Some(text) => (text.to_owned(), true),
        None => ((*text).to_owned(), false),
    };
    texts.iter().map(entry).collect()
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
    for change in [
        PrefsSet::Theme(Theme::Light),
        PrefsSet::Wrap(true),
        PrefsSet::Colours(false),
        PrefsSet::Depth(None),
        PrefsSet::FilterView(FilterView::Code),
        PrefsSet::HistoryUse("a = 0".to_owned()),
    ] {
        assert_eq!(store.set(change), Ok(()));
    }
    let expected = Prefs {
        theme: Some(Theme::Light),
        wrap: true,
        colours: false,
        depth: None,
        filter_view: FilterView::Code,
        history: filters(0..1, |_| false),
        queries: Vec::new(),
    };
    assert_eq!(store.prefs(), expected);
    assert_eq!(open(&config).prefs(), expected);
    // No temporary file is left.
    assert_eq!(fs::read_dir(&config).expect("the folder").count(), 1);
}

#[test]
fn a_setting_that_is_gone_leaves_the_file() {
    let folder = folder();
    fs::write(
        file(folder.path()),
        r#"{"stripFolded": true, "wrap": true, "of a later version": 1}"#,
    )
    .expect("the settings");
    let store = open(folder.path());
    assert!(store.prefs().wrap);
    assert_eq!(store.set(PrefsSet::Colours(false)), Ok(()));
    let text = fs::read_to_string(file(folder.path())).expect("the settings");
    assert!(!text.contains("stripFolded"), "{text}");
    // What this program does not know stays.
    assert!(text.contains("of a later version"), "{text}");
    assert!(open(folder.path()).prefs().wrap);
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

/// How the filter popup shows a filter. A settings file of before has no such key.
#[test]
fn the_view_of_the_filter_is_a_setting() {
    let folder = folder();
    let old = r#"{"wrap": true, "stripFolded": true}"#;
    fs::write(file(folder.path()), old).expect("a file");
    // `open` also says that nobody is warned.
    let store = open(folder.path());
    assert_eq!(store.prefs().filter_view, FilterView::Tree);
    for (view, text) in [(FilterView::Code, "code"), (FilterView::Tree, "tree")] {
        assert_eq!(store.set(PrefsSet::FilterView(view)), Ok(()));
        assert_eq!(content(folder.path())["filterView"], text);
        let expected = Prefs {
            wrap: true,
            strip_folded: true,
            filter_view: view,
            ..defaults()
        };
        assert_eq!(open(folder.path()).prefs(), expected);
    }
    // One of a later version counts as the first one, and the others stay.
    let later = r#"{"wrap": true, "filterView": "table"}"#;
    fs::write(file(folder.path()), later).expect("a file");
    let expected = Prefs {
        wrap: true,
        ..defaults()
    };
    assert_eq!(open(folder.path()).prefs(), expected);

    // Over the socket, as the page asks.
    let server = Place::new().start(&[]);
    let mut tab = server.tab();
    let prefs = tab.ask("prefs.get", json!({}));
    assert_eq!(prefs["filterView"], "tree");
    tab.ask("prefs.set", json!({ "key": "filterView", "value": "code" }));
    let wrong = json!({ "key": "filterView", "value": "table" });
    assert_eq!(tab.refused("prefs.set", wrong), "bad_request");
    drop(tab);
    let server = server.stop().start(&[]);
    let prefs = server.tab().ask("prefs.get", json!({}));
    assert_eq!(prefs["filterView"], "code");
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
fn a_used_filter_comes_first() {
    let folder = folder();
    let store = open(folder.path());
    for text in ["a", "b", "a"] {
        use_filter(&store, text);
    }
    assert_eq!(history(folder.path(), &store), listed(&["a", "b"]));
}

#[test]
fn a_used_filter_keeps_its_star() {
    let folder = folder();
    let store = open(folder.path());
    use_filter(&store, "a");
    star_filter(&store, "a");
    use_filter(&store, "b");
    use_filter(&store, "a");
    assert_eq!(history(folder.path(), &store), listed(&["a*", "b"]));
}

#[test]
fn a_star_does_not_move_a_filter() {
    let folder = folder();
    let store = open(folder.path());
    use_filter(&store, "a");
    use_filter(&store, "b");
    star_filter(&store, "a");
    assert_eq!(history(folder.path(), &store), listed(&["b", "a*"]));

    let without = HistoryEntry {
        text: "a".to_owned(),
        starred: false,
    };
    assert_eq!(store.set(PrefsSet::HistoryStar(without)), Ok(()));
    assert_eq!(history(folder.path(), &store), listed(&["b", "a"]));
}

#[test]
fn a_star_for_an_unknown_filter_does_nothing() {
    let folder = folder();
    let store = open(folder.path());
    star_filter(&store, "x");
    assert_eq!(history(folder.path(), &store), []);
}

#[test]
fn clear_keeps_the_stars() {
    let folder = folder();
    let store = open(folder.path());
    for text in ["a", "b", "c"] {
        use_filter(&store, text);
    }
    star_filter(&store, "b");
    assert_eq!(store.set(PrefsSet::HistoryClear(Empty {})), Ok(()));
    assert_eq!(history(folder.path(), &store), listed(&["b*"]));
}

#[test]
fn the_history_has_a_limit() {
    let folder = folder();
    let store = open(folder.path());
    // The oldest one has a star, and two in the middle.
    let starred = [0, 100, 150];
    for entry in filters(0..204, |_| false) {
        use_filter(&store, &entry.text);
        if starred
            .iter()
            .any(|number| entry.text == format!("a = {number}"))
        {
            star_filter(&store, &entry.text);
        }
    }
    // Of the 201 without a star, the oldest one is gone.
    let numbers = (0..204).rev().filter(|number| *number != 1);
    let expected = filters(numbers, |number| starred.contains(&number));
    assert_eq!(expected.len(), 203);
    assert_eq!(store.prefs().history, expected);
    assert_eq!(open(folder.path()).prefs().history, expected);
}

#[test]
fn a_filter_that_is_too_long_is_not_kept() {
    let folder = folder();
    let store = open(folder.path());
    let longest = "x".repeat(1024 * 1024);
    use_filter(&store, &longest);
    let too_long = PrefsSet::HistoryUse(format!("{longest}x"));
    let failure = store.set(too_long).expect_err("it is too long");
    assert_eq!(failure.code, ErrorCode::Filter);
    assert_eq!(failure.message, filters::TOO_LONG.as_str());
    // Not compared with `assert_eq`: its message would have both texts.
    assert!(history(folder.path(), &store) == [(longest, false)]);
}

/// A filter of exactly 1 MiB, the longest that is allowed.
fn long_filter(number: usize) -> String {
    let mut text = number.to_string();
    text.push_str(&"x".repeat(1024 * 1024 - text.len()));
    text
}

/// The first bytes of each text, with its star: the whole texts are too long
/// for the message of a failed test.
fn beginnings(history: &[HistoryEntry]) -> Vec<(&str, bool)> {
    let beginning = |entry: &HistoryEntry| entry.text.find('x').unwrap_or(entry.text.len());
    history
        .iter()
        .map(|entry| (&entry.text[..beginning(entry)], entry.starred))
        .collect()
}

#[test]
fn a_long_history_fits_into_a_message() {
    let folder = folder();
    let store = open(folder.path());
    for number in 0..40 {
        use_filter(&store, &long_filter(number));
    }
    let prefs = store.prefs();
    let answer = serde_json::to_string(&prefs).expect("JSON");
    assert!((answer.len() as u64) < MESSAGE_MAX_BYTES);
    assert_eq!(
        beginnings(&prefs.history),
        [("39", false), ("38", false), ("37", false), ("36", false)]
    );
    assert!(open(folder.path()).prefs() == prefs);
}

#[test]
fn starred_filters_are_never_dropped_for_room() {
    let folder = folder();
    let store = open(folder.path());
    for number in 0..3 {
        use_filter(&store, &long_filter(number));
    }
    star_filter(&store, &long_filter(0));
    for number in 3..8 {
        use_filter(&store, &long_filter(number));
    }
    assert_eq!(
        beginnings(&store.prefs().history),
        [("7", false), ("6", false), ("5", false), ("0", true)]
    );
}

#[test]
fn a_history_full_of_stars_takes_no_more() {
    let folder = folder();
    let store = open(folder.path());
    for number in 0..4 {
        use_filter(&store, &long_filter(number));
        star_filter(&store, &long_filter(number));
    }
    let failure = store
        .set(PrefsSet::HistoryUse("a".to_owned()))
        .expect_err("there is no room");
    assert_eq!(failure.code, ErrorCode::Filter);
    assert_eq!(failure.message, filters::HISTORY_FULL.as_str());
    let before = [("3", true), ("2", true), ("1", true), ("0", true)];
    assert_eq!(beginnings(&store.prefs().history), before);
    assert_eq!(beginnings(&open(folder.path()).prefs().history), before);

    // It needs no more room.
    use_filter(&store, &long_filter(1));
    assert_eq!(
        beginnings(&store.prefs().history),
        [("1", true), ("3", true), ("2", true), ("0", true)]
    );
}

#[test]
fn a_history_above_the_limit_is_cut_at_its_next_change() {
    let folder = folder();
    let stored: Vec<_> = (0..6)
        .map(|number| HistoryEntry {
            text: long_filter(number),
            starred: number == 5,
        })
        .collect();
    let content = serde_json::json!({ "history": stored });
    fs::write(file(folder.path()), content.to_string()).expect("a file");
    let store = open(folder.path());
    assert!(store.prefs().history == stored);
    use_filter(&store, "a");
    assert_eq!(
        beginnings(&store.prefs().history),
        [("a", false), ("0", false), ("1", false), ("5", true)]
    );
}

#[test]
fn an_empty_filter_is_not_kept() {
    let folder = folder();
    let store = open(folder.path());
    use_filter(&store, "");
    use_filter(&store, " \t\n");
    assert_eq!(store.prefs().history, []);
    assert!(!file(folder.path()).exists());
}

#[test]
fn two_tabs_do_not_overwrite_each_other() {
    let folder = folder();
    let (first, second) = (open(folder.path()), open(folder.path()));
    use_filter(&first, "a");
    use_filter(&second, "b");
    assert_eq!(history(folder.path(), &first), listed(&["b", "a"]));
    assert_eq!(history(folder.path(), &second), listed(&["b", "a"]));
}

#[test]
fn a_history_of_the_first_release_stays_readable() {
    let folder = folder();
    let stored =
        r#"{"history": [{"text": "a", "starred": false}, {"text": "b", "starred": true}]}"#;
    fs::write(file(folder.path()), stored).expect("a file");
    let store = open(folder.path());
    assert_eq!(history(folder.path(), &store), listed(&["a", "b*"]));
    use_filter(&store, "c");
    assert_eq!(history(folder.path(), &store), listed(&["c", "a", "b*"]));
}

/// A store whose writes fail as long as a file is in the place of its folder.
fn open_blocked(config: &Path) -> Store {
    fs::write(config, "a file in the way").expect("a file");
    open(config)
}

fn use_filter_unstored(store: &Store, text: &str) {
    let failure = store.set(PrefsSet::HistoryUse(text.to_owned()));
    assert_eq!(
        failure.map_err(|failure| failure.code),
        Err(ErrorCode::Internal)
    );
}

#[test]
fn a_step_that_was_not_stored_does_not_drop_those_of_others() {
    let folder = folder();
    let config = folder.path().join("config");
    let first = open_blocked(&config);
    use_filter_unstored(&first, "a");
    fs::remove_file(&config).expect("the file is there");

    use_filter(&open(&config), "b");
    let texts = |store: &Store| -> Vec<String> {
        let history = store.prefs().history;
        history.into_iter().map(|entry| entry.text).collect()
    };
    assert_eq!(texts(&first), ["a", "b"]);
    assert_eq!(texts(&open(&config)), ["b"]);

    assert_eq!(first.set(PrefsSet::Wrap(true)), Ok(()));
    assert_eq!(history(&config, &first), listed(&["a", "b"]));
    assert!(open(&config).prefs().wrap);

    // It is stored now, and not done once more.
    let other = open(&config);
    assert_eq!(other.set(PrefsSet::HistoryClear(Empty {})), Ok(()));
    assert_eq!(first.set(PrefsSet::Wrap(false)), Ok(()));
    assert_eq!(history(&config, &first), []);
}

#[test]
fn every_kind_of_step_is_done_again() {
    let folder = folder();
    let config = folder.path().join("config");
    let first = open_blocked(&config);
    assert!(first.set(PrefsSet::HistoryClear(Empty {})).is_err());
    use_filter_unstored(&first, "a");
    let star = HistoryEntry {
        text: "a".to_owned(),
        starred: true,
    };
    assert!(first.set(PrefsSet::HistoryStar(star)).is_err());
    fs::remove_file(&config).expect("the file is there");

    let second = open(&config);
    for text in ["x", "y", "b"] {
        use_filter(&second, text);
    }
    star_filter(&second, "y");
    assert_eq!(first.set(PrefsSet::Wrap(true)), Ok(()));
    assert_eq!(history(&config, &first), listed(&["a*", "y*"]));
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

/// As if they were opened one after the other.
#[test]
fn many_recent_files_at_once() {
    let folder = folder();
    let store = open(folder.path());
    let path = |number: usize| folder.path().join(format!("{number}.json"));
    for number in 0..3 {
        assert_eq!(store.add_recent(&path(number)), Ok(()));
    }
    let added = [path(1), path(7), path(8), path(7)];
    let result = store.add_all_recent(added.iter().map(PathBuf::as_path));
    assert_eq!(result, Ok(()));
    assert_eq!(store.recent(), [7, 8, 1, 2, 0].map(path));
    let many: Vec<PathBuf> = (10..40).map(path).collect();
    let result = store.add_all_recent(many.iter().map(PathBuf::as_path));
    assert_eq!(result, Ok(()));
    let newest: Vec<PathBuf> = (20..40).rev().map(path).collect();
    assert_eq!(store.recent(), newest);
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

/// While a session is open, its history takes the place of the user's own.
#[test]
fn the_history_goes_into_the_session() {
    let set = |key: &str, value: Value| ("prefs.set", json!({ "key": key, "value": value }));
    let star = |text: &str| set("historyStar", json!({ "text": text, "starred": true }));
    let history = |tab: &mut Tab| {
        let history = tab.ask("prefs.get", json!({}))["history"].take();
        let history = history.as_array().expect("a list").clone();
        let entry = |entry: &Value| {
            let mark = if entry["starred"] == true { "*" } else { "" };
            format!("{}{mark}", entry["text"].as_str().expect("text"))
        };
        history.iter().map(entry).collect::<Vec<_>>()
    };
    let server = Place::new().start(&[]);
    let mut tab = server.tab();
    for (op, fields) in [
        set("historyUse", "a".into()),
        set("historyUse", "b".into()),
        star("a"),
    ] {
        tab.ask(op, fields);
    }
    drop(tab);
    let place = server.stop();
    let own = file(&place.folders().config);
    let before = fs::read(&own).expect("the preferences");

    // A new one begins with the filters that have a star.
    let server = place.start(&["--session", "s"]);
    let mut tab = server.tab();
    assert_eq!(history(&mut tab), ["a*"]);
    for (op, fields) in [
        set("historyUse", "c".into()),
        set("historyUse", "d".into()),
        set("historyUse", " ".into()),
        star("d"),
        star("none"),
        set("historyUse", "a".into()),
    ] {
        tab.ask(op, fields);
    }
    assert_eq!(history(&mut tab), ["a*", "d*", "c"]);
    let long = set("historyUse", "x".repeat(2 << 20).into());
    assert_eq!(tab.refused(long.0, long.1), "filter");
    let (op, fields) = set("historyClear", json!({}));
    tab.ask(op, fields);
    assert_eq!(history(&mut tab), ["a*", "d*"]);
    assert_eq!(fs::read(&own).expect("the preferences"), before);
    // Everything else belongs to the user.
    let (op, fields) = set("wrap", true.into());
    tab.ask(op, fields);
    drop(tab);
    let place = server.stop();
    assert_eq!(content(&place.folders().config)["wrap"], true);
    assert_eq!(content(&place.folders().config)["history"][1]["text"], "a");
    let wanted = json!([{ "text": "a", "starred": true }, { "text": "d", "starred": true }]);
    assert_eq!(state(&place)["history"], wanted);

    let server = place.start(&["--session", "s"]);
    assert_eq!(history(&mut server.tab()), ["a*", "d*"]);
    let server = server.stop().start(&[]);
    assert_eq!(history(&mut server.tab()), ["b", "a*"]);
}

fn use_query(store: &Store, text: &str) {
    assert_eq!(store.set(PrefsSet::QueryUse(text.to_owned())), Ok(()));
}

fn star_query(store: &Store, text: &str) {
    assert_eq!(store.set(PrefsSet::QueryStar(marked(text))), Ok(()));
}

fn marked(text: &str) -> HistoryEntry {
    HistoryEntry {
        text: text.to_owned(),
        starred: true,
    }
}

/// As [`history`], of the queries.
fn queries(folder: &Path, store: &Store) -> Vec<(String, bool)> {
    let queries = store.prefs().queries;
    assert!(open(folder).prefs().queries == queries);
    queries
        .into_iter()
        .map(|entry| (entry.text, entry.starred))
        .collect()
}

#[test]
fn queries_have_a_history_of_their_own() {
    let folder = folder();
    let store = open(folder.path());
    for text in ["a", "b", "both"] {
        use_filter(&store, text);
    }
    for text in ["both", "c", "d", "c"] {
        use_query(&store, text);
    }
    star_query(&store, "both");
    let filters = || history(folder.path(), &store);
    let queries = || queries(folder.path(), &store);
    assert_eq!(filters(), listed(&["both", "b", "a"]));
    assert_eq!(queries(), listed(&["c", "d", "both*"]));
    let stored = content(folder.path());
    assert_eq!(
        stored["queries"][2],
        json!({ "text": "both", "starred": true })
    );
    // No change is stored as a value of its own.
    let keys = stored.as_object().expect("an object").keys();
    assert_eq!(keys.collect::<Vec<_>>(), ["history", "queries"]);

    // A used one keeps its star, and a star is for one list alone.
    use_query(&store, "both");
    star_filter(&store, "a");
    assert_eq!(filters(), listed(&["both", "b", "a*"]));
    assert_eq!(queries(), listed(&["both*", "c", "d"]));
    assert_eq!(store.set(PrefsSet::QueryClear(Empty {})), Ok(()));
    assert_eq!(filters(), listed(&["both", "b", "a*"]));
    assert_eq!(queries(), listed(&["both*"]));
    assert_eq!(store.set(PrefsSet::HistoryClear(Empty {})), Ok(()));
    assert_eq!(filters(), listed(&["a*"]));
    assert_eq!(queries(), listed(&["both*"]));

    // A star for one that is not there writes nothing, also when a filter has the text.
    fs::remove_file(file(folder.path())).expect("the file is there");
    star_query(&store, "a");
    star_filter(&store, "both");
    assert!(!file(folder.path()).exists());
}

/// A query of exactly 256 KiB, the longest that is allowed.
fn long_query(number: usize) -> String {
    let mut text = number.to_string();
    text.push_str(&"x".repeat(256 * 1024 - text.len()));
    text
}

#[test]
fn the_history_of_queries_has_its_limits() {
    let folder = folder();
    let store = open(folder.path());
    let starred = [0, 100, 150];
    for number in 0..204 {
        use_query(&store, &number.to_string());
        if starred.contains(&number) {
            star_query(&store, &number.to_string());
        }
    }
    // Of the 201 without a star, the oldest one is gone.
    let numbers = (0..204).rev().filter(|number| *number != 1);
    let expected: Vec<_> = numbers
        .map(|number| (number.to_string(), starred.contains(&number)))
        .collect();
    assert_eq!(expected.len(), 203);
    assert_eq!(queries(folder.path(), &store), expected);

    // 2 MiB are eight of the longest ones, the starred one among them.
    let folder = self::folder();
    let store = open(folder.path());
    use_query(&store, &long_query(0));
    star_query(&store, &long_query(0));
    for number in 1..8 {
        use_query(&store, &long_query(number));
    }
    let numbers = |store: &Store| -> Vec<(usize, bool)> {
        let queries = store.prefs().queries;
        let numbers = beginnings(&queries).into_iter();
        numbers
            .map(|(text, starred)| (text.parse().expect("a number"), starred))
            .collect()
    };
    let with = |numbers: &[usize]| -> Vec<(usize, bool)> {
        numbers
            .iter()
            .map(|number| (*number, *number == 0))
            .collect()
    };
    assert_eq!(numbers(&store), with(&[7, 6, 5, 4, 3, 2, 1, 0]));
    use_query(&store, "8");
    assert_eq!(numbers(&store), with(&[8, 7, 6, 5, 4, 3, 2, 0]));

    // Full of stars, it takes no more, and says so.
    assert_eq!(store.set(PrefsSet::QueryClear(Empty {})), Ok(()));
    for number in 1..8 {
        use_query(&store, &long_query(number));
        star_query(&store, &long_query(number));
    }
    let before = store.prefs();
    assert_eq!(before.queries.len(), 8);
    let refusal = store.set(PrefsSet::QueryUse("a".to_owned()));
    let refusal = refusal.expect_err("there is no room");
    assert_eq!(refusal.code, ErrorCode::Query);
    assert_eq!(refusal.message, queries::HISTORY_FULL.as_str());
    assert!(store.prefs() == before);
    assert!(open(folder.path()).prefs() == before);
    // One of them needs no more room, and the filters have their own.
    use_query(&store, &long_query(2));
    assert_eq!(numbers(&store)[0], (2, true));
    use_filter(&store, "a");
}

#[test]
fn a_query_that_is_too_long_is_refused() {
    let folder = folder();
    let store = open(folder.path());
    let longest = long_query(1);
    use_query(&store, &longest);
    let too_long = store.set(PrefsSet::QueryUse(format!("{longest}x")));
    let failure = too_long.expect_err("it is too long");
    assert_eq!(failure.code, ErrorCode::Query);
    assert_eq!(failure.message, queries::TOO_LONG.as_str());
    assert!(queries(folder.path(), &store) == [(longest, false)]);
}

/// A program of before knows no `queries`: for it they are as `later` is for this one.
#[test]
fn an_older_program_keeps_the_queries() {
    let folder = folder();
    let stored = json!({
        "queries": [{ "text": "$.map(r => r.id)", "starred": true }],
        "later": { "a": [1] },
    });
    fs::write(file(folder.path()), stored.to_string()).expect("a file");
    let store = open(folder.path());
    assert_eq!(
        queries(folder.path(), &store),
        listed(&["$.map(r => r.id)*"])
    );
    assert_eq!(store.set(PrefsSet::Theme(Theme::Dark)), Ok(()));
    let mut expected = stored;
    expected["theme"] = "dark".into();
    assert_eq!(content(folder.path()), expected);
}

/// Each of these characters takes six bytes in JSON.
#[test]
fn the_settings_fit_a_message() {
    let place = Place::new();
    let config = place.folders().config;
    let store = open(&config);
    let text = |number: u8, length: usize| {
        let mut text = "\u{1}".repeat(length - 1);
        text.push(char::from(b'a' + number));
        text
    };
    for number in 0..4 {
        use_filter(&store, &text(number, 1024 * 1024));
    }
    for number in 0..8 {
        use_query(&store, &text(number, 256 * 1024));
    }
    let prefs = store.prefs();
    assert_eq!((prefs.history.len(), prefs.queries.len()), (4, 8));
    let answer = serde_json::to_string(&prefs).expect("JSON").len() as u64;
    assert!(answer > 35 * 1024 * 1024, "{answer}");
    assert!(answer < MESSAGE_MAX_BYTES, "{answer}");
    // So a page gets them.
    let server = place.start(&[]);
    let answer = server.tab().ask("prefs.get", json!({}));
    assert_eq!(answer["history"].as_array().map(Vec::len), Some(4));
    assert_eq!(answer["queries"].as_array().map(Vec::len), Some(8));
}

#[test]
fn what_is_no_query_is_not_kept() {
    let folder = folder();
    let store = open(folder.path());
    for text in ["", " \t\n", "$", " $ ", "// all\n$"] {
        use_query(&store, text);
    }
    assert_eq!(store.prefs(), defaults());
    assert!(!file(folder.path()).exists());
    // One that is wrong is kept, as a filter is.
    use_query(&store, "$.");
    assert_eq!(queries(folder.path(), &store), listed(&["$."]));
}

#[test]
fn steps_on_both_lists_are_done_again() {
    let folder = folder();
    let config = folder.path().join("config");
    let first = open_blocked(&config);
    use_filter_unstored(&first, "a");
    for change in [
        PrefsSet::QueryClear(Empty {}),
        PrefsSet::QueryUse("q".to_owned()),
        PrefsSet::QueryUse("a".to_owned()),
        PrefsSet::QueryStar(marked("a")),
    ] {
        assert!(first.set(change).is_err());
    }
    fs::remove_file(&config).expect("the file is there");

    let second = open(&config);
    use_filter(&second, "b");
    use_query(&second, "x");
    use_query(&second, "y");
    star_query(&second, "y");
    assert_eq!(first.set(PrefsSet::Wrap(true)), Ok(()));
    assert_eq!(history(&config, &first), listed(&["a", "b"]));
    assert_eq!(queries(&config, &first), listed(&["a*", "q", "y*"]));
}

/// Changes the history of the open session, or that of the user.
fn set_in(tab: &mut Tab, key: &str, value: impl Into<Value>) {
    tab.ask("prefs.set", json!({ "key": key, "value": value.into() }));
}

/// The two histories as the page gets them: the beginnings of the texts, with the stars.
fn both_in(tab: &mut Tab) -> [Vec<(String, bool)>; 2] {
    let prefs = tab.ask("prefs.get", json!({}));
    ["history", "queries"].map(|key| {
        let entries = serde_json::from_value(prefs[key].clone()).expect("entries");
        let entries: Vec<HistoryEntry> = entries;
        let beginnings = beginnings(&entries).into_iter();
        beginnings
            .map(|(text, starred)| (text.to_owned(), starred))
            .collect()
    })
}

/// The limits are for a session too, and its lists are its own.
#[test]
fn a_full_history_refuses_and_says_so() {
    let server = Place::new().start(&["--session", "s"]);
    let mut tab = server.tab();
    let filters = (0..4).map(|number| ("history", long_filter(number)));
    let queries = (0..8).map(|number| ("query", long_query(number)));
    for (list, text) in filters.chain(queries) {
        set_in(&mut tab, &format!("{list}Use"), text.as_str());
        set_in(&mut tab, &format!("{list}Star"), json!(marked(&text)));
    }
    let full = [listed(&["3*", "2*", "1*", "0*"]), {
        let numbers = (0..8).rev().map(|number| (number.to_string(), true));
        numbers.collect()
    }];
    assert_eq!(both_in(&mut tab), full);

    for (key, code, message) in [
        ("historyUse", "filter", filters::HISTORY_FULL.as_str()),
        ("queryUse", "query", queries::HISTORY_FULL.as_str()),
    ] {
        let id = tab.send("prefs.set", json!({ "key": key, "value": "a" }));
        let error = tab.answer(id);
        assert_eq!(
            (&error["code"], &error["message"]),
            (&json!(code), &json!(message))
        );
    }
    assert_eq!(both_in(&mut tab), full);
    drop(tab);
    let server = server.stop().start(&["--session", "s"]);
    assert_eq!(both_in(&mut server.tab()), full);
}

/// The clock stands still, so nothing else writes the session but its end.
#[test]
fn a_history_is_written_before_the_end() {
    let gate = Gate::new();
    let _opened = OpenAtEnd(gate.clone());
    // For the state of a new session.
    gate.open();
    let hooks = Hooks {
        clock: Some(Clock::new()),
        disk_gate: Some(gate.clone()),
        session_end_max: Some(PATIENCE),
        ..Hooks::default()
    };
    let mut server = Place::new().start_with(&["--session", "s"], hooks);
    let mut tab = server.tab();
    gate.close();
    set_in(&mut tab, "historyUse", "a == 1");
    set_in(&mut tab, "queryUse", "$.map(r => r.a)");
    assert_eq!(state(&server.place)["history"], json!([]));

    let told = std::thread::scope(|scope| {
        let end = scope.spawn(|| server.stop_running());
        // Else a failure below would wait for the end of a thread at the gate.
        let _opened = OpenAtEnd(gate.clone());
        wait_until("the writer at the gate", || gate.waiting() == 1);
        assert!(!end.is_finished(), "the end does not wait for the writer");
        gate.open();
        end.join().expect("no panic")
    });
    assert_eq!(told, Vec::<String>::new());
    let server = server.stop().start(&["--session", "s"]);
    assert_eq!(
        both_in(&mut server.tab()),
        [listed(&["a == 1"]), listed(&["$.map(r => r.a)"])]
    );
}
