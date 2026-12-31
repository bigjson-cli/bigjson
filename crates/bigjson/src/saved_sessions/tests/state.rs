//! What a session remembers: written, read again, and not believed.

use super::*;

/// The name of a copy.
const COPY: &str = "0123456789abcdef0123456789abcdef.jsonl";

fn inside(steps: &[&str]) -> ContainerPath {
    ContainerPath(
        steps
            .iter()
            .map(|step| PathStep::Key((*step).to_owned()))
            .collect(),
    )
}

fn copy(number: usize, name: &str, origin: Origin) -> SavedFile {
    SavedFile {
        place: FilePlace::Copy(name.to_owned()),
        origin,
        ..named(number, "/")
    }
}

/// A state with every field set. `folder` is where its files are.
fn full(folder: &Path) -> State {
    let odd = folder.join("a \"b\"\n𝄞.jsonl");
    State {
        name: "quote \" and 𝄞".to_owned(),
        files: vec![
            SavedFile {
                kind: Some(FileKind::Jsonl),
                origin: Origin::Folder(folder.to_owned()),
                is_held: true,
                is_link: false,
                indexed: vec![
                    IndexedFields {
                        container: ContainerPath(Vec::new()),
                        fields: vec!["level".to_owned(), "\"a\nb\".𝄞".to_owned()],
                    },
                    IndexedFields {
                        container: inside(&["0", "orders"]),
                        fields: vec!["id".to_owned()],
                    },
                ],
                ..named(1, odd.clone())
            },
            SavedFile {
                kind: Some(FileKind::Json),
                origin: Origin::Manifest(folder.join("list\n.json")),
                ..named(2, folder.join("b.json"))
            },
            SavedFile {
                kind: Some(FileKind::Jsonl),
                ..copy(3, COPY, Origin::Pipe)
            },
            copy(4, &COPY[..32], Origin::Dropped),
        ],
        view: SessionView {
            active: Some(shown_path(&odd)),
            places: vec![
                SessionPlace {
                    container: ContainerPath(vec![
                        PathStep::Key("8421376".to_owned()),
                        PathStep::Key("items".to_owned()),
                        PathStep::Position(3),
                    ]),
                    filter: Some("a == \"\n𝄞\"".to_owned()),
                    query: Some("$.map(r =>\n\t\"𝄞\")".to_owned()),
                    anchor: Some(SessionAnchor {
                        id: RecordId("12+1".to_owned()),
                        line: 7,
                        px: -3.25,
                    }),
                    ..place_in(&odd)
                },
                place_in(&folder.join("b.json")),
            ],
            chosen: Vec::new(),
            wanted: None,
        },
        history: vec![filter("level == \"error\"", true), filter("𝄞\n", false)],
        queries: vec![filter("$.map(r =>\n  r.id)", false), filter("$", true)],
        named: vec![NamedContainer {
            file: key(1),
            container: inside(&["0", "orders"]),
            names: vec!["orders".to_owned(), "\"\n".to_owned()],
        }],
    }
}

#[test]
fn a_state_comes_back() {
    let place = Place::new();
    let many = (0..500).map(|number| named(number, format!("/data/{number}.jsonl")));
    let states = [
        State::default(),
        full(&place.root.join("outside")),
        full(&place.project()),
        with_files(many),
    ];
    for sessions in [place.of_user(), place.in_project()] {
        for (number, state) in states.iter().enumerate() {
            let name = format!("state {number}");
            let expected = State {
                name: name.clone(),
                ..state.clone()
            };
            let made = make(&sessions, &name, state.clone());
            let locked = open(&sessions, &made);
            assert!(locked.is_own());
            assert_eq!(locked.state(), expected);

            // And through `change`, with the name of a copy in the view.
            let copied = shown_path(&locked.copies().expect("a folder").join(COPY));
            let mut expected = expected;
            expected.view.active = Some(copied.clone());
            let new = expected.view.clone();
            locked.change(|state| state.view = new);
            assert_eq!(locked.write(), Ok(()));
            assert_eq!(locked.refused(), []);
            drop(locked);
            assert_eq!(open(&sessions, &made).state(), expected);
            assert_eq!(
                stored(&sessions, &made)["view"]["active"],
                json!({"copy": COPY})
            );
        }
    }
}

#[test]
fn a_state_is_written_as_in_the_plan() {
    let place = Place::new();
    let mut settings = place.settings.clone();
    settings.now = Arc::new(|| SystemTime::UNIX_EPOCH + Duration::from_millis(1_798_114_000_000));
    let sessions = place.with(Some(&place.project().join("sessions")), settings);
    let logs = place.project().join("logs");
    let made = make(
        &sessions,
        "api errors",
        State {
            files: vec![SavedFile {
                key: FileKey("9c1e5b0a77d2f413".to_owned()),
                kind: Some(FileKind::Jsonl),
                origin: Origin::Folder(logs.clone()),
                is_held: true,
                is_link: false,
                indexed: vec![IndexedFields {
                    container: ContainerPath(Vec::new()),
                    fields: vec!["level".to_owned(), "ts".to_owned()],
                }],
                ..named(1, logs.join("events.jsonl"))
            }],
            view: SessionView {
                active: Some(shown_path(&logs.join("events.jsonl"))),
                places: Vec::new(),
                chosen: Vec::new(),
                wanted: None,
            },
            history: vec![filter("level == \"error\"", true)],
            ..State::default()
        },
    );
    let text = fs::read_to_string(state_file(&sessions, &made)).expect("the state");
    let line = r#"{"format":1,"name":"api errors","usedAt":1798114000000,"files":[{"key":"9c1e5b0a77d2f413","path":"./logs/events.jsonl","kind":"jsonl","origin":{"from":"folder","path":"./logs"},"held":true,"indexed":[{"container":[],"fields":["level","ts"]}]}],"view":{"active":"./logs/events.jsonl","places":[]},"history":[{"text":"level == \"error\"","starred":true}]}"#;
    let mut lines = text.split_inclusive('\n');
    assert_eq!(lines.next(), Some(&*format!("{line}\n")));
    // As it is written down under "Seals have a purpose".
    let seal = place.folders().seal().expect("the secret");
    let seal = seal.within("session", &made.0).within("state", "");
    let digits: String = seal
        .of(line.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(lines.next(), Some(&*format!("{{\"seal\":\"{digits}\"}}\n")));
    assert_eq!(lines.next(), None);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let bits = |path: &Path| {
            let facts = fs::metadata(path).expect("it is there");
            facts.permissions().mode() & 0o777
        };
        assert_eq!(bits(&state_file(&sessions, &made)), 0o600);
        assert_eq!(bits(&sessions.folder().join(&made.0)), 0o700);
        assert_eq!(bits(sessions.folder()), 0o700);
    }
}

#[test]
fn a_session_keeps_its_queries() {
    let place = Place::new();
    let sessions = place.of_user();
    let queries = vec![
        filter("$.map(r => ({id: r.id}))", false),
        filter("$.filter(ok)\n .map(r => r.id)", true),
        filter("$.flatMap(r => r.items)", false),
    ];
    let file = Path::new("/data/a.json");
    let places = vec![
        SessionPlace {
            query: Some(queries[0].text.clone()),
            ..place_in(file)
        },
        SessionPlace {
            container: inside(&["0", "orders"]),
            ..place_in(file)
        },
    ];
    let state = State {
        name: "a".to_owned(),
        queries: queries.clone(),
        view: SessionView {
            active: None,
            places,
            chosen: Vec::new(),
            wanted: None,
        },
        ..with_files([named(1, file)])
    };
    let made = make(&sessions, "a", state.clone());
    assert_eq!(open(&sessions, &made).state(), state);
    let text = stored(&sessions, &made);
    assert_eq!(
        text["queries"],
        serde_json::to_value(&queries).expect("JSON")
    );
    assert_eq!(text["view"]["places"][0]["query"], queries[0].text);
    assert!(text["view"]["places"][1].get("query").is_none());

    // They go with a copy of the session, and a change is written.
    let copy = sessions.duplicate(&made, "b").expect("a session");
    let locked = open(&sessions, &copy);
    assert_eq!(locked.state().queries, queries);
    locked.change(|state| state.queries.truncate(1));
    assert_eq!(locked.write(), Ok(()));
    drop(locked);
    assert_eq!(open(&sessions, &copy).state().queries, queries[..1]);
}

