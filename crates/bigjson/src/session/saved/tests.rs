//! What a page shows, and the trees of stages that go with it.

use bigjson_core::limits::{QUERY_MAX_BYTES, SCHEMA_MAX_BYTES, VIOLATION_KIND_ASKED_MAX_BYTES};
use tempfile::TempDir;

use super::*;
use crate::browse::Access;
use crate::folders::Folders;
use crate::protocol::{
    FileKind, PathStep, RecordId, SchemaShow, SearchIn, SessionAnchor, SessionCheck, SessionStage,
    SessionWanted, StageId, ViewKind,
};
use crate::saved_sessions::{Origin, SavedSessions};
use crate::server::testing::runtime;

const PATIENCE: Duration = Duration::from_secs(20);

/// Opens a gate at the end, also after a failure: a thread would wait for ever.
struct OpenAtEnd(Gate);

impl Drop for OpenAtEnd {
    fn drop(&mut self) {
        self.0.open();
    }
}

fn wait_until(what: &str, is_so: impl Fn() -> bool) {
    let until = std::time::Instant::now() + PATIENCE;
    while !is_so() {
        assert!(std::time::Instant::now() < until, "{what}: not in time");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The open files of nobody but this test, with a session. Inside a runtime.
fn with_session(folder: &TempDir) -> (Files, Arc<Current>) {
    let hooks = Hooks {
        no_watcher: true,
        ..Hooks::default()
    };
    let folders = Folders::under(&folder.path().join("data"), folder.path());
    let access = Access::new(&folders);
    let sessions = SavedSessions::new(&folders, None).expect("a folder");
    let locked = sessions.create("a", State::default()).expect("a session");
    let (notices, _) = tokio::sync::mpsc::unbounded_channel();
    let current = Arc::new(Current::new(locked, None, None, &hooks, notices));
    let files = Files::new(folders, access, true, Work::new(), hooks);
    files.restore(&current);
    (files, current)
}

/// Puts files into the state that are not open.
fn has_files(current: &Current, paths: &[&str]) {
    current.locked().change(|state| {
        for path in paths {
            state.files.push(SavedFile {
                key: FileKey::random().expect("a key"),
                place: FilePlace::Path(path.into()),
                kind: None,
                origin: Origin::Named,
                is_held: false,
                is_link: false,
                indexed: Vec::new(),
            });
        }
    });
}

/// A list of a document, by its name. An empty one is the document itself.
fn list(name: &str) -> ContainerPath {
    let steps = ["0", name].map(|step| PathStep::Key(step.to_owned()));
    ContainerPath(if name.is_empty() {
        Vec::new()
    } else {
        steps.into()
    })
}

fn place_in(file: &str, name: &str) -> SessionPlace {
    SessionPlace {
        file: file.to_owned(),
        container: list(name),
        filter: None,
        query: None,
        anchor: None,
        fraction: 0.0,
        stages: Vec::new(),
        stage: None,
        check: None,
        search: None,
        search_in: None,
    }
}

fn stage(id: u32) -> SessionStage {
    SessionStage {
        id: StageId(id),
        parent: None,
        name: None,
        text: format!("a == {id}"),
        rest: false,
        anchor: Some(anchor()),
        fraction: 0.25,
    }
}

fn anchor() -> SessionAnchor {
    SessionAnchor {
        id: RecordId("8".to_owned()),
        line: 0,
        px: 0.0,
    }
}

/// A place with everything that a tree brings along.
fn with_tree(file: &str, name: &str) -> SessionPlace {
    SessionPlace {
        filter: Some("b == 1".to_owned()),
        anchor: Some(anchor()),
        fraction: 0.5,
        stages: vec![stage(1), stage(2)],
        stage: Some(StageId(2)),
        ..place_in(file, name)
    }
}

fn view(places: Vec<SessionPlace>) -> SessionView {
    SessionView {
        active: None,
        places,
        chosen: Vec::new(),
        wanted: None,
    }
}

fn open_at(paths: &[&str]) -> HashSet<String> {
    paths.iter().map(|&path| path.to_owned()).collect()
}

fn places(current: &Current) -> Vec<SessionPlace> {
    current.locked().state().view.places
}

/// The files and lists of the places, in their order.
fn lists(current: &Current) -> Vec<(String, ContainerPath)> {
    let places = places(current).into_iter();
    places.map(|place| (place.file, place.container)).collect()
}

const X: &str = "/data/x.json";
const Y: &str = "/data/y.json";

#[test]
fn a_save_adds_no_place_to_the_message() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let (files, current) = with_session(&folder);
    has_files(&current, &[X, Y]);
    let first = SessionPlace {
        fraction: 0.75,
        ..place_in(X, "")
    };
    let of_x = [first, place_in(X, "users"), with_tree(X, "orders")];
    let before = view(of_x.to_vec());
    current.locked().change(|state| state.view = before);

    // Of X, the message says nothing.
    let of_y = place_in(Y, "");
    let open = || open_at(&[X, Y]);
    let show = |number, places| {
        let trees = KnownTrees::default();
        current.show(number, view(places), open(), trees, Vec::new());
    };
    show(1, vec![of_y.clone()]);
    let expected: Vec<_> = [of_y.clone()].into_iter().chain(of_x.clone()).collect();
    assert_eq!(places(&current), expected);

    // It names the first list only. Another tab can have made the tree in `orders`.
    let new = SessionPlace {
        fraction: 0.125,
        ..place_in(X, "")
    };
    show(2, vec![new.clone()]);
    // The order counts only within a file.
    assert_eq!(places(&current), [new, of_y, of_x[2].clone()]);
    files.stop();
}

#[test]
fn a_tree_without_a_place_gets_one() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let (files, current) = with_session(&folder);
    has_files(&current, &[X, Y]);
    let known = |file: &str| {
        let tree = vec![Stage::from(stage(1))];
        // One that is empty needs no place.
        let trees = [("orders", tree), ("users", Vec::new())];
        KnownTrees::of(trees.map(|(name, tree)| ((file.to_owned(), list(name)), tree)))
    };
    let show = |number, places, trees| {
        current.show(number, view(places), open_at(&[X, Y]), trees, Vec::new());
    };
    let named = |places: &[(&str, &str)]| -> Vec<_> {
        let places = places.iter();
        places
            .map(|(file, name)| ((*file).to_owned(), list(name)))
            .collect()
    };
    let of_x = || vec![place_in(X, "items"), place_in(X, "")];
    show(1, of_x(), known(X));
    let expected = [(X, "items"), (X, ""), (X, "orders")];
    assert_eq!(lists(&current), named(&expected));

    // Of Y there is no place at all: the file itself is what it shows.
    show(2, of_x(), known(Y));
    let expected = [(X, "items"), (X, ""), (Y, ""), (Y, "orders")];
    let mut found = lists(&current);
    found.retain(|(file, list)| file != X || *list != self::list("orders"));
    assert_eq!(found, named(&expected));

    // The tree of a file that the session does not have.
    show(3, of_x(), known("/data/other.json"));
    assert!(
        lists(&current)
            .iter()
            .all(|(file, _)| file == X || file == Y)
    );
    files.stop();
}

