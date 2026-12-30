//! Which names there are, and which of them come to the disk.

use super::*;

#[test]
fn which_names_are_allowed() {
    let wide = |count| "𝄞".repeat(count);
    for (name, result) in [
        ("a", Some("a")),
        (" a ", Some("a")),
        ("CON", Some("CON")),
        ("..", Some("..")),
        ("é", Some("é")),
        ("api errors", Some("api errors")),
        (&"x".repeat(64), Some(&*"x".repeat(64))),
        (&wide(64), Some(&*wide(64))),
        (&format!("\t{}\u{a0}\n", wide(64)), Some(&*wide(64))),
        (&"x".repeat(65), None),
        (&wide(65), None),
        ("", None),
        (" \t\n", None),
        ("a/b", None),
        (r"a\b", None),
        ("a\nb", None),
        ("a\u{0}", None),
        ("a\u{1b}[2J", None),
    ] {
        let checked = checked_name(name);
        assert_eq!(checked.as_deref().ok(), result, "{name:?}");
        if let Err(failure) = checked {
            assert_eq!(failure.code(), ErrorCode::BadName);
            assert_eq!(failure.message(), sessions::name_length(64).as_str());
        }
    }
}

#[test]
fn a_folder_name_is_safe_everywhere() {
    let long = "x".repeat(32);
    for (name, stem) in [
        ("API errors!", "api-errors-"),
        ("CON", "con-"),
        ("..", ""),
        ("日本", ""),
        ("-- a -- b --", "a-b-"),
        ("aéb", "a-b-"),
        (&"x".repeat(64), &format!("{long}-")),
        // Cut behind the `-`.
        (
            &format!("{} y", "x".repeat(31)),
            &format!("{}-", "x".repeat(31)),
        ),
    ] {
        let folder = naming::new_folder_name(name).expect("random digits");
        let digits = folder.strip_prefix(stem);
        let digits = digits.unwrap_or_else(|| panic!("{name:?} gave {folder}"));
        assert_eq!(digits.len(), 8, "{folder}");
        assert!(is_folder_name(&folder), "{folder}");
        assert_ne!(naming::new_folder_name(name).ok(), Some(folder));
    }
    // And on the disk.
    let place = Place::new();
    let sessions = place.of_user();
    let made = make(&sessions, "API errors!", State::default());
    assert!(made.0.starts_with("api-errors-"));
    assert!(sessions.folder().join(&made.0).is_dir());
}

#[test]
fn which_folder_names_are_ours() {
    let longest = "x".repeat(32);
    for (name, is_one) in [
        ("12345678", true),
        ("z-1234abcd", true),
        ("a-b-12345678", true),
        (&*format!("{longest}-12345678"), true),
        (&*format!("{longest}x-12345678"), false),
        ("-12345678", false),
        ("a-1234567", false),
        ("a-123456789", false),
        ("a12345678", false),
        ("a-1234ABCD", false),
        ("A-12345678", false),
        ("a.b-12345678", false),
        ("a b-12345678", false),
        ("é-12345678", false),
        (".new-12345678", false),
        ("src", false),
        ("", false),
    ] {
        assert_eq!(is_folder_name(name), is_one, "{name:?}");
    }
}

#[test]
fn case_does_not_tell_names_apart() {
    for (one, other) in [("Audit", "audit"), ("É", "é"), ("ΟΔΟΣ", "οδος"), ("a", "a")] {
        assert!(same_name(one, other), "{one} {other}");
    }
    assert!(!same_name("a", "b"));
    assert!(!same_name("e", "é"));
}

#[test]
fn names_differ_only_by_more_than_case() {
    let place = Place::new();
    for sessions in [place.of_user(), place.in_project()] {
        let audit = make(&sessions, "Audit", State::default());
        let failure = sessions.create("audit", State::default()).err();
        let failure = failure.expect("the name is taken");
        assert_eq!(failure.code(), ErrorCode::Exists);
        assert_eq!(failure.message(), sessions::name_taken("audit").as_str());
        assert_eq!(sessions.find(" aUDIT "), Ok(Some(audit.clone())));
        assert_eq!(sessions.find("audits"), Ok(None));

        let other = make(&sessions, "other", State::default());
        assert_eq!(
            code(sessions.rename(&other, "AUDIT")),
            Some(ErrorCode::Exists)
        );
        assert_eq!(
            code(sessions.duplicate(&other, "AUDIT")),
            Some(ErrorCode::Exists)
        );
        // Its own name in other letters is no other one.
        assert_eq!(sessions.rename(&audit, "AUDIT"), Ok(()));
        assert_eq!(ids(&sessions).len(), 2);
    }
}

#[test]
fn a_name_from_outside_is_no_folder() {
    let place = Place::new();
    let absolute = place.root.join("outside").join("x");
    let absolute = absolute.to_str().expect("text");
    let long = "a".repeat(1 << 20);
    let outside = [
        "../..",
        absolute,
        "a/b-12345678",
        r"a\b-12345678",
        "C:x",
        ".deleted-12345678",
        "API-12345678",
        "",
        &long,
    ];
    let sessions = place.in_project();
    // A sound session at every place that the name could mean.
    let made = make(&sessions, "a", State::default());
    let state = fs::read(state_file(&sessions, &made)).expect("the state");
    for name in &outside[..7] {
        // On Windows this is a place in the current folder, which is not that of the test.
        if cfg!(windows) && *name == "C:x" {
            continue;
        }
        let folder = sessions.folder().join(name);
        fs::create_dir_all(&folder).expect("a folder");
        fs::write(folder.join(STATE_FILE), &state).expect("a state");
    }
    let before = everything(&place.root);
    for name in outside {
        let name = id(name);
        let failures = [
            sessions.open(&name).err(),
            sessions.rename(&name, "new").err(),
            sessions.duplicate(&name, "new").err(),
            sessions.delete(&name).err(),
        ];
        for failure in failures {
            let failure = failure.expect("there is no such session");
            assert_eq!(failure.code(), ErrorCode::NotFound);
            assert!(failure.message().len() < 200, "{}", failure.message());
        }
    }
    assert_eq!(everything(&place.root), before);
}

#[test]
fn without_a_session_nothing_is_made() {
    let place = Place::new();
    let sessions = place.of_user();
    assert_eq!(ids(&sessions), Vec::<String>::new());
    assert_eq!(sessions.find("a"), Ok(None));
    assert_eq!(
        code(sessions.open(&id("a-12345678"))),
        Some(ErrorCode::NotFound)
    );
    assert!(!place.root.join("data").exists());
    assert_eq!(sessions.folder(), place.root.join("data/sessions"));

    // The one that was named is made, but there is no secret yet.
    let sessions = place.at(&place.root.join("a/b/sessions"));
    assert!(sessions.folder().is_dir());
    assert!(!place.root.join("data").exists());
    let file = place.file("file");
    let result = SavedSessions::new(&place.folders(), Some(&file));
    let failure = result.err().expect("a file is no folder");
    assert_eq!(failure.code(), ErrorCode::Internal);
    assert!(failure.message().contains("file"), "{}", failure.message());
}