/// A file of the version before, byte for byte.
#[test]
fn a_state_of_phase_2x_is_read() {
    let place = Place::new();
    let sessions = place.in_project();
    let made = id("a-12345678");
    let line = r#"{"format":1,"name":"a","usedAt":1798114000000,"files":[{"key":"9c1e5b0a77d2f413","path":"/data/a.jsonl","origin":{"from":"named"}}],"view":{"active":"/data/a.jsonl","places":[{"file":"/data/a.jsonl","container":[],"filter":"a == 1","anchor":{"id":"0","line":1,"px":2.5},"fraction":0.25}]},"history":[{"text":"a == 1","starred":true}]}"#;
    let sealed = |line: &str| {
        let seal = place.folders().seal().expect("the secret");
        let seal = seal.within("session", &made.0).within("state", "");
        let digits: String = seal
            .of(line.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        format!("{line}\n{{\"seal\":\"{digits}\"}}\n")
    };
    write(&state_file(&sessions, &made), sealed(line));

    let locked = open(&sessions, &made);
    assert!(locked.is_own());
    let state = locked.state();
    assert_eq!(state.history, [filter("a == 1", true)]);
    assert_eq!(state.queries, []);
    assert_eq!(state.view.places[0].query, None);
    // That it was opened is written.
    assert_eq!(locked.write(), Ok(()));
    drop(locked);
    let written = fs::read_to_string(state_file(&sessions, &made)).expect("the state");
    let used_at = stored(&sessions, &made)["usedAt"].to_string();
    assert_ne!(used_at, "1798114000000");
    assert_eq!(written, sealed(&line.replace("1798114000000", &used_at)));
}

#[test]
fn paths_in_a_project_are_relative() {
    let place = Place::new();
    let files = [
        place.file("project/a.jsonl"),
        place.file("project/a/b/c.jsonl"),
        // Its name starts like that of the project.
        place.file("project-2/d.jsonl"),
    ];
    let mut state = with_files((1..).zip(&files).map(|(number, file)| named(number, file)));
    state.files[0].origin = Origin::Folder(place.project());
    state.view.active = Some(shown_path(&files[1]));
    let made = {
        let sessions = place.in_project();
        let made = make(&sessions, "a", state.clone());
        let stored = stored(&sessions, &made);
        let paths = [0, 1, 2].map(|at| stored["files"][at]["path"].clone());
        assert_eq!(paths[..2], [json!("./a.jsonl"), json!("./a/b/c.jsonl")]);
        assert_eq!(paths[2], files[2].to_str().expect("text"));
        assert_eq!(stored["files"][0]["origin"]["path"], ".");
        assert_eq!(stored["view"]["active"], "./a/b/c.jsonl");
        made
    };

    let moved = place.root.join("moved");
    fs::rename(place.project(), &moved).expect("it can be moved");
    let sessions = place.at(&moved.join("sessions"));
    let locked = open(&sessions, &made);
    assert!(locked.is_own());
    let state = locked.state();
    let places: Vec<_> = state.files.iter().map(|file| file.place.clone()).collect();
    let paths = [
        moved.join("a.jsonl"),
        moved.join("a/b/c.jsonl"),
        files[2].clone(),
    ];
    assert_eq!(places, paths.map(FilePlace::Path));
    assert_eq!(state.files[0].origin, Origin::Folder(moved.clone()));
    assert_eq!(
        state.view.active,
        Some(shown_path(&moved.join("a/b/c.jsonl")))
    );
}

#[test]
fn paths_in_the_users_folder_are_absolute() {
    let place = Place::new();
    // Also below the folder around that of the sessions.
    let file = place.file("data/a.jsonl");
    let sessions = place.of_user();
    let made = make(&sessions, "a", with_files([named(1, &file)]));
    assert_eq!(
        stored(&sessions, &made)["files"][0]["path"],
        file.to_str().expect("text")
    );
}

fn one_file(file: Value) -> Value {
    let mut state = small("a");
    state["files"] = json!([file]);
    state
}

/// Puts a state that somebody wrote into a session, and opens it.
fn opened(place: &Place, text: impl AsRef<[u8]>) -> Result<State, Failure> {
    let sessions = place.in_project();
    let folder = sessions.folder().join("a-12345678");
    write(&folder.join(STATE_FILE), text);
    sessions
        .open(&id("a-12345678"))
        .map(|locked| locked.state())
}

#[track_caller]
fn assert_damaged(place: &Place, text: impl AsRef<[u8]>) -> String {
    let text = text.as_ref();
    let failure = opened(place, text).expect_err("it is damaged");
    assert_eq!(failure.code(), ErrorCode::SessionDamaged);
    let sessions = place.in_project();
    let list = sessions.list().expect("a list");
    assert_eq!(list[0].info.state, SessionState::Damaged);
    assert_eq!(list[0].info.name, "a-12345678");
    let made = id("a-12345678");
    let damaged = Some(ErrorCode::SessionDamaged);
    assert_eq!(code(sessions.rename(&made, "b")), damaged);
    assert_eq!(code(sessions.duplicate(&made, "b")), damaged);
    let left = fs::read(state_file(&sessions, &made)).expect("it is there");
    assert!(left == text, "the file is as before");
    failure.message().to_owned()
}

#[test]
fn a_relative_path_cannot_climb() {
    let place = Place::new();
    let paths = [
        "./../x",
        "./a/../../x",
        "./",
        ".",
        "..",
        "./a/./b",
        "./a//b",
        "./a/",
        "a",
        "",
    ];
    for path in paths {
        let entry = json!({"key": key(1).0, "path": path, "origin": {"from": "named"}});
        let message = assert_damaged(&place, format!("{}\n", one_file(entry)));
        let begins = sessions::cannot_be_read("a", &Text::data(""));
        assert!(message.starts_with(begins.as_str()), "{message}");
        // The same where nothing is opened from it.
        let mut state = small("a");
        state["view"]["active"] = json!(path);
        assert_damaged(&place, state.to_string());
    }
    let good = json!({"key": key(1).0, "path": "./a/..b", "origin": {"from": "named"}});
    let state = opened(&place, one_file(good).to_string()).expect("it is sound");
    let path = place.project().join("a").join("..b");
    assert_eq!(state.files[0].place, FilePlace::Path(path));
}

#[test]
fn other_line_ends_change_no_seal() {
    let place = Place::new();
    let sessions = place.in_project();
    let made = make(&sessions, "a", State::default());
    let file = state_file(&sessions, &made);
    let text = fs::read_to_string(&file).expect("the state");
    fs::write(&file, text.replace('\n', "\r\n")).expect("written");
    assert!(open(&sessions, &made).is_own());
}

/// Why a file waits for a word of the user is told by nobody else.
#[test]
fn the_reason_of_somebody_else_does_not_count() {
    let place = Place::new();
    let sessions = place.in_project();
    let made = id("a-12345678");
    let mut state = small("a");
    state["files"] = json!([
        {"key": key(1).0, "path": "/outside/b.jsonl", "origin": {"from": "named"}, "held": true,
         "link": true},
        {"key": key(2).0, "path": "./a.jsonl", "origin": {"from": "named"}, "link": true},
    ]);
    let links = |locked: &Locked| -> Vec<bool> {
        let state = locked.state();
        state.files.iter().map(|file| file.is_link).collect()
    };
    write_state(&sessions.folder().join(&made.0), &state);
    let locked = open(&sessions, &made);
    assert_eq!(
        (held(&locked.state()), links(&locked)),
        (vec![true, false], vec![false; 2])
    );
    // In a state of the user's own it does, for a path in the project. A bigjson that does
    // not know the field yet keeps it, and gives the state of somebody else its seal.
    let project = place.project();
    let paths = [
        place.root.join("outside/b.jsonl"),
        project.join("a.jsonl"),
        project.join("../outside/b.jsonl"),
    ];
    locked.change(|state| {
        state.files = (1..)
            .zip(&paths)
            .map(|(number, path)| SavedFile {
                is_held: true,
                is_link: true,
                ..named(number, path)
            })
            .collect();
    });
    assert_eq!(locked.write(), Ok(()));
    drop(locked);
    let locked = open(&sessions, &made);
    assert!(locked.is_own());
    assert_eq!(held(&locked.state()), [true; 3]);
    assert_eq!(links(&locked), [false, true, false]);
}

fn held(state: &State) -> Vec<bool> {
    state.files.iter().map(|file| file.is_held).collect()
}

#[test]
fn a_state_of_somebody_else_holds_files() {
    let place = Place::new();
    let files = [place.file("project/a.jsonl"), place.file("outside/b.jsonl")];
    let state = with_files((1..).zip(&files).map(|(number, file)| named(number, file)));

    // Each changes the sessions of a project, and says which one to open.
    type Forge = fn(&Place, &SavedSessions, &SessionId) -> SessionId;
    let forgeries: [(&str, Forge); 6] = [
        ("another secret", |place, _, made| {
            fs::write(place.root.join("data/key"), [9; 32]).expect("another secret");
            made.clone()
        }),
        ("no second line", |_, sessions, made| {
            let file = state_file(sessions, made);
            let text = fs::read_to_string(&file).expect("the state");
            fs::write(&file, text.lines().next().expect("a line")).expect("written");
            made.clone()
        }),
        ("a second line that is no seal", |_, sessions, made| {
            let file = state_file(sessions, made);
            let text = fs::read_to_string(&file).expect("the state");
            let line = text.lines().next().expect("a line");
            fs::write(&file, format!("{line}\n{{\"seal\":\"é\"}}\n")).expect("written");
            made.clone()
        }),
        ("one byte", |_, sessions, made| {
            let file = state_file(sessions, made);
            let text = fs::read_to_string(&file).expect("the state");
            let changed = text.replacen("\"name\":\"a\"", "\"name\":\"b\"", 1);
            assert_ne!(changed, text);
            fs::write(&file, changed).expect("written");
            made.clone()
        }),
        ("another session", |_, sessions, made| {
            let other = make(sessions, "other", State::default());
            fs::copy(state_file(sessions, made), state_file(sessions, &other)).expect("copied");
            other
        }),
        ("another folder", |_, sessions, made| {
            let other = id("other-12345678");
            let folder = sessions.folder();
            fs::rename(folder.join(&made.0), folder.join(&other.0)).expect("renamed");
            other
        }),
    ];
    for (what, forge) in forgeries {
        fs::remove_dir_all(place.project().join("sessions")).ok();
        let sessions = place.in_project();
        let made = make(&sessions, "a", state.clone());
        {
            let locked = open(&sessions, &made);
            assert!(locked.is_own(), "{what}");
            assert_eq!(held(&locked.state()), [false, false], "{what}");
        }
        let forged = forge(&place, &sessions, &made);
        let locked = open(&sessions, &forged);
        assert!(!locked.is_own(), "{what}");
        assert_eq!(held(&locked.state()), [false, true], "{what}");
    }
}

#[test]
fn without_a_project_all_files_are_held() {
    let place = Place::new();
    let near = |folder: &Path| {
        let sessions = folder.parent().expect("a folder around it");
        let mut state = small("a");
        state["files"] = json!([
            {"key": key(1).0, "path": "./a.jsonl", "origin": {"from": "named"}},
            {"key": key(2).0, "path": shown_path(&sessions.join("b.jsonl")), "origin": {"from": "named"}},
            {"key": key(3).0, "copy": COPY, "origin": {"from": "dropped"}},
        ]);
        state
    };
    let made = id("a-12345678");
    let home = place.root.join("home");
    for (given, all) in [
        (None, true),
        // The same folder, named.
        (Some(place.root.join("data/sessions")), true),
        (Some(home.join("sessions")), true),
        // The home folder lies in the folder around it.
        (Some(place.root.join("sessions")), true),
        (Some(place.project().join("sessions")), false),
        (Some(home.join("project/sessions")), false),
        // The secret lies below the folder around it, or it lies in the data folder.
        (Some(place.root.join("data/more/sessions")), true),
    ] {
        let sessions = place.with(given.as_deref(), place.settings.clone());
        write_state(&sessions.folder().join(&made.0), &near(sessions.folder()));
        let state = open(&sessions, &made).state();
        assert_eq!(held(&state), [all; 3], "{given:?}");
    }
    // A test cannot put a folder at the root of a drive.
    let root = place.root.ancestors().last().expect("a root");
    let around = |folder: &Path| {
        let place = project::Place::new(folder.to_owned(), true, &place.folders(), None);
        place.project().map(Path::to_path_buf)
    };
    assert_eq!(around(&root.join("sessions")), None);
    assert_eq!(around(root), None);
    let below = root.join("work");
    assert_eq!(around(&below.join("sessions")), Some(below));
    let data = place.root.join("a/b/data");
    let folders = Folders::under(&data, &place.root);
    let project = |folder: &str| {
        let folder = place.root.join(folder);
        let place = project::Place::new(folder, true, &folders, None);
        place.project().is_some()
    };
    assert!(!project("a/sessions"));
    assert!(!project("a/b/sessions"));
    assert!(!project("a/b/data/c/sessions"));
    assert!(project("a/c/sessions"));
}

#[cfg(unix)]
#[test]
fn a_link_counts_by_its_end() {
    use std::os::unix::fs::symlink;

    let mut place = Place::new();
    let project = place.project();
    place.file("project/logs/a.jsonl");
    let outside = place.file("outside/b.jsonl");
    symlink("../outside", project.join("way-out")).expect("a link");
    symlink("two", project.join("one")).expect("a link");
    symlink("one", project.join("two")).expect("a link");
    symlink("a.jsonl", project.join("logs/near")).expect("a link");
    symlink(project.join("logs"), project.join("folder")).expect("a link");
    let mut ends = vec![
        // The end, and whether the file is held.
        ("logs/a.jsonl".into(), false),
        ("./logs/../logs/near".into(), false),
        (project.join("folder/near"), false),
        ("none.jsonl".into(), false),
        (outside.clone(), true),
        ("way-out/b.jsonl".into(), true),
        ("logs/../../project/logs/a.jsonl".into(), true),
        ("//server/x".into(), true),
        ("one".into(), true),
    ];
    for (number, (end, _)) in ends.iter().enumerate() {
        symlink(end, project.join(format!("link-{number}"))).expect("a link");
    }
    let mut entries: Vec<_> = (0..ends.len())
        .map(|number| format!("./link-{number}"))
        .collect();
    // Paths that lead through a link, or are written in another way.
    for (path, is_held) in [
        ("./folder/a.jsonl".to_owned(), false),
        ("./way-out/b.jsonl".to_owned(), true),
        (format!("{}/logs/a.jsonl", project.display()), false),
        (format!("{}/../outside/b.jsonl", project.display()), true),
        (format!("{}-2/a.jsonl", project.display()), true),
        ("//server/x".to_owned(), true),
        (r"\\server\x".to_owned(), true),
        (r"C:\logs\a.jsonl".to_owned(), true),
    ] {
        entries.push(path);
        ends.push((PathBuf::new(), is_held));
    }
    let files: Vec<_> = (1..)
        .zip(&entries)
        .map(|(number, path)| json!({"key": key(number).0, "path": path, "origin": {"from": "named"}}))
        .collect();
    let mut state = small("a");
    state["files"] = files.into();

    let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
    let questions = Arc::clone(&asked);
    let real = Arc::clone(&place.settings.read_link);
    place.settings.read_link = Arc::new(move |path| {
        questions.lock().expect("no panic").push(path.to_owned());
        real(path)
    });
    let sessions = place.in_project();
    write_state(&sessions.folder().join("a-12345678"), &state);
    let state = open(&sessions, &id("a-12345678")).state();
    let expected: Vec<_> = ends.iter().map(|(_, is_held)| *is_held).collect();
    for ((path, held), expected) in entries.iter().zip(held(&state)).zip(expected) {
        assert_eq!(held, expected, "{path}");
    }
    let asked = asked.lock().expect("no panic");
    assert!(!asked.is_empty());
    for path in asked.iter() {
        assert!(path.starts_with(&project), "{path:?}");
        let climbs = path.components().any(|part| part.as_os_str() == "..");
        assert!(!climbs, "{path:?}");
        assert!(
            !path.starts_with(project.join("way-out/b.jsonl")),
            "{path:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_copy_that_is_a_link_is_held() {
    let place = Place::new();
    let secret = place.file("outside/secret");
    for sessions in [place.of_user(), place.in_project()] {
        let made = make(&sessions, "a", with_files([copy(1, COPY, Origin::Pipe)]));
        let copies = open(&sessions, &made).copies().expect("a folder");
        fs::write(copies.join(COPY), "[1]").expect("a copy");
        assert_eq!(held(&open(&sessions, &made).state()), [false]);
        fs::remove_file(copies.join(COPY)).expect("it was there");
        std::os::unix::fs::symlink(&secret, copies.join(COPY)).expect("a link");
        let locked = open(&sessions, &made);
        assert!(locked.is_own());
        assert_eq!(held(&locked.state()), [true]);
    }
}

#[test]
fn a_copy_is_only_a_name() {
    let place = Place::new();
    let made = id("a-12345678");
    let victim = place.file("project/sessions/a-12345678/x");
    let long = format!("{}.{}", &COPY[..32], "a".repeat(17));
    for name in [
        "../x",
        "/x",
        "a/b",
        "notes.txt",
        "",
        "0123456789ABCDEF0123456789abcdef",
        &format!("{}.name", &COPY[..32]),
        &format!("{}.lock", &COPY[..32]),
        &format!("{}.", &COPY[..32]),
        &format!("{}.a.b", &COPY[..32]),
        &long,
    ] {
        let entry = json!({"key": key(1).0, "copy": name, "origin": {"from": "dropped"}});
        assert_damaged(&place, one_file(entry).to_string());
        let mut state = small("a");
        state["view"]["active"] = json!({"copy": name});
        assert_damaged(&place, state.to_string());
        assert!(victim.exists());
    }
    for entry in [
        json!({"path": "./x", "origin": {"from": "pipe"}}),
        json!({"path": "./x", "origin": {"from": "dropped"}}),
        json!({"copy": COPY, "origin": {"from": "pipe", "path": "./x"}}),
        json!({"copy": COPY, "path": "./x", "origin": {"from": "pipe"}}),
        json!({"origin": {"from": "pipe"}}),
        json!({"path": "./x", "origin": {"from": "folder"}}),
        json!({"path": "./x", "origin": {"from": "elsewhere"}}),
    ] {
        let mut entry = entry;
        entry["key"] = json!(key(1).0);
        assert_damaged(&place, one_file(entry).to_string());
    }
    // A sound one is taken out: the store deletes nothing by itself.
    let entry = json!({"key": key(1).0, "copy": COPY, "origin": {"from": "pipe"}});
    write_state(
        &place.project().join("sessions").join(&made.0),
        &one_file(entry),
    );
    let before = everything(&place.root.join("outside"));
    let sessions = place.in_project();
    let locked = open(&sessions, &made);
    let copied = locked.copies().expect("a folder").join(COPY);
    fs::write(&copied, "1").expect("a copy");
    locked.change(|state| state.files.clear());
    assert_eq!(locked.write(), Ok(()));
    assert!(copied.exists() && victim.exists());
    assert_eq!(everything(&place.root.join("outside")), before);
}

#[cfg(unix)]
#[test]
fn a_path_that_is_not_utf8_is_not_remembered() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let place = Place::new();
    let sessions = place.of_user();
    let first = with_files([named(1, "/data/a.jsonl")]);
    let made = make(&sessions, "a", first);
    let locked = open(&sessions, &made);
    let before = locked.state();
    let odd = Path::new("/data").join(OsStr::from_bytes(b"b\xff.jsonl"));
    locked.change(|state| state.files.push(named(2, odd.clone())));
    assert_eq!(locked.state(), before);
    let refused = locked.refused();
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].code(), ErrorCode::WriteFailed);
    let path = "/data/b\u{fffd}.jsonl";
    let not_kept = sessions::not_remembered(path, &sessions::PATH_NOT_UTF8);
    assert_eq!(refused[0].message(), not_kept.as_str());
    // It is told once.
    assert_eq!(locked.refused(), []);
    drop(locked);
    assert_eq!(open(&sessions, &made).state(), before);

    // The file stays when only the folder that it came from has such a name.
    let locked = open(&sessions, &made);
    locked.change(|state| state.files[0].origin = Origin::Manifest(odd));
    assert_eq!(locked.state(), before);
    assert_eq!(locked.refused(), []);

    let place = Place::new();
    let sessions = place.of_user();
    let odd = Path::new("/data").join(OsStr::from_bytes(b"b\xff.jsonl"));
    let locked = sessions
        .create("a", with_files([named(1, odd)]))
        .expect("the session is made");
    assert_eq!((locked.state().files.len(), locked.refused().len()), (0, 1));
}