/// Which of them have no room must not change from save to save.
#[test]
fn trees_without_a_place_come_in_a_firm_order() {
    let names: Vec<String> = (10..40).map(|number| format!("list {number}")).collect();
    let trees = names.iter().rev().map(|name| {
        let tree = vec![Stage::from(stage(1))];
        ((X.to_owned(), list(name)), tree)
    });
    let mut places = Vec::new();
    KnownTrees::of(trees).add_missing(&mut places);
    let found: Vec<_> = places.into_iter().map(|place| place.container).collect();
    let expected = names.iter().map(|name| list(name));
    let expected: Vec<_> = [list("")].into_iter().chain(expected).collect();
    assert_eq!(found, expected);
}

/// While a file is read again, the hub has its lists at their new places before the state
/// has them. A save in between would bring both together.
#[test]
fn a_reload_and_a_save_take_turns() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("a.json");
    fs::write(&path, r#"{"orders":[1,2]}"#).expect("a file");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let (files, current) = with_session(&folder);
    let kind = Some(FileKind::Json);
    let file = files.open(&path, kind).expect("it opens");
    let shown = shown_path(file.path());
    // The first step of a member is the place of its record.
    let orders = |text: &str| {
        let at = text.find("\"orders\"").expect("the member");
        ContainerPath(vec![PathStep::Key(at.to_string())])
    };
    let old = orders(r#"{"orders":[1,2]}"#);
    let new_text = r#"{"more":true,"orders":[1,2]}"#;
    let place = SessionPlace {
        container: old.clone(),
        ..with_tree(&shown, "")
    };
    let names = || file.names_of(&old, &Cancel::new());
    wait_until("the index", || names().is_some());
    let names = names().expect("it is there");
    assert_eq!(names, ["orders"]);
    current.locked().change(|state| {
        state.view.places = vec![place_in(&shown, ""), place];
        state.named.push(NamedContainer {
            file: file.key().expect("a key"),
            container: old,
            names,
        });
    });

    let gate = Gate::new();
    current.hold_at(Gates {
        reload: Some(gate.clone()),
        ..Gates::default()
    });
    fs::write(&path, new_text).expect("a file");
    std::thread::scope(|scope| {
        let _open = OpenAtEnd(gate.clone());
        let reload = scope.spawn(|| {
            let _entered = runtime.enter();
            files.reload(file.id(), None).expect("it is read again");
        });
        wait_until("the reload at the gate", || gate.waiting() == 1);
        let top = SessionPlace {
            fraction: 0.125,
            ..place_in(&shown, "")
        };
        let save = scope.spawn(|| {
            let tab = files.hub().add_tab().expect("it runs");
            let asked = Asked {
                files: &files,
                work: files.work(),
                tab: &tab,
                cancel: &Cancel::new(),
                number: files.number_of_view(),
            };
            let request = SessionSave {
                session: None,
                view: view(vec![top]),
            };
            runtime.block_on(keep_view(asked, request))
        });
        wait_until("the save behind the reload", || current.waits() == 1);
        let before = places(&current);
        assert_eq!(before[0].fraction, 0.0, "it was saved in between");
        gate.open();
        reload.join().expect("no panic");
        save.join().expect("no panic").expect("it is saved");
    });
    let now = places(&current);
    assert_eq!((now.len(), now[0].fraction), (2, 0.125));
    assert_eq!(now[1].container, orders(new_text));
    assert_eq!(now[1].stages.len(), 2);
    files.stop();
}

/// What a message says of a file is about the one that was open when it came.
#[test]
fn a_file_that_was_opened_again_is_another_one() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let (x, y) = (folder.path().join("x.json"), folder.path().join("y.json"));
    for path in [&x, &y] {
        fs::write(path, r#"{"orders":[1,2]}"#).expect("a file");
    }
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let (files, current) = with_session(&folder);
    let kind = Some(FileKind::Json);
    let file = files.open(&x, kind).expect("it opens");
    let other = files.open(&y, kind).expect("it opens");
    let [of_x, of_y] = [&file, &other].map(|file| shown_path(file.path()));
    let orders = ContainerPath(vec![PathStep::Key("1".to_owned())]);
    let request = SessionSave {
        session: None,
        view: view(vec![
            place_in(&of_x, ""),
            SessionPlace {
                container: orders.clone(),
                ..with_tree(&of_x, "")
            },
            place_in(&of_y, ""),
        ]),
    };
    let gate = Gate::new();
    current.hold_at(Gates {
        save: Some(gate.clone()),
        ..Gates::default()
    });
    let tab = files.hub().add_tab().expect("it runs");
    let new = std::thread::scope(|scope| {
        let _open = OpenAtEnd(gate.clone());
        let save = scope.spawn(|| {
            let asked = Asked {
                files: &files,
                work: files.work(),
                tab: &tab,
                cancel: &Cancel::new(),
                number: files.number_of_view(),
            };
            runtime.block_on(keep_view(asked, request))
        });
        wait_until("the save at the names", || gate.waiting() == 1);
        files.close(file.id()).expect("it is open");
        let new = files.open(&x, kind).expect("it opens");
        gate.open();
        save.join().expect("no panic").expect("it is saved");
        new
    });
    assert_ne!(new.id(), file.id());
    assert_eq!(lists(&current), [(of_y, ContainerPath(Vec::new()))]);
    assert_eq!(current.locked().state().named, []);
    assert_eq!(files.hub().trees.get(new.id(), &orders), None);
    files.stop();
}

#[test]
fn a_dropped_tree_is_told_once() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let (files, current) = with_session(&folder);
    has_files(&current, &[X]);
    let names: Vec<String> = (0..21).map(|number| format!("list {number}")).collect();
    let mut told = Vec::new();
    for number in 1..=3 {
        let of_x = names.iter().map(|name| SessionPlace {
            // A new place each time, so that there is something to write.
            fraction: 0.25 * number as f64,
            ..with_tree(X, name)
        });
        let trees = KnownTrees::default();
        let (view, open) = (view(of_x.collect()), open_at(&[X]));
        current.show(number, view, open, trees, Vec::new());
        told.extend(current.write());
        let left: Vec<_> = lists(&current).into_iter().map(|(_, list)| list).collect();
        let first: Vec<_> = names[..20].iter().map(|name| list(name)).collect();
        assert_eq!(left, first);
    }
    let told: Vec<_> = told.iter().map(|it| (it.code(), it.message())).collect();
    let sentence = "The session has no room for the stages of 1 list in /data/x.json. They are gone \
                    when you close the file, leave the session or end bigjson.";
    assert_eq!(told, [(ErrorCode::TooLarge, sentence)]);
    files.stop();
}

