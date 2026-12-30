//! Making, renaming, duplicating and deleting, and what lies beside sessions.

use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

use super::*;

const COPY: &str = "0123456789abcdef0123456789abcdef.jsonl";
const NONE: [String; 0] = [];

fn copied(number: usize, origin: Origin) -> SavedFile {
    SavedFile {
        place: FilePlace::Copy(COPY.to_owned()),
        origin,
        ..named(number, "/")
    }
}

/// A session with a file, a copy, an index and a history. It is closed.
fn rich(sessions: &SavedSessions, name: &str) -> SessionId {
    let files = [named(1, "/data/a.jsonl"), copied(2, Origin::Pipe)];
    let made = make(sessions, name, with_files(files));
    let folder = sessions.folder().join(&made.0);
    write(&folder.join("copies").join(COPY), "[1]\n");
    write(&folder.join("copies").join(format!("{COPY}.name")), "stdin");
    let index = folder.join("indexes").join(key(1).0);
    write(&index.join("0123456789abcdef.index"), "an index");
    let locked = open(sessions, &made);
    let active = shown_path(&folder.join("copies").join(COPY));
    locked.change(|state| {
        state.view.places = vec![place_in(Path::new(&active))];
        state.view.active = Some(active);
        state.history = vec![filter("a", true)];
        state.files[0].indexed = vec![IndexedFields {
            container: ContainerPath(vec![PathStep::Key("0".to_owned())]),
            fields: vec!["level".to_owned()],
        }];
        state.named = vec![NamedContainer {
            file: key(1),
            container: ContainerPath(vec![PathStep::Key("0".to_owned())]),
            names: vec!["orders".to_owned()],
        }];
    });
    drop(locked);
    made
}

#[test]
fn other_folders_are_not_sessions() {
    let place = Place::new();
    let folder = place.project().join("sessions");
    for path in [
        "src/main.rs",
        ".git/config",
        "x-12345678/notes.txt",
        "y-12345678",
    ] {
        write(&folder.join(path), "mine");
    }
    write_state(&folder.join("Z-12345678"), &small("Z"));
    write_state(&folder.join("src"), &small("src"));
    fs::create_dir_all(folder.join("w-12345678").join(STATE_FILE)).expect("a folder");
    let others = everything(&folder);
    // Not on macOS and Windows, where `Z` is the same folder.
    let is_same = folder.join("z-12345678").exists();
    if !is_same {
        write_state(&folder.join("z-12345678"), &small("z"));
    }
    let left = || -> Vec<_> {
        let all = everything(&folder).into_iter();
        all.filter(|(path, _)| !path.starts_with("z-12345678") && path != Path::new(".gitignore"))
            .collect()
    };

    let sessions = place.in_project();
    assert_eq!(left(), others);
    if !is_same {
        assert_eq!(ids(&sessions), ["z-12345678"]);
    }
    for name in [
        "x-12345678",
        "y-12345678",
        "w-12345678",
        "Z-12345678",
        "src",
        ".git",
    ] {
        let name = id(name);
        let missing = Some(ErrorCode::NotFound);
        assert_eq!(code(sessions.open(&name)), missing);
        assert_eq!(code(sessions.rename(&name, "a")), missing);
        assert_eq!(code(sessions.duplicate(&name, "a")), missing);
        assert_eq!(code(sessions.delete(&name)), missing);
        assert_eq!(left(), others);
    }
    assert_eq!(sessions.find("src"), Ok(None));
    let made = make(&sessions, "src", State::default());
    sessions.rename(&made, "x").expect("it is renamed");
    let copy = sessions.duplicate(&made, "y").expect("a session");
    sessions.delete(&made).expect("it is deleted");
    sessions.delete(&copy).expect("it is deleted");
    assert_eq!(left(), others);
}

#[test]
fn deleting_leaves_what_is_not_ours() {
    let place = Place::new();
    let sessions = place.in_project();
    let folder = sessions.folder().to_owned();
    let made = rich(&sessions, "a");
    write(&folder.join(&made.0).join("notes.txt"), "mine");
    write(&folder.join(&made.0).join("more/notes.txt"), "mine");
    sessions.delete(&made).expect("it is deleted");
    assert_eq!(ids(&sessions), NONE);
    let left = names_in(&folder);
    let left: Vec<_> = left.iter().filter(|name| *name != ".gitignore").collect();
    assert_eq!(left.len(), 1);
    assert!(left[0].starts_with(".deleted-"), "{left:?}");
    assert_eq!(names_in(&folder.join(left[0])), ["more", "notes.txt"]);

    // One without anything else is gone as a whole.
    let made = rich(&sessions, "b");
    let before = names_in(&folder).len();
    sessions.delete(&made).expect("it is deleted");
    assert_eq!(names_in(&folder).len(), before - 1);

    for name in [".deleted-12345678", ".deleted-87654321", ".deleted-mine"] {
        write_state(&folder.join(name), &small("a"));
        write(&folder.join(name).join("copies").join(COPY), "1");
        write(&folder.join(name).join("lock"), "");
    }
    write(&folder.join(".deleted-12345678/notes.txt"), "mine");
    let mine = everything(&folder.join(".deleted-mine"));
    let sessions = place.in_project();
    assert_eq!(names_in(&folder.join(".deleted-12345678")), ["notes.txt"]);
    assert!(!folder.join(".deleted-87654321").exists());
    assert_eq!(everything(&folder.join(".deleted-mine")), mine);
    assert_eq!(ids(&sessions), NONE);
}