#[test]
fn a_full_state_drops_the_oldest() {
    let mut place = Place::new();
    place.settings.state_max = 10_000;
    let sessions = place.of_user();
    let made = make(&sessions, "a", with_files([named(1, "/data/a.jsonl")]));
    let locked = open(&sessions, &made);
    let on_disk = || {
        fs::metadata(state_file(&sessions, &made))
            .expect("the state")
            .len()
    };

    // Newest first. Every third one has a star.
    let texts = |count: usize| {
        (0..count).map(|number| {
            let text = format!("{number:03}{}", "x".repeat(400));
            filter(text, number % 3 == 0)
        })
    };
    let places = |count: u64| {
        (0..count).map(|number| SessionPlace {
            container: ContainerPath(vec![PathStep::Position(number)]),
            filter: Some("y".repeat(100)),
            ..place_in(Path::new("/data/a.jsonl"))
        })
    };
    locked.change(|state| {
        state.history = texts(30).collect();
        state.view.places = places(5).collect();
    });
    assert_eq!(locked.write(), Ok(()));
    assert_eq!(locked.refused(), []);
    assert!((9_500..=10_000).contains(&on_disk()), "{}", on_disk());
    let state = locked.state();
    assert_eq!(state.view.places.len(), 5);
    assert_eq!((state.files.len(), state.history.len() < 30), (1, true));
    // All with a star, and the others from the newest on without a gap.
    let (starred, others): (Vec<_>, Vec<_>) = state.history.iter().partition(|entry| entry.starred);
    assert_eq!(starred.len(), 10);
    assert!(!others.is_empty());
    let expected: Vec<_> = texts(30).filter(|entry| !entry.starred).collect();
    assert!(
        others
            .iter()
            .zip(&expected)
            .all(|(one, other)| **one == *other)
    );

    // No filter without a star is left to drop: the oldest places go.
    locked.change(|state| {
        state.history = texts(66).filter(|entry| entry.starred).collect();
        state.view.places = places(5).collect();
    });
    assert_eq!(locked.write(), Ok(()));
    let state = locked.state();
    assert_eq!(state.history.len(), 22);
    assert!((1..5).contains(&state.view.places.len()));
    let expected: Vec<_> = places(5).take(state.view.places.len()).collect();
    assert_eq!(state.view.places, expected);
    assert_eq!(locked.refused(), []);

    // A file that does not fit then.
    let long = format!("/data/{}", "z".repeat(3_000));
    locked.change(|state| state.files.push(named(2, &long)));
    assert_eq!(locked.write(), Ok(()));
    let refused = locked.refused();
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].code(), ErrorCode::TooLarge);
    assert!(
        refused[0].message().contains(&long),
        "{}",
        refused[0].message()
    );
    let state = locked.state();
    assert_eq!((state.files.len(), state.history.len()), (1, 22));
    assert!(on_disk() <= 10_000);
    drop(locked);
    assert_eq!(open(&sessions, &made).state(), state);

    // Filters with a star alone: nothing can be dropped, and nothing is written.
    let before = fs::read(state_file(&sessions, &made)).expect("the state");
    let locked = open(&sessions, &made);
    locked.change(|state| {
        state.history = vec![filter("s".repeat(20_000), true)];
        state.view.places = places(1).collect();
    });
    let full = locked.state();
    assert_eq!((full.files.len(), full.view.places.is_empty()), (1, false));
    assert_eq!(
        code(locked.write().map_err(Failure::from)),
        Some(ErrorCode::WriteFailed)
    );
    // Nothing is lost in memory either: the user can take the star away.
    assert_eq!(locked.state(), full);
    assert_eq!(locked.refused(), []);
    drop(locked);
    assert_eq!(fs::read(state_file(&sessions, &made)).ok(), Some(before));
}

/// Filters and queries without a star go in one step, then places, and files never as
/// long as something else is left.
#[test]
fn queries_go_before_files_when_the_state_is_full() {
    let mut place = Place::new();
    place.settings.state_max = 10_000;
    let sessions = place.of_user();
    let files = [named(1, "/data/a.jsonl"), named(2, "/data/b.jsonl")];
    let made = make(&sessions, "a", with_files(files.clone()));
    let locked = open(&sessions, &made);
    // Newest first. Every third one has a star.
    let texts = |mark: &'static str, count: usize| {
        (0..count).map(move |number| {
            let text = format!("{mark}{number:03}{}", "x".repeat(400));
            filter(text, number % 3 == 0)
        })
    };
    let starred = |mark, count| texts(mark, count).filter(|entry| entry.starred);
    let places = |count: u64| {
        (0..count).map(|number| SessionPlace {
            container: ContainerPath(vec![PathStep::Position(number)]),
            query: Some("$".repeat(100)),
            ..place_in(Path::new("/data/a.jsonl"))
        })
    };

    // The filters go first: a query is longer to write again.
    locked.change(|state| {
        state.history = texts("f", 6).collect();
        state.queries = texts("q", 30).collect();
        state.view.places = places(5).collect();
    });
    assert_eq!(locked.write(), Ok(()));
    assert_eq!(locked.refused(), []);
    let state = locked.state();
    assert_eq!(state.history, starred("f", 6).collect::<Vec<_>>());
    let (with_star, others): (Vec<_>, Vec<_>) = state
        .queries
        .iter()
        .cloned()
        .partition(|entry| entry.starred);
    assert_eq!(with_star, starred("q", 30).collect::<Vec<_>>());
    let without_star = texts("q", 30).filter(|entry| !entry.starred);
    assert!((1..20).contains(&others.len()), "{}", others.len());
    assert_eq!(others, without_star.take(others.len()).collect::<Vec<_>>());
    assert_eq!(state.view.places, places(5).collect::<Vec<_>>());
    assert_eq!(state.files, files);

    // Without one that may go, the oldest places follow.
    locked.change(|state| {
        state.history = starred("f", 9).collect();
        state.queries = starred("q", 57).collect();
        state.view.places = places(5).collect();
    });
    assert_eq!(locked.write(), Ok(()));
    assert_eq!(locked.refused(), []);
    let state = locked.state();
    assert_eq!((state.history.len(), state.queries.len()), (3, 19));
    let left = state.view.places.len();
    assert!((1..5).contains(&left), "{left}");
    assert_eq!(state.view.places, places(5).take(left).collect::<Vec<_>>());
    assert_eq!(state.files, files);
    drop(locked);
    let locked = open(&sessions, &made);
    assert_eq!(locked.state(), state);

    // Queries with a star alone: nothing is written, and nothing is lost in memory.
    locked.change(|state| state.queries = vec![filter("s".repeat(20_000), true)]);
    let full = locked.state();
    let failure = Failure::from(locked.write().expect_err("it has no room"));
    assert_eq!(failure.code(), ErrorCode::WriteFailed);
    assert_eq!(
        failure.message(),
        sessions::not_saved(&sessions::STARS_TOO_LARGE).as_str()
    );
    assert_eq!(locked.state(), full);
}

/// A name that leaves no room for a file is refused, and changes nothing.
#[test]
fn a_new_name_costs_no_file() {
    let mut place = Place::new();
    let files = |count| (1..=count).map(|number| named(number, format!("/data/{number}")));
    let made = {
        let sessions = place.of_user();
        let made = make(&sessions, "a", with_files(files(5)));
        let bytes = fs::metadata(state_file(&sessions, &made)).expect("the state");
        // Room for some letters more, but not for 60.
        place.settings.state_max = bytes.len() + 10;
        made
    };
    let sessions = place.of_user();
    let long = "n".repeat(60);
    let before = everything(sessions.folder());
    let too_large = Some(ErrorCode::TooLarge);
    assert_eq!(code(sessions.duplicate(&made, &long)), too_large);
    assert_eq!(code(sessions.rename(&made, &long)), too_large);
    assert_eq!(everything(sessions.folder()), before);
    let locked = open(&sessions, &made);
    let state = locked.state();
    assert_eq!(code(sessions.rename(&made, &long)), too_large);
    assert_eq!(code(sessions.duplicate(&made, &long)), too_large);
    assert_eq!(locked.state(), state);
    assert_eq!(sessions.rename(&made, "bc"), Ok(()));
    assert_eq!((locked.state().files.len(), locked.refused()), (5, vec![]));
}

/// What a file has left behind in the state goes with it.
#[test]
fn a_refused_file_leaves_no_names() {
    let mut place = Place::new();
    place.settings.state_max = 600;
    let sessions = place.of_user();
    let locked = sessions.create("a", State::default()).expect("a session");
    locked.change(|state| {
        state.files = vec![
            named(1, "/data/a"),
            named(2, format!("/{}", "b".repeat(500))),
        ];
        for file in &mut state.files {
            file.indexed = vec![IndexedFields {
                container: inside(&["0"]),
                fields: vec!["a".to_owned()],
            }];
        }
        state.named = [1, 2]
            .map(|number| NamedContainer {
                file: key(number),
                container: inside(&["0"]),
                names: vec!["a".to_owned()],
            })
            .into();
    });
    assert_eq!(locked.write(), Ok(()));
    assert_eq!(locked.refused().len(), 1);
    let state = locked.state();
    assert_eq!((state.files.len(), state.named.len()), (1, 1));
    assert_eq!(state.named[0].file, key(1));
}

/// The whole state is not written out for each file.
#[test]
fn many_files_are_dropped_together() {
    let place = Place::new();
    let sessions = place.of_user();
    let files = (0..500).map(|number| named(number, format!("/data/{number:03}")));
    let content = Content::new(
        State {
            name: "a".to_owned(),
            ..with_files(files)
        },
        0,
    );
    let copies = place.root.join("copies");
    let context = sessions.context(&copies);
    let all = content
        .fitted(context, u64::MAX)
        .expect("it fits")
        .line
        .len();
    let fitted = content.fitted(context, all as u64 / 2).expect("some fit");
    let left = fitted.content.state.files.len();
    assert_eq!(left + fitted.refused.len(), 500);
    assert!((240..=250).contains(&left), "{left}");
    assert_eq!(fitted.content.state.files[left - 1].key, key(left - 1));
    assert!(fitted.rounds <= 3, "{} rounds", fitted.rounds);
}