/// A list with a filter of 1 MiB in which each character takes six bytes in JSON.
fn heavy(name: &str) -> SessionPlace {
    SessionPlace {
        filter: Some("\u{b}".repeat(1 << 20)),
        fraction: 0.5,
        ..place_in(X, name)
    }
}

/// What a message had no room for is not gone because a page does not name it.
#[test]
fn a_place_that_no_page_was_told_of_stays() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let (files, current) = with_session(&folder);
    has_files(&current, &[X]);
    let names: Vec<String> = (0..8).map(|number| format!("list {number}")).collect();
    let all: Vec<_> = names.iter().map(|name| heavy(name)).collect();
    let save = |number, places: Vec<SessionPlace>| {
        let trees = KnownTrees::default();
        current.show(number, view(places), open_at(&[X]), trees, Vec::new());
    };
    save(1, all.clone());
    let sent = current.session_to_send(&[]).view.places;
    assert!(sent == all[..6], "{} were sent", sent.len());
    assert!(places(&current) == all);
    // The page has moved in the first list, and the others are not worth a word to it.
    let moved = SessionPlace {
        fraction: 0.75,
        ..place_in(X, "list 0")
    };
    save(2, vec![moved.clone()]);
    assert!(places(&current) == [std::slice::from_ref(&moved), &all[6..]].concat());
    // One that a page names is as it says, and then it can go.
    save(3, vec![place_in(X, "list 6"), moved.clone()]);
    let expected = [place_in(X, "list 6"), moved.clone(), all[7].clone()];
    assert!(places(&current) == expected);
    save(4, vec![moved.clone()]);
    assert!(places(&current) == [moved, all[7].clone()]);
    files.stop();
}