#[test]
fn a_project_keeps_values_out_of_git() {
    let place = Place::new();
    let text = "*/indexes/\n*/copies/\n*/lock\n";
    let ignored = |sessions: &SavedSessions| sessions.folder().join(".gitignore");

    let sessions = place.in_project();
    assert!(!ignored(&sessions).exists());
    make(&sessions, "a", State::default());
    assert_eq!(
        fs::read_to_string(ignored(&sessions)).ok().as_deref(),
        Some(text)
    );

    let sessions = place.at(&place.root.join("second"));
    fs::write(ignored(&sessions), "mine").expect("a file");
    make(&sessions, "a", State::default());
    assert_eq!(
        fs::read_to_string(ignored(&sessions)).ok().as_deref(),
        Some("mine")
    );

    #[cfg(unix)]
    {
        let sessions = place.at(&place.root.join("third"));
        let end = place.root.join("nothing");
        std::os::unix::fs::symlink(&end, ignored(&sessions)).expect("a link");
        make(&sessions, "a", State::default());
        assert_eq!(fs::read_link(ignored(&sessions)).ok(), Some(end.clone()));
        assert!(!end.exists());
    }

    // A shared project that came without one. An empty one is the user's.
    let sessions = place.in_project();
    let made = sessions.find("a").expect("a list").expect("a session");
    for is_empty in [false, true] {
        fs::remove_file(ignored(&sessions)).expect("it was there");
        if is_empty {
            fs::write(ignored(&sessions), "").expect("a file");
        }
        open(&sessions, &made);
        let other = make(&sessions, "other", State::default());
        sessions.delete(&other).expect("it is deleted");
        let left = fs::read_to_string(ignored(&sessions)).ok();
        assert_eq!(left.as_deref(), Some(if is_empty { "" } else { text }));
        assert_eq!(names_in(sessions.folder()), [".gitignore", &made.0]);
    }

    let sessions = place.of_user();
    let made = make(&sessions, "a", State::default());
    open(&sessions, &made);
    assert!(!ignored(&sessions).exists());
    // Nothing is left of the making.
    assert_eq!(names_in(sessions.folder()).len(), 1);
}

/// A disk that works for so many steps, and then does nothing any more.
fn ends_after(steps: usize) -> (disk::Disk, Arc<AtomicUsize>) {
    let done = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&done);
    let before_step = move || {
        if count.fetch_add(1, Ordering::Relaxed) < steps {
            Ok(())
        } else {
            Err(io::Error::other("bigjson has crashed"))
        }
    };
    let disk = disk::Disk {
        before_step: Some(Arc::new(before_step)),
    };
    (disk, done)
}

/// The states on the disk, by name, without the times.
fn states(sessions: &SavedSessions) -> Vec<(String, Value)> {
    let mut states: Vec<_> = sessions
        .list()
        .expect("a list")
        .into_iter()
        .map(|entry| {
            assert_eq!(entry.info.state, SessionState::Free);
            assert!(open(sessions, &entry.info.id).is_own());
            let mut state = stored(sessions, &entry.info.id);
            state["usedAt"] = json!(0);
            for file in state["files"].as_array_mut().into_iter().flatten() {
                file["key"] = json!(0);
            }
            for container in state["named"].as_array_mut().into_iter().flatten() {
                container["file"] = json!(0);
            }
            (entry.info.name, state)
        })
        .collect();
    states.sort_by(|one, other| one.0.cmp(&other.0));
    states
}