/// The names of a container go with its place, before any file does.
#[test]
fn a_dropped_place_leaves_no_names() {
    let mut place = Place::new();
    place.settings.state_max = 1_500;
    let sessions = place.of_user();
    let locked = sessions
        .create("a", with_files([named(1, "/data/a")]))
        .expect("a session");
    let container = |number: usize| inside(&["0", &format!("{number}{}", "c".repeat(100))]);
    locked.change(|state| {
        let names = |number| NamedContainer {
            file: key(1),
            container: container(number),
            names: vec!["n".repeat(100)],
        };
        state.named = (0..10).map(names).collect();
        state.view.places = (0..9)
            .map(|number| SessionPlace {
                container: container(number),
                ..place_in(Path::new("/data/a"))
            })
            .collect();
        state.files[0].indexed = vec![IndexedFields {
            container: container(9),
            fields: vec!["a".to_owned()],
        }];
    });
    assert_eq!(locked.write(), Ok(()));
    assert_eq!(locked.refused(), []);
    let state = locked.state();
    assert_eq!(state.files.len(), 1);
    let left = state.view.places.len();
    assert!(left < 9, "{left}");
    let named: Vec<_> = state
        .named
        .iter()
        .map(|named| named.container.clone())
        .collect();
    let expected: Vec<_> = (0..left).chain([9]).map(container).collect();
    assert_eq!(named, expected);
}

#[test]
fn too_many_values_are_the_reason() {
    let place = Place::new();
    let sessions = place.of_user();
    let mut long = named(2, "/data/long");
    let steps = vec![PathStep::Position(0); content::VALUES_MAX];
    long.indexed = vec![IndexedFields {
        container: ContainerPath(steps),
        fields: vec!["a".to_owned()],
    }];
    let state = with_files([named(1, "/data/a"), long]);
    let locked = sessions.create("a", state).expect("a session");
    let refused = locked.refused();
    assert_eq!(refused.len(), 1);
    let message = &refused[0].message();
    assert!(message.ends_with("500,000 values"), "{message}");
    assert_eq!(locked.state().files.len(), 1);
}