/// The page asks for the stages of such a list, and not for where they were left.
#[test]
fn a_page_that_knows_no_anchors_takes_none_away() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let (files, current) = with_session(&folder);
    has_files(&current, &[X]);
    let save = |number, place: SessionPlace| {
        let trees = KnownTrees::default();
        current.show(number, view(vec![place]), open_at(&[X]), trees, Vec::new());
    };
    save(1, with_tree(X, "orders"));
    let mut place = with_tree(X, "orders");
    place.stages[0].anchor = None;
    place.stages[0].fraction = 0.0;
    place.stages[1].fraction = 0.75;
    save(2, place.clone());
    place.stages[0] = stage(1);
    assert_eq!(places(&current), [place]);
    files.stop();
}

/// Its files take room too, and more of it than their paths have characters.
#[test]
fn the_files_leave_the_rest_of_a_message_to_the_view() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let (files, current) = with_session(&folder);
    let odd: Vec<_> = (0..500)
        .map(|number| format!("/{}{number}", "\u{1}".repeat(3_300)))
        .collect();
    has_files(
        &current,
        &odd.iter().map(|path| &**path).collect::<Vec<_>>(),
    );
    let state = current.locked().state();
    for file in &state.files {
        let why = Failure::said(ErrorCode::NotFound, Text::data("There is no such file"));
        current.is_missing(file, why);
    }
    let many = (0..8).map(|number| SessionPlace {
        file: odd[0].clone(),
        ..heavy(&format!("list {number}"))
    });
    let many: Vec<_> = many.collect();
    current
        .locked()
        .change(|state| state.view.places = many.clone());
    let sent = current.session_to_send(&[]);
    assert_eq!(sent.missing.len(), 500);
    let bytes = serde_json::to_string(&sent).expect("JSON").len() as u64;
    assert!(bytes < MESSAGE_MAX_BYTES, "{bytes}");
    assert!(bytes > MESSAGE_MAX_BYTES - 8 * MIB, "{bytes}");
    assert!(sent.view.places.len() < 5, "{}", sent.view.places.len());
    assert!(places(&current) == many);

    // And the open files, which stand in `hello` beside it.
    let open: Vec<_> = (0..500)
        .map(|number| OpenFile {
            id: FileId(number),
            path: odd[0].clone(),
            name: "a".to_owned(),
            kind: FileKind::Json,
            holds: ViewKind::List,
            size: 1,
            pending: 0,
            records: None,
            input: None,
            indexes: None,
            moved: None,
        })
        .collect();
    let fewer = current.session_to_send(&open);
    let bytes = |what: &dyn Fn() -> String| what().len() as u64;
    let all = bytes(&|| serde_json::to_string(&fewer).expect("JSON"))
        + bytes(&|| serde_json::to_string(&open).expect("JSON"));
    // The rest of a message has its room, too.
    assert!(all <= MESSAGE_MAX_BYTES - MIB, "{all}");
    assert!(fewer.view.places.len() < sent.view.places.len());
    files.stop();
}