#[test]
fn every_step_can_crash() {
    type Request = fn(&SavedSessions, &SessionId) -> Result<(), Failure>;
    let requests: [(&str, Request); 5] = [
        ("create", |sessions, _| {
            let state = with_files([named(1, "/data/b.jsonl")]);
            sessions.create("b", state).map(drop)
        }),
        ("write", |sessions, id| {
            let locked = sessions.open(id)?;
            locked.change(|state| state.history.push(filter("new", false)));
            Ok(locked.write()?)
        }),
        ("rename", |sessions, id| sessions.rename(id, "b")),
        ("duplicate", |sessions, id| {
            sessions.duplicate(id, "b").map(drop)
        }),
        ("delete", |sessions, id| sessions.delete(id)),
    ];
    for (what, request) in requests {
        let (mut were_old, mut were_new) = (0, 0);
        let mut steps = 0;
        // What a run without a crash leaves.
        let place = Place::new();
        let sessions = place.in_project();
        let made = rich(&sessions, "a");
        let old = states(&sessions);
        request(&sessions, &made).unwrap_or_else(|failure| panic!("{what}: {failure}"));
        let new = states(&place.in_project());
        assert_ne!(old, new, "{what}");
        loop {
            let place = Place::new();
            let made = rich(&place.in_project(), "a");
            let folder = place.project().join("sessions");
            let ignore = folder.join(".gitignore");
            fs::remove_file(&ignore).expect("it was there");
            let (disk, done) = ends_after(steps);
            let mut settings = place.settings.clone();
            // A new start does steps of its own, before the request.
            let sessions = place.with(Some(&folder), settings.clone());
            settings.disk = disk;
            let sessions = SavedSessions {
                settings,
                ..sessions
            };
            let result = request(&sessions, &made);
            drop(sessions);
            let is_whole = done.load(Ordering::Relaxed) <= steps;
            if is_whole {
                assert_eq!(result, Ok(()), "{what} with {steps} steps");
            }

            let sessions = place.in_project();
            let found = states(&sessions);
            // Whoever is told of a failure can try again.
            assert_eq!(
                result.is_ok(),
                found == new,
                "{what} after {steps}: {result:?}"
            );
            if found == new {
                were_new += 1;
            } else {
                assert_eq!(found, old, "{what} after {steps} steps");
                assert!(!is_whole, "{what} with {steps} steps");
                were_old += 1;
            }
            // Never a part of it: nobody would mend that.
            let ignored = fs::read_to_string(&ignore).ok();
            assert!(
                ignored.is_none_or(|text| text == IGNORED),
                "{what} after {steps}"
            );
            // What was in the session is there, or gone with it.
            let folders = names_in(&folder);
            for name in &folders {
                assert!(
                    !name.starts_with(".deleted-"),
                    "{what} after {steps}: {folders:?}"
                );
                if is_folder_name(name) {
                    let left = names_in(&folder.join(name));
                    assert!(
                        left.iter().all(|name| !name.ends_with(".new")),
                        "{what} after {steps}: {left:?}"
                    );
                }
            }
            if folder.join(&made.0).exists() {
                let copy = folder.join(&made.0).join("copies").join(COPY);
                assert_eq!(fs::read(copy).ok().as_deref(), Some(&b"[1]\n"[..]));
            }
            if is_whole {
                break;
            }
            steps += 1;
        }
        assert!(
            were_old >= 1 && were_new >= 1,
            "{what}: {were_old}, {were_new}"
        );
        eprintln!("{what}: {steps} steps");
    }
}

#[test]
fn what_is_being_built_stays_for_a_day() {
    let place = Place::new();
    let folder = place.project().join("sessions");
    let made = rich(&place.in_project(), "a");
    // A crash in the middle of both.
    for (steps, is_copy) in [(2, false), (5, true)] {
        let mut settings = place.settings.clone();
        let sessions = place.with(Some(&folder), settings.clone());
        settings.disk = ends_after(steps).0;
        let sessions = SavedSessions {
            settings,
            ..sessions
        };
        let result = if is_copy {
            sessions.duplicate(&made, "b").map(drop)
        } else {
            sessions.create("b", State::default()).map(drop)
        };
        assert!(result.is_err());
    }
    for name in [".new-12345678", ".new-mine"] {
        write_state(&folder.join(name), &small("c"));
        write(&folder.join(name).join("copies").join(COPY), "1");
    }
    write(&folder.join(".new-87654321/notes.txt"), "mine");
    write_state(&folder.join(".new-87654321"), &small("c"));
    let new = || -> Vec<_> {
        let names = names_in(&folder).into_iter();
        names.filter(|name| name.starts_with(".new-")).collect()
    };
    let before = new();
    assert_eq!(before.len(), 5, "{before:?}");

    let start_after = |time: Duration| {
        let mut settings = place.settings.clone();
        settings.now = Arc::new(move || SystemTime::now() + time);
        let sessions = place.with(Some(&folder), settings);
        assert_eq!(ids(&sessions), std::slice::from_ref(&made.0));
        assert_eq!(sessions.find("b"), Ok(None));
    };
    start_after(Duration::from_secs(60));
    assert_eq!(new(), before);
    // A file deep inside that was changed a minute ago keeps the whole.
    let young = folder.join(".new-12345678").join("copies").join(COPY);
    let young = fs::File::options().write(true).open(young).expect("a file");
    let day = Duration::from_secs(24 * 60 * 60);
    young.set_modified(SystemTime::now() + day).expect("a time");
    // Windows can tell the time to its folder when it is closed.
    drop(young);
    start_after(day + Duration::from_secs(60 * 60));
    assert_eq!(new(), [".new-12345678", ".new-87654321", ".new-mine"]);
    assert_eq!(names_in(&folder.join(".new-87654321")), ["notes.txt"]);
    start_after(3 * day);
    assert_eq!(new(), [".new-87654321", ".new-mine"]);
    assert_eq!(names_in(&folder.join(".new-mine")), ["copies", STATE_FILE]);
}

