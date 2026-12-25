//! Preferences, the filter history and recent files.

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use bigjson::prefs::Store;
use bigjson::protocol::{Empty, ErrorCode, HistoryEntry, Prefs, PrefsSet, Theme};
use bigjson_core::limits::MESSAGE_MAX_BYTES;
use serde_json::{Value, json};
use support::server::Place;
use support::session::state;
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
        PrefsSet::StripFolded(true),
        PrefsSet::HistoryUse("a = 0".to_owned()),
    ] {
        assert_eq!(store.set(change), Ok(()));
    }
    let expected = Prefs {
        theme: Some(Theme::Light),
        wrap: true,
        colours: false,
        depth: None,
        strip_folded: true,
        history: filters(0..1, |_| false),
        queries: Vec::new(),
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
    assert_eq!(failure.message, "This filter is too long");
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
    assert_eq!(
        failure.message,
        "The filter history is full. Remove a starred filter first."
    );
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
    let history = |tab: &mut support::tab::Tab| {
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

/// Until there is one. As a preference like the others it would lie in the settings of the
/// user for ever.
#[test]
fn a_history_of_queries_is_refused_for_now() {
    let not_yet = "This version of bigjson cannot do this yet.";
    let folder = folder();
    let store = open(folder.path());
    let entry = HistoryEntry {
        text: "$".to_owned(),
        starred: true,
    };
    for change in [
        PrefsSet::QueryUse("$.map(r => r)".to_owned()),
        PrefsSet::QueryUse(" ".to_owned()),
        PrefsSet::QueryStar(entry),
        PrefsSet::QueryClear(Empty {}),
    ] {
        let failure = store.set(change).expect_err("it is refused");
        assert_eq!(failure.code, ErrorCode::Internal);
        assert_eq!(failure.message, not_yet);
    }
    assert_eq!(store.prefs(), defaults());
    assert!(!file(folder.path()).exists());

    for args in [&[][..], &["--session", "s"]] {
        let server = Place::new().start(args);
        let mut tab = server.tab();
        let own = |place: &Place| fs::read(file(&place.folders().config)).ok();
        for (key, value) in [
            ("queryUse", json!("$.map(r => r)")),
            ("queryStar", json!({ "text": "$", "starred": true })),
            ("queryClear", json!({})),
        ] {
            let request = tab.send("prefs.set", json!({ "key": key, "value": value }));
            let error = tab.answer(request);
            assert_eq!(error["code"], "internal", "{key}: {error}");
            assert_eq!(error["message"], not_yet);
        }
        assert_eq!(tab.ask("prefs.get", json!({}))["queries"], json!([]));
        drop(tab);
        assert_eq!(own(&server.stop()), None, "{args:?}");
    }
}