/// A message says more than the files and the session.
#[test]
fn the_rest_of_a_message_has_room() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let (files, current) = with_session(&folder);
    has_files(&current, &[X]);
    let mut all: Vec<_> = (0..6).map(|at| heavy(&format!("list {at}"))).collect();
    let last = usize::try_from(MESSAGE_MAX_BYTES - 36 * MIB - MIB / 2).expect("small");
    all.push(SessionPlace {
        filter: Some("a".repeat(last)),
        ..place_in(X, "last")
    });
    current
        .locked()
        .change(|state| state.view.places = all.clone());
    let whole = serde_json::to_string(&current.open_session()).expect("JSON");
    assert!((whole.len() as u64) < MESSAGE_MAX_BYTES, "{}", whole.len());
    let sent = current.session_to_send(&[]).view.places;
    assert!(sent == all[..6], "{}", sent.len());
    files.stop();
}

/// A copy of which the session has one of its own is open at another path than the state says.
/// The pages know that one, and the message leaves out places by it.
#[test]
fn a_place_of_a_file_that_is_open_elsewhere_stays() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let (files, current) = with_session(&folder);
    has_files(&current, &[X]);
    let elsewhere = "/elsewhere/x.json";
    let key = current.locked().state().files[0].key.clone();
    current.is_open_at(&key, Path::new(elsewhere));
    let all: Vec<_> = (0..8).map(|at| heavy(&format!("list {at}"))).collect();
    current
        .locked()
        .change(|state| state.view.places = all.clone());
    let sent = current.session_to_send(&[]).view.places;
    assert!(sent.len() < 8 && sent.iter().all(|place| place.file == elsewhere));
    let moved = SessionPlace {
        file: elsewhere.to_owned(),
        ..place_in(X, "list 0")
    };
    let trees = KnownTrees::default();
    current.show(
        1,
        view(vec![moved]),
        open_at(&[elsewhere]),
        trees,
        Vec::new(),
    );
    let expected = [&[place_in(X, "list 0")], &all[sent.len()..]].concat();
    assert!(places(&current) == expected);
    files.stop();
}