#[test]
fn a_new_session_is_sealed_for_its_real_name() {
    let place = Place::new();
    let sessions = place.of_user();
    let locked = sessions.create("a", State::default()).expect("a session");
    assert!(locked.is_own());
    let made = locked.id().clone();
    let index = locked.indexes_of(&key(1));
    assert_eq!(
        index.path(),
        sessions
            .folder()
            .join(&made.0)
            .join("indexes")
            .join(key(1).0)
    );
    let seal = place.folders().seal().expect("the secret");
    let seal = seal.within("session", &made.0).within("file", &key(1).0);
    assert_eq!(index.seal().of(b"a"), seal.of(b"a"));
    drop(locked);
    drop(sessions);
    assert!(open(&place.of_user(), &made).is_own());
}

#[test]
fn a_rename_keeps_the_folder() {
    let place = Place::new();
    let sessions = place.of_user();
    let made = make(&sessions, "a", State::default());
    let used = stored(&sessions, &made)["usedAt"].clone();
    sessions.rename(&made, " b ").expect("it is renamed");
    assert_eq!(ids(&sessions), std::slice::from_ref(&made.0));
    assert_eq!(stored(&sessions, &made)["name"], "b");
    // Renaming it is not using it.
    assert_eq!(stored(&sessions, &made)["usedAt"], used);
    assert!(open(&sessions, &made).is_own());
    assert_eq!(
        code(sessions.rename(&made, "a/b")),
        Some(ErrorCode::BadName)
    );

    let locked = open(&sessions, &made);
    locked.change(|state| state.history.push(filter("a", false)));
    sessions.rename(&made, "c").expect("it is renamed");
    assert_eq!(locked.state().name, "c");
    assert_eq!(stored(&sessions, &made)["name"], "c");
    drop(locked);
    let state = open(&sessions, &made).state();
    assert_eq!((state.name.as_str(), state.history.len()), ("c", 1));
    assert_eq!(names_in(sessions.folder()), [made.0]);
}

/// The name that a state has until it is complete: a crash has left something there,
/// or somebody has put a link there.
#[test]
fn what_lies_in_the_way_of_a_new_state_goes() {
    let place = Place::new();
    let sessions = place.in_project();
    let made = make(&sessions, "a", State::default());
    let new = sessions.folder().join(&made.0).join("session.jsonl.new");
    fs::write(&new, "half").expect("a file");
    assert_eq!(sessions.rename(&made, "b"), Ok(()));
    assert!(!new.exists());
    #[cfg(unix)]
    {
        let mine = place.file("outside/a.jsonl");
        std::os::unix::fs::symlink(&mine, &new).expect("a link");
        assert_eq!(sessions.rename(&made, "c"), Ok(()));
        assert!(!new.is_symlink());
        assert_eq!(fs::read(&mine).ok().as_deref(), Some(&b"[1]\n"[..]));
    }
    assert!(open(&sessions, &made).is_own());
}

#[test]
fn a_duplicate_has_no_indexes() {
    let place = Place::new();
    let sessions = place.in_project();
    let made = rich(&sessions, "a");
    // A copy that is gone, and a file that the session does not name.
    let copies = sessions.folder().join(&made.0).join("copies");
    write(&copies.join("fedcba9876543210fedcba9876543210"), "nobody's");
    let locked = open(&sessions, &made);
    locked.change(|state| {
        state.files.push(SavedFile {
            place: FilePlace::Copy("00000000000000000000000000000000".to_owned()),
            origin: Origin::Dropped,
            ..named(3, "/")
        });
        state.files[0].origin = Origin::Folder(place.project());
    });
    let old = locked.state();
    // Also one that is open, with what is not written yet.
    let duplicate = sessions.duplicate(&made, "b").expect("a session");
    assert_eq!(locked.state(), old);
    drop(locked);

    let folder = sessions.folder().join(&duplicate.0);
    assert_eq!(names_in(&folder), ["copies", "lock", STATE_FILE]);
    assert_eq!(
        names_in(&folder.join("copies")),
        [COPY, &format!("{COPY}.name")]
    );
    assert_eq!(
        fs::read(folder.join("copies").join(COPY)).ok(),
        Some(b"[1]\n".to_vec())
    );
    let time = |copies: &Path| fs::metadata(copies.join(COPY)).and_then(|facts| facts.modified());
    assert_eq!(time(&folder.join("copies")).ok(), time(&copies).ok());

    let new = open(&sessions, &duplicate);
    assert!(new.is_own());
    let new = new.state();
    let keys: Vec<_> = new.files.iter().map(|file| file.key.clone()).collect();
    for (file, old) in new.files.iter().zip(&old.files) {
        assert!(naming::is_key(&file.key.0));
        assert_ne!(file.key, old.key);
    }
    assert_eq!(new.named[0].file, keys[0]);
    let mut expected = old;
    expected.name = "b".to_owned();
    expected.named[0].file = keys[0].clone();
    for (file, key) in expected.files.iter_mut().zip(keys) {
        file.key = key;
    }
    let active = shown_path(&folder.join("copies").join(COPY));
    expected.view.places[0].file.clone_from(&active);
    expected.view.active = Some(active);
    assert_eq!(new, expected);
}