/// Of a state that names more things than any of bigjson, nothing is taken apart, and
/// what this version does not know stays one piece of text.
#[test]
fn a_large_state_of_somebody_else_costs_little() {
    let place = Place::new();
    let sessions = place.in_project();
    let made = id("a-12345678");
    let with_later = |later: &str| {
        let state = small("a").to_string();
        let state = state.strip_suffix('}').expect("an object");
        let text = format!("{state},\"later\":{later}}}\n");
        write(&state_file(&sessions, &made), text);
    };
    let list = |entry: &str, count: usize| format!("[{}0]", format!("{entry},").repeat(count));

    let later = list(r#"{"":0}"#, content::VALUES_MAX / 2 - 100);
    with_later(&later);
    let locked = open(&sessions, &made);
    let content = locked.inner.content();
    assert_eq!(content.unknown_bytes(), "later".len() + later.len());
    drop(locked);
    // Also in what is written.
    assert!(open(&sessions, &made).is_own());

    for later in [
        list(r#"{"":0}"#, content::VALUES_MAX / 2),
        list("[]", content::VALUES_MAX / 2),
        list("0", content::VALUES_MAX),
        // The sign in a text is none.
        format!("[{}\",\"]", "0,".repeat(content::VALUES_MAX)),
    ] {
        with_later(&later);
        let failure = sessions.open(&made).err().expect("it is damaged");
        assert_eq!(failure.code(), ErrorCode::SessionDamaged);
        assert!(
            failure.message().contains("values"),
            "{}",
            failure.message()
        );
    }
    with_later(&format!("\"{}\"", r#",[{\","#.repeat(content::VALUES_MAX)));
    assert_eq!(code(sessions.open(&made)), None);

    // What stands behind the first line is read only as far as a seal is long.
    let state = small("a");
    let sealed = fs::read_to_string(state_file(&sessions, &made)).expect("the state");
    let seal = sealed.lines().nth(1).expect("a seal");
    let text = format!("{state}\n{seal}{}\n", " ".repeat(200));
    assert_eq!(content::split(text.as_bytes()).1, None);
    let text = format!("{state}\n{seal}\r\n");
    assert!(content::split(text.as_bytes()).1.is_some());
}

/// The key of a file is the name of a folder.
#[test]
fn the_keys_in_named_are_those_of_files() {
    let place = Place::new();
    let entry = |file: &str| json!({"file": file, "container": ["0"], "names": ["a"]});
    let mut state = one_file(json!({"key": key(1).0, "path": "./a", "origin": {"from": "named"}}));
    state["named"] = json!([entry("../../../outside")]);
    let message = assert_damaged(&place, state.to_string());
    assert!(message.contains("key"), "{message}");

    state["named"] = json!([entry(&key(2).0), entry(&key(1).0)]);
    let read = opened(&place, state.to_string()).expect("it is sound");
    let files: Vec<_> = read.named.iter().map(|named| &named.file).collect();
    assert_eq!(files, [&key(1)]);

    let sessions = place.of_user();
    let locked = sessions.create("a", read.clone()).expect("a session");
    locked.change(|state| {
        for file in [FileKey("../x".to_owned()), key(3)] {
            let named = state.named[0].clone();
            state.named.push(NamedContainer { file, ..named });
        }
    });
    assert_eq!(locked.state().named, read.named);
    // A file that is closed takes them with it.
    locked.change(|state| state.files.clear());
    assert_eq!(locked.state().named, []);
}

#[test]
fn a_file_at_the_place_of_the_project_is_absolute() {
    let place = Place::new();
    let sessions = place.in_project();
    let project = place.project();
    let mut state = with_files([named(1, &project)]);
    state.files[0].origin = Origin::Folder(project.clone());
    state.view.active = Some(shown_path(&project));
    let made = make(&sessions, "a", state);
    let written = stored(&sessions, &made);
    assert_eq!(written["files"][0]["path"], project.to_str().expect("text"));
    assert_eq!(written["files"][0]["origin"]["path"], ".");
    let state = open(&sessions, &made).state();
    assert_eq!(state.view.active, Some(shown_path(&project)));
    assert_eq!(state.files[0].place, FilePlace::Path(project));
}

#[test]
fn a_change_that_panics_is_none() {
    let place = Place::new();
    let sessions = place.of_user();
    let made = make(&sessions, "a", with_files([named(1, "/data/a")]));
    let locked = open(&sessions, &made);
    let before = locked.state();
    let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        locked.change(|state| {
            state.files.push(named(1, "/data/b"));
            panic!("in the middle");
        });
    }));
    assert!(ended.is_err());
    assert_eq!(locked.state(), before);
    drop(locked);
    assert_eq!(open(&sessions, &made).state(), before);
}

#[test]
fn what_was_refused_is_told_at_the_end() {
    let place = Place::new();
    let sessions = place.of_user();
    let locked = sessions.create("a", State::default()).expect("a session");
    locked.change(|state| state.files.push(named(1, "relative.jsonl")));
    let log = Log::default();
    log.during(|| drop(locked));
    assert!(log.text().contains("relative.jsonl"), "{}", log.text());
}

#[test]
fn a_full_state_fits_to_the_byte() {
    let mut place = Place::new();
    let mut fullest = 0;
    for max in 1_000..1_050 {
        place.settings.state_max = max;
        let sessions = place.of_user();
        let state = State {
            history: (0..100).map(|_| filter("a", false)).collect(),
            ..State::default()
        };
        let made = make(&sessions, "a", state);
        let bytes = fs::metadata(state_file(&sessions, &made)).expect("the state");
        assert!(bytes.len() <= max, "{} of {max}", bytes.len());
        fullest = fullest.max(bytes.len() + 1_000 - max);
        assert_eq!(code(sessions.open(&made)), None);
        assert_eq!(sessions.delete(&made), Ok(()));
    }
    assert_eq!(fullest, 1_000, "one of them is full");
}

#[test]
fn at_most_500_files_are_remembered() {
    let place = Place::new();
    let sessions = place.of_user();
    let files = (0..501).map(|number| named(number, format!("/data/{number}.jsonl")));
    let locked = sessions.create("a", with_files(files)).expect("a session");
    let refused = locked.refused();
    assert_eq!(refused.len(), 1);
    let not_kept = sessions::not_remembered("/data/500.jsonl", &sessions::too_many_files(500));
    assert_eq!(refused[0].message(), not_kept.as_str());
    let state = locked.state();
    assert_eq!((state.files.len(), &state.files[499].key), (500, &key(499)));
    // One is closed: there is room again.
    locked.change(|state| {
        state.files.remove(0);
        state.files.push(named(500, "/data/500.jsonl"));
    });
    assert_eq!(
        (locked.state().files.len(), locked.refused()),
        (500, vec![])
    );
}

#[test]
fn what_was_written_can_be_read() {
    let place = Place::new();
    let sessions = place.of_user();
    let made = make(&sessions, "a", with_files([named(1, "/data/a.jsonl")]));
    let locked = open(&sessions, &made);
    let file = Path::new("/data/a.jsonl");
    locked.change(|state| {
        state.name = "a\nb".to_owned();
        state.view.active = Some("b.jsonl".to_owned());
        state.view.places = vec![SessionPlace {
            fraction: f64::NAN,
            anchor: Some(SessionAnchor {
                id: RecordId("1".to_owned()),
                line: 0,
                px: f64::INFINITY,
            }),
            ..place_in(file)
        }];
        let other = place_in(Path::new("/data/b.jsonl"));
        state.view.places.push(SessionPlace {
            fraction: 7.0,
            ..other
        });
        state.view.places.extend((0..20).map(|_| place_in(file)));
        state.view.places.push(place_in(Path::new("relative")));
        state.view.chosen = vec!["relative".to_owned(), "/data/a.jsonl".to_owned()];
        state.files[0].indexed = vec![IndexedFields {
            container: ContainerPath(Vec::new()),
            fields: (0..17).map(|number| number.to_string()).collect(),
        }];
        // Not of the form of a key; the key of another file; no sound place.
        state.files.push(SavedFile {
            key: FileKey("../x".to_owned()),
            ..named(1, "/data/b")
        });
        state.files.push(named(1, "/data/c"));
        state.files.push(named(2, "relative"));
        state.files.push(copy(3, "../x", Origin::Pipe));
    });
    assert_eq!(locked.refused().len(), 4);
    let state = locked.state();
    assert_eq!(state.name, "a");
    assert_eq!(state.view.active, None);
    assert_eq!(state.view.places.len(), 21);
    assert_eq!(state.view.chosen, ["/data/a.jsonl"]);
    assert_eq!(
        (state.view.places[0].fraction, state.view.places[1].fraction),
        (0.0, 1.0)
    );
    assert_eq!(state.view.places[0].anchor, None);
    assert_eq!(state.files.len(), 1);
    assert_eq!(state.files[0].indexed[0].fields.len(), 16);
    drop(locked);
    // Nothing is on the screen, so the files in view say nothing.
    let mut read = state;
    read.view.chosen.clear();
    assert_eq!(open(&sessions, &made).state(), read);

    // The same numbers in a state that somebody else wrote.
    let mut forged = stored(&sessions, &made);
    let place = json!({"file": "/data/a.jsonl", "container": [], "fraction": -3});
    forged["view"]["places"] = vec![place; 21].into();
    let fields: Vec<_> = (0..17).map(|number| number.to_string()).collect();
    // Two entries for one container count together.
    forged["files"][0]["indexed"] = json!([
        {"container": [], "fields": fields[..10]},
        {"container": ["0"], "fields": fields},
        {"container": [], "fields": fields[..10]},
        {"container": [], "fields": fields},
    ]);
    write_state(&sessions.folder().join(&made.0), &forged);
    let state = open(&sessions, &made).state();
    assert_eq!(
        (state.view.places.len(), state.view.places[0].fraction),
        (20, 0.0)
    );
    let indexed = state.files[0].indexed.iter();
    assert_eq!(
        indexed.map(|entry| entry.fields.len()).collect::<Vec<_>>(),
        [10, 16, 6]
    );
}

#[test]
fn a_held_file_stays_held() {
    let place = Place::new();
    let sessions = place.in_project();
    let made = id("a-12345678");
    let mut state = small("a");
    state["files"] = json!([
        {"key": key(1).0, "path": "./a.jsonl", "origin": {"from": "named"}},
        {"key": key(2).0, "path": "/outside/b.jsonl", "origin": {"from": "named"}},
        {"key": key(3).0, "path": "/outside/c.jsonl", "origin": {"from": "named"}},
    ]);
    write_state(&sessions.folder().join(&made.0), &state);
    {
        let locked = open(&sessions, &made);
        // The user has opened the last one.
        locked.change(|state| {
            state.files[2].is_held = false;
            state.history.push(filter("a", false));
        });
        assert_eq!(locked.write(), Ok(()));
        assert!(!locked.is_own(), "what was read is still not ours");
    }
    let locked = open(&sessions, &made);
    assert!(locked.is_own());
    assert_eq!(held(&locked.state()), [false, true, false]);
    drop(locked);

    // The same through the requests that write a state without opening it.
    let mut again = state.clone();
    again["name"] = json!("b");
    write_state(&sessions.folder().join("b-12345678"), &again);
    assert_eq!(sessions.rename(&id("b-12345678"), "c"), Ok(()));
    write_state(&sessions.folder().join("d-12345678"), &again);
    let duplicate = sessions
        .duplicate(&id("d-12345678"), "e")
        .expect("a session");
    for made in [id("b-12345678"), duplicate] {
        let locked = open(&sessions, &made);
        assert!(locked.is_own());
        assert_eq!(held(&locked.state()), [false, true, true]);
    }
}

#[test]
fn what_cannot_be_read_is_not_written_over() {
    let place = Place::new();
    let files = |keys: Vec<String>| {
        let mut state = small("a");
        let files: Vec<_> = keys
            .into_iter()
            .map(|key| json!({"key": key, "path": "./a", "origin": {"from": "named"}}))
            .collect();
        state["files"] = files.into();
        state.to_string()
    };
    let mut newer = small("a");
    newer["format"] = json!(2);
    newer["files"] = json!("of another kind");
    let mut no_format = small("a");
    no_format
        .as_object_mut()
        .expect("an object")
        .remove("format");
    let mut control = small("a");
    control["name"] = json!("a\u{1b}[2J");
    let mut origin = one_file(
        json!({"key": key(1).0, "path": "./a", "origin": {"from": "\u{1b}[2J".repeat(1_000)}}),
    );
    origin["name"] = json!("a");
    let mut zero = small("a");
    zero["format"] = json!(0);
    for (text, reason) in [
        ("no JSON".to_owned(), ""),
        (String::new(), ""),
        ("[1]\n".to_owned(), ""),
        // The reason quotes the text.
        (
            format!("\"{}\"", "\\u001b[2J".repeat(10_000)),
            "invalid type",
        ),
        (newer.to_string(), sessions::NEWER_VERSION.as_str()),
        (no_format.to_string(), "format"),
        (zero.to_string(), "format"),
        (control.to_string(), "name"),
        (origin.to_string(), "unknown variant"),
        (
            files((0..501).map(|number| key(number).0).collect()),
            sessions::more_files_than(500).as_str(),
        ),
        (files(vec![key(1).0, key(1).0]), sessions::SAME_KEY.as_str()),
        (files(vec!["123".to_owned()]), "key"),
        (files(vec!["../../../../../..".to_owned()]), "key"),
        (files(vec![key(1).0.replace('0', "A")]), "key"),
    ] {
        let message = assert_damaged(&place, &text);
        assert!(message.contains(reason), "{message}: {reason}");
        assert!(!message.contains('\u{1b}'));
        assert!(message.len() < 400, "{message}");
    }
    let made = id("a-12345678");
    let sessions = place.in_project();
    let file = state_file(&sessions, &made);
    // Sound but for its size. A file with a hole, so that it is there at once.
    write_state(&sessions.folder().join(&made.0), &small("a"));
    let long = fs::File::options()
        .write(true)
        .open(&file)
        .expect("the state");
    long.set_len(64 * 1024 * 1024 + 1).expect("it gets longer");
    // Windows moves no folder with an open file in it.
    drop(long);
    let failure = sessions.open(&made).err().expect("it is too large");
    assert_eq!(failure.code(), ErrorCode::SessionDamaged);
    assert!(
        failure.message().contains("67.1 MB"),
        "{}",
        failure.message()
    );
    assert_eq!(
        fs::metadata(&file).expect("the state").len(),
        64 * 1024 * 1024 + 1
    );
    // It can be deleted.
    assert_eq!(sessions.delete(&made), Ok(()));
    assert_eq!(ids(&sessions), Vec::<String>::new());
}

#[test]
fn unknown_fields_stay() {
    let place = Place::new();
    let sessions = place.in_project();
    let made = id("a-12345678");
    let later = json!({"a": 1});
    let mut state = json!({
        "format": 1, "name": "a", "usedAt": 5, "later": later,
        "files": [
            {
                "key": key(1).0, "path": "./a.jsonl", "later": later,
                "origin": {"from": "named", "later": later},
                "indexed": [{"container": [], "fields": ["a"], "later": later}],
            },
            {"key": key(2).0, "copy": COPY, "origin": {"from": "pipe"}, "later": later},
        ],
        "view": {
            "active": "./a.jsonl", "later": later,
            "places": [
                {"file": "./a.jsonl", "container": [], "fraction": 0.5, "later": later},
                {"file": {"copy": COPY}, "container": [], "fraction": 0.5, "later": later},
            ],
        },
        "named": [{"file": key(1).0, "container": ["0", "a"], "names": ["a"], "later": later}],
        "history": [{"text": "a", "starred": false, "later": later}],
        // With the text of the filter, and still another entry.
        "queries": [{"text": "a", "starred": true, "later": {"b": 2}}],
    });
    write_state(&sessions.folder().join(&made.0), &state);
    let locked = open(&sessions, &made);
    locked.change(|state| state.history.insert(0, filter("b", true)));
    assert_eq!(locked.write(), Ok(()));
    drop(locked);
    let mut written = stored(&sessions, &made);
    assert!(written["usedAt"].as_i64() > Some(5));
    state["usedAt"] = written["usedAt"].clone();
    state["history"] = json!([{"text": "b", "starred": true}, state["history"][0]]);
    assert_eq!(written, state);

    // Also in a duplicate, where the keys are others.
    let duplicate = sessions.duplicate(&made, "b").expect("a session");
    let mut copied = stored(&sessions, &duplicate);
    assert_ne!(copied["files"][0]["key"], state["files"][0]["key"]);
    assert_eq!(copied["named"][0]["file"], copied["files"][0]["key"]);
    for state in [&mut copied, &mut written] {
        state["name"] = json!("");
        state["usedAt"] = json!(0);
        state["named"][0]["file"] = json!("");
        for at in [0, 1] {
            state["files"][at]["key"] = json!("");
        }
    }
    assert_eq!(copied, written);
}

#[test]
fn a_state_is_written_only_when_it_changed() {
    let place = Place::new();
    let sessions = place.of_user();
    let made = make(&sessions, "a", State::default());
    let file = state_file(&sessions, &made);
    let locked = open(&sessions, &made);
    // That it was opened is stored with the first write.
    assert_eq!(locked.write(), Ok(()));
    fs::write(&file, "seen").expect("written");
    assert_eq!(locked.write(), Ok(()));
    locked.change(|state| state.history.clear());
    assert_eq!(locked.write(), Ok(()));
    assert_eq!(fs::read_to_string(&file).ok().as_deref(), Some("seen"));
    locked.change(|state| state.history.push(filter("a", false)));
    assert_eq!(fs::read_to_string(&file).ok().as_deref(), Some("seen"));
    // The end writes what is not written yet.
    drop(locked);
    assert_eq!(stored(&sessions, &made)["history"][0]["text"], "a");
}

#[test]
fn a_state_that_cannot_be_written_is_tried_again() {
    let mut place = Place::new();
    let works = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let asked = Arc::clone(&works);
    place.settings.disk.before_step = Some(Arc::new(move || {
        if asked.load(std::sync::atomic::Ordering::Relaxed) {
            Ok(())
        } else {
            Err(std::io::Error::other("the disk is gone"))
        }
    }));
    let sessions = place.of_user();
    let locked = sessions.create("a", State::default()).expect("a session");
    locked.change(|state| state.history.push(filter("a", false)));
    works.store(false, std::sync::atomic::Ordering::Relaxed);
    let failure = Failure::from(locked.write().expect_err("it cannot be written"));
    assert_eq!(failure.code(), ErrorCode::WriteFailed);
    assert_eq!(
        failure.message(),
        sessions::not_saved("the disk is gone").as_str()
    );
    // A new name that cannot be stored is not the name.
    assert_eq!(
        code(sessions.rename(locked.id(), "b")),
        Some(ErrorCode::WriteFailed)
    );
    assert_eq!(locked.state().name, "a");
    works.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(locked.write(), Ok(()));
    assert_eq!(stored(&sessions, locked.id())["history"][0]["text"], "a");
}

/// A stage with only what every stage has.
fn stage(id: u32, text: &str) -> SessionStage {
    SessionStage {
        id: StageId(id),
        parent: None,
        name: None,
        text: text.to_owned(),
        rest: false,
        anchor: None,
        fraction: 0.0,
    }
}

/// A place in a list of a file, by its number.
fn list_in(file: &str, number: u64, stages: Vec<SessionStage>) -> SessionPlace {
    SessionPlace {
        container: ContainerPath(vec![PathStep::Position(number)]),
        stages,
        ..place_in(Path::new(file))
    }
}

/// The numbers of the lists that are left, in their order.
fn lists_of(state: &State, file: &str) -> Vec<u64> {
    let places = state.view.places.iter().filter(|place| place.file == file);
    let numbers = places.map(|place| match place.container.0[..] {
        [PathStep::Position(number)] => number,
        ref other => panic!("another list: {other:?}"),
    });
    numbers.collect()
}

#[test]
fn the_state_keeps_a_tree() {
    let place = Place::new();
    let sessions = place.of_user();
    let file = Path::new("/data/a.json");
    let stages = vec![
        SessionStage {
            name: Some("errors \u{1d11e}".to_owned()),
            anchor: Some(SessionAnchor {
                id: RecordId("12+1".to_owned()),
                line: 7,
                px: -3.25,
            }),
            fraction: 0.75,
            ..stage(1, "level ==\n\"error\"")
        },
        SessionStage {
            parent: Some(StageId(1)),
            rest: true,
            ..stage(4, "a == 1")
        },
    ];
    let with_stages = SessionPlace {
        filter: Some("b == 1".to_owned()),
        query: Some("$".to_owned()),
        stages,
        stage: Some(StageId(4)),
        ..place_in(file)
    };
    let without = SessionPlace {
        container: inside(&["0", "orders"]),
        ..place_in(file)
    };
    let state = State {
        name: "a".to_owned(),
        view: SessionView {
            active: None,
            places: vec![with_stages.clone(), without.clone()],
            chosen: Vec::new(),
            wanted: None,
        },
        ..with_files([named(1, file)])
    };
    let made = make(&sessions, "a", state.clone());
    let locked = open(&sessions, &made);
    assert_eq!(locked.state(), state);
    let stages = json!([
        {"id": 1, "name": "errors \u{1d11e}", "text": "level ==\n\"error\"",
         "anchor": {"id": "12+1", "line": 7, "px": -3.25}, "fraction": 0.75},
        {"id": 4, "parent": 1, "text": "a == 1", "rest": true, "fraction": 0.0},
    ]);
    let text = stored(&sessions, &made);
    assert_eq!(text["format"], 1);
    assert_eq!(text["view"]["places"][0]["stages"], stages);
    assert_eq!(text["view"]["places"][0]["stage"], 4);

    // Without stages, the text is that of the version before.
    assert_eq!(
        text["view"]["places"][1],
        json!({"file": "/data/a.json", "container": ["0", "orders"], "fraction": 0.5})
    );
    locked.change(|state| state.view.places = vec![without]);
    assert_eq!(locked.write(), Ok(()));
    drop(locked);
    let text = fs::read_to_string(state_file(&sessions, &made)).expect("the state");
    let view = r#""view":{"active":null,"places":[{"file":"/data/a.json","container":["0","orders"],"fraction":0.5}]}"#;
    assert!(text.contains(view) && !text.contains("stage"), "{text}");
    assert_eq!(open(&sessions, &made).state().view.places.len(), 1);
}

#[test]
fn places_with_a_tree_stay() {
    const FILE: &str = "/data/a.json";
    let mut place = Place::new();
    place.settings.state_max = 10_000;
    let sessions = place.of_user();
    let made = make(&sessions, "a", with_files([named(1, FILE)]));
    let locked = open(&sessions, &made);
    let tree = |text: &str| vec![stage(1, text)];
    let places = |text: &str| {
        let places = (0..25).map(|number| {
            let stages = if number >= 22 { tree(text) } else { Vec::new() };
            list_in(FILE, number, stages)
        });
        places.collect::<Vec<_>>()
    };
    locked.change(|state| state.view.places = places("a == 1"));
    assert_eq!(locked.write(), Ok(()));
    let expected: Vec<_> = (0..17).chain(22..25).collect();
    assert_eq!(lists_of(&locked.state(), FILE), expected);
    assert_eq!(locked.refused(), []);

    // Too large: the others go first, but not the list that the file shows.
    locked.change(|state| state.view.places = places(&"x".repeat(3_000)));
    assert_eq!(locked.write(), Ok(()));
    let left = lists_of(&locked.state(), FILE);
    assert_eq!((left[0], &left[left.len() - 3..]), (0, &[22, 23, 24][..]));
    assert!((4..20).contains(&left.len()), "{left:?}");
    assert_eq!(
        left[..left.len() - 3],
        (0..left.len() as u64 - 3).collect::<Vec<_>>()
    );
    assert_eq!(locked.refused(), []);

    // Then the oldest trees, and that is told.
    locked.change(|state| state.view.places = places(&"x".repeat(4_000)));
    assert_eq!(locked.write(), Ok(()));
    assert_eq!(lists_of(&locked.state(), FILE), [0, 22, 23]);
    let refused = locked.refused();
    assert_eq!(refused.len(), 1);
    assert_eq!(
        (refused[0].code(), refused[0].message()),
        (
            ErrorCode::TooLarge,
            sessions::no_room_for_stages("/data/a.json", 1).as_str()
        )
    );
    let state = locked.state();
    drop(locked);
    assert_eq!(open(&sessions, &made).state(), state);
}

/// It is the one that the file shows, also beside many lists with a tree.
#[test]
fn the_first_place_of_a_file_stays() {
    let place = Place::new();
    let sessions = place.of_user();
    let (one, other) = ("/data/a.json", "/data/b.json");
    let made = make(&sessions, "a", with_files([named(1, one), named(2, other)]));
    let locked = open(&sessions, &made);
    let tree = |number: u64| {
        if number == 0 {
            vec![]
        } else {
            vec![stage(1, "a")]
        }
    };
    let places = (0..24).map(|number| list_in(one, number, tree(number)));
    let plain = (0..24).map(|number| list_in(other, number, Vec::new()));
    // In any order.
    let places: Vec<_> = places.zip(plain).flat_map(|(a, b)| [a, b]).collect();
    locked.change(|state| state.view.places = places.clone());
    let state = locked.state();
    assert_eq!(lists_of(&state, one), (0..20).collect::<Vec<_>>());
    assert_eq!(lists_of(&state, other), (0..20).collect::<Vec<_>>());
    let messages: Vec<_> = locked
        .refused()
        .into_iter()
        .map(|it| it.message().to_owned())
        .collect();
    assert_eq!(
        messages,
        [sessions::no_room_for_stages("/data/a.json", 4).as_str()]
    );
    // Once for each file.
    locked.change(|state| state.view.places = places);
    assert_eq!(locked.refused(), []);
}

/// What `stages` was for phase 2x: a field of a place that nobody knows.
#[test]
fn an_older_bigjson_keeps_the_tree() {
    let place = Place::new();
    let sessions = place.in_project();
    let made = id("a-12345678");
    let mut state = one_file(json!({
        "key": key(1).0, "path": "/data/a.jsonl", "origin": {"from": "named"}
    }));
    let stages = json!([{"id": 1, "text": "a == 1", "fraction": 0.5}]);
    state["view"] = json!({"active": null, "places": [
        {"file": "/data/a.jsonl", "container": [], "fraction": 0.5, "stages2": stages}]});
    write_state(&sessions.folder().join(&made.0), &state);
    let locked = open(&sessions, &made);
    locked.change(|state| {
        state.view.places[0].filter = Some("b == 1".to_owned());
        state.view.places[0].fraction = 0.25;
    });
    assert_eq!(locked.write(), Ok(()));
    drop(locked);
    let written = stored(&sessions, &made);
    assert_eq!(
        written["view"]["places"],
        json!([{"file": "/data/a.jsonl", "container": [], "filter": "b == 1",
                "fraction": 0.25, "stages2": stages}])
    );
}

/// What a page is sent has less room than the state: nothing goes from here for that.
#[test]
fn a_state_is_larger_than_a_message() {
    let place = Place::new();
    let sessions = place.of_user();
    let file = "/data/a.json";
    let made = make(&sessions, "a", with_files([named(1, file)]));
    let locked = open(&sessions, &made);
    let long = "\u{b}".repeat((1 << 20) - 8);
    let trees = (0..8).map(|number| list_in(file, number, vec![stage(1, &format!("a ={long}1"))]));
    let trees: Vec<_> = trees.collect();
    locked.change(|state| state.view.places = trees.clone());
    assert_eq!(locked.write(), Ok(()));
    let state = locked.state();
    assert!(content::length_of(&state.view) as u64 > bigjson_core::limits::MESSAGE_MAX_BYTES);
    assert!(state.view.places == trees, "a tree has gone");
    assert_eq!(locked.refused(), []);
}

/// Two files. In each, the list that it shows and one more have no stages; the second file is
/// on the screen.
fn two_files() -> SessionView {
    let tree = || vec![stage(1, &"x".repeat(1_000))];
    let of = |file: &str| {
        [
            list_in(file, 0, Vec::new()),
            list_in(file, 1, Vec::new()),
            list_in(file, 2, tree()),
        ]
    };
    let active = "/data/b.json";
    SessionView {
        active: Some(active.to_owned()),
        places: [of("/data/a.json"), of(active)].concat(),
        chosen: Vec::new(),
        wanted: None,
    }
}

/// `b2` is the list 2 of the file on the screen.
fn names_of(places: &[SessionPlace]) -> String {
    let names = places.iter().map(|place| {
        let number = match place.container.0[..] {
            [PathStep::Position(number)] => number,
            ref other => panic!("another list: {other:?}"),
        };
        format!("{}{number}", &place.file[6..7])
    });
    names.collect::<Vec<_>>().join(" ")
}

/// What is left of something when it has less and less room.
fn steps(from: usize, held: impl Fn(usize) -> Vec<SessionPlace>) -> Vec<String> {
    let mut steps = Vec::new();
    for most in (0..=from).rev().step_by(10) {
        let names = names_of(&held(most));
        if steps.last() != Some(&names) {
            steps.push(names);
        }
    }
    steps
}

/// Texts of stages can be asked for, and a filter and a place cannot.
#[test]
fn a_message_leaves_out_the_texts_of_stages_first() {
    let mut view = two_files();
    for place in &mut view.places {
        place.stages = vec![stage(7, &"y".repeat(1_000))];
        for stage in &mut place.stages {
            stage.parent = Some(StageId(3));
            stage.rest = true;
            stage.name = Some("name".to_owned());
            stage.anchor = Some(SessionAnchor {
                id: RecordId("8".to_owned()),
                line: 1,
                px: 0.5,
            });
            stage.fraction = 0.25;
        }
    }
    let held = |most: usize| {
        let mut held = view.clone();
        let gone = content::hold_view(&mut held, most);
        assert!(content::length_of(&held) <= most.max(60), "{most}");
        let list = |place: &SessionPlace| (place.file.clone(), place.container.clone());
        assert!(held.places.iter().all(|place| !gone.contains(&list(place))));
        assert_eq!(gone.len() + held.places.len(), view.places.len());
        for place in &held.places {
            let whole = view.places.iter().find(|it| list(it) == list(place));
            let mut whole = whole.expect("it was there").clone();
            if place.stages.iter().any(|stage| stage.text.is_empty()) {
                let only = &mut whole.stages[0];
                (only.parent, only.name, only.rest) = (None, None, false);
                only.text = String::new();
            }
            assert_eq!(*place, whole);
        }
        held.places
    };
    // After the line stand the lists whose stages have their texts.
    let names = |most: usize| {
        let places = held(most);
        let has_text = |place: &&SessionPlace| place.stages.iter().any(|it| !it.text.is_empty());
        let whole: Vec<_> = places.iter().filter(has_text).cloned().collect();
        format!("{} | {}", names_of(&places), names_of(&whole))
    };
    let mut steps = Vec::new();
    for most in (0..=content::length_of(&view)).rev().step_by(10) {
        let names = names(most);
        if steps.last() != Some(&names) {
            steps.push(names);
        }
    }
    let expected = [
        "a0 a1 a2 b0 b1 b2 | a0 a1 a2 b0 b1 b2",
        "a0 a1 a2 b0 b1 b2 | a0 a1 b0 b1 b2",
        "a0 a1 a2 b0 b1 b2 | a0 b0 b1 b2",
        "a0 a1 a2 b0 b1 b2 | b0 b1 b2",
        "a0 a1 a2 b0 b1 b2 | b0 b1",
        "a0 a1 a2 b0 b1 b2 | b0",
        "a0 a1 a2 b0 b1 b2 | ",
        "a0 a1 b0 b1 b2 | ",
        "a0 b0 b1 b2 | ",
        "b0 b1 b2 | ",
        "b0 b1 | ",
        "b0 | ",
        " | ",
    ];
    assert_eq!(steps, expected);
}

/// Also when no list of its file has stages.
#[test]
fn the_list_on_the_screen_leaves_a_state_last() {
    let place = Place::new();
    let sessions = place.of_user();
    let copies = place.root.join("copies");
    let context = sessions.context(&copies);
    let mut view = two_files();
    view.places
        .retain(|place| place.stages.is_empty() || place.file != "/data/b.json");
    let state = State {
        name: "a".to_owned(),
        view,
        ..with_files([named(1, "/data/a.json"), named(2, "/data/b.json")])
    };
    let content = Content::new(state, 0);
    let held = |most: usize| {
        let fitted = content.fitted(context, most as u64);
        fitted.map_or(Vec::new(), |fitted| fitted.content.state.view.places)
    };
    let expected = [
        "a0 a1 a2 b0 b1",
        "a0 a1 a2 b0",
        "a0 a2 b0",
        "a0 b0",
        "b0",
        "",
    ];
    assert_eq!(steps(3_000, held), expected);
}

#[test]
fn the_file_on_the_screen_leaves_a_state_last() {
    let place = Place::new();
    let sessions = place.of_user();
    let copies = place.root.join("copies");
    let context = sessions.context(&copies);
    let state = State {
        name: "a".to_owned(),
        view: two_files(),
        ..with_files([named(1, "/data/a.json"), named(2, "/data/b.json")])
    };
    let content = Content::new(state, 0);
    let held = |most: usize| {
        let fitted = content.fitted(context, most as u64);
        fitted.map_or(Vec::new(), |fitted| fitted.content.state.view.places)
    };
    let expected = [
        "a0 a1 a2 b0 b1 b2",
        "a0 a1 a2 b0 b2",
        "a0 a2 b0 b2",
        "a0 b0 b2",
        "b0 b2",
        "b0",
        "",
    ];
    assert_eq!(steps(4_000, held), expected);
}

/// One list is not "lists".
#[test]
fn a_count_of_lists_is_written_as_in_the_page() {
    for (lists, counted) in [(1, "1 list"), (1_000, "1,000 lists")] {
        assert_eq!(
            content::no_room_for_trees("a.json", lists).message(),
            format!(
                "The session has no room for the stages of {counted} in a.json. They are gone \
                 when you close the file, leave the session or end bigjson."
            )
        );
    }
}

/// No export takes a query that is too long. The place stays without it, however the state is
/// used then.
#[test]
fn a_query_that_is_too_long_is_not_read() {
    let most = usize::try_from(bigjson_core::limits::QUERY_MAX_BYTES).expect("it fits");
    let place = Place::new();
    for (length, is_kept) in [(most, true), (most + 1, false)] {
        let mut state = one_file(json!({
            "key": key(1).0, "path": "/x/a.jsonl", "origin": { "from": "named" },
        }));
        state["view"]["places"] = json!([{
            "file": "/x/a.jsonl", "container": [], "fraction": 0.5, "query": "x".repeat(length),
        }]);
        let state = opened(&place, state.to_string()).expect("it is read");
        let places = &state.view.places;
        assert_eq!((places.len(), places[0].fraction), (1, 0.5));
        assert_eq!(places[0].query.is_some(), is_kept, "{length}");
    }
}

// ------------------------------------------------------------------- checks

/// A check with the inferred schema, or with one of the user.
fn check(schema: Option<&str>) -> Option<SessionCheck> {
    Some(SessionCheck {
        on: schema.is_none(),
        schema: schema.map(str::to_owned),
        show: SchemaShow::Violations,
        kind: None,
    })
}

#[test]
fn the_state_keeps_a_check() {
    let place = Place::new();
    let sessions = place.of_user();
    let file = Path::new("/data/a.json");
    let own = SessionPlace {
        filter: Some("b == 1".to_owned()),
        check: Some(SessionCheck {
            on: true,
            schema: Some("{\n  \"type\": \"\u{1d11e}\"\n}".to_owned()),
            show: SchemaShow::Matches,
            kind: Some("user.id · required".to_owned()),
        }),
        ..place_in(file)
    };
    let inferred = SessionPlace {
        container: inside(&["0", "users"]),
        check: check(None),
        ..place_in(file)
    };
    let without = SessionPlace {
        container: inside(&["0", "orders"]),
        ..place_in(file)
    };
    let state = State {
        name: "a".to_owned(),
        view: SessionView {
            active: None,
            places: vec![own, inferred, without.clone()],
            chosen: Vec::new(),
            wanted: None,
        },
        ..with_files([named(1, file)])
    };
    let made = make(&sessions, "a", state.clone());
    let locked = open(&sessions, &made);
    assert_eq!(locked.state(), state);
    let text = stored(&sessions, &made);
    let places = &text["view"]["places"];
    assert_eq!(text["format"], 1);
    assert_eq!(
        places[0]["check"],
        json!({"on": true, "schema": "{\n  \"type\": \"\u{1d11e}\"\n}", "show": "matches",
               "kind": "user.id · required"})
    );
    assert_eq!(
        places[1]["check"],
        json!({"on": true, "show": "violations"})
    );

    // Without a check, the bytes are those of the version before.
    locked.change(|state| state.view.places = vec![without]);
    assert_eq!(locked.write(), Ok(()));
    drop(locked);
    let text = fs::read_to_string(state_file(&sessions, &made)).expect("the state");
    let view = r#""view":{"active":null,"places":[{"file":"/data/a.json","container":["0","orders"],"fraction":0.5}]}"#;
    assert!(text.contains(view), "{text}");
}

/// The place stays, however the state is used then.
#[test]
fn a_check_that_is_too_long_is_left_out() {
    use bigjson_core::limits::{SCHEMA_MAX_BYTES, VIOLATION_KIND_ASKED_MAX_BYTES as KIND};
    let schema = usize::try_from(SCHEMA_MAX_BYTES).expect("it fits");
    let place = Place::new();
    for (name, length, is_kept) in [
        ("schema", schema, true),
        ("schema", schema + 1, false),
        ("kind", KIND, true),
        ("kind", KIND + 1, false),
    ] {
        let mut state = one_file(json!({
            "key": key(1).0, "path": "/x/a.jsonl", "origin": { "from": "named" },
        }));
        let mut check = json!({ "on": true, "schema": "{}", "show": "violations" });
        check[name] = "x".repeat(length).into();
        state["view"]["places"] = json!([{
            "file": "/x/a.jsonl", "container": [], "fraction": 0.5, "check": check,
        }]);
        let state = opened(&place, state.to_string()).expect("it is read");
        let places = &state.view.places;
        assert_eq!((places.len(), places[0].fraction), (1, 0.5));
        assert_eq!(places[0].check.is_some(), is_kept, "{name} of {length}");
    }
}

#[test]
fn an_own_schema_is_dropped_last() {
    const FILE: &str = "/data/a.json";
    let mut place = Place::new();
    place.settings.state_max = 10_000;
    let sessions = place.of_user();
    let made = make(&sessions, "a", with_files([named(1, FILE)]));
    let locked = open(&sessions, &made);
    let places = |text: &str| {
        let places = (0..25).map(|number| {
            let place = |stages, check| SessionPlace {
                check,
                ..list_in(FILE, number, stages)
            };
            match number {
                20 | 23 => place(vec![stage(1, text)], None),
                21 | 22 => place(Vec::new(), check(None)),
                19 | 24 => place(Vec::new(), check(Some(text))),
                _ => place(Vec::new(), None),
            }
        });
        places.collect::<Vec<_>>()
    };
    // Too many of them.
    locked.change(|state| state.view.places = places("a == 1"));
    let expected: Vec<_> = (0..16).chain([19, 20, 23, 24]).collect();
    assert_eq!(lists_of(&locked.state(), FILE), expected);
    // Too large: the others go first, but not the list that the file shows.
    let text = "x".repeat(2_300);
    locked.change(|state| state.view.places = places(&text));
    assert_eq!(locked.write(), Ok(()));
    let left = lists_of(&locked.state(), FILE);
    let (others, work) = left.split_at(left.len() - 4);
    assert_eq!(work, [19, 20, 23, 24]);
    assert!((1..16).contains(&others.len()), "{left:?}");
    assert_eq!(others, (0..others.len() as u64).collect::<Vec<_>>());
    assert_eq!(locked.refused(), []);
    // Then those with work, the oldest first. Only of a tree the user has to hear: the page
    // still has the schema.
    let text = "x".repeat(4_000);
    locked.change(|state| state.view.places = places(&text));
    assert_eq!(locked.write(), Ok(()));
    assert_eq!(lists_of(&locked.state(), FILE), [0, 19, 20]);
    let told: Vec<_> = locked
        .refused()
        .into_iter()
        .map(|it| it.message().to_owned())
        .collect();
    assert_eq!(told, [sessions::no_room_for_stages(FILE, 1).as_str()]);
}

/// Without any tree of stages: the file still shows the list that it showed, and nobody is told
/// of lists with stages that there never were.
#[test]
fn a_file_with_an_own_schema_shows_the_same_list() {
    const FILE: &str = "/data/a.json";
    let mut place = Place::new();
    place.settings.state_max = 10_000;
    let sessions = place.of_user();
    let made = make(&sessions, "a", with_files([named(1, FILE)]));
    let locked = open(&sessions, &made);
    let own = |number, text: &str| SessionPlace {
        check: check(Some(text)),
        ..list_in(FILE, number, Vec::new())
    };
    let plain = |number| SessionPlace {
        filter: Some("x".repeat(4_000)),
        ..list_in(FILE, number, Vec::new())
    };
    locked.change(|state| {
        let text = "y".repeat(4_000);
        state.view.places = vec![plain(0), own(1, &text), own(2, &text)];
    });
    assert_eq!(locked.write(), Ok(()));
    assert_eq!(lists_of(&locked.state(), FILE), [0, 1]);
    // More of them than a file can have.
    locked.change(|state| state.view.places = (0..22).map(|at| own(at, "{}")).collect());
    let expected: Vec<_> = (0..20).collect();
    assert_eq!(lists_of(&locked.state(), FILE), expected);
    assert_eq!(locked.refused(), []);
}

/// A page would save the place without it.
#[test]
fn a_message_never_leaves_out_a_schema_alone() {
    let mut view = two_files();
    for place in &mut view.places {
        let is_tree = !place.stages.is_empty();
        if !is_tree && place.container.0 == [PathStep::Position(1)] {
            place.check = check(Some(&"y".repeat(1_000)));
        }
    }
    let held = |most: usize| {
        let mut held = view.clone();
        let gone = content::hold_view(&mut held, most);
        assert_eq!(gone.len() + held.places.len(), view.places.len());
        for place in &held.places {
            let list =
                |it: &&SessionPlace| (&it.file, &it.container) == (&place.file, &place.container);
            let whole = view.places.iter().find(list).expect("it was there");
            assert_eq!(place.check, whole.check, "{most}");
        }
        let has_text = |place: &SessionPlace| place.stages.iter().any(|it| !it.text.is_empty());
        let texts = held.places.iter().filter(|place| has_text(place)).count();
        (names_of(&held.places), texts)
    };
    let mut steps = Vec::new();
    for most in (0..=content::length_of(&view)).rev().step_by(10) {
        let step = held(most);
        if steps.last() != Some(&step) {
            steps.push(step);
        }
    }
    // First the texts of the two trees, and then whole places.
    let expected = [
        ("a0 a1 a2 b0 b1 b2", 2),
        ("a0 a1 a2 b0 b1 b2", 1),
        ("a0 a1 a2 b0 b1 b2", 0),
        ("a0 a1 b0 b1 b2", 0),
        ("a0 b0 b1 b2", 0),
        ("b0 b1 b2", 0),
        ("b0 b1", 0),
        ("b0", 0),
        ("", 0),
    ];
    assert_eq!(
        steps,
        expected.map(|(names, texts)| (names.to_owned(), texts))
    );
}

/// What `check` is for the version before: a field of a place that nobody knows.
#[test]
fn an_older_bigjson_keeps_the_check() {
    let place = Place::new();
    let sessions = place.in_project();
    let made = id("a-12345678");
    let mut state = one_file(json!({
        "key": key(1).0, "path": "/data/a.jsonl", "origin": {"from": "named"}
    }));
    let check = json!({"on": true, "schema": "{ }", "show": "violations", "kind": "a · type"});
    state["view"] = json!({"active": null, "places": [
        {"file": "/data/a.jsonl", "container": [], "fraction": 0.5, "check2": check}]});
    write_state(&sessions.folder().join(&made.0), &state);
    let locked = open(&sessions, &made);
    locked.change(|state| state.view.places[0].fraction = 0.25);
    assert_eq!(locked.write(), Ok(()));
    drop(locked);
    assert_eq!(
        stored(&sessions, &made)["view"]["places"],
        json!([{"file": "/data/a.jsonl", "container": [], "fraction": 0.25, "check2": check}])
    );
}

// ------------------------------------------------- the files in view, and the search

fn wanted(search: &str, filter: &str) -> Option<Box<SessionWanted>> {
    Some(Box::new(SessionWanted {
        search: search.to_owned(),
        search_in: None,
        filter: filter.to_owned(),
    }))
}

/// A state with two files in a project and one outside of it, and a copy at `copied`. Three of
/// them are in view, and the first one is on the screen.
fn with_choice(place: &Place, copied: &Path) -> State {
    let paths = [
        place.project().join("a.jsonl"),
        place.project().join("b.jsonl"),
        place.root.join("outside/c.jsonl"),
    ];
    let mut state = with_files((1..).zip(&paths).map(|(at, path)| named(at, path)));
    state.files.push(copy(4, COPY, Origin::Dropped));
    let all: Vec<_> = paths.iter().map(|path| shown_path(path)).collect();
    state.view = SessionView {
        active: Some(all[0].clone()),
        places: vec![
            // The list that it shows comes first, and what narrows the file stands behind it.
            SessionPlace {
                container: inside(&["0", "orders"]),
                filter: Some("id > 1".to_owned()),
                search: Some(" Zoë\n".to_owned()),
                ..place_in(&paths[0])
            },
            SessionPlace {
                filter: Some("a == 1".to_owned()),
                ..place_in(&paths[0])
            },
            place_in(&paths[1]),
        ],
        chosen: vec![all[0].clone(), all[2].clone(), shown_path(copied)],
        wanted: wanted(" é ", "a == 1"),
    };
    state
}

#[test]
fn a_session_keeps_the_new_fields() {
    let place = Place::new();
    let sessions = place.in_project();
    let made = make(&sessions, "a", State::default());
    let locked = open(&sessions, &made);
    let copies = locked.copies().expect("a folder");
    write(&copies.join(COPY), "[1]\n");
    // Written, read and written again.
    let state = State {
        name: "a".to_owned(),
        ..with_choice(&place, &copies.join(COPY))
    };
    let outside = state.view.chosen[1].clone();
    locked.change(|now| *now = state.clone());
    assert_eq!(locked.write(), Ok(()));
    assert_eq!(locked.refused(), []);
    drop(locked);
    let text = stored(&sessions, &made);
    let view = &text["view"];
    assert_eq!(
        view["chosen"],
        json!(["./a.jsonl", outside, {"copy": COPY}])
    );
    assert_eq!(view["wanted"], json!({"search": " é ", "filter": "a == 1"}));
    assert_eq!(view["places"][0]["search"], " Zoë\n");
    assert!(view["places"][1].get("search").is_none());
    let locked = open(&sessions, &made);
    assert_eq!(locked.state(), state);
    locked.change(|state| state.view.places[0].fraction = 0.25);
    assert_eq!(locked.write(), Ok(()));
    drop(locked);
    let mut again = stored(&sessions, &made);
    again["usedAt"] = text["usedAt"].clone();
    again["view"]["places"][0]["fraction"] = json!(0.5);
    assert_eq!(again, text);

    // In a copy of the session the copy in view is its own.
    let duplicate = sessions.duplicate(&made, "b").expect("a session");
    let copied = open(&sessions, &duplicate).state().view;
    let own = sessions
        .folder()
        .join(&duplicate.0)
        .join("copies")
        .join(COPY);
    let mut expected = state.view.clone();
    expected.places[0].fraction = 0.25;
    expected.chosen[2] = shown_path(&own);
    assert_eq!(copied, expected);

    // One that is gone from the session is left out, and one that is there twice.
    let mut gone = text.clone();
    gone["files"].as_array_mut().expect("a list").remove(2);
    let twice = json!(["./a.jsonl", outside, "./a.jsonl", {"copy": COPY}, "/none"]);
    gone["view"]["chosen"] = twice;
    write_state(&sessions.folder().join(&made.0), &gone);
    let view = open(&sessions, &made).state().view;
    let chosen = [&state.view.chosen[0], &state.view.chosen[2]].map(Clone::clone);
    assert_eq!(
        (view.chosen, view.wanted),
        (chosen.into(), state.view.wanted)
    );

    // The folder of the project has another name.
    write_state(&sessions.folder().join(&made.0), &text);
    let moved = place.root.join("moved");
    fs::rename(place.project(), &moved).expect("it can be moved");
    let sessions = place.at(&moved.join("sessions"));
    let view = open(&sessions, &made).state().view;
    let own = sessions.folder().join(&made.0).join("copies").join(COPY);
    let chosen = [
        shown_path(&moved.join("a.jsonl")),
        outside,
        shown_path(&own),
    ];
    assert_eq!(view.active.as_ref(), Some(&chosen[0]));
    assert_eq!(view.chosen, chosen);
    assert_eq!(view.wanted, wanted(" é ", "a == 1"));
}

/// Where a search looks stands beside it.
#[test]
fn a_session_keeps_where_a_search_looks() {
    let place = Place::new();
    let sessions = place.in_project();
    let made = make(&sessions, "a", State::default());
    let locked = open(&sessions, &made);
    let mut state = State {
        name: "a".to_owned(),
        ..with_choice(&place, Path::new("/none"))
    };
    state.view.chosen.pop();
    state.files.pop();
    state.view.places[0].search_in = Some(SearchIn::Key("a b".to_owned()));
    let shown = state.view.wanted.as_mut().expect("a search");
    shown.search_in = Some(SearchIn::Path("items[*].title".to_owned()));
    locked.change(|now| *now = state.clone());
    assert_eq!(locked.write(), Ok(()));
    drop(locked);
    let text = stored(&sessions, &made);
    let view = &text["view"];
    assert_eq!(
        view["wanted"],
        json!({"search": " é ", "searchIn": {"path": "items[*].title"}, "filter": "a == 1"})
    );
    assert_eq!(view["places"][0]["searchIn"], json!({"key": "a b"}));
    assert!(view["places"][1].get("searchIn").is_none());
    assert_eq!(open(&sessions, &made).state(), state);

    // One that cannot be read is left out, and the rest stays.
    let long = "x".repeat(crate::prefs::FILTER_MAX_BYTES + 1);
    let mut without = state;
    without.view.places[0].search_in = None;
    without.view.wanted = wanted(" é ", "a == 1");
    for odd in [
        json!(null),
        json!(1),
        json!("a"),
        json!({}),
        json!({"path": 1}),
        json!({"path": "a", "key": "b"}),
        json!({"later": "a"}),
        json!({ "path": long }),
        json!({ "key": long }),
    ] {
        let mut text = text.clone();
        text["view"]["wanted"]["searchIn"] = odd.clone();
        text["view"]["places"][0]["searchIn"] = odd.clone();
        write_state(&sessions.folder().join(&made.0), &text);
        let locked = open(&sessions, &made);
        let shown = odd.to_string().chars().take(40).collect::<String>();
        assert_eq!(locked.state().view, without.view, "{shown}");
        locked.change(|state| state.view.places[1].fraction = 0.125);
        assert_eq!(locked.write(), Ok(()));
        drop(locked);
        let again = stored(&sessions, &made);
        assert!(!again.to_string().contains("searchIn"), "{shown}");
        write_state(&sessions.folder().join(&made.0), &text);
    }
    // Without a search it says nothing.
    let mut alone = text;
    alone["view"]["wanted"]["search"] = json!("");
    alone["view"]["places"][0]
        .as_object_mut()
        .expect("a place")
        .remove("search");
    write_state(&sessions.folder().join(&made.0), &alone);
    let view = open(&sessions, &made).state().view;
    assert_eq!(view.places[0].search_in, None);
    assert_eq!(view.wanted, wanted("", "a == 1"));
}

/// What `chosen`, `wanted` and `search` are for the version before: fields that nobody knows.
#[test]
fn an_older_bigjson_keeps_them() {
    let place = Place::new();
    let sessions = place.in_project();
    let made = id("a-12345678");
    let mut state = one_file(json!({
        "key": key(1).0, "path": "./a.jsonl", "origin": {"from": "named"}
    }));
    let fields = json!({"search": " a ", "filter": "a == 1"});
    state["view"] = json!({
        "active": "./a.jsonl", "chosen2": ["./a.jsonl", {"copy": COPY}], "wanted2": fields,
        "places": [
            {"file": "./a.jsonl", "container": [], "filter": "a == 1", "fraction": 0.5,
             "search2": " a "}],
    });
    write_state(&sessions.folder().join(&made.0), &state);
    let locked = open(&sessions, &made);
    locked.change(|state| state.view.places[0].fraction = 0.25);
    assert_eq!(locked.write(), Ok(()));
    drop(locked);
    state["view"]["places"][0]["fraction"] = json!(0.25);
    assert_eq!(stored(&sessions, &made)["view"], state["view"]);
}

/// An older one keeps the files in view and what narrows them as they were, and changes the
/// rest.
#[test]
fn what_an_older_bigjson_changed_wins() {
    let place = Place::new();
    let sessions = place.in_project();
    let made = id("a-12345678");
    let files = (1..=3).zip(["a", "b", "c"]).map(|(number, name)| {
        json!({"key": key(number).0, "path": format!("./{name}.jsonl"),
               "origin": {"from": "named"}})
    });
    let mut state = small("a");
    state["files"] = files.collect();
    let whole = |name: &str, filter: &str| {
        let mut place = json!({"file": name, "container": [], "fraction": 0.5});
        if !filter.is_empty() {
            place["filter"] = json!(filter);
        }
        place
    };
    let mut list = whole("./a.jsonl", "a == 2");
    list["container"] = json!(["0", "orders"]);
    let view = json!({
        "active": "./a.jsonl", "chosen": ["./a.jsonl", "./b.jsonl"],
        "wanted": {"search": "x", "filter": "a == 1"},
        "places": [list, whole("./a.jsonl", "a == 1"), whole("./b.jsonl", "")],
    });
    // What it did to `view`, and whether both are still of the same time as the rest.
    type Step<'a> = (&'a str, &'a dyn Fn(&mut Value), bool);
    let steps: [Step; 12] = [
        ("nothing", &|_| {}, true),
        (
            "went to another place",
            &|view| view["places"][1]["fraction"] = json!(0.75),
            true,
        ),
        (
            "filtered a list inside",
            &|view| view["places"][0]["filter"] = json!("b"),
            true,
        ),
        (
            "showed a file out of view",
            &|view| view["active"] = json!("./c.jsonl"),
            false,
        ),
        // Its filter is none, and that of the files in view is another one.
        (
            "showed another file in view",
            &|view| view["active"] = json!("./b.jsonl"),
            false,
        ),
        ("shows nothing", &|view| view["active"] = Value::Null, false),
        (
            "set another filter",
            &|view| view["places"][1]["filter"] = json!("a == 2"),
            false,
        ),
        (
            "took the filter away",
            &|view| view["places"][1] = whole("./a.jsonl", ""),
            false,
        ),
        (
            "took the place away",
            &|view| drop(view["places"].as_array_mut().map(|it| it.remove(1))),
            false,
        ),
        // Both or neither, whoever has written it.
        (
            "no wanted",
            &|view| drop(view.as_object_mut().map(|it| it.remove("wanted"))),
            false,
        ),
        (
            "no chosen",
            &|view| drop(view.as_object_mut().map(|it| it.remove("chosen"))),
            false,
        ),
        (
            "without any filter",
            &|view| {
                view["places"][1] = whole("./a.jsonl", "");
                view["wanted"] = json!({"search": "x"});
            },
            true,
        ),
    ];
    for (what, step, stays) in steps {
        let mut now = view.clone();
        step(&mut now);
        state["view"] = now.clone();
        write_state(&sessions.folder().join(&made.0), &state);
        let locked = open(&sessions, &made);
        let read = locked.state().view;
        assert_eq!(read.wanted.is_some(), stays, "{what}");
        assert_eq!(read.chosen.len(), if stays { 2 } else { 0 }, "{what}");
        // The rest is as the older one has left it, and what is dropped does not come back.
        locked.change(|state| state.history.push(filter("new", false)));
        assert_eq!(locked.write(), Ok(()));
        drop(locked);
        if !stays {
            let view = now.as_object_mut().expect("an object");
            view.remove("chosen");
            view.remove("wanted");
        }
        assert_eq!(stored(&sessions, &made)["view"], now, "{what}");
    }
}

/// An older bigjson took the file out of the session, and knows nothing of the files in view.
#[test]
fn a_file_that_an_older_bigjson_closed_is_not_in_view() {
    let place = Place::new();
    let mut state = one_file(json!({
        "key": key(1).0, "path": "./a.jsonl", "origin": {"from": "named"}
    }));
    state["view"] = json!({
        "active": "./a.jsonl", "chosen": ["./gone.jsonl", "./a.jsonl"], "wanted": {},
        "places": [],
    });
    let view = opened(&place, format!("{state}\n")).expect("a state").view;
    assert_eq!(view.active.map(|active| vec![active]), Some(view.chosen));
    assert_eq!(view.wanted, wanted("", ""));
}

/// No view takes them, and a page would send them back for ever.
#[test]
fn a_search_that_is_too_long_is_not_read() {
    let place = Place::new();
    let most = crate::prefs::FILTER_MAX_BYTES;
    for (length, stays) in [(most, true), (most + 1, false)] {
        for field in ["search", "filter"] {
            let text = "x".repeat(length);
            let mut state = one_file(json!({
                "key": key(1).0, "path": "./a.jsonl", "origin": {"from": "named"}
            }));
            let mut place_entry = json!({
                "file": "./a.jsonl", "container": [], "fraction": 0.5, "search": text});
            if field == "filter" {
                place_entry["filter"] = json!(text);
            }
            state["view"] = json!({"active": "./a.jsonl", "chosen": ["./a.jsonl"],
                "wanted": {field: text}, "places": [place_entry]});
            let view = opened(&place, format!("{state}\n")).expect("a state").view;
            // Not with the texts in the message.
            assert!(view.wanted.is_some() == stays, "{field} {length}");
            assert!(view.places[0].search.is_some() == stays, "{field} {length}");
        }
    }
}

/// The files that were added last go, and with them their names among those in view.
#[test]
fn a_file_without_room_is_not_in_view() {
    let place = Place::new();
    let count = 100;
    let mut state = with_files((0..count).map(|at| named(at, format!("/data/{at}.jsonl"))));
    let paths = (0..count).map(|at| format!("/data/{at}.jsonl"));
    state.view.chosen = paths.collect();
    let content = Content::new(state, 0);
    let sessions = place.of_user();
    let copies = place.root.join("copies");
    let context = sessions.context(&copies);
    let all = content
        .fitted(context, u64::MAX)
        .expect("all fit")
        .line
        .len();
    let fitted = content.fitted(context, all as u64 / 2).expect("some fit");
    let state = fitted.content.state;
    assert!((1..count).contains(&state.files.len()));
    assert_eq!(state.view.chosen.len(), state.files.len());
}

/// The place of the file on the screen follows what narrows the files in view, in each change
/// that no page has made.
#[test]
fn the_shown_file_has_the_filter_of_all() {
    let place = Place::new();
    let sessions = place.of_user();
    let file = Path::new("/data/a.jsonl");
    let list = SessionPlace {
        container: inside(&["0", "orders"]),
        filter: Some("id > 1".to_owned()),
        ..place_in(file)
    };
    let whole = |filter: Option<&str>| SessionPlace {
        filter: filter.map(str::to_owned),
        ..place_in(file)
    };
    let staged = SessionPlace {
        stages: vec![stage(1, "b == 1")],
        stage: Some(StageId(1)),
        ..whole(Some("b == 1"))
    };
    let new = SessionPlace {
        fraction: 0.0,
        ..whole(Some("a == 1"))
    };
    let unstaged = SessionPlace {
        stage: None,
        filter: Some("a == 1".to_owned()),
        ..staged.clone()
    };
    for (number, (filter, before, after)) in [
        ("a == 1", vec![list.clone()], vec![list.clone(), new]),
        (
            "a == 1",
            vec![list.clone(), staged],
            vec![list.clone(), unstaged],
        ),
        ("", vec![whole(Some("a == 1"))], vec![whole(None)]),
        ("", vec![list.clone()], vec![list.clone()]),
    ]
    .into_iter()
    .enumerate()
    {
        let shown = shown_path(file);
        let mut state = with_files([named(1, file)]);
        state.view = SessionView {
            active: Some(shown.clone()),
            places: before,
            chosen: vec![shown],
            wanted: wanted("s", filter),
        };
        let made = make(&sessions, &format!("s{number}"), state.clone());
        state.view.places = after;
        // What it was given, and what the next run reads.
        assert_eq!(open(&sessions, &made).state().view, state.view, "{number}");
    }
}

/// The oldest places go first, and not the one that the files in view need.
#[test]
fn a_full_state_keeps_the_choice() {
    let place = Place::new();
    let sessions = place.of_user();
    let shown = "/data/0.jsonl";
    let mut state = with_files((0..100).map(|at| named(at, format!("/data/{at}.jsonl"))));
    let list = SessionPlace {
        container: inside(&["0", "orders"]),
        ..place_in(Path::new(shown))
    };
    state.name = "a".to_owned();
    state.view.places = vec![list];
    let others = (1..100).map(|at| place_in(Path::new(&format!("/data/{at}.jsonl"))));
    state.view.places.extend(others);
    state.view.places.push(SessionPlace {
        filter: Some("a == 1".to_owned()),
        ..place_in(Path::new(shown))
    });
    state.view.active = Some(shown.to_owned());
    state.view.chosen = vec![shown.to_owned()];
    state.view.wanted = wanted("s", "a == 1");
    let content = Content::new(state, 0);
    let copies = place.root.join("copies");
    let context = sessions.context(&copies);
    let all = content
        .fitted(context, u64::MAX)
        .expect("all fit")
        .line
        .len();
    let fitted = content
        .fitted(context, all as u64 * 3 / 4)
        .expect("some fit");
    assert!(fitted.refused.is_empty());
    let view = fitted.content.state.view;
    assert!(view.places.len() < 101);
    let read = Content::read(&fitted.line, context).map_err(|damaged| damaged.reason);
    assert_eq!(read.expect("it can be read").state.view, view);
    assert_eq!(view.wanted, wanted("s", "a == 1"));
}

/// A state of somebody else has the place that the files in view need more than once. Only one
/// of them comes beside the twenty.
#[test]
fn the_place_that_the_choice_needs_is_there_once() {
    let place = Place::new();
    let file = "./a.jsonl";
    let whole = json!({"file": file, "container": [], "filter": "a == 1", "fraction": 0.5});
    let lists = (0..20).map(|at| {
        json!({"file": file, "container": [at.to_string()], "fraction": 0.5,
               "stages": [{"id": 1, "text": "b == 1", "fraction": 0.5}]})
    });
    let lists: Vec<_> = lists.collect();
    let twice = vec![whole; 2];
    // Behind the lists it is one more. Before them it is one of the twenty.
    for (places, count) in [
        ([&lists[..], &twice[..]].concat(), 21),
        ([&twice[..1], &lists[..], &twice[..1]].concat(), 20),
    ] {
        let mut state = one_file(json!({
            "key": key(1).0, "path": file, "origin": {"from": "named"}
        }));
        state["view"] = json!({"active": file, "chosen": [file],
            "wanted": {"filter": "a == 1"}, "places": places});
        let view = opened(&place, format!("{state}\n")).expect("a state").view;
        assert_eq!(view.places.len(), count);
        let whole = view.places.iter().filter(|it| it.container.0.is_empty());
        assert_eq!(whole.count(), 1);
        assert_eq!(view.wanted, wanted("", "a == 1"));
    }
}