/// No export takes such a query, and a state would keep it for ever. What else the page shows is
/// kept all the same.
#[test]
fn a_query_that_is_too_long_is_not_saved() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("a.json");
    fs::write(&path, "[1,2]").expect("a file");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let (files, current) = with_session(&folder);
    let file = files.open(&path, None).expect("it opens");
    let shown = shown_path(file.path());
    let save = |query: String| {
        let tab = files.hub().add_tab().expect("it runs");
        let asked = Asked {
            files: &files,
            work: files.work(),
            tab: &tab,
            cancel: &Cancel::new(),
            number: files.number_of_view(),
        };
        let long = SessionPlace {
            query: Some(query),
            ..place_in(&shown, "")
        };
        // One that is fine before it.
        let request = SessionSave {
            session: None,
            view: view(vec![place_in(&shown, "users"), long]),
        };
        runtime.block_on(keep_view(asked, request))
    };
    // The queries of the state, as their lengths.
    let kept = || {
        let places = places(&current).into_iter();
        let lengths = places.map(|place| place.query.map(|query| query.len()));
        lengths.collect::<Vec<_>>()
    };
    let most = usize::try_from(QUERY_MAX_BYTES).expect("it fits");

    assert_eq!(save("x".repeat(most + 1)), Ok(()));
    assert_eq!(kept(), [None, None]);
    assert_eq!(save("x".repeat(most)), Ok(()));
    assert_eq!(kept(), [None, Some(most)]);
    assert_eq!(save("y".repeat(most + 1)), Ok(()));
    assert_eq!(kept(), [None, None]);
    files.stop();
}

// ------------------------------------------------------------------- checks

/// A place with a check that has a schema of the user.
fn with_check(file: &str, name: &str, schema: String) -> SessionPlace {
    SessionPlace {
        filter: Some("a == 1".to_owned()),
        fraction: 0.5,
        check: Some(SessionCheck {
            on: true,
            schema: Some(schema),
            show: SchemaShow::Violations,
            kind: Some("a · type".to_owned()),
        }),
        ..place_in(file, name)
    }
}

#[test]
fn a_check_that_is_too_long_is_not_saved() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("a.json");
    fs::write(&path, "[1,2]").expect("a file");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let (files, current) = with_session(&folder);
    let file = files.open(&path, None).expect("it opens");
    let shown = shown_path(file.path());
    let text = |bytes: usize| Some("x".repeat(bytes));
    let schema = usize::try_from(SCHEMA_MAX_BYTES).expect("it fits");
    let kind = VIOLATION_KIND_ASKED_MAX_BYTES;
    for (schema, kind, is_kept) in [
        (text(schema), text(kind), true),
        (text(schema + 1), None, false),
        (None, text(kind + 1), false),
    ] {
        let check = SessionCheck {
            on: true,
            schema,
            show: SchemaShow::Matches,
            kind,
        };
        let place = SessionPlace {
            check: Some(check),
            ..with_check(&shown, "", String::new())
        };
        let tab = files.hub().add_tab().expect("it runs");
        let asked = Asked {
            files: &files,
            work: files.work(),
            tab: &tab,
            cancel: &Cancel::new(),
            number: files.number_of_view(),
        };
        let request = SessionSave {
            session: None,
            view: view(vec![place.clone()]),
        };
        assert_eq!(runtime.block_on(keep_view(asked, request)), Ok(()));
        let check = place.check.clone().filter(|_| is_kept);
        assert!(places(&current) == [SessionPlace { check, ..place }]);
    }
    files.stop();
}