/// Something goes wrong, and the disk works again.
#[test]
fn a_failure_leaves_nothing_half() {
    let mut place = Place::new();
    let made = rich(&place.of_user(), "a");
    for step in 1..8 {
        type Request = fn(&SavedSessions, &SessionId) -> Result<(), Failure>;
        let requests: [Request; 2] = [
            |sessions, _| sessions.create("b", State::default()).map(drop),
            |sessions, id| sessions.duplicate(id, "b").map(drop),
        ];
        for request in requests {
            let count = AtomicUsize::new(0);
            place.settings.disk.before_step = Some(Arc::new(move || {
                if count.fetch_add(1, Ordering::Relaxed) == step {
                    Err(io::Error::other("only once"))
                } else {
                    Ok(())
                }
            }));
            let sessions = place.of_user();
            assert!(request(&sessions, &made).is_err(), "{step}");
            assert_eq!(names_in(sessions.folder()), std::slice::from_ref(&made.0));
        }
    }
}

/// It has its name already when it turns out that it cannot be opened.
#[test]
fn a_session_that_cannot_be_opened_is_not_made() {
    let mut place = Place::new();
    let folder = place.of_user().folder().to_owned();
    let is_first = AtomicBool::new(true);
    let end = folder.clone();
    place.settings.try_lock = Arc::new(move |file, share| {
        if is_first.swap(false, Ordering::Relaxed) {
            let made = names_in(&end).remove(0);
            fs::write(end.join(made).join(STATE_FILE), "broken").expect("written");
        }
        lock::try_lock(file, share)
    });
    let sessions = place.of_user();
    let failed = sessions.create("a", State::default());
    assert_eq!(code(failed), Some(ErrorCode::SessionDamaged));
    assert_eq!(names_in(&folder), NONE);
    assert_eq!(code(sessions.create("a", State::default())), None);
}

#[test]
fn a_name_that_is_taken_during_a_copy_is_taken() {
    let mut place = Place::new();
    let others = place.of_user();
    let made = rich(&others, "a");
    let is_first = AtomicBool::new(true);
    place.settings.disk.before_step = Some(Arc::new(move || {
        if is_first.swap(false, Ordering::Relaxed) {
            make(&others, "B", State::default());
        }
        Ok(())
    }));
    let sessions = place.of_user();
    assert_eq!(
        code(sessions.duplicate(&made, "b")),
        Some(ErrorCode::Exists)
    );
    assert_eq!(names_in(sessions.folder()).len(), 2);
}

/// On Windows the lock has to go before the name.
#[cfg(not(windows))]
#[test]
fn a_session_is_locked_until_its_name_is_gone() {
    let mut place = Place::new();
    let others = place.of_user();
    let made = make(&others, "a", State::default());
    let opened = Arc::new(Mutex::new(Vec::new()));
    let (codes, id) = (Arc::clone(&opened), made.clone());
    place.settings.disk.before_step = Some(Arc::new(move || {
        let opened = code(others.open(&id));
        codes.lock().expect("no panic").push(opened);
        Ok(())
    }));
    assert_eq!(place.of_user().delete(&made), Ok(()));
    let opened = opened.lock().expect("no panic");
    assert_eq!(opened[0], Some(ErrorCode::SessionBusy));
    assert_eq!(opened[1], Some(ErrorCode::NotFound));
}

/// The copy of a pipe can grow faster than it is copied.
#[test]
fn a_copy_that_grows_is_copied_as_it_was() {
    use std::io::Write;

    let place = Place::new();
    let (from, to) = (place.file("grows"), place.root.join("copy"));
    let more = from.clone();
    let asked = AtomicUsize::new(0);
    let disk = disk::Disk {
        before_step: Some(Arc::new(move || {
            // Between the look at its length and the copying.
            if asked.fetch_add(1, Ordering::Relaxed) == 1 {
                let mut file = fs::File::options().append(true).open(&more)?;
                file.write_all(b"[2]\n")?;
            }
            Ok(())
        })),
    };
    disk.copy_file(&from, &to).expect("it is copied");
    assert_eq!(fs::read_to_string(&to).ok().as_deref(), Some("[1]\n"));
}

/// Copying can take long. The session is still free, and nobody can change it.
#[test]
fn a_session_can_be_listed_while_it_is_copied() {
    let mut place = Place::new();
    let made = rich(&place.of_user(), "a");
    let others = place.of_user();
    let looked = Arc::new(AtomicUsize::new(0));
    let (count, id) = (Arc::clone(&looked), made.clone());
    let look = move || {
        let list = others.list().expect("a list");
        let entry = list.iter().find(|entry| entry.info.id == id);
        let state = entry.expect("it is listed").info.state;
        assert_eq!(state, SessionState::Free);
        // The first steps are those of its lock.
        if count.fetch_add(1, Ordering::Relaxed) == 8 {
            assert_eq!(code(others.open(&id)), Some(ErrorCode::SessionBusy));
        }
        Ok(())
    };
    place.settings.disk.before_step = Some(Arc::new(look));
    let sessions = place.of_user();
    assert_eq!(code(sessions.duplicate(&made, "b")), None);
    assert!(looked.load(Ordering::Relaxed) > 8);
}

#[test]
fn deleting_touches_only_the_session() {
    let place = Place::new();
    let mine = place.file("outside/a.jsonl");
    let sessions = place.in_project();
    let made = make(&sessions, "a", with_files([named(1, &mine)]));
    let folder = sessions.folder().join(&made.0);
    write(&folder.join("indexes").join(key(1).0).join("identity"), "1");
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let outside = place.root.join("outside");
        symlink(&outside, folder.join("indexes").join(key(2).0)).expect("a link");
        symlink(&outside, folder.join("copies")).expect("a link");
    }
    let before = everything(&place.root.join("outside"));
    sessions.delete(&made).expect("it is deleted");
    assert_eq!(everything(&place.root.join("outside")), before);
    assert_eq!(names_in(sessions.folder()), [".gitignore"]);
}

/// It would bring a file of the user into the session.
#[cfg(unix)]
#[test]
fn a_copy_that_is_a_link_is_not_copied() {
    let place = Place::new();
    let mine = place.file("outside/a.jsonl");
    let sessions = place.of_user();
    let made = rich(&sessions, "a");
    let copy = sessions.folder().join(&made.0).join("copies").join(COPY);
    fs::remove_file(&copy).expect("it was there");
    std::os::unix::fs::symlink(&mine, &copy).expect("a link");
    let duplicate = sessions.duplicate(&made, "b").expect("a session");
    let copies = sessions.folder().join(&duplicate.0).join("copies");
    assert_eq!(names_in(&copies), [format!("{COPY}.name")]);
}

#[cfg(unix)]
#[test]
fn a_link_is_no_session() {
    use std::os::unix::fs::symlink;

    let place = Place::new();
    let sessions = place.in_project();
    let made = make(&sessions, "a", State::default());
    symlink(&made.0, sessions.folder().join("b-12345678")).expect("a link");
    // Its state is a link.
    let folder = sessions.folder().join("c-12345678");
    fs::create_dir(&folder).expect("a folder");
    symlink(state_file(&sessions, &made), folder.join(STATE_FILE)).expect("a link");
    assert_eq!(ids(&sessions), std::slice::from_ref(&made.0));
    for name in ["b-12345678", "c-12345678"] {
        assert_eq!(code(sessions.open(&id(name))), Some(ErrorCode::NotFound));
        assert_eq!(code(sessions.delete(&id(name))), Some(ErrorCode::NotFound));
    }

    // What is in a session is not used when it is a link.
    let outside = place.root.join("outside");
    for name in ["lock", "indexes", "copies"] {
        let made = make(&sessions, name, State::default());
        let path = sessions.folder().join(&made.0).join(name);
        let _ = fs::remove_file(&path);
        symlink(outside.join("none"), &path).expect("a link");
        let failure = sessions.open(&made).err().expect("it is not used");
        assert_eq!(failure.code(), ErrorCode::SessionDamaged);
        assert!(failure.message().contains(name), "{}", failure.message());
        assert!(!outside.join("none").exists());
        sessions.delete(&made).expect("it is deleted");
    }
    // No state can be written where a folder has the name of the new one.
    let made = make(&sessions, "folder", State::default());
    fs::create_dir(state_file(&sessions, &made).with_extension("jsonl.new")).expect("a folder");
    assert_eq!(code(sessions.open(&made)), Some(ErrorCode::SessionDamaged));
    let locked = sessions
        .create("copies", State::default())
        .expect("a session");
    symlink(
        &outside,
        sessions.folder().join(&locked.id().0).join("copies"),
    )
    .expect("a link");
    assert!(locked.copies().is_err());
    drop(locked);

    // The folder that was named is followed once.
    let link = place.root.join("link");
    symlink(sessions.folder(), &link).expect("a link");
    let linked = place.at(&link);
    assert_eq!(linked.folder(), sessions.folder());
    assert!(ids(&linked).contains(&made.0));

    // In the user's own folder it is not.
    fs::create_dir_all(place.root.join("data")).expect("a folder");
    symlink(sessions.folder(), place.root.join("data/sessions")).expect("a link");
    let before = everything(sessions.folder());
    write_state(&sessions.folder().join(".deleted-12345678"), &small("a"));
    let sessions = place.of_user();
    for code in [
        code(sessions.list()),
        code(sessions.find("a")),
        code(sessions.create("new", State::default())),
        code(sessions.open(&made)),
        code(sessions.delete(&made)),
    ] {
        assert_eq!(code, Some(ErrorCode::Internal));
    }
    fs::remove_dir_all(linked.folder().join(".deleted-12345678")).expect("it is still there");
    assert_eq!(everything(linked.folder()), before);
}