/// What a message has no room for goes from it with its schema, and stays in the session.
#[test]
fn a_schema_that_no_page_was_told_of_stays() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let (files, current) = with_session(&folder);
    has_files(&current, &[X]);
    // Six bytes for each character in JSON.
    let schema = || "\u{b}".repeat(1 << 20);
    let all: Vec<_> = (0..8)
        .map(|number| with_check(X, &format!("list {number}"), schema()))
        .collect();
    let save = |number, places: Vec<SessionPlace>| {
        let trees = KnownTrees::default();
        current.show(number, view(places), open_at(&[X]), trees, Vec::new());
    };
    save(1, all.clone());
    let sent = current.session_to_send(&[]).view.places;
    assert!(sent == all[..6], "{} were sent", sent.len());
    // The page sends back what it got.
    save(2, sent);
    assert!(places(&current) == all);
    assert_eq!(current.write(), []);
    let id = current.locked().id().clone();
    files.stop();
    drop((files, current));
    let folders = Folders::under(&folder.path().join("data"), folder.path());
    let sessions = SavedSessions::new(&folders, None).expect("a folder");
    let again = sessions.open(&id).expect("nobody has it");
    assert!(again.state().view.places == all);
}

#[test]
fn a_check_goes_with_its_list() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("a.json");
    let old_text = r#"{"orders":[1,2]}"#;
    fs::write(&path, old_text).expect("a file");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let (files, current) = with_session(&folder);
    let file = files.open(&path, None).expect("it opens");
    let shown = shown_path(file.path());
    let orders = |text: &str| {
        let at = text.find("\"orders\"").expect("the member");
        ContainerPath(vec![PathStep::Key(at.to_string())])
    };
    let names = || file.names_of(&orders(old_text), &Cancel::new());
    wait_until("the index", || names().is_some());
    let names = names().expect("it is there");
    let itself = with_check(&shown, "", "true".to_owned());
    let inside = SessionPlace {
        container: orders(old_text),
        ..with_check(&shown, "", "false".to_owned())
    };
    let has_places = |places: Vec<SessionPlace>, container: ContainerPath| {
        current.locked().change(|state| {
            state.view.places = places;
            state.named = vec![NamedContainer {
                file: file.key().expect("a key"),
                container,
                names: names.clone(),
            }];
        });
    };
    has_places(vec![itself.clone(), inside.clone()], orders(old_text));

    // The list has moved.
    let new_text = r#"{"more":true,"orders":[1,2]}"#;
    fs::write(&path, new_text).expect("a file");
    files.reload(file.id(), None).expect("it is read again");
    let moved = SessionPlace {
        container: orders(new_text),
        ..inside
    };
    assert_eq!(places(&current), [itself.clone(), moved]);
    // It is gone, and the file is not.
    fs::write(&path, r#"{"more":true}"#).expect("a file");
    files.reload(file.id(), None).expect("it is read again");
    assert_eq!(places(&current), std::slice::from_ref(&itself));
    // Other records.
    let other = Some(FileKind::Jsonl);
    files.reload(file.id(), other).expect("it is read again");
    let expected = SessionPlace {
        check: None,
        ..itself
    };
    assert_eq!(places(&current), [expected]);
    files.stop();
}

// ----------------------------------------------------------- the files in view

/// The files in view, and what narrows them.
fn choice(current: &Current) -> (Vec<String>, Option<Box<SessionWanted>>) {
    let view = current.locked().state().view;
    (view.chosen, view.wanted)
}

fn wanted(search: &str, filter: &str) -> Option<Box<SessionWanted>> {
    Some(Box::new(SessionWanted {
        search: search.to_owned(),
        search_in: None,
        filter: filter.to_owned(),
    }))
}