#[test]
fn a_session_can_go_at_any_moment() {
    let place = Place::new();
    let (sessions, others) = (place.of_user(), place.of_user());
    for _ in 0..200 {
        let made = make(&sessions, "a", State::default());
        thread::scope(|scope| {
            let opened = scope.spawn(|| code(others.open(&made)));
            // The other one can have it for a moment.
            while let Err(failure) = sessions.delete(&made) {
                assert_eq!(failure.code(), ErrorCode::SessionBusy);
            }
            let opened = opened.join().expect("no panic");
            let usual = [
                None,
                Some(ErrorCode::NotFound),
                Some(ErrorCode::SessionBusy),
            ];
            assert!(usual.contains(&opened), "{opened:?}");
        });
        assert_eq!(names_in(sessions.folder()), NONE);
    }
}

#[test]
fn the_session_that_is_open_here() {
    let place = Place::new();
    let sessions = place.of_user();
    let made = make(&sessions, "a", State::default());
    let locked = open(&sessions, &made);
    let failure = sessions.delete(&made).expect_err("it is open");
    assert_eq!(failure.code(), ErrorCode::Busy);
    // The list tells what is in memory.
    locked.change(|state| state.files.push(named(1, "/data/new.jsonl")));
    let list = sessions.list().expect("a list");
    assert_eq!(list[0].info.state, SessionState::Open);
    assert_eq!(
        (list[0].info.files, &*list[0].info.first),
        (1, &["new.jsonl".to_owned()][..])
    );
    drop(locked);
    assert_eq!(
        sessions.list().expect("a list")[0].info.state,
        SessionState::Free
    );
    assert_eq!(sessions.delete(&made), Ok(()));
}

#[test]
fn a_newer_session_is_found_by_its_name() {
    let place = Place::new();
    let sessions = place.in_project();
    let made = id("a-12345678");
    write_state(
        &sessions.folder().join(&made.0),
        &json!({"format": 2, "name": "New"}),
    );
    assert_eq!(sessions.find("new"), Ok(Some(made.clone())));
    let failure = sessions.open(&made).err().expect("it is newer");
    assert_eq!(
        failure.message(),
        sessions::cannot_be_read("New", &sessions::NEWER_VERSION).as_str()
    );
    assert_eq!(
        code(sessions.create("NEW", State::default())),
        Some(ErrorCode::Exists)
    );
    assert_eq!(sessions.delete(&made), Ok(()));
    assert_eq!(code(sessions.create("NEW", State::default())), None);

    // Of several with one name, the one used last; one that can be read first.
    for (folder, used, format) in [
        ("b-00000001", 1, 1),
        ("b-00000002", 9, 1),
        ("b-00000003", 99, 2),
    ] {
        let mut state = small("b");
        state["usedAt"] = json!(used);
        state["format"] = json!(format);
        write_state(&sessions.folder().join(folder), &state);
    }
    assert_eq!(sessions.find("b"), Ok(Some(id("b-00000002"))));
}

#[test]
fn the_list_is_quick() {
    let place = Place::new();
    let sessions = place.of_user();
    let folder = sessions.folder();
    for number in 0..200 {
        let mut state = small(&format!("session {number}"));
        // Used in another order than that of the names.
        state["usedAt"] = json!((number * 7) % 200);
        if number == 100 {
            let files = (0..500).map(|number| {
                // One that the list does not name came through a pipe.
                if number == 400 {
                    return json!({"key": key(number).0, "copy": COPY, "origin": {"from": "pipe"}});
                }
                json!({"key": key(number).0, "path": format!("/data/{number}.jsonl"), "origin": {"from": "named"}})
            });
            state["files"] = files.collect::<Vec<_>>().into();
        }
        if number == 50 {
            state["files"] = json!([{"key": key(1).0, "copy": COPY, "origin": {"from": "pipe"}}]);
            write(
                &folder
                    .join("a-00000050/copies")
                    .join(format!("{COPY}.name")),
                "stdin",
            );
        }
        if number == 51 {
            state["files"] =
                json!([{"key": key(1).0, "path": "/data/stdin", "origin": {"from": "named"}}]);
        }
        let text = if number % 100 == 3 {
            r#"{"format":1,"usedAt":"#.to_owned()
        } else {
            state.to_string()
        };
        write(
            &folder.join(format!("a-{number:08}")).join(STATE_FILE),
            text,
        );
    }
    let list = sessions.list().expect("a list");
    assert_eq!(list.len(), 200);
    let is_damaged = |entry: &&Entry| entry.info.state == SessionState::Damaged;
    let damaged: Vec<_> = list.iter().filter(is_damaged).collect();
    assert_eq!(damaged.len(), 2);
    assert!(
        damaged
            .iter()
            .all(|entry| entry.info.name == entry.info.id.0)
    );
    let times: Vec<_> = list.iter().map(|entry| entry.info.used_at).collect();
    assert!(times.is_sorted_by(|one, next| one >= next), "{times:?}");
    let sound: Vec<_> = list.iter().filter(|entry| !is_damaged(entry)).collect();
    assert_eq!(sound[0].info.used_at, 199);
    let named = |name: &str| {
        let entry = list.iter().find(|entry| entry.info.name == name);
        &entry.expect("it is listed").info
    };
    let large = named("session 100");
    assert_eq!(
        (large.files, &*large.first),
        (
            500,
            &["0.jsonl", "1.jsonl", "2.jsonl"].map(str::to_owned)[..]
        )
    );
    assert_eq!(large.piped, 1);
    // A file of the user can have the name of piped data.
    for (name, piped) in [("session 50", 1), ("session 51", 0)] {
        let info = named(name);
        assert_eq!(
            (&*info.first, info.piped),
            (&["stdin".to_owned()][..], piped)
        );
    }
    // Looking at them makes nothing.
    assert_eq!(names_in(&folder.join("a-00000001")), [STATE_FILE]);
    assert!(!place.root.join("data/key").exists());
}

#[test]
fn sizes_count_each_file_once() {
    let place = Place::new();
    let sessions = place.of_user();
    let made = make(&sessions, "a", State::default());
    let folder = sessions.folder().join(&made.0);
    let sized = |path: &str, bytes: usize| write(&folder.join(path), vec![b'x'; bytes]);
    let (one, other) = (key(1).0, key(2).0);
    sized(&format!("indexes/{one}/0123456789abcdef.index"), 1);
    sized(&format!("indexes/{other}/0123456789abcdef.index"), 20);
    sized(&format!("indexes/{one}/0123456789abcdef/a.data"), 300);
    sized(&format!("indexes/{one}/identity"), 4_000);
    sized(&format!("copies/{COPY}"), 50_000);
    sized(&format!("copies/{COPY}.name"), 5);
    sized("notes.txt", 600_000);
    let state = fs::metadata(folder.join(STATE_FILE))
        .expect("the state")
        .len();
    let sizes = || {
        let entry = sessions.list().expect("a list").remove(0);
        (
            entry.info.bytes,
            entry.record_indexes,
            entry.field_indexes,
            entry.copies,
        )
    };
    let expected = (654_326 + state, 21, 300, 50_005);
    assert_eq!(sizes(), expected);
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        write(&place.root.join("outside/large"), vec![b'x'; 1_000_000]);
        symlink(place.root.join("outside/large"), folder.join("link")).expect("a link");
        symlink(place.root.join("outside"), folder.join("copies/folder")).expect("a link");
        // The same file under a second name.
        fs::hard_link(folder.join("notes.txt"), folder.join("again")).expect("a name");
        assert_eq!(sizes(), expected);
    }
    // The one that is open is counted as well.
    let _locked = open(&sessions, &made);
    let (_, records, fields, copies) = sizes();
    assert_eq!((records, fields, copies), (21, 300, 50_005));
}

#[test]
fn a_file_that_vanishes_is_no_failure() {
    let place = Place::new();
    let sessions = place.of_user();
    let made = make(&sessions, "stays", State::default());
    let copies = open(&sessions, &made).copies().expect("a folder");
    let is_done = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| {
            let others = place.of_user();
            while !is_done.load(Ordering::Relaxed) {
                for name in ["a", "b", "c"] {
                    write(&copies.join("folder").join(name), "1");
                }
                fs::remove_dir_all(copies.join("folder")).expect("it was there");
                let goes = rich(&others, "goes");
                others.delete(&goes).expect("it is deleted");
            }
        });
        let list = || {
            for _ in 0..300 {
                let list = sessions
                    .list()
                    .map_err(|failure| failure.message().to_owned())?;
                let stays = list.iter().filter(|entry| entry.info.name == "stays");
                if stays.count() != 1 || list.len() > 2 {
                    return Err(format!("{} sessions", list.len()));
                }
            }
            Ok(())
        };
        let listed = list();
        is_done.store(true, Ordering::Relaxed);
        assert_eq!(listed, Ok(()));
    });
}