/// Each file once, and none that is not open. The names are those that the page knows, also in
/// what it gets back.
#[test]
fn a_page_names_the_files_in_view() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let (files, current) = with_session(&folder);
    has_files(&current, &[X, Y, "/data/missing.json"]);
    let elsewhere = "/elsewhere/x.json";
    let key = current.locked().state().files[0].key.clone();
    current.is_open_at(&key, Path::new(elsewhere));
    let names = [Y, elsewhere, Y, "/data/missing.json", "/none.json"];
    let shown = SessionView {
        active: Some(Y.to_owned()),
        chosen: names.map(str::to_owned).into(),
        wanted: wanted(" a", "b == 1"),
        ..view(Vec::new())
    };
    let open = open_at(&[Y, elsewhere]);
    current.show(1, shown, open.clone(), KnownTrees::default(), Vec::new());
    let expected = (vec![Y.to_owned(), X.to_owned()], wanted(" a", "b == 1"));
    assert_eq!(choice(&current), expected);
    let sent = current.open_session().view;
    assert_eq!(sent.chosen, [Y, elsewhere]);
    assert_eq!(sent.wanted, expected.1);

    // It is out of the session, and the other one stays in view.
    current.take_out(&[key]);
    assert_eq!(choice(&current), (vec![Y.to_owned()], expected.1));
    // A page of before says nothing of both.
    current.show(2, view(Vec::new()), open, KnownTrees::default(), Vec::new());
    assert_eq!(choice(&current), (Vec::new(), None));
    files.stop();
}

/// No view takes such a search, and a state would keep it for ever.
#[test]
fn a_search_that_is_too_long_is_not_saved() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("a.json");
    fs::write(&path, "[1,2]").expect("a file");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let (files, current) = with_session(&folder);
    let file = files.open(&path, None).expect("it opens");
    let shown = shown_path(file.path());
    let long = |more: usize| "x".repeat(prefs::FILTER_MAX_BYTES + more);
    for (search, filter, stays) in [
        (long(0), long(0), true),
        (long(1), String::new(), false),
        (String::new(), long(1), false),
    ] {
        let tab = files.hub().add_tab().expect("it runs");
        let asked = Asked {
            files: &files,
            work: files.work(),
            tab: &tab,
            cancel: &Cancel::new(),
            number: files.number_of_view(),
        };
        let place = SessionPlace {
            search: Some(search.clone()),
            ..place_in(&shown, "")
        };
        let request = SessionSave {
            session: None,
            view: SessionView {
                wanted: wanted(&search, &filter),
                ..view(vec![place])
            },
        };
        assert_eq!(runtime.block_on(keep_view(asked, request)), Ok(()));
        // Not with the texts in the message.
        assert!(choice(&current).1.is_some() == stays);
        let kept = places(&current)[0].search.clone();
        assert!(kept == Some(search).filter(|search| search.len() <= prefs::FILTER_MAX_BYTES));
    }
    files.stop();
}

/// Where a search looks: a page would send one that no view takes back for ever.
#[test]
fn a_place_keeps_only_a_sound_value_to_search() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("a.json");
    fs::write(&path, "[1,2]").expect("a file");
    let runtime = runtime().expect("a runtime");
    let _entered = runtime.enter();
    let (files, current) = with_session(&folder);
    let file = files.open(&path, None).expect("it opens");
    let shown = shown_path(file.path());
    let long = |more: usize| "x".repeat(prefs::FILTER_MAX_BYTES + more);
    for (search, field, stays) in [
        (Some("a"), long(0), true),
        (Some("a"), long(1), false),
        (None, "b".to_owned(), false),
    ] {
        let tab = files.hub().add_tab().expect("it runs");
        let asked = Asked {
            files: &files,
            work: files.work(),
            tab: &tab,
            cancel: &Cancel::new(),
            number: files.number_of_view(),
        };
        let place = SessionPlace {
            search: search.map(str::to_owned),
            search_in: Some(SearchIn::Path(field)),
            ..place_in(&shown, "")
        };
        let request = SessionSave {
            session: None,
            view: view(vec![place]),
        };
        assert_eq!(runtime.block_on(keep_view(asked, request)), Ok(()));
        let kept = &places(&current)[0];
        assert_eq!(kept.search.as_deref(), search);
        // Not with the text in the message.
        assert!(kept.search_in.is_some() == stays);
    }
    files.stop();
}
